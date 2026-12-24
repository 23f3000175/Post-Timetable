use crate::models::*;
use regex::{Regex, RegexBuilder};
use std::collections::BTreeMap;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Platform {
    YouTube,
    Instagram,
    X,
    Facebook,
}

/// What a platform is called and what its own scheduler can do.
pub struct Facts {
    pub id: &'static str,
    pub title: &'static str,
    pub code: &'static str,
    /// Apps can fill the scheduler. The others are filled in by hand.
    pub api: bool,
    /// Closer than this, the scheduler doesn't take a post.
    pub soon_minutes: i64,
    /// How far ahead the scheduler goes. Can be changed in Settings.
    pub days: i64,
    /// A limit of the connection itself.
    pub hard_days: Option<i64>,
    pub site: &'static str,
    pub url: &'static str,
    pub text_limit: usize,
}

const PLANNER: &str = "https://business.facebook.com/latest/content_calendar";
static FACTS: [Facts; 4] = [
    Facts { id: "youtube", title: "YouTube", code: "YT", api: true, soon_minutes: 5, days: 730, hard_days: None, site: "YouTube Studio", url: "https://studio.youtube.com/", text_limit: 5000 },
    Facts { id: "instagram", title: "Instagram", code: "IG", api: false, soon_minutes: 30, days: 30, hard_days: None, site: "Meta Business Suite", url: PLANNER, text_limit: 2200 },
    Facts { id: "x", title: "X", code: "X", api: false, soon_minutes: 30, days: 540, hard_days: None, site: "X", url: "https://x.com/compose/post", text_limit: 280 },
    Facts { id: "facebook", title: "Facebook", code: "FB", api: true, soon_minutes: 30, days: 30, hard_days: Some(30), site: "Meta Business Suite", url: PLANNER, text_limit: 63206 },
];

impl Platform {
    pub const ALL: [Platform; 4] = [Platform::YouTube, Platform::Instagram, Platform::X, Platform::Facebook];
    pub fn facts(self) -> &'static Facts {
        &FACTS[self as usize]
    }
    pub fn id(self) -> &'static str {
        self.facts().id
    }
    pub fn title(self) -> &'static str {
        self.facts().title
    }
    pub fn of(id: &str) -> Option<Platform> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
}

/// What a platform would refuse (errors) and what is worth knowing (notes).
#[derive(Default)]
pub struct Findings {
    pub errors: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Soon,
    Within,
    Beyond,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// This app posts it.
    App,
    /// The user posts it.
    Remind,
    /// This app fills the platform's scheduler.
    HandOver,
    /// The user fills the platform's scheduler.
    HandSet,
}

static LINKS: LazyLock<Regex> =
    LazyLock::new(|| RegexBuilder::new(r"\bhttps?://\S+|\b(?:[a-z0-9-]+\.)+(?:com|org|net|in|io|co|gg|tv|me|app|dev|ly|be|ai|xyz|info|store|shop)\b(?:/\S*)?").case_insensitive(true).build().unwrap());
static HASHTAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#[\p{L}\p{N}_]+").unwrap());

/// 1234567 → 1,234,567
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn is_pictograph(c: u32) -> bool {
    matches!(c, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2B00..=0x2BFF | 0x2190..=0x21FF
        | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x20E3)
}

/// X counts links as 23, and emoji and most non-Latin letters as 2.
pub fn x_length(text: &str) -> usize {
    let links = LINKS.find_iter(text).count() * 23;
    let normal: String = text.nfc().collect();
    let rest = LINKS.replace_all(&normal, "");
    links
        + rest
            .graphemes(true)
            .map(|g| {
                if g.chars().any(|c| is_pictograph(c as u32)) {
                    return 2;
                }
                g.chars().map(|c| if matches!(c as u32, 0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247) { 1 } else { 2 }).sum()
            })
            .sum::<usize>()
}

pub fn length(p: Platform, text: &str) -> usize {
    if p == Platform::X { x_length(text) } else { text.chars().count() }
}
pub fn limit(p: Platform, s: &Settings) -> usize {
    if p == Platform::X && s.x_long { 25000 } else { p.facts().text_limit }
}

pub fn check(post: &Post, media: &BTreeMap<String, MediaItem>, settings: &Settings) -> Vec<(Platform, Findings)> {
    let items: Vec<&MediaItem> = post.media.iter().filter_map(|id| media.get(id)).collect();
    let videos: Vec<&&MediaItem> = items.iter().filter(|m| m.is_video()).collect();
    let gifs = items.iter().filter(|m| m.mime == "image/gif").count();
    let photos = items.len() - videos.len();
    let mut all = vec![];
    for (p, t) in post.ordered() {
        let mut f = Findings::default();
        let mut no = |s: &str| f.errors.push(s.to_string());
        let text = post.text_for(p);
        let (n, max) = (length(p, text), limit(p, settings));
        if n > max {
            no(&format!("The text is {} over the {} limit.", thousands(n - max), thousands(max)));
        }
        match p {
            Platform::YouTube => {
                let title = t.title.as_deref().unwrap_or("").trim();
                if videos.len() != 1 || items.len() != 1 {
                    no("YouTube needs exactly one video and nothing else.");
                }
                if title.is_empty() {
                    no("Add a video title.");
                }
                if title.chars().count() > 100 {
                    no("The title can be 100 characters at most.");
                }
                if title.contains(['<', '>']) || text.contains(['<', '>']) {
                    no("YouTube doesn't allow < or > in the title or description.");
                }
                if t.tags.as_deref().unwrap_or("").chars().count() > 500 {
                    no("Tags can be 500 characters in total.");
                }
            }
            Platform::Instagram => {
                if items.is_empty() {
                    no("Instagram needs a photo or video.");
                }
                if items.len() > 10 {
                    no("Instagram takes 10 photos or videos at most.");
                }
                if gifs > 0 {
                    no("Instagram doesn't accept GIFs. Use a video or photo.");
                }
                if HASHTAGS.find_iter(text).count() > 30 {
                    no("Instagram allows 30 hashtags at most.");
                }
                let odd = |m: &MediaItem| match (m.w, m.h) {
                    (Some(w), Some(h)) if w > 0 && h > 0 => !(0.795..=1.92).contains(&(w as f64 / h as f64)),
                    _ => false,
                };
                if items.iter().any(|m| !m.is_video() && odd(m)) {
                    no("One photo is too tall or too wide. Crop it to between 4:5 and 1.91:1.");
                }
                if items.len() == 1 && videos.len() == 1 && videos[0].duration.is_some_and(|d| d > 0.0 && !(3.0..=900.0).contains(&d)) {
                    no("Reels must be between 3 seconds and 15 minutes.");
                }
            }
            Platform::X => {
                if text.trim().is_empty() && items.is_empty() {
                    no("Write something or add a photo or video.");
                }
                let moving = videos.len() + gifs;
                if moving > 1 || (moving == 1 && items.len() > 1) {
                    no("X takes up to 4 photos, or one video, or one GIF.");
                } else if photos > 4 {
                    no("X takes 4 photos at most.");
                }
                if LINKS.is_match(text) {
                    f.notes.push("X charges about $0.20 for a post with a link, and about $0.015 without one.".into());
                }
            }
            Platform::Facebook => {
                if text.trim().is_empty() && items.is_empty() {
                    no("Write something or add a photo or video.");
                }
                if !videos.is_empty() && items.len() > 1 {
                    no("Facebook takes several photos, or one video, but not both.");
                }
            }
        }
        all.push((p, f));
    }
    all
}

// ---------- who publishes ----------

pub fn days(p: Platform, s: &Settings, connected: bool) -> i64 {
    let days = s.days.get(p.id()).copied().filter(|d| *d > 0).unwrap_or(p.facts().days);
    match p.facts().hard_days {
        Some(hard) if connected => days.min(hard),
        _ => days,
    }
}

/// Should the platform's own scheduler publish it, rather than this app?
pub fn by_platform(p: Platform, t: &Target, s: &Settings, connected: bool) -> bool {
    // YouTube's scheduler can only release a video to everyone.
    if p == Platform::YouTube && connected && t.visibility() != "public" {
        return false;
    }
    match t.via.as_deref().or(s.via.get(p.id()).map(String::as_str)) {
        Some(v) => v == "platform",
        None => p == Platform::YouTube && connected,
    }
}

pub fn way(p: Platform, t: &Target, s: &Settings, connected: bool) -> Way {
    if t.by_hand {
        Way::Remind
    } else if t.beyond.as_deref() != Some("app") && by_platform(p, t, s, connected) {
        if connected && p.facts().api { Way::HandOver } else { Way::HandSet }
    } else if connected {
        Way::App
    } else {
        Way::Remind
    }
}

fn opens_after(p: Platform, s: &Settings, connected: bool) -> i64 {
    days(p, s, connected) * DAY - HOUR
}

/// Can the platform's scheduler take this time?
pub fn reach(p: Platform, time: i64, s: &Settings, connected: bool, now: i64) -> Reach {
    let lead = time - now;
    if lead < p.facts().soon_minutes * MINUTE {
        Reach::Soon
    } else if lead > opens_after(p, s, connected) {
        Reach::Beyond
    } else {
        Reach::Within
    }
}
pub fn opens_at(p: Platform, time: i64, s: &Settings, connected: bool) -> i64 {
    time - opens_after(p, s, connected)
}

/// When the last post that uses each of the app's copies went out. Copies still needed are left out.
pub fn media_done_at(db: &Database) -> BTreeMap<String, i64> {
    let mut last = BTreeMap::new();
    for p in &db.posts {
        let done = if !p.draft && p.is_done() { p.targets.values().map(|t| if t.posted_at > 0 { t.posted_at } else { p.at() }).max().unwrap_or(0) } else { i64::MAX };
        for id in &p.media {
            let e = last.entry(id.clone()).or_insert(0);
            *e = done.max(*e);
        }
    }
    last.retain(|id, at| *at != i64::MAX && db.media.get(id).is_some_and(|m| m.gone == 0 && m.path.is_none()));
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_counts_like_x_does() {
        assert_eq!(x_length("hello"), 5);
        assert_eq!(x_length("see https://example.com/a/very/long/address"), 4 + 23);
        assert_eq!(x_length("👨‍👩‍👧‍👦 hi"), 2 + 3);
        assert_eq!(x_length("नमस्ते"), 6);
        assert_eq!(x_length("日本"), 4);
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(thousands(280), "280");
        assert_eq!(thousands(63206), "63,206");
    }
}

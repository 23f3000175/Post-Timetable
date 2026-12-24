use crate::rules::Platform;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::BTreeMap;

/// A post's state on one platform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Not sent yet.
    #[default]
    Waiting,
    /// Going out now.
    Sending,
    /// The platform's own scheduler has it.
    Handed,
    /// The user must put it in the platform's scheduler.
    ToSet,
    /// Time to post it by hand.
    Remind,
    /// The Pi was off or offline, and the settings say to ask.
    Missed,
    Failed,
    Posted,
}

fn is<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Target {
    pub status: Status,
    #[serde(skip_serializing_if = "is")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub by_hand: bool,
    #[serde(skip_serializing_if = "is")]
    pub via: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub beyond: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub beyond_pick: Option<String>,

    // YouTube only
    #[serde(skip_serializing_if = "is")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub tags: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub privacy: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub kids: bool,

    #[serde(skip_serializing_if = "is")]
    pub attempts: usize,
    #[serde(skip_serializing_if = "is")]
    pub next_try: i64,
    #[serde(skip_serializing_if = "is")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub asap: bool,
    #[serde(skip_serializing_if = "is")]
    pub held: bool,
    #[serde(skip_serializing_if = "is")]
    pub manual: bool,
    #[serde(skip_serializing_if = "is")]
    pub moved: bool,
    #[serde(skip_serializing_if = "is")]
    pub quiet: bool,
    #[serde(skip_serializing_if = "is")]
    pub assumed: bool,
    #[serde(skip_serializing_if = "is")]
    pub stale: bool,
    #[serde(skip_serializing_if = "is")]
    pub redo: bool,
    #[serde(skip_serializing_if = "is")]
    pub video: bool,
    #[serde(skip_serializing_if = "is")]
    pub edited_at: i64,
    #[serde(skip_serializing_if = "is")]
    pub posted_at: i64,
    #[serde(skip_serializing_if = "is")]
    pub remote_id: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub url: Option<String>,
}

impl Target {
    pub fn visibility(&self) -> &str {
        self.privacy.as_deref().unwrap_or("public")
    }
    pub fn is_posted(&self) -> bool {
        self.status == Status::Posted
    }
    pub fn has_remote(&self) -> bool {
        self.remote_id.as_deref().is_some_and(|r| !r.is_empty())
    }
    /// The platform holds a copy that this app put there.
    pub fn is_held(&self) -> bool {
        self.has_remote() && !self.is_posted()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Post {
    pub id: String,
    pub created_at: i64,
    pub caption: String,
    pub media: Vec<String>,
    pub targets: BTreeMap<String, Target>,
    #[serde(rename = "when", skip_serializing_if = "is")]
    pub time: Option<i64>,
    #[serde(skip_serializing_if = "is")]
    pub draft: bool,
}

impl Post {
    pub fn at(&self) -> i64 {
        self.time.unwrap_or(0)
    }
    pub fn is_done(&self) -> bool {
        !self.targets.is_empty() && self.targets.values().all(Target::is_posted)
    }
    pub fn is_busy(&self) -> bool {
        self.any(Status::Sending)
    }
    pub fn any(&self, s: Status) -> bool {
        self.targets.values().any(|t| t.status == s)
    }
    pub fn on(&self, p: Platform) -> Option<&Target> {
        self.targets.get(p.id())
    }
    /// Platforms on this post, always in the same order.
    pub fn ordered(&self) -> impl Iterator<Item = (Platform, &Target)> {
        Platform::ALL.into_iter().filter_map(|p| self.on(p).map(|t| (p, t)))
    }
    pub fn text_for(&self, p: Platform) -> &str {
        self.on(p).and_then(|t| t.text.as_deref()).unwrap_or(&self.caption)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub file: String,
    pub name: String,
    #[serde(rename = "type")]
    pub mime: String,
    pub kind: String,
    pub size: u64,
    #[serde(skip_serializing_if = "is")]
    pub w: Option<u32>,
    #[serde(skip_serializing_if = "is")]
    pub h: Option<u32>,
    #[serde(skip_serializing_if = "is")]
    pub duration: Option<f64>,
    pub added_at: i64,
    #[serde(skip_serializing_if = "is")]
    pub thumb: bool,
    /// Where the user's own file is, used in place. Without one, the app has a copy.
    #[serde(skip_serializing_if = "is")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub mtime: f64,
    #[serde(skip_serializing_if = "is")]
    pub sig: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub missing: bool,
    #[serde(skip_serializing_if = "is")]
    pub searched: i64,
    #[serde(skip_serializing_if = "is")]
    pub gone: i64,
}

impl MediaItem {
    pub fn is_video(&self) -> bool {
        self.mime.starts_with("video/")
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Account {
    pub label: String,
    #[serde(skip_serializing_if = "is")]
    pub problem: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub connected_at: i64,
    #[serde(skip_serializing_if = "is")]
    pub client_id: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub client_secret: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub access_token: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub expires_at: i64,
    #[serde(skip_serializing_if = "is")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub page_id: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub ig_id: Option<String>,
    #[serde(skip_serializing_if = "is")]
    pub token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub when_offline: String,
    pub grace_minutes: i64,
    pub x_long: bool,
    pub via: BTreeMap<String, String>,
    pub days: BTreeMap<String, i64>,
    pub beyond: String,
    pub delete_after_hours: Option<f64>,
    pub keep_copies: bool,
    pub theme: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            when_offline: "send".into(),
            grace_minutes: 120,
            x_long: false,
            via: BTreeMap::new(),
            days: BTreeMap::new(),
            beyond: "platform".into(),
            delete_after_hours: None,
            keep_copies: false,
            theme: "blossom".into(),
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Database {
    pub posts: Vec<Post>,
    pub media: BTreeMap<String, MediaItem>,
    #[serde(skip_serializing_if = "is")]
    pub accounts: BTreeMap<String, Account>,
    pub settings: Settings,
}

impl Database {
    pub fn post(&self, id: &str) -> Option<&Post> {
        self.posts.iter().find(|p| p.id == id)
    }
    pub fn post_mut(&mut self, id: &str) -> Option<&mut Post> {
        self.posts.iter_mut().find(|p| p.id == id)
    }
    pub fn connected(&self, p: Platform) -> bool {
        self.accounts.contains_key(p.id())
    }
    pub fn items<'a>(&'a self, post: &'a Post) -> impl Iterator<Item = &'a MediaItem> {
        post.media.iter().filter_map(|id| self.media.get(id))
    }
}

/// Something went wrong, in words that can be shown to the user as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Problem {
    pub message: String,
    /// Try again in a moment: the post is on its way right now.
    pub busy: bool,
    /// Trying again by itself is safe, because nothing was published.
    pub retry: bool,
    /// The saved sign-in no longer works.
    pub reconnect: bool,
    /// The platform has already published it.
    pub live: bool,
}
pub type Res<T> = Result<T, Problem>;

impl Problem {
    pub fn new(message: impl Into<String>) -> Self {
        Problem { message: message.into(), ..Default::default() }
    }
    pub fn retry(message: impl Into<String>) -> Self {
        Problem { retry: true, ..Self::new(message) }
    }
    pub fn reconnect(message: impl Into<String>) -> Self {
        Problem { reconnect: true, ..Self::new(message) }
    }
}
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
pub fn fail<T>(message: impl Into<String>) -> Res<T> {
    Err(Problem::new(message))
}

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 3_600_000;
pub const DAY: i64 = 86_400_000;

thread_local! {
    /// Shortens waiting times in tests. Always 1 in the app.
    pub static SCALE: Cell<f64> = const { Cell::new(1.0) };
    pub static POLL: Cell<f64> = const { Cell::new(5000.0) };
}
pub fn scaled(ms: i64) -> i64 {
    (ms as f64 * SCALE.get()) as i64
}
pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

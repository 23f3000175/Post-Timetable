use crate::engine::Engine;
use crate::models::*;
use crate::rules::Platform;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlertKind {
    Missed,
    ToSet,
    Lost,
    Remind,
    Failed,
}
impl AlertKind {
    const ALL: [AlertKind; 5] = [AlertKind::Missed, AlertKind::ToSet, AlertKind::Lost, AlertKind::Remind, AlertKind::Failed];
}

#[derive(Clone)]
pub struct Alert {
    pub kind: AlertKind,
    pub title: String,
    pub body: String,
    /// What the button that posts right away says.
    pub action: Option<&'static str>,
    pub posts: Vec<String>,
}

pub trait AlertView {
    fn show(&self, alert: Alert);
    fn close(&self, kind: AlertKind);
}

/// Decides when to alert. Each kind alerts once for every new set of posts, and closes when nothing is left.
pub struct Alerts<V: AlertView> {
    engine: Engine,
    pub view: V,
    known: RefCell<BTreeMap<AlertKind, Vec<String>>>,
}

impl<V: AlertView> Alerts<V> {
    pub fn new(engine: Engine, view: V) -> Self {
        Alerts { engine, view, known: RefCell::default() }
    }

    pub fn update(&self) {
        for kind in AlertKind::ALL {
            let (ids, alert) = {
                let db = self.engine.db();
                let posts: Vec<&Post> = db.posts.iter().filter(|p| !p.draft && counts(p, kind, &db)).collect();
                let ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
                let known = self.known.borrow();
                let old = known.get(&kind).map(Vec::as_slice).unwrap_or(&[]);
                let alert = if ids.iter().any(|id| !old.contains(id)) {
                    Some(Some(make(kind, &posts)))
                } else if !old.is_empty() && ids.is_empty() {
                    Some(None)
                } else {
                    None
                };
                (ids, alert)
            };
            self.known.borrow_mut().insert(kind, ids);
            match alert {
                Some(Some(a)) => self.view.show(a),
                Some(None) => self.view.close(kind),
                None => {}
            }
        }
    }
}

fn counts(p: &Post, kind: AlertKind, db: &Database) -> bool {
    match kind {
        AlertKind::Lost => is_lost(p, db),
        AlertKind::Missed => p.any(Status::Missed),
        AlertKind::ToSet => p.targets.values().any(|t| t.status == Status::ToSet && !t.quiet),
        AlertKind::Remind => p.any(Status::Remind),
        AlertKind::Failed => p.any(Status::Failed),
    }
}

fn make(kind: AlertKind, posts: &[&Post]) -> Alert {
    let n = posts.len();
    let mut body = posts.iter().take(4).map(|p| title_of(p)).collect::<Vec<_>>().join("\n");
    if n > 4 {
        body += &format!("\nand {} more", n - 4);
    }
    let on = |s: Status| posts[0].ordered().filter(|(_, t)| t.status == s).map(|(p, _)| p.title()).collect::<Vec<_>>().join(", ");
    let (one, many) = match kind {
        AlertKind::Missed => ("A post is late. Post it now?".into(), format!("{n} posts are late. Post them now?")),
        AlertKind::Lost => ("A scheduled post's file is missing".into(), format!("{n} scheduled posts have missing files")),
        AlertKind::ToSet => (format!("Schedule a post on {}", on(Status::ToSet)), format!("{n} posts are ready to schedule")),
        AlertKind::Remind => (format!("Time to post on {}", on(Status::Remind)), format!("{n} posts are ready for you to post")),
        AlertKind::Failed => (format!("A post didn't go out on {}", on(Status::Failed)), format!("{n} posts didn't go out")),
    };
    Alert {
        kind,
        title: if n == 1 { one } else { many },
        body,
        action: (kind == AlertKind::Missed).then_some(if n == 1 { "Post now" } else { "Post all now" }),
        posts: posts.iter().map(|p| p.id.clone()).collect(),
    }
}

/// The first line of a post, for lists and alerts.
pub fn title_of(p: &Post) -> String {
    let full = |s: Option<&str>| s.filter(|s| !s.is_empty()).map(str::to_string);
    let t = full(p.on(Platform::YouTube).and_then(|t| t.title.as_deref())).or_else(|| full(Some(&p.caption))).or_else(|| p.ordered().find_map(|(_, t)| full(t.text.as_deref()))).unwrap_or_default();
    match t.trim().lines().next().unwrap_or("").trim() {
        "" => "Untitled post".into(),
        line => line.into(),
    }
}

/// A file is missing and the post still needs it.
pub fn is_lost(p: &Post, db: &Database) -> bool {
    db.items(p).any(|m| m.missing) && p.targets.values().any(|t| !matches!(t.status, Status::Posted | Status::Failed | Status::Handed))
}

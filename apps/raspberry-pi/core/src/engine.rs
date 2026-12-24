//! Checks the timetable and sends whatever is due.

use crate::meta::{self, Page};
use crate::models::*;
use crate::rules::{self, Platform, Reach, Way};
use crate::store::{Store, new_id};
use crate::web::Connectivity;
use crate::{spawn, x, youtube};
use std::cell::{Cell, Ref, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;

/// What the user entered in the editor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostEdit {
    pub caption: String,
    pub media: Vec<String>,
    pub targets: BTreeMap<String, Target>,
    pub time: Option<i64>,
    pub draft: bool,
}

#[derive(Clone)]
pub struct Engine(Rc<Inner>);

pub struct Inner {
    pub store: Rc<Store>,
    pub net: Rc<Connectivity>,
    /// Being sent or checked right now.
    active: RefCell<HashSet<(String, Platform)>>,
    checking_files: Cell<bool>,
    /// Nothing is sent while this is off: the computer's clock may be wrong.
    pub clock_right: Cell<bool>,
    ticked: RefCell<Rc<dyn Fn()>>,
}
impl Deref for Engine {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

const RETRY_AFTER: [i64; 3] = [MINUTE, 5 * MINUTE, 15 * MINUTE];

enum Job {
    Send(Option<i64>),
    Amend,
    Confirm,
}

impl Engine {
    pub fn new(store: Store) -> Engine {
        let store = Rc::new(store);
        let s = store.clone();
        Engine(Rc::new(Inner { store, net: Connectivity::new(move || s.announce()), active: RefCell::default(), checking_files: false.into(), clock_right: true.into(), ticked: RefCell::new(Rc::new(|| ())) }))
    }
    /// Runs after each check, so alerts can be updated.
    pub fn on_tick(&self, f: impl Fn() + 'static) {
        *self.ticked.borrow_mut() = Rc::new(f);
    }
    fn announce_tick(&self) {
        let f = self.ticked.borrow().clone();
        f();
    }

    pub fn db(&self) -> Ref<'_, Database> {
        self.store.db()
    }
    pub fn connected(&self, p: Platform) -> bool {
        self.db().connected(p)
    }
    pub fn way(&self, p: Platform, t: &Target) -> Way {
        let db = self.db();
        rules::way(p, t, &db.settings, db.connected(p))
    }
    pub fn reach(&self, p: Platform, time: i64) -> Reach {
        let db = self.db();
        rules::reach(p, time, &db.settings, db.connected(p), now())
    }
    pub fn opens_at(&self, p: Platform, time: i64) -> i64 {
        let db = self.db();
        rules::opens_at(p, time, &db.settings, db.connected(p))
    }
    /// Something is being sent or checked.
    pub fn is_working(&self) -> bool {
        !self.active.borrow().is_empty()
    }

    fn save_and_tick(&self) {
        self.store.save();
        self.tick();
    }
    fn change<R>(&self, id: &str, p: Platform, f: impl FnOnce(&mut Target) -> R) -> Option<R> {
        self.store.edit().post_mut(id)?.targets.get_mut(p.id()).map(f)
    }

    pub fn start(&self) {
        for t in self.store.edit().posts.iter_mut().flat_map(|p| p.targets.values_mut()).filter(|t| t.status == Status::Sending) {
            t.status = Status::Failed;
            t.error = Some("The app closed while this was being sent. Look on the platform first, and only try again if the post isn't there.".into());
        }
        self.store.drop_unused_media(DAY);
        self.save_and_tick();
        self.housekeeping();
    }

    /// Once a minute.
    pub fn housekeeping(&self) {
        let me = self.clone();
        spawn(async move { me.check_files().await });
        let hours = self.db().settings.delete_after_hours;
        self.store.delete_spent(hours);
        self.store.drop_unused_media(DAY);
    }

    /// Make sure files that are still needed haven't gone missing.
    async fn check_files(&self) {
        if self.checking_files.replace(true) {
            return;
        }
        let mut seen = HashSet::new();
        let needed: Vec<String> = self.db().posts.iter().filter(|p| p.draft || !p.is_done()).flat_map(|p| p.media.clone()).filter(|id| seen.insert(id.clone())).collect();
        let mut changed = false;
        for id in needed {
            let Some(m) = self.db().media.get(&id).filter(|m| m.path.is_some()).cloned() else { continue };
            // A full search takes a while, so do it when the file goes missing and then every half hour.
            let search = !m.missing || now() - m.searched > scaled(30 * MINUTE);
            let found = self.store.locate(&m, search).await;
            changed |= self.note_place(&m, found, search);
        }
        if changed {
            self.store.save();
        }
        self.checking_files.set(false);
    }
    /// Saves where a file is now, or that it's missing. Says whether anything changed.
    fn note_place(&self, was: &MediaItem, found: Option<MediaItem>, searched: bool) -> bool {
        let mut db = self.store.edit();
        let Some(m) = db.media.get_mut(&was.id) else { return false };
        match found {
            Some(f) => {
                (m.path, m.name, m.size, m.mtime, m.sig, m.missing) = (f.path, f.name, f.size, f.mtime, f.sig, false);
            }
            None => {
                m.missing = true;
                if searched {
                    m.searched = now();
                }
            }
        }
        MediaItem { searched: 0, ..m.clone() } != MediaItem { searched: 0, ..was.clone() }
    }

    fn must_ask(&self, by: i64) -> bool {
        let db = self.db();
        let s = &db.settings;
        // Anything sooner than two minutes counts as on time.
        by > scaled(2 * MINUTE) && (s.when_offline == "ask" || (s.grace_minutes > 0 && by > s.grace_minutes * MINUTE))
    }
    /// The answer when it's known. Checks the timetable again once it is.
    fn online(&self) -> Option<bool> {
        let me = self.clone();
        self.net.online(move || me.tick())
    }

    // ---------- the clock ----------

    pub fn tick(&self) {
        if !self.clock_right.get() {
            return;
        }
        let now = now();
        let mut changed = false;
        let open: Vec<(String, i64, Platform, Target)> = {
            let db = self.db();
            let posts = db.posts.iter().filter(|p| !p.draft && !p.is_done()).filter_map(|p| p.time.map(|time| (p, time)));
            posts.flat_map(|(p, time)| p.ordered().map(move |(k, t)| (p.id.clone(), time, k, t.clone()))).collect()
        };
        for (id, time, p, t) in open {
            if self.active.borrow().contains(&(id.clone(), p)) {
                continue;
            }
            let way = self.way(p, &t);
            let mut to = |f: &dyn Fn(&mut Target)| {
                self.change(&id, p, f);
                changed = true;
            };
            match t.status {
                Status::Handed if t.manual => {
                    if time <= now {
                        to(&|t| (t.status, t.posted_at, t.assumed) = (Status::Posted, time, true));
                    }
                }
                Status::ToSet => {
                    if time <= now {
                        to(&|t| t.status = Status::Remind);
                    } else if !t.moved && way != Way::HandSet {
                        to(&|t| t.status = Status::Waiting);
                    }
                }
                Status::Handed => {
                    if t.next_try > now || !(t.stale || now > time) || self.online() != Some(true) {
                        continue;
                    }
                    if t.stale {
                        self.run(&id, p, Job::Amend);
                    } else if now > time + scaled(MINUTE) || t.asap {
                        self.run(&id, p, Job::Confirm);
                    }
                }
                Status::Waiting if t.next_try <= now && time <= now => {
                    if way != Way::App && way != Way::HandOver {
                        to(&|t| t.status = Status::Remind);
                        continue;
                    }
                    let ask = !t.asap && self.must_ask(now - time);
                    // The Pi was off: ask straight away.
                    if ask && !t.held && t.attempts == 0 {
                        to(&|t| t.status = Status::Missed);
                        continue;
                    }
                    match self.online() {
                        None => {}
                        Some(false) => {
                            if !t.held {
                                to(&|t| t.held = true);
                            }
                        }
                        // The internet was down while the app was running: ask now that it's back.
                        Some(true) if ask && t.held => to(&|t| (t.status, t.held) = (Status::Missed, false)),
                        Some(true) => self.run(&id, p, Job::Send(None)),
                    }
                }
                // Too far ahead stays here until the platform's scheduler can take it.
                Status::Waiting if t.next_try <= now && self.reach(p, time) == Reach::Within => match way {
                    Way::HandSet => to(&|t| (t.status, t.quiet) = (Status::ToSet, now - t.edited_at < 15_000)),
                    Way::HandOver if self.online() == Some(true) => self.run(&id, p, Job::Send(Some(time))),
                    _ => {}
                },
                _ => {}
            }
        }
        if changed {
            self.store.save();
        }
        self.announce_tick();
    }

    fn run(&self, id: &str, p: Platform, job: Job) {
        let key = (id.to_string(), p);
        self.active.borrow_mut().insert(key.clone());
        let me = self.clone();
        spawn(async move {
            let id = &key.0;
            let done = match job {
                Job::Send(at) => me.send(id, p, at).await,
                Job::Amend => me.amend(id, p).await,
                Job::Confirm => me.confirm(id, p).await,
            };
            if let Err(e) = done {
                me.stumble(id, p, e).await;
            }
            me.active.borrow_mut().remove(&key);
            me.store.save();
            me.announce_tick();
        });
    }

    async fn stumble(&self, id: &str, p: Platform, e: Problem) {
        // No internet isn't a failed try. Hold the post until the connection is back.
        if e.retry && !self.net.check().await {
            self.change(id, p, |t| {
                (t.held, t.error, t.next_try) = (true, None, 0);
                if t.status == Status::Sending {
                    t.status = Status::Waiting;
                }
            });
            return;
        }
        if e.reconnect
            && let Some(a) = self.store.edit().accounts.get_mut(p.id())
        {
            a.problem = Some(e.message.clone());
        }
        self.change(id, p, |t| {
            t.attempts += 1;
            t.error = Some(e.message);
            match RETRY_AFTER.get(t.attempts - 1).filter(|_| e.retry) {
                Some(wait) => {
                    t.next_try = now() + scaled(*wait);
                    if t.status == Status::Sending {
                        t.status = Status::Waiting;
                    }
                }
                None => t.status = Status::Failed,
            }
        });
    }

    async fn send(&self, id: &str, p: Platform, publish_at: Option<i64>) -> Res<()> {
        self.change(id, p, |t| (t.status, t.held, t.error) = (Status::Sending, false, None));
        // On disk before anything leaves the Pi. After a power cut, the app then knows this one may have gone out.
        self.store.save();
        if self.store.problem.borrow().is_some() {
            return fail("This couldn't be saved on the Pi's storage, so it wasn't sent. Check that the SD card has space, then try again.");
        }
        let post = self.get(id)?;
        let items: Vec<MediaItem> = self.db().items(&post).filter(|m| m.path.is_some()).cloned().collect();
        for m in items {
            let found = self.store.locate(&m, true).await;
            let lost = found.is_none();
            self.note_place(&m, found, true);
            if lost {
                return fail(format!("\"{}\" isn't on this Pi any more. Put it back and try again, or add the file again.", m.name));
            }
        }
        let r = match p {
            Platform::YouTube => youtube::publish(&self.store, &self.net, &post, publish_at).await?,
            Platform::Instagram => meta::publish_instagram(&self.store, &post).await?,
            Platform::X => x::publish(&self.store, &post).await?,
            Platform::Facebook => meta::publish_facebook(&self.store, &post, publish_at).await?,
        };
        if let Some(a) = self.store.edit().accounts.get_mut(p.id()) {
            a.problem = None;
        }
        // The time may have been changed during the upload.
        let time = self.get(id)?.time;
        self.change(id, p, |t| {
            (t.remote_id, t.url, t.video, t.attempts, t.next_try) = (Some(r.id), Some(r.url), r.video, 0, 0);
            if publish_at.is_some() {
                t.status = Status::Handed;
                t.stale |= time != publish_at;
            } else if p == Platform::YouTube && t.visibility() != "private" {
                // Look again shortly: YouTube locks uploads from unaudited projects to private.
                (t.status, t.next_try) = (Status::Handed, now() + scaled(90_000));
            } else {
                (t.status, t.posted_at) = (Status::Posted, now());
            }
        });
        Ok(())
    }

    fn needs(&self, p: Platform) -> Res<()> {
        if self.connected(p) { Ok(()) } else { fail(format!("Reconnect {} in Accounts, so the app can check on this post.", p.title())) }
    }
    fn target(&self, id: &str, p: Platform) -> Res<Target> {
        self.get(id)?.on(p).cloned().ok_or_else(|| Problem::new("That has changed in the meantime."))
    }

    /// Pass a new time or new text on to a platform that already holds the post.
    async fn amend(&self, id: &str, p: Platform) -> Res<()> {
        self.needs(p)?;
        let (post, t) = (self.get(id)?, self.target(id, p)?);
        let time = post.at();
        self.change(id, p, |t| t.stale = false);
        let posted = |t: &mut Target| (t.status, t.posted_at) = (Status::Posted, now());
        let done = async {
            if p == Platform::YouTube {
                let later = time > now() + MINUTE;
                youtube::update(&self.store, &post, later.then_some(time)).await?;
                if !later {
                    self.change(id, p, posted);
                }
            } else if !t.redo && self.reach(p, time) == Reach::Within {
                meta::move_scheduled(&self.store, &t, time).await?;
            } else {
                // Take it back. It is handed over again, or posted from here, when it's time.
                meta::unschedule(&self.store, &t).await?;
                self.change(id, p, |t| (t.status, t.remote_id, t.url, t.redo, t.stale) = (Status::Waiting, None, None, false, false));
                self.set_beyond(id);
            }
            Ok(())
        };
        match done.await {
            Ok(()) => self.change(id, p, |t| (t.error, t.attempts) = (None, 0)),
            Err(Problem { live: true, .. }) => self.change(id, p, |t| {
                posted(t);
                t.error = None;
            }),
            Err(e) => {
                self.change(id, p, |t| t.stale = true);
                return Err(e);
            }
        };
        Ok(())
    }

    async fn confirm(&self, id: &str, p: Platform) -> Res<()> {
        self.needs(p)?;
        let t = self.target(id, p)?;
        let privacy = if p == Platform::YouTube { youtube::privacy(&self.store, t.remote_id.as_deref().unwrap_or("")).await? } else { None };
        let live = if p == Platform::YouTube { privacy.as_deref() == Some(t.visibility()) } else { meta::is_live(&self.store, &t).await? };
        let late = now() >= self.get(id)?.at() + scaled(15 * MINUTE);
        self.change(id, p, |t| {
            if live {
                (t.status, t.posted_at, t.error) = (Status::Posted, now(), None);
            } else if !t.asap && !late {
                // Platforms can be a few minutes late.
                t.next_try = now() + scaled(2 * MINUTE);
            } else {
                t.status = Status::Failed;
                t.error = Some(
                    match (p, &privacy) {
                        (Platform::Facebook, _) => "Facebook has this post but hasn't published it. Open Meta Business Suite to see why.",
                        (_, Some(_)) => "YouTube has the video but kept it private. That happens until Google has audited your API project. Open it in YouTube Studio and change it there.",
                        _ => "The video is no longer on YouTube.",
                    }
                    .into(),
                );
            }
        });
        Ok(())
    }

    async fn take_back(&self, p: Platform, t: &Target) -> Res<()> {
        self.needs(p)?;
        if p == Platform::YouTube { youtube::hold(&self.store, t.remote_id.as_deref().unwrap_or("")).await } else { meta::unschedule(&self.store, t).await }
    }

    // ---------- what the user does ----------

    fn get(&self, id: &str) -> Res<Post> {
        self.db().post(id).cloned().ok_or_else(|| Problem::new("That post no longer exists."))
    }

    fn free(post: &Post) -> Res<()> {
        let busy = |m: &str| Err(Problem { busy: true, ..Problem::new(m) });
        if post.is_busy() {
            return busy("This post is being sent right now. Try again in a moment.");
        }
        // The platform is releasing it about now, so changes would come too late.
        if post.targets.values().any(|t| t.status == Status::Handed && !t.manual) && post.at() <= now() + MINUTE {
            return busy("This post is going out right now. Try again in a few minutes.");
        }
        Ok(())
    }

    pub async fn create(&self, edit: PostEdit) -> Res<String> {
        let post = Post { id: new_id(), created_at: now(), draft: true, ..Default::default() };
        let id = post.id.clone();
        let post = self.apply(post, edit).await?;
        self.store.edit().posts.push(post);
        self.save_and_tick();
        Ok(id)
    }

    pub async fn update(&self, id: &str, edit: PostEdit) -> Res<()> {
        let post = self.apply(self.get(id)?, edit).await?;
        self.put(post);
        self.store.drop_unused_media(HOUR);
        self.save_and_tick();
        Ok(())
    }

    /// Works out the changed post. Only taking it off a platform happens straight away.
    async fn apply(&self, mut post: Post, edit: PostEdit) -> Res<Post> {
        Self::free(&post)?;
        let items: Vec<Option<MediaItem>> = edit.media.iter().map(|id| self.db().media.get(id).cloned()).collect();
        if items.iter().any(|m| m.as_ref().is_none_or(|m| m.gone > 0)) {
            return fail("A photo or video in this post has been deleted from the app. Remove it here and add it again.");
        }
        // Platforms that already have the file don't need it again. Facebook does, if the post changes.
        let uses = |p: Platform| edit.targets.contains_key(p.id()) && post.on(p).is_none_or(|o| !(o.is_posted() || o.manual || (p == Platform::YouTube && o.is_held())));
        if !edit.draft
            && Platform::ALL.into_iter().any(uses)
            && let Some(m) = items.iter().flatten().find(|m| m.path.as_ref().is_some_and(|p| !std::path::Path::new(p).exists()))
        {
            return fail(format!("\"{}\" isn't on this Pi any more. Put it back, or remove it here and add it again.", m.name));
        }
        let swapped = edit.media != post.media;
        if swapped && edit.targets.contains_key("youtube") && post.on(Platform::YouTube).is_some_and(Target::is_held) {
            return fail("YouTube already has this video, so the file can't be swapped. Turn off YouTube for this post, or make a new post.");
        }

        let mut next = merged(&post, &edit);
        if next.draft {
            if let Some(p) = Platform::ALL.into_iter().find(|p| next.on(*p).is_some() && post.on(*p).is_some_and(|o| o.is_held() || o.manual)) {
                return fail(format!("{0} already has this post, so it can't go back to being a draft. Turn off {0} first.", p.title()));
            }
        } else {
            if next.targets.is_empty() {
                return fail("Pick at least one place to post.");
            }
            let Some(time) = next.time else { return fail("Pick a date and time.") };
            let mut open = next.clone();
            open.targets.retain(|_, t| !t.is_posted());
            if !open.targets.is_empty() && time < now() - MINUTE {
                return fail("That time has already passed.");
            }
            let db = self.db();
            if let Some((p, e)) = rules::check(&open, &db.media, &db.settings).into_iter().find_map(|(p, mut f)| (!f.errors.is_empty()).then(|| (p, f.errors.remove(0)))) {
                return fail(format!("{}: {e}", p.title()));
            }
        }

        // Take it off platforms that were turned off, before anything changes here.
        let drop: Vec<Platform> = Platform::ALL.into_iter().filter(|p| post.on(*p).is_some_and(Target::is_held) && next.on(*p).is_none()).collect();
        if !drop.is_empty() {
            for p in drop {
                self.take_back(p, post.on(p).unwrap()).await?;
                if let Some(o) = self.store.edit().post_mut(&post.id) {
                    o.targets.remove(p.id());
                }
                self.store.save();
                post = self.get(&post.id)?;
            }
            Self::free(&post)?;
            next = merged(&post, &edit);
        }

        let moved = post.time != next.time;
        let rewritten: HashSet<Platform> = Platform::ALL.into_iter().filter(|p| swapped || (post.on(*p).is_some() && next.on(*p).is_some() && post.text_for(*p) != next.text_for(*p))).collect();
        self.rearm(&mut next, moved, &rewritten);
        Ok(next)
    }

    /// Posts further ahead than the platform allows: remember who should publish them.
    fn beyond_for(db: &Database, post: &Post, p: Platform, t: &Target) -> Option<String> {
        let (s, on) = (&db.settings, db.connected(p));
        let far = post.time.is_some_and(|time| !t.by_hand && rules::by_platform(p, t, s, on) && rules::reach(p, time, s, on, now()) == Reach::Beyond);
        far.then(|| t.beyond_pick.clone().unwrap_or_else(|| s.beyond.clone()))
    }
    fn mark_beyond(db: &Database, post: &mut Post) {
        for p in Platform::ALL {
            if let Some(t) = post.on(p).filter(|t| t.status == Status::Waiting) {
                let b = Self::beyond_for(db, post, p, t);
                post.targets.get_mut(p.id()).unwrap().beyond = b;
            }
        }
    }
    fn set_beyond(&self, id: &str) {
        let Ok(mut post) = self.get(id) else { return };
        Self::mark_beyond(&self.db(), &mut post);
        if let Some(p) = self.store.edit().post_mut(id) {
            *p = post;
        }
    }

    /// After an edit or a new time, everything that hasn't gone out gets a fresh start.
    fn rearm(&self, post: &mut Post, moved: bool, rewritten: &HashSet<Platform>) {
        for p in Platform::ALL {
            let Some(t) = post.targets.get_mut(p.id()).filter(|t| !t.is_posted() && t.status != Status::Sending) else { continue };
            let rewrote = rewritten.contains(&p);
            (t.attempts, t.next_try, t.error, t.asap, t.held, t.edited_at) = (0, 0, None, false, false, now());
            if t.has_remote() {
                // YouTube takes every change. Facebook takes a new time, but other changes mean handing it over again.
                t.status = Status::Handed;
                t.stale |= p == Platform::YouTube || moved || rewrote;
                t.redo |= p == Platform::Facebook && rewrote;
            } else if t.manual || t.moved {
                if moved || rewrote {
                    (t.status, t.manual, t.moved, t.quiet) = (Status::ToSet, false, true, true);
                }
            } else {
                t.status = Status::Waiting;
            }
        }
        Self::mark_beyond(&self.db(), post);
    }

    pub async fn delete(&self, id: &str) -> Res<()> {
        let post = self.get(id)?;
        Self::free(&post)?;
        for (p, t) in post.ordered().filter(|(_, t)| t.is_held() && t.status == Status::Handed) {
            self.take_back(p, t).await?;
            if let Some(o) = self.store.edit().post_mut(id) {
                o.targets.remove(p.id());
            }
            self.store.save();
        }
        self.store.edit().posts.retain(|p| p.id != id);
        self.store.drop_unused_media(HOUR);
        self.save_and_tick();
        Ok(())
    }

    pub fn reschedule(&self, moves: &[(String, i64)]) -> Res<()> {
        if moves.is_empty() {
            return fail("Nothing to move.");
        }
        let mut todo = vec![];
        for (id, time) in moves {
            let post = self.get(id)?;
            if *time < now() - MINUTE {
                return fail("That time has already passed.");
            }
            if post.draft {
                return fail("Open the draft to schedule it.");
            }
            if post.targets.values().all(Target::is_posted) {
                return fail("That post has already gone out. Duplicate it to post it again.");
            }
            // Before its time, only an early hand-over can be running, and that copes with a new time.
            if post.at() <= now() || !post.is_busy() {
                Self::free(&post)?;
            }
            todo.push((post, *time));
        }
        for (mut post, time) in todo {
            let moved = post.time != Some(time);
            post.time = Some(time);
            self.rearm(&mut post, moved, &HashSet::new());
            self.put(post);
        }
        self.save_and_tick();
        Ok(())
    }
    fn put(&self, post: Post) {
        if let Some(p) = self.store.edit().post_mut(&post.id) {
            *p = post;
        }
    }

    pub fn post_now(&self, id: &str) -> Res<()> {
        let mut post = self.get(id)?;
        if post.draft {
            return fail("Schedule the draft first.");
        }
        Self::free(&post)?;
        post.time = Some(now());
        self.rearm(&mut post, true, &HashSet::new());
        for t in post.targets.values_mut() {
            t.asap = true;
        }
        self.put(post);
        self.save_and_tick();
        Ok(())
    }

    /// Changes one platform of a post, if it is still in one of these states.
    fn on(&self, id: &str, p: Platform, allowed: &[Status], f: impl FnOnce(&mut Target)) -> Res<()> {
        let t = self.target(id, p)?;
        if !allowed.contains(&t.status) {
            return fail("That has changed in the meantime.");
        }
        self.change(id, p, f);
        Ok(())
    }

    pub fn try_again(&self, id: &str, p: Platform) -> Res<()> {
        let due = self.get(id)?.at() <= now();
        self.on(id, p, &[Status::Failed, Status::Missed, Status::Remind], |t| {
            t.status = if t.has_remote() { Status::Handed } else { Status::Waiting };
            (t.attempts, t.next_try, t.error, t.asap, t.held) = (0, 0, None, due, false);
        })?;
        self.save_and_tick();
        Ok(())
    }

    pub fn mark_posted(&self, id: &str, p: Platform) -> Res<()> {
        self.on(id, p, &[Status::Waiting, Status::Handed, Status::ToSet, Status::Remind, Status::Missed, Status::Failed], |t| (t.status, t.posted_at, t.error) = (Status::Posted, now(), None))?;
        self.save_and_tick();
        Ok(())
    }

    /// "I've scheduled it": it now sits in the platform's own scheduler.
    pub fn mark_placed(&self, id: &str, p: Platform) -> Res<()> {
        let beyond = self.reach(p, self.get(id)?.at()) == Reach::Beyond;
        self.on(id, p, &[Status::ToSet], |t| {
            // Moved too far ahead: it was removed from there, so keep it here for now.
            if t.moved && beyond {
                t.status = Status::Waiting
            } else {
                (t.status, t.manual) = (Status::Handed, true)
            }
            t.moved = false;
        })?;
        self.set_beyond(id);
        self.save_and_tick();
        Ok(())
    }

    pub fn mark_not_placed(&self, id: &str, p: Platform) -> Res<()> {
        if !self.target(id, p)?.manual {
            return fail("Nothing to change.");
        }
        self.on(id, p, &[Status::Handed], |t| (t.status, t.manual, t.quiet) = (Status::ToSet, false, true))?;
        self.save_and_tick();
        Ok(())
    }

    /// The answer to "post it now?". Only touches posts that are still waiting for one.
    pub fn post_late(&self, ids: &[String]) {
        for t in self.store.edit().posts.iter_mut().filter(|p| ids.contains(&p.id)).flat_map(|p| p.targets.values_mut()).filter(|t| t.status == Status::Missed) {
            (t.status, t.asap, t.held, t.attempts, t.next_try, t.error) = (Status::Waiting, true, false, 0, 0, None);
        }
        self.save_and_tick();
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.store.edit().settings);
        let mut posts = self.db().posts.clone();
        for post in posts.iter_mut().filter(|p| !p.draft) {
            Self::mark_beyond(&self.db(), post);
        }
        self.store.edit().posts = posts;
        self.save_and_tick();
        let hours = self.db().settings.delete_after_hours;
        self.store.delete_spent(hours);
    }

    pub fn connect(&self, p: Platform, a: Account) {
        self.store.edit().accounts.insert(p.id().into(), a);
        self.save_and_tick();
    }
    pub fn disconnect(&self, p: Platform) {
        self.store.edit().accounts.remove(p.id());
        self.save_and_tick();
    }

    pub fn use_page(&self, g: &Page) {
        let a = Account { token: Some(g.token.clone()), connected_at: now(), ..Default::default() };
        {
            let mut db = self.store.edit();
            db.accounts.insert("facebook".into(), Account { label: g.name.clone(), page_id: Some(g.id.clone()), ..a.clone() });
            match &g.instagram_id {
                Some(id) => db.accounts.insert("instagram".into(), Account { label: format!("@{}", g.instagram_name.as_deref().unwrap_or("")), ig_id: Some(id.clone()), ..a }),
                None => db.accounts.remove("instagram"),
            };
        }
        self.save_and_tick();
    }
}

/// The post with the user's changes. What has already gone out stays as it is.
fn merged(post: &Post, edit: &PostEdit) -> Post {
    let choice = |v: &Option<String>| v.clone().filter(|v| v == "app" || v == "platform");
    let mut targets = BTreeMap::new();
    for p in Platform::ALL {
        let old = post.on(p);
        if let Some(o) = old.filter(|o| o.is_posted()) {
            targets.insert(p.id().to_string(), o.clone());
            continue;
        }
        let Some(want) = edit.targets.get(p.id()) else { continue };
        let mut t = old.cloned().unwrap_or_default();
        t.text = want.text.clone();
        if old.is_none_or(|o| !o.is_held() && !o.manual) {
            t.by_hand = want.by_hand;
            t.via = choice(&want.via);
        }
        t.beyond_pick = choice(&want.beyond_pick);
        if p == Platform::YouTube {
            t.title = Some(want.title.clone().unwrap_or_default());
            t.tags = Some(want.tags.clone().unwrap_or_default());
            t.kids = want.kids;
            t.category = Some(want.category.clone().filter(|c| c.parse::<u32>().is_ok()).unwrap_or_else(|| "22".into()));
            t.privacy = Some(want.privacy.clone().filter(|v| v == "unlisted" || v == "private").unwrap_or_else(|| "public".into()));
        }
        targets.insert(p.id().to_string(), t);
    }
    Post { id: post.id.clone(), created_at: post.created_at, caption: edit.caption.clone(), media: edit.media.clone(), targets, time: edit.time, draft: edit.draft }
}

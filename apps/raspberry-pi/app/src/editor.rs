//! The panel for writing and changing one post.

use crate::adder;
use crate::app::Ui;
use crate::kit::*;
use crate::rail::actions;
use crate::words;
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike};
use core_engine::rules;
use core_engine::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// The post as the user has it now.
struct Draft {
    edit: PostEdit,
    start: PostEdit,
    when: NaiveDateTime,
    /// Which text is being edited: None is the shared one.
    tab: Option<Platform>,
    adding: Vec<String>,
    /// A save was tried, so say everything that's missing.
    tried: bool,
    busy: bool,
    really_post: bool,
    really_delete: bool,
    error: Option<String>,
}

pub struct Editor {
    ui: Ui,
    id: Option<String>,
    d: RefCell<Draft>,
    pub layer: RefCell<Option<gtk::Widget>>,
    track: gtk::Box,
    places: gtk::Box,
    files: gtk::Box,
    tabs: gtk::Box,
    typing: gtk::TextView,
    counts: gtk::Box,
    youtube: gtk::Box,
    when: gtk::Box,
    beyond: gtk::Box,
    problems: gtk::Box,
    foot: gtk::Box,
    scroller: gtk::ScrolledWindow,
    /// The app itself is putting text in the box.
    loading: Cell<bool>,
    chooser: RefCell<Option<gtk::FileChooserNative>>,
}

const CATEGORIES: [(&str, &str); 12] = [
    ("22", "People and blogs"),
    ("1", "Film and animation"),
    ("20", "Gaming"),
    ("24", "Entertainment"),
    ("23", "Comedy"),
    ("27", "Education"),
    ("28", "Science and technology"),
    ("26", "How-to and style"),
    ("10", "Music"),
    ("17", "Sports"),
    ("19", "Travel"),
    ("25", "News"),
];

fn at(d: NaiveDate, h: u32) -> NaiveDateTime {
    d.and_time(NaiveTime::from_hms_opt(h, 0, 0).unwrap_or_default())
}
/// At least an hour from now, and not in the night.
fn good_time(day: Option<NaiveDate>, hour: Option<u32>) -> NaiveDateTime {
    let now = Local::now().naive_local();
    let mut t = at(now.date(), now.hour()) + TimeDelta::hours(2);
    if t.hour() >= 22 {
        t = at(words::plus(t.date(), 1), 9);
    }
    if t.hour() < 9 {
        t = at(t.date(), 9);
    }
    let Some(day) = day else { return t };
    let wish = at(day, hour.unwrap_or(18));
    if wish > if hour.is_none() { t } else { now } {
        wish
    } else if hour.is_none() {
        t
    } else {
        // The hour that is running now: a few minutes from now.
        at(now.date(), now.hour()) + TimeDelta::minutes(now.minute() as i64 / 5 * 5 + 10)
    }
}
fn fresh(p: Platform) -> Target {
    let mut t = Target::default();
    if p == Platform::YouTube {
        (t.title, t.tags, t.category, t.privacy) = (Some(String::new()), Some(String::new()), Some("22".into()), Some("public".into()));
    }
    t
}
fn section(to: &gtk::Box, name: &str, content: &[&gtk::Widget]) -> gtk::Box {
    let b = column(8);
    b.append(&text(name, "b"));
    for c in content {
        b.append(*c);
    }
    to.append(&b);
    b
}

impl Editor {
    pub fn open(ui: &Ui, post: Option<Post>, copy: bool, day: Option<NaiveDate>, hour: Option<u32>) {
        let (edit, when) = {
            let db = ui.engine.db();
            let mut e = PostEdit::default();
            if let Some(p) = &post {
                e.caption = p.caption.clone();
                e.media = p.media.iter().filter(|id| !copy || db.media.get(*id).is_some_and(|m| m.gone == 0)).cloned().collect();
                for (k, x) in p.ordered() {
                    let t = Target { text: x.text.clone(), by_hand: x.by_hand, via: x.via.clone(), beyond_pick: x.beyond_pick.clone().filter(|_| !copy), title: x.title.clone(), tags: x.tags.clone(), category: x.category.clone(), privacy: x.privacy.clone(), kids: x.kids, ..Default::default() };
                    e.targets.insert(k.id().into(), t);
                }
            } else {
                let last = db.posts.last();
                for p in Platform::ALL.into_iter().filter(|p| last.map_or(db.connected(*p), |l| l.on(*p).is_some())) {
                    e.targets.insert(p.id().into(), fresh(p));
                }
            }
            (e, post.as_ref().filter(|_| !copy).and_then(|p| p.time).map(words::local).unwrap_or_else(|| good_time(day, hour)))
        };
        let mut start = edit.clone();
        start.time = Some(words::ms(when));
        let edit = start.clone();

        let layer = row(0);
        let ed = Rc::new(Editor {
            ui: ui.clone(),
            id: post.as_ref().filter(|_| !copy).map(|p| p.id.clone()),
            d: Draft { edit, start, when, tab: None, adding: vec![], tried: false, busy: false, really_post: false, really_delete: false, error: None }.into(),
            layer: Some(layer.clone().upcast()).into(),
            track: column(6),
            places: column(8),
            files: column(8),
            tabs: row(4),
            typing: gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).build(),
            counts: wrap(12),
            youtube: column(12),
            when: column(8),
            beyond: column(8),
            problems: column(6),
            foot: column(10),
            scroller: gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build(),
            loading: false.into(),
            chooser: None.into(),
        });

        // The page behind it is dimmed, and a click there closes the editor.
        let e = ed.clone();
        let scrim = button("", "scrim", move || e.close());
        scrim.set_hexpand(true);
        scrim.set_valign(gtk::Align::Fill);
        scrim.set_focusable(false);
        say_name(&scrim, "Close the editor");
        layer.append(&scrim);
        let panel = column(0);
        style(&panel, "panel");
        panel.set_size_request(600, -1);
        layer.append(&panel);

        let top = row(0);
        pad(&top, 14, 24);
        let was_draft = post.as_ref().is_none_or(|p| copy || p.draft);
        let name = line(if ed.id.is_none() { "New post" } else if was_draft { "Draft" } else { "Edit post" }, "big");
        name.set_hexpand(true);
        top.append(&name);
        let e = ed.clone();
        let x = button("✕", "flat", move || e.close());
        x.set_tooltip_text(Some("Close (Esc)"));
        top.append(&x);
        panel.append(&top);

        let body = column(20);
        pad(&body, 0, 24);
        body.set_margin_bottom(24);
        body.append(&ed.track);
        section(&body, "Post to", &[ed.places.upcast_ref()]);
        section(&body, "Photos and video", &[ed.files.upcast_ref()]);
        let field = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).min_content_height(130).max_content_height(260).propagate_natural_height(true).child(&ed.typing).build();
        style(&field, "field");
        style(&ed.tabs, "tabs");
        section(&body, "Text", &[ed.tabs.upcast_ref(), field.upcast_ref(), ed.counts.upcast_ref()]);
        body.append(&ed.youtube);
        section(&body, "When", &[ed.when.upcast_ref(), ed.beyond.upcast_ref()]);
        body.append(&ed.problems);
        ed.scroller.set_child(Some(&body));
        panel.append(&ed.scroller);
        style(&ed.foot, "line");
        panel.append(&ed.foot);

        let e = ed.clone();
        ed.typing.buffer().connect_changed(move |b| {
            if !e.loading.get() {
                e.typed(b.text(&b.start_iter(), &b.end_iter(), false).as_str());
            }
        });
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let e = ed.clone();
        drop.connect_drop(move |_, v, _, _| {
            let Ok(list) = v.get::<gdk::FileList>() else { return false };
            e.add(list.files().iter().filter_map(|f| f.path()).collect());
            true
        });
        panel.add_controller(drop);

        ui.editor.replace(Some(ed.clone()));
        ed.show_text();
        ed.show_when();
        ed.show();
        let layer = ed.layer.take().unwrap();
        ui.layer(&ed.layer, &layer);
        if ed.id.is_none() {
            ed.typing.grab_focus();
        } else {
            x.grab_focus();
        }
    }

    // ---------- what is entered ----------

    fn post(&self) -> Option<Post> {
        self.ui.engine.db().post(self.id.as_deref()?).cloned()
    }
    fn is_done(&self) -> bool {
        self.post().is_some_and(|p| p.is_done())
    }
    fn posted(&self, p: Platform) -> bool {
        self.post().is_some_and(|x| x.on(p).is_some_and(Target::is_posted))
    }
    /// Platforms on this post that it hasn't gone out on.
    fn open_ones(&self) -> Vec<Platform> {
        Platform::ALL.into_iter().filter(|p| self.d.borrow().edit.targets.contains_key(p.id()) && !self.posted(*p)).collect()
    }
    fn target(&self, p: Platform) -> Target {
        self.d.borrow().edit.targets.get(p.id()).cloned().unwrap_or_default()
    }
    fn change(&self, p: Platform, f: impl FnOnce(&mut Target)) {
        let mut d = self.d.borrow_mut();
        d.error = None;
        if let Some(t) = d.edit.targets.get_mut(p.id()) {
            f(t);
        }
    }
    fn text_for(&self, p: Option<Platform>) -> String {
        p.and_then(|p| self.target(p).text).unwrap_or_else(|| self.d.borrow().edit.caption.clone())
    }
    fn has_changes(&self) -> bool {
        let d = self.d.borrow();
        !d.adding.is_empty() || d.edit != d.start
    }
    fn findings(&self) -> Vec<(Platform, rules::Findings)> {
        let open = self.open_ones();
        let d = self.d.borrow();
        let targets = d.edit.targets.iter().filter(|(k, _)| open.iter().any(|p| p.id() == *k)).map(|(k, t)| (k.clone(), t.clone())).collect();
        let p = Post { caption: d.edit.caption.clone(), media: d.edit.media.clone(), targets, ..Default::default() };
        let db = self.ui.engine.db();
        rules::check(&p, &db.media, &db.settings)
    }

    fn typed(self: &Rc<Self>, s: &str) {
        let tab = self.d.borrow().tab;
        match tab {
            Some(p) => self.change(p, |t| t.text = Some(s.into())),
            None => {
                let mut d = self.d.borrow_mut();
                d.edit.caption = s.into();
                d.error = None;
            }
        }
        self.show_counts();
        self.show_tabs();
        self.show_problems();
        self.show_foot();
    }
    fn set_when(self: &Rc<Self>, t: NaiveDateTime) {
        {
            let mut d = self.d.borrow_mut();
            d.when = t;
            d.edit.time = Some(words::ms(t));
            d.error = None;
        }
        self.show_beyond();
        self.show_foot();
    }

    // ---------- drawing ----------

    /// Something changed in the timetable while this is open.
    pub fn changed_elsewhere(self: &Rc<Self>) {
        if self.id.is_some() && self.post().is_none() {
            return self.shut();
        }
        self.show_track();
        self.show_places();
        self.show_files();
        self.show_foot();
    }
    fn show(self: &Rc<Self>) {
        self.show_track();
        self.show_places();
        self.show_files();
        self.show_tabs();
        self.show_counts();
        self.show_youtube();
        self.show_beyond();
        self.show_problems();
        self.show_foot();
    }

    /// How the post is doing on each platform.
    fn show_track(self: &Rc<Self>) {
        clear(&self.track);
        let Some(p) = self.post().filter(|p| !p.draft && p.targets.values().any(|t| t.status != Status::Waiting || t.error.is_some() || t.held)) else { return self.track.set_visible(false) };
        self.track.set_visible(true);
        for (k, t) in p.ordered() {
            let c = column(8);
            let r = row(10);
            let badge = code(k, Status::Waiting);
            badge.set_valign(gtk::Align::Start);
            r.append(&badge);
            let how = if matches!(t.status, Status::Failed | Status::Missed) { "small bad" } else if t.is_posted() { "small good" } else { "small dim" };
            r.append(&text(&words::capital(&words::status(&self.ui.engine, &p, k, t)), how));
            c.append(&r);
            let act = wrap(6);
            if actions(&self.ui, &act, &p, k, t) {
                c.append(&act);
            }
            self.track.append(&card("soft", &c));
        }
    }

    fn show_places(self: &Rc<Self>) {
        clear(&self.places);
        let live = self.post().filter(|p| !p.draft);
        let cards: Vec<gtk::Widget> = Platform::ALL
            .into_iter()
            .map(|p| {
                let on = self.d.borrow().edit.targets.contains_key(p.id());
                let posted = self.posted(p);
                let c = column(6);
                let tick = gtk::CheckButton::builder().active(on).sensitive(!posted).build();
                let name = row(7);
                name.set_margin_start(6);
                name.append(&code(p, Status::Waiting));
                name.append(&line(p.title(), "b"));
                tick.set_child(Some(&name));
                let e = Rc::downgrade(self);
                tick.connect_toggled(move |c| {
                    let Some(e) = e.upgrade() else { return };
                    {
                        let mut d = e.d.borrow_mut();
                        d.error = None;
                        if c.is_active() {
                            d.edit.targets.insert(p.id().into(), fresh(p));
                        } else {
                            d.edit.targets.remove(p.id());
                        }
                    }
                    if !c.is_active() && e.d.borrow().tab == Some(p) {
                        e.pick_tab(None);
                    }
                    e.show();
                });
                c.append(&tick);
                let handed = live.as_ref().and_then(|x| x.on(p)).filter(|t| t.status == Status::Handed);
                if posted {
                    c.append(&text("Already posted", "small dim"));
                } else if let (true, Some(t)) = (on, handed) {
                    c.append(&text(&if t.manual { format!("You scheduled it on {}", p.title()) } else { format!("{} has it", words::scheduler(p)) }, "small dim"));
                } else if on {
                    c.append(&self.who(p));
                }
                card(if on { "chosen" } else { "plain" }, &c).upcast()
            })
            .collect();
        for pair in cards.chunks(2) {
            self.places.append(&even(pair, 8));
        }
    }

    /// Who posts it: the app, the platform's scheduler or the user.
    fn who(self: &Rc<Self>, p: Platform) -> gtk::DropDown {
        let on = self.ui.engine.connected(p);
        let t = self.target(p);
        let mut o = vec![];
        if on {
            o.push(("app".to_string(), "Post Timetable posts it".to_string()));
        }
        if !(p == Platform::YouTube && on && t.visibility() != "public") {
            let s = words::scheduler(p);
            o.push(("platform".into(), if on && p.facts().api { s } else { format!("{s}, set by me") }));
        }
        o.push(("hand".into(), "Remind me to post".into()));
        let now = words::who(&self.ui.engine.db(), p, &t);
        let e = Rc::downgrade(self);
        let d = choice(&o, now, move |v| {
            let Some(e) = e.upgrade() else { return };
            let settings = e.ui.engine.db().settings.clone();
            e.change(p, |t| {
                (t.by_hand, t.via) = (false, None);
                // Keep following Settings unless this post really differs from them.
                if v == "hand" && on {
                    t.by_hand = true;
                } else if rules::by_platform(p, t, &settings, on) != (v == "platform") {
                    t.via = Some(if v == "platform" { "platform" } else { "app" }.into());
                }
            });
            e.show_beyond();
            e.show_problems();
            e.show_foot();
        });
        say_name(&d, &format!("Who posts it on {}", p.title()));
        d.set_hexpand(true);
        d
    }

    fn show_files(self: &Rc<Self>) {
        clear(&self.files);
        let done = self.is_done();
        let (media, adding) = {
            let d = self.d.borrow();
            (d.edit.media.clone(), d.adding.clone())
        };
        if !media.is_empty() || !adding.is_empty() {
            let shots = wrap(10);
            for (i, id) in media.iter().enumerate() {
                if let Some(m) = self.ui.engine.db().media.get(id).cloned() {
                    shots.append(&self.shot(i, &m, done));
                }
            }
            for name in &adding {
                let b = column(6);
                style(&b, "shot name");
                b.set_size_request(96, 96);
                let s = gtk::Spinner::builder().spinning(true).height_request(24).build();
                b.append(&s);
                let l = lines(name, 2, "tiny dim");
                l.set_max_width_chars(11);
                b.append(&l);
                shots.append(&b);
            }
            self.files.append(&shots);
        }
        if !done {
            let e = Rc::downgrade(self);
            let pick = button("Drop files here or choose them", "pick", move || {
                if let Some(e) = e.upgrade() {
                    e.choose();
                }
            });
            self.files.append(&pick);
        }
    }

    fn shot(self: &Rc<Self>, i: usize, m: &MediaItem, done: bool) -> gtk::Box {
        let b = column(3);
        b.set_size_request(96, -1);
        match Some(m).filter(|m| m.thumb).and_then(|m| preview(&self.ui.engine.store.thumb_of(&m.id), 96)) {
            Some(p) => {
                p.set_tooltip_text(Some(m.path.as_deref().unwrap_or(&m.name)));
                b.append(&p);
            }
            None => {
                let l = lines(&m.name, 4, "shot name tiny dim");
                l.set_size_request(96, 96);
                l.set_max_width_chars(11);
                l.set_tooltip_text(Some(m.path.as_deref().unwrap_or(&m.name)));
                b.append(&l);
            }
        }
        let state = if m.gone > 0 { "Deleted after posting" } else if m.missing { "File not found" } else if m.path.is_some() { "Your original" } else { "" };
        if !state.is_empty() {
            let l = lines(state, 2, if m.missing && m.gone == 0 { "tiny bad" } else { "tiny dim" });
            l.set_max_width_chars(13);
            b.append(&l);
        }
        if !done {
            let r = row(0);
            let e = Rc::downgrade(self);
            let remove = button("Remove", "link", move || {
                if let Some(e) = e.upgrade() {
                    e.d.borrow_mut().edit.media.remove(i);
                    e.show();
                }
            });
            remove.set_hexpand(true);
            remove.set_halign(gtk::Align::Start);
            r.append(&remove);
            if i > 0 {
                let e = Rc::downgrade(self);
                let up = button("←", "link", move || {
                    if let Some(e) = e.upgrade() {
                        e.d.borrow_mut().edit.media.swap(i, i - 1);
                        e.show();
                    }
                });
                up.set_tooltip_text(Some("Move earlier"));
                r.append(&up);
            }
            b.append(&r);
        }
        b
    }

    fn pick_tab(self: &Rc<Self>, p: Option<Platform>) {
        self.d.borrow_mut().tab = p;
        self.show_text();
        self.show_tabs();
        self.show_counts();
    }
    fn show_text(&self) {
        let tab = self.d.borrow().tab;
        self.loading.set(true);
        self.typing.buffer().set_text(&self.text_for(tab));
        self.loading.set(false);
    }
    fn show_tabs(self: &Rc<Self>) {
        clear(&self.tabs);
        let now = self.d.borrow().tab;
        for p in std::iter::once(None).chain(self.open_ones().into_iter().map(Some)) {
            let name = p.map_or("Everywhere".into(), |p| format!("{}{}", p.title(), if self.target(p).text.is_some() { " *" } else { "" }));
            let e = Rc::downgrade(self);
            self.tabs.append(&button(&name, if p == now { "chosen" } else { "" }, move || {
                if let Some(e) = e.upgrade() {
                    e.pick_tab(p);
                    e.typing.grab_focus();
                }
            }));
        }
    }
    fn show_counts(self: &Rc<Self>) {
        clear(&self.counts);
        let settings = self.ui.engine.db().settings.clone();
        for p in self.open_ones() {
            let (n, max) = (rules::length(p, &self.text_for(Some(p))), rules::limit(p, &settings));
            let l = text(&format!("{} {} / {}", p.facts().code, rules::thousands(n), rules::thousands(max)), if n > max { "small num bad b" } else { "small num dim" });
            l.set_wrap(false);
            self.counts.append(&l);
        }
        let Some(p) = self.d.borrow().tab else { return };
        if self.target(p).text.is_some() {
            let e = Rc::downgrade(self);
            self.counts.append(&button("Use the shared text", "link", move || {
                if let Some(e) = e.upgrade() {
                    e.change(p, |t| t.text = None);
                    e.pick_tab(Some(p));
                    e.show_problems();
                }
            }));
        } else {
            self.counts.append(&text(&format!("Typing here changes {} only.", p.title()), "small dim"));
        }
    }

    fn show_youtube(self: &Rc<Self>) {
        const Y: Platform = Platform::YouTube;
        let want = self.open_ones().contains(&Y);
        self.youtube.set_visible(want);
        if !want {
            return clear(&self.youtube);
        }
        if self.youtube.first_child().is_some() {
            return; // keep the boxes the user may be typing in
        }
        let t = self.target(Y);
        self.youtube.append(&text("YouTube details", "b"));
        let entry = |name: &str, now: &Option<String>, set: fn(&mut Target, String)| {
            let b = column(5);
            b.append(&text(name, "small"));
            let x = gtk::Entry::builder().text(now.as_deref().unwrap_or("")).build();
            say_name(&x, name);
            let e = Rc::downgrade(self);
            x.connect_changed(move |x| {
                if let Some(e) = e.upgrade() {
                    e.change(Y, |t| set(t, x.text().into()));
                    e.show_problems();
                    e.show_foot();
                }
            });
            b.append(&x);
            self.youtube.append(&b);
        };
        entry("Title", &t.title, |t, v| t.title = Some(v));
        entry("Tags, separated by commas", &t.tags, |t, v| t.tags = Some(v));
        let pick = |name: &str, o: Vec<(String, String)>, now: &str, set: fn(&mut Target, String)| -> gtk::Widget {
            let b = column(5);
            b.append(&text(name, "small"));
            let e = Rc::downgrade(self);
            let d = choice(&o, now, move |v| {
                if let Some(e) = e.upgrade() {
                    e.change(Y, |t| set(t, v.into()));
                    e.show_places();
                    e.show_beyond();
                    e.show_foot();
                }
            });
            say_name(&d, name);
            b.append(&d);
            b.upcast()
        };
        let a = pick("Who can see it", options([("public", "Everyone"), ("unlisted", "Anyone with the link"), ("private", "Only me")]), t.visibility(), |t, v| t.privacy = Some(v));
        let b = pick("Category", options(CATEGORIES), t.category.as_deref().unwrap_or("22"), |t, v| t.category = Some(v));
        self.youtube.append(&even(&[a, b], 12));
        let kids = check("This video is made for kids", t.kids);
        let e = Rc::downgrade(self);
        kids.connect_toggled(move |c| {
            if let Some(e) = e.upgrade() {
                e.change(Y, |t| t.kids = c.is_active());
                e.show_foot();
            }
        });
        self.youtube.append(&kids);
    }

    fn show_when(self: &Rc<Self>) {
        clear(&self.when);
        let when = self.d.borrow().when;
        let calendar = gtk::Calendar::new();
        if let Ok(d) = glib::DateTime::from_local(when.year(), when.month() as i32, when.day() as i32, 12, 0, 0.0) {
            calendar.select_day(&d);
        }
        let pop = gtk::Popover::builder().child(&calendar).build();
        let name = |t: NaiveDateTime| words::date(t.date(), "%a %-d %B %Y");
        let date = gtk::MenuButton::builder().label(name(when)).popover(&pop).valign(gtk::Align::Center).build();
        say_name(&date, "Date");
        let e = Rc::downgrade(self);
        let (shown, p) = (date.downgrade(), pop.downgrade());
        calendar.connect_day_selected(move |c| {
            let (Some(e), Some(b)) = (e.upgrade(), shown.upgrade()) else { return };
            let g = c.date();
            let Some(d) = NaiveDate::from_ymd_opt(g.year(), g.month() as u32, g.day_of_month() as u32) else { return };
            let old = e.d.borrow().when;
            if d == old.date() {
                return;
            }
            let t = d.and_time(old.time());
            b.set_label(&name(t));
            e.set_when(t);
            // Turning to another month also picks a day, so only a click inside the month closes it.
            if let Some(p) = p.upgrade().filter(|_| (d.year(), d.month()) == (old.year(), old.month())) {
                p.popdown();
            }
        });

        let hours: Vec<(String, String)> = (0..24).map(|h| (h.to_string(), words::hour(h))).collect();
        let e = Rc::downgrade(self);
        let hour = choice(&hours, &when.hour().to_string(), move |h| {
            if let (Some(e), Ok(h)) = (e.upgrade(), h.parse()) {
                let t = e.d.borrow().when.with_hour(h);
                e.set_when(t.unwrap_or(when));
            }
        });
        say_name(&hour, "Hour");
        let minute = gtk::SpinButton::with_range(0.0, 59.0, 5.0);
        minute.set_wrap(true);
        minute.set_width_chars(2);
        minute.set_valign(gtk::Align::Center);
        minute.connect_output(|s| {
            s.set_text(&format!("{:02}", s.value_as_int()));
            glib::Propagation::Stop
        });
        minute.set_value(when.minute() as f64);
        say_name(&minute, "Minute");
        let e = Rc::downgrade(self);
        minute.connect_value_changed(move |s| {
            if let Some(e) = e.upgrade() {
                let t = e.d.borrow().when.with_minute(s.value_as_int() as u32);
                e.set_when(t.unwrap_or(when));
            }
        });
        let pick = wrap(10);
        pick.append(&date);
        pick.append(&hour);
        let m = row(6);
        m.append(&minute);
        m.append(&text("minutes", "small dim"));
        pick.append(&m);
        self.when.append(&pick);

        let later = wrap(6);
        for (name, by) in [("1 hour later", TimeDelta::hours(1)), ("1 day later", TimeDelta::days(1)), ("1 week later", TimeDelta::weeks(1))] {
            let e = Rc::downgrade(self);
            later.append(&button(name, "", move || {
                if let Some(e) = e.upgrade() {
                    let now = Local::now().naive_local();
                    let from = e.d.borrow().when.max(at(now.date(), now.hour()) + TimeDelta::minutes(now.minute() as i64));
                    e.set_when(from + by);
                    e.show_when();
                }
            }));
        }
        self.when.append(&later);
    }

    /// Platforms whose scheduler can't reach that far: say so and let the user decide.
    fn show_beyond(self: &Rc<Self>) {
        clear(&self.beyond);
        let e = &self.ui.engine;
        let time = words::ms(self.d.borrow().when);
        let settings = e.db().settings.clone();
        for p in self.open_ones() {
            let (t, on) = (self.target(p), e.connected(p));
            if t.by_hand || !rules::by_platform(p, &t, &settings, on) || e.reach(p, time) != Reach::Beyond {
                continue;
            }
            let from = words::day(e.opens_at(p, time));
            let back = match self.post().and_then(|x| x.on(p).cloned()).filter(|t| t.status == Status::Handed) {
                Some(t) if t.manual => " You'll need to delete the one you scheduled there.".into(),
                Some(_) => format!(" It is taken back from {} for now.", p.title()),
                None => String::new(),
            };
            let away = ((time - now()) as f64 / DAY as f64).round();
            let c = column(8);
            c.append(&rich(&format!("*{} takes posts up to {} days ahead.* This one is {away} days away, so the app keeps it until then.{back}", p.title(), rules::days(p, &settings, on)), ""));
            let o = options([
                ("platform", &if on && p.facts().api { format!("On {from}, hand it to {}", words::scheduler(p)) } else { format!("On {from}, ask me to schedule it on {}", p.title()) }),
                ("app", if on { "Keep it here, and Post Timetable posts it at the set time" } else { "Keep it here, and remind me at the set time" }),
            ]);
            let ed = Rc::downgrade(self);
            c.append(&radios(&o, t.beyond_pick.as_deref().unwrap_or(&settings.beyond), move |v| {
                if let Some(e) = ed.upgrade() {
                    e.change(p, |t| t.beyond_pick = Some(v.into()));
                    e.show_foot();
                }
            }));
            self.beyond.append(&card("mark", &c));
        }
    }

    /// Holds back what's missing until something has been entered or a save was tried.
    fn show_problems(self: &Rc<Self>) {
        clear(&self.problems);
        {
            let d = self.d.borrow();
            if !d.tried && d.edit.caption.is_empty() && d.edit.media.is_empty() && self.id.is_none() {
                return;
            }
        }
        for (p, f) in self.findings() {
            for e in f.errors {
                let named = Platform::ALL.iter().any(|p| e.starts_with(&format!("{} ", p.title())));
                self.problems.append(&card("wrong", &text(&if named { e } else { format!("{}: {e}", p.title()) }, "")));
            }
            if self.ui.engine.way(p, &self.target(p)) == Way::App {
                for n in f.notes {
                    self.problems.append(&card("mark", &text(&n, "")));
                }
            }
        }
    }

    fn show_foot(self: &Rc<Self>) {
        clear(&self.foot);
        let inner = column(10);
        pad(&inner, 13, 24);
        let (error, busy, post_now, del) = {
            let d = self.d.borrow();
            (d.error.clone(), d.busy, d.really_post, d.really_delete)
        };
        if let Some(e) = error {
            inner.append(&text(&e, "bad"));
        }
        let post = self.post();
        let (draft, done) = (post.as_ref().is_none_or(|p| p.draft), self.is_done());
        let r = row(8);
        let act = |label: &str, class: &str, f: fn(&Rc<Self>)| {
            let e = Rc::downgrade(self);
            r.append(&button(label, class, move || {
                if let Some(e) = e.upgrade() {
                    f(&e);
                }
            }));
        };
        if !done {
            act(if draft { "Schedule post" } else { "Save changes" }, "go", |e| e.save(false));
        }
        if draft {
            act("Save draft", "", |e| e.save(true));
        } else if !done {
            act(if post_now { "Really post now?" } else { "Post now" }, "", Self::post_now);
        }
        let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        space.set_hexpand(true);
        r.append(&space);
        if busy {
            r.append(&gtk::Spinner::builder().spinning(true).build());
        }
        if post.is_some() {
            act("Duplicate", "", Self::duplicate);
            act(if del { "Really delete?" } else { "Delete" }, "warn", Self::delete);
        }
        r.set_sensitive(!busy);
        inner.append(&r);
        self.foot.append(&inner);
    }

    // ---------- files ----------

    fn choose(self: &Rc<Self>) {
        let c = gtk::FileChooserNative::new(Some("Add photos or a video"), self.ui.parent().as_ref(), gtk::FileChooserAction::Open, Some("Add"), Some("Cancel"));
        c.set_select_multiple(true);
        c.set_modal(true);
        let f = gtk::FileFilter::new();
        f.set_name(Some("Photos and videos"));
        for e in adder::ENDINGS {
            f.add_suffix(e);
        }
        c.add_filter(&f);
        let e = Rc::downgrade(self);
        c.connect_response(move |c, r| {
            let Some(e) = e.upgrade() else { return };
            if r == gtk::ResponseType::Accept {
                e.add(c.files().iter::<gio::File>().flatten().filter_map(|f| f.path()).collect());
            }
            e.chooser.replace(None);
        });
        c.show();
        self.chooser.replace(Some(c));
    }

    pub fn add(self: &Rc<Self>, paths: Vec<PathBuf>) {
        let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.d.borrow_mut().adding.extend(paths.iter().map(name));
        self.d.borrow_mut().error = None;
        self.show_files();
        let e = self.clone();
        spawn(async move {
            for p in paths {
                let n = name(&p);
                match adder::add(&e.ui.engine.store, p).await {
                    Ok(m) => e.d.borrow_mut().edit.media.push(m.id),
                    Err(x) => e.ui.say(&x.message, true),
                }
                {
                    let mut d = e.d.borrow_mut();
                    if let Some(i) = d.adding.iter().position(|a| *a == n) {
                        d.adding.remove(i);
                    }
                }
                e.show_files();
                e.show_problems();
                e.show_foot();
            }
        });
    }

    // ---------- saving ----------

    fn wrong(self: &Rc<Self>, s: &str) {
        self.d.borrow_mut().error = Some(s.into());
        self.show_problems();
        self.show_foot();
    }

    pub fn save(self: &Rc<Self>, as_draft: bool) {
        self.d.borrow_mut().tried = true;
        if !self.d.borrow().adding.is_empty() {
            return self.wrong("Wait for the files to finish loading.");
        }
        if !as_draft {
            if self.d.borrow().edit.targets.is_empty() {
                return self.wrong("Pick at least one place to post.");
            }
            if self.findings().iter().any(|(_, f)| !f.errors.is_empty()) {
                self.wrong("Fix the points marked in red first.");
                return scroll_to(&self.scroller, 1e9);
            }
        }
        let edit = PostEdit { draft: as_draft, ..self.d.borrow().edit.clone() };
        let time = edit.time.unwrap_or(0);
        let scheduled = self.post().is_some_and(|p| !p.draft);
        let e = self.clone();
        self.finish(async move {
            let engine = &e.ui.engine;
            let id = match &e.id {
                Some(id) => engine.update(id, edit).await.map(|_| id.clone())?,
                None => engine.create(edit).await?,
            };
            let mine: Vec<&str> = if as_draft { vec![] } else { engine.db().post(&id).map(|p| p.ordered().filter(|(_, t)| t.status == Status::ToSet).map(|(k, _)| k.title()).collect()).unwrap_or_default() };
            let said = if !mine.is_empty() {
                format!("Saved. Now schedule it on {}: see Needs you.", words::join(&mine))
            } else if as_draft {
                "Draft saved.".into()
            } else {
                format!("{} {}.", if scheduled { "Saved. Goes out" } else { "Scheduled for" }, words::stamp(time))
            };
            Ok((said, false))
        });
    }

    fn post_now(self: &Rc<Self>) {
        if self.has_changes() {
            return self.wrong("Save your changes first, then post.");
        }
        if !std::mem::replace(&mut self.d.borrow_mut().really_post, true) {
            return self.show_foot();
        }
        let e = self.clone();
        self.finish(async move { e.ui.engine.post_now(e.id.as_deref().unwrap_or("")).map(|_| ("Sending it now.".into(), false)) });
    }

    fn delete(self: &Rc<Self>) {
        if !std::mem::replace(&mut self.d.borrow_mut().really_delete, true) {
            return self.show_foot();
        }
        let live = self.post().unwrap_or_default();
        let own: Vec<&'static str> = live.ordered().filter(|(_, t)| t.status == Status::Handed && t.manual).map(|(k, _)| k.title()).collect();
        let tube = live.on(Platform::YouTube).is_some_and(|t| t.status == Status::Handed && !t.manual);
        let e = self.clone();
        self.finish(async move {
            e.ui.engine.delete(e.id.as_deref().unwrap_or("")).await?;
            Ok(if !own.is_empty() { (format!("Deleted here. Delete it on {} too, or it will still go out.", words::join(&own)), true) } else { (if tube { "Deleted here. The video stays on YouTube as private." } else { "Post deleted." }.into(), false) })
        });
    }

    /// Does the work, then closes the editor or says what went wrong.
    fn finish(self: &Rc<Self>, job: impl Future<Output = Res<(String, bool)>> + 'static) {
        {
            let mut d = self.d.borrow_mut();
            (d.busy, d.error) = (true, None);
        }
        self.show_foot();
        let e = self.clone();
        spawn(async move {
            let r = job.await;
            e.d.borrow_mut().busy = false;
            match r {
                Ok((said, bad)) => {
                    e.shut();
                    e.ui.say(&said, bad);
                }
                Err(p) => e.wrong(&p.message),
            }
        });
    }

    fn duplicate(self: &Rc<Self>) {
        let e = self.clone();
        self.leave(move || {
            let (Some(id), db) = (&e.id, e.ui.engine.db()) else { return };
            let lost = e.d.borrow().edit.media.iter().any(|m| db.media.get(m).is_none_or(|m| m.gone > 0));
            drop(db);
            e.ui.open(id, true);
            e.ui.say(if lost { "This is a copy, but its photos or videos were deleted after posting. Add them again." } else { "This is a copy. Pick a new time for it." }, lost);
        });
    }

    pub fn close(self: &Rc<Self>) {
        self.leave(|| ());
    }
    /// Asks first when there is something to lose.
    fn leave(self: &Rc<Self>, then: impl Fn() + 'static) {
        if self.d.borrow().busy {
            return;
        }
        let e = self.clone();
        let go = move || {
            e.shut();
            then();
        };
        if self.has_changes() { self.ui.sure("Close without saving your changes?", "", "Close without saving", true, go) } else { go() }
    }
    fn shut(&self) {
        self.ui.close_layer(&self.layer);
        self.ui.editor.replace(None);
        // Lets go of the widgets, which hold on to this editor.
        self.typing.buffer().set_text("");
        self.scroller.set_child(gtk::Widget::NONE);
        self.ui.refresh();
    }

    #[cfg(feature = "testing")]
    pub fn test(self: &Rc<Self>, what: &str, value: &str) {
        match what {
            "text" => self.typing.buffer().set_text(value),
            "on" => {
                let p = Platform::of(value).unwrap();
                self.d.borrow_mut().edit.targets.insert(value.into(), fresh(p));
                self.show();
            }
            "off" => {
                self.d.borrow_mut().edit.targets.remove(value);
                self.show();
            }
            "platform" => {
                self.change(Platform::of(value).unwrap(), |t| t.via = Some("platform".into()));
                self.show();
            }
            "title" => self.change(Platform::YouTube, |t| t.title = Some(value.into())),
            "in" => {
                self.set_when(words::local(now() + value.parse::<i64>().unwrap() * 1000).with_second(0).unwrap());
                self.show_when();
            }
            "tab" => self.pick_tab(Platform::of(value)),
            _ => println!("Unknown: {what}"),
        }
    }
    #[cfg(feature = "testing")]
    pub fn error(&self) -> String {
        self.d.borrow().error.clone().unwrap_or_default()
    }
}

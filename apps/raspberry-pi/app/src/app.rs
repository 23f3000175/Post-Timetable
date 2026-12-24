//! The app's window and what it is showing. The timetable itself lives in the engine.

use crate::background::{self, Clock};
use crate::editor::Editor;
use crate::kit::*;
use crate::notices::Notices;
use crate::words;
use crate::{accounts, calendar, list, look, rail, settings};
use chrono::NaiveDate;
use core_engine::meta::Page as MetaPage;
use core_engine::signin::SignIn;
use core_engine::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Month,
    Week,
    Day,
    List,
    Accounts,
    Settings,
}
impl Page {
    pub const ALL: [(Page, &str); 6] = [(Page::Month, "Month"), (Page::Week, "Week"), (Page::Day, "Day"), (Page::List, "List"), (Page::Accounts, "Accounts"), (Page::Settings, "Settings")];
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Coming,
    Problems,
    Posted,
}

/// A post and its new time.
pub type Move = (String, i64);

pub struct State {
    pub page: Page,
    pub cursor: NaiveDate,
    pub filter: Filter,
    pub picked: BTreeSet<String>,
    /// Late posts that the user wants to decide about later.
    put_off: HashSet<String>,
    /// Shows the box for an own time in Settings.
    pub own_time: bool,
    pub again: HashSet<&'static str>,
    pub pages: Vec<MetaPage>,
    pub signing: Option<(Platform, Rc<SignIn>)>,
}

struct Parts {
    window: gtk::ApplicationWindow,
    main: gtk::Box,
    rail: gtk::Box,
    #[cfg_attr(not(feature = "testing"), allow(dead_code))]
    side: gtk::Revealer,
    page: gtk::Box,
    layers: gtk::Overlay,
    tabs: Vec<(Page, gtk::Button)>,
}

pub type Ui = Rc<App>;
pub struct App {
    pub gtk: gtk::Application,
    pub engine: Engine,
    pub notices: Notices,
    pub state: RefCell<State>,
    pub countdown: RefCell<Option<(gtk::Label, i64)>>,
    pub editor: RefCell<Option<Rc<Editor>>>,
    pub dragging: Cell<bool>,
    opened: Cell<Option<Instant>>,
    clock: Clock,
    parts: OnceCell<Parts>,
    css: gtk::CssProvider,
    dressed: RefCell<String>,
    queued: Cell<bool>,
    shown: RefCell<String>,
    scroller: RefCell<Option<(gtk::ScrolledWindow, f64)>>,
    late: RefCell<Option<gtk::Widget>>,
    ask: RefCell<Option<gtk::Widget>>,
    toast: RefCell<Option<gtk::Widget>>,
    inhibit: Cell<u32>,
    _hold: RefCell<Option<gio::ApplicationHoldGuard>>,
}

impl App {
    pub fn new(gtk: &gtk::Application, engine: Engine) -> Ui {
        let state = State { page: Page::Month, cursor: words::today(), filter: Filter::Coming, picked: BTreeSet::new(), put_off: HashSet::new(), own_time: false, again: HashSet::new(), pages: vec![], signing: None };
        let ui = Rc::new(App {
            gtk: gtk.clone(),
            engine,
            notices: Notices::default(),
            state: state.into(),
            countdown: None.into(),
            editor: None.into(),
            dragging: false.into(),
            opened: None.into(),
            clock: Clock::new(),
            parts: OnceCell::new(),
            css: gtk::CssProvider::new(),
            dressed: RefCell::default(),
            queued: false.into(),
            shown: RefCell::default(),
            scroller: None.into(),
            late: None.into(),
            ask: None.into(),
            toast: None.into(),
            inhibit: 0.into(),
            _hold: Some(gtk.hold()).into(),
        });
        ui.start();
        ui
    }

    /// Starts sending, and keeps the clock running.
    fn start(self: &Rc<Self>) {
        // A Pi has no battery for its clock, so it doesn't know the time until it has asked the internet.
        self.engine.clock_right.set(false);
        if let Some(d) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&d, &self.css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        }
        self.dress();
        crate::notices::listen(self);
        let alerts = Alerts::new(self.engine.clone(), crate::notices::View(self.clone()));
        let ui = self.clone();
        self.engine.on_tick(move || {
            alerts.update();
            ui.stay_awake(ui.engine.is_working());
        });
        let ui = self.clone();
        self.engine.store.on_change(move || ui.refresh());

        let ui = self.clone();
        let step = move || {
            if ui.engine.clock_right.get() {
                ui.engine.tick();
            } else if ui.clock.is_right() {
                ui.engine.clock_right.set(true);
                ui.engine.start();
                ui.refresh();
            }
        };
        step();
        self.refresh();
        let s = step.clone();
        glib::timeout_add_local(Duration::from_secs(5), move || {
            s();
            glib::ControlFlow::Continue
        });
        let ui = self.clone();
        glib::timeout_add_local(Duration::from_secs(60), move || {
            if ui.engine.clock_right.get() {
                ui.engine.housekeeping();
            }
            ui.refresh(); // so "now" and "today" stay right
            glib::ControlFlow::Continue
        });
        let ui = self.clone();
        glib::timeout_add_local(Duration::from_secs(1), move || {
            rail::count_down(&ui);
            glib::ControlFlow::Continue
        });
        // Don't wait for the next check after reconnecting.
        let ui = self.clone();
        gio::NetworkMonitor::default().connect_network_changed(move |_, _| {
            ui.engine.net.forget();
            step();
        });
    }

    /// Asks the desktop not to log out or sleep while a post is being sent.
    fn stay_awake(&self, on: bool) {
        let now = self.inhibit.get();
        if on && now == 0 {
            self.inhibit.set(self.gtk.inhibit(gtk::Window::NONE, gtk::ApplicationInhibitFlags::LOGOUT | gtk::ApplicationInhibitFlags::SUSPEND, Some("A post is being sent")));
        } else if !on && now != 0 {
            self.gtk.uninhibit(now);
            self.inhibit.set(0);
        }
    }

    // ---------- the window ----------

    fn window(&self) -> Option<&gtk::ApplicationWindow> {
        self.parts.get().map(|p| &p.window)
    }
    pub fn is_open(&self) -> bool {
        self.window().is_some_and(|w| w.is_visible())
    }
    pub fn in_front(&self) -> bool {
        let just_opened = self.opened.get().is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        self.window().is_some_and(|w| w.is_visible() && (w.is_active() || just_opened))
    }

    pub fn bring(self: &Rc<Self>) {
        if self.parts.get().is_none() {
            let parts = self.build();
            let _ = self.parts.set(parts);
        }
        if !self.is_open() {
            self.opened.set(Some(Instant::now()));
        }
        self.window().unwrap().present();
        self.notices.close_windows();
        self.notices.close(Some(AlertKind::Missed)); // the window asks about those itself
        self.refresh();
    }

    fn build(self: &Rc<Self>) -> Parts {
        let window = gtk::ApplicationWindow::builder().application(&self.gtk).title("Post Timetable").icon_name(background::APP_ID).default_width(1280).default_height(780).build();
        window.set_size_request(640, 400);
        let bar = gtk::HeaderBar::new();
        let side = gtk::Revealer::builder().transition_type(gtk::RevealerTransitionType::SlideRight).transition_duration(120).reveal_child(true).build();
        let toggle = button("☰", "", {
            let side = side.clone();
            move || side.set_reveal_child(!side.reveals_child())
        });
        toggle.set_tooltip_text(Some("Show or hide the side panel"));
        say_name(&toggle, "Side panel");
        bar.pack_start(&toggle);

        let mut tabs = vec![];
        let views = row(2);
        style(&views, "views");
        views.set_valign(gtk::Align::Center);
        let right = row(4);
        for (p, name) in Page::ALL {
            let ui = self.clone();
            let b = button(name, "", move || ui.go(p));
            if matches!(p, Page::Month | Page::Week | Page::Day) { views.append(&b) } else { right.append(&b) }
            tabs.push((p, b));
        }
        let ui = self.clone();
        let new = button("New post", "new", move || ui.new_post(None, None));
        new.set_tooltip_text(Some("Write a new post (Ctrl+N)"));
        right.append(&new);
        bar.pack_start(&views);
        bar.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        bar.pack_end(&right);
        window.set_titlebar(Some(&bar));

        let rail = column(24);
        pad(&rail, 14, 18);
        let rail_scroll = scroll(&rail);
        rail_scroll.set_size_request(290, -1);
        style(&rail_scroll, "rail");
        side.set_child(Some(&rail_scroll));
        let page = column(0);
        page.set_hexpand(true);
        page.set_overflow(gtk::Overflow::Hidden);
        let main = row(0);
        main.append(&side);
        main.append(&page);
        let layers = gtk::Overlay::new();
        style(&layers, "app");
        layers.set_child(Some(&main));
        window.set_child(Some(&layers));

        // The side panel makes room on small screens.
        let narrow = Cell::new(false);
        let s = side.clone();
        window.connect_realize(move |w| {
            let (s, narrow) = (s.clone(), narrow.clone());
            w.surface().expect("a surface").connect_layout(move |_, width, _| {
                let now = width < 960;
                if narrow.replace(now) != now {
                    let s = s.clone();
                    glib::idle_add_local_once(move || s.set_reveal_child(!now));
                }
            });
        });

        // Closing the window keeps the app running, so posts go out.
        let ui = self.clone();
        window.connect_close_request(move |w| {
            w.set_visible(false);
            if !background::starts_with_pi() && ui.engine.db().posts.iter().any(|p| !p.draft && !p.is_done()) {
                ui.say("Post Timetable keeps running in the background.", false);
            }
            glib::Propagation::Stop
        });
        let ui = self.clone();
        window.connect_is_active_notify(move |w| {
            if w.is_active() {
                ui.notices.close_windows();
                ui.ask_late();
            }
        });
        let ui = self.clone();
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, k, _, _| if k == gdk::Key::Escape && ui.escape() { glib::Propagation::Stop } else { glib::Propagation::Proceed });
        window.add_controller(keys);
        Parts { window, main, rail, side, page, layers, tabs }
    }

    fn escape(self: &Rc<Self>) -> bool {
        if self.ask.borrow().is_some() {
            self.close_ask();
        } else if self.late.borrow().is_some() {
            self.put_off_late();
        } else if let Some(e) = self.editor.borrow().clone() {
            e.close();
        } else {
            return false;
        }
        true
    }

    // ---------- drawing ----------

    /// Redraws once, however many things changed.
    pub fn refresh(self: &Rc<Self>) {
        if self.queued.replace(true) {
            return;
        }
        let ui = self.clone();
        glib::idle_add_local_once(move || {
            ui.queued.set(false);
            if ui.dragging.get() { ui.refresh_later() } else { ui.draw() }
        });
    }
    fn refresh_later(self: &Rc<Self>) {
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(300), move || ui.refresh());
    }

    /// Puts on the colors that are set.
    fn dress(&self) {
        let theme = look::theme(&self.engine.db().settings.theme);
        if self.dressed.replace(theme.id.clone()) == theme.id {
            return;
        }
        self.css.load_from_data(&theme.css());
        if let Some(s) = gtk::Settings::default() {
            s.set_gtk_application_prefer_dark_theme(theme.dark);
        }
    }

    fn draw(self: &Rc<Self>) {
        self.dress();
        let Some(parts) = self.parts.get().filter(|p| p.window.is_visible()) else { return };
        let (page, cursor) = {
            let mut s = self.state.borrow_mut();
            let movable: BTreeSet<String> = self.engine.db().posts.iter().filter(|p| words::movable(p)).map(|p| p.id.clone()).collect();
            s.picked.retain(|id| movable.contains(id));
            (s.page, s.cursor)
        };
        for (p, b) in &parts.tabs {
            if *p == page { b.add_css_class("on") } else { b.remove_css_class("on") }
        }
        let needs = rail::todo(&self.engine.db()).len();
        parts.window.set_title(Some(&if needs > 0 { format!("({needs}) Post Timetable") } else { "Post Timetable".into() }));

        clear(&parts.rail);
        rail::fill(self, &parts.rail);

        // Settings and Accounts have boxes to type in, so they are only redrawn when something they show has changed.
        let shown = match page {
            Page::Settings => settings::key(self),
            Page::Accounts => accounts::key(self),
            _ => String::new(),
        };
        let place = format!("{page:?} {cursor} ");
        let same_place = self.shown.borrow().starts_with(&place);
        let new = place + &shown;
        if shown.is_empty() || *self.shown.borrow() != new {
            let y = self.scroller.borrow().as_ref().map_or(0.0, |s| s.0.vadjustment().value());
            self.scroller.replace(None);
            clear(&parts.page);
            match page {
                Page::Month => calendar::month(self, &parts.page),
                Page::Week => calendar::week(self, &parts.page),
                Page::Day => calendar::day(self, &parts.page),
                Page::List => list::fill(self, &parts.page),
                Page::Accounts => accounts::fill(self, &parts.page),
                Page::Settings => settings::fill(self, &parts.page),
            }
            if let Some((s, start)) = self.scroller.borrow().as_ref() {
                scroll_to(s, if same_place { y } else { *start });
            }
            self.shown.replace(new);
        }

        if let Some(e) = self.editor.borrow().clone() {
            e.changed_elsewhere();
        }
        self.ask_late();
        let problem = self.engine.store.problem.borrow().clone();
        if let Some(p) = problem {
            self.say(&p, true);
        }
    }

    /// The part of a page that scrolls. It stays where it was when the page is redrawn.
    pub fn scroller(&self, s: &gtk::ScrolledWindow, start: f64) {
        self.scroller.replace(Some((s.clone(), start)));
    }

    // ---------- moving around ----------

    pub fn go(self: &Rc<Self>, p: Page) {
        self.state.borrow_mut().page = p;
        self.refresh();
    }
    pub fn open_day(self: &Rc<Self>, d: NaiveDate) {
        self.state.borrow_mut().cursor = d;
        self.go(Page::Day);
    }
    pub fn step(self: &Rc<Self>, n: i64) {
        {
            let mut s = self.state.borrow_mut();
            s.cursor = match s.page {
                Page::Day => words::plus(s.cursor, n),
                Page::Week => words::plus(s.cursor, 7 * n),
                _ if n < 0 => words::month_start(words::plus(words::month_start(s.cursor), -1)),
                _ => words::month_start(words::plus(words::month_start(s.cursor), 32)),
            };
        }
        self.refresh();
    }
    pub fn go_today(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            s.cursor = words::today();
            if !matches!(s.page, Page::Month | Page::Week | Page::Day) {
                s.page = Page::Day;
            }
        }
        self.refresh();
    }

    // ---------- posts ----------

    pub fn posts_on(&self, d: NaiveDate) -> Vec<Post> {
        let (from, to) = (words::at(d, 0, 0), words::at(words::plus(d, 1), 0, 0));
        let mut all: Vec<Post> = self.engine.db().posts.iter().filter(|p| !p.draft && (from..to).contains(&p.at())).cloned().collect();
        all.sort_by_key(Post::at);
        all
    }

    pub fn new_post(self: &Rc<Self>, day: Option<NaiveDate>, hour: Option<u32>) {
        if self.editor.borrow().is_none() {
            self.put_off_late();
            Editor::open(self, None, false, day, hour);
        }
    }
    pub fn open(self: &Rc<Self>, id: &str, copy: bool) {
        let post = self.engine.db().post(id).cloned();
        if post.is_some() && self.editor.borrow().is_none() {
            Editor::open(self, post, copy, None, None);
        }
    }

    /// Makes something stand for a post: a click opens it, and it can be dragged to a new time.
    pub fn stands_for(self: &Rc<Self>, w: &impl IsA<gtk::Widget>, p: &Post, drag: bool) {
        let title = words::title(&self.engine.db(), p);
        let name = if p.draft { format!("Draft, {title}") } else { format!("{}, {title}, {}", words::stamp(p.at()), words::summary(&self.engine, p)) };
        let (ui, id) = (self.clone(), p.id.clone());
        press(w, &name, move || ui.open(&id, false));
        if !drag || !words::movable(p) {
            return;
        }
        let s = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).content(&gdk::ContentProvider::for_value(&format!("post {}", p.id).to_value())).build();
        let ui = self.clone();
        let label = format!("{}  {title}", words::time(p.at()));
        s.connect_drag_begin(move |_, d| {
            ui.dragging.set(true);
            let l = line(&label, "app chip b");
            l.set_max_width_chars(34);
            gtk::DragIcon::for_drag(d).downcast::<gtk::DragIcon>().unwrap().set_child(Some(&l));
        });
        let ui = self.clone();
        s.connect_drag_end(move |_, _, _| ui.dragging.set(false));
        w.add_controller(s);
    }

    /// Lets posts be dropped here. `time` gets the old time and the place inside the widget.
    pub fn takes_posts(self: &Rc<Self>, w: &impl IsA<gtk::Widget>, time: impl Fn(chrono::NaiveDateTime, f64) -> i64 + 'static) {
        let t = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let (a, b) = (w.clone().upcast::<gtk::Widget>().downgrade(), w.clone().upcast::<gtk::Widget>().downgrade());
        t.connect_enter(move |_, _, _| {
            if let Some(w) = a.upgrade() {
                w.add_css_class("drop");
            }
            gdk::DragAction::MOVE
        });
        t.connect_leave(move |_| {
            if let Some(w) = b.upgrade() {
                w.remove_css_class("drop");
            }
        });
        let ui = self.clone();
        t.connect_drop(move |_, v, _, y| {
            ui.dragging.set(false);
            let Some(id) = v.get::<String>().ok().and_then(|s| s.strip_prefix("post ").map(str::to_string)) else { return false };
            let Some(old) = ui.engine.db().post(&id).map(Post::at) else { return false };
            let new = time(words::local(old), y);
            if new != old {
                ui.move_posts(&[(id, new)], &format!("Moved to {}.", words::stamp(new)));
            }
            ui.refresh();
            true
        });
        w.add_controller(t);
    }

    pub fn move_posts(self: &Rc<Self>, moves: &[Move], done: &str) {
        let old: Vec<Move> = moves.iter().filter_map(|(id, _)| self.engine.db().post(id).map(|p| (id.clone(), p.at()))).collect();
        if self.attempt(self.engine.reschedule(moves)) {
            let undo = old.iter().all(|(_, t)| *t > now()).then_some(old);
            self.toast(done, false, undo);
        }
    }

    // ---------- late posts ----------

    fn late_posts(&self) -> Vec<Post> {
        let mut all: Vec<Post> = self.engine.db().posts.iter().filter(|p| !p.draft && p.any(Status::Missed)).cloned().collect();
        all.sort_by_key(Post::at);
        all
    }
    fn ask_late(self: &Rc<Self>) {
        let late = self.late_posts();
        if self.late.borrow().is_some() {
            self.close_layer(&self.late);
            if !late.is_empty() {
                self.show_late(&late);
            }
        } else if self.is_open() && self.editor.borrow().is_none() && late.iter().any(|p| !self.state.borrow().put_off.contains(&p.id)) {
            self.show_late(&late);
        }
    }
    fn put_off_late(self: &Rc<Self>) {
        let late = self.late_posts();
        self.state.borrow_mut().put_off.extend(late.into_iter().map(|p| p.id));
        self.close_layer(&self.late);
    }
    fn send_late(self: &Rc<Self>, ids: &[String]) {
        self.engine.post_late(ids);
        self.say(if self.engine.net.is_offline() { "It goes out as soon as you're back online." } else { "Sending it now." }, false);
    }
    fn show_late(self: &Rc<Self>, late: &[Post]) {
        let one = late.len() == 1;
        let b = column(8);
        b.append(&text(&if one { "This post is late".into() } else { format!("{} posts are late", late.len()) }, "big"));
        let offline = if self.engine.net.is_offline() { " You're still offline, so anything you post now goes out once the internet is back." } else { "" };
        b.append(&text(&format!("This Pi was off or offline when {} due.{offline}", if one { "it was" } else { "they were" }), ""));
        let list = column(8);
        for p in late {
            let c = column(4);
            c.append(&lines(&words::title(&self.engine.db(), p), 2, "b"));
            let due = row(8);
            due.append(&text(&format!("Due {}", words::stamp(p.at())), "small dim"));
            for (k, _) in p.ordered().filter(|(_, t)| t.status == Status::Missed) {
                due.append(&code(k, Status::Waiting));
            }
            c.append(&due);
            let act = row(8);
            act.set_margin_top(6);
            let (ui, id) = (self.clone(), p.id.clone());
            act.append(&button("Post now", if one { "go" } else { "" }, move || ui.send_late(std::slice::from_ref(&id))));
            let (ui, id) = (self.clone(), p.id.clone());
            act.append(&button("Reschedule", "", move || {
                ui.put_off_late();
                ui.open(&id, false);
            }));
            c.append(&act);
            list.append(&card("soft", &c));
        }
        let s = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(340).child(&list).build();
        b.append(&s);
        let act = row(8);
        act.set_margin_top(8);
        if !one {
            let (ui, ids) = (self.clone(), late.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
            act.append(&button("Post all now", "go", move || ui.send_late(&ids)));
        }
        let ui = self.clone();
        act.append(&button("Decide later", "", move || ui.put_off_late()));
        b.append(&act);
        self.dialog(&self.late, &b, 520);
    }

    // ---------- layers on top of the page ----------

    /// Shows something on top of everything, with the page behind it out of reach.
    pub fn layer(&self, slot: &RefCell<Option<gtk::Widget>>, w: &impl IsA<gtk::Widget>) {
        let Some(parts) = self.parts.get() else { return };
        parts.layers.add_overlay(w);
        slot.replace(Some(w.clone().upcast()));
        self.guard();
    }
    pub fn close_layer(&self, slot: &RefCell<Option<gtk::Widget>>) {
        if let (Some(w), Some(parts)) = (slot.take(), self.parts.get()) {
            parts.layers.remove_overlay(&w);
        }
        self.guard();
    }
    /// Only the topmost layer can be used.
    fn guard(&self) {
        let Some(parts) = self.parts.get() else { return };
        let mut free = true;
        let editor = self.editor.borrow().as_ref().and_then(|e| e.layer.borrow().clone());
        for w in [self.ask.borrow().clone(), self.late.borrow().clone(), editor, Some(parts.main.clone().upcast())].into_iter().flatten() {
            w.set_can_target(free);
            w.set_can_focus(free);
            free = false;
        }
    }
    fn dialog(&self, slot: &RefCell<Option<gtk::Widget>>, content: &gtk::Box, width: i32) {
        style(content, "dialog");
        content.set_halign(gtk::Align::Center);
        content.set_valign(gtk::Align::Center);
        content.set_hexpand(true);
        content.set_size_request(width, -1);
        let scrim = row(0);
        style(&scrim, "scrim");
        scrim.append(content);
        self.layer(slot, &scrim);
        content.child_focus(gtk::DirectionType::TabForward);
    }

    /// Asks before doing something that can't be undone.
    pub fn sure(self: &Rc<Self>, question: &str, detail: &str, yes: &str, bad: bool, then: impl Fn() + 'static) {
        let b = column(8);
        b.append(&text(question, "title"));
        if !detail.is_empty() {
            b.append(&text(detail, ""));
        }
        let act = row(8);
        act.set_margin_top(10);
        let ui = self.clone();
        act.append(&button("Cancel", "", move || ui.close_ask()));
        let ui = self.clone();
        act.append(&button(yes, if bad { "warn" } else { "go" }, move || {
            ui.close_layer(&ui.ask);
            then();
        }));
        b.append(&act);
        self.close_layer(&self.ask);
        self.dialog(&self.ask, &b, 420);
    }
    fn close_ask(self: &Rc<Self>) {
        self.close_layer(&self.ask);
        // Puts back what the user had started to change.
        self.shown.replace(String::new());
        self.refresh();
    }

    // ---------- messages ----------

    pub fn say(self: &Rc<Self>, s: &str, bad: bool) {
        self.toast(s, bad, None);
    }
    /// Shows why something didn't work. Says whether it did.
    pub fn attempt<T>(self: &Rc<Self>, r: Res<T>) -> bool {
        if let Err(e) = &r {
            self.say(&e.message, true);
        }
        r.is_ok()
    }
    fn toast(self: &Rc<Self>, s: &str, bad: bool, undo: Option<Vec<Move>>) {
        let Some(parts) = self.parts.get() else { return };
        if let Some(old) = self.toast.take() {
            parts.layers.remove_overlay(&old);
        }
        let b = row(16);
        style(&b, if bad { "toast wrong" } else { "toast" });
        b.set_halign(gtk::Align::Center);
        b.set_valign(gtk::Align::End);
        b.set_margin_bottom(if self.editor.borrow().is_some() || !self.state.borrow().picked.is_empty() { 86 } else { 26 });
        let l = text(s, "");
        l.set_max_width_chars(56);
        b.append(&l);
        let long = bad || undo.is_some();
        if let Some(old) = undo {
            let ui = self.clone();
            b.append(&button("Undo", "link", move || {
                if ui.attempt(ui.engine.reschedule(&old)) {
                    ui.say("Moved back.", false);
                }
            }));
        }
        parts.layers.add_overlay(&b);
        self.toast.replace(Some(b.clone().upcast()));
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_secs(if long { 8 } else { 4 }), move || {
            if ui.toast.borrow().as_ref() == Some(b.upcast_ref())
                && let (Some(w), Some(parts)) = (ui.toast.take(), ui.parts.get())
            {
                parts.layers.remove_overlay(&w);
            }
        });
    }
    pub fn set(self: &Rc<Self>, said: &str, change: impl FnOnce(&mut Settings)) {
        self.engine.change_settings(change);
        self.say(said, false);
    }

    // ---------- the rest of the desktop ----------

    pub fn copy(self: &Rc<Self>, s: &str, said: &str) {
        if let Some(d) = gdk::Display::default() {
            d.clipboard().set_text(s);
        }
        self.say(said, false);
    }
    pub fn web(self: &Rc<Self>, address: &str) {
        if gio::AppInfo::launch_default_for_uri(address, gio::AppLaunchContext::NONE).is_err() {
            self.say("No web browser could be opened.", true);
        }
    }
    /// Shows a file in the file manager.
    pub fn reveal(self: &Rc<Self>, m: &MediaItem) {
        let path = self.engine.store.source_of(m);
        if !path.exists() {
            return self.say(&format!("\"{}\" isn't there any more.", m.name), true);
        }
        let ui = self.clone();
        spawn(async move {
            let args = (vec![gio::File::for_path(&path).uri().to_string()], "").to_variant();
            let shown = match gio::bus_get_future(gio::BusType::Session).await {
                Ok(bus) => bus.call_future(Some("org.freedesktop.FileManager1"), "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", Some(&args), None, gio::DBusCallFlags::NONE, 4000).await.is_ok(),
                Err(_) => false,
            };
            if !shown && let Some(folder) = path.parent() {
                ui.web(&gio::File::for_path(folder).uri());
            }
        });
    }
    pub fn parent(&self) -> Option<gtk::Window> {
        self.window().map(|w| w.clone().upcast())
    }

    /// Quitting stops posts from going out, so say so.
    pub fn quit(self: &Rc<Self>) {
        let waiting = self.engine.db().posts.iter().filter(|p| !p.draft && (p.any(Status::Waiting) || p.any(Status::ToSet))).count();
        let ui = self.clone();
        let leave = move || ui.gtk.quit();
        if self.engine.is_working() {
            self.bring();
            self.sure("A post is being sent right now. Quit anyway?", "If you quit, it may not finish.", "Quit", true, leave);
        } else if waiting > 0 {
            self.bring();
            self.sure(&format!("{} {} waiting. Quit anyway?", words::posts(waiting), if waiting == 1 { "is" } else { "are" }), "Posts can't go out while Post Timetable is closed. Close the window instead, and it keeps running.", "Quit", true, leave);
        } else {
            leave();
        }
    }

    #[cfg(feature = "testing")]
    pub fn side(&self, on: bool) {
        self.parts.get().unwrap().side.set_reveal_child(on);
    }
    #[cfg(feature = "testing")]
    pub fn close_window(&self) {
        self.window().unwrap().close();
    }
    #[cfg(feature = "testing")]
    pub fn toast_text(&self) -> String {
        self.toast.borrow().as_ref().and_then(|t| t.first_child()).and_downcast::<gtk::Label>().map(|l| l.text().to_string()).unwrap_or_default()
    }
}

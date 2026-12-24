//! The settings page.

use crate::app::Ui;
use crate::calendar::head;
use crate::kit::*;
use crate::look::THEMES;
use crate::words;
use crate::{background, notices};
use core_engine::rules;
use core_engine::*;
use gtk::glib;
use gtk::prelude::*;

/// One part of the settings or accounts page.
pub fn article(to: &gtk::Box, title: &str, platforms: &[Platform], first: bool) -> gtk::Box {
    let b = column(10);
    if !first {
        style(&b, "line");
    }
    let r = row(8);
    r.set_margin_top(if first { 0 } else { 20 });
    for p in platforms {
        r.append(&code(*p, Status::Waiting));
    }
    r.append(&text(title, "title"));
    b.append(&r);
    b.set_margin_bottom(26);
    to.append(&b);
    b
}
/// A page of articles.
pub fn page(ui: &Ui, to: &gtk::Box, title: &str) -> gtk::Box {
    head(to, title, &[]);
    let b = column(0);
    b.set_margin_bottom(20);
    let n = narrow(720, &b);
    pad(&n, 0, 20);
    let s = scroll(&n);
    to.append(&s);
    ui.scroller(&s, 0.0);
    b
}
/// Something at its own width, at the start of the line.
fn start(w: &impl IsA<gtk::Widget>) -> &impl IsA<gtk::Widget> {
    w.set_halign(gtk::Align::Start);
    w
}

fn option(title: &str, on: bool, content: &gtk::Widget, pick: impl Fn() + Clone + 'static) -> gtk::Box {
    let r = row(10);
    let dot = gtk::CheckButton::builder().active(on).can_target(false).focusable(false).valign(gtk::Align::Start).build();
    dot.set_group(Some(&gtk::CheckButton::new()));
    r.append(&dot);
    let b = column(6);
    b.append(&text(title, "b"));
    b.append(content);
    r.append(&b);
    let c = card(if on { "chosen" } else { "plain" }, &r);
    press(&c, title, pick);
    c
}

/// Everything this page shows. It is only redrawn when this changes.
pub fn key(ui: &Ui) -> String {
    let db = ui.engine.db();
    let on: Vec<&String> = db.accounts.keys().collect();
    let (kept, spent) = (kept(&db), spent(&db, 0.0));
    format!("{} {on:?} {} {} {} {}", serde_json::to_string(&db.settings).unwrap_or_default(), kept.0, spent.0, background::starts_with_pi(), ui.state.borrow().own_time)
}

pub fn fill(ui: &Ui, to: &gtk::Box) {
    let b = page(ui, to, "Settings");
    let s = ui.engine.db().settings.clone();
    colors(ui, &article(&b, "Colors", &[], true), &s);
    publishers(ui, &article(&b, "Who publishes your posts", &[], false), &s);
    offline(ui, &article(&b, "If this Pi is off or offline when a post is due", &[], false), &s);
    starting(ui, &article(&b, "Running in the background", &[], false));
    keeping(ui, &article(&b, "Where your photos and videos are kept", &[], false), &s);
    deleting(ui, &article(&b, "Delete copies after posting", &[], false), &s);

    let a = article(&b, "Alerts", &[], false);
    a.append(&text("Late posts and reminders show on your screen, even when this window is closed. They also stay under Needs you until you answer them.", ""));
    let u = ui.clone();
    a.append(start(&button("Show a test alert", "", move || notices::test(&u))));

    let a = article(&b, "About", &[], false);
    a.append(&text(&format!("Post Timetable {} for Raspberry Pi. Copyright © 2026 Sachin Kumar.", env!("CARGO_PKG_VERSION")), ""));
    a.append(&rich("This is free software under the [GNU General Public License, version 3|https://www.gnu.org/licenses/gpl-3.0.html]. It comes with no warranty. The [source code|https://github.com/23f3000175/Post-Timetable] is on GitHub.", ""));
    let u = ui.clone();
    a.append(start(&button("Quit Post Timetable", "", move || u.quit())));
}

fn colors(ui: &Ui, a: &gtk::Box, s: &Settings) {
    let r = wrap(10);
    for t in THEMES.iter() {
        let b = column(0);
        style(&b, &format!("theme look-{}", t.id));
        if s.theme == t.id {
            b.add_css_class("chosen");
        }
        b.set_overflow(gtk::Overflow::Hidden);
        let g = row(6);
        style(&g, "ground");
        for (c, w) in [("a", 44), ("b1", 72), ("c", 22)] {
            let x = row(0);
            style(&x, c);
            x.set_size_request(w, 46);
            g.append(&x);
        }
        b.append(&g);
        let name = text(&t.name, "b");
        pad(&name, 8, 12);
        b.append(&name);
        let u = ui.clone();
        press(&b, &t.name, move || u.engine.change_settings(|s| s.theme = t.id.clone()));
        r.append(&b);
    }
    a.append(&r);
}

fn publishers(ui: &Ui, a: &gtk::Box, s: &Settings) {
    a.append(&text("The app can post at the set time, or use the platform's own scheduler. With the platform's scheduler, posts go out even when this Pi is off. You can choose differently for a single post.", ""));
    for p in Platform::ALL {
        a.append(&publisher(ui, s, p));
    }
    let l = rich("*If a post is further ahead than the platform allows*, the app keeps it until it's close enough. Then:", "");
    l.set_margin_top(6);
    a.append(&l);
    let u = ui.clone();
    let o = options([("platform", "Use the platform's scheduler as soon as it accepts the date"), ("app", "Leave it with Post Timetable until the set time")]);
    a.append(&radios(&o, &s.beyond, move |v| u.set("Saved.", |s| s.beyond = v.into())));
}

fn publisher(ui: &Ui, s: &Settings, p: Platform) -> gtk::Box {
    let on = ui.engine.connected(p);
    let theirs = rules::by_platform(p, &Target::default(), s, on);
    let days = rules::days(p, s, on);
    let c = column(7);
    let r = wrap(8);
    let name = row(7);
    name.append(&code(p, Status::Waiting));
    name.append(&text(p.title(), "b"));
    name.set_size_request(112, -1);
    r.append(&name);

    let u = ui.clone();
    let o = options([("app", if on { "Post Timetable" } else { "Me, with a reminder" }), ("platform", &words::scheduler(p))]);
    let who = choice(&o, if theirs { "platform" } else { "app" }, move |v| {
        let v = v.to_string();
        // This also changes posts that are waiting, unless they have their own choice.
        let n = u.engine.db().posts.iter().filter(|x| !x.draft && x.on(p).is_some_and(|t| t.status == Status::Waiting && !t.by_hand && t.via.is_none())).count();
        let u2 = u.clone();
        let v2 = v.clone();
        let go = move || u2.set("Saved.", |s| drop(s.via.insert(p.id().into(), v2.clone())));
        if n == 0 {
            return go();
        }
        let detail = if v == "platform" { format!("Those close enough go to {} now.", words::scheduler(p)) } else { String::new() };
        u.sure(&format!("This also applies to {} waiting for {}. Continue?", words::posts(n), p.title()), &detail, "Continue", false, go);
    });
    who.set_size_request(208, -1);
    say_name(&who, &format!("Who publishes on {}", p.title()));
    r.append(&who);

    let ahead = row(7);
    ahead.append(&text("Takes posts", ""));
    let n = gtk::SpinButton::with_range(1.0, 730.0, 1.0);
    n.set_valign(gtk::Align::Center);
    n.set_value(days as f64);
    say_name(&n, &format!("Days ahead for {}", p.title()));
    let u = ui.clone();
    let turn = std::rc::Rc::new(std::cell::Cell::new(0));
    n.connect_value_changed(move |n| {
        // Wait until the user has stopped changing it.
        turn.set(turn.get() + 1);
        let (mine, turn, u, d) = (turn.get(), turn.clone(), u.clone(), n.value() as i64);
        glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
            if turn.get() == mine {
                u.set("Saved.", |s| _ = s.days.insert(p.id().into(), d));
            }
        });
    });
    ahead.append(&n);
    ahead.append(&text("days ahead", ""));
    r.append(&ahead);
    c.append(&r);
    if theirs {
        let s = if on && p.facts().api {
            "The app fills in the scheduler for you.".into()
        } else if p.facts().api {
            format!("You fill in the scheduler, and the app gives you the text, file and time. Connect {} and the app does it for you.", p.title())
        } else {
            format!("{} doesn't let apps fill in its scheduler. The app gives you the text, file and time, and you set it there.", p.title())
        };
        c.append(&text(&s, "small dim"));
    }
    card("soft", &c)
}

fn offline(ui: &Ui, a: &gtk::Box, s: &Settings) {
    let ask = s.when_offline == "ask";
    let r = wrap(8);
    r.append(&text("If it's later than this, ask me instead:", ""));
    let u = ui.clone();
    let o = options([("15", "15 minutes"), ("60", "1 hour"), ("120", "2 hours"), ("360", "6 hours"), ("1440", "1 day"), ("0", "never ask, always post")]);
    r.append(&choice(&o, &s.grace_minutes.to_string(), move |v| {
        u.set("Saved.", |s| (s.grace_minutes, s.when_offline) = (v.parse().unwrap_or(120), "send".into()));
    }));
    let u = ui.clone();
    a.append(&option("Post it as soon as I'm back online", !ask, r.upcast_ref(), move || u.set("Saved.", |s| s.when_offline = "send".into())));
    let u = ui.clone();
    let t = text("You get an alert when the Pi starts or reconnects. Post it now, or pick a new time.", "");
    a.append(&option("Ask me first", ask, t.upcast_ref(), move || u.set("Saved.", |s| s.when_offline = "ask".into())));
    a.append(&text("This is for automatic posts. Reminders always show up as soon as the app is running. Posts that a platform's own scheduler already has go out on time, even when this Pi is off.", ""));
}

fn starting(ui: &Ui, a: &gtk::Box) {
    let on = background::starts_with_pi();
    if !on {
        a.append(&card("mark", &text("The app doesn't start with your Pi yet, so after a restart your posts wait until you open it.", "")));
    }
    let c = check("Start Post Timetable together with the Pi", on);
    let u = ui.clone();
    c.connect_toggled(move |c| {
        let on = c.is_active();
        if u.attempt(background::start_with_pi(on)) {
            u.say(if on { "Saved. It starts in the background after the desktop has loaded." } else { "Saved. It only runs when you open it." }, false);
        }
        u.refresh();
    });
    a.append(&c);
    a.append(&text("Closing the window doesn't stop the app. It keeps running so your posts go out. Open it again from the menu. To stop it, press Quit below.", ""));
    a.append(&text("It starts once the desktop has loaded, so keep Desktop Autologin on in Raspberry Pi Configuration if the Pi runs without you.", ""));
}

fn keeping(ui: &Ui, a: &gtk::Box, s: &Settings) {
    let u = ui.clone();
    let t = text("Saves space on the SD card. The app posts each file from where it already is, so keep it until the post has gone out. You can rename or move it. The app tells you if it can't find it.", "");
    a.append(&option("Use my original files", !s.keep_copies, t.upcast_ref(), move || u.set("Saved. New files are used where they are.", |s| s.keep_copies = false)));
    let u = ui.clone();
    let t = text("Safer, but may take up space twice. You can move or delete the original as soon as you've added it. Choose this if you add files from a USB stick.", "");
    a.append(&option("Make a copy in the app", s.keep_copies, t.upcast_ref(), move || u.set("Saved. New files are copied into the app.", |s| s.keep_copies = true)));
    a.append(&text("This applies to files you add from now on. PNG photos, and photos over 4.8 MB, always get a small JPG version, because Instagram and X need one.", ""));
}

// ---------- deleting copies ----------

const PRESETS: [(&str, &str); 8] = [
    ("", "Never, keep them"),
    ("0", "Right after posting"),
    ("1", "1 hour after posting"),
    ("6", "6 hours after posting"),
    ("24", "1 day after posting"),
    ("72", "3 days after posting"),
    ("168", "1 week after posting"),
    ("720", "30 days after posting"),
];

fn after(h: f64) -> String {
    if h == 0.0 {
        return "right after posting".into();
    }
    let days = h % 24.0 == 0.0;
    let n = if days { h / 24.0 } else { h };
    format!("{n} {}{} after posting", if days { "day" } else { "hour" }, if n == 1.0 { "" } else { "s" })
}
/// How many of the app's copies there are, and their size.
fn kept(db: &Database) -> (usize, u64) {
    db.media.values().filter(|m| m.gone == 0 && m.path.is_none()).fold((0, 0), |a, m| (a.0 + 1, a.1 + m.size))
}
/// Copies that would be deleted now with this setting.
fn spent(db: &Database, hours: f64) -> (usize, u64) {
    rules::media_done_at(db).iter().filter(|(_, at)| **at + (hours * HOUR as f64) as i64 <= now()).filter_map(|(id, _)| db.media.get(id)).fold((0, 0), |a, m| (a.0 + 1, a.1 + m.size))
}

fn save(ui: &Ui, hours: Option<f64>) {
    let gone = hours.map_or((0, 0), |h| spent(&ui.engine.db(), h));
    let u = ui.clone();
    let go = move || {
        u.state.borrow_mut().own_time = false;
        u.set(&hours.map_or("Saved. Files are kept.".into(), |h| format!("Saved. Copies are deleted {}.", after(h))), |s| s.delete_after_hours = hours);
    };
    if gone.0 == 0 {
        return go();
    }
    // A short time can apply to posts that went out long ago, so say so before anything is deleted.
    ui.sure(&format!("Also delete {} right now?", words::files(gone.0)), &format!("{} belongs to posts that already went out. Your original files stay.", words::size(gone.1)), "Delete and save", true, go);
}

fn deleting(ui: &Ui, a: &gtk::Box, s: &Settings) {
    let now = s.delete_after_hours;
    let id = now.map_or(String::new(), |h| h.to_string());
    let preset = PRESETS.iter().any(|p| p.0 == id);
    let own = ui.state.borrow().own_time || !preset;
    a.append(&text("This is only for copies that the app made. It never deletes your original files.", ""));
    let mut o = options(PRESETS);
    o.push(("own".into(), if preset { "Choose my own time".into() } else { format!("My own time: {}", after(now.unwrap_or(0.0))) }));
    let u = ui.clone();
    a.append(start(&choice(&o, if own { "own" } else { &id }, move |v| {
        if v == "own" {
            u.state.borrow_mut().own_time = true;
            u.refresh();
        } else {
            save(&u, v.parse().ok());
        }
    })));
    if own {
        let days = !preset && now.unwrap_or(0.0) % 24.0 == 0.0;
        let r = row(8);
        let n = gtk::SpinButton::with_range(1.0, 365.0, 1.0);
        n.set_value(if preset { 2.0 } else { now.unwrap_or(2.0) / if days { 24.0 } else { 1.0 } });
        r.append(&n);
        let unit = choice(&options([("1", "hours"), ("24", "days")]), if days { "24" } else { "1" }, |_| ());
        r.append(&unit);
        r.append(&text("after posting", ""));
        let u = ui.clone();
        r.append(&button("Save", "go", move || save(&u, Some(n.value() * if unit.selected() == 1 { 24.0 } else { 1.0 }))));
        a.append(&r);
    }
    a.append(&text("A copy is deleted only after its post has gone out everywhere you picked. Files in drafts and in waiting, late or failed posts are kept. The post itself stays in your history with a small preview.", ""));
    let (kept, spent) = {
        let db = ui.engine.db();
        (kept(&db), spent(&db, 0.0))
    };
    let rest = if spent.0 == 0 { ".".into() } else { format!(", of which *{}* belongs to posts that are finished.", words::size(spent.1)) };
    a.append(&rich(&format!("*{}* used by {}{rest}", words::size(kept.1), if kept.0 == 1 { "1 copy".into() } else { format!("{} copies", kept.0) }), ""));
    if spent.0 > 0 {
        let u = ui.clone();
        a.append(start(&button("Delete finished posts' files now", "warn", move || {
            let v = u.clone();
            u.sure(&format!("Delete {} from posts that already went out?", words::files(spent.0)), &format!("This frees {}. Your original files stay.", words::size(spent.1)), "Delete", true, move || {
                let n = v.engine.store.delete_spent(Some(0.0));
                v.say(&format!("Deleted {}.", words::files(n)), false);
            });
        })));
    }
}

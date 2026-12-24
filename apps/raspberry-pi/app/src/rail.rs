//! The side panel: what goes out next and what needs the user.

use crate::app::{App, Ui};
use crate::kit::*;
use crate::words;
use core_engine::web::encoded;
use core_engine::*;
use gtk::prelude::*;

pub struct Todo {
    post: Post,
    platform: Platform,
    target: Target,
}
pub fn todo(db: &Database) -> Vec<Todo> {
    db.posts.iter().filter(|p| !p.draft).flat_map(|p| p.ordered().filter(|(_, t)| words::is_todo(t)).map(|(k, t)| Todo { post: p.clone(), platform: k, target: t.clone() })).collect()
}

fn section(to: &gtk::Box, name: &str) -> gtk::Box {
    let b = column(8);
    b.append(&text(name, "b"));
    to.append(&b);
    b
}

pub fn fill(ui: &Ui, to: &gtk::Box) {
    let db = ui.engine.db().clone();
    if !ui.engine.clock_right.get() {
        let b = section(to, "Checking the time");
        b.append(&card("mark", &text("The Pi is asking the internet for the right time. Posts go out as soon as it knows.", "")));
    }

    let b = section(to, "Next out");
    ui.countdown.replace(None);
    match db.posts.iter().filter(|p| !p.draft && p.at() > now() && !p.is_done()).min_by_key(|p| p.at()) {
        Some(p) => {
            let l = text("", "clock");
            l.set_wrap(false);
            b.append(&l);
            ui.countdown.replace(Some((l, p.at())));
            count_down(ui);
            let c = column(5);
            let when = row(8);
            when.append(&text(&words::stamp(p.at()), "b"));
            when.append(&codes(p));
            c.append(&when);
            c.append(&lines(&words::title(&db, p), 3, ""));
            let c = card("", &c);
            ui.stands_for(&c, p, false);
            b.append(&c);
        }
        None => b.append(&text("Nothing is scheduled.", "")),
    }

    let entries = |name: &str, posts: Vec<&Post>| {
        if posts.is_empty() {
            return;
        }
        let b = section(to, name);
        for p in posts {
            let l = line(&words::title(&db, p), "entry");
            ui.stands_for(&l, p, false);
            b.append(&l);
        }
    };
    entries("Waiting for the internet", db.posts.iter().filter(|p| !p.draft && p.targets.values().any(|t| t.status == Status::Waiting && t.held)).collect());

    let lost: Vec<(&Post, &MediaItem)> = db.posts.iter().filter(|p| p.draft || alerts::is_lost(p, &db)).filter_map(|p| db.items(p).find(|m| m.missing).map(|m| (p, m))).collect();
    if !lost.is_empty() {
        let b = section(to, "File not found");
        for (p, m) in lost {
            let c = column(6);
            c.append(&lines(&words::title(&db, p), 2, "b"));
            c.append(&text(&format!("\"{}\" isn't at {} any more. Put it back, or open the post and add it again.", m.name, m.path.as_deref().unwrap_or("")), ""));
            let (u, id) = (ui.clone(), p.id.clone());
            let open = button("Open post", "go", move || u.open(&id, false));
            open.set_halign(gtk::Align::Start);
            c.append(&open);
            b.append(&card("edge", &c));
        }
    }

    let todo = todo(&db);
    if !todo.is_empty() {
        let b = section(to, "Needs you");
        for t in &todo {
            b.append(&needs(ui, &db, t));
        }
    }
    entries("Drafts", db.posts.iter().filter(|p| p.draft).collect());
}

pub fn count_down(ui: &App) {
    let Some((l, to)) = ui.countdown.borrow().clone().filter(|_| ui.is_open()) else { return };
    let left = ((to - now()) / 1000).max(0);
    let (days, h) = (left / 86400, left / 3600 % 24);
    if days > 0 {
        l.add_css_class("days");
        l.set_text(&format!("{days} {} {h} h", if days == 1 { "day" } else { "days" }));
    } else {
        l.remove_css_class("days");
        l.set_text(&format!("{h:02}:{:02}:{:02}", left / 60 % 60, left % 60));
    }
}

fn needs(ui: &Ui, db: &Database, x: &Todo) -> gtk::Box {
    let (p, k, t) = (&x.post, x.platform, &x.target);
    let (name, when) = (k.title(), words::stamp(p.at()));
    let far = ui.engine.reach(k, p.at()) == Reach::Beyond;
    let title = match t.status {
        Status::ToSet => format!("{} it on {name}", if t.moved { "Change" } else { "Schedule" }),
        Status::Remind => "Post this now".into(),
        Status::Missed => "Late. Post it now?".into(),
        _ if p.at() > now() => format!("Not with {} yet", words::scheduler(k)),
        _ => "Didn't go out".into(),
    };
    let note = match t.status {
        Status::ToSet if t.moved && far => rich(&format!("You already scheduled this there. Delete it there: the new time, *{when}*, is too far ahead for {name}. The app keeps it for now."), ""),
        Status::ToSet if t.moved => rich(&format!("You already scheduled this there. The new time is *{when}*."), ""),
        Status::ToSet => rich(&format!("Pick *{when}* in {name}'s own scheduler."), ""),
        Status::Remind if t.moved => text(&format!("Check {name} first. You had scheduled an earlier version there."), ""),
        Status::Remind => text("", ""),
        Status::Missed => text(&format!("It was due {when}, when this Pi was off or offline."), ""),
        _ => text(t.error.as_deref().unwrap_or(""), ""),
    };
    let c = column(5);
    let top = row(6);
    top.append(&code(k, Status::Waiting));
    top.append(&text(&title, "b"));
    c.append(&top);
    c.append(&lines(&words::title(db, p), 2, "dim"));
    if !note.text().is_empty() {
        c.append(&note);
    }
    let act = wrap(6);
    act.set_margin_top(5);
    actions(ui, &act, p, k, t);
    let (u, id) = (ui.clone(), p.id.clone());
    act.append(&button("Reschedule", "", move || u.open(&id, false)));
    c.append(&act);
    card(if matches!(t.status, Status::Failed | Status::Missed) { "edge" } else { "" }, &c)
}

/// What the user can do about one platform of a post. Says whether there is anything.
pub fn actions(ui: &Ui, to: &gtk::Box, p: &Post, k: Platform, t: &Target) -> bool {
    let act = |label: &str, class: &str, f: fn(&Engine, &str, Platform) -> Res<()>, said: &'static str| {
        let (u, id) = (ui.clone(), p.id.clone());
        to.append(&button(label, class, move || {
            if u.attempt(f(&u.engine, &id, k)) && !said.is_empty() {
                u.say(said, false);
            }
        }));
    };
    let web = |label: &str, url: String| {
        let u = ui.clone();
        to.append(&button(label, "", move || u.web(&url)));
    };
    let copy = || {
        let u = ui.clone();
        let s = if k == Platform::YouTube { format!("{}\n\n{}", t.title.as_deref().unwrap_or(""), p.text_for(k)) } else { p.text_for(k).to_string() };
        to.append(&button("Copy text", "", move || u.copy(&s, "Text copied.")));
    };
    let files = || {
        let items: Vec<MediaItem> = ui.engine.db().items(p).filter(|m| m.gone == 0).cloned().collect();
        let many = items.len() > 1;
        for (i, m) in items.into_iter().enumerate() {
            let u = ui.clone();
            to.append(&button(&if many { format!("Show file {}", i + 1) } else { "Show file".into() }, "", move || u.reveal(&m)));
        }
    };
    let compose = || format!("https://x.com/intent/post?text={}", encoded(p.text_for(k)));
    match t.status {
        Status::ToSet => {
            let gone = t.moved && ui.engine.reach(k, p.at()) == Reach::Beyond;
            if !gone {
                copy();
                if !t.moved {
                    files();
                }
            }
            web(&format!("Open {}", k.facts().site), if k != Platform::X { k.facts().url.into() } else if t.moved { "https://x.com/compose/post/unsent/scheduled".into() } else { compose() });
            act(if gone { "I've deleted it" } else if t.moved { "I've changed it" } else { "I've scheduled it" }, "go", Engine::mark_placed, "Noted.");
        }
        Status::Handed if t.manual => act("I haven't scheduled it", "", Engine::mark_not_placed, ""),
        Status::Remind => {
            copy();
            files();
            web(
                &format!("Open {}", k.title()),
                match k {
                    Platform::X => compose(),
                    Platform::YouTube => "https://studio.youtube.com/".into(),
                    Platform::Instagram => "https://www.instagram.com/".into(),
                    Platform::Facebook => "https://www.facebook.com/".into(),
                },
            );
            act("I've posted it", "go", Engine::mark_posted, "");
        }
        Status::Failed | Status::Missed => {
            let auto = matches!(ui.engine.way(k, t), Way::App | Way::HandOver);
            act(if t.is_held() { "Check again" } else if !auto { "Post by hand" } else if t.status == Status::Missed { "Post now" } else { "Try again" }, "go", Engine::try_again, "");
            act("Mark as posted", "", Engine::mark_posted, "");
        }
        Status::Posted => match &t.url {
            Some(u) => web("View", u.clone()),
            None => return false,
        },
        _ => return false,
    }
    true
}

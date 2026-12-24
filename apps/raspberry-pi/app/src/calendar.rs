//! The month, week and day pages.

use crate::app::Ui;
use crate::kit::*;
use crate::words::{self, plus, today};
use chrono::{Local, NaiveDate, Timelike};
use core_engine::*;
use gtk::prelude::*;

/// The title of a page, with anything that belongs beside it.
pub fn head(to: &gtk::Box, title: &str, extra: &[gtk::Widget]) {
    let b = row(8);
    pad(&b, 14, 20);
    let t = line(title, "big");
    t.set_hexpand(true);
    b.append(&t);
    for w in extra {
        b.append(w);
    }
    to.append(&b);
}
fn steps(ui: &Ui) -> Vec<gtk::Widget> {
    let (a, b, c) = (ui.clone(), ui.clone(), ui.clone());
    let back = button("‹", "", move || a.step(-1));
    back.set_tooltip_text(Some("Earlier"));
    let on = button("›", "", move || c.step(1));
    on.set_tooltip_text(Some("Later"));
    vec![back.upcast(), button("Today", "", move || b.go_today()).upcast(), on.upcast()]
}

/// The number or name of a day. Today is marked, and a click opens the day.
fn day_name(ui: &Ui, d: NaiveDate, name: &str, count: usize) -> gtk::Button {
    let u = ui.clone();
    let b = button(name, "dayname", move || u.open_day(d));
    b.set_halign(gtk::Align::Start);
    if d == today() {
        b.add_css_class("today");
    } else if d < today() {
        b.add_css_class("past");
    }
    say_name(&b, &format!("{}, {}", words::long(d), words::posts(count)));
    b
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Line,
    Tall,
    Narrow,
}
/// A post in the month and week pages.
fn chip(ui: &Ui, p: &Post, shape: Shape) -> gtk::Widget {
    let title = words::title(&ui.engine.db(), p);
    let time = text(&words::time(p.at()), "b");
    time.set_wrap(false);
    let name = line(&title, "");
    let b = match shape {
        Shape::Line => {
            let b = row(4);
            b.append(&time);
            b.append(&codes(p));
            name.set_hexpand(true);
            b.append(&name);
            b
        }
        Shape::Tall => {
            let b = column(1);
            let top = row(5);
            top.append(&time);
            top.append(&codes(p));
            b.append(&top);
            b.append(&name);
            b
        }
        Shape::Narrow => {
            let b = column(1);
            b.append(&time);
            let c = codes(p);
            c.set_halign(gtk::Align::Start);
            b.append(&c);
            b
        }
    };
    style(&b, "chip");
    if shape == Shape::Narrow {
        b.add_css_class("narrow");
    }
    if words::is_alert(p) {
        b.add_css_class("wrong");
    } else if p.is_done() {
        b.add_css_class("done");
    }
    b.set_tooltip_text(Some(&title));
    ui.stands_for(&b, p, true);
    // Cut off, rather than making its day wider.
    let cut = even(&[b.upcast()], 0);
    cut.set_overflow(gtk::Overflow::Hidden);
    cut.upcast()
}

/// Shows the buttons inside when the pointer is over it.
fn reveals(w: &impl IsA<gtk::Widget>) {
    let m = gtk::EventControllerMotion::new();
    let (a, b) = (w.clone().upcast::<gtk::Widget>().downgrade(), w.clone().upcast::<gtk::Widget>().downgrade());
    m.connect_enter(move |_, _, _| {
        if let Some(w) = a.upgrade() {
            w.add_css_class("over");
        }
    });
    m.connect_leave(move |_| {
        if let Some(w) = b.upgrade() {
            w.remove_css_class("over");
        }
    });
    w.add_controller(m);
}
fn on_double_click(w: &impl IsA<gtk::Widget>, f: impl Fn(f64) + 'static) {
    let g = gtk::GestureClick::new();
    g.connect_pressed(move |_, n, _, y| {
        if n == 2 {
            f(y);
        }
    });
    w.add_controller(g);
}

// ---------- month ----------

pub fn month(ui: &Ui, to: &gtk::Box) {
    let first = words::month_start(ui.state.borrow().cursor);
    let after = words::month_start(plus(first, 32));
    let start = words::week_start(first);
    let weeks = ((after - start).num_days() + 6) / 7;
    head(to, &words::date(first, "%B %Y"), &steps(ui));

    let names: Vec<gtk::Widget> = (0..7)
        .map(|i| {
            let l = line(&words::date(plus(start, i), "%a"), "b dim");
            l.set_margin_start(12);
            l.upcast()
        })
        .collect();
    let names = even(&names, 0);
    pad(&names, 0, 0);
    let bar = column(0);
    style(&bar, "soft");
    names.set_margin_top(6);
    names.set_margin_bottom(6);
    bar.append(&names);
    to.append(&bar);

    let grid = gtk::Box::builder().orientation(gtk::Orientation::Vertical).homogeneous(true).vexpand(true).build();
    for w in 0..weeks {
        let cells: Vec<gtk::Widget> = (0..7)
            .map(|i| {
                let d = plus(start, w * 7 + i);
                cell(ui, d, d >= first && d < after)
            })
            .collect();
        grid.append(&even(&cells, 0));
    }
    let s = scroll(&grid);
    to.append(&s);
    // On a small screen, start at the week that matters.
    let week = if today() >= first && today() < after { (today() - start).num_days() / 7 } else { 0 };
    ui.scroller(&s, week as f64 * 128.0);
}

fn cell(ui: &Ui, d: NaiveDate, inside: bool) -> gtk::Widget {
    let posts = ui.posts_on(d);
    let b = column(3);
    style(&b, "cell");
    if !inside {
        b.add_css_class("other");
    }
    b.set_size_request(-1, 128);
    let top = row(0);
    let name = day_name(ui, d, &words::date(d, "%-d"), posts.len());
    name.set_hexpand(true);
    top.append(&name);
    if d >= today() {
        let u = ui.clone();
        let add = button("+", "add", move || u.new_post(Some(d), None));
        say_name(&add, &format!("New post on {}", words::long(d)));
        top.append(&add);
        let u = ui.clone();
        on_double_click(&b, move |_| u.new_post(Some(d), None));
    }
    b.append(&top);
    let show = if posts.len() > 3 { 2 } else { 3 };
    for p in posts.iter().take(show) {
        b.append(&chip(ui, p, Shape::Line));
    }
    if posts.len() > show {
        let u = ui.clone();
        let more = button(&format!("{} more", posts.len() - show), "link", move || u.open_day(d));
        more.set_halign(gtk::Align::Start);
        more.set_margin_start(7);
        b.append(&more);
    }
    reveals(&b);
    ui.takes_posts(&b, move |old, _| words::at(d, old.hour(), old.minute()));
    b.upcast()
}

// ---------- week ----------

const HOUR_HEIGHT: i32 = 48;

pub fn week(ui: &Ui, to: &gtk::Box) {
    let start = words::week_start(ui.state.borrow().cursor);
    head(to, &format!("{} to {}", words::date(start, "%-d %b"), words::date(plus(start, 6), "%-d %b %Y")), &steps(ui));
    let side = |w: &gtk::Box| w.set_size_request(64, -1);

    let names: Vec<gtk::Widget> = (0..7)
        .map(|i| {
            let d = plus(start, i);
            let n = ui.posts_on(d).len();
            let b = row(5);
            b.set_margin_start(4);
            b.append(&day_name(ui, d, &words::date(d, "%a %-d"), n));
            if n > 0 {
                b.append(&text(&n.to_string(), "small dim"));
            }
            b.upcast()
        })
        .collect();
    let bar = row(0);
    style(&bar, "soft");
    let corner = row(0);
    side(&corner);
    bar.append(&corner);
    let names = even(&names, 0);
    names.set_hexpand(true);
    names.set_margin_top(5);
    names.set_margin_bottom(5);
    bar.append(&names);
    to.append(&bar);

    let body = row(0);
    let hours: Vec<(gtk::Widget, Spot)> = (1..24)
        .map(|h| {
            let l = text(&words::hour(h), "tiny dim");
            l.set_wrap(false);
            l.set_xalign(1.0);
            l.set_margin_end(8);
            (l.upcast(), Spot { lane: 0, lanes: 1, y: h as i32 * HOUR_HEIGHT - 9, height: 18 })
        })
        .collect();
    let hours = lanes(24 * HOUR_HEIGHT, hours);
    side(&hours);
    body.append(&hours);
    let days: Vec<gtk::Widget> = (0..7).map(|i| week_day(ui, plus(start, i))).collect();
    let days = even(&days, 0);
    days.set_hexpand(true);
    body.append(&days);
    let s = scroll(&body);
    to.append(&s);
    ui.scroller(&s, ((Local::now().hour() as i32 - 2) * HOUR_HEIGHT - 12).max(0) as f64);
}

fn week_day(ui: &Ui, d: NaiveDate) -> gtk::Widget {
    let posts = ui.posts_on(d);
    let y = |t: chrono::NaiveDateTime| (t.hour() as i32 * 60 + t.minute() as i32) * HOUR_HEIGHT / 60;
    let mut items: Vec<(gtk::Widget, Spot)> = (1..24).map(|h| (gtk::Separator::new(gtk::Orientation::Horizontal).upcast(), Spot { lane: 0, lanes: 1, y: h * HOUR_HEIGHT, height: 1 })).collect();
    if d == today() {
        let now = row(0);
        style(&now, "now");
        items.push((now.upcast(), Spot { lane: 0, lanes: 1, y: y(Local::now().naive_local()), height: 3 }));
    }

    // Posts closer than an hour go side by side, in as few lanes as possible.
    let mut group: Vec<(&Post, usize)> = vec![];
    let mut ends: Vec<i64> = vec![];
    let mut close = |group: &mut Vec<(&Post, usize)>, ends: &mut Vec<i64>| {
        for (p, lane) in group.drain(..) {
            let shape = if ends.len() > 1 { Shape::Narrow } else { Shape::Tall };
            items.push((chip(ui, p, shape), Spot { lane: lane as i32, lanes: ends.len() as i32, y: y(words::local(p.at())).min(24 * HOUR_HEIGHT - 45), height: 45 }));
        }
        ends.clear();
    };
    for p in &posts {
        if ends.iter().all(|e| *e <= p.at()) {
            close(&mut group, &mut ends);
        }
        let end = p.at() + 55 * MINUTE;
        let lane = ends.iter().position(|e| *e <= p.at()).unwrap_or(ends.len());
        if lane == ends.len() { ends.push(end) } else { ends[lane] = end }
        group.push((p, lane));
    }
    close(&mut group, &mut ends);

    let b = lanes(24 * HOUR_HEIGHT, items);
    style(&b, "column");
    let u = ui.clone();
    on_double_click(&b, move |y| {
        let h = (y as i32 / HOUR_HEIGHT).clamp(0, 23) as u32;
        if words::at(d, h, 59) > now() {
            u.new_post(Some(d), Some(h));
        }
    });
    ui.takes_posts(&b, move |_, y| {
        // The pointer is near the top of the post it holds.
        let quarter = ((y - 12.0) / HOUR_HEIGHT as f64 * 4.0).round().clamp(0.0, 95.0) as u32;
        words::at(d, quarter / 4, quarter % 4 * 15)
    });
    b.upcast()
}

// ---------- one day, hour by hour ----------

pub fn day(ui: &Ui, to: &gtk::Box) {
    let d = ui.state.borrow().cursor;
    let posts = ui.posts_on(d);
    head(to, &words::long(d), &steps(ui));

    let start = words::week_start(d);
    let tabs: Vec<gtk::Widget> = (0..7).map(|i| tab(ui, plus(start, i), d)).collect();
    let tabs = even(&tabs, 6);
    pad(&tabs, 0, 20);
    to.append(&tabs);
    let say = if posts.is_empty() { text("No posts on this day. Pick an hour to add one.", "") } else { rich(&format!("*{}*  {}", words::posts(posts.len()), words::tally(&posts)), "") };
    pad(&say, 12, 22);
    to.append(&say);

    let list = column(0);
    let now = Local::now().naive_local();
    let mut above = 0.0;
    let first = posts.first().map_or(7, |p| words::local(p.at()).hour().saturating_sub(2)).min(12);
    let from = if d == today() { now.hour().saturating_sub(3) } else { first };
    for h in 0..24 {
        let here: Vec<&Post> = posts.iter().filter(|p| words::local(p.at()).hour() == h).collect();
        if h < from {
            above += 45.0 + 42.0 * (here.len().max(1) - 1) as f64;
        }
        list.append(&hour(ui, d, h, &here, now));
    }
    let s = scroll(&list);
    to.append(&s);
    ui.scroller(&s, above);
}

fn tab(ui: &Ui, d: NaiveDate, chosen: NaiveDate) -> gtk::Widget {
    let posts = ui.posts_on(d);
    let bad = posts.iter().any(words::needs_you);
    let b = column(2);
    style(&b, "tab");
    if d == chosen {
        b.add_css_class("chosen");
    }
    let name = line(&words::date(d, "%a %-d"), "b");
    name.set_halign(gtk::Align::Start);
    if d == today() {
        name.add_css_class("today");
    }
    b.append(&name);
    b.append(&line(&if posts.is_empty() { "None".into() } else { words::posts(posts.len()) }, if bad { "small bad b" } else { "small dim" }));
    let u = ui.clone();
    press(&b, &format!("{}, {}{}", words::long(d), words::posts(posts.len()), if bad { ", needs you" } else { "" }), move || u.open_day(d));
    ui.takes_posts(&b, move |old, _| words::at(d, old.hour(), old.minute()));
    b.upcast()
}

fn hour(ui: &Ui, d: NaiveDate, h: u32, posts: &[&Post], now: chrono::NaiveDateTime) -> gtk::Box {
    let past = words::at(d, h, 59) < core_engine::now();
    let current = d == now.date() && now.hour() == h;
    let b = row(0);
    style(&b, "hour");
    if current {
        b.add_css_class("current");
    }
    let name = text(&words::hour(h), if past { "name dim" } else { "name b" });
    name.set_wrap(false);
    name.set_halign(gtk::Align::End);
    name.set_valign(gtk::Align::Start);
    name.set_margin_top(9);
    name.set_margin_end(6);
    let side = column(0);
    side.set_size_request(84, -1);
    side.set_hexpand(false);
    name.set_hexpand(true);
    side.append(&name);
    b.append(&side);

    let add = |label: &str| {
        let u = ui.clone();
        let a = button(label, "add", move || u.new_post(Some(d), Some(h)));
        say_name(&a, &format!("New post at {}", words::hour(h)));
        a
    };
    let slots = column(4);
    style(&slots, "slots");
    slots.set_hexpand(true);
    slots.set_size_request(-1, 44);
    let inner = column(4);
    pad(&inner, 4, 8);
    for p in posts {
        inner.append(&entry(ui, p));
    }
    if posts.is_empty() && !past {
        let a = add("Add a post");
        if let Some(l) = a.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        inner.append(&a);
    }
    slots.append(&inner);
    b.append(&slots);
    if !posts.is_empty() && !past {
        let a = add("+");
        a.set_valign(gtk::Align::Start);
        a.set_margin_top(6);
        a.set_margin_end(10);
        b.append(&a);
    }
    reveals(&b);
    ui.takes_posts(&b, move |old, _| words::at(d, h, old.minute()));
    b
}

fn entry(ui: &Ui, p: &Post) -> gtk::Box {
    let b = row(8);
    style(&b, "row");
    if words::is_alert(p) {
        b.add_css_class("wrong");
    } else if p.is_done() {
        b.add_css_class("done");
    }
    let time = text(&words::time(p.at()), "b");
    time.set_wrap(false);
    time.set_size_request(66, -1);
    b.append(&time);
    b.append(&codes(p));
    describe(ui, &b, p, 32);
    ui.stands_for(&b, p, true);
    b
}

/// The picture, title and state of a post.
pub fn describe(ui: &Ui, to: &gtk::Box, p: &Post, size: i32) {
    let db = ui.engine.db();
    if let Some(i) = p.media.first().filter(|id| db.media.get(*id).is_some_and(|m| m.thumb)).and_then(|id| preview(&ui.engine.store.thumb_of(id), size)) {
        to.append(&i);
    }
    let title = line(&words::title(&db, p), "");
    title.set_hexpand(true);
    to.append(&title);
    drop(db);
    let say = words::summary(&ui.engine, p);
    let how = if words::is_alert(p) { "bad" } else if p.is_done() { "good" } else { "dim" };
    let l = line(&say, &format!("small {how}"));
    let n = say.chars().count() as i32;
    // Short texts always fit, and long ones leave room for the title.
    l.set_width_chars(n.min(22));
    l.set_max_width_chars(n.min(44));
    l.set_xalign(1.0);
    l.set_tooltip_text(Some(&say));
    to.append(&l);
}

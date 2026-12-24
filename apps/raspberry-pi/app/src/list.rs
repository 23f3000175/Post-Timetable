//! All posts in a list, with a way to move many at once.

use crate::app::{Filter, Ui};
use crate::calendar::{describe, head};
use crate::kit::*;
use crate::words;
use chrono::{Months, TimeDelta};
use core_engine::*;
use gtk::prelude::*;

pub fn fill(ui: &Ui, to: &gtk::Box) {
    let filter = ui.state.borrow().filter;
    let names = [(Filter::Coming, "Coming up"), (Filter::Problems, "Not sent"), (Filter::Posted, "Posted")];
    let mut posts: Vec<Post> = ui
        .engine
        .db()
        .posts
        .iter()
        .filter(|p| !p.draft)
        .filter(|p| match filter {
            Filter::Coming => !p.is_done() && !words::is_alert(p),
            Filter::Problems => words::is_alert(p),
            Filter::Posted => p.is_done(),
        })
        .cloned()
        .collect();
    posts.sort_by_key(|p| if filter == Filter::Posted { -p.at() } else { p.at() });
    let movable: Vec<String> = posts.iter().filter(|p| words::movable(p)).map(|p| p.id.clone()).collect();
    let picked = ui.state.borrow().picked.clone();

    let mut extra: Vec<gtk::Widget> = names
        .iter()
        .map(|(f, name)| {
            let (u, f) = (ui.clone(), *f);
            let b = button(name, if f == filter { "on" } else { "" }, move || {
                {
                    let mut s = u.state.borrow_mut();
                    s.filter = f;
                    s.picked.clear();
                }
                u.refresh();
            });
            b.upcast()
        })
        .collect();
    if picked.is_empty() && !movable.is_empty() {
        let (u, all) = (ui.clone(), movable);
        extra.push(
            button("Select all", "", move || {
                u.state.borrow_mut().picked.extend(all.iter().cloned());
                u.refresh();
            })
            .upcast(),
        );
    }
    head(to, names.iter().find(|n| n.0 == filter).unwrap().1, &extra);

    if posts.is_empty() {
        let b = column(14);
        pad(&b, 20, 20);
        b.append(&text(
            match filter {
                Filter::Problems => "Everything went out as planned.",
                Filter::Posted => "Posts show up here once they have gone out.",
                Filter::Coming => "Nothing is scheduled. Write a post, pick a time, and it shows up here.",
            },
            "",
        ));
        if filter == Filter::Coming {
            let u = ui.clone();
            let new = button("New post", "go", move || u.new_post(None, None));
            new.set_halign(gtk::Align::Start);
            b.append(&new);
        }
        to.append(&b);
        return;
    }

    let list = column(0);
    pad(&list, 0, 20);
    list.set_margin_bottom(40);
    let mut day = None;
    for p in &posts {
        let d = words::local(p.at()).date();
        if day != Some(d) {
            let l = text(&words::long(d), "day");
            l.set_margin_top(18);
            l.set_margin_bottom(4);
            list.append(&l);
            day = Some(d);
        }
        list.append(&entry(ui, p, picked.contains(&p.id)));
    }
    let s = scroll(&narrow(1060, &list));
    to.append(&s);
    ui.scroller(&s, 0.0);
    if !picked.is_empty() {
        to.append(&bulk(ui, picked.len()));
    }
}

fn entry(ui: &Ui, p: &Post, picked: bool) -> gtk::Box {
    let b = row(0);
    style(&b, "line");
    let slot = row(0);
    slot.set_size_request(34, -1);
    if words::movable(p) {
        let c = gtk::CheckButton::builder().active(picked).valign(gtk::Align::Center).build();
        say_name(&c, &format!("Select {}", words::title(&ui.engine.db(), p)));
        let (u, id) = (ui.clone(), p.id.clone());
        c.connect_toggled(move |c| {
            {
                let mut s = u.state.borrow_mut();
                if c.is_active() { s.picked.insert(id.clone()) } else { s.picked.remove(&id) };
            }
            u.refresh();
        });
        slot.append(&c);
    }
    b.append(&slot);
    let open = row(10);
    open.set_hexpand(true);
    open.set_size_request(-1, 34);
    pad(&open, 7, 0);
    let time = text(&words::time(p.at()), "b");
    time.set_wrap(false);
    time.set_size_request(72, -1);
    open.append(&time);
    let codes = codes(p);
    codes.set_size_request(106, -1);
    open.append(&codes);
    describe(ui, &open, p, 44);
    ui.stands_for(&open, p, false);
    b.append(&open);
    b
}

fn bulk(ui: &Ui, n: usize) -> gtk::Box {
    let b = row(10);
    style(&b, "bulk");
    let word = |s: &str, c: &str| {
        let l = text(s, c);
        l.set_wrap(false);
        l
    };
    b.append(&word(&format!("{n} selected"), "b"));
    b.append(&word("Move", ""));
    let later = choice(&options([("1", "later"), ("-1", "earlier")]), "1", |_| ());
    b.append(&later);
    b.append(&word("by", ""));
    let amount = gtk::SpinButton::with_range(1.0, 999.0, 1.0);
    amount.set_valign(gtk::Align::Center);
    b.append(&amount);
    let unit = choice(&options([("d", "days"), ("h", "hours"), ("w", "weeks"), ("m", "months")]), "d", |_| ());
    b.append(&unit);
    let u = ui.clone();
    b.append(&button("Move", "new", move || {
        let by = amount.value() as i64 * if later.selected() == 0 { 1 } else { -1 };
        let shift = |t: chrono::NaiveDateTime| match unit.selected() {
            0 => t + TimeDelta::days(by),
            1 => t + TimeDelta::hours(by),
            2 => t + TimeDelta::weeks(by),
            _ if by < 0 => t - Months::new(-by as u32),
            _ => t + Months::new(by as u32),
        };
        let moves: Vec<(String, i64)> = {
            let picked = u.state.borrow().picked.clone();
            u.engine.db().posts.iter().filter(|p| picked.contains(&p.id)).map(|p| (p.id.clone(), words::ms(shift(words::local(p.at()))))).collect()
        };
        if moves.iter().any(|m| m.1 < now()) {
            return u.say("Some of these would land in the past. Move them by a different amount.", true);
        }
        u.state.borrow_mut().picked.clear();
        u.move_posts(&moves, &format!("Moved {}.", words::posts(moves.len())));
        u.refresh();
    }));
    let u = ui.clone();
    let clear = button("Clear selection", "link", move || {
        u.state.borrow_mut().picked.clear();
        u.refresh();
    });
    clear.set_hexpand(true);
    clear.set_halign(gtk::Align::End);
    b.append(&clear);
    b
}

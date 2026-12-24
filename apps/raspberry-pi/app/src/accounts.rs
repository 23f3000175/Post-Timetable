//! The page for connecting accounts.

use crate::app::Ui;
use crate::kit::*;
use crate::settings::{article, page};
use core_engine::meta::{self, Page as MetaPage};
use core_engine::signin::{self, SignIn};
use core_engine::*;
use gtk::prelude::*;
use std::rc::Rc;

/// Everything this page shows. It is only redrawn when this changes.
pub fn key(ui: &Ui) -> String {
    let db = ui.engine.db();
    let s = ui.state.borrow();
    let all: Vec<_> = db.accounts.iter().map(|(k, a)| (k, &a.label, &a.problem)).collect();
    let pages: Vec<_> = s.pages.iter().map(|p| &p.id).collect();
    format!("{all:?} {pages:?} {:?} {:?} {}", s.signing.as_ref().map(|x| x.0), s.again, db.settings.x_long)
}

fn start(w: &impl IsA<gtk::Widget>) -> &impl IsA<gtk::Widget> {
    w.set_halign(gtk::Align::Start);
    w
}

pub fn fill(ui: &Ui, to: &gtk::Box) {
    let b = page(ui, to, "Accounts");
    let l = text(
        "You can use Post Timetable without connecting anything: at the set time it reminds you, with the text and files ready to post by hand. Connect an account and its posts go out by themselves. Each platform needs a one-time setup on its own developer site.",
        "",
    );
    l.set_margin_bottom(22);
    b.append(&l);
    facebook(ui, &article(&b, "Facebook and Instagram", &[Platform::Facebook, Platform::Instagram], true));
    youtube(ui, &article(&b, "YouTube", &[Platform::YouTube], false));
    x(ui, &article(&b, "X", &[Platform::X], false));
}

fn disconnect(ui: &Ui, platforms: &'static [Platform]) -> gtk::Button {
    let u = ui.clone();
    button("Disconnect", "warn", move || {
        for p in platforms {
            u.engine.disconnect(*p);
        }
        u.say("Disconnected. Its posts are now reminders.", false);
    })
}

/// The steps are hidden once an account is connected. Returns true when they should be shown.
fn how_to(ui: &Ui, a: &gtk::Box, id: &'static str, connected: bool) -> bool {
    if connected && !ui.state.borrow().again.contains(id) {
        let u = ui.clone();
        a.append(start(&button("Connect again", "link", move || {
            u.state.borrow_mut().again.insert(id);
            u.refresh();
        })));
        return false;
    }
    if !connected {
        a.append(&text("How to connect", "b"));
    }
    true
}

fn steps(a: &gtk::Box, all: &[&str]) {
    for (i, s) in all.iter().enumerate() {
        let r = row(0);
        let n = text(&format!("{}.", i + 1), "");
        n.set_wrap(false);
        n.set_valign(gtk::Align::Start);
        n.set_size_request(24, -1);
        r.append(&n);
        r.append(&rich(s, ""));
        a.append(&r);
    }
}

/// Boxes to paste into, and a button that sends them.
fn form(ui: &Ui, a: &gtk::Box, busy: bool, label: &str, fields: &[(&str, bool)], go: impl Fn(&Ui, Vec<String>) + 'static) {
    let b = column(4);
    let mut boxes: Vec<gtk::Editable> = vec![];
    for (name, secret) in fields {
        let l = text(name, "b");
        l.set_margin_top(6);
        b.append(&l);
        let e: gtk::Widget = if *secret { gtk::PasswordEntry::builder().show_peek_icon(true).build().upcast() } else { gtk::Entry::new().upcast() };
        style(&e, "field");
        say_name(&e, name);
        b.append(&e);
        boxes.push(e.downcast().unwrap());
    }
    let r = row(10);
    r.set_margin_top(12);
    let u = ui.clone();
    let send = button(label, "go", move || go(&u, boxes.iter().map(|e| e.text().trim().to_string()).collect()));
    send.set_sensitive(!busy);
    r.append(&send);
    if busy {
        r.append(&gtk::Spinner::builder().spinning(true).build());
    }
    b.append(&r);
    a.append(&narrow(460, &b));
}

// ---------- Facebook and Instagram ----------

fn facebook(ui: &Ui, a: &gtk::Box) {
    let (fb, ig) = {
        let db = ui.engine.db();
        (db.accounts.get("facebook").cloned(), db.accounts.get("instagram").cloned())
    };
    if fb.is_some() || ig.is_some() {
        let name = |a: &Option<Account>, none: &str| a.as_ref().map_or(none.to_string(), |a| a.label.clone());
        a.append(&rich(&format!("Facebook Page: *{}*", name(&fb, "not connected")), ""));
        a.append(&rich(&format!("Instagram: *{}*", name(&ig, "no professional account is linked to this Page")), ""));
        if let Some(p) = fb.as_ref().and_then(|a| a.problem.clone()).or(ig.and_then(|a| a.problem)) {
            a.append(&card("wrong", &text(&p, "")));
        }
        a.append(start(&disconnect(ui, &[Platform::Facebook, Platform::Instagram])));
    }
    let pages = ui.state.borrow().pages.clone();
    if !pages.is_empty() {
        a.append(&text("Which Page should posts go to?", "b"));
        let r = wrap(8);
        for g in pages {
            let name = g.instagram_name.as_ref().map_or(g.name.clone(), |i| format!("{} and @{i}", g.name));
            let u = ui.clone();
            r.append(&button(&name, "", move || use_page(&u, &g)));
        }
        a.append(&r);
    }
    if !how_to(ui, a, "facebook", fb.is_some()) {
        return;
    }
    a.append(&card("mark", &text("Posts go to a Facebook Page, not a personal profile. Instagram must be a professional account (creator or business) that is linked to that Page.", "")));
    steps(
        a,
        &[
            "Go to [Meta for Developers|https://developers.facebook.com/apps/] and create an app. Pick the use cases for managing a Page and for managing Instagram content.",
            "In the app, open App settings, then Basic. Copy the App ID and App secret into the boxes below.",
            "Open the [Graph API Explorer|https://developers.facebook.com/tools/explorer/] and pick your app. Add these permissions: pages_show_list, pages_read_engagement, pages_manage_posts, instagram_basic, instagram_content_publish, business_management.",
            "Press Generate Access Token, tick your Page and Instagram account, then paste the token below.",
            "Switch the app from Development to Live in its dashboard. Meta asks for a link to a privacy policy first. Until the app is Live, only you can see what it posts.",
        ],
    );
    form(ui, a, false, "Connect Facebook and Instagram", &[("App ID", false), ("App secret", true), ("Access token", true)], |ui, v| {
        if v.iter().any(String::is_empty) {
            return ui.say("Fill in all three boxes.", true);
        }
        ui.say("Asking Facebook for your Pages.", false);
        let u = ui.clone();
        spawn(async move {
            match meta::pages_for(&v[0], &v[1], &v[2]).await {
                Ok(p) if p.len() == 1 => use_page(&u, &p[0]),
                Ok(p) => {
                    u.state.borrow_mut().pages = p;
                    u.refresh();
                }
                Err(e) => u.say(&e.message, true),
            }
        });
    });
}

fn use_page(ui: &Ui, g: &MetaPage) {
    {
        let mut s = ui.state.borrow_mut();
        s.pages.clear();
        s.again.remove("facebook");
    }
    ui.engine.use_page(g);
    ui.say(&g.instagram_name.as_ref().map_or(format!("Connected {}. No Instagram account is linked to it.", g.name), |i| format!("Connected {} and @{i}. Waiting posts will now go out by themselves.", g.name)), false);
}

// ---------- YouTube and X ----------

fn connected(ui: &Ui, a: &gtk::Box, p: Platform, platforms: &'static [Platform]) -> bool {
    let Some(x) = ui.engine.db().accounts.get(p.id()).cloned() else { return false };
    if let Some(e) = &x.problem {
        a.append(&card("wrong", &text(e, "")));
    }
    a.append(&rich(&format!("Connected to *{}*", x.label), ""));
    a.append(start(&disconnect(ui, platforms)));
    true
}

fn browser(ui: &Ui, a: &gtk::Box, p: Platform, label: &str) {
    let busy = ui.state.borrow().signing.as_ref().is_some_and(|s| s.0 == p);
    form(ui, a, busy, label, &[("Client ID", false), ("Client secret", true)], move |ui, v| sign_in(ui, p, &v[0], &v[1]));
    if busy {
        let u = ui.clone();
        a.append(start(&button("Stop signing in", "link", move || {
            if let Some((_, s)) = &u.state.borrow().signing {
                s.stop();
            }
        })));
    }
}

fn sign_in(ui: &Ui, p: Platform, id: &str, secret: &str) {
    if id.is_empty() || (p == Platform::YouTube && secret.is_empty()) {
        return ui.say("Paste both the client ID and the client secret.", true);
    }
    let one = SignIn::new();
    if let Some((_, old)) = ui.state.borrow_mut().signing.replace((p, one.clone())) {
        old.stop();
    }
    ui.say(&format!("Finish signing in to {} in your browser.", p.title()), false);
    ui.refresh();
    let (u, id, secret) = (ui.clone(), id.to_string(), secret.to_string());
    spawn(async move {
        let r = one.run(p, &id, &secret, |url| u.web(url)).await;
        let current = u.state.borrow().signing.as_ref().is_some_and(|s| Rc::ptr_eq(&s.1, &one));
        if !current {
            return; // a newer sign-in took over
        }
        u.state.borrow_mut().signing = None;
        match r {
            Ok(a) => {
                u.state.borrow_mut().again.remove(p.id());
                u.engine.connect(p, a);
                u.bring();
                u.say(&format!("{} is connected. Its waiting posts will now go out by themselves.", p.title()), false);
            }
            Err(e) => u.say(&e.message, true),
        }
        u.refresh();
    });
}

fn youtube(ui: &Ui, a: &gtk::Box) {
    let on = connected(ui, a, Platform::YouTube, &[Platform::YouTube]);
    if !how_to(ui, a, "youtube", on) {
        return;
    }
    a.append(&card(
        "mark",
        &rich("Google keeps videos from new API projects private until it has audited the project. The [audit form|https://support.google.com/youtube/contact/yt_api_form] is free, but approval takes time. Until then, YouTube works best as a reminder.", ""),
    ));
    steps(
        a,
        &[
            "In [Google Cloud|https://console.cloud.google.com/projectcreate], create a project.",
            "Turn on the [YouTube Data API v3|https://console.cloud.google.com/apis/library/youtube.googleapis.com] for it.",
            "Open the [Google Auth Platform|https://console.cloud.google.com/auth/overview] and fill in the app details. Choose External.",
            "Under Audience, press Publish app. If you leave it in Testing, you must add yourself as a test user and sign in again every 7 days.",
            "Under Clients, create a client of the type Desktop app. Copy its ID and secret below.",
            "Google warns that the app isn't verified. It's your own app, so choose Advanced and carry on.",
        ],
    );
    browser(ui, a, Platform::YouTube, "Sign in with Google");
}

fn x(ui: &Ui, a: &gtk::Box) {
    let on = connected(ui, a, Platform::X, &[Platform::X]);
    if how_to(ui, a, "x", on) {
        a.append(&card("mark", &text("X charges for automatic posting: about $0.015 a post, or $0.20 if it has a link. You buy credits in advance. Reminders are free.", "")));
        steps(
            a,
            &[
                "Sign in to the [X developer console|https://console.x.com/], create an app, and add credits.",
                "Open the app's user authentication settings. Choose Read and write, and the type Web App.",
                "Set the callback URL to the address below.",
                "Copy the OAuth 2.0 client ID and client secret below.",
            ],
        );
        let back = signin::callback(Platform::X);
        let r = wrap(8);
        r.set_margin_start(24);
        let l = text(&back, "mono");
        l.set_selectable(true);
        r.append(&l);
        let u = ui.clone();
        r.append(&button("Copy", "", move || u.copy(&back, "Address copied.")));
        a.append(&r);
        browser(ui, a, Platform::X, "Sign in with X");
    }
    let c = check("I have X Premium, so allow posts over 280 characters", ui.engine.db().settings.x_long);
    c.set_margin_top(8);
    let u = ui.clone();
    c.connect_toggled(move |c| u.engine.change_settings(|s| s.x_long = c.is_active()));
    a.append(&c);
}

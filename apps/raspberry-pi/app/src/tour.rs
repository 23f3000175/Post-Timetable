//! For tests only: takes commands from a file, so a script can walk through the app.

use crate::app::{Filter, Page, Ui};
use crate::notices;
use core_engine::*;
use gtk::prelude::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

pub fn use_stand_ins() {
    let Ok(base) = std::env::var("STAND_INS") else { return };
    let graph = format!("{base}/v25.0");
    let e = web::Endpoints { google: base.clone(), google_token: format!("{base}/gtoken"), graph_video: graph.clone(), graph, rupload: base.clone(), x: base.clone(), probe: Some(format!("{base}/net")) };
    web::ENDPOINTS.with_borrow_mut(|x| *x = Rc::new(e));
}

pub fn connect(e: &Engine) {
    let read = std::env::var("ACCOUNTS").ok().and_then(|f| std::fs::read(f).ok());
    if let Some(a) = read.and_then(|b| serde_json::from_slice::<BTreeMap<String, Account>>(&b).ok()) {
        e.store.edit().accounts = a;
    }
}

pub fn start(ui: &Ui) {
    let Ok(dir) = std::env::var("TOUR") else { return };
    let file = PathBuf::from(dir).join("do");
    let ui = ui.clone();
    spawn(async move {
        loop {
            sleep(50.0).await;
            let Ok(s) = std::fs::read_to_string(&file) else { continue };
            for l in s.lines() {
                run(&ui, l).await;
            }
            sleep(500.0).await;
            let _ = std::fs::remove_file(&file);
        }
    });
}

async fn run(ui: &Ui, l: &str) {
    let (what, rest) = l.split_once(' ').unwrap_or((l, ""));
    let post = |start: &str| ui.engine.db().posts.iter().find(|p| p.caption.starts_with(start)).cloned();
    let ed = ui.editor.borrow().clone();
    match what {
        "page" => ui.go(Page::ALL.into_iter().find(|p| p.1.to_lowercase() == rest).unwrap().0),
        "step" => ui.step(rest.parse().unwrap()),
        "today" => ui.go_today(),
        "theme" => ui.engine.change_settings(|s| s.theme = rest.into()),
        "filter" => {
            ui.state.borrow_mut().filter = match rest {
                "posted" => Filter::Posted,
                "problems" => Filter::Problems,
                _ => Filter::Coming,
            };
            ui.refresh();
        }
        "pick" => {
            let ids: Vec<String> = ui.engine.db().posts.iter().filter(|p| crate::words::movable(p)).take(rest.parse().unwrap()).map(|p| p.id.clone()).collect();
            ui.state.borrow_mut().picked = ids.into_iter().collect();
            ui.refresh();
        }
        "new" => ui.new_post(None, None),
        "open" => ui.open(&post(rest).unwrap().id, false),
        "close" => ed.unwrap().close(),
        "file" => ed.unwrap().add(vec![rest.into()]),
        "save" => ed.unwrap().save(false),
        "wait" => sleep(rest.parse::<f64>().unwrap() * 1000.0).await,
        "hide" => ui.close_window(),
        "bring" => ui.bring(),
        "side" => ui.side(rest == "on"),
        "alert" => notices::test(ui),
        "startup" => println!("startup {:?} {}", crate::background::start_with_pi(rest == "on"), crate::background::starts_with_pi()),
        "quit" => ui.gtk.quit(),
        "say" => println!("editor {}, error {:?}, toast {:?}, open {}", ed.is_some(), ed.map(|e| e.error()).unwrap_or_default(), ui.toast_text(), ui.is_open()),
        _ => match ed {
            Some(e) => e.test(what, rest),
            None => println!("Unknown: {l}"),
        },
    }
}

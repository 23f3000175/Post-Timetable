//! Post Timetable for Raspberry Pi.

mod accounts;
mod adder;
mod app;
mod background;
mod calendar;
mod editor;
mod kit;
mod list;
mod look;
mod notices;
mod rail;
mod settings;
#[cfg(feature = "testing")]
mod tour;
mod words;

use app::{App, Page, Ui};
use core_engine::{Engine, Problem, Res, Store};
use gtk::prelude::*;
use gtk::{gio, glib};
use rustix::fs::{FlockOperation, flock};
use std::cell::RefCell;
use std::fs::File;
use std::path::PathBuf;
use std::rc::Rc;

/// Opens the timetable, and makes sure no other copy of the app is using it: two would post everything twice.
fn open(folder: PathBuf) -> Res<(Engine, File)> {
    let store = Store::open(&folder, &glib::home_dir())?;
    let lock = File::create(folder.join("in-use")).map_err(|e| Problem::new(e.to_string()))?;
    flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|_| Problem::new("Post Timetable is already running for this user. Use that one, or quit it first."))?;
    Ok((Engine::new(store), lock))
}

fn keys(app: &gtk::Application, ui: &Ui) {
    let add = |name: &str, accel: &str, f: Box<dyn Fn(&Ui)>| {
        let a = gio::SimpleAction::new(name, None);
        let u = ui.clone();
        a.connect_activate(move |_, _| f(&u));
        app.add_action(&a);
        app.set_accels_for_action(&format!("app.{name}"), &[accel]);
    };
    add("new", "<Ctrl>n", Box::new(|u| u.new_post(None, None)));
    add("quit", "<Ctrl>q", Box::new(|u| u.quit()));
    add("today", "<Ctrl>t", Box::new(|u| u.go_today()));
    add("earlier", "<Ctrl>bracketleft", Box::new(|u| u.step(-1)));
    add("later", "<Ctrl>bracketright", Box::new(|u| u.step(1)));
    for (i, (p, name)) in Page::ALL.into_iter().enumerate() {
        add(&name.to_lowercase(), &if p == Page::Settings { "<Ctrl>comma".into() } else { format!("<Ctrl>{}", i + 1) }, Box::new(move |u| u.go(p)));
    }
}

fn main() -> glib::ExitCode {
    let mut args = std::env::args().skip(1);
    let (mut hidden, mut folder) = (false, None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--background" => hidden = true,
            "--data" => folder = args.next().map(PathBuf::from),
            "--version" => {
                println!("Post Timetable {}", env!("CARGO_PKG_VERSION"));
                return glib::ExitCode::SUCCESS;
            }
            _ => {
                eprintln!("Post Timetable\n  --background  Start without opening the window\n  --data FOLDER  Use another folder for posts and settings\n  --version");
                return glib::ExitCode::from(2);
            }
        }
    }
    #[cfg(feature = "testing")]
    tour::use_stand_ins();
    if std::env::var_os("GSK_RENDERER").is_none() {
        // OpenGL is the well-tested way to draw on a Pi. Newer versions of GTK would try Vulkan first.
        // SAFETY: nothing else is running yet that could read the environment.
        unsafe { std::env::set_var("GSK_RENDERER", "gl") };
    }

    glib::set_application_name("Post Timetable");
    glib::set_prgname(Some(background::APP_ID));
    // Opening the app again shows the window of the one that is already running.
    let own = folder.is_some();
    let app = gtk::Application::builder().application_id(background::APP_ID).flags(if own { gio::ApplicationFlags::NON_UNIQUE } else { gio::ApplicationFlags::empty() }).build();
    let folder = folder.unwrap_or_else(|| glib::user_data_dir().join("post-timetable-pi"));
    let ui: Rc<RefCell<Option<(Ui, File)>>> = Rc::default();
    let hidden = std::cell::Cell::new(hidden);
    app.connect_activate(move |app| {
        if ui.borrow().is_none() {
            match open(folder.clone()) {
                Ok((engine, lock)) => {
                    #[cfg(feature = "testing")]
                    tour::connect(&engine);
                    let u = App::new(app, engine);
                    keys(app, &u);
                    #[cfg(feature = "testing")]
                    tour::start(&u);
                    ui.replace(Some((u, lock)));
                }
                Err(e) => return cannot_start(app, &e),
            }
        }
        if !hidden.replace(false) {
            ui.borrow().as_ref().unwrap().0.bring();
        }
    });
    app.run_with_args::<&str>(&[])
}

fn cannot_start(app: &gtk::Application, e: &Problem) {
    eprintln!("{e}");
    let w = gtk::ApplicationWindow::builder().application(app).title("Post Timetable").default_width(420).resizable(false).build();
    let b = kit::column(14);
    kit::pad(&b, 24, 24);
    b.append(&kit::text("Post Timetable can't open", "title"));
    b.append(&kit::text(&e.message, ""));
    let a = app.clone();
    let ok = kit::button("Close", "", move || a.quit());
    ok.set_halign(gtk::Align::Start);
    b.append(&ok);
    w.set_child(Some(&b));
    w.present();
}

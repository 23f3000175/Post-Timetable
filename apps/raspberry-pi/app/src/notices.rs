//! Shows alerts as desktop notifications, or in a small window of its own when the desktop has none.

use crate::app::Ui;
use crate::kit::*;
use core_engine::*;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

#[derive(Clone)]
struct Shown {
    alert: Option<AlertKind>,
    posts: Vec<String>,
}

#[derive(Default)]
pub struct Notices {
    /// The number the desktop gave to each notification on screen.
    shown: RefCell<HashMap<u32, Shown>>,
    windows: RefCell<Vec<(Option<AlertKind>, gtk::Window)>>,
}

fn bus() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
}
async fn call(method: &str, args: Option<glib::Variant>) -> Option<glib::Variant> {
    bus()?.call_future(Some(NAME), PATH, NAME, method, args.as_ref(), None, gio::DBusCallFlags::NONE, 3000).await.ok()
}

pub struct View(pub Ui);
impl AlertView for View {
    fn show(&self, a: Alert) {
        let ui = &self.0;
        ui.notices.close(Some(a.kind));
        // The window asks about late posts itself when it's in front.
        if a.kind == AlertKind::Missed && ui.in_front() {
            return;
        }
        show(ui, Some(a.kind), &a.title, &a.body, a.action, a.posts);
    }
    fn close(&self, kind: AlertKind) {
        self.0.notices.close(Some(kind));
    }
}

pub fn test(ui: &Ui) {
    show(ui, None, "Alerts are working", "Late posts and reminders show up here.", None, vec![]);
}

fn show(ui: &Ui, kind: Option<AlertKind>, title: &str, body: &str, action: Option<&'static str>, posts: Vec<String>) {
    let (ui, title, body) = (ui.clone(), title.to_string(), body.to_string());
    spawn(async move {
        if let Some(id) = desktop(&title, &body, action).await {
            ui.notices.shown.borrow_mut().insert(id, Shown { alert: kind, posts });
        } else if kind.is_none() || !ui.in_front() {
            window(&ui, kind, &title, &body, action, posts);
        }
    });
}

/// Returns None when the desktop can't show it with its buttons.
async fn desktop(title: &str, body: &str, action: Option<&str>) -> Option<u32> {
    let can = call("GetCapabilities", None).await?.child_value(0).get::<Vec<String>>()?;
    if !can.iter().any(|c| c == "actions") {
        return None;
    }
    let body = if can.iter().any(|c| c == "body-markup") { glib::markup_escape_text(body).to_string() } else { body.to_string() };
    let mut actions = vec!["default", "Open"];
    match action {
        Some(a) => actions.extend(["post", a, "open", "Choose"]),
        None => actions.extend(["open", "Open"]),
    }
    let hints = HashMap::from([("desktop-entry", crate::background::APP_ID.to_variant()), ("urgency", if action.is_some() { 2u8 } else { 1u8 }.to_variant())]);
    // 0 keeps it on screen until it is answered.
    let args = ("Post Timetable", 0u32, crate::background::APP_ID, title, body.as_str(), actions, hints, 0i32).to_variant();
    call("Notify", Some(args)).await?.child_value(0).get::<u32>()
}

impl Notices {
    /// Closes the notifications of one kind.
    pub fn close(&self, kind: Option<AlertKind>) {
        let ids: Vec<u32> = self.shown.borrow().iter().filter(|(_, s)| s.alert == kind).map(|(id, _)| *id).collect();
        for id in ids {
            self.shown.borrow_mut().remove(&id);
            spawn(async move {
                call("CloseNotification", Some((id,).to_variant())).await;
            });
        }
        let (gone, kept) = self.windows.take().into_iter().partition(|(k, _)| *k == kind);
        self.windows.replace(kept);
        let _: Vec<()> = Vec::<(Option<AlertKind>, gtk::Window)>::into_iter(gone).map(|(_, w)| w.destroy()).collect();
    }

    /// The user opened the window, which shows the same things.
    pub fn close_windows(&self) {
        for (_, w) in self.windows.take() {
            w.destroy();
        }
    }
}

/// Listens for clicks on notifications.
pub fn listen(ui: &Ui) {
    let Some(bus) = bus() else { return };
    let a = ui.clone();
    #[allow(deprecated)]
    bus.signal_subscribe(Some(NAME), Some(NAME), Some("ActionInvoked"), Some(PATH), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, v| {
        let Some((id, action)) = v.get::<(u32, String)>() else { return };
        let Some(s) = a.notices.shown.borrow_mut().remove(&id) else { return };
        answer(&a, action == "post", &s.posts);
        spawn(async move {
            call("CloseNotification", Some((id,).to_variant())).await;
        });
    });
    let b = ui.clone();
    #[allow(deprecated)]
    bus.signal_subscribe(Some(NAME), Some(NAME), Some("NotificationClosed"), Some(PATH), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, v| {
        if let Some((id, _)) = v.get::<(u32, u32)>() {
            b.notices.shown.borrow_mut().remove(&id);
        }
    });
}

fn answer(ui: &Ui, post: bool, posts: &[String]) {
    if post { ui.engine.post_late(posts) } else { ui.bring() }
}

fn window(ui: &Ui, kind: Option<AlertKind>, title: &str, body: &str, action: Option<&'static str>, posts: Vec<String>) {
    let w = gtk::Window::builder().title("Post Timetable alert").resizable(false).default_width(380).build();
    w.set_titlebar(Some(&gtk::HeaderBar::builder().title_widget(&text("Post Timetable", "small dim")).build()));
    let b = column(8);
    b.add_css_class("app");
    pad(&b, 16, 18);
    b.append(&text(title, "b"));
    b.append(&text(body, "dim"));
    let buttons = row(8);
    buttons.set_margin_top(6);
    let choose = |label: &str, class: &str, post: bool| {
        let (ui, posts, w2) = (ui.clone(), posts.clone(), w.downgrade());
        button(label, class, move || {
            if let Some(w) = w2.upgrade() {
                ui.notices.windows.borrow_mut().retain(|(_, x)| *x != w);
                w.destroy();
            }
            answer(&ui, post, &posts);
        })
    };
    match action {
        Some(a) => {
            buttons.append(&choose(a, "go", true));
            buttons.append(&choose("Choose", "", false));
        }
        None => buttons.append(&choose("Open", "go", false)),
    }
    b.append(&buttons);
    w.set_child(Some(&b));
    ui.gtk.add_window(&w);
    let u = Rc::downgrade(ui);
    w.connect_close_request(move |w| {
        if let Some(ui) = u.upgrade() {
            ui.notices.windows.borrow_mut().retain(|(_, x)| x != w);
        }
        glib::Propagation::Proceed
    });
    ui.notices.windows.borrow_mut().push((kind, w.clone()));
    w.present();
}

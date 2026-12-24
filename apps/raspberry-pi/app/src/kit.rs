//! Small building blocks for the screens.

use core_engine::*;
use gtk::{gdk, glib};

use gtk::pango;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::RefCell;
use std::path::Path;

pub fn row(gap: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, gap)
}
pub fn column(gap: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, gap)
}
pub fn pad(w: &impl IsA<gtk::Widget>, y: i32, x: i32) {
    w.set_margin_top(y);
    w.set_margin_bottom(y);
    w.set_margin_start(x);
    w.set_margin_end(x);
}
pub fn style(w: &impl IsA<gtk::Widget>, classes: &str) {
    for c in classes.split_whitespace() {
        w.add_css_class(c);
    }
}
unsafe extern "C" {
    // GTK has had this since 4.0, but the Rust bindings only offer it from 4.10.
    fn gtk_accessible_update_property_value(w: *mut gtk::ffi::GtkAccessible, n: std::ffi::c_int, what: *mut gtk::ffi::GtkAccessibleProperty, values: *const glib::gobject_ffi::GValue);
}
/// What a screen reader says for something that has no text of its own.
pub fn say_name(w: &impl IsA<gtk::Widget>, name: &str) {
    let mut what = [gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL];
    let value = name.to_value();
    // SAFETY: the widget is alive, and GTK copies the one name and value given here.
    unsafe { gtk_accessible_update_property_value(w.upcast_ref::<gtk::Widget>().as_ptr().cast(), 1, what.as_mut_ptr(), value.as_ptr()) }
}
pub fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

/// Text that wraps.
pub fn text(s: &str, classes: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(s).xalign(0.0).wrap(true).wrap_mode(pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).build();
    style(&l, classes);
    l
}
/// Text on one line that is cut short when there's no room.
pub fn line(s: &str, classes: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(s).xalign(0.0).ellipsize(pango::EllipsizeMode::End).single_line_mode(true).build();
    style(&l, classes);
    l
}
/// Text of at most `n` lines.
pub fn lines(s: &str, n: i32, classes: &str) -> gtk::Label {
    let l = text(s, classes);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_lines(n);
    l
}
/// Marks parts between * as bold: "Due at *9:00*." A part like [name|address] becomes a link.
pub fn rich(s: &str, classes: &str) -> gtk::Label {
    let l = text("", classes);
    let mut out = String::new();
    for (i, part) in s.split('*').enumerate() {
        let mut p = String::new();
        for (j, bit) in part.split(['[', ']']).enumerate() {
            match bit.split_once('|') {
                Some((name, url)) if j % 2 == 1 => p += &format!("<a href=\"{}\">{}</a>", glib::markup_escape_text(url), glib::markup_escape_text(name)),
                _ => p += &glib::markup_escape_text(bit),
            }
        }
        out += &if i % 2 == 1 { format!("<span weight=\"600\">{p}</span>") } else { p };
    }
    l.set_markup(&out);
    l
}

pub fn button(label: &str, classes: &str, f: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().label(label).valign(gtk::Align::Center).build();
    style(&b, classes);
    b.connect_clicked(move |_| f());
    b
}

pub fn card(classes: &str, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let c = column(0);
    c.add_css_class("card");
    style(&c, classes);
    c.append(content);
    c
}

/// The small YT, IG, X or FB label. Its color shows how the post is doing there.
pub fn code(p: Platform, s: Status) -> gtk::Label {
    let l = gtk::Label::new(Some(p.facts().code));
    l.set_valign(gtk::Align::Center);
    l.set_tooltip_text(Some(p.title()));
    let how = match s {
        Status::Posted => "posted",
        Status::Failed | Status::Missed => "wrong",
        Status::Remind | Status::ToSet => "yours",
        Status::Sending => "sending",
        _ => p.id(),
    };
    style(&l, "code");
    style(&l, how);
    l
}
pub fn codes(p: &Post) -> gtk::Box {
    let b = row(2);
    b.set_valign(gtk::Align::Center);
    for (k, t) in p.ordered() {
        b.append(&code(k, if p.draft { Status::Waiting } else { t.status }));
    }
    b
}

/// A square preview picture.
pub fn preview(path: &Path, size: i32) -> Option<gtk::Image> {
    let p = gdk::gdk_pixbuf::Pixbuf::from_file(path).ok()?;
    let side = p.width().min(p.height());
    let square = p.new_subpixbuf((p.width() - side) / 2, (p.height() - side) / 2, side, side);
    let small = square.scale_simple(size * 2, size * 2, gdk::gdk_pixbuf::InterpType::Bilinear)?;
    #[allow(deprecated)]
    let i = gtk::Image::from_paintable(Some(&gdk::Texture::for_pixbuf(&small)));
    i.set_pixel_size(size);
    i.set_overflow(gtk::Overflow::Hidden);
    style(&i, "shot");
    Some(i)
}

/// Makes anything work like a button, for mouse, touch and keyboard.
pub fn press(w: &impl IsA<gtk::Widget>, name: &str, f: impl Fn() + Clone + 'static) {
    let w = w.upcast_ref::<gtk::Widget>();
    w.add_css_class("press");
    w.set_focusable(true);
    w.set_cursor_from_name(Some("pointer"));
    say_name(w, name);
    let click = gtk::GestureClick::new();
    let g = f.clone();
    click.connect_released(move |c, _, x, y| {
        if c.widget().is_some_and(|w| w.contains(x, y)) {
            c.set_state(gtk::EventSequenceState::Claimed);
            g();
        }
    });
    w.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, k, _, _| {
        if matches!(k, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space) {
            f();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    w.add_controller(keys);
}

/// A menu of choices. `f` gets the id of the one that was picked.
pub fn choice(options: &[(String, String)], now: &str, f: impl Fn(&str) + 'static) -> gtk::DropDown {
    let names: Vec<&str> = options.iter().map(|o| o.1.as_str()).collect();
    let d = gtk::DropDown::from_strings(&names);
    d.set_valign(gtk::Align::Center);
    d.set_selected(options.iter().position(|o| o.0 == now).map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
    let ids: Vec<String> = options.iter().map(|o| o.0.clone()).collect();
    d.connect_selected_notify(move |d| {
        if let Some(id) = ids.get(d.selected() as usize) {
            f(id);
        }
    });
    d
}
pub fn options<const N: usize>(o: [(&str, &str); N]) -> Vec<(String, String)> {
    o.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Round buttons, one of which is on.
pub fn radios(options: &[(String, String)], now: &str, f: impl Fn(&str) + Clone + 'static) -> gtk::Box {
    let b = column(4);
    let mut first: Option<gtk::CheckButton> = None;
    for (id, name) in options {
        let r = check(name, id == now);
        r.set_group(first.as_ref());
        let (f, id) = (f.clone(), id.clone());
        r.connect_toggled(move |r| {
            if r.is_active() {
                f(&id);
            }
        });
        first.get_or_insert_with(|| r.clone());
        b.append(&r);
    }
    b
}
/// A check box whose text wraps.
pub fn check(name: &str, on: bool) -> gtk::CheckButton {
    let c = gtk::CheckButton::builder().active(on).build();
    let l = text(name, "");
    l.set_margin_start(5);
    c.set_child(Some(&l));
    c
}

/// A page that scrolls up and down.
pub fn scroll(content: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(content).build()
}
/// Goes to a place in a page once it has been laid out.
pub fn scroll_to(s: &gtk::ScrolledWindow, y: f64) {
    let tries = std::cell::Cell::new(0);
    s.add_tick_callback(move |s, _| {
        let a = s.vadjustment();
        a.set_value(y);
        tries.set(tries.get() + 1);
        if (a.value() - y).abs() < 1.0 && tries.get() > 1 || tries.get() > 20 { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
    });
}

// ---------- layouts that GTK doesn't have ----------

type Measure = Box<dyn Fn(&gtk::Widget, gtk::Orientation, i32) -> (i32, i32)>;
type Allocate = Box<dyn Fn(&gtk::Widget, i32, i32)>;

mod imp {
    use super::*;
    #[derive(Default)]
    pub struct Own {
        pub measure: RefCell<Option<Measure>>,
        pub allocate: RefCell<Option<Allocate>>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Own {
        const NAME: &'static str = "PostTimetableLayout";
        type Type = super::Own;
        type ParentType = gtk::LayoutManager;
    }
    impl ObjectImpl for Own {}
    impl LayoutManagerImpl for Own {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }
        fn measure(&self, w: &gtk::Widget, o: gtk::Orientation, other: i32) -> (i32, i32, i32, i32) {
            let (min, natural) = self.measure.borrow().as_ref().map_or((0, 0), |m| m(w, o, other));
            (min, natural.max(min), -1, -1)
        }
        fn allocate(&self, w: &gtk::Widget, width: i32, height: i32, _: i32) {
            if let Some(a) = self.allocate.borrow().as_ref() {
                a(w, width, height);
            }
        }
    }
}
glib::wrapper! {
    pub struct Own(ObjectSubclass<imp::Own>) @extends gtk::LayoutManager;
}
fn children(w: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> + use<> {
    std::iter::successors(w.first_child(), |c| c.next_sibling()).filter(|c| c.should_layout())
}
fn place(w: &gtk::Widget, x: i32, y: i32, width: i32, height: i32) {
    w.size_allocate(&gtk::Allocation::new(x, y, width, height), -1);
}
fn own(measure: Measure, allocate: Allocate) -> gtk::Box {
    let l: Own = glib::Object::new();
    l.imp().measure.replace(Some(measure));
    l.imp().allocate.replace(Some(allocate));
    let b = column(0);
    b.set_layout_manager(Some(l));
    b
}

/// Lays things out in rows, like words in a sentence.
pub fn wrap(gap: i32) -> gtk::Box {
    fn flow(w: &gtk::Widget, width: i32, gap: i32, put: bool) -> i32 {
        let (mut x, mut y, mut tall) = (0, 0, 0);
        let mut line: Vec<(gtk::Widget, i32, i32)> = vec![];
        let finish = |line: &mut Vec<(gtk::Widget, i32, i32)>, y: i32, tall: i32| {
            for (c, x, w) in line.drain(..) {
                if put {
                    place(&c, x, y, w, tall);
                }
            }
        };
        for c in children(w) {
            let (min, nat, ..) = c.measure(gtk::Orientation::Horizontal, -1);
            let cw = nat.min(width.max(min));
            if x > 0 && x + cw > width {
                finish(&mut line, y, tall);
                (x, y, tall) = (0, y + tall + gap, 0);
            }
            let ch = c.measure(gtk::Orientation::Vertical, cw).1;
            line.push((c, x, cw));
            x += cw + gap;
            tall = tall.max(ch);
        }
        finish(&mut line, y, tall);
        y + tall
    }
    own(
        Box::new(move |w, o, other| {
            if o == gtk::Orientation::Horizontal {
                let (mut min, mut nat) = (0, 0);
                for c in children(w) {
                    let m = c.measure(o, -1);
                    min = min.max(m.0);
                    nat += m.1 + if nat > 0 { gap } else { 0 };
                }
                (min, nat)
            } else {
                let h = flow(w, if other < 0 { i32::MAX / 2 } else { other }, gap, false);
                (h, h)
            }
        }),
        Box::new(move |w, width, _| {
            flow(w, width, gap, true);
        }),
    )
}

/// Columns of the same width, whatever is in them. Contents that don't fit are cut off.
pub fn even(cells: &[gtk::Widget], gap: i32) -> gtk::Box {
    let n = cells.len().max(1) as i32;
    let b = own(
        Box::new(move |w, o, other| {
            if o == gtk::Orientation::Horizontal {
                return (0, 0);
            }
            let each = if other < 0 { -1 } else { (other - gap * (n - 1)) / n };
            children(w).fold((0, 0), |a, c| {
                let least = c.measure(gtk::Orientation::Horizontal, -1).0;
                let m = c.measure(o, if each < 0 { -1 } else { each.max(least) });
                (a.0.max(m.0), a.1.max(m.1))
            })
        }),
        Box::new(move |w, width, height| {
            let edge = |i: i32| (width + gap) * i / n;
            for (i, c) in children(w).enumerate() {
                let i = i as i32;
                let cw = edge(i + 1) - gap - edge(i);
                place(&c, edge(i), 0, cw.max(c.measure(gtk::Orientation::Horizontal, -1).0), height);
            }
        }),
    );
    for c in cells {
        c.set_overflow(gtk::Overflow::Hidden);
        b.append(c);
    }
    b
}

/// Where something goes in a day column: which lane out of how many, and how far down.
#[derive(Clone, Copy)]
pub struct Spot {
    pub lane: i32,
    pub lanes: i32,
    pub y: i32,
    pub height: i32,
}
/// A column of a fixed height with things at exact places.
pub fn lanes(height: i32, items: Vec<(gtk::Widget, Spot)>) -> gtk::Box {
    let spots: Vec<Spot> = items.iter().map(|i| i.1).collect();
    let b = own(
        Box::new(move |_, o, _| if o == gtk::Orientation::Horizontal { (0, 0) } else { (height, height) }),
        Box::new(move |w, width, _| {
            for (c, s) in children(w).zip(&spots) {
                let each = (width - 4) / s.lanes;
                let least = c.measure(gtk::Orientation::Horizontal, -1).0;
                place(&c, 2 + each * s.lane, s.y, (each - 2).max(least), s.height.max(c.measure(gtk::Orientation::Vertical, -1).0));
            }
        }),
    );
    for (w, _) in items {
        w.set_overflow(gtk::Overflow::Hidden);
        b.append(&w);
    }
    b
}

/// Keeps a page from getting wider than is comfortable to read.
pub fn narrow(max: i32, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = own(
        Box::new(move |w, o, other| {
            let Some(c) = w.first_child() else { return (0, 0) };
            let m = c.measure(o, if o == gtk::Orientation::Vertical && other >= 0 { other.min(max) } else { other });
            (m.0, if o == gtk::Orientation::Horizontal { m.1.min(max) } else { m.1 })
        }),
        Box::new(move |w, width, height| {
            if let Some(c) = w.first_child() {
                place(&c, 0, 0, width.min(max), height);
            }
        }),
    );
    b.append(content);
    b
}

//! How dates, posts and their state are described.

use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};
use core_engine::alerts::title_of;
use core_engine::rules::{self};
use core_engine::*;
use gtk::glib;
use std::process::Command;
use std::sync::LazyLock;

// ---------- dates ----------

pub fn local(ms: i64) -> NaiveDateTime {
    Local.timestamp_millis_opt(ms).single().unwrap_or_default().naive_local()
}
pub fn ms(t: NaiveDateTime) -> i64 {
    // An hour that is skipped when the clocks change counts as the one after it.
    let l = Local.from_local_datetime(&t).earliest().or_else(|| Local.from_local_datetime(&(t + chrono::TimeDelta::hours(1))).earliest());
    l.map_or(0, |l| l.timestamp_millis())
}
pub fn at(d: NaiveDate, h: u32, m: u32) -> i64 {
    ms(d.and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default()))
}
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}
pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    if days < 0 { d.checked_sub_days(Days::new(-days as u64)) } else { d.checked_add_days(Days::new(days as u64)) }.unwrap_or(d)
}
pub fn month_start(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}
/// 0 for Monday to 6 for Sunday, from the system's language settings.
static WEEK_STARTS: LazyLock<i64> = LazyLock::new(|| {
    let out = Command::new("locale").args(["first_weekday", "week-1stday"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut lines = out.lines();
    let first: i64 = lines.next().and_then(|s| s.parse().ok()).unwrap_or(2);
    // The second line is a date: 30 November 1997 was a Sunday, 1 December a Monday.
    let from_monday = lines.next() == Some("19971201");
    (first - 1 + if from_monday { 0 } else { 6 }).rem_euclid(7)
});
pub fn week_start(d: NaiveDate) -> NaiveDate {
    plus(d, -(d.weekday().num_days_from_monday() as i64 - *WEEK_STARTS).rem_euclid(7))
}

/// Written the way the system's language does.
fn say(t: NaiveDateTime, format: &str) -> String {
    glib::DateTime::from_local(t.year(), t.month() as i32, t.day() as i32, t.hour() as i32, t.minute() as i32, 0.0).and_then(|d| d.format(format)).map(|s| s.trim().to_string()).unwrap_or_default()
}
/// Does this language write 9:07 PM rather than 21:07?
static TWELVE: LazyLock<bool> = LazyLock::new(|| {
    let sample = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(21, 7, 0).unwrap();
    !say(sample, "%X").contains("21")
});
fn clock(t: NaiveDateTime) -> String {
    say(t, if *TWELVE { "%-I:%M %p" } else { "%H:%M" })
}
pub fn hour(h: u32) -> String {
    let t = today().and_hms_opt(h, 0, 0).unwrap_or_default();
    say(t, if *TWELVE { "%-I %p" } else { "%H:%M" })
}
pub fn time(t: i64) -> String {
    clock(local(t))
}
pub fn day(t: i64) -> String {
    say(local(t), "%a %-d %b")
}
pub fn stamp(t: i64) -> String {
    format!("{}, {}", day(t), time(t))
}
pub fn date(d: NaiveDate, format: &str) -> String {
    say(d.and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default()), format)
}
pub fn long(d: NaiveDate) -> String {
    date(d, "%A %-d %B")
}

// ---------- numbers and names ----------

pub fn posts(n: usize) -> String {
    if n == 1 { "1 post".into() } else { format!("{n} posts") }
}
pub fn files(n: usize) -> String {
    if n == 1 { "1 file".into() } else { format!("{n} files") }
}
pub fn size(b: u64) -> String {
    if b == 0 { "0 MB".into() } else { glib::format_size(b).to_string() }
}
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
pub fn join(x: &[&str]) -> String {
    match x {
        [] => String::new(),
        [one] => one.to_string(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}
/// What the platform's own scheduler is called.
pub fn scheduler(p: Platform) -> String {
    format!("{}'s scheduler", p.title())
}

// ---------- posts ----------

pub fn is_alert(p: &Post) -> bool {
    p.any(Status::Failed) || p.any(Status::Missed)
}
pub fn is_todo(t: &Target) -> bool {
    matches!(t.status, Status::Failed | Status::Missed | Status::Remind | Status::ToSet)
}
pub fn needs_you(p: &Post) -> bool {
    p.targets.values().any(is_todo)
}
pub fn movable(p: &Post) -> bool {
    !p.draft && !p.is_busy() && p.targets.values().any(|t| !t.is_posted())
}

pub fn title(db: &Database, p: &Post) -> String {
    let t = title_of(p);
    if t != "Untitled post" {
        return t;
    }
    db.items(p).next().map(|m| m.name.clone()).filter(|n| !n.is_empty()).unwrap_or(t)
}

pub fn status(e: &Engine, p: &Post, k: Platform, t: &Target) -> String {
    if p.draft {
        return "draft".into();
    }
    let (name, theirs, ahead) = (k.title(), scheduler(k), p.at() > now());
    match t.status {
        Status::Posted if t.assumed => return format!("left to {theirs} for {}", stamp(p.at())),
        Status::Posted => return if t.posted_at > 0 { format!("posted {}", stamp(t.posted_at)) } else { "posted".into() },
        Status::Sending => return if ahead { format!("going to {theirs} now") } else { "being sent now".into() },
        Status::Handed if t.manual => return format!("you scheduled it on {name} for {}", stamp(p.at())),
        Status::Handed if t.stale && ahead => return format!("{}your change hasn't reached {name} yet", if e.net.is_offline() { "offline, so " } else { "" }),
        Status::Handed => return if ahead { format!("{theirs} has it and will release it on time") } else { format!("with {name}, checking that it went out") },
        Status::ToSet if !t.moved => return "ready for you to schedule there".into(),
        Status::ToSet if e.reach(k, p.at()) == Reach::Beyond => return format!("delete the one you scheduled on {name}, because the new time is too far ahead"),
        Status::ToSet => return format!("change it on {name} too"),
        Status::Remind => return "ready for you to post".into(),
        Status::Missed => return "late. This Pi was off or offline at the set time".into(),
        Status::Failed => return t.error.clone().unwrap_or_else(|| "failed".into()),
        Status::Waiting => {}
    }
    if t.held {
        let ask = e.db().settings.when_offline == "ask" && !t.asap;
        return if ahead { "waiting for the internet" } else if ask { "waiting for the internet. You'll be asked when it's back" } else { "waiting for the internet. Goes out when it's back" }.into();
    }
    if let Some(m) = &t.error {
        return format!("{m} Trying again at {}.", time(t.next_try));
    }
    let far = e.reach(k, p.at()) == Reach::Beyond;
    let from = day(e.opens_at(k, p.at()));
    match e.way(k, t) {
        Way::App => "Post Timetable will post it".into(),
        Way::HandOver if far => format!("kept here until {from}, then goes to {theirs}"),
        Way::HandOver if e.reach(k, p.at()) == Reach::Soon => "Post Timetable will post it".into(),
        Way::HandOver => format!("going to {theirs}"),
        Way::HandSet if far => format!("kept here until {from}, then you schedule it on {name}"),
        _ => "will remind you to post".into(),
    }
}

/// How a post is doing, in one line.
pub fn summary(e: &Engine, p: &Post) -> String {
    let wrong = |t: &Target| matches!(t.status, Status::Failed | Status::Missed);
    let notable = |t: &Target| t.error.is_some() || t.held || matches!(t.status, Status::Remind | Status::ToSet | Status::Sending);
    if let Some((k, t)) = p.ordered().find(|(_, t)| wrong(t)).or_else(|| p.ordered().find(|(_, t)| notable(t))) {
        return format!("{}: {}", k.title(), status(e, p, k, t));
    }
    if p.is_done() {
        return "Posted".into();
    }
    let mut said: Vec<String> = vec![];
    for (k, t) in p.ordered().filter(|(_, t)| !t.is_posted()) {
        let way = e.way(k, t);
        let s = if t.status == Status::Handed {
            format!("With {}", scheduler(k))
        } else if matches!(way, Way::HandOver | Way::HandSet) && e.reach(k, p.at()) == Reach::Beyond {
            format!("{} from {}", k.title(), day(e.opens_at(k, p.at())))
        } else if matches!(way, Way::App | Way::HandOver) {
            "Automatic".into()
        } else {
            "Reminder".into()
        };
        if !said.contains(&s) {
            said.push(s);
        }
    }
    said.join(", ")
}

pub fn tally(all: &[Post]) -> String {
    let done = all.iter().filter(|p| p.is_done()).count();
    let you = all.iter().filter(|p| needs_you(p)).count();
    let rest = all.len() - done - you;
    if all.len() > 1 {
        for (n, s) in [(done, "all posted"), (rest, "all coming up"), (you, "all waiting for you")] {
            if n == all.len() {
                return s.into();
            }
        }
    }
    [(done, "posted"), (rest, "coming up"), (you, if you == 1 { "needs you" } else { "need you" })].iter().filter(|(n, _)| *n > 0).map(|(n, s)| format!("{n} {s}")).collect::<Vec<_>>().join(", ")
}

/// Who posts it on this platform: "app", "platform" or "hand".
pub fn who(db: &Database, p: Platform, t: &Target) -> &'static str {
    let on = db.connected(p);
    if t.by_hand {
        "hand"
    } else if rules::by_platform(p, t, &db.settings, on) {
        "platform"
    } else if on {
        "app"
    } else {
        "hand"
    }
}

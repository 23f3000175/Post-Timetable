//! Everything Post Timetable does except the screen.
//!
//! The engine runs on one thread, inside GLib's main loop. Only network and disk work happen elsewhere,
//! so nothing here needs a lock.

pub mod alerts;
pub mod engine;
pub mod files;
pub mod meta;
pub mod models;
pub mod rules;
pub mod signin;
pub mod store;
pub mod web;
pub mod x;
pub mod youtube;

pub use alerts::{Alert, AlertKind, AlertView, Alerts};
pub use engine::{Engine, PostEdit};
pub use models::*;
pub use rules::{Findings, Platform, Reach, Way};
pub use store::Store;

use std::time::Duration;

/// Runs slow work on a thread of its own and waits for the result without holding up the app.
pub async fn unblock<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(job());
    });
    rx.recv().await.expect("the worker thread stopped")
}

pub async fn sleep(ms: f64) {
    glib::timeout_future(Duration::from_secs_f64(ms.max(0.0) / 1000.0)).await
}

pub fn spawn(job: impl Future<Output = ()> + 'static) {
    glib::MainContext::ref_thread_default().spawn_local(job);
}

/// A random id or secret of `n` bytes.
pub fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    getrandom::fill(&mut b).expect("the system has no random numbers");
    b
}

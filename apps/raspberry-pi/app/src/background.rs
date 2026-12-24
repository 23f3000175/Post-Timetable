//! Starting together with the Pi, and waiting for the right time after a restart.

use core_engine::*;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "io.github.post_timetable.PostTimetable";

fn autostart() -> PathBuf {
    glib::user_config_dir().join("autostart").join(format!("{APP_ID}.desktop"))
}
pub fn starts_with_pi() -> bool {
    autostart().exists()
}
pub fn start_with_pi(on: bool) -> Res<()> {
    let file = autostart();
    let no = |e: std::io::Error| Problem::new(format!("That couldn't be changed: {e}"));
    if !on {
        return if file.exists() { fs::remove_file(&file).map_err(no) } else { Ok(()) };
    }
    let exe = std::env::current_exe().map_err(no)?;
    fs::create_dir_all(file.parent().unwrap()).map_err(no)?;
    let path = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%");
    fs::write(&file, format!("[Desktop Entry]\nType=Application\nName=Post Timetable\nComment=Sends your posts at their set time\nTryExec={}\nExec=\"{path}\" --background\nIcon={APP_ID}\nTerminal=false\n", exe.display())).map_err(no)
}

/// A Raspberry Pi has no clock that runs while it's unplugged. After a power cut its time is wrong until it has asked
/// the internet, so nothing should go out before that.
pub struct Clock {
    online_since: std::cell::Cell<Option<std::time::Instant>>,
}
impl Clock {
    pub fn new() -> Self {
        Clock { online_since: None.into() }
    }
    pub fn is_right(&self) -> bool {
        let sync = Path::new("/run/systemd/timesync");
        if !sync.is_dir() || sync.join("synchronized").exists() {
            return true;
        }
        // The network may block time servers. Don't wait forever.
        if !gio::NetworkMonitor::default().is_network_available() {
            self.online_since.set(None);
            return false;
        }
        let since = self.online_since.get().unwrap_or_else(std::time::Instant::now);
        self.online_since.set(Some(since));
        since.elapsed().as_secs() > 120
    }
}

use crate::files;
use crate::models::*;
use crate::rules;
use std::cell::{Ref, RefCell, RefMut};
use std::fs::{self, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Everything lives in one folder that only this user can open: a JSON file plus any copied media.
pub struct Store {
    pub folder: PathBuf,
    /// Where to look for files that were moved.
    pub home: PathBuf,
    db: RefCell<Database>,
    changed: RefCell<Rc<dyn Fn()>>,
    /// Why the last save didn't work, until one does.
    pub problem: RefCell<Option<String>>,
}

impl Store {
    pub fn open(folder: &Path, home: &Path) -> Res<Store> {
        let no = |e: std::io::Error| Problem::new(format!("The folder {} can't be used: {e}", folder.display()));
        fs::create_dir_all(folder.join("media")).map_err(no)?;
        fs::set_permissions(folder, Permissions::from_mode(0o700)).map_err(no)?;
        let read = |name: &str| fs::read(folder.join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let db = if !folder.join("timetable.json").exists() && !folder.join("timetable.json.bak").exists() {
            Database::default()
        } else {
            read("timetable.json").or_else(|| read("timetable.json.bak")).ok_or_else(|| Problem::new("Your saved posts can't be read. Nothing has been deleted."))?
        };
        Ok(Store { folder: folder.into(), home: home.into(), db: db.into(), changed: RefCell::new(Rc::new(|| ())), problem: None.into() })
    }

    pub fn db(&self) -> Ref<'_, Database> {
        self.db.borrow()
    }
    pub fn edit(&self) -> RefMut<'_, Database> {
        self.db.borrow_mut()
    }
    pub fn on_change(&self, f: impl Fn() + 'static) {
        *self.changed.borrow_mut() = Rc::new(f);
    }
    pub fn announce(&self) {
        let f = self.changed.borrow().clone();
        f();
    }

    pub fn save(&self) {
        let done = self.write();
        *self.problem.borrow_mut() = done.err().map(|e| format!("Your changes couldn't be saved: {e}"));
        self.announce();
    }
    /// Writes a new file and swaps it in, so a power cut never leaves half a timetable.
    fn write(&self) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(&*self.db())?;
        let (file, new, old) = (self.folder.join("timetable.json"), self.folder.join("timetable.json.tmp"), self.folder.join("timetable.json.bak"));
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        f.write_all(&data)?;
        f.sync_all()?;
        if file.exists() {
            fs::rename(&file, &old)?;
        }
        fs::rename(&new, &file)?;
        fs::File::open(&self.folder)?.sync_all()
    }

    pub fn copy_of(&self, m: &MediaItem) -> PathBuf {
        self.folder.join("media").join(&m.file)
    }
    pub fn thumb_of(&self, id: &str) -> PathBuf {
        self.folder.join("media").join(format!("{id}.thumb.jpg"))
    }
    /// The file to send: the user's own, or the app's copy.
    pub fn source_of(&self, m: &MediaItem) -> PathBuf {
        m.path.as_ref().map_or_else(|| self.copy_of(m), PathBuf::from)
    }

    pub async fn locate(&self, m: &MediaItem, search: bool) -> Option<MediaItem> {
        let places = search.then(|| (files::places(&self.db(), &self.home), self.folder.clone()));
        files::locate(m.clone(), places).await
    }

    /// Delete the app's copies once their posts are out. Never touches an original.
    pub fn delete_spent(&self, hours: Option<f64>) -> usize {
        let Some(hours) = hours else { return 0 };
        let spent: Vec<MediaItem> = {
            let db = self.db();
            rules::media_done_at(&db).into_iter().filter(|(_, at)| *at + (hours * HOUR as f64) as i64 <= now()).filter_map(|(id, _)| db.media.get(&id).cloned()).collect()
        };
        let mut n = 0;
        for m in spent {
            if m.path.is_none() && drop_file(&self.copy_of(&m)) {
                if let Some(m) = self.edit().media.get_mut(&m.id) {
                    m.gone = now();
                }
                n += 1;
            }
        }
        if n > 0 {
            self.save();
        }
        n
    }

    pub fn drop_unused_media(&self, older_than: i64) {
        let unused: Vec<MediaItem> = {
            let db = self.db();
            db.media.values().filter(|m| now() - m.added_at >= older_than && !db.posts.iter().any(|p| p.media.contains(&m.id))).cloned().collect()
        };
        for m in unused {
            if m.path.is_none() && !drop_file(&self.copy_of(&m)) {
                continue;
            }
            drop_file(&self.thumb_of(&m.id));
            self.edit().media.remove(&m.id);
        }
    }

    /// Starts an item for a photo or video of this type.
    pub fn item(name: &str, mime: &str) -> Res<MediaItem> {
        let ending = match mime {
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            "video/mp4" => "mp4",
            "video/quicktime" => "mov",
            "video/webm" => "webm",
            _ => return fail("Use a photo, a GIF, or an MP4, MOV or WebM video."),
        };
        let id = new_id();
        let kind = if mime.starts_with("video/") { "video" } else { "image" };
        Ok(MediaItem { file: format!("{id}.{ending}"), id, name: name.into(), mime: mime.into(), kind: kind.into(), added_at: now(), ..Default::default() })
    }
    pub fn add(&self, m: MediaItem) {
        self.edit().media.insert(m.id.clone(), m);
    }
}

fn drop_file(p: &Path) -> bool {
    !p.exists() || fs::remove_file(p).is_ok()
}

pub fn new_id() -> String {
    crate::random(8).iter().map(|b| format!("{b:02x}")).collect()
}

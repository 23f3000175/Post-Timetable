//! The user's own photos and videos, used where they are, and found again when they were moved.

use crate::models::*;
use crate::unblock;
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub struct Facts {
    pub size: u64,
    pub mtime: f64,
}

pub fn facts(path: &Path) -> Option<Facts> {
    let m = fs::metadata(path).ok()?;
    let mtime = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as f64;
    (m.is_file() && m.len() > 0).then_some(Facts { size: m.len(), mtime })
}

/// A fingerprint from the first and last 64 KB.
pub fn fingerprint(path: &Path, size: u64) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut part = vec![0; size.min(65536) as usize];
    let mut hash = Sha256::new();
    f.read_exact(&mut part).ok()?;
    hash.update(&part);
    f.seek(SeekFrom::Start(size - part.len() as u64)).ok()?;
    f.read_exact(&mut part).ok()?;
    hash.update(&part);
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// What to look for, and where to look first.
pub struct Search {
    pub name: String,
    pub size: u64,
    pub sig: String,
    /// Also accept another name, as long as the ending is the same.
    pub renamed: bool,
    pub limit: Duration,
    pub start: Vec<PathBuf>,
    /// The app's own folder.
    pub skip: PathBuf,
}

/// Looks through the user's folders for a file with the same content.
pub fn find(s: &Search) -> Option<PathBuf> {
    let until = Instant::now() + s.limit;
    let ending = |n: &str| n.rsplit('.').next().unwrap_or("").to_lowercase();
    let want = ending(&s.name);
    let mut queue: VecDeque<(PathBuf, u32)> = s.start.iter().map(|d| (d.clone(), 0)).collect();
    let mut seen = HashSet::new();
    while let Some((dir, depth)) = queue.pop_front() {
        if Instant::now() > until {
            return None;
        }
        if depth > 12 || dir == s.skip || !seen.insert(dir.clone()) {
            continue;
        }
        for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let Ok(kind) = f.file_type() else { continue };
            let name = f.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if !name.starts_with('.') && name != "node_modules" {
                    queue.push_back((f.path(), depth + 1));
                }
            } else if kind.is_file()
                && (if s.renamed { ending(&name) == want } else { name == s.name })
                && f.metadata().is_ok_and(|m| m.len() == s.size)
                && fingerprint(&f.path(), s.size).as_deref() == Some(&s.sig)
            {
                return Some(f.path());
            }
        }
    }
    None
}

/// Folders where files probably are, the likeliest first.
pub fn places(db: &Database, home: &Path) -> Vec<PathBuf> {
    let mut known: Vec<&MediaItem> = db.media.values().filter(|m| m.path.is_some()).collect();
    known.sort_by_key(|m| -m.added_at);
    let recent = known.iter().filter_map(|m| Path::new(m.path.as_ref()?).parent().map(Path::to_path_buf));
    recent.chain(["Videos", "Downloads", "Desktop", "Pictures", "Documents"].iter().map(|d| home.join(d))).chain([home.to_path_buf()]).collect()
}

/// Is it still there? Returns it with what changed: a new version, name or place. None when it's gone.
pub async fn locate(mut m: MediaItem, search: Option<(Vec<PathBuf>, PathBuf)>) -> Option<MediaItem> {
    let path = PathBuf::from(m.path.clone()?);
    unblock(move || {
        if let Some(f) = facts(&path) {
            if f.size != m.size || f.mtime != m.mtime {
                m.sig = Some(fingerprint(&path, f.size)?);
                m.size = f.size;
                m.mtime = f.mtime;
            }
            return Some(m);
        }
        let (start, skip) = search?;
        let hit = find(&Search { name: m.name.clone(), size: m.size, sig: m.sig.clone()?, renamed: true, limit: Duration::from_secs(20), start, skip })?;
        m.mtime = facts(&hit)?.mtime;
        m.name = hit.file_name()?.to_string_lossy().into_owned();
        m.path = Some(hit.to_string_lossy().into_owned());
        Some(m)
    })
    .await
}

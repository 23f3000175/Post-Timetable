// Everything lives in ~/.local/share/post-timetable: one JSON file plus the media
// you add. It is outside the app folder, so replacing the app keeps your posts.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spentMedia } from '../public/rules.js';

export const DATA = process.env.DATA_DIR || path.join(process.env.XDG_DATA_HOME || path.join(os.homedir(), '.local/share'), 'post-timetable');
export const MEDIA = path.join(DATA, 'media');
fs.mkdirSync(MEDIA, { recursive: true, mode: 0o700 });
const file = path.join(DATA, 'timetable.json');

const empty = { posts: [], media: {}, accounts: {}, settings: { whenOffline: 'send', graceMinutes: 120, xLong: false, via: {}, days: {}, beyond: 'platform', deleteAfterHours: null, keepCopies: false } };
export const db = load();

function load() {
  if (!fs.existsSync(file)) return structuredClone(empty);
  let saved;
  try {
    saved = JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    // Keep the unreadable file so nothing is lost, and stop rather than start blank.
    console.error(`\n  ${file} can't be read. Restore it from ${file}.bak, then start again.\n`);
    process.exit(1);
  }
  return { ...structuredClone(empty), ...saved, settings: { ...empty.settings, ...saved.settings } };
}

const listeners = new Set();
export const onChange = fn => (listeners.add(fn), () => listeners.delete(fn));

export function save() {
  const tmp = file + '.tmp';
  fs.writeFileSync(tmp, JSON.stringify(db, null, 1), { mode: 0o600 });
  if (fs.existsSync(file)) fs.copyFileSync(file, file + '.bak');
  fs.renameSync(tmp, file);
  poke();
}
export const poke = () => { for (const fn of listeners) fn(); };

// path: the user's own file, used where it is. Without one, the app has a copy.
export const mediaPath = id => db.media[id].path || path.join(MEDIA, db.media[id].file);

// Delete the app's copies once their posts are out. The small preview stays for the history.
export function deleteSpent(hours = db.settings.deleteAfterHours) {
  if (hours === null) return 0;
  let n = 0;
  for (const id of spentMedia(db.posts, db.media, hours)) {
    if (db.media[id].path) continue; // never an original
    try { fs.rmSync(path.join(MEDIA, db.media[id].file), { force: true }); } catch (e) { console.error('Could not delete a file:', e.message); continue; }
    db.media[id].gone = Date.now();
    n++;
  }
  if (n) save();
  return n;
}

export function dropUnusedMedia(olderThan = 0) {
  const used = new Set(db.posts.flatMap(p => p.media));
  for (const [id, m] of Object.entries(db.media)) {
    if (used.has(id) || Date.now() - m.addedAt < olderThan) continue;
    if (!m.path) fs.rmSync(path.join(MEDIA, m.file), { force: true }); // never an original
    fs.rmSync(path.join(MEDIA, id + '.thumb.jpg'), { force: true });
    delete db.media[id];
  }
}

// Finds the original of a file the user picked. The browser only passes on its
// name, size and contents, so look through their folders for the same file.
import fs from 'node:fs/promises';
import crypto from 'node:crypto';
import os from 'node:os';
import path from 'node:path';
import { db, save, DATA } from './store.js';

const PART = 65536;
const HOME = process.env.FIND_HOME || os.homedir();
const SKIP = new Set(['node_modules', 'snap', '__pycache__', 'miniconda3', 'anaconda3', 'lost+found', 'proc', 'sys']);

// The same fingerprint the page makes: the first and last 64 KB.
export async function fingerprint(file, size) {
  const f = await fs.open(file);
  try {
    const n = Math.min(PART, size), head = Buffer.alloc(n), tail = Buffer.alloc(n);
    await f.read(head, 0, n, 0);
    await f.read(tail, 0, n, size - n);
    return crypto.createHash('sha256').update(head).update(tail).digest('hex');
  } finally { await f.close(); }
}

function places() {
  const recent = Object.values(db.media).filter(m => m.path).sort((a, b) => b.addedAt - a.addedAt).map(m => path.dirname(m.path));
  const user = os.userInfo().username;
  return [...new Set([...recent, ...['Videos', 'Downloads', 'Desktop', 'Pictures', 'Documents'].map(d => path.join(HOME, d)), HOME,
    ...(process.env.FIND_HOME ? [] : [`/media/${user}`, `/run/media/${user}`, '/mnt'])])];
}

// anyName: also look at files that were renamed.
export async function find({ name, size, sig }, { anyName = false, limit = 8000 } = {}) {
  const until = Date.now() + limit, seen = new Set(), ext = path.extname(name).toLowerCase();
  const queue = places().map(d => [d, 0]);
  while (queue.length && Date.now() < until) {
    const [dir, depth] = queue.shift();
    if (seen.has(dir) || dir === DATA || depth > 12) continue;
    seen.add(dir);
    const entries = await fs.readdir(dir, { withFileTypes: true }).catch(() => []);
    for (const e of entries) {
      const full = path.join(dir, e.name);
      if (e.isDirectory()) { if (!e.name.startsWith('.') && !SKIP.has(e.name)) queue.push([full, depth + 1]); continue; }
      if (!e.isFile() || (anyName ? path.extname(e.name).toLowerCase() !== ext : e.name !== name)) continue;
      const s = await fs.stat(full).catch(() => null);
      if (s?.size === size && (await fingerprint(full, size).catch(() => '')) === sig) return { path: full, mtime: s.mtimeMs };
    }
  }
  return null;
}

// Is a linked file still there? Follows it if it was moved or renamed.
export async function locate(m, { search = true } = {}) {
  const s = await fs.stat(m.path).catch(() => null);
  if (s?.isFile() && s.size) {
    if (s.size !== m.size || s.mtimeMs !== m.mtime) {
      // Saved again under the same name: use the new version.
      const sig = await fingerprint(m.path, s.size).catch(() => null);
      if (!sig) return false;
      Object.assign(m, { size: s.size, mtime: s.mtimeMs, sig });
    }
    return true;
  }
  if (!search) return false;
  const hit = await find(m, { anyName: true, limit: 20000 });
  if (hit) Object.assign(m, hit, { name: path.basename(hit.path) });
  return !!hit;
}

// Once a minute, make sure files that are still needed haven't gone missing.
let running = false;
export async function checkFiles() {
  if (running) return;
  running = true;
  try {
    const needed = new Set(db.posts.filter(p => p.draft || Object.values(p.targets).some(t => t.status !== 'posted')).flatMap(p => p.media));
    let changed = false;
    for (const id of needed) {
      const m = db.media[id];
      if (!m?.path) continue;
      const was = JSON.stringify([m.path, m.size, m.mtime, m.missing]);
      // A full search takes a while, so do it when the file goes missing and then every half hour.
      const search = !m.missing || Date.now() - (m.searched || 0) > 1800000 * Number(process.env.RETRY_SCALE || 1);
      const ok = await locate(m, { search });
      if (!ok && search) m.searched = Date.now();
      if (ok) delete m.missing; else m.missing = true;
      if (JSON.stringify([m.path, m.size, m.mtime, m.missing]) !== was) changed = true;
    }
    if (changed) save();
  } finally { running = false; }
}

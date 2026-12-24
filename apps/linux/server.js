import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';
import { db, save, onChange, MEDIA, mediaPath, dropUnusedMedia, deleteSpent } from './lib/store.js';
import { tick, recover, postLate, takeBack, setBeyond } from './lib/scheduler.js';
import { isOffline } from './lib/net.js';
import * as alert from './lib/alert.js';
import { find as findOriginal, checkFiles } from './lib/find.js';
import { call, base } from './lib/http.js';
import * as youtube from './lib/youtube.js';
import * as x from './lib/x.js';
import { pagesFor } from './lib/meta.js';
import { check, textFor, timing, ORDER, PLATFORMS } from './public/rules.js';

const PORT = Number(process.env.PORT || 4680);
const PUBLIC = path.join(path.dirname(fileURLToPath(import.meta.url)), 'public');
const AUTOSTART = path.join(os.homedir(), '.config/systemd/user/default.target.wants/post-timetable.service');
const HOME = `http://127.0.0.1:${PORT}`;
const id = () => crypto.randomBytes(8).toString('hex');
const pending = new Map(); // sign-ins in progress
let metaPages = null;      // Pages waiting for the user to pick one

class Bad extends Error { constructor(msg, status = 400) { super(msg); this.status = status; } }

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.txt': 'text/plain; charset=utf-8' };
const ACCEPT = { 'image/jpeg': 'jpg', 'image/gif': 'gif', 'video/mp4': 'mp4', 'video/quicktime': 'mov', 'video/webm': 'webm' };

function state() {
  const accounts = {};
  for (const [p, a] of Object.entries(db.accounts)) accounts[p] = { label: a.label, problem: a.problem || null, connectedAt: a.connectedAt };
  return { posts: db.posts, media: db.media, accounts, settings: db.settings, offline: isOffline(), alerts: alert.working, startsWithComputer: fs.existsSync(AUTOSTART), redirect: { youtube: `${HOME}/auth/youtube/callback`, x: `${HOME}/auth/x/callback` } };
}

async function json(req) {
  let s = '';
  for await (const c of req) { s += c; if (s.length > 2e6) throw new Bad('Too much data.', 413); }
  try { return s ? JSON.parse(s) : {}; } catch { throw new Bad('Unreadable request.'); }
}

const find = pid => db.posts.find(p => p.id === pid) || (() => { throw new Bad('That post no longer exists.', 404); })();
const DONE = ['posted'];
const str = (v, max = 70000) => (typeof v === 'string' ? v.slice(0, max) : '');

const texts = post => Object.fromEntries(Object.keys(post.targets).map(p => [p, textFor(post, p)]));
const held = t => !!t?.remoteId && t.status !== 'posted';
const busy = post => Object.values(post.targets).some(t => t.status === 'sending');
// The platform is releasing it about now, so changes would come too late.
const leaving = post => Object.values(post.targets).some(t => t.status === 'handed' && !t.manual && post.when <= Date.now() + 60000);
function free(post) {
  if (busy(post)) throw new Bad('This post is being sent right now. Try again in a moment.', 409);
  if (leaving(post)) throw new Bad('This post is going out right now. Try again in a few minutes.', 409);
}

async function applyEdits(post, body) {
  free(post);
  const media = Array.isArray(body.media) ? body.media.map(String) : [];
  if (media.some(m => !db.media[m] || db.media[m].gone)) throw new Bad('A photo or video in this post has been deleted from the app. Remove it here and add it again.');
  const lost = media.map(m => db.media[m]).find(m => m.path && !fs.existsSync(m.path));
  // Platforms that already have the file don't need it again. Facebook does, if the post changes.
  const uses = p => { const old = post.targets[p]; return body.targets?.[p] && old?.status !== 'posted' && !old?.manual && !(p === 'youtube' && held(old)); };
  if (lost && !body.draft && ORDER.some(uses)) throw new Bad(`"${lost.name}" isn't at ${lost.path} any more. Put it back, or remove it here and add it again.`);
  const swapped = media.join() !== post.media.join();
  if (held(post.targets.youtube) && body.targets?.youtube && swapped) throw new Bad('YouTube already has this video, so the file can\'t be swapped. Turn off YouTube for this post, or make a new post.');

  const build = () => {
    const targets = {};
    for (const p of ORDER) {
      const old = post.targets[p], want = body.targets?.[p];
      if (old && DONE.includes(old.status)) { targets[p] = old; continue; }
      if (!want) continue;
      const t = { status: 'waiting', ...old, text: typeof want.text === 'string' ? str(want.text) : null };
      const choice = v => (['app', 'platform'].includes(v) ? v : null);
      if (!held(old) && !old?.manual) Object.assign(t, { byHand: !!want.byHand, via: choice(want.via) });
      t.beyondPick = choice(want.beyondPick);
      if (p === 'youtube') Object.assign(t, {
        title: str(want.title, 300), tags: str(want.tags, 1000), category: /^\d+$/.test(want.category) ? want.category : '22',
        privacy: ['public', 'unlisted', 'private'].includes(want.privacy) ? want.privacy : 'public', kids: !!want.kids,
      });
      targets[p] = t;
    }
    return { ...post, caption: str(body.caption), media, targets, draft: !!body.draft, when: Number.isFinite(body.when) ? body.when : null };
  };
  let next = build();
  if (!next.draft) {
    if (!Object.keys(next.targets).length) throw new Bad('Pick at least one place to post.');
    if (!next.when) throw new Bad('Pick a date and time.');
    const open = { ...next, targets: Object.fromEntries(Object.entries(next.targets).filter(([, t]) => !DONE.includes(t.status))) };
    if (Object.keys(open.targets).length && next.when < Date.now() - 60000) throw new Bad('That time has already passed.');
    for (const [p, r] of Object.entries(check(open, db.media, db.settings))) if (r.errors.length) throw new Bad(`${PLATFORMS[p].name}: ${r.errors[0]}`);
  } else {
    const p = ORDER.find(k => next.targets[k] && (held(post.targets[k]) || post.targets[k]?.manual));
    if (p) throw new Bad(`${PLATFORMS[p].name} already has this post, so it can't go back to being a draft. Turn off ${PLATFORMS[p].name} first.`);
  }
  // Take it off platforms that were turned off, before anything changes here.
  const drop = ORDER.filter(p => held(post.targets[p]) && !next.targets[p]);
  if (drop.length) {
    for (const p of drop) { await takeBack(p, post.targets[p]); delete post.targets[p]; save(); }
    free(post);
    next = build();
  }
  const before = { when: post.when, text: texts(post), swapped };
  Object.assign(post, next);
  rearm(post, before);
}

// After an edit or a new time, everything that hasn't gone out gets a fresh start.
function rearm(post, before = {}) {
  for (const [p, t] of Object.entries(post.targets)) {
    if (DONE.includes(t.status) || t.status === 'sending') continue;
    const rewrote = before.swapped || (before.text && before.text[p] !== textFor(post, p)), moved = before.when !== post.when;
    Object.assign(t, { attempts: 0, nextTry: 0, error: null, asap: false, held: false, editedAt: Date.now() });
    if (t.remoteId) {
      // YouTube takes every change. Facebook takes a new time, but other changes mean handing it over again.
      Object.assign(t, { status: 'handed', stale: t.stale || p === 'youtube' || moved || !!rewrote, redo: t.redo || (p === 'facebook' && !!rewrote) });
    } else if (t.manual || t.moved) {
      if (moved || rewrote) Object.assign(t, { status: 'toset', manual: false, moved: true, quiet: true });
    } else t.status = 'waiting';
  }
  setBeyond(post);
}

const routes = {
  'GET /api/state': async () => state(),

  'POST /api/posts': async req => {
    const post = { id: id(), createdAt: Date.now(), caption: '', media: [], targets: {}, when: null, draft: true };
    await applyEdits(post, await json(req));
    db.posts.push(post);
    save(); tick();
    return { id: post.id };
  },
  'PUT /api/posts/:id': async (req, [pid]) => {
    const body = await json(req);
    await applyEdits(find(pid), body);
    dropUnusedMedia(HOUR);
    save(); tick();
    return {};
  },
  'DELETE /api/posts/:id': async (req, [pid]) => {
    const post = find(pid);
    free(post);
    for (const [p, t] of Object.entries(post.targets)) if (held(t) && t.status === 'handed') { await takeBack(p, t); delete post.targets[p]; save(); }
    db.posts = db.posts.filter(p => p !== post);
    dropUnusedMedia(HOUR);
    save();
    return {};
  },

  // One or many posts at once: { moves: [{ id, when }] }
  'POST /api/reschedule': async req => {
    const { moves } = await json(req);
    if (!Array.isArray(moves) || !moves.length) throw new Bad('Nothing to move.');
    const todo = moves.map(m => {
      const post = find(m.id);
      if (!Number.isFinite(m.when)) throw new Bad('Pick a date and time.');
      if (m.when < Date.now() - 60000) throw new Bad('That time has already passed.');
      if (post.draft) throw new Bad('Open the draft to schedule it.');
      const open = Object.values(post.targets).filter(t => !DONE.includes(t.status));
      if (!open.length) throw new Bad('That post has already gone out. Duplicate it to post it again.');
      if (post.when <= Date.now()) free(post);
      else if (leaving(post)) free(post);
      return [post, m.when];
    });
    for (const [post, when] of todo) { const before = { when: post.when }; post.when = when; rearm(post, before); }
    save(); tick();
    return {};
  },

  'POST /api/posts/:id/now': async (req, [pid]) => {
    const post = find(pid);
    if (post.draft) throw new Bad('Schedule the draft first.');
    free(post);
    const before = { when: post.when };
    post.when = Date.now();
    rearm(post, before);
    for (const t of Object.values(post.targets)) t.asap = true;
    save(); tick();
    return {};
  },
  'POST /api/posts/:id/retry/:p': async (req, [pid, p]) => {
    const post = find(pid), t = post.targets[p];
    if (!t || !['failed', 'missed', 'remind'].includes(t.status)) throw new Bad('Nothing to try again.');
    Object.assign(t, { status: t.remoteId ? 'handed' : 'waiting', attempts: 0, nextTry: 0, error: null, asap: post.when <= Date.now(), held: false });
    save(); tick();
    return {};
  },
  'POST /api/posts/:id/done/:p': async (req, [pid, p]) => {
    const t = find(pid).targets[p];
    if (!t || t.status === 'sending') throw new Bad('That can\'t be marked right now.', 409);
    Object.assign(t, { status: 'posted', postedAt: Date.now(), error: null });
    save();
    return {};
  },

  // "I've scheduled it": it now sits in the platform's own scheduler.
  'POST /api/posts/:id/placed/:p': async (req, [pid, p]) => {
    const post = find(pid), t = post.targets[p];
    if (!t || t.status !== 'toset') throw new Bad('Nothing to schedule there.');
    // Moved too far ahead: it was removed from there, so keep it here for now.
    if (t.moved && timing(p, post.when, db.settings, !!db.accounts[p]) === 'beyond') { Object.assign(t, { status: 'waiting', moved: false }); setBeyond(post); }
    else Object.assign(t, { status: 'handed', manual: true, moved: false });
    save(); tick();
    return {};
  },
  'POST /api/posts/:id/unplaced/:p': async (req, [pid, p]) => {
    const t = find(pid).targets[p];
    if (!t?.manual || t.status !== 'handed') throw new Bad('Nothing to change.');
    Object.assign(t, { status: 'toset', manual: false, quiet: true });
    save(); tick();
    return {};
  },
  // Post everything that was waiting for a yes.
  'POST /api/late': async req => {
    const { ids } = await json(req);
    if (!Array.isArray(ids)) throw new Bad('Nothing to post.');
    postLate(ids);
    return {};
  },
  'POST /api/alert-test': async () => ({ shown: await alert.test() }),

  'POST /api/media': async req => {
    const type = req.headers['content-type'];
    if (!ACCEPT[type]) throw new Bad('Use a photo, a GIF, or an MP4, MOV or WebM video.');
    const mid = id(), file = `${mid}.${ACCEPT[type]}`, dest = path.join(MEDIA, file);
    let meta;
    try { meta = JSON.parse(decodeURIComponent(req.headers['x-media'] || '%7B%7D')); } catch { throw new Bad('Unreadable request.'); }
    try { await pipeline(req, fs.createWriteStream(dest, { mode: 0o600 })); } catch (e) { fs.rmSync(dest, { force: true }); throw e.code === 'ENOSPC' ? new Bad('Your disk is full.') : e; }
    const num = v => (Number.isFinite(v) ? v : null);
    db.media[mid] = { id: mid, file, name: str(meta.name, 200), type, kind: type.startsWith('video/') ? 'video' : 'image', size: fs.statSync(dest).size, w: num(meta.w), h: num(meta.h), duration: num(meta.duration), addedAt: Date.now() };
    save();
    return db.media[mid];
  },
  // Use the original where it is, without copying it.
  'POST /api/media/link': async req => {
    const b = await json(req), type = b.type;
    if (!ACCEPT[type]) throw new Bad('Use a photo, a GIF, or an MP4, MOV or WebM video.');
    if (!Number.isFinite(b.size) || b.size < 1 || !/^[0-9a-f]{64}$/.test(b.sig) || !str(b.name) || b.name.includes('/')) throw new Bad('Unreadable request.');
    const hit = await findOriginal({ name: str(b.name, 255), size: b.size, sig: b.sig });
    if (!hit) return { found: false };
    const mid = id(), num = v => (Number.isFinite(v) ? v : null);
    db.media[mid] = { id: mid, file: `${mid}.${ACCEPT[type]}`, name: str(b.name, 255), type, kind: type.startsWith('video/') ? 'video' : 'image', size: b.size, w: num(b.w), h: num(b.h), duration: num(b.duration), addedAt: Date.now(), sig: b.sig, ...hit };
    save();
    return db.media[mid];
  },
  'POST /api/media/:id/reveal': async (req, [mid]) => {
    const m = db.media[mid];
    if (!m?.path) throw new Bad('Unknown file.', 404);
    return { shown: await alert.reveal(m.path), path: m.path };
  },
  'POST /api/media/:id/thumb': async (req, [mid]) => {
    if (!db.media[mid]) throw new Bad('Unknown file.', 404);
    await pipeline(req, fs.createWriteStream(path.join(MEDIA, mid + '.thumb.jpg')));
    db.media[mid].thumb = true;
    save();
    return {};
  },

  'PUT /api/settings': async req => {
    const b = await json(req);
    if (Number.isFinite(b.graceMinutes)) db.settings.graceMinutes = b.graceMinutes === 0 ? 0 : Math.min(10080, Math.max(5, b.graceMinutes));
    if (['send', 'ask'].includes(b.whenOffline)) db.settings.whenOffline = b.whenOffline;
    if (typeof b.keepCopies === 'boolean') db.settings.keepCopies = b.keepCopies;
    if (typeof b.xLong === 'boolean') db.settings.xLong = b.xLong;
    if (b.deleteAfterHours === null) db.settings.deleteAfterHours = null;
    else if (Number.isFinite(b.deleteAfterHours) && b.deleteAfterHours >= 0) db.settings.deleteAfterHours = Math.min(8760, b.deleteAfterHours);
    for (const p of ORDER) {
      if (['app', 'platform'].includes(b.via?.[p])) db.settings.via[p] = b.via[p];
      if (Number.isFinite(b.days?.[p])) db.settings.days[p] = Math.min(730, Math.max(1, Math.round(b.days[p])));
    }
    if (['app', 'platform'].includes(b.beyond)) db.settings.beyond = b.beyond;
    if (b.via || b.days || b.beyond) db.posts.filter(p => !p.draft).forEach(setBeyond);
    save(); tick(); deleteSpent();
    return {};
  },
  // Clear out every finished post's files right now.
  'POST /api/clean': async () => ({ deleted: deleteSpent(0) }),

  'POST /api/connect/:p': async (req, [p]) => {
    const b = await json(req);
    if (p === 'meta') {
      const pages = await pagesFor({ appId: str(b.appId).trim(), appSecret: str(b.appSecret).trim(), token: str(b.token).trim() });
      metaPages = pages;
      if (pages.length === 1) return usePage(pages[0]);
      return { pages: pages.map(g => ({ id: g.id, name: g.name, instagram: g.instagram_business_account?.username || null })) };
    }
    if (p !== 'youtube' && p !== 'x') throw new Bad('Unknown platform.', 404);
    const clientId = str(b.clientId).trim(), clientSecret = str(b.clientSecret).trim();
    if (!clientId || (p === 'youtube' && !clientSecret)) throw new Bad('Paste both the client ID and the client secret.');
    const stateKey = id() + id(), verifier = crypto.randomBytes(32).toString('base64url');
    pending.set(stateKey, { p, clientId, clientSecret, verifier, at: Date.now() });
    const q = new URLSearchParams({
      response_type: 'code', client_id: clientId, redirect_uri: `${HOME}/auth/${p}/callback`, state: stateKey,
      code_challenge: crypto.createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256',
      scope: p === 'x' ? 'tweet.read tweet.write users.read media.write offline.access' : 'https://www.googleapis.com/auth/youtube',
      ...(p === 'youtube' ? { access_type: 'offline', prompt: 'consent' } : {}),
    });
    return { url: `${p === 'x' ? base.xAuth : base.googleAuth}?${q}` };
  },
  'POST /api/meta/page': async req => {
    const { pageId } = await json(req);
    const page = metaPages?.find(g => g.id === pageId);
    if (!page) throw new Bad('Start connecting again.');
    return usePage(page);
  },
  'DELETE /api/connect/:p': async (req, [p]) => {
    delete db.accounts[p];
    save();
    return {};
  },
};
const HOUR = 3600000;

function usePage(g) {
  const connectedAt = Date.now();
  db.accounts.facebook = { label: g.name, pageId: g.id, token: g.access_token, connectedAt };
  const ig = g.instagram_business_account;
  if (ig) db.accounts.instagram = { label: '@' + ig.username, igId: ig.id, token: g.access_token, connectedAt };
  else delete db.accounts.instagram;
  metaPages = null;
  save();
  return { facebook: g.name, instagram: ig?.username || null };
}

async function callback(p, url, res) {
  const s = pending.get(url.searchParams.get('state'));
  pending.delete(url.searchParams.get('state'));
  const back = q => { res.writeHead(302, { Location: `${HOME}/?${new URLSearchParams(q)}#accounts` }); res.end(); };
  if (!s || s.p !== p || Date.now() - s.at > 15 * 60000) return back({ problem: 'That sign-in ran out of time. Start it again.' });
  const code = url.searchParams.get('code');
  if (!code) return back({ problem: `${PLATFORMS[p].name} sign-in was cancelled.` });
  try {
    const body = new URLSearchParams({ grant_type: 'authorization_code', code, redirect_uri: `${HOME}/auth/${p}/callback`, code_verifier: s.verifier, client_id: s.clientId });
    if (p === 'youtube') body.set('client_secret', s.clientSecret);
    const r = await call(p, p === 'x' ? `${base.x}/2/oauth2/token` : base.googleToken, { method: 'POST', headers: p === 'x' ? x.clientAuth(s) : {}, body });
    const a = { clientId: s.clientId, clientSecret: s.clientSecret, accessToken: r.access_token, refreshToken: r.refresh_token, expiresAt: Date.now() + r.expires_in * 1000, connectedAt: Date.now() };
    if (p === 'youtube') a.label = await youtube.connect(a);
    else { a.username = await x.connect(a); a.label = '@' + a.username; }
    db.accounts[p] = a;
    save();
    back({ connected: p });
  } catch (e) {
    back({ problem: e.message });
  }
}

function sendFile(req, res, file, type, cache) {
  let stat;
  try { stat = fs.statSync(file); } catch { res.writeHead(404); return res.end(); }
  const head = { 'Content-Type': type, 'Accept-Ranges': 'bytes', 'Cache-Control': cache, 'X-Content-Type-Options': 'nosniff' };
  const m = /^bytes=(\d*)-(\d*)$/.exec(req.headers.range || '');
  if (m && (m[1] || m[2])) {
    const start = m[1] ? Number(m[1]) : Math.max(0, stat.size - Number(m[2]));
    const end = m[1] && m[2] ? Math.min(Number(m[2]), stat.size - 1) : stat.size - 1;
    if (start > end) { res.writeHead(416, { 'Content-Range': `bytes */${stat.size}` }); return res.end(); }
    res.writeHead(206, { ...head, 'Content-Range': `bytes ${start}-${end}/${stat.size}`, 'Content-Length': end - start + 1 });
    return fs.createReadStream(file, { start, end }).on('error', () => res.destroy()).pipe(res);
  }
  res.writeHead(200, { ...head, 'Content-Length': stat.size });
  fs.createReadStream(file).on('error', () => res.destroy()).pipe(res);
}

function match(method, pathname) {
  for (const key of Object.keys(routes)) {
    const [m, pattern] = key.split(' ');
    if (m !== method) continue;
    const r = new RegExp('^' + pattern.replace(/:\w+/g, '([\\w-]+)') + '$').exec(pathname);
    if (r) return [routes[key], r.slice(1)];
  }
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, HOME);
  try {
    // Only this computer may talk to the app, and only through its own page.
    const okHosts = [`127.0.0.1:${PORT}`, `localhost:${PORT}`];
    if (!okHosts.includes(req.headers.host)) throw new Bad('Not allowed.', 403);
    if (req.method !== 'GET' && !okHosts.some(h => req.headers.origin === `http://${h}`)) throw new Bad('Not allowed.', 403);

    const cb = /^\/auth\/(youtube|x)\/callback$/.exec(url.pathname);
    if (cb && req.method === 'GET') return await callback(cb[1], url, res);

    if (url.pathname === '/api/events') {
      res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
      res.write('data: hello\n\n');
      const off = onChange(() => res.write('data: change\n\n'));
      const beat = setInterval(() => res.write(': beat\n\n'), 25000);
      return req.on('close', () => { off(); clearInterval(beat); });
    }
    const media = /^\/media\/([0-9a-f]{16})(\/thumb)?$/.exec(url.pathname);
    if (media && req.method === 'GET') {
      const m = db.media[media[1]];
      if (!m || (m.gone && !media[2])) { res.writeHead(404); return res.end(); }
      if (url.searchParams.has('save')) res.setHeader('Content-Disposition', `attachment; filename*=UTF-8''${encodeURIComponent((m.name || 'media').replace(/\.\w+$/, '') + path.extname(m.file))}`);
      return media[2] ? sendFile(req, res, path.join(MEDIA, m.id + '.thumb.jpg'), 'image/jpeg', 'max-age=86400') : sendFile(req, res, mediaPath(m.id), m.type, 'max-age=86400');
    }
    const hit = match(req.method, url.pathname);
    if (hit) {
      const out = await hit[0](req, hit[1]);
      res.writeHead(200, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' });
      return res.end(JSON.stringify(out));
    }
    if (req.method === 'GET' && !url.pathname.startsWith('/api/')) {
      const file = path.normalize(path.join(PUBLIC, url.pathname === '/' ? 'index.html' : decodeURIComponent(url.pathname)));
      if (file.startsWith(PUBLIC + path.sep) && TYPES[path.extname(file)]) return sendFile(req, res, file, TYPES[path.extname(file)], 'no-cache');
    }
    throw new Bad('Not found.', 404);
  } catch (e) {
    const known = e instanceof Bad || 'retry' in e;
    if (!known) console.error(e);
    if (res.headersSent) return res.destroy();
    res.writeHead(e.status || (known ? 400 : 500), { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ error: known ? e.message : 'Something went wrong in the app. The terminal window has the details.' }));
  }
});
server.requestTimeout = 0; // large videos take a while

server.on('error', e => {
  if (e.code === 'EADDRINUSE') console.log(`\n  Post Timetable is already running. Open ${HOME}\n`);
  else console.error(e);
  process.exit(e.code === 'EADDRINUSE' ? 0 : 1);
});
server.listen(PORT, '127.0.0.1', () => {
  recover();
  dropUnusedMedia(24 * HOUR);
  setInterval(tick, Number(process.env.TICK_MS || 5000));
  tick();
  deleteSpent();
  checkFiles();
  setInterval(() => { checkFiles(); deleteSpent(); dropUnusedMedia(24 * HOUR); }, 60000 * Number(process.env.RETRY_SCALE || 1));
  console.log(`\n  Post Timetable is running at ${HOME}\n  Keep this running so your posts go out. Press Ctrl+C to stop it.\n`);
});

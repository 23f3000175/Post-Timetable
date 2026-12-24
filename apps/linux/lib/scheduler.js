// Checks the timetable every few seconds and sends whatever is due.
//
// Status of each platform on a post:
//   waiting  not sent yet
//   sending  being uploaded or published right now
//   handed   the platform's own scheduler has it and will release it at the set time
//   toset    you need to put it in the platform's scheduler by hand
//   remind   time to post it by hand
//   missed   the computer was off or offline at the set time, and the settings say to ask
//   failed   it didn't go out; the error says why
//   posted   done
import { db, save } from './store.js';
import * as net from './net.js';
import { locate } from './find.js';
import * as alert from './alert.js';
import * as youtube from './youtube.js';
import * as x from './x.js';
import { publishFacebook, publishInstagram, isLive, moveScheduled, unschedule } from './meta.js';
import { PublishError } from './http.js';
import { wayOf, pickFor, timing, PLATFORMS } from '../public/rules.js';

const publishers = { youtube: youtube.publish, instagram: publishInstagram, facebook: publishFacebook, x: x.publish };
const RETRY_AFTER = [60, 300, 900].map(s => s * 1000 * Number(process.env.RETRY_SCALE || 1));
const active = new Set();
const SCALE = Number(process.env.RETRY_SCALE || 1);
const LATE = 120000 * Number(process.env.RETRY_SCALE || 1); // anything sooner counts as on time

// Settings: always ask, or send unless it is later than the limit (0 means no limit).
function mustAsk(late) {
  const s = db.settings;
  return late > LATE && (s.whenOffline === 'ask' || (s.graceMinutes > 0 && late > s.graceMinutes * 60000));
}

// Posts further ahead than the platform allows: remember who should publish them.
export function setBeyond(post) {
  for (const [p, t] of Object.entries(post.targets)) {
    if (t.status !== 'waiting') continue;
    const on = !!db.accounts[p];
    t.beyond = post.when && !t.byHand && pickFor(p, t, db.settings, on) === 'platform' && timing(p, post.when, db.settings, on) === 'beyond' ? t.beyondPick || db.settings.beyond : null;
  }
}

// The answer to "post it now?". Only touches posts that are still waiting for one.
export function postLate(ids) {
  for (const post of db.posts) if (ids.includes(post.id)) {
    for (const t of Object.values(post.targets)) if (t.status === 'missed') Object.assign(t, { status: 'waiting', asap: true, held: false, attempts: 0, nextTry: 0, error: null });
  }
  save();
  tick();
}

export function recover() {
  for (const post of db.posts) for (const t of Object.values(post.targets)) {
    if (t.status === 'sending') Object.assign(t, { status: 'failed', error: "The app closed while this was being sent. Look on the platform first, and only try again if the post isn't there." });
  }
  save();
}

export function tick() {
  const now = Date.now();
  let changed = false;
  for (const post of db.posts) {
    if (post.draft || !post.when) continue;
    for (const [p, t] of Object.entries(post.targets)) {
      const key = post.id + p;
      if (active.has(key)) continue;
      const on = !!db.accounts[p], way = wayOf(p, t, db.settings, on), auto = way === 'app' || way === 'handover';
      const set = o => { Object.assign(t, o); changed = true; };

      if (t.status === 'handed' && t.manual) {
        if (post.when <= now) set({ status: 'posted', postedAt: post.when, assumed: true });
        continue;
      }
      if (t.status === 'toset') {
        if (post.when <= now) set({ status: 'remind' });
        else if (!t.moved && way !== 'handset') set({ status: 'waiting' });
        continue;
      }

      if (t.status === 'handed') {
        if ((t.nextTry || 0) > now || !(t.stale || now > post.when) || !net.online(tick)) continue;
        if (t.stale) run(key, post, p, t, () => amend(post, p, t));
        else if (now > post.when + 60000 * Number(process.env.RETRY_SCALE || 1) || t.asap) run(key, post, p, t, () => confirm(post, p, t));
        continue;
      }
      if (t.status !== 'waiting' || (t.nextTry || 0) > now) continue;

      if (post.when <= now) {
        if (!auto) { t.status = 'remind'; changed = true; continue; }
        const ask = !t.asap && mustAsk(now - post.when);
        // The computer was off or asleep: ask straight away.
        if (ask && !t.held && !t.attempts) { t.status = 'missed'; changed = true; continue; }
        const up = net.online(tick);
        if (up === null) continue;
        if (!up) { if (!t.held) { t.held = true; changed = true; } continue; }
        // The internet was down while the app was running: ask now that it's back.
        if (ask && t.held) { Object.assign(t, { status: 'missed', held: false }); changed = true; continue; }
        run(key, post, p, t, () => send(post, p, t));
      } else if (way === 'handover' || way === 'handset') {
        // Too far ahead stays here until the platform's scheduler can take it.
        if (timing(p, post.when, db.settings, on, now) !== 'in') continue;
        if (way === 'handset') set({ status: 'toset', quiet: now - (t.editedAt || 0) < 15000 });
        else if (net.online(tick)) run(key, post, p, t, () => send(post, p, t, post.when));
      }
    }
  }
  if (changed) save();
  alert.update(postLate);
}

async function run(key, post, p, t, job) {
  active.add(key);
  try {
    await job();
  } catch (e) {
    if (!('retry' in e)) console.error(e);
    // No internet isn't a failed try. Hold the post until the connection is back.
    if (e.retry && !(await net.check())) {
      Object.assign(t, { held: true, error: null, nextTry: 0 });
      if (t.status === 'sending') t.status = 'waiting';
      return;
    }
    t.attempts = (t.attempts || 0) + 1;
    t.error = 'retry' in e ? e.message : `Something went wrong: ${e.message}`;
    const again = e.retry && t.attempts <= RETRY_AFTER.length;
    if (e.reconnect && db.accounts[p]) db.accounts[p].problem = e.message;
    if (again) t.nextTry = Date.now() + RETRY_AFTER[t.attempts - 1];
    if (t.status === 'sending') t.status = again ? 'waiting' : 'failed';
    else if (!again) t.status = 'failed';
  } finally {
    active.delete(key);
    save();
  }
}

async function send(post, p, t, publishAt) {
  t.status = 'sending';
  t.held = false;
  t.error = null;
  save();
  for (const id of post.media) {
    const m = db.media[id];
    if (!m.path) continue;
    if (!(await locate(m))) {
      m.missing = true;
      throw new PublishError(`"${m.name}" isn't on this computer any more. It was at ${m.path}. Put it back and try again, or add the file again.`);
    }
    delete m.missing;
  }
  const r = await publishers[p](post, { publishAt });
  Object.assign(t, r, { attempts: 0, nextTry: 0 });
  if (db.accounts[p]) delete db.accounts[p].problem;
  if (publishAt) {
    t.status = 'handed';
    // The time may have been changed during the upload.
    if (post.when !== publishAt) t.stale = true;
    return;
  }
  if (p === 'youtube' && (t.privacy || 'public') !== 'private') {
    // Look again shortly: YouTube locks uploads from unaudited projects to private.
    t.status = 'handed';
    t.nextTry = Date.now() + 90000 * Number(process.env.RETRY_SCALE || 1);
    return;
  }
  t.status = 'posted';
  t.postedAt = Date.now();
}

const needs = p => { if (!db.accounts[p]) throw new PublishError(`Reconnect ${PLATFORMS[p].name} in Accounts, so the app can check on this post.`); };

// Pass a new time or new text on to a platform that already holds the post.
async function amend(post, p, t) {
  needs(p);
  const { redo } = t, when = post.when;
  t.stale = false;
  try {
    if (p === 'youtube') {
      const later = when > Date.now() + 60000;
      await youtube.update(post, later ? when : undefined);
      if (!later) Object.assign(t, { status: 'posted', postedAt: Date.now() });
    } else if (!redo && timing(p, when, db.settings, true) === 'in') await moveScheduled(t, when);
    else {
      // Take it back. It is handed over again, or posted from here, when it's time.
      await unschedule(t);
      Object.assign(t, { status: 'waiting', remoteId: null, url: null, redo: false, stale: false });
      setBeyond(post);
    }
    t.error = null; t.attempts = 0;
  } catch (e) {
    if (e.live) return Object.assign(t, { status: 'posted', postedAt: Date.now(), error: null });
    t.stale = true;
    throw e;
  }
}

async function confirm(post, p, t) {
  needs(p);
  const s = p === 'youtube' ? await youtube.status(t.remoteId) : null;
  const live = p === 'youtube' ? s?.privacyStatus === (t.privacy || 'public') : await isLive(t);
  if (live) return Object.assign(t, { status: 'posted', postedAt: Date.now(), error: null });
  // Platforms can be a few minutes late.
  if (!t.asap && Date.now() < post.when + 15 * 60000 * SCALE) { t.nextTry = Date.now() + 120000 * SCALE; return; }
  Object.assign(t, {
    status: 'failed',
    error: p === 'facebook' ? "Facebook has this post but hasn't published it. Open Meta Business Suite to see why."
      : s ? 'YouTube has the video but kept it private. That happens until Google has audited your API project. Open it in YouTube Studio and change it there.'
      : 'The video is no longer on YouTube.',
  });
}

// Remove a post from the platform's scheduler.
export async function takeBack(p, t) {
  needs(p);
  await (p === 'youtube' ? youtube.hold(t.remoteId) : unschedule(t));
}

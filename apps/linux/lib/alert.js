// Desktop alerts that show up even when the app's page is closed.
import { spawn, execFile } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { db, poke } from './store.js';
import { PLATFORMS } from '../public/rules.js';

const HOME = `http://127.0.0.1:${process.env.PORT || 4680}`;
const ICON = path.join(path.dirname(path.dirname(fileURLToPath(import.meta.url))), 'public/icon.svg');
const RETRY = 10000 * Number(process.env.RETRY_SCALE || 1);
export let working = null; // true once an alert was shown, false if this desktop can't show them

const run = (cmd, args) => new Promise(r => execFile(cmd, args, { timeout: 5000 }, (e, out) => r(e ? '' : out)));
let canAsk;
const supportsButtons = async () => (canAsk ??= (await run('notify-send', ['--help'])).includes('--action'));

// The background service starts before the desktop does, so fetch the current display settings.
async function desktopEnv() {
  const env = { ...process.env };
  for (const line of (await run('systemctl', ['--user', 'show-environment'])).split('\n')) {
    const m = /^(DISPLAY|WAYLAND_DISPLAY|XAUTHORITY|XDG_CURRENT_DESKTOP|XDG_SESSION_TYPE|DBUS_SESSION_BUS_ADDRESS|BROWSER)=(.*)$/.exec(line);
    if (m && !env[m[1]]) env[m[1]] = m[2];
  }
  return env;
}

export async function openPage() {
  const env = await desktopEnv();
  if (!env.DISPLAY && !env.WAYLAND_DISPLAY) return false;
  return new Promise(r => {
    const c = spawn('xdg-open', [HOME], { env, stdio: 'ignore', detached: true });
    c.on('error', () => r(false)); c.on('spawn', () => { c.unref(); r(true); });
  });
}

// Show a file in the file manager, or at least open its folder.
export async function reveal(file) {
  const env = await desktopEnv(), { pathToFileURL } = await import('node:url');
  const uri = pathToFileURL(file).href.replace(/'/g, '%27');
  const go = (cmd, args) => new Promise(r => execFile(cmd, args, { env, timeout: 5000 }, e => r(!e)));
  return (await go('gdbus', ['call', '--session', '--dest', 'org.freedesktop.FileManager1', '--object-path', '/org/freedesktop/FileManager1', '--method', 'org.freedesktop.FileManager1.ShowItems', `['${uri}']`, '']))
    || go('xdg-open', [path.dirname(file)]);
}

// Shows one alert. Resolves to { shown, choice } once it is answered or closed.
export async function show(title, body, buttons, onChild) {
  const env = await desktopEnv(), ask = await supportsButtons();
  const safe = body.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const args = ['--app-name=Post Timetable', '--urgency=critical', `--icon=${ICON}`];
  if (ask) for (const [k, v] of Object.entries(buttons)) args.push(`--action=${k}=${v}`);
  return new Promise(r => {
    let out = '';
    const c = spawn('notify-send', [...args, '--', title, safe], { env, stdio: ['ignore', 'pipe', 'ignore'] });
    onChild?.(c);
    c.stdout.on('data', d => { out += d; });
    c.on('error', () => r({ shown: false }));
    c.on('close', code => r({ shown: code === 0 || c.stopped, choice: out.trim(), plain: !ask }));
  });
}

const titleOf = p => (p.targets.youtube?.title || p.caption || Object.values(p.targets).map(t => t.text).find(Boolean) || 'Untitled post').trim().split('\n')[0].slice(0, 90);
const groups = { missed: { key: '' }, remind: { key: '' }, toset: { key: '' }, lost: { key: '' } };

const isLost = p => p.media.some(m => db.media[m]?.missing) && Object.values(p.targets).some(t => !['posted', 'failed', 'handed'].includes(t.status));

// Called after every check of the timetable. Alerts once for each new set of posts.
export function update(postLate) {
  if (process.env.ALERTS === 'off') return;
  for (const [status, g] of Object.entries(groups)) {
    const posts = db.posts.filter(p => !p.draft && (status === 'lost' ? isLost(p) : Object.values(p.targets).some(t => t.status === status && !t.quiet)));
    const ids = posts.map(p => p.id), known = new Set(g.key.split(','));
    const fresh = ids.some(i => !known.has(i));
    g.key = ids.join();
    if (g.child && (fresh || !ids.length)) { g.child.stopped = true; g.child.kill('SIGINT'); g.child = null; }
    if (fresh) deliver(status, g, posts, postLate);
  }
}

async function deliver(status, g, posts, postLate) {
  const turn = (g.turn = (g.turn || 0) + 1), ids = posts.map(p => p.id), n = posts.length;
  const lines = posts.slice(0, 4).map(titleOf).join('\n') + (n > 4 ? `\nand ${n - 4} more` : '');
  const where = Object.entries(posts[0].targets).filter(([, t]) => t.status === status).map(([k]) => PLATFORMS[k].name).join(', ');
  const [title, buttons] = status === 'missed'
    ? [n === 1 ? 'A post is late. Post it now?' : `${n} posts are late. Post them now?`, { post: n === 1 ? 'Post now' : 'Post all now', open: 'Choose' }]
    : status === 'lost' ? [n === 1 ? "A scheduled post's file is missing" : `${n} scheduled posts have missing files`, { open: 'Open' }]
    : status === 'toset' ? [n === 1 ? `Schedule a post on ${where}` : `${n} posts are ready to schedule`, { open: 'Open' }]
    : [n === 1 ? `Time to post on ${where}` : `${n} posts are ready for you to post`, { open: 'Open' }];

  // Right after login the desktop may not be ready to show alerts, so keep trying for a while.
  for (let i = 0; i < 18; i++) {
    if (g.turn !== turn || !g.key) return;
    const began = Date.now();
    const r = await show(title, lines, buttons, c => { g.child = c; setTimeout(() => { if (g.child === c && c.exitCode === null) mark(true); }, 1500); });
    if (r.shown) {
      mark(true);
      if (r.choice === 'post') postLate(ids);
      else if (r.choice === 'open' || (r.plain && status === 'missed')) openPage();
      return;
    }
    await new Promise(res => setTimeout(res, Math.max(0, RETRY - (Date.now() - began))));
  }
  mark(false);
  if (g.turn === turn && g.key) openPage();
}
function mark(ok) { if (working !== ok) { working = ok; poke(); } }

export async function test() {
  let child;
  const done = show('Alerts are working', 'Late posts and reminders will show up here.', { ok: 'OK' }, c => { child = c; });
  const r = await Promise.race([done, new Promise(res => setTimeout(() => res({ shown: child?.exitCode === null }), 1500))]);
  mark(!!r.shown);
  return !!r.shown;
}

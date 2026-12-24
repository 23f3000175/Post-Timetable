import { PLATFORMS, ORDER, LIMITS, check, textFor, lengthOf, spentMedia, NATIVE, daysFor, pickFor, wayOf, timing, opensAt } from './rules.js';

const $ = s => document.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const DAY = 86400000, HOUR = 3600000;
let S = { posts: [], media: {}, accounts: {}, settings: {}, redirect: {} };
let view = ['month', 'week', 'day', 'list', 'accounts', 'settings'].includes(location.hash.slice(1)) ? location.hash.slice(1) : innerWidth < 700 ? 'list' : 'month';
let cursor = new Date();
let filter = 'coming';
const picked = new Set();
let E = null;           // the post open in the editor
let metaPages = null;

// ---------- talking to the app ----------
async function api(method, url, body) {
  let r;
  try {
    r = await fetch(url, { method, headers: body ? { 'Content-Type': 'application/json' } : {}, body: body ? JSON.stringify(body) : undefined });
  } catch { throw new Error('Post Timetable has stopped. Start it again, then reload this page.'); }
  const out = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(out.error || 'Something went wrong.');
  return out;
}
let before = null;
async function refresh() {
  try { S = await api('GET', '/api/state'); } catch { return; }
  announce();
  render();
}
let queued;
const events = new EventSource('/api/events');
events.onmessage = () => { clearTimeout(queued); queued = setTimeout(refresh, 80); };

function toast(msg, { bad, undo } = {}) {
  $('#toast').innerHTML = `<div class="${bad ? 'bad' : ''}"><span>${esc(msg)}</span>${undo ? '<button class="link" id="undo">Undo</button>' : ''}</div>`;
  // An open dialog covers the page, so the message moves into it.
  (E ? $('#editor') : $('#late').open ? $('#late') : document.body).append($('#toast'));
  if (undo) $('#undo').onclick = () => { $('#toast').innerHTML = ''; undo(); };
  clearTimeout(toast.t);
  toast.t = setTimeout(() => { $('#toast').innerHTML = ''; }, bad || undo ? 8000 : 4000);
}
const attempt = async fn => { try { return await fn(); } catch (e) { toast(e.message, { bad: true }); } };

// ---------- dates and words ----------
const fmt = o => new Intl.DateTimeFormat(undefined, o);
const fTime = fmt({ hour: 'numeric', minute: '2-digit' }), fDay = fmt({ weekday: 'short', day: 'numeric', month: 'short' }),
  fLong = fmt({ weekday: 'long', day: 'numeric', month: 'long' }), fMonth = fmt({ month: 'long', year: 'numeric' }), fHour = fmt({ hour: 'numeric' });
const time = t => fTime.format(t), stamp = t => `${fDay.format(t)}, ${time(t)}`;
const midnight = d => { const x = new Date(d); x.setHours(0, 0, 0, 0); return x; };
const plus = (d, n) => { const x = new Date(d); x.setDate(x.getDate() + n); return x; };
const same = (a, b) => midnight(a).getTime() === midnight(b).getTime();
const firstDay = (() => { try { const l = new Intl.Locale(navigator.language); return (l.getWeekInfo?.() || l.weekInfo).firstDay % 7; } catch { return 1; } })();
const weekStart = d => plus(midnight(d), -((new Date(d).getDay() - firstDay + 7) % 7));
const pad = n => String(n).padStart(2, '0');
const dateValue = d => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const timeValue = d => `${pad(d.getHours())}:${pad(d.getMinutes())}`;

const title = p => (p.targets.youtube?.title || p.caption || Object.values(p.targets).map(t => t.text).find(Boolean) || '').trim().split('\n')[0]
  || (p.media.length ? S.media[p.media[0]]?.name : '') || 'Untitled post';
const targets = p => ORDER.filter(k => p.targets[k]).map(k => [k, p.targets[k]]);
const isDone = p => targets(p).length > 0 && targets(p).every(([, t]) => t.status === 'posted');
const isAlert = p => targets(p).some(([, t]) => ['failed', 'missed'].includes(t.status));
const movable = p => !p.draft && targets(p).some(([, t]) => t.status !== 'posted') && !targets(p).some(([, t]) => t.status === 'sending');
const codes = p => `<span class="codes">${targets(p).map(([k, t]) => `<span class="code ${k} ${p.draft ? '' : t.status}" title="${PLATFORMS[k].name}: ${esc(status(p, k, t))}">${PLATFORMS[k].code}</span>`).join('')}</span>`;
const way = (k, t) => wayOf(k, t, S.settings, !!S.accounts[k]);
const automatic = (k, t) => ['app', 'handover'].includes(way(k, t));
const theirs = k => `${PLATFORMS[k].name}'s scheduler`;
const reach = (p, k) => timing(k, p.when, S.settings, !!S.accounts[k]);
const opens = (p, k) => opensAt(k, p.when, S.settings, !!S.accounts[k]);

function status(p, k, t) {
  if (p.draft) return 'draft';
  switch (t.status) {
    case 'posted': return t.assumed ? `left to ${theirs(k)} for ${stamp(p.when)}` : `posted ${t.postedAt ? stamp(t.postedAt) : ''}`;
    case 'sending': return p.when > Date.now() ? `going to ${theirs(k)} now` : 'being sent now';
    case 'handed':
      if (t.manual) return `you scheduled it on ${PLATFORMS[k].name} for ${stamp(p.when)}`;
      if (t.stale && p.when > Date.now()) return `${S.offline ? 'offline, so' : ''} your change hasn't reached ${PLATFORMS[k].name} yet`.trim();
      return p.when > Date.now() ? `${theirs(k)} has it and will release it on time` : `with ${PLATFORMS[k].name}, checking that it went out`;
    case 'toset': return !t.moved ? 'ready for you to schedule there' : reach(p, k) === 'beyond' ? `delete the one you scheduled on ${PLATFORMS[k].name}, because the new time is too far ahead` : `change it on ${PLATFORMS[k].name} too`;
    case 'remind': return 'ready for you to post';
    case 'missed': return 'late. This computer was off or offline at the set time';
    case 'failed': return t.error || 'failed';
    default: if (t.held) return p.when > Date.now() ? 'waiting for the internet' : S.settings.whenOffline === 'ask' && !t.asap ? "waiting for the internet. You'll be asked when it's back" : "waiting for the internet. Goes out when it's back";
      return t.error ? `${t.error} Trying again at ${time(t.nextTry)}.` : { app: 'Post Timetable will post it', remind: 'will remind you to post', handover: reach(p, k) === 'beyond' ? `kept here until ${fDay.format(opens(p, k))}, then goes to ${theirs(k)}` : reach(p, k) === 'soon' ? 'Post Timetable will post it' : `going to ${theirs(k)}`, handset: reach(p, k) === 'beyond' ? `kept here until ${fDay.format(opens(p, k))}, then you schedule it on ${PLATFORMS[k].name}` : 'will remind you to post' }[way(k, t)];
  }
}

function announce() {
  const now = {};
  for (const p of S.posts) for (const [k, t] of targets(p)) now[p.id + k] = [t.status, k, p];
  if (before) for (const [key, [st, k, p]] of Object.entries(now)) {
    if (before[key] === st || !before[key]) continue;
    if (st === 'toset' && p.targets[k].quiet) continue;
    const say = { toset: `Schedule a post on ${PLATFORMS[k].name}`, remind: `Time to post on ${PLATFORMS[k].name}`, failed: `Didn't go out on ${PLATFORMS[k].name}`, missed: `Late for ${PLATFORMS[k].name}. Post it now?`, posted: `Posted on ${PLATFORMS[k].name}` }[st];
    if (S.alerts && ['missed', 'remind', 'toset'].includes(st)) continue; // the desktop alert already said so
    if (say && window.Notification?.permission === 'granted') {
      const n = new Notification(say, { body: title(p), icon: 'icon.svg', requireInteraction: st !== 'posted' });
      n.onclick = () => { window.focus(); openPost(p.id); n.close(); };
    }
  }
  before = Object.fromEntries(Object.entries(now).map(([k, v]) => [k, v[0]]));
  const todo = Object.values(now).filter(([st, , p]) => !p.draft && ['remind', 'failed', 'missed', 'toset'].includes(st)).length;
  document.title = todo ? `(${todo}) Post Timetable` : 'Post Timetable';
}

// ---------- side panel ----------
const nextPost = () => S.posts.filter(p => !p.draft && p.when > Date.now() && !isDone(p)).sort((a, b) => a.when - b.when)[0];
function countdown() {
  const el = $('#count'), p = nextPost();
  if (!el || !p) return;
  const s = Math.max(0, Math.floor((p.when - Date.now()) / 1000));
  const d = Math.floor(s / 86400);
  el.className = d ? 'count days' : 'count';
  el.textContent = d ? `${d} ${d === 1 ? 'day' : 'days'} ${Math.floor((s % 86400) / 3600)} h` : `${pad(Math.floor(s / 3600))}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}`;
}
const SITES = { youtube: 'https://studio.youtube.com/', instagram: 'https://www.instagram.com/', facebook: 'https://www.facebook.com/' };
const openUrl = (p, k) => (k === 'x' ? 'https://x.com/intent/post?text=' + encodeURIComponent(textFor(p, 'x')) : SITES[k]);

// An original is shown where it is. Saving it would make another copy.
const fileButtons = p => p.media.map((id, i) => { const n = p.media.length > 1 ? ' ' + (i + 1) : ''; return S.media[id]?.path ? `<button class="btn" data-act="reveal" data-id="${id}">Show file${n}</button>` : `<a class="btn" href="/media/${id}?save" download>Save file${n}</a>`; }).join('');
function actions(p, k, t) {
  const at = `data-id="${p.id}" data-p="${k}"`;
  if (t.status === 'toset') {
    const gone = t.moved && reach(p, k) === 'beyond';
    return `${gone ? '' : `<button class="btn" data-act="copy" ${at}>Copy text</button>${t.moved ? '' : fileButtons(p)}`}
    <a class="btn" href="${esc(k === 'x' && !t.moved ? openUrl(p, k) : k === 'x' ? 'https://x.com/compose/post/unsent/scheduled' : NATIVE[k].url)}" target="_blank" rel="noopener">Open ${NATIVE[k].site}</a>
    <button class="btn go" data-act="placed" ${at}>${gone ? "I've deleted it" : t.moved ? "I've changed it" : "I've scheduled it"}</button>`;
  }
  if (t.status === 'handed' && t.manual) return `<button class="btn" data-act="unplaced" ${at}>I haven't scheduled it</button>`;
  if (t.status === 'remind') return `
    <button class="btn" data-act="copy" ${at}>Copy text</button>
    ${fileButtons(p)}
    <a class="btn" href="${esc(openUrl(p, k))}" target="_blank" rel="noopener">Open ${PLATFORMS[k].name}</a>
    <button class="btn go" data-act="done" ${at}>I've posted it</button>`;
  if (t.status === 'failed' || t.status === 'missed') return `
    <button class="btn go" data-act="retry" ${at}>${t.remoteId ? 'Check again' : automatic(k, t) ? (t.status === 'missed' ? 'Post now' : 'Try again') : 'Post by hand'}</button>
    <button class="btn" data-act="done" ${at}>Mark as posted</button>`;
  if (t.status === 'posted' && t.url) return `<a class="btn" href="${esc(t.url)}" target="_blank" rel="noopener">View</a>`;
  return '';
}

function cardNote(p, k, t) {
  const n = PLATFORMS[k].name;
  if (t.status === 'toset' && t.moved) return `<p>${reach(p, k) === 'beyond' ? `You already scheduled this there. Delete it there: the new time, <b>${esc(stamp(p.when))}</b>, is too far ahead for ${n}. The app keeps it for now.` : `You already scheduled this there. The new time is <b>${esc(stamp(p.when))}</b>.`}</p>`;
  if (t.status === 'toset') return `<p>Pick <b>${esc(stamp(p.when))}</b> in ${n}'s own scheduler.</p>`;
  if (t.status === 'remind') return t.moved ? `<p>Check ${n} first. You had scheduled an earlier version there.</p>` : '';
  return `<p>${esc(t.status === 'missed' ? `It was due ${stamp(p.when)}, when this computer was off or offline.` : t.error)}</p>`;
}
function rail() {
  const next = nextPost();
  const todo = S.posts.filter(p => !p.draft).flatMap(p => targets(p).filter(([, t]) => ['remind', 'failed', 'missed', 'toset'].includes(t.status)).map(([k, t]) => [p, k, t]));
  const lost = S.posts.filter(p => p.media.some(m => S.media[m]?.missing) && (p.draft || targets(p).some(([, t]) => !['posted', 'failed'].includes(t.status) && !(t.status === 'handed'))));
  const drafts = S.posts.filter(p => p.draft);
  const held = S.posts.filter(p => !p.draft && targets(p).some(([, t]) => t.status === 'waiting' && t.held));
  $('#rail').innerHTML = `
    <section><h2>Next out</h2>${next ? `
      <div class="count" id="count"></div>
      <button class="next" data-act="open" data-id="${next.id}"><span class="at">${esc(stamp(next.when))}</span>${codes(next)}<span class="what">${esc(title(next))}</span></button>`
    : '<p class="empty">Nothing is scheduled.</p>'}</section>
    ${held.length ? `<section><h2>Waiting for the internet</h2>${held.map(p => `<button class="draft" data-act="open" data-id="${p.id}">${esc(title(p))}</button>`).join('')}</section>` : ''}
    ${lost.length ? `<section><h2>File not found</h2>${lost.map(p => { const m = p.media.map(id => S.media[id]).find(x => x?.missing); return `<div class="task bad"><p><b>${esc(title(p))}</b></p><p>"${esc(m.name)}" isn't at ${esc(m.path)} any more. Put it back, or open the post and add it again.</p><div class="row"><button class="btn go" data-act="open" data-id="${p.id}">Open post</button></div></div>`; }).join('')}</section>` : ''}
    ${todo.length ? `<section><h2>Needs you</h2>${todo.map(([p, k, t]) => `
      <div class="task ${['remind', 'toset'].includes(t.status) ? '' : 'bad'}">
        <p><span class="code ${k}">${PLATFORMS[k].code}</span> <b>${t.status === 'toset' ? (t.moved ? `Change it on ${PLATFORMS[k].name}` : `Schedule it on ${PLATFORMS[k].name}`) : t.status === 'remind' ? 'Post this now' : t.status === 'missed' ? 'Late. Post it now?' : p.when > Date.now() ? `Not with ${theirs(k)} yet` : "Didn't go out"}</b></p>
        <p class="quote">${esc(title(p))}</p>${cardNote(p, k, t)}
        <div class="row">${actions(p, k, t)}<button class="btn" data-act="open" data-id="${p.id}">Reschedule</button></div>
      </div>`).join('')}</section>` : ''}
    ${drafts.length ? `<section><h2>Drafts</h2>${drafts.map(p => `<button class="draft" data-act="open" data-id="${p.id}">${esc(title(p))}</button>`).join('')}</section>` : ''}
    ${window.Notification?.permission === 'default' && S.posts.length ? '<section><p>Get a desktop alert when a post goes out or needs you.</p><p style="margin-top:8px"><button class="btn" data-act="alerts">Turn on alerts</button></p></section>' : ''}`;
  countdown();
}

// ---------- calendar ----------
const chip = (p, style = '') => `<button class="chip ${isDone(p) ? 'done' : ''} ${isAlert(p) ? 'alert' : ''}" ${style} data-act="open" data-id="${p.id}" draggable="${movable(p)}" title="${esc(title(p))}"><span class="t">${esc(time(p.when))}</span>${codes(p)}<span class="w">${esc(title(p))}</span></button>`;
const onDay = d => S.posts.filter(p => !p.draft && p.when && same(p.when, d)).sort((a, b) => a.when - b.when);
const head = t => `<div class="head"><h2>${esc(t)}</h2><button class="btn step" data-act="prev" aria-label="Earlier">‹</button><button class="btn" data-act="today">Today</button><button class="btn step" data-act="next" aria-label="Later">›</button></div>`;

function month() {
  const first = new Date(cursor.getFullYear(), cursor.getMonth(), 1), start = weekStart(first), today = midnight(new Date());
  const weeks = Math.ceil((Math.round((new Date(cursor.getFullYear(), cursor.getMonth() + 1, 1) - start) / DAY)) / 7);
  let h = head(fMonth.format(first)) + '<div class="month">';
  for (let i = 0; i < 7; i++) h += `<div class="dow">${fmt({ weekday: 'short' }).format(plus(start, i))}</div>`;
  for (let i = 0; i < weeks * 7; i++) {
    const d = plus(start, i), posts = onDay(d), show = posts.length > 4 ? 3 : 4;
    h += `<div class="day ${d.getMonth() !== first.getMonth() ? 'out' : ''} ${d < today ? 'past' : ''} ${same(d, today) ? 'today' : ''}" data-day="${d.getTime()}">
      <button class="num" data-act="day" data-day="${d.getTime()}" aria-label="${esc(fLong.format(d))}, ${posts_(posts.length)}">${d.getDate()}</button>${d >= today ? `<button class="add" data-act="new" data-day="${d.getTime()}" aria-label="New post on ${esc(fLong.format(d))}">+</button>` : ''}
      ${posts.slice(0, show).map(p => chip(p)).join('')}${posts.length > show ? `<button class="link more" data-act="day" data-day="${d.getTime()}">${posts.length - show} more</button>` : ''}</div>`;
  }
  return h + '</div>';
}

const PX = 48;
function week() {
  const start = weekStart(cursor), end = plus(start, 6), now = new Date();
  let h = head(`${fmt({ day: 'numeric', month: 'short' }).format(start)} to ${fmt({ day: 'numeric', month: 'short', year: 'numeric' }).format(end)}`) + '<div class="week"><div class="weekgrid"><div class="wd corner"></div>';
  for (let i = 0; i < 7; i++) { const d = plus(start, i); h += `<div class="wd ${same(d, now) ? 'today' : ''}"><button data-act="day" data-day="${d.getTime()}"><span>${esc(fmt({ weekday: 'short', day: 'numeric' }).format(d))}</span> <small>${onDay(d).length || ''}</small></button></div>`; }
  h += '<div class="hours">' + Array.from({ length: 24 }, (_, i) => `<div>${esc(fHour.format(new Date(2026, 0, 1, i)))}</div>`).join('') + '</div>';
  for (let i = 0; i < 7; i++) {
    const d = plus(start, i), posts = onDay(d);
    // Posts closer than an hour share the width.
    const groups = []; let last = -Infinity;
    for (const p of posts) { if (p.when - last < 55 * 60000) groups.at(-1).push(p); else groups.push([p]); last = p.when; }
    h += `<div class="slotcol" data-day="${d.getTime()}" data-slots>`;
    for (const g of groups) g.forEach((p, n) => {
      const t = new Date(p.when), top = Math.min((t.getHours() + t.getMinutes() / 60) * PX, 24 * PX - 44);
      h += chip(p, `style="top:${top}px;left:${(n / g.length) * 100}%;width:calc(${100 / g.length}% - 2px)"`);
    });
    if (same(d, now)) h += `<div class="nowline" style="top:${(now.getHours() + now.getMinutes() / 60) * PX}px"></div>`;
    h += '</div>';
  }
  return h + '</div></div>';
}

// ---------- one day, hour by hour ----------
function summary(p) {
  const all = targets(p), of = f => all.find(([, t]) => f(t));
  const worst = of(t => ['failed', 'missed'].includes(t.status)) || of(t => t.error || t.held || ['remind', 'toset', 'sending'].includes(t.status));
  if (worst) return `${PLATFORMS[worst[0]].name}: ${status(p, ...worst)}`;
  if (isDone(p)) return 'Posted';
  const label = ([k, t]) => t.status === 'posted' ? '' : t.status === 'handed' ? `With ${theirs(k)}`
    : { app: 'Automatic', remind: 'Reminder', handover: reach(p, k) === 'beyond' ? `${PLATFORMS[k].name} from ${fDay.format(opens(p, k))}` : 'Automatic', handset: reach(p, k) === 'beyond' ? `${PLATFORMS[k].name} from ${fDay.format(opens(p, k))}` : 'Reminder' }[way(k, t)];
  return [...new Set(all.map(label).filter(Boolean))].join(', ');
}
const posts_ = n => `${n} ${n === 1 ? 'post' : 'posts'}`;
const needsYou = p => targets(p).some(([, t]) => ['failed', 'missed', 'remind', 'toset'].includes(t.status));
function tally(posts) {
  const done = posts.filter(isDone).length, you = posts.filter(needsYou).length, rest = posts.length - done - you;
  const only = [[done, 'posted'], [rest, 'coming up'], [you, 'waiting for you']].find(([n]) => n === posts.length);
  if (only && posts.length > 1) return `all ${only[1]}`;
  return [done && `${done} posted`, rest && `${rest} coming up`, you && `${you} ${you === 1 ? 'needs' : 'need'} you`].filter(Boolean).join(', ');
}
function day() {
  const d = midnight(cursor), now = new Date(), today = same(d, now), start = weekStart(d), posts = onDay(d);
  let h = head(fmt({ weekday: 'long', day: 'numeric', month: 'long' }).format(d)) + '<div class="strip">';
  for (let i = 0; i < 7; i++) {
    const x = plus(start, i), n = onDay(x), bad = n.some(needsYou);
    h += `<div data-day="${x.getTime()}"><button data-act="day" data-day="${x.getTime()}" ${same(x, d) ? 'aria-current="date"' : ''}><span class="${same(x, now) ? 'now' : ''}">${esc(fmt({ weekday: 'short', day: 'numeric' }).format(x))}</span><small class="${bad ? 'bad' : ''}">${n.length ? posts_(n.length) : 'None'}</small></button></div>`;
  }
  h += `</div><p class="tally">${posts.length ? `<b>${posts_(posts.length)}</b> ${tally(posts)}` : 'No posts on this day. Pick an hour to add one.'}</p><div class="day24">`;
  for (let hr = 0; hr < 24; hr++) {
    const at = new Date(d); at.setHours(hr);
    const mine = posts.filter(p => new Date(p.when).getHours() === hr), past = at.getTime() + HOUR <= now.getTime(), cur = today && now.getHours() === hr;
    h += `<div class="hr ${past ? 'past' : ''} ${cur ? 'cur' : ''}" data-day="${d.getTime()}" data-hour="${hr}" ${cur ? 'id="curhour"' : ''}><span class="hl"><b>${esc(fHour.format(at))}</b></span><div class="hp">
      ${mine.map(p => { const m = S.media[p.media[0]], say = summary(p); return `<button class="chip big ${isDone(p) ? 'done' : ''} ${isAlert(p) ? 'alert' : ''}" data-act="open" data-id="${p.id}" draggable="${movable(p)}"><span class="t">${esc(time(p.when))}</span>${codes(p)}${m?.thumb ? `<img class="thumb" src="/media/${m.id}/thumb" alt="">` : ''}<span class="w">${esc(title(p))}</span><span class="say ${isAlert(p) ? 'bad' : isDone(p) ? 'good' : ''}">${esc(say)}</span></button>`; }).join('')}
      ${past || mine.length ? '' : `<button class="addhr" data-act="new" data-day="${d.getTime()}" data-hour="${hr}" aria-label="New post at ${esc(fHour.format(at))}">Add a post</button>`}</div>
      <span class="hn">${mine.length ? posts_(mine.length) : ''}${mine.length && !past ? ` <button class="addmore" data-act="new" data-day="${d.getTime()}" data-hour="${hr}" aria-label="New post at ${esc(fHour.format(at))}">+</button>` : ''}</span></div>`;
  }
  return h + '</div>';
}

// ---------- list ----------
const FILTERS = {
  coming: ['Coming up', p => !p.draft && !isDone(p) && !isAlert(p)],
  problems: ['Not sent', p => !p.draft && isAlert(p)],
  posted: ['Posted', p => !p.draft && isDone(p)],
};
function list() {
  const posts = S.posts.filter(FILTERS[filter][1]).sort((a, b) => (filter === 'posted' ? b.when - a.when : a.when - b.when));
  for (const id of [...picked]) if (!posts.some(p => p.id === id && movable(p))) picked.delete(id);
  let h = `<div class="head"><h2>${FILTERS[filter][0]}</h2>${Object.entries(FILTERS).map(([k, [n]]) => `<button class="btn ${k === filter ? 'go' : ''}" aria-pressed="${k === filter}" data-act="filter" data-f="${k}">${n}</button>`).join('')}</div>`;
  if (!posts.length) return h + `<div class="none"><p>${{ coming: 'Nothing is scheduled. Write a post, pick a time, and it shows up here.', problems: 'Everything went out as planned.', posted: 'Posts show up here once they have gone out.' }[filter]}</p>${filter === 'coming' ? '<button class="btn go" data-act="new">New post</button>' : ''}</div>`;
  h += '<div class="list">';
  let day = null;
  for (const p of posts) {
    if (!day || !same(day, p.when)) { day = p.when; h += `<h3>${esc(fLong.format(day))}</h3>`; }
    const m = S.media[p.media[0]], say = summary(p);
    h += `<div class="line">${movable(p) ? `<input type="checkbox" data-pick="${p.id}" ${picked.has(p.id) ? 'checked' : ''} aria-label="Select ${esc(title(p))}">` : '<span></span>'}
      <span class="t">${esc(time(p.when))}</span>${codes(p)}${m?.thumb ? `<img class="thumb" src="/media/${m.id}/thumb" alt="">` : '<span class="noth"></span>'}
      <button class="open" data-act="open" data-id="${p.id}">${esc(title(p))}</button><span class="say ${isAlert(p) ? 'bad' : isDone(p) ? 'good' : ''}" title="${esc(say)}">${esc(say.length > 60 ? say.slice(0, 58) + '…' : say)}</span></div>`;
  }
  h += '</div>';
  if (picked.size) h += `<div class="bulk"><b>${picked.size} selected</b><span>Move</span><select id="dir" aria-label="Direction"><option value="1">later</option><option value="-1">earlier</option></select><span>by</span><input id="amount" type="number" min="1" max="999" value="1" aria-label="Amount"><select id="unit" aria-label="Unit"><option value="d">days</option><option value="h">hours</option><option value="w">weeks</option></select><button class="new" data-act="bulk">Move</button><button class="link" data-act="unpick">Clear selection</button></div>`;
  else if (posts.some(movable)) h = h.replace('</div>', `<button class="btn" data-act="pickall">Select all</button></div>`);
  return h;
}

// ---------- accounts ----------
const connected = p => S.accounts[p];
function account(p, extra = '') {
  const a = connected(p);
  if (!a) return '';
  return `${a.problem ? `<p class="heads bad">${esc(a.problem)}</p>` : ''}<div class="row"><span>Connected to <b>${esc(a.label)}</b></span></div><div class="row"><button class="btn warn" data-act="disconnect" data-p="${p}">Disconnect</button>${extra}</div>`;
}
const setup = (on, inner) => `<details ${on ? '' : 'open'}><summary>${on ? 'Connect again' : 'How to connect'}</summary>${inner}</details>`;
const out = (u, t) => `<a href="${u}" target="_blank" rel="noopener">${t}</a>`;
function accounts() {
  const c = p => `<span class="code ${p}">${PLATFORMS[p].code}</span>`;
  return `<div class="head"><h2>Accounts</h2></div><div class="acc">
  <p>You can use Post Timetable without connecting anything: at the set time it reminds you, with the text and files ready to post by hand. Connect an account and its posts go out by themselves. Each platform needs a one-time setup on its own developer site.</p>

  <article><h3>${c('facebook')} ${c('instagram')} Facebook and Instagram</h3>
    ${connected('facebook') || connected('instagram') ? `<p style="margin-top:8px">Facebook Page: <b>${esc(connected('facebook')?.label || 'not connected')}</b><br>Instagram: <b>${esc(connected('instagram')?.label || 'no professional account is linked to this Page')}</b></p>
      ${connected('facebook')?.problem || connected('instagram')?.problem ? `<p class="heads bad">${esc(connected('facebook')?.problem || connected('instagram')?.problem)}</p>` : ''}<div class="row"><button class="btn warn" data-act="disconnect" data-p="meta">Disconnect</button></div>` : ''}
    ${metaPages ? `<p style="margin-top:12px"><b>Which Page should posts go to?</b></p><div class="row">${metaPages.map(g => `<button class="btn" data-act="page" data-id="${esc(g.id)}">${esc(g.name)}${g.instagram ? ` and @${esc(g.instagram)}` : ''}</button>`).join('')}</div>` : ''}
    ${setup(connected('facebook'), `<p class="heads">Posts go to a Facebook Page, not a personal profile. Instagram must be a professional account (creator or business) that is linked to that Page.</p>
    <ol><li>Go to ${out('https://developers.facebook.com/apps/', 'Meta for Developers')} and create an app. Pick the use cases for managing a Page and for managing Instagram content.</li>
      <li>In the app, open App settings, then Basic. Copy the App ID and App secret into the boxes below.</li>
      <li>Open the ${out('https://developers.facebook.com/tools/explorer/', 'Graph API Explorer')} and pick your app. Add these permissions: <code>pages_show_list</code> <code>pages_read_engagement</code> <code>pages_manage_posts</code> <code>instagram_basic</code> <code>instagram_content_publish</code> <code>business_management</code></li>
      <li>Press Generate Access Token, tick your Page and Instagram account, then paste the token below.</li>
      <li>Switch the app from Development to Live in its dashboard. Meta asks for a link to a privacy policy first. Until the app is Live, only you can see what it posts.</li></ol>
    <form data-connect="meta"><label>App ID<input class="field" name="appId" required autocomplete="off"></label><label>App secret<input class="field" name="appSecret" type="password" required autocomplete="off"></label><label>Access token<input class="field" name="token" type="password" required autocomplete="off"></label><div><button class="btn go">Connect Facebook and Instagram</button></div></form>`)}
  </article>

  <article><h3>${c('youtube')} YouTube</h3>${account('youtube')}
    ${setup(connected('youtube'), `<p class="heads">Google keeps videos from new API projects private until it has audited the project. The ${out('https://support.google.com/youtube/contact/yt_api_form', 'audit form')} is free, but approval takes time. Until then, YouTube works best as a reminder.</p>
    <ol><li>In ${out('https://console.cloud.google.com/projectcreate', 'Google Cloud')}, create a project, then turn on the ${out('https://console.cloud.google.com/apis/library/youtube.googleapis.com', 'YouTube Data API v3')}.</li>
      <li>Open the ${out('https://console.cloud.google.com/auth/overview', 'Google Auth Platform')} and fill in the app details. Choose External.</li>
      <li>Under Audience, press Publish app. If you leave it in Testing, you must add yourself as a test user and sign in again every 7 days.</li>
      <li>Under Clients, create a client of the type Desktop app. Copy its ID and secret below.</li>
      <li>Google warns that the app isn't verified. It's your own app, so choose Advanced and carry on.</li></ol>
    <form data-connect="youtube"><label>Client ID<input class="field" name="clientId" required autocomplete="off"></label><label>Client secret<input class="field" name="clientSecret" type="password" required autocomplete="off"></label><div><button class="btn go">Sign in with Google</button></div></form>`)}
  </article>

  <article><h3>${c('x')} X</h3>${account('x')}
    ${setup(connected('x'), `<p class="heads">X charges for automatic posting: about $0.015 a post, or $0.20 if it has a link. You buy credits in advance. Reminders are free.</p>
    <ol><li>Sign in to the ${out('https://console.x.com/', 'X developer console')}, create an app, and add credits.</li>
      <li>Open the app's user authentication settings. Choose Read and write, and the type Web App.</li>
      <li>Set the callback URL to <code>${esc(S.redirect.x)}</code></li>
      <li>Copy the OAuth 2.0 client ID and client secret below.</li></ol>
    <form data-connect="x"><label>Client ID<input class="field" name="clientId" required autocomplete="off"></label><label>Client secret<input class="field" name="clientSecret" type="password" autocomplete="off"></label><div><button class="btn go">Sign in with X</button></div></form>`)}
    <label class="tick"><input type="checkbox" id="xlong" ${S.settings.xLong ? 'checked' : ''}> I have X Premium, so allow posts over 280 characters</label>
  </article>

  </div>`;
}

// ---------- settings ----------
// ---------- who publishes ----------
function publishers() {
  const s = S.settings;
  return `<article><h3>Who publishes your posts</h3>
    <p style="margin-top:8px">The app can post at the set time, or use the platform's own scheduler. With the platform's scheduler, posts go out even when this computer is off. You can choose differently for a single post.</p>
    <div class="who-list">${ORDER.map(k => { const on = !!connected(k), pick = pickFor(k, {}, s, on), auto = on && NATIVE[k].api;
      return `<div class="who-row"><span><span class="code ${k}">${PLATFORMS[k].code}</span> <b>${PLATFORMS[k].name}</b></span>
        <select class="btn" id="via-${k}" data-via="${k}" aria-label="Who publishes on ${PLATFORMS[k].name}"><option value="app" ${pick === 'app' ? 'selected' : ''}>${on ? 'Post Timetable' : 'Me, with a reminder'}</option><option value="platform" ${pick === 'platform' ? 'selected' : ''}>${theirs(k)}</option></select>
        <label>Takes posts <input class="btn" id="days-${k}" type="number" min="1" max="${on && NATIVE[k].hard || 730}" data-days="${k}" value="${daysFor(k, s, on)}"> days ahead</label>
        <small>${pick !== 'platform' ? '' : auto ? 'The app fills in the scheduler for you.' : NATIVE[k].api ? `You fill in the scheduler, and the app gives you the text, file and time. Connect ${PLATFORMS[k].name} and the app does it for you.` : `${PLATFORMS[k].name} doesn't let apps fill in its scheduler. The app gives you the text, file and time, and you set it there.`}</small></div>`; }).join('')}</div>
    <p style="margin-top:14px"><b>If a post is further ahead than the platform allows</b>, the app keeps it until it's close enough. Then:</p>
    <label class="tick"><input type="radio" name="beyond" id="b-platform" value="platform" ${s.beyond === 'app' ? '' : 'checked'}> Use the platform's scheduler as soon as it accepts the date</label>
    <label class="tick"><input type="radio" name="beyond" id="b-app" value="app" ${s.beyond === 'app' ? 'checked' : ''}> Leave it with Post Timetable until the set time</label></article>`;
}
async function setVia(k, v) {
  // This also changes posts that are waiting, unless they have their own choice.
  const n = S.posts.filter(p => !p.draft && p.targets[k]?.status === 'waiting' && !p.targets[k].byHand && !p.targets[k].via).length;
  if (n && !confirm(`This also applies to ${posts_(n)} waiting for ${PLATFORMS[k].name}.${v === 'platform' ? ` Those close enough go to ${theirs(k)} now.` : ''} Continue?`)) return render(true);
  await attempt(async () => { await api('PUT', '/api/settings', { via: { [k]: v } }); await refresh(); render(true); toast('Saved.'); });
}

// ---------- cleaning up files ----------
const size = b => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : b >= 1e6 ? `${Math.round(b / 1e6)} MB` : b ? `${Math.max(1, Math.round(b / 1e3))} KB` : '0 MB');
const weigh = ids => ids.reduce((n, id) => n + (S.media[id]?.size || 0), 0);
const files_ = n => `${n} ${n === 1 ? 'file' : 'files'}`;
const DELETE = [[null, 'Never, keep them'], [0, 'Right after posting'], [1, '1 hour after posting'], [6, '6 hours after posting'], [24, '1 day after posting'], [72, '3 days after posting'], [168, '1 week after posting'], [720, '30 days after posting']];
const words = h => (h === 0 ? 'right after posting' : h % 24 ? `${h} ${h === 1 ? 'hour' : 'hours'} after posting` : `${h / 24} ${h === 24 ? 'day' : 'days'} after posting`);
let custom = false;
function storage() {
  const v = S.settings.deleteAfterHours ?? null, preset = DELETE.some(([h]) => h === v), own = custom || !preset;
  const kept = Object.keys(S.media).filter(id => !S.media[id].gone && !S.media[id].path), spent = spentMedia(S.posts, S.media, 0);
  const copies = S.settings.keepCopies;
  return `<article><h3>Where your photos and videos are kept</h3>
    <div class="choices" role="radiogroup" aria-label="Where files are kept">
      <div class="choice"><input type="radio" name="keep" id="k-orig" value="orig" ${copies ? '' : 'checked'}><div><label for="k-orig"><b>Use my original files</b></label>
        <p>Saves space. The app posts each file from where it already is, so keep it until the post has gone out. If you move or rename it, the app looks for it, and tells you if it can't find it.</p></div></div>
      <div class="choice"><input type="radio" name="keep" id="k-copy" value="copy" ${copies ? 'checked' : ''}><div><label for="k-copy"><b>Make a copy in the app</b></label>
        <p>Safer, but takes up space twice. You can move or delete the original as soon as you've added it.</p></div></div>
    </div>
    <p style="margin-top:12px">This applies to files you add from now on. PNG photos and photos over 4.8 MB always get a small JPG version, because Instagram and X need one.</p></article>
  <article><h3>Delete copies after posting</h3>
    <p style="margin-top:8px">This is only for copies that the app made. It never deletes your original files.</p>
    <div class="row"><select id="wipe" class="btn" aria-label="When to delete files">${DELETE.map(([h, n]) => `<option value="${h}" ${!own && h === v ? 'selected' : ''}>${n}</option>`).join('')}<option value="custom" ${own ? 'selected' : ''}>${preset ? 'Choose my own time' : `My own time: ${words(v)}`}</option></select></div>
    ${own ? `<div class="row wipeown"><input id="wipen" class="field" type="number" min="1" max="365" value="${preset ? 2 : v % 24 ? v : v / 24}" aria-label="Amount"><select id="wipeu" class="field" aria-label="Unit"><option value="1">hours</option><option value="24" ${!preset && v % 24 === 0 ? 'selected' : ''}>days</option></select><span>after posting</span><button class="btn go" data-act="wipesave">Save</button></div>` : ''}
    <p style="margin-top:12px">A file is deleted only after its post has gone out everywhere you picked. Files in drafts and in waiting, late or failed posts are kept. The post itself stays in your history with a small preview.</p>
    <p style="margin-top:12px"><b>${size(weigh(kept))}</b> used by ${kept.length === 1 ? '1 copy' : `${kept.length} copies`}${spent.length ? `, of which <b>${size(weigh(spent))}</b> belongs to posts that are finished` : ''}.</p>
    ${spent.length ? `<div class="row"><button class="btn warn" data-act="wipenow">Delete finished posts' files now</button></div>` : ''}</article>`;
}
async function setWipe(hours) {
  // A short time can apply to posts that went out long ago, so say so before anything is deleted.
  const now = hours === null ? [] : spentMedia(S.posts, S.media, hours);
  if (now.length && !confirm(`This also deletes ${files_(now.length)} (${size(weigh(now))}) right now, from posts that already went out. Your original files stay. Continue?`)) return render(true);
  custom = false;
  await attempt(async () => { await api('PUT', '/api/settings', { deleteAfterHours: hours }); await refresh(); render(true); toast(hours === null ? 'Saved. Files are kept.' : `Saved. Files are deleted ${words(hours)}.`); });
}

const THEMES = [['blossom', 'Blossom'], ['lagoon', 'Lagoon'], ['night', 'Night']];
function settings() {
  const s = S.settings, ask = s.whenOffline === 'ask';
  return `<div class="head"><h2>Settings</h2></div><div class="acc">
  <article><h3>Colors</h3><div class="themes" role="radiogroup" aria-label="Colors">${THEMES.map(([k, n]) => `<label class="theme" data-theme="${k}"><span class="sw"><i></i><i></i><i></i></span><span><input type="radio" name="theme" id="th-${k}" value="${k}" ${document.documentElement.dataset.theme === k ? 'checked' : ''}> ${n}</span></label>`).join('')}</div></article>
  ${publishers()}
  <article><h3>If this computer is off or offline when a post is due</h3>
    <div class="choices" role="radiogroup" aria-label="What to do with late posts">
      <div class="choice"><input type="radio" name="whenOffline" id="w-send" value="send" ${ask ? '' : 'checked'}><div><label for="w-send"><b>Post it as soon as I'm back online</b></label>
        <p><label for="grace">If it's later than this, ask me instead:</label> <select id="grace" class="btn">${[[15, '15 minutes'], [60, '1 hour'], [120, '2 hours'], [360, '6 hours'], [1440, '1 day'], [0, 'never ask, always post']].map(([v, n]) => `<option value="${v}" ${v === s.graceMinutes ? 'selected' : ''}>${n}</option>`).join('')}</select></p></div></div>
      <div class="choice"><input type="radio" name="whenOffline" id="w-ask" value="ask" ${ask ? 'checked' : ''}><div><label for="w-ask"><b>Ask me first</b></label>
        <p>You get an alert when you log in, wake the computer or reconnect. Post it now, or pick a new time.</p></div></div>
    </div>
    ${S.startsWithComputer ? '' : `<p class="heads">Post Timetable doesn't start with your computer yet, so it can only do this once you open it. To change that, run <code>./install.sh</code> in its folder.</p>`}
    <p style="margin-top:12px">This is for automatic posts. Reminders always show up as soon as the app is running. Posts that a platform's own scheduler already has go out on time, even when this computer is off.</p></article>
  ${storage()}
  <article><h3>Desktop alerts</h3>
    <p style="margin-top:8px">Late posts and reminders alert you even when this page is closed.</p>
    ${S.alerts === false ? '<p class="heads bad">Alerts can\'t be shown on this desktop. Install <code>libnotify-bin</code> and try again. Until then, this page opens by itself when a post needs you.</p>' : ''}
    <div class="row"><button class="btn" data-act="testalert">Send a test alert</button></div></article>
  </div>`;
}

// ---------- the question about late posts ----------
const putOff = new Set();
function askLate() {
  const d = $('#late'), late = S.posts.filter(p => !p.draft && targets(p).some(([, t]) => t.status === 'missed')).sort((a, b) => a.when - b.when);
  if (d.open ? !late.length : E || !late.some(p => !putOff.has(p.id))) { if (d.open) shutLate(); return; }
  const html = `<div class="late"><h2>${late.length === 1 ? 'This post is late' : `${late.length} posts are late`}</h2>
    <p>This computer was off or offline when ${late.length === 1 ? 'it was' : 'they were'} due.${S.offline ? " You're still offline, so anything you post now goes out once the internet is back." : ''}</p>
    <div class="lates">${late.map(p => `<div><p><b>${esc(title(p))}</b></p><p class="say">Due ${esc(stamp(p.when))} <span class="codes">${targets(p).filter(([, t]) => t.status === 'missed').map(([k]) => `<span class="code ${k}">${PLATFORMS[k].code}</span>`).join('')}</span></p>
      <div class="row"><button class="btn" data-act="latenow" data-id="${p.id}">Post now</button><button class="btn" data-act="latemove" data-id="${p.id}">Reschedule</button></div></div>`).join('')}</div>
    <div class="row">${late.length > 1 ? '<button class="btn go" data-act="lateall">Post all now</button>' : ''}<button class="btn" data-act="latelater">Decide later</button></div></div>`;
  if (d.dataset.html !== html) { d.innerHTML = html; d.dataset.html = html; }
  if (!d.open) d.showModal();
}
function shutLate() { const d = $('#late'); document.body.append($('#toast')); d.close(); d.innerHTML = ''; d.dataset.html = ''; }
const lateIds = () => S.posts.filter(p => targets(p).some(([, t]) => t.status === 'missed')).map(p => p.id);
const sendLate = ids => attempt(async () => { await api('POST', '/api/late', { ids }); await refresh(); toast(S.offline ? "It goes out as soon as you're back online." : 'Sending it now.'); });

let shown = '';
function render(force) {
  for (const b of document.querySelectorAll('[data-view]')) b.dataset.view === view ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current');
  rail();
  // Don't wipe a half-filled account form when something changes in the background.
  if (view === 'settings' && !force && custom) return;
  if (view === 'accounts' && !force && [...document.querySelectorAll('.acc input.field')].some(i => i.value)) return;
  const main = $('#main'), scroller = $('.week'), keep = [main.scrollTop, scroller?.scrollTop, scroller?.scrollLeft];
  const focus = main.contains(document.activeElement) && document.activeElement.id;
  const html = { month, week, day, list, accounts, settings }[view]();
  if (html !== main.dataset.html) {
    const bulk = ['dir', 'amount', 'unit'].map(i => $('#' + i)?.value);
    main.innerHTML = html; main.dataset.html = '';
    if (view === 'week') { const w = $('.week'); if (shown === 'week') [w.scrollTop, w.scrollLeft] = keep.slice(1); else w.scrollTop = Math.max(0, (new Date().getHours() - 2) * PX); }
    if (shown === view) main.scrollTop = keep[0]; else { main.scrollTop = 0; if (view === 'day') $('#curhour')?.scrollIntoView({ block: 'center' }); }
    if (focus) $('#' + focus)?.focus();
    if (bulk[0] && $('#dir')) ['dir', 'amount', 'unit'].forEach((i, n) => { $('#' + i).value = bulk[n]; });
  }
  shown = view;
  if (E?.id) track();
  askLate();
}
function go(v) { custom = false; view = v; history.replaceState(null, '', '#' + v); render(true); }

// ---------- moving posts ----------
async function move(moves, done) {
  const old = moves.map(m => ({ id: m.id, when: S.posts.find(p => p.id === m.id).when }));
  try {
    await api('POST', '/api/reschedule', { moves });
    await refresh();
    toast(done, { undo: old.every(o => o.when > Date.now()) ? () => attempt(async () => { await api('POST', '/api/reschedule', { moves: old }); await refresh(); toast('Moved back.'); }) : null });
  } catch (e) { toast(e.message, { bad: true }); }
}
let drag = null;
document.addEventListener('dragstart', e => {
  const c = e.target.closest?.('.chip'); if (!c) return;
  drag = { id: c.dataset.id, dy: e.clientY - c.getBoundingClientRect().top };
  e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', c.dataset.id);
  setTimeout(() => c.classList.add('dragging'));
});
document.addEventListener('dragend', () => { drag = null; document.querySelectorAll('.over,.dragging').forEach(x => x.classList.remove('over', 'dragging')); });
document.addEventListener('dragover', e => {
  const zone = e.target.closest?.(drag ? '[data-day]:not(button)' : '.drop');
  document.querySelectorAll('.over').forEach(x => x !== zone && x.classList.remove('over'));
  if (zone || E) e.preventDefault();
  zone?.classList.add('over');
});
document.addEventListener('drop', e => {
  if (!drag) { if (E) { e.preventDefault(); $('.over')?.classList.remove('over'); addFiles(e.dataTransfer.files); } return; }
  const zone = e.target.closest('[data-day]:not(button)'); if (!zone) return;
  e.preventDefault();
  const p = S.posts.find(q => q.id === drag.id), d = new Date(Number(zone.dataset.day)), t = new Date(p.when);
  if ('slots' in zone.dataset) {
    const mins = Math.max(0, Math.min(1425, Math.round(((e.clientY - drag.dy - zone.getBoundingClientRect().top) / PX) * 4) * 15));
    d.setHours(0, mins);
  } else d.setHours('hour' in zone.dataset ? Number(zone.dataset.hour) : t.getHours(), t.getMinutes());
  if (d.getTime() === p.when) return;
  move([{ id: p.id, when: d.getTime() }], `Moved to ${stamp(d)}.`);
});

// ---------- editor ----------
const YT = { title: '', tags: '', category: '22', privacy: 'public', kids: false };
function blank(day, hour) {
  let w = new Date(Date.now() + HOUR); w.setMinutes(0, 0, 0); w = new Date(w.getTime() + HOUR);
  if (w.getHours() >= 22) w = plus(w, 1);
  if (w.getHours() >= 22 || w.getHours() < 9) w.setHours(9);
  if (day) { const d = new Date(day); d.setHours(hour ?? 18, 0, 0, 0); if (d > (hour == null ? w : new Date())) w = d; else if (hour != null) w = new Date(Math.ceil((Date.now() + 5 * 60000) / 300000) * 300000); }
  const last = S.posts.at(-1);
  const t = {};
  for (const k of last ? Object.keys(last.targets) : ORDER.filter(connected)) t[k] = { text: null, byHand: false, ...(k === 'youtube' ? YT : {}) };
  return { id: null, caption: '', media: [], targets: t, date: dateValue(w), time: timeValue(w), draft: true, tab: 'all', ups: [] };
}
function openPost(id, copy) {
  const p = S.posts.find(q => q.id === id); if (!p) return;
  const b = blank(), w = p.when && !copy ? new Date(p.when) : null;
  E = { ...b, id: copy ? null : id, caption: p.caption, media: p.media.filter(m => !copy || !S.media[m]?.gone), draft: copy ? true : p.draft, tab: 'all', targets: {} };
  for (const [k, t] of targets(p)) E.targets[k] = { text: t.text ?? null, byHand: !!t.byHand, via: t.via || null, beyondPick: copy ? null : t.beyondPick || null, ...(k === 'youtube' ? { title: t.title, tags: t.tags, category: t.category, privacy: t.privacy, kids: t.kids } : {}) };
  if (w) { E.date = dateValue(w); E.time = timeValue(w); }
  E.start = snapshot(); showEditor();
}
const snapshot = () => JSON.stringify([E.caption, E.media, E.targets, E.date, E.time]);
const current = () => S.posts.find(p => p.id === E?.id);
const postedOn = k => current()?.targets[k]?.status === 'posted';
const whenOf = () => { const d = new Date(`${E.date}T${E.time}`); return Number.isNaN(d.getTime()) ? null : d.getTime(); };

function showEditor() {
  E.start ??= snapshot();
  const d = $('#editor');
  d.innerHTML = `<div class="sheet"><header><h2>${!E.id ? 'New post' : E.draft ? 'Draft' : 'Edit post'}</h2><button class="shut" data-act="close" aria-label="Close">×</button></header>
    <div class="body"><div id="track"></div><fieldset><legend>Post to</legend><div class="places" id="places"></div></fieldset>
    <fieldset><legend>Photos and video</legend><div class="shots" id="shots"></div><button class="drop" data-act="files">Drop files here or choose them</button><input type="file" id="files" multiple accept="image/*,video/mp4,video/quicktime,video/webm" hidden></fieldset>
    <fieldset><legend>Text</legend><div class="tabs" role="tablist" id="tabs"></div><textarea id="text" aria-label="Text"></textarea><div class="under" id="under"></div></fieldset>
    <div id="yt"></div>
    <fieldset><legend>When</legend><div class="two" style="margin-top:0"><input class="field" type="date" id="date" aria-label="Date" value="${E.date}"><input class="field" type="time" id="time" aria-label="Time" value="${E.time}"></div>
      <div class="quick"><button class="btn" data-act="shift" data-h="1">1 hour later</button><button class="btn" data-act="shift" data-d="1">1 day later</button><button class="btn" data-act="shift" data-d="7">1 week later</button></div><div id="beyond"></div></fieldset>
    <ul class="probs" id="probs"></ul></div>
    <div class="foot" id="foot"></div></div>`;
  $('#text').value = E.caption;
  places(); shots(); tabs(); ytFields(); foot(); track();
  if (!d.open) d.showModal();
  if (!E.id) $('#text').focus();
}

// Who publishes this post on one platform.
function chooser(k, t) {
  const on = !!connected(k), live = current()?.targets[k];
  if (live && !current().draft && live.status === 'handed') return `<small>${live.manual ? `You scheduled it on ${PLATFORMS[k].name}` : `${theirs(k)} has it`}</small>`;
  const now = t.byHand ? 'hand' : pickFor(k, t, S.settings, on) === 'platform' ? 'platform' : on ? 'app' : 'hand';
  const only = k === 'youtube' && on && t.privacy !== 'public';
  const opts = [on && ['app', 'Post Timetable posts it'], !only && ['platform', on && NATIVE[k].api ? theirs(k) : `${theirs(k)}, set by me`], ['hand', 'Remind me to post']].filter(Boolean);
  return `<select class="who" data-who="${k}" aria-label="Who posts it on ${PLATFORMS[k].name}">${opts.map(([v, n]) => `<option value="${v}" ${v === now ? 'selected' : ''}>${n}</option>`).join('')}</select>`;
}
function places() {
  $('#places').innerHTML = ORDER.map(k => {
    const t = E.targets[k], locked = postedOn(k);
    return `<div class="place"><input type="checkbox" id="on-${k}" data-on="${k}" ${t ? 'checked' : ''} ${locked ? 'disabled' : ''}><label for="on-${k}"><span class="code ${k}">${PLATFORMS[k].code}</span> <b>${PLATFORMS[k].name}</b>${locked ? '<small>Already posted</small>' : ''}</label>
      ${t && !locked ? `<span></span>${chooser(k, t)}` : ''}</div>`;
  }).join('');
  beyond();
}
// The platform's scheduler can't reach that far: say so and let the user decide.
function beyond() {
  const el = $('#beyond'), when = whenOf(); if (!el) return;
  el.innerHTML = !when ? '' : ORDER.filter(k => E.targets[k] && !postedOn(k)).map(k => {
    const t = E.targets[k], on = !!connected(k), live = current()?.targets[k];
    if (t.byHand || pickFor(k, t, S.settings, on) !== 'platform' || timing(k, when, S.settings, on) !== 'beyond') return '';
    const n = PLATFORMS[k].name, from = fDay.format(opensAt(k, when, S.settings, on)), pick = t.beyondPick || S.settings.beyond;
    const back = live?.status === 'handed' ? (live.manual ? ` You'll need to delete the one you scheduled there.` : ` It is taken back from ${n} for now.`) : '';
    const opt = (v, text) => `<label class="tick"><input type="radio" name="beyond-${k}" data-beyond="${k}" value="${v}" ${v === pick ? 'checked' : ''}> ${text}</label>`;
    return `<div class="far"><p><b>${n} takes posts up to ${daysFor(k, S.settings, on)} days ahead.</b> This one is ${Math.round((when - Date.now()) / DAY)} days away, so the app keeps it until then.${back}</p>
      ${opt('platform', on && NATIVE[k].api ? `On ${from}, hand it to ${theirs(k)}` : `On ${from}, ask me to schedule it on ${n}`)}
      ${opt('app', on ? 'Keep it here, and Post Timetable posts it at the set time' : 'Keep it here, and remind me at the set time')}</div>`;
  }).join('');
}
function shots() {
  $('#shots').innerHTML = E.media.map((id, i) => {
    const m = S.media[id]; if (!m) return '';
    return `<div class="shot">${m.thumb ? `<img src="/media/${id}/thumb" alt="${esc(m.name)}">` : `<div class="blank">${esc(m.name)}</div>`}${m.gone ? '<small>Deleted after posting</small>' : m.missing ? '<small class="bad">File not found</small>' : m.path ? `<small title="${esc(m.path)}">Your original</small>` : ''}<div class="ctl">${isDone(current() || { targets: {} }) ? '' : `<button data-act="unshot" data-i="${i}">Remove</button>`}${i ? `<button data-act="left" data-i="${i}" aria-label="Move earlier">‹</button>` : ''}</div></div>`;
  }).join('') + E.ups.map(u => `<div class="shot"><div class="blank">${esc(u.name)}</div><div class="prog"><i style="width:${u.done}%"></i></div></div>`).join('');
}
function tabs() {
  const on = ORDER.filter(k => E.targets[k] && !postedOn(k));
  if (E.tab !== 'all' && !on.includes(E.tab)) { E.tab = 'all'; $('#text').value = E.caption; }
  $('#tabs').innerHTML = [['all', 'Everywhere'], ...on.map(k => [k, PLATFORMS[k].name])].map(([k, n]) => `<button role="tab" aria-selected="${E.tab === k}" class="${k !== 'all' && E.targets[k].text != null ? 'own' : ''}" data-act="tab" data-p="${k}">${n}</button>`).join('');
  verdict();
}
function ytFields() {
  const t = E.targets.youtube;
  $('#yt').innerHTML = !t || postedOn('youtube') ? '' : `<fieldset><legend>YouTube details</legend>
    <label><span class="lbl">Title</span><input class="field" data-yt="title" maxlength="150" value="${esc(t.title)}"></label>
    <label style="display:block;margin-top:12px"><span class="lbl">Tags, separated by commas</span><input class="field" data-yt="tags" value="${esc(t.tags)}"></label>
    <div class="two"><label><span class="lbl">Who can see it</span><select class="field" data-yt="privacy">${[['public', 'Everyone'], ['unlisted', 'Anyone with the link'], ['private', 'Only me']].map(([v, n]) => `<option value="${v}" ${v === t.privacy ? 'selected' : ''}>${n}</option>`).join('')}</select></label>
    <label><span class="lbl">Category</span><select class="field" data-yt="category">${[[22, 'People and blogs'], [1, 'Film and animation'], [20, 'Gaming'], [24, 'Entertainment'], [23, 'Comedy'], [27, 'Education'], [28, 'Science and technology'], [26, 'How-to and style'], [10, 'Music'], [17, 'Sports'], [19, 'Travel'], [25, 'News']].map(([v, n]) => `<option value="${v}" ${String(v) === t.category ? 'selected' : ''}>${n}</option>`).join('')}</select></label></div>
    <label class="tick"><input type="checkbox" data-yt="kids" ${t.kids ? 'checked' : ''}> This video is made for kids</label></fieldset>`;
}
function verdict() {
  const open = { ...E, targets: Object.fromEntries(Object.entries(E.targets).filter(([k]) => !postedOn(k))) };
  const r = check(open, S.media, S.settings);
  const lim = k => (k === 'x' && S.settings.xLong ? 25000 : LIMITS[k]);
  $('#under').innerHTML = Object.keys(r).map(k => { const n = lengthOf(k, textFor(open, k)); return `<span class="${n > lim(k) ? 'bad' : ''}">${PLATFORMS[k].code} ${n.toLocaleString()} / ${lim(k).toLocaleString()}</span>`; }).join('')
    + (E.tab !== 'all' && E.targets[E.tab]?.text != null ? '<button class="link" data-act="shared">Use the shared text</button>' : E.tab !== 'all' ? `<span>Typing here changes ${PLATFORMS[E.tab].name} only.</span>` : '');
  // Hold back the list of what's missing until something has been entered or a save was tried.
  const begun = E.tried || E.caption || E.media.length || E.id;
  $('#probs').innerHTML = begun ? Object.entries(r).flatMap(([k, v]) => [...v.errors.map(e => `<li>${/^(YouTube|Instagram|X|Facebook) /.test(e) ? '' : PLATFORMS[k].name + ': '}${esc(e)}</li>`), ...v.notes.map(e => way(k, E.targets[k]) === 'app' ? `<li class="note">${esc(e)}</li>` : '')]).join('') : '';
  return r;
}
function foot(err) {
  const p = current(), finished = p && isDone(p);
  $('#foot').innerHTML = `${err ? `<p class="err" role="alert">${esc(err)}</p>` : ''}
    ${finished ? '' : `<button class="btn go" data-act="save">${p && !p.draft ? 'Save changes' : 'Schedule post'}</button>`}
    ${!p || p.draft ? '<button class="btn" data-act="savedraft">Save draft</button>' : finished ? '' : `<button class="btn" data-act="now">Post now</button>`}
    <span class="sp"></span>${p ? `<button class="btn" data-act="copypost">Duplicate</button><button class="btn warn" data-act="delete">${E.sure ? 'Really delete?' : 'Delete'}</button>` : ''}`;
}
function track() {
  const p = current(), el = $('#track'); if (!el) return;
  if (!p || p.draft || targets(p).every(([, t]) => t.status === 'waiting' && !t.error)) { el.innerHTML = ''; return; }
  el.innerHTML = `<div class="track">${targets(p).map(([k, t]) => { const s = status(p, k, t); return `<div><span class="code ${k}">${PLATFORMS[k].code}</span><span class="say ${['failed', 'missed'].includes(t.status) ? 'bad' : t.status === 'posted' ? 'good' : ''}">${esc(s[0].toUpperCase() + s.slice(1))}</span>${actions(p, k, t)}</div>`; }).join('')}</div>`;
}

async function savePost(draft) {
  E.tried = true;
  if (E.ups.length) return foot('Wait for the files to finish loading.');
  const r = verdict();
  if (!draft) {
    const bad = Object.values(r).some(v => v.errors.length);
    if (!Object.keys(E.targets).length) return foot('Pick at least one place to post.');
    if (bad) { $('#probs').scrollIntoView({ block: 'end' }); return foot('Fix the points in red first.'); }
    if (!whenOf()) return foot('Pick a date and time.');
  }
  const body = { caption: E.caption, media: E.media, targets: E.targets, when: whenOf(), draft };
  try {
    const had = E.id, res = await api(E.id ? 'PUT' : 'POST', E.id ? `/api/posts/${E.id}` : '/api/posts', body);
    const was = current();
    closeEditor();
    await refresh();
    const id = had || res.id;
    const mine = draft ? [] : targets(S.posts.find(p => p.id === id) || { targets: {} }).filter(([, t]) => t.status === 'toset').map(([k]) => PLATFORMS[k].name);
    toast(mine.length ? `Saved. Now schedule it on ${mine.join(' and ')}: see Needs you.` : draft ? 'Draft saved.' : was && !was.draft ? `Saved. Goes out ${stamp(body.when)}.` : `Scheduled for ${stamp(body.when)}.`);
  } catch (e) { foot(e.message); }
}
function closeEditor() { E = null; document.body.append($('#toast')); $('#editor').close(); $('#editor').innerHTML = ''; askLate(); }
function tryClose() {
  if (!E) return;
  if ((snapshot() !== E.start || E.ups.length) && !confirm('Close without saving your changes?')) return;
  closeEditor();
}
$('#late').addEventListener('cancel', e => { e.preventDefault(); acts.latelater(); });
$('#editor').addEventListener('cancel', e => { e.preventDefault(); tryClose(); });
$('#editor').addEventListener('mousedown', e => { if (e.target === e.currentTarget) tryClose(); });

// ---------- files ----------
const toBlob = (c, q) => new Promise(r => c.toBlob(r, 'image/jpeg', q));
function draw(src, w, h, max) {
  const s = Math.min(1, max / Math.max(w, h)), c = document.createElement('canvas');
  c.width = Math.round(w * s); c.height = Math.round(h * s);
  const g = c.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.drawImage(src, 0, 0, c.width, c.height);
  return c;
}
async function readImage(file) {
  const bmp = await createImageBitmap(file).catch(() => { throw new Error(`${file.name} can't be read. Save it as JPG or PNG and add it again.`); });
  let blob = file, w = bmp.width, h = bmp.height;
  // Instagram only takes JPEG and X stops at 5 MB, so other photos are converted here.
  if (file.type !== 'image/gif' && (file.type !== 'image/jpeg' || file.size > 4.8e6)) {
    for (const [max, q] of [[4096, .92], [3000, .88], [2048, .85]]) { const c = draw(bmp, w, h, max); blob = await toBlob(c, q); [w, h] = [c.width, c.height]; if (blob.size < 4.8e6) break; }
  }
  return { blob, w, h, thumb: await toBlob(draw(bmp, bmp.width, bmp.height, 320), .8) };
}
function readVideo(file) {
  return new Promise(done => {
    const v = document.createElement('video'), url = URL.createObjectURL(file);
    const end = async ok => {
      clearTimeout(timer);
      const r = { blob: file, w: v.videoWidth || null, h: v.videoHeight || null, duration: Number.isFinite(v.duration) ? v.duration : null };
      if (ok && r.w) r.thumb = await toBlob(draw(v, r.w, r.h, 320), .8);
      URL.revokeObjectURL(url); done(r);
    };
    const timer = setTimeout(() => end(false), 10000);
    v.muted = true; v.preload = 'auto'; v.onerror = () => end(false);
    v.onloadeddata = () => { v.currentTime = Math.min(1, (v.duration || 2) / 2); }; v.onseeked = () => end(true);
    v.src = url;
  });
}
function send(url, blob, headers, progress) {
  return new Promise((ok, no) => {
    const x = new XMLHttpRequest(); x.open('POST', url);
    for (const [k, v] of Object.entries(headers)) x.setRequestHeader(k, v);
    x.upload.onprogress = e => progress?.((e.loaded / e.total) * 100);
    x.onload = () => { let b = {}; try { b = JSON.parse(x.responseText); } catch {} x.status < 300 ? ok(b) : no(new Error(b.error || 'The file could not be added.')); };
    x.onerror = () => no(new Error('The file could not be added.')); x.send(blob);
  });
}
const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
// Ask the app to find this file on the computer, by its size, first and last 64 KB.
async function linkOriginal(file, r) {
  const n = Math.min(65536, file.size), sig = hex(await crypto.subtle.digest('SHA-256', await new Blob([file.slice(0, n), file.slice(file.size - n)]).arrayBuffer()));
  const m = await api('POST', '/api/media/link', { name: file.name, size: file.size, type: file.type, sig, w: r.w, h: r.h, duration: r.duration });
  return m.found === false ? null : m;
}
async function addFiles(files) {
  const mine = E;
  for (const file of files) {
    const video = file.type.startsWith('video/');
    if (!video && !file.type.startsWith('image/')) { toast(`${file.name} isn't a photo or video.`, { bad: true }); continue; }
    const up = { name: file.name, done: 0 };
    mine.ups.push(up); if (E === mine) shots();
    try {
      const r = video ? await readVideo(file) : await readImage(file);
      // Converted photos are new files, so only untouched ones can be used in place.
      const inPlace = !S.settings.keepCopies && r.blob === file;
      let m = null;
      if (inPlace) { up.name = `Finding ${file.name}`; if (E === mine) shots(); m = await linkOriginal(file, r); }
      if (inPlace && !m) toast(`The app couldn't find where ${file.name} is stored, so it made a copy.`);
      m ||= await send('/api/media', r.blob, { 'Content-Type': r.blob.type, 'X-Media': encodeURIComponent(JSON.stringify({ name: file.name, w: r.w, h: r.h, duration: r.duration })) }, n => { up.done = n; if (E === mine) shots(); });
      if (r.thumb) { await send(`/api/media/${m.id}/thumb`, r.thumb, { 'Content-Type': 'image/jpeg' }); m.thumb = true; }
      S.media[m.id] = m; mine.media.push(m.id);
    } catch (e) { toast(e.message, { bad: true }); }
    mine.ups.splice(mine.ups.indexOf(up), 1);
    if (E === mine) { shots(); verdict(); }
  }
}

// ---------- clicks and typing ----------
const acts = {
  new: el => { E = blank(el.dataset.day ? Number(el.dataset.day) : null, el.dataset.hour ? Number(el.dataset.hour) : null); showEditor(); },
  open: el => openPost(el.dataset.id),
  close: tryClose,
  prev: () => { cursor = view === 'day' ? plus(cursor, -1) : view === 'week' ? plus(cursor, -7) : new Date(cursor.getFullYear(), cursor.getMonth() - 1, 1); render(true); },
  next: () => { cursor = view === 'day' ? plus(cursor, 1) : view === 'week' ? plus(cursor, 7) : new Date(cursor.getFullYear(), cursor.getMonth() + 1, 1); render(true); },
  today: () => { cursor = new Date(); render(true); },
  day: el => { cursor = new Date(Number(el.dataset.day)); go('day'); },
  filter: el => { filter = el.dataset.f; picked.clear(); render(true); },
  pickall: () => { S.posts.filter(FILTERS[filter][1]).filter(movable).forEach(p => picked.add(p.id)); render(true); },
  unpick: () => { picked.clear(); render(true); },
  bulk: async () => {
    const n = Number($('#dir').value) * Math.round(Number($('#amount').value)), u = $('#unit').value;
    if (!n) return toast('Enter how far to move them.', { bad: true });
    const moves = [...picked].map(id => { const d = new Date(S.posts.find(p => p.id === id).when); u === 'h' ? d.setTime(d.getTime() + n * HOUR) : d.setDate(d.getDate() + n * (u === 'w' ? 7 : 1)); return { id, when: d.getTime() }; });
    if (moves.some(m => m.when < Date.now())) return toast('Some of these would land in the past. Move them by a different amount.', { bad: true });
    const count = moves.length; picked.clear();
    await move(moves, `Moved ${count} ${count === 1 ? 'post' : 'posts'}.`);
  },
  alerts: async () => { await Notification.requestPermission(); render(); },
  copy: async el => { const p = S.posts.find(q => q.id === el.dataset.id), k = el.dataset.p; const t = k === 'youtube' ? `${p.targets.youtube.title}\n\n${textFor(p, k)}` : textFor(p, k); await attempt(async () => { await navigator.clipboard.writeText(t); toast('Text copied.'); }); },
  done: el => attempt(async () => { await api('POST', `/api/posts/${el.dataset.id}/done/${el.dataset.p}`); await refresh(); if (E) { places(); tabs(); ytFields(); foot(); } }),
  placed: el => attempt(async () => { await api('POST', `/api/posts/${el.dataset.id}/placed/${el.dataset.p}`); await refresh(); if (E) places(); toast('Noted.'); }),
  unplaced: el => attempt(async () => { await api('POST', `/api/posts/${el.dataset.id}/unplaced/${el.dataset.p}`); await refresh(); if (E) places(); }),
  retry: el => attempt(async () => { await api('POST', `/api/posts/${el.dataset.id}/retry/${el.dataset.p}`); await refresh(); }),
  // editor
  files: () => $('#files').click(),
  unshot: el => { E.media.splice(Number(el.dataset.i), 1); shots(); verdict(); },
  left: el => { const i = Number(el.dataset.i); [E.media[i - 1], E.media[i]] = [E.media[i], E.media[i - 1]]; shots(); },
  tab: el => { E.tab = el.dataset.p; $('#text').value = E.tab === 'all' ? E.caption : textFor(E, E.tab); tabs(); },
  shared: () => { E.targets[E.tab].text = null; $('#text').value = E.caption; tabs(); },
  shift: el => { const w = new Date(Math.max(whenOf() || 0, Date.now())); el.dataset.h ? w.setTime(w.getTime() + HOUR) : w.setDate(w.getDate() + Number(el.dataset.d)); E.date = $('#date').value = dateValue(w); E.time = $('#time').value = timeValue(w); beyond(); },
  save: () => savePost(false),
  savedraft: () => savePost(true),
  now: async () => {
    if (snapshot() !== E.start) return foot('Save your changes first, then post.');
    if (!E.sureNow) { E.sureNow = true; $('[data-act=now]').textContent = 'Really post now?'; return; }
    try { await api('POST', `/api/posts/${E.id}/now`); closeEditor(); await refresh(); toast('Sending it now.'); } catch (e) { foot(e.message); }
  },
  copypost: () => { const id = E.id; const lost = current().media.some(m => S.media[m]?.gone); openPost(id, true); toast(lost ? 'This is a copy, but its photos or videos were deleted after posting. Add them again.' : 'This is a copy. Pick a new time for it.', { bad: lost }); },
  delete: async () => {
    if (!E.sure) { E.sure = true; return foot(); }
    const live = targets(current()), held = live.some(([k, t]) => k === 'youtube' && t.status === 'handed' && !t.manual), own = live.filter(([, t]) => t.manual && t.status === 'handed').map(([k]) => PLATFORMS[k].name);
    try { await api('DELETE', `/api/posts/${E.id}`); closeEditor(); await refresh(); toast(own.length ? `Deleted here. Delete it on ${own.join(' and ')} too, or it will still go out.` : held ? 'Deleted here. The video stays on YouTube as private.' : 'Post deleted.', { bad: own.length > 0 }); } catch (e) { foot(e.message); }
  },
  // late posts and settings
  latenow: el => sendLate([el.dataset.id]),
  lateall: () => sendLate(lateIds()),
  latemove: el => { putOff.add(el.dataset.id); shutLate(); openPost(el.dataset.id); },
  latelater: () => { lateIds().forEach(i => putOff.add(i)); shutLate(); },
  wipesave: () => { const n = Math.round(Number($('#wipen').value)); n >= 1 && n <= 365 ? setWipe(n * Number($('#wipeu').value)) : toast('Enter a number from 1 to 365.', { bad: true }); },
  wipenow: () => {
    const ids = spentMedia(S.posts, S.media, 0);
    if (confirm(`Delete ${files_(ids.length)} (${size(weigh(ids))}) from posts that already went out? Your original files stay.`)) attempt(async () => { const r = await api('POST', '/api/clean'); await refresh(); toast(`Deleted ${files_(r.deleted)}.`); });
  },
  reveal: el => attempt(async () => { const r = await api('POST', `/api/media/${el.dataset.id}/reveal`); toast(r.shown ? `Opening the folder. The file is ${r.path}` : `The file is ${r.path}`); }),
  testalert: () => attempt(async () => { const r = await api('POST', '/api/alert-test'); toast(r.shown ? 'Alert sent. It should be on your screen now.' : "The alert couldn't be shown.", { bad: !r.shown }); }),
  // accounts
  disconnect: el => attempt(async () => { for (const p of el.dataset.p === 'meta' ? ['facebook', 'instagram'] : [el.dataset.p]) await api('DELETE', `/api/connect/${p}`); await refresh(); toast('Disconnected. Its posts are now reminders.'); }),
  page: el => attempt(async () => { await api('POST', '/api/meta/page', { pageId: el.dataset.id }); metaPages = null; document.querySelectorAll('.acc input.field').forEach(i => { i.value = ''; }); await refresh(); toast('Connected. Its waiting posts will now go out by themselves.'); }),
};
document.addEventListener('click', e => {
  const v = e.target.closest('[data-view]'); if (v) return go(v.dataset.view);
  const el = e.target.closest('[data-act]'); if (el) acts[el.dataset.act](el);
});
document.addEventListener('input', e => {
  const t = e.target;
  if (E && $('#foot .err')) foot();
  if (t.id === 'text') { if (E.tab === 'all') E.caption = t.value; else { const first = E.targets[E.tab].text == null; E.targets[E.tab].text = t.value; if (first) return tabs(); } verdict(); }
  if (t.dataset.yt) { E.targets.youtube[t.dataset.yt] = t.type === 'checkbox' ? t.checked : t.value; verdict(); }
  if (t.id === 'date') { E.date = t.value; beyond(); }
  if (t.id === 'time') { E.time = t.value; beyond(); }
  if (t.dataset.yt === 'privacy') places();
});
document.addEventListener('change', e => {
  const t = e.target;
  if (t.dataset.on) { const k = t.dataset.on; if (t.checked) E.targets[k] = { text: null, byHand: false, ...(k === 'youtube' ? YT : {}) }; else delete E.targets[k]; places(); $('#on-' + k).focus(); tabs(); ytFields(); if ($('#foot .err')) foot(); }
  if (t.dataset.who) {
    const k = t.dataset.who, x = E.targets[k], on = !!connected(k);
    Object.assign(x, { byHand: false, via: null });
    // Keep following Settings unless this post really differs from them.
    if (t.value === 'platform' || t.value === 'app' || !on) { const v = t.value === 'platform' ? 'platform' : 'app'; if (pickFor(k, x, S.settings, on) !== v) x.via = v; }
    else x.byHand = true;
    beyond(); verdict();
  }
  if (t.dataset.beyond) E.targets[t.dataset.beyond].beyondPick = t.value;
  if (t.dataset.via) setVia(t.dataset.via, t.value);
  if (t.dataset.days) { const n = Math.round(Number(t.value)); n >= 1 && n <= 730 ? attempt(async () => { await api('PUT', '/api/settings', { days: { [t.dataset.days]: n } }); await refresh(); render(true); toast('Saved.'); }) : toast('Enter a number of days from 1 to 730.', { bad: true }); }
  if (t.name === 'keep') attempt(async () => { await api('PUT', '/api/settings', { keepCopies: t.value === 'copy' }); toast(t.value === 'copy' ? 'Saved. New files are copied into the app.' : 'Saved. New files are used where they are.'); });
  if (t.name === 'beyond') attempt(async () => { await api('PUT', '/api/settings', { beyond: t.value }); toast('Saved.'); });
  if (t.dataset.pick) { t.checked ? picked.add(t.dataset.pick) : picked.delete(t.dataset.pick); render(true); $(`[data-pick="${t.dataset.pick}"]`)?.focus(); }
  if (t.id === 'files') { const f = [...t.files]; t.value = ''; addFiles(f); }
  if (t.id === 'wipe') { if (t.value === 'custom') { custom = true; render(true); $('#wipen').focus(); } else setWipe(t.value === 'null' ? null : Number(t.value)); }
  if (t.name === 'theme') { document.documentElement.dataset.theme = t.value; try { localStorage.setItem('theme', t.value); } catch {} render(true); }
  if (t.id === 'xlong') attempt(() => api('PUT', '/api/settings', { xLong: t.checked }));
  if (t.id === 'grace') attempt(async () => { await api('PUT', '/api/settings', { graceMinutes: Number(t.value), whenOffline: 'send' }); toast('Saved.'); });
  if (t.name === 'whenOffline') attempt(async () => { await api('PUT', '/api/settings', { whenOffline: t.value }); toast('Saved.'); });
});
document.addEventListener('submit', e => {
  const f = e.target.closest('[data-connect]'); if (!f) return;
  e.preventDefault();
  const b = f.querySelector('button'), p = f.dataset.connect; b.disabled = true;
  attempt(async () => {
    const r = await api('POST', `/api/connect/${p}`, Object.fromEntries(new FormData(f)));
    if (r.url) { location.href = r.url; return; }
    if (r.pages) metaPages = r.pages; else toast(r.instagram ? `Connected ${r.facebook} and @${r.instagram}. Waiting posts will now go out by themselves.` : `Connected ${r.facebook}. No Instagram account is linked to it.`);
    f.reset(); await refresh(); render(true);
  }).finally(() => { b.disabled = false; });
});

setInterval(countdown, 1000);
setInterval(() => { if (!drag) render(); }, 60000);
await refresh();
const back = new URLSearchParams(location.search);
if (back.size) {
  view = 'accounts'; render(true);
  back.get('problem') ? toast(back.get('problem'), { bad: true }) : toast(`${PLATFORMS[back.get('connected')]?.name || 'Account'} is connected. Its waiting posts will now go out by themselves.`);
  history.replaceState(null, '', '/#accounts');
}

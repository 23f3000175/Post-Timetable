import fs from 'node:fs';
import assert from 'node:assert';
import { execFileSync } from 'node:child_process';
const A = 'http://127.0.0.1:4680',
    O = { Origin: A };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const sh = k => execFileSync('bash', [process.env.TESTS + '/srv.sh', k], { stdio: 'ignore' });
const api = async (m, u, b) => {
    const r = await fetch(A + u, {
        method: m,
        headers: { ...O, Connection: 'close', 'Content-Type': 'application/json' },
        body: b ? JSON.stringify(b) : undefined,
    });
    const j = await r.json();
    if (!r.ok) throw Error(j.error);
    return j;
};
const T = async (id, p = 'x') => (await api('GET', '/api/state')).posts.find(q => q.id === id).targets[p];
const until = async (f, l, ms = 9000) => {
    const e = Date.now() + ms;
    while (Date.now() < e) {
        if (await f()) return;
        await sleep(60);
    }
    assert.fail('timeout: ' + l);
};
const mk = async (caption, ms, targets = { x: {} }, media = []) => (await api('POST', '/api/posts', { caption, media, targets, when: Date.now() + ms })).id;
const sent = async c => (await (await fetch('http://127.0.0.1:9100/__')).json()).log.filter(e => e.p === '/2/tweets' && JSON.parse(e.b).text === c).length;
const set = b => api('PUT', '/api/settings', b);
const log = () => (fs.existsSync('alerts.log') ? fs.readFileSync('alerts.log', 'utf8') : '');
const clr = () => {
    for (const f of ['alerts.log', 'opened.log', 'choice']) fs.rmSync(f, { force: true });
};
const ok = m => console.log('ok  ' + m);
// LATE = 1.2s at scale .01
clr();
await set({ whenOffline: 'send', graceMinutes: 120 });
let a = await mk('offsend', 800);
sh('noapp');
await sleep(2500);
sh('app');
await until(async () => (await T(a)).status === 'posted', 'a');
assert.equal(await sent('offsend'), 1);
assert(!log());
ok('send: computer off, posts on start without asking');
a = await mk('netsend', 900);
sh('nonet');
await until(async () => (await T(a)).held, 'held');
assert((await api('GET', '/api/state')).offline);
await sleep(2500);
let t = await T(a);
assert.equal(t.status, 'waiting');
assert(!t.attempts);
sh('net');
await until(async () => (await T(a)).status === 'posted', 'b');
assert.equal(await sent('netsend'), 1);
ok('send: internet down, waits without using up tries, posts once on reconnect');
await set({ whenOffline: 'ask' });
a = await mk('ontime', 700);
await until(async () => (await T(a)).status === 'posted', 'c');
ok('ask: on-time posts still go out without a question');
clr();
a = await mk('offask <b>&', 800);
let b = await mk('offask2', 900);
sh('noapp');
await sleep(2500);
sh('app');
await until(() => log().includes('late'), 'alert');
assert.equal((await T(a)).status, 'missed');
assert.match(log(), /2 posts are late/);
assert.match(log(), /&lt;b&gt;&amp;/);
assert.equal(await sent('offask2'), 0);
fs.writeFileSync('choice', 'post\n');
await until(async () => (await T(a)).status === 'posted' && (await T(b)).status === 'posted', 'd');
assert.equal(await sent('offask2'), 1);
ok('ask: computer off, one alert for both on start, "Post all now" posts them');
clr();
a = await mk('netask', 900);
sh('nonet');
await until(async () => (await T(a)).held, 'held2');
await sleep(2000);
assert(!log(), 'no alert while offline');
sh('net');
await until(async () => (await T(a)).status === 'missed', 'e');
await until(() => log().includes('netask'), 'alert2');
fs.writeFileSync('choice', 'open\n');
await until(() => fs.existsSync('opened.log'), 'open');
assert.equal((await T(a)).status, 'missed');
ok('ask: internet down, asks on reconnect; "Choose" opens the app');
await api('POST', '/api/reschedule', { moves: [{ id: a, when: Date.now() + 800 }] });
await until(async () => (await T(a)).status === 'posted', 'f');
ok('ask: rescheduling a late post sends it at the new time');
// answer yes while offline
clr();
a = await mk('yesoffline', 800);
sh('noapp');
sh('nonet');
await sleep(2200);
sh('app');
await until(async () => (await T(a)).status === 'missed', 'g');
await until(() => log().includes('yesoffline'), 'al');
await api('POST', '/api/late', { ids: [a] });
await until(async () => (await T(a)).held, 'h');
await until(() => log().includes('CLOSED'), 'closed');
sh('net');
await until(async () => (await T(a)).status === 'posted', 'i');
assert.equal(await sent('yesoffline'), 1);
ok('asked while still offline: "Post now" is remembered; alert closes once answered in the app');
// limit in send mode
await set({ whenOffline: 'send', graceMinutes: 5 });
clr();
a = await mk('limit', 500000);
sh('noapp');
const f = 'data/timetable.json',
    edit = (id, ago) => {
        const d = JSON.parse(fs.readFileSync(f));
        d.posts.find(p => p.id === id).when = Date.now() - ago;
        fs.writeFileSync(f, JSON.stringify(d));
    };
edit(a, 6 * 60000);
sh('app');
await until(async () => (await T(a)).status === 'missed', 'j');
ok('send: past the limit it asks instead');
await api('DELETE', '/api/posts/' + a);
await set({ graceMinutes: 0 });
a = await mk('nolimit', 500000);
sh('noapp');
edit(a, 9 * 86400000);
sh('app');
await until(async () => (await T(a)).status === 'posted', 'k');
ok('send: "never ask" posts however late');
// reminders alert
clr();
a = (await mk('byhand', 500, { instagram: { byHand: true }, x: { byHand: true } }).catch(() => null)) || (await mk('byhand', 500, { x: { byHand: true } }));
await until(() => log().includes('Time to post on X'), 'rem');
await api('POST', `/api/posts/${a}/done/x`);
await until(() => log().includes('CLOSED'), 'cl');
ok('reminder alerts, and closes when marked as posted');
// desktop not ready
clr();
fs.writeFileSync('nodesktop', '');
await set({ whenOffline: 'ask' });
a = await mk('early', 800);
sh('noapp');
await sleep(2200);
sh('app');
await until(() => log().split('early').length > 3, 'retries');
fs.rmSync('nodesktop');
await sleep(2000);
assert.equal((await api('GET', '/api/state')).alerts, true);
ok('keeps trying until the desktop can show alerts');
await api('DELETE', '/api/posts/' + a);
// yt mid upload
const vid = await (await fetch(A + '/api/media', { method: 'POST', headers: { ...O, 'Content-Type': 'video/mp4' }, body: fs.readFileSync('big.mp4') })).json();
assert.deepEqual(Object.keys(await api('POST', '/api/alert-test')), ['shown']);
const mock = async b => (await fetch('http://127.0.0.1:9100/__', b ? { method: 'POST', body: JSON.stringify(b) } : {})).json();
await mock({ put: 10, downAt: 12 });
a = await mk('yt', 500, { youtube: { title: 'Y', privacy: 'private' } }, [vid.id]);
await until(async () => (await mock()).st.down, 'down');
await sleep(2500);
assert.equal((await T(a, 'youtube')).status, 'sending');
await mock({ down: false });
await until(async () => (await T(a, 'youtube')).status === 'posted', 'yt');
let k = await mock();
const id = (await T(a, 'youtube')).remoteId;
assert.equal(k.st['s' + id].got, 40000000);
assert.equal(k.log.filter(e => e.p.startsWith('/upload/')).length, 1);
ok('YouTube upload cut off by the internet carries on from where it stopped');

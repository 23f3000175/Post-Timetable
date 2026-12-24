import fs from 'node:fs';
import assert from 'node:assert';
import { execFileSync } from 'node:child_process';
const A = 'http://127.0.0.1:4680',
    O = { Origin: A, Connection: 'close' };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const sh = k => execFileSync('bash', [process.env.TESTS + '/srv.sh', k], { stdio: 'ignore' });
const api = async (m, u, b) => {
    const r = await fetch(A + u, { method: m, headers: { ...O, 'Content-Type': 'application/json' }, body: b ? JSON.stringify(b) : undefined });
    const j = await r.json();
    if (!r.ok) throw Error(j.error);
    return j;
};
const mock = async b =>
    (await fetch('http://127.0.0.1:9100/__', { headers: { Connection: 'close' }, ...(b ? { method: 'POST', body: JSON.stringify(b) } : {}) })).json();
const fb = async () => (await mock()).st.fb || {};
const up = async (f, t) =>
    (
        await fetch(A + '/api/media', {
            method: 'POST',
            headers: { ...O, 'Content-Type': t, 'X-Media': encodeURIComponent(JSON.stringify({ w: 1200, h: 1000, duration: 30 })) },
            body: fs.readFileSync(f),
        })
    ).json();
const H = 3600e3,
    D = 24 * H;
const mk = async (c, ms, targets, media = []) => (await api('POST', '/api/posts', { caption: c, media, targets, when: Date.now() + ms })).id;
const P = async id => (await api('GET', '/api/state')).posts.find(p => p.id === id);
const T = async (id, p) => (await P(id)).targets[p];
const until = async (f, l) => {
    for (let i = 0; i < 100; i++) {
        if (await f()) return;
        await sleep(70);
    }
    assert.fail('timeout ' + l);
};
const st = (id, p, s) => until(async () => (await T(id, p)).status === s, `${p} ${s}`);
const set = b => api('PUT', '/api/settings', b);
const mv = (id, ms) => api('POST', '/api/reschedule', { moves: [{ id, when: Date.now() + ms }] });
const ok = m => console.log('ok  ' + m);
const put = async (id, ch) => {
    const p = await P(id);
    const t = {};
    for (const [k, v] of Object.entries(p.targets))
        t[k] = { text: v.text, byHand: v.byHand, via: v.via, beyondPick: v.beyondPick, title: v.title, privacy: v.privacy };
    return api('PUT', '/api/posts/' + id, { caption: p.caption, media: p.media, targets: t, when: p.when, ...ch(t, p) });
};
const edit = fn => {
    sh('noapp');
    const f = 'data/timetable.json',
        d = JSON.parse(fs.readFileSync(f));
    fn(d);
    fs.writeFileSync(f, JSON.stringify(d));
    sh('app');
};
let a = await mk('app fb', 2 * H, { facebook: {} });
await sleep(600);
assert.equal((await T(a, 'facebook')).status, 'waiting');
assert.equal(Object.keys(await fb()).length, 0);
ok('app mode: nothing is sent early');
await set({ via: { facebook: 'platform' } });
await st(a, 'facebook', 'handed');
let t = await T(a, 'facebook'),
    q = (await fb())[t.remoteId];
assert.equal(q.pub, false);
assert.equal(q.at, Math.floor((await P(a)).when / 1000));
ok('Facebook scheduler gets the post with the right time');
await mv(a, 5 * H);
await until(async () => (await fb())[t.remoteId].at === Math.floor((await P(a)).when / 1000), 'moved');
ok('rescheduling changes the time on Facebook');
await put(a, () => ({ caption: 'new words' }));
await until(async () => {
    const x = await T(a, 'facebook');
    return x.status === 'handed' && x.remoteId !== t.remoteId;
}, 'redo');
let f = await fb();
assert.equal(Object.keys(f).length, 1);
assert.equal(Object.values(f)[0].msg, 'new words');
ok('new text replaces the Facebook copy, never two');
await mv(a, 45 * D);
await st(a, 'facebook', 'waiting');
assert.equal(Object.keys(await fb()).length, 0);
assert.equal((await T(a, 'facebook')).beyond, 'platform');
ok('moved past 30 days: taken back from Facebook and kept in the app');
edit(d => {
    d.posts.find(p => p.id === a).when = Date.now() + 29 * D;
});
await st(a, 'facebook', 'handed');
ok('handed to Facebook once it is within 30 days');
t = await T(a, 'facebook');
edit(d => {
    d.posts.find(p => p.id === a).when = Date.now() - 1000;
});
await sleep(1500);
assert.equal((await T(a, 'facebook')).status, 'handed');
f = await fb();
f[t.remoteId].pub = true;
await mock({ fb: f });
await st(a, 'facebook', 'posted');
ok('checked and marked as posted after Facebook releases it');
let b = await mk('far app', 45 * D, { facebook: { beyondPick: 'app' } });
assert.equal((await T(b, 'facebook')).beyond, 'app');
edit(d => {
    d.posts.find(p => p.id === b).when = Date.now() + 20 * D;
});
await sleep(900);
assert.equal((await T(b, 'facebook')).status, 'waiting');
edit(d => {
    d.posts.find(p => p.id === b).when = Date.now() + 500;
});
await st(b, 'facebook', 'handed').catch(() => {});
await st(b, 'facebook', 'posted');
f = await fb();
assert(Object.values(f).some(x => x.msg === 'far app' && x.pub));
ok('too far + "leave it with the app": stays, and the app posts it itself');
await set({ beyond: 'app' });
b = await mk('far default', 45 * D, { facebook: {} });
assert.equal((await T(b, 'facebook')).beyond, 'app');
await set({ beyond: 'platform' });
assert.equal((await T(b, 'facebook')).beyond, 'platform');
ok('the general choice in Settings applies to waiting posts');
await api('DELETE', '/api/posts/' + b);
b = await mk('soon', 10 * 60e3, { facebook: {} });
await sleep(800);
assert.equal((await T(b, 'facebook')).status, 'waiting');
await mv(b, 700);
await st(b, 'facebook', 'posted');
ok('too close for the scheduler: the app posts it');
b = await mk('del', 3 * H, { facebook: {} });
await st(b, 'facebook', 'handed');
let n = Object.keys(await fb()).length;
await api('DELETE', '/api/posts/' + b);
assert.equal(Object.keys(await fb()).length, n - 1);
ok('deleting removes it from Facebook');
b = await mk('off', 3 * H, { facebook: {}, x: {} });
await st(b, 'facebook', 'handed');
await put(b, t => {
    delete t.facebook;
    return { targets: t };
});
assert(!(await T(b, 'facebook')));
assert.equal(Object.keys(await fb()).length, n - 1);
assert.equal((await T(b, 'x')).status, 'waiting');
ok('turning Facebook off removes it there');
b = await mk('now', 3 * H, { facebook: {} });
await st(b, 'facebook', 'handed');
await api('POST', `/api/posts/${b}/now`);
await st(b, 'facebook', 'posted');
assert.equal(Object.values(await fb()).filter(x => x.msg === 'now').length, 1);
ok('"Post now" on a scheduled post publishes one copy');
const vid = await up('v.webm', 'video/mp4');
b = await mk('clip', 4 * H, { facebook: {} }, [vid.id]);
await st(b, 'facebook', 'handed');
q = (await fb())[(await T(b, 'facebook')).remoteId];
assert(q.at && !q.pub);
ok('videos go to the Facebook scheduler too');
// by hand
b = await mk('tweet', 3 * H, { x: { via: 'platform' } });
await st(b, 'x', 'toset');
assert.equal((await mock()).log.filter(e => e.p === '/2/tweets').length, 0);
await api('POST', `/api/posts/${b}/placed/x`);
assert.equal((await T(b, 'x')).status, 'handed');
await mv(b, 6 * H);
t = await T(b, 'x');
assert(t.status === 'toset' && t.moved);
await api('POST', `/api/posts/${b}/placed/x`);
edit(d => {
    d.posts.find(p => p.id === b).when = Date.now() + 300;
});
await st(b, 'x', 'posted');
assert((await T(b, 'x')).assumed);
assert.equal((await mock()).log.filter(e => e.p === '/2/tweets').length, 0);
ok('X by hand: asks, follows a reschedule, and never uses the paid route');
b = await mk('tweet2', 3 * H, { x: { via: 'platform' } });
await st(b, 'x', 'toset');
edit(d => {
    d.posts.find(p => p.id === b).when = Date.now() + 300;
});
await st(b, 'x', 'remind');
ok('not scheduled by hand in time: becomes a reminder');
const pic = await up('p.jpg', 'image/jpeg');
b = await mk('gram', 40 * D, { instagram: { via: 'platform' } }, [pic.id]);
await sleep(600);
assert.equal((await T(b, 'instagram')).status, 'waiting');
await mv(b, 20 * D);
await st(b, 'instagram', 'toset');
await api('POST', `/api/posts/${b}/placed/instagram`);
await mv(b, 50 * D);
t = await T(b, 'instagram');
assert(t.status === 'toset' && t.moved);
await api('POST', `/api/posts/${b}/placed/instagram`);
assert.equal((await T(b, 'instagram')).status, 'waiting');
await set({ days: { instagram: 60 } });
await st(b, 'instagram', 'toset');
ok('Instagram by hand: kept past 30 days, asks when allowed, limit can be changed');
b = await mk('yt app', 3 * H, { youtube: { title: 'A', privacy: 'public', via: 'app' } }, [vid.id]);
let c = await mk('yt native', 300 * D, { youtube: { title: 'B', privacy: 'public' } }, [vid.id]);
await st(c, 'youtube', 'handed');
assert.equal((await T(b, 'youtube')).status, 'waiting');
await api('DELETE', '/api/posts/' + c);
c = await mk('yt unlisted', 3 * H, { youtube: { title: 'C', privacy: 'unlisted' } }, [vid.id]);
await sleep(700);
assert.equal((await T(c, 'youtube')).status, 'waiting');
ok('YouTube: app or scheduler per post; unlisted stays with the app');
await api('DELETE', '/api/connect/facebook');
b = await mk('fb by hand', 3 * H, { facebook: {} });
await st(b, 'facebook', 'toset');
ok('Facebook not connected: asks you to schedule it by hand');

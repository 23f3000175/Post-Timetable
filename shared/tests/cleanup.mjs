import fs from 'node:fs';
import assert from 'node:assert';
import { execFileSync } from 'node:child_process';
const A = 'http://127.0.0.1:4680',
    O = { Origin: A, Connection: 'close' },
    D = 'data/media/';
const sleep = ms => new Promise(r => setTimeout(r, ms));
const sh = k => execFileSync('bash', [process.env.TESTS + '/srv.sh', k], { stdio: 'ignore' });
const api = async (m, u, b) => {
    const r = await fetch(A + u, { method: m, headers: { ...O, 'Content-Type': 'application/json' }, body: b ? JSON.stringify(b) : undefined });
    const j = await r.json();
    if (!r.ok) throw Error(j.error);
    return j;
};
const up = async () => {
    const m = await (
        await fetch(A + '/api/media', {
            method: 'POST',
            headers: { ...O, 'Content-Type': 'image/jpeg', 'X-Media': encodeURIComponent(JSON.stringify({ name: 'my.jpg', w: 1200, h: 1000 })) },
            body: fs.readFileSync('p.jpg'),
        })
    ).json();
    await fetch(A + `/api/media/${m.id}/thumb`, { method: 'POST', headers: { ...O, 'Content-Type': 'image/jpeg' }, body: fs.readFileSync('p.jpg') });
    return m;
};
const mk = async (c, ms, media, targets = { x: {}, facebook: {} }, draft) =>
    (await api('POST', '/api/posts', { caption: c, media, targets, when: Date.now() + ms, draft })).id;
const S = () => api('GET', '/api/state'),
    P = async id => (await S()).posts.find(p => p.id === id);
const until = async (f, l) => {
    for (let i = 0; i < 120; i++) {
        if (await f()) return;
        await sleep(80);
    }
    assert.fail('timeout ' + l);
};
const done = id => until(async () => Object.values((await P(id)).targets).every(t => t.status === 'posted'), 'done');
const has = m => fs.existsSync(D + m.file);
const set = h => api('PUT', '/api/settings', { deleteAfterHours: h });
const ok = m => console.log('ok  ' + m);
const age = (id, h) => {
    sh('noapp');
    const f = 'data/timetable.json',
        d = JSON.parse(fs.readFileSync(f));
    for (const t of Object.values(d.posts.find(p => p.id === id).targets)) t.postedAt = Date.now() - h * 3600e3;
    fs.writeFileSync(f, JSON.stringify(d));
    sh('app');
};
let a = await up();
let p = await mk('keep', 400, [a.id]);
await done(p);
await sleep(1200);
assert(has(a));
ok('default keeps files');
await set(1);
await sleep(1200);
assert(has(a));
age(p, 0.9);
await sleep(900);
assert(has(a));
age(p, 1.1);
await until(() => !has(a), '1h');
let s = await S();
assert(s.media[a.id].gone);
assert(fs.existsSync(D + a.id + '.thumb.jpg'));
assert.equal((await fetch(A + '/media/' + a.id + '/thumb')).status, 200);
assert.equal((await fetch(A + '/media/' + a.id)).status, 404);
assert(s.posts.find(q => q.id === p));
ok('1 hour: kept at 54 min, deleted after 66 min; post and preview stay');
await set(0);
let b = await up();
let q = await mk('now', 400, [b.id]);
await done(q);
await until(() => !has(b), 'now');
ok('right after posting');
let c = await up();
q = await mk('shared1', 400, [c.id]);
let r = await mk('shared2', 5000e3, [c.id]);
await done(q);
await sleep(1500);
assert(has(c));
await api('DELETE', '/api/posts/' + r);
await until(() => !has(c), 'shared');
ok('kept while another scheduled post uses the same file');
let d = await up();
q = await mk('part', 400, [d.id], { x: {}, instagram: { byHand: true } });
await until(async () => (await P(q)).targets.x.status === 'posted', 'x');
await sleep(1500);
assert(has(d));
await api('POST', `/api/posts/${q}/done/instagram`);
await until(() => !has(d), 'part');
ok('kept until every platform is done, reminders included');
let e = await up();
q = await mk('draft', null, [e.id], { x: {} }, true);
await sleep(1200);
assert(has(e));
ok('drafts keep files');
await assert.rejects(() => mk('reuse', 9e6, [b.id]), /deleted from the app/);
await assert.rejects(() => mk('unknown', 9e6, ['ffffffffffffffff']), /deleted from the app/);
ok("a deleted file can't silently vanish from a new post");
await set(null);
let f = await up();
q = await mk('clean', 400, [f.id]);
await done(q);
await sleep(900);
assert(has(f));
assert.equal((await api('POST', '/api/clean')).deleted, 1);
assert(!has(f) && has(e));
ok('"delete now" clears finished posts only');
await api('DELETE', '/api/posts/' + p);
ok('finished post with deleted file can be removed');

import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import assert from 'node:assert';
import { execFileSync } from 'node:child_process';
const A = 'http://127.0.0.1:4680',
    O = { Origin: A, Connection: 'close' },
    U = path.resolve('userhome'),
    M = 'data/media';
const sleep = ms => new Promise(r => setTimeout(r, ms));
const sh = k => execFileSync('bash', [process.env.TESTS + '/srv.sh', k], { stdio: 'ignore' });
const api = async (m, u, b) => {
    const r = await fetch(A + u, { method: m, headers: { ...O, 'Content-Type': 'application/json' }, body: b ? JSON.stringify(b) : undefined });
    const j = await r.json();
    if (!r.ok) throw Error(j.error);
    return j;
};
const sig = b => {
    const n = Math.min(65536, b.length);
    return crypto
        .createHash('sha256')
        .update(b.subarray(0, n))
        .update(b.subarray(b.length - n))
        .digest('hex');
};
const link = (f, type = 'video/mp4') => {
    const b = fs.readFileSync(f);
    return api('POST', '/api/media/link', { name: path.basename(f), size: b.length, type, sig: sig(b), w: 720, h: 1280, duration: 30 });
};
const S = () => api('GET', '/api/state'),
    P = async id => (await S()).posts.find(p => p.id === id),
    T = async (id, p) => (await P(id)).targets[p];
const until = async (f, l) => {
    for (let i = 0; i < 110; i++) {
        if (await f()) return;
        await sleep(70);
    }
    assert.fail('timeout ' + l);
};
const st = (id, p, s) => until(async () => (await T(id, p)).status === s, `${p} ${s}`);
const mk = async (c, ms, media, targets) => (await api('POST', '/api/posts', { caption: c, media, targets, when: Date.now() + ms })).id;
const copies = () => fs.readdirSync(M).filter(f => !f.includes('thumb'));
const mock = async () => (await fetch('http://127.0.0.1:9100/__', { headers: { Connection: 'close' } })).json();
const ok = m => console.log('ok  ' + m);
fs.rmSync(U, { recursive: true, force: true });
for (const d of ['Videos/My stories', 'Downloads', 'Projects/game/node_modules', '.hidden']) fs.mkdirSync(path.join(U, d), { recursive: true });
const big = fs.readFileSync('big.mp4'),
    v = U + '/Videos/My stories/rift & dawn.mp4';
fs.writeFileSync(v, big);
const twin = Buffer.from(big);
twin[70] ^= 1;
fs.writeFileSync(U + '/Downloads/rift & dawn.mp4', twin);
fs.writeFileSync(U + '/.hidden/x.mp4', Buffer.from('hidden file'));
let m = await link(v);
assert.equal(m.path, v);
assert.equal(copies().length, 0);
ok('finds the right original, not a lookalike with the same name and size; no copy made');
const r = await fetch(A + '/media/' + m.id, { headers: { Range: 'bytes=0-9', Connection: 'close' } });
assert.equal(r.status, 206);
assert.equal((await link(U + '/.hidden/x.mp4')).found, false);
ok('plays from the original; unknown files are reported as not found');
let a = await mk('from original', 900, [m.id], { x: {}, facebook: {} });
await st(a, 'x', 'posted');
await st(a, 'facebook', 'posted');
assert.equal((await mock()).log.filter(e => e.p.endsWith('/append')).length, 10);
assert(fs.existsSync(v));
ok('40 MB video posted straight from the original');
await api('PUT', '/api/settings', { deleteAfterHours: 0 });
await sleep(1500);
await api('POST', '/api/clean');
assert(fs.existsSync(v));
await api('DELETE', '/api/posts/' + a);
await sleep(300);
sh('noapp');
const f = 'data/timetable.json',
    d = JSON.parse(fs.readFileSync(f));
for (const x of Object.values(d.media)) x.addedAt = 0;
fs.writeFileSync(f, JSON.stringify(d));
sh('app');
await sleep(900);
assert.equal((await S()).media[m.id], undefined);
assert(fs.existsSync(v));
assert(fs.readFileSync(v).equals(big));
ok('no cleanup ever deletes the original');
await api('PUT', '/api/settings', { deleteAfterHours: null });
// moved + renamed
m = await link(v);
a = await mk('moved', 9e6, [m.id], { x: {} });
const v2 = U + '/Projects/game/final cut.mp4';
fs.renameSync(v, v2);
await until(async () => (await S()).media[m.id].path === v2, 'follow');
assert.equal((await S()).media[m.id].missing, undefined);
ok('follows a file that was moved and renamed');
// replaced by a new export
fs.writeFileSync(v2, big.subarray(0, 9000000));
await until(async () => (await S()).media[m.id].size === 9000000, 'newer');
ok('uses the new version when the file is saved again');
// missing
fs.rmSync('alerts.log', { force: true });
fs.renameSync(v2, '../away.mp4');
await until(async () => (await S()).media[m.id].missing, 'missing');
await until(() => fs.existsSync('alerts.log') && fs.readFileSync('alerts.log', 'utf8').includes('file is missing'), 'alert');
ok('warns early when the file is gone');
await assert.rejects(() => api('PUT', '/api/posts/' + a, { caption: 'moved', media: [m.id], targets: { x: {} }, when: Date.now() + 9e6 }), /any more/);
await api('POST', '/api/reschedule', { moves: [{ id: a, when: Date.now() + 500 }] });
await st(a, 'x', 'failed');
assert.match((await T(a, 'x')).error, /isn't on this \w+/);
ok('a missing file fails with a clear reason, and nothing is sent');
fs.renameSync('../away.mp4', v2);
await until(async () => !(await S()).media[m.id].missing, 'back');
await api('POST', `/api/posts/${a}/retry/x`);
await st(a, 'x', 'posted');
ok('put back: the warning clears and Try again works');
const j = await api('POST', `/api/media/${m.id}/reveal`);
assert(j.shown);
assert.match(fs.readFileSync('gdbus.log', 'utf8'), /final%20cut\.mp4/);
ok('Show file opens its folder');
await assert.rejects(() => api('POST', '/api/media/link', { name: '../../etc/passwd', size: 5, type: 'video/mp4', sig: '0'.repeat(64) }), /Unreadable/);
ok("paths can't be passed in from outside");

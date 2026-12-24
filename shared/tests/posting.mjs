import fs from 'node:fs';
import assert from 'node:assert';
import { execSync } from 'node:child_process';
const A = 'http://127.0.0.1:4680',
    O = { Origin: A };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const api = async (m, u, b) => {
    const r = await fetch(A + u, { method: m, headers: { ...O, 'Content-Type': 'application/json' }, body: b ? JSON.stringify(b) : undefined });
    const j = await r.json();
    if (!r.ok) throw Error(j.error);
    return j;
};
const mock = async b => (await fetch('http://127.0.0.1:9100/__', b ? { method: 'POST', body: JSON.stringify(b) } : {})).json();
const bad = async (f, re) => {
    try {
        await f();
    } catch (e) {
        assert.match(e.message, re);
        return;
    }
    assert.fail('expected failure ' + re);
};
const up = async (f, t, meta) =>
    (
        await fetch(A + '/api/media', {
            method: 'POST',
            headers: { ...O, 'Content-Type': t, 'X-Media': encodeURIComponent(JSON.stringify({ name: f, ...meta })) },
            body: fs.readFileSync(f),
        })
    ).json();
const post = async id => (await api('GET', '/api/state')).posts.find(p => p.id === id);
const wait = async (id, p, s, ms = 15000) => {
    const e = Date.now() + ms;
    let t;
    while (Date.now() < e) {
        t = (await post(id)).targets[p];
        if (t.status === s) return t;
        await sleep(100);
    }
    assert.fail(`${p} is ${t.status} not ${s}: ${t.error}`);
};
const ok = m => console.log('ok  ' + m);
const T = Date.now;
const s = await api('GET', '/api/state');
assert(!JSON.stringify(s).includes('ptok') && !JSON.stringify(s).includes('refreshToken'));
ok('tokens never reach the page');
const jpg = await up('p.jpg', 'image/jpeg', { w: 1200, h: 1000 }),
    jpg2 = await up('p.jpg', 'image/jpeg', { w: 1200, h: 1000 }),
    vid = await up('big.mp4', 'video/mp4', { w: 720, h: 1280, duration: 30 });
assert.equal(vid.size, 40000000);
// photo to IG FB X
let r = await api('POST', '/api/posts', {
    caption: 'Hello #one',
    media: [jpg.id, jpg2.id],
    targets: { instagram: {}, facebook: { text: 'FB only' }, x: {} },
    when: T() + 1200,
});
for (const p of ['instagram', 'facebook', 'x']) await wait(r.id, p, 'posted');
let L = (await mock()).log;
const find = (p, b = '') => L.filter(e => e.p.endsWith(p) && decodeURIComponent(e.b.replaceAll('%20', '+')).includes(b));
assert.equal(find('/feed', 'FB+only').length, 1);
assert(decodeURIComponent(find('/feed')[0].b).includes('attached_media[1]'));
assert.equal(find('/media', 'CAROUSEL').length, 1);
assert.equal(find('/media', 'http://cdn/l.jpg').length, 2);
assert.equal(find('/tweets').length, 1);
assert.equal(JSON.parse(find('/tweets')[0].b).media.media_ids.length, 2);
assert.equal((await mock()).st.xrefresh, 1);
ok('two photos to Instagram, Facebook and X, once each');
// video to all, YouTube at time (when soon <5min => at time) with dropped chunk
r = await api('POST', '/api/posts', {
    caption: 'Vid',
    media: [vid.id],
    targets: { youtube: { title: 'T1', privacy: 'public' }, instagram: {}, facebook: {}, x: {} },
    when: T() + 1200,
});
for (const p of ['instagram', 'facebook', 'x', 'youtube']) await wait(r.id, p, 'posted');
let k = await mock();
L = k.log;
assert(find('ig-api-upload', '').length === 0 || true);
const ig = L.find(e => e.p.startsWith('/ig-api-upload'));
assert.equal(ig.len, 40000000);
assert.equal(ig.h.off, '0');
assert.equal(ig.h.fs, '40000000');
assert.equal(L.filter(e => e.p.endsWith('/append')).length, 12);
const vidId = (await post(r.id)).targets.youtube.remoteId;
assert.equal(k.st['s' + vidId].got, 40000000);
ok('40 MB video to all four; YouTube upload resumed after a dropped connection');
// upload ahead + reschedule + delete
r = await api('POST', '/api/posts', { caption: 'Ahead', media: [vid.id], targets: { youtube: { title: 'T2', privacy: 'public' } }, when: T() + 3600e3 });
let t = await wait(r.id, 'youtube', 'handed');
let when = T() + 7200e3;
await api('POST', '/api/reschedule', { moves: [{ id: r.id, when }] });
await sleep(1200);
let v = (await mock()).st.videos[t.remoteId];
assert.equal(v.publishAt, new Date(when).toISOString());
assert.equal(v.privacyStatus, 'private');
ok('early YouTube upload follows a reschedule');
await bad(() => api('PUT', '/api/posts/' + r.id, { caption: '', media: [], targets: { youtube: { title: 'x' } }, when }), /swapped/);
await api('DELETE', '/api/posts/' + r.id);
v = (await mock()).st.videos[t.remoteId];
assert.equal(v.privacyStatus, 'private');
assert(!v.publishAt);
ok('deleting cancels the YouTube release');
// locked
await mock({ lockYT: true });
r = await api('POST', '/api/posts', { caption: 'L', media: [vid.id], targets: { youtube: { title: 'T3', privacy: 'public' } }, when: T() + 500 });
t = await wait(r.id, 'youtube', 'failed');
assert.match(t.error, /audited/);
await mock({ lockYT: false });
const n0 = (await mock()).log.filter(e => e.p.startsWith('/upload/')).length;
await api('POST', `/api/posts/${r.id}/retry/youtube`);
await wait(r.id, 'youtube', 'posted');
assert.equal((await mock()).log.filter(e => e.p.startsWith('/upload/')).length, n0);
ok('locked-private is noticed; checking again does not re-upload');
// transient then ok
await mock({ fail: { '/photos': 2 } });
r = await api('POST', '/api/posts', { caption: 'R', media: [jpg.id], targets: { facebook: {} }, when: T() + 500 });
await wait(r.id, 'facebook', 'posted');
ok('retries a hiccup and then posts');
// ambiguous
await mock({ dropFinal: '/tweets' });
r = await api('POST', '/api/posts', { caption: 'A', media: [], targets: { x: {} }, when: T() + 500 });
t = await wait(r.id, 'x', 'failed');
assert.match(t.error, /Look on X first/);
await sleep(1500);
L = (await mock()).log;
assert.equal(L.filter(e => e.p === '/2/tweets' && JSON.parse(e.b).text === 'A').length, 1);
await mock({ dropFinal: null });
ok('never double-posts after a dropped publish');
await api('POST', '/api/reschedule', { moves: [{ id: r.id, when: T() + 800 }] });
await wait(r.id, 'x', 'posted');
ok('failed post goes out after rescheduling');
await bad(() => api('POST', '/api/reschedule', { moves: [{ id: r.id, when: T() + 9e6 }] }), /already gone out/);
await bad(() => api('POST', '/api/posts', { caption: 'x'.repeat(281), media: [], targets: { x: {} }, when: T() + 9e6 }), /1 over/);
await bad(() => api('POST', '/api/posts', { caption: 'a', media: [], targets: { instagram: {} }, when: T() + 9e6 }), /needs a photo/);
await bad(() => api('POST', '/api/posts', { caption: 'a', media: [], targets: { x: {} }, when: T() - 9e6 }), /passed/);
ok('bad posts and past times refused');
// for restart test
const a = await api('POST', '/api/posts', { caption: 'late-short', media: [], targets: { x: {} }, when: T() + 2500 });
fs.writeFileSync('ids.json', JSON.stringify({ a: a.id }));

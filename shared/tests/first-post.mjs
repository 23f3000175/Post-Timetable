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
// guards
assert.equal((await fetch(A + '/api/posts', { method: 'POST', body: '{}' })).status, 403);
assert.equal((await fetch(A + '/api/posts', { method: 'POST', headers: { Origin: 'http://evil.com' }, body: '{}' })).status, 403);
assert.equal((await fetch(A + '/..%2fserver.js')).status, 404);
assert.equal((await fetch(A + '/%2e%2e/data/timetable.json')).status, 404);
ok('outside pages and paths are refused');
// reminder flow without accounts
let r = await api('POST', '/api/posts', { caption: 'hand', media: [], targets: { x: {} }, when: T() + 1500 });
await wait(r.id, 'x', 'remind');
await api('POST', `/api/posts/${r.id}/done/x`);
assert.equal((await post(r.id)).targets.x.status, 'posted');
ok('reminder when not connected');
// connect meta: choose page
let m = await api('POST', '/api/connect/meta', { appId: 'a', appSecret: 'SEKRET', token: 't' });
assert.equal(m.pages.length, 2);
await api('POST', '/api/meta/page', { pageId: 'pg1' });
// inject oauth accounts then restart

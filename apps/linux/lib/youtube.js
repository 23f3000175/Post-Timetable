import fs from 'node:fs/promises';
import { call, explain, base, sleep, POLL, PublishError } from './http.js';
import { db, save, mediaPath } from './store.js';
import { check, untilOnline } from './net.js';
import { textFor } from '../public/rules.js';

export async function token() {
  const a = db.accounts.youtube;
  if (a.accessToken && a.expiresAt > Date.now() + 120000) return a.accessToken;
  const r = await call('youtube', base.googleToken, {
    method: 'POST',
    body: new URLSearchParams({ client_id: a.clientId, client_secret: a.clientSecret, refresh_token: a.refreshToken, grant_type: 'refresh_token' }),
  });
  a.accessToken = r.access_token;
  a.expiresAt = Date.now() + r.expires_in * 1000;
  save();
  return a.accessToken;
}

function resource(post, publishAt) {
  const t = post.targets.youtube;
  const status = { privacyStatus: publishAt ? 'private' : t.privacy || 'public', selfDeclaredMadeForKids: !!t.kids };
  if (publishAt) status.publishAt = new Date(publishAt).toISOString();
  return {
    snippet: {
      title: t.title.trim(),
      description: textFor(post, 'youtube'),
      tags: (t.tags || '').split(',').map(s => s.trim()).filter(Boolean),
      categoryId: t.category || '22',
    },
    status,
  };
}

// publishAt: upload now as private and let YouTube make it public at that time.
export async function publish(post, { publishAt } = {}) {
  const m = db.media[post.media[0]];
  const auth = async () => ({ Authorization: `Bearer ${await token()}` });
  const start = await call('youtube', `${base.google}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status`, {
    method: 'POST',
    headers: { ...(await auth()), 'Content-Type': 'application/json; charset=UTF-8', 'X-Upload-Content-Length': String(m.size), 'X-Upload-Content-Type': m.type },
    body: JSON.stringify(resource(post, publishAt)),
  }, { raw: true });
  if (!start.ok) throw explain('youtube', start.status, await start.json().catch(() => ({})));
  const session = start.headers.get('location');

  const file = await fs.open(mediaPath(m.id));
  let video;
  try {
    const CHUNK = 16 * 1024 * 1024;
    let sent = 0, stumbles = 0;
    while (!video) {
      const buf = Buffer.alloc(Math.min(CHUNK, m.size - sent));
      if (buf.length) await file.read(buf, 0, buf.length, sent);
      const range = buf.length ? `bytes ${sent}-${sent + buf.length - 1}/${m.size}` : `bytes */${m.size}`;
      try {
        const r = await call('youtube', session, { method: 'PUT', headers: { ...(await auth()), 'Content-Range': range }, body: buf, redirect: 'manual' }, { raw: true });
        if (r.status === 308) {
          sent = resumeAt(r); stumbles = 0;
          await r.body?.cancel();
        } else if (r.ok) video = await r.json();
        else if (r.status >= 500) throw new PublishError(`YouTube had a problem (error ${r.status}).`, { retry: true });
        else throw explain('youtube', r.status, await r.json().catch(() => ({})));
      } catch (e) {
        // The upload session remembers its place, so ask it where to carry on from.
        if (e.retry && !(await check())) await untilOnline();
        else if (!e.retry || ++stumbles > 5) throw e.retry ? new PublishError('The upload to YouTube kept dropping. Check YouTube Studio before trying again.') : e;
        await sleep(POLL * stumbles);
        const r = await auth().then(h => call('youtube', session, { method: 'PUT', headers: { ...h, 'Content-Range': `bytes */${m.size}` }, redirect: 'manual' }, { raw: true })).catch(() => null);
        if (r?.status === 308) sent = resumeAt(r);
        else if (r?.ok) video = await r.json();
      }
    }
  } finally {
    await file.close();
  }
  return { remoteId: video.id, url: `https://youtu.be/${video.id}` };
}

const resumeAt = r => {
  const m = /-(\d+)$/.exec(r.headers.get('range') || '');
  return m ? Number(m[1]) + 1 : 0;
};

export async function status(id) {
  const r = await call('youtube', `${base.google}/youtube/v3/videos?part=status&id=${id}`, { headers: { Authorization: `Bearer ${await token()}` } });
  return r.items?.[0]?.status || null;
}

// Change the time or text of a video that YouTube already holds.
export async function update(post, publishAt) {
  await call('youtube', `${base.google}/youtube/v3/videos?part=snippet,status`, {
    method: 'PUT',
    headers: { Authorization: `Bearer ${await token()}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({ id: post.targets.youtube.remoteId, ...resource(post, publishAt) }),
  });
}

// Cancel the release. The video stays on the channel as private.
export async function hold(id) {
  await call('youtube', `${base.google}/youtube/v3/videos?part=status`, {
    method: 'PUT',
    headers: { Authorization: `Bearer ${await token()}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({ id, status: { privacyStatus: 'private' } }),
  });
}

export async function connect(a) {
  const r = await call('youtube', `${base.google}/youtube/v3/channels?part=snippet&mine=true`, { headers: { Authorization: `Bearer ${a.accessToken}` } });
  if (!r.items?.length) throw new PublishError("That Google account doesn't have a YouTube channel.");
  return r.items[0].snippet.title;
}

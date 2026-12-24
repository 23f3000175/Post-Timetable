import fs from 'node:fs/promises';
import { call, base, sleep, POLL, PublishError } from './http.js';
import { db, save, mediaPath } from './store.js';
import { textFor } from '../public/rules.js';

export function clientAuth(a) {
  const headers = { 'Content-Type': 'application/x-www-form-urlencoded' };
  if (a.clientSecret) headers.Authorization = 'Basic ' + Buffer.from(`${encodeURIComponent(a.clientId)}:${encodeURIComponent(a.clientSecret)}`).toString('base64');
  return headers;
}

// X swaps the refresh token each time, so only one refresh may run at once.
let refreshing = null;
export async function token() {
  const a = db.accounts.x;
  if (a.accessToken && a.expiresAt > Date.now() + 120000) return a.accessToken;
  refreshing ??= (async () => {
    const r = await call('x', `${base.x}/2/oauth2/token`, {
      method: 'POST', headers: clientAuth(a),
      body: new URLSearchParams({ grant_type: 'refresh_token', refresh_token: a.refreshToken, client_id: a.clientId }),
    });
    Object.assign(a, { accessToken: r.access_token, refreshToken: r.refresh_token || a.refreshToken, expiresAt: Date.now() + r.expires_in * 1000 });
    save();
  })().finally(() => { refreshing = null; });
  await refreshing;
  return a.accessToken;
}

async function upload(m) {
  const auth = { Authorization: `Bearer ${await token()}` };
  const category = m.kind === 'video' ? 'tweet_video' : m.type === 'image/gif' ? 'tweet_gif' : 'tweet_image';
  const { data } = await call('x', `${base.x}/2/media/upload/initialize`, {
    method: 'POST', headers: { ...auth, 'Content-Type': 'application/json' },
    body: JSON.stringify({ media_type: m.type, total_bytes: m.size, media_category: category }),
  });
  const file = await fs.open(mediaPath(m.id));
  try {
    const CHUNK = 4 * 1024 * 1024;
    for (let i = 0, at = 0; at < m.size; i++, at += CHUNK) {
      const buf = Buffer.alloc(Math.min(CHUNK, m.size - at));
      await file.read(buf, 0, buf.length, at);
      const f = new FormData();
      f.set('segment_index', String(i));
      f.set('media', new Blob([buf]), 'chunk');
      await call('x', `${base.x}/2/media/upload/${data.id}/append`, { method: 'POST', headers: auth, body: f });
    }
  } finally {
    await file.close();
  }
  let info = (await call('x', `${base.x}/2/media/upload/${data.id}/finalize`, { method: 'POST', headers: auth })).data?.processing_info;
  const until = Date.now() + 15 * 60000;
  while (info && info.state !== 'succeeded') {
    if (info.state === 'failed') throw new PublishError(`X couldn't process the file. ${info.error?.message || ''}`.trim());
    if (Date.now() > until) throw new PublishError('X is taking too long to process the video.', { retry: true });
    await sleep(Math.min(POLL, (info.check_after_secs || 5) * 1000));
    info = (await call('x', `${base.x}/2/media/upload?command=STATUS&media_id=${data.id}`, { headers: auth })).data?.processing_info;
  }
  return data.id;
}

export async function publish(post) {
  const ids = [];
  for (const id of post.media) ids.push(await upload(db.media[id]));
  const body = { text: textFor(post, 'x') };
  if (ids.length) body.media = { media_ids: ids };
  const { data } = await call('x', `${base.x}/2/tweets`, {
    method: 'POST', headers: { Authorization: `Bearer ${await token()}`, 'Content-Type': 'application/json' }, body: JSON.stringify(body),
  }, { final: true });
  return { remoteId: data.id, url: `https://x.com/${db.accounts.x.username || 'i/web'}/status/${data.id}` };
}

export async function connect(a) {
  return (await call('x', `${base.x}/2/users/me`, { headers: { Authorization: `Bearer ${a.accessToken}` } })).data.username;
}

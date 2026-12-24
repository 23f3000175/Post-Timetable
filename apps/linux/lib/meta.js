// Facebook Pages and Instagram share one sign-in from Meta.
import fs from 'node:fs';
import { call, base, sleep, POLL, PublishError } from './http.js';
import { db, mediaPath } from './store.js';
import { textFor, hasLink } from '../public/rules.js';

const form = o => new URLSearchParams(Object.entries(o).filter(([, v]) => v !== undefined && v !== ''));
const get = (p, path, params) => call(p, `${base.graph}/${path}?${form(params)}`);

async function blobOf(id) {
  return fs.openAsBlob(mediaPath(id), { type: db.media[id].type });
}

// Upload a photo to the Page without showing it. Facebook posts attach it, and
// Instagram uses its web address, because Instagram can't take photo files directly.
async function hiddenPhoto(p, id) {
  const page = db.accounts.facebook;
  const f = new FormData();
  f.set('access_token', page.token);
  f.set('published', 'false');
  f.set('temporary', 'true');
  f.set('source', await blobOf(id), db.media[id].file);
  return (await call(p, `${base.graph}/${page.pageId}/photos`, { method: 'POST', body: f })).id;
}

// publishAt: give the post to Facebook's own scheduler instead of publishing it now.
export async function publishFacebook(post, { publishAt } = {}) {
  const later = publishAt ? { published: 'false', scheduled_publish_time: String(Math.floor(publishAt / 1000)) } : {};
  const last = { final: true, warn: publishAt && "The connection dropped while Facebook was taking this post. Look at the planner in Meta Business Suite first, and only try again if the post isn't there." };
  const { pageId, token } = db.accounts.facebook;
  const message = textFor(post, 'facebook');
  const items = post.media.map(id => db.media[id]);
  if (items[0]?.kind === 'video') {
    const f = new FormData();
    f.set('access_token', token);
    f.set('description', message);
    for (const [k, v] of Object.entries(later)) f.set(k, v);
    f.set('source', await blobOf(items[0].id), items[0].file);
    const r = await call('facebook', `${base.graphVideo}/${pageId}/videos`, { method: 'POST', body: f }, last);
    return { video: true, remoteId: r.id, url: `https://www.facebook.com/${r.id}` };
  }
  const body = { message, access_token: token, ...later };
  for (const [i, m] of items.entries()) body[`attached_media[${i}]`] = JSON.stringify({ media_fbid: await hiddenPhoto('facebook', m.id) });
  if (!items.length && hasLink(message)) body.link = message.match(/https?:\/\/[^\s]+/)?.[0];
  const r = await call('facebook', `${base.graph}/${pageId}/feed`, { method: 'POST', body: form(body) }, last);
  return { video: false, remoteId: r.id, url: `https://www.facebook.com/${r.id}` };
}

// Posts that Facebook's scheduler is holding.
export async function isLive(t) {
  const field = t.video ? 'published' : 'is_published';
  return !!(await get('facebook', t.remoteId, { fields: field, access_token: db.accounts.facebook.token }))[field];
}
export async function moveScheduled(t, when) {
  await call('facebook', `${base.graph}/${t.remoteId}`, { method: 'POST', body: form({ scheduled_publish_time: String(Math.floor(when / 1000)), access_token: db.accounts.facebook.token }) });
}
export async function unschedule(t) {
  // Never delete something people can already see.
  if (await isLive(t)) throw Object.assign(new PublishError('Facebook has already published this post.'), { live: true });
  await call('facebook', `${base.graph}/${t.remoteId}?${form({ access_token: db.accounts.facebook.token })}`, { method: 'DELETE' });
}

export async function publishInstagram(post) {
  const { igId, token } = db.accounts.instagram;
  const caption = textFor(post, 'instagram');
  const items = post.media.map(id => db.media[id]);
  const make = params => call('instagram', `${base.graph}/${igId}/media`, { method: 'POST', body: form({ ...params, access_token: token }) });

  const container = async (m, extra) => {
    if (m.kind === 'image') {
      const photo = await hiddenPhoto('instagram', m.id);
      const { images } = await get('instagram', photo, { fields: 'images', access_token: token });
      const best = images.reduce((a, b) => (b.width > a.width ? b : a));
      return (await make({ image_url: best.source, ...extra })).id;
    }
    const c = await make({ media_type: extra.is_carousel_item ? 'VIDEO' : 'REELS', upload_type: 'resumable', ...(extra.is_carousel_item ? {} : { share_to_feed: 'true' }), ...extra });
    await call('instagram', c.uri || `${base.rupload}/ig-api-upload/v25.0/${c.id}`, {
      method: 'POST',
      headers: { Authorization: `OAuth ${token}`, offset: '0', file_size: String(m.size) },
      body: await blobOf(m.id),
    });
    return c.id;
  };

  const ready = async id => {
    const until = Date.now() + 15 * 60000;
    while (Date.now() < until) {
      const s = await get('instagram', id, { fields: 'status_code,status', access_token: token });
      if (s.status_code === 'FINISHED') return;
      if (s.status_code === 'ERROR' || s.status_code === 'EXPIRED') throw new PublishError(`Instagram couldn't process the file. ${s.status || ''}`.trim());
      await sleep(POLL);
    }
    throw new PublishError('Instagram is taking too long to process the file.', { retry: true });
  };

  let creation;
  if (items.length === 1) creation = await container(items[0], { caption });
  else {
    const children = [];
    for (const m of items) children.push(await container(m, { is_carousel_item: 'true' }));
    for (const id of children) await ready(id);
    creation = (await make({ media_type: 'CAROUSEL', caption, children: children.join(',') })).id;
  }
  await ready(creation);
  const r = await call('instagram', `${base.graph}/${igId}/media_publish`, { method: 'POST', body: form({ creation_id: creation, access_token: token }) }, { final: true });
  const link = await get('instagram', r.id, { fields: 'permalink', access_token: token }).catch(() => ({}));
  return { remoteId: r.id, url: link.permalink || 'https://www.instagram.com/' };
}

// Swap the short token for a long one, then list the Pages it can post to.
// The app secret is used once here and never saved.
export async function pagesFor({ appId, appSecret, token }) {
  const long = await get('facebook', 'oauth/access_token', { grant_type: 'fb_exchange_token', client_id: appId, client_secret: appSecret, fb_exchange_token: token });
  const r = await get('facebook', 'me/accounts', { fields: 'id,name,access_token,instagram_business_account{id,username}', limit: '100', access_token: long.access_token });
  if (!r.data?.length) throw new PublishError('That token has no Facebook Pages. When you generate it, tick your Page in the Facebook window.');
  return r.data;
}

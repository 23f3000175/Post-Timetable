// What each platform accepts. Used by the editor and checked again by the server.
export const PLATFORMS = {
  youtube: { name: 'YouTube', code: 'YT' },
  instagram: { name: 'Instagram', code: 'IG' },
  x: { name: 'X', code: 'X' },
  facebook: { name: 'Facebook', code: 'FB' },
};
export const ORDER = Object.keys(PLATFORMS);

const URL_RE = /\bhttps?:\/\/[^\s]+|\b(?:[a-z0-9-]+\.)+(?:com|org|net|in|io|co|gg|tv|me|app|dev|ly|be|ai|xyz|info|store|shop)\b(?:\/[^\s]*)?/gi;
export const hasLink = t => (t.match(URL_RE) || []).length > 0;

// X counts links as 23, and emoji and most non-Latin letters as 2.
export function xLength(text) {
  const links = (text.match(URL_RE) || []).length;
  let rest = text.normalize('NFC').replace(URL_RE, '');
  let n = links * 23;
  const seg = typeof Intl.Segmenter === 'function' ? [...new Intl.Segmenter().segment(rest)].map(s => s.segment) : [...rest];
  for (const g of seg) {
    if (/\p{Extended_Pictographic}|\p{Regional_Indicator}/u.test(g) && !/^[\d#*©®]$/.test(g)) { n += 2; continue; }
    for (const ch of g) {
      const c = ch.codePointAt(0);
      n += c <= 4351 || (c >= 8192 && c <= 8205) || (c >= 8208 && c <= 8223) || (c >= 8242 && c <= 8247) ? 1 : 2;
    }
  }
  return n;
}

export const textFor = (post, p) => {
  const t = post.targets[p];
  return (t && typeof t.text === 'string' ? t.text : post.caption) || '';
};

export const LIMITS = { youtube: 5000, instagram: 2200, x: 280, facebook: 63206 };
export const lengthOf = (p, text) => (p === 'x' ? xLength(text) : [...text].length);

export function check(post, media, settings = {}) {
  const out = {};
  const items = post.media.map(id => media[id]).filter(Boolean);
  const videos = items.filter(m => m.kind === 'video');
  const gifs = items.filter(m => m.type === 'image/gif');
  const photos = items.length - videos.length;
  for (const p of ORDER) {
    if (!post.targets[p]) continue;
    const errors = [], notes = [];
    const text = textFor(post, p);
    const limit = p === 'x' && settings.xLong ? 25000 : LIMITS[p];
    if (lengthOf(p, text) > limit) errors.push(`The text is ${(lengthOf(p, text) - limit).toLocaleString()} over the ${limit.toLocaleString()} limit.`);
    if (p === 'youtube') {
      const title = (post.targets.youtube.title || '').trim();
      if (videos.length !== 1 || items.length !== 1) errors.push('YouTube needs exactly one video and nothing else.');
      if (!title) errors.push('Add a video title.');
      if ([...title].length > 100) errors.push('The title can be 100 characters at most.');
      if (/[<>]/.test(title + text)) errors.push("YouTube doesn't allow < or > in the title or description.");
      if ((post.targets.youtube.tags || '').length > 500) errors.push('Tags can be 500 characters in total.');
    }
    if (p === 'instagram') {
      if (!items.length) errors.push('Instagram needs a photo or video.');
      if (items.length > 10) errors.push('Instagram takes 10 photos or videos at most.');
      if (gifs.length) errors.push("Instagram doesn't accept GIFs. Use a video or photo.");
      if ((text.match(/#[\p{L}\p{N}_]+/gu) || []).length > 30) errors.push('Instagram allows 30 hashtags at most.');
      if (items.some(m => m.kind === 'image' && m.w && (m.w / m.h < 0.795 || m.w / m.h > 1.92))) errors.push('One photo is too tall or too wide. Crop it to between 4:5 and 1.91:1.');
      if (items.length === 1 && videos.length === 1) {
        if (videos[0].duration && (videos[0].duration < 3 || videos[0].duration > 900)) errors.push('Reels must be between 3 seconds and 15 minutes.');
      }
    }
    if (p === 'x') {
      if (!text.trim() && !items.length) errors.push('Write something or add a photo or video.');
      if (videos.length + gifs.length > 1 || (videos.length + gifs.length === 1 && items.length > 1)) errors.push('X takes up to 4 photos, or one video, or one GIF.');
      else if (photos > 4) errors.push('X takes 4 photos at most.');
      if (hasLink(text)) notes.push('X charges about $0.20 for a post with a link, and about $0.015 without one.');
    }
    if (p === 'facebook') {
      if (!text.trim() && !items.length) errors.push('Write something or add a photo or video.');
      if (videos.length && items.length > 1) errors.push('Facebook takes several photos, or one video, but not both.');
    }
    out[p] = { errors, notes };
  }
  return out;
}

// Files whose posts have all gone out everywhere, at least this many hours ago.
// Only the app's own copies count: a file with a path is the user's original.
// Anything still used by a draft or by a waiting, late or failed post is left alone.
export function spentMedia(posts, media, hours, now = Date.now()) {
  const last = {};
  for (const p of posts) {
    const all = Object.values(p.targets);
    const done = !p.draft && all.length && all.every(t => t.status === 'posted') ? Math.max(...all.map(t => t.postedAt || p.when)) : Infinity;
    for (const id of p.media) last[id] = Math.max(last[id] ?? 0, done);
  }
  return Object.keys(last).filter(id => media[id] && !media[id].gone && !media[id].path && last[id] + hours * 3600000 <= now);
}

// ---------- who publishes: this app or the platform's own scheduler ----------
// api: the platform lets an app fill its scheduler. The others are filled in by hand.
// days: how far ahead the platform takes posts. Meta changes this now and then, so
// it can be edited in Settings. hard: a limit of the connection itself.
export const NATIVE = {
  youtube: { api: true, soon: 5, days: 730, site: 'YouTube Studio', url: 'https://studio.youtube.com/' },
  instagram: { api: false, soon: 30, days: 30, site: 'Meta Business Suite', url: 'https://business.facebook.com/latest/content_calendar' },
  x: { api: false, soon: 30, days: 540, site: 'X', url: 'https://x.com/compose/post' },
  facebook: { api: true, soon: 30, days: 30, hard: 30, site: 'Meta Business Suite', url: 'https://business.facebook.com/latest/content_calendar' },
};
export const daysFor = (p, settings, on) => Math.min(settings.days?.[p] || NATIVE[p].days, (on && NATIVE[p].hard) || Infinity);
export const pickFor = (p, t, settings, on) => {
  // YouTube's scheduler can only release a video to everyone.
  if (p === 'youtube' && on && (t.privacy || 'public') !== 'public') return 'app';
  return t.via || settings.via?.[p] || (p === 'youtube' && on ? 'platform' : 'app');
};

// app: this app posts it. remind: you post it at the time.
// handover: this app fills the platform's scheduler. handset: you fill it.
export function wayOf(p, t, settings, on) {
  if (t.byHand) return 'remind';
  if (t.beyond !== 'app' && pickFor(p, t, settings, on) === 'platform') return on && NATIVE[p].api ? 'handover' : 'handset';
  return on ? 'app' : 'remind';
}
// Can the platform's scheduler take this time? soon and beyond mean no.
export function timing(p, when, settings, on, now = Date.now()) {
  const lead = when - now;
  if (lead < NATIVE[p].soon * 60000) return 'soon';
  return lead > opensAfter(p, settings, on) ? 'beyond' : 'in';
}
const opensAfter = (p, settings, on) => daysFor(p, settings, on) * 86400000 - 3600000;
export const opensAt = (p, when, settings, on) => when - opensAfter(p, settings, on);

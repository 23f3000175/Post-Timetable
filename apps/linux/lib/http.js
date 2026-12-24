// Small fetch wrapper. Every failure becomes a PublishError that says whether
// trying again is safe, so the scheduler never posts the same thing twice.
export class PublishError extends Error {
  constructor(message, { retry = false, reconnect = false } = {}) {
    super(message);
    this.retry = retry;
    this.reconnect = reconnect;
  }
}

const NAMES = { youtube: 'YouTube', instagram: 'Instagram', x: 'X', facebook: 'Facebook' };

// final: true marks the request that actually makes the post public. If the
// connection drops there, we can't know whether it worked, so we don't retry.
export async function call(platform, url, options = {}, { final = false, raw = false, warn } = {}) {
  const name = NAMES[platform];
  const unsure = warn || `The connection dropped while ${name} was publishing. Look on ${name} first, and only try again if the post isn't there.`;
  let res;
  try {
    res = await fetch(url, options);
  } catch (e) {
    const code = e.cause?.code || '';
    const neverSent = ['ENOTFOUND', 'EAI_AGAIN', 'ECONNREFUSED', 'ENETUNREACH', 'EHOSTUNREACH', 'UND_ERR_CONNECT_TIMEOUT'].includes(code);
    if (final && !neverSent) throw new PublishError(unsure);
    throw new PublishError(`Couldn't reach ${name}. Check the internet connection.`, { retry: true });
  }
  if (raw) return res;
  const text = await res.text().catch(() => '');
  let body = {};
  try { body = text ? JSON.parse(text) : {}; } catch { body = { rawText: text.slice(0, 300) }; }
  if (res.ok && !body.error) return body;
  throw explain(platform, res.status, body, final, unsure);
}

export function explain(platform, status, body, final = false, unsure = '') {
  const name = NAMES[platform];
  const err = body.error;
  if (platform === 'instagram' || platform === 'facebook') {
    const code = err?.code;
    if (code === 190) return new PublishError(`${name} no longer accepts the saved sign-in. Reconnect it in Accounts.`, { reconnect: true });
    if ([4, 17, 32, 613].includes(code)) return new PublishError(`${name} says you've hit its posting limit for now.`, { retry: true });
    if (code === 10 || code === 200) return new PublishError(`${name} refused permission: ${err.message}. Make a new token with every permission ticked, then reconnect.`, { reconnect: true });
    if (final && status >= 500) return new PublishError(unsure);
    const msg = err?.error_user_msg || err?.message || body.debug_info?.message || `error ${status}`;
    return new PublishError(`${name} said: ${msg}`, { retry: !!err?.is_transient || status >= 500 });
  }
  if (platform === 'youtube') {
    if (err === 'invalid_grant') return new PublishError('The Google sign-in has expired. Reconnect YouTube in Accounts. If this happens every week, your Google project is still in "Testing".', { reconnect: true });
    const reason = err?.errors?.[0]?.reason;
    if (reason === 'quotaExceeded' || reason === 'uploadLimitExceeded') return new PublishError("YouTube's daily upload limit is used up. Move this post to tomorrow.");
    const msg = err?.message || body.error_description || `error ${status}`;
    return new PublishError(`YouTube said: ${String(msg).replace(/<[^>]+>/g, '')}`, { retry: status >= 500 || status === 429, reconnect: status === 401 });
  }
  if (status === 402) return new PublishError('Your X developer account is out of credits. Add credits at console.x.com, then try again.');
  if (status === 401 || err === 'invalid_request' || err === 'invalid_grant') return new PublishError('X no longer accepts the saved sign-in. Reconnect it in Accounts.', { reconnect: true });
  if (final && status >= 500) return new PublishError(unsure);
  const msg = body.detail || body.errors?.[0]?.message || body.title || body.error_description || `error ${status}`;
  return new PublishError(`X said: ${msg}`, { retry: status >= 500 || status === 429 });
}

export const sleep = ms => new Promise(r => setTimeout(r, ms));

export const base = {
  google: process.env.GOOGLE_BASE || 'https://www.googleapis.com',
  googleToken: process.env.GOOGLE_TOKEN_URL || 'https://oauth2.googleapis.com/token',
  googleAuth: 'https://accounts.google.com/o/oauth2/v2/auth',
  graph: (process.env.GRAPH_BASE || 'https://graph.facebook.com') + '/v25.0',
  graphVideo: (process.env.GRAPH_BASE || 'https://graph-video.facebook.com') + '/v25.0',
  rupload: process.env.GRAPH_BASE || 'https://rupload.facebook.com',
  x: process.env.X_BASE || 'https://api.x.com',
  xAuth: 'https://x.com/i/oauth2/authorize',
};
export const POLL = Number(process.env.POLL_MS || 5000);

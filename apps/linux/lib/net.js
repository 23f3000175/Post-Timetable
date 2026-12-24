// Is this computer online? Only asked when a post needs sending.
import { poke } from './store.js';

const FRESH = 30000 * Number(process.env.RETRY_SCALE || 1);
const RECHECK = 10000 * Number(process.env.RETRY_SCALE || 1);
let last = null, at = 0, checking = null;

async function probe() {
  const get = (url, ok) => fetch(url, { signal: AbortSignal.timeout(6000), redirect: 'manual', cache: 'no-store' })
    .then(r => { r.body?.cancel(); if (!ok(r)) throw new Error('no'); return true; });
  // Hotel and train Wi-Fi sign-in pages answer too, so look for the exact reply.
  const tests = process.env.NET_URL ? [get(process.env.NET_URL, r => r.ok)] : [
    get('https://www.gstatic.com/generate_204', r => r.status === 204),
    get('https://graph.facebook.com/', () => true),
    get('https://api.x.com/', () => true),
  ];
  return Promise.any(tests).catch(() => false);
}

export function check() {
  checking ??= probe().then(ok => {
    const changed = last !== ok;
    last = ok; at = Date.now(); checking = null;
    if (changed) poke();
    return ok;
  });
  return checking;
}

export const isOffline = () => last === false;

// true or false when known, null while finding out. onAnswer runs once it is known.
export function online(onAnswer) {
  if (last !== null && Date.now() - at < (last ? FRESH : RECHECK)) return last;
  if (!checking) check().then(onAnswer);
  return last === false ? false : null;
}

export async function untilOnline() {
  while (!(await check())) await new Promise(r => setTimeout(r, RECHECK));
}

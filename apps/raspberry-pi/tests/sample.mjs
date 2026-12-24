// Writes a timetable to look at: sample.mjs FOLDER [late]
import fs from 'node:fs';
import path from 'node:path';
const [dir, late] = process.argv.slice(2);
const H = 3600e3, now = Date.now();
const at = (day, h, m = 0) => { const d = new Date(); d.setDate(d.getDate() + day); d.setHours(h, m, 0, 0); return +d; };
const posts = [];
const add = (caption, when, targets, more = {}) => posts.push({ id: String(posts.length + 1).padStart(16, '0'), createdAt: now, caption, media: [], when, draft: false, targets: Object.fromEntries(Object.entries(targets).map(([p, t]) => [p, typeof t === 'string' ? { status: t } : t])), ...more });
const pic = 'a'.repeat(16);
const wait = { x: 'waiting', facebook: 'waiting' };
add('Good morning! New story at noon', now + 5.2 * H, wait);
add('Which ending did you get? Tell us below', at(1, 9, 30), { facebook: 'waiting' });
add('Riftbreak devlog: how the final boss reads your dodge pattern', at(1, 18, 15), wait, { media: [pic] });
add('Poll: sword or bow for the first run?', at(1, 21), { x: 'waiting' });
add('Behind the scenes: drawing the rift', at(2, 17, 15), { facebook: 'waiting' });
add('New level is out', at(2, 12), { x: 'waiting' });
add('Year in review: every monster we cut', at(7, 20), wait);
for (let i = 0; i < 5; i++) add(`Countdown to launch, day ${5 - i}`, at(4, 9) + i * 40 * 60e3, { x: 'waiting' });
add('Patch 1.2 is live. Faster loading, fairer spikes', now - 60e3, { x: 'remind' });
add('Happy holidays from the team', now - 120e3, { facebook: { status: 'posted', postedAt: now - 100e3, url: 'https://www.facebook.com/' } });
add('Idea: speedrun tips thread', null, { x: 'waiting' }, { draft: true });
if (late) {
  add('The clockmaker who sold an hour', now - 3 * H, { facebook: 'waiting', instagram: 'waiting' }, { media: [pic] });
  add('Which path would you take?', now - 2 * H, { facebook: 'waiting' });
  add('Summer event', at(45, 9), { x: { status: 'waiting', via: 'platform' }, instagram: { status: 'waiting', via: 'platform', beyond: 'platform' } }, { media: [pic] });
}
fs.mkdirSync(path.join(dir, 'media'), { recursive: true });
fs.copyFileSync(new URL('../../macos/Resources/icon.png', import.meta.url), path.join(dir, 'media', pic + '.thumb.jpg'));
fs.copyFileSync(new URL('../../macos/Resources/icon.png', import.meta.url), path.join(dir, 'media', pic + '.jpg'));
const media = { [pic]: { id: pic, file: pic + '.jpg', name: 'rift.jpg', type: 'image/jpeg', kind: 'image', size: 450000, w: 1080, h: 1350, addedAt: now, thumb: true } };
fs.writeFileSync(path.join(dir, 'timetable.json'), JSON.stringify({ posts, media, settings: late ? { whenOffline: 'ask', theme: 'night' } : {} }));

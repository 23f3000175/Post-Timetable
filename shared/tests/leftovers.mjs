import fs from 'node:fs';
const f = 'data/timetable.json',
    d = JSON.parse(fs.readFileSync(f)),
    { a } = JSON.parse(fs.readFileSync('ids.json'));
const base = d.posts.find(p => p.id === a);
const mk = (id, when, status) => ({ ...structuredClone(base), id, when, caption: id, targets: { x: { ...base.targets.x, status } } });
d.posts.push(mk('0000000000000001', Date.now() - 5 * 3600e3, 'waiting'), mk('0000000000000002', Date.now() - 1000, 'sending'));
fs.writeFileSync(f, JSON.stringify(d));

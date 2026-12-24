// What the engine did with posts that were due, late or half sent while it was off.
import fs from 'node:fs';
import assert from 'node:assert';
const d = JSON.parse(fs.readFileSync('data/timetable.json'));
const status = c => d.posts.find(p => p.caption === c)?.targets.x.status;
assert.equal(status('late-short'), 'posted');
assert.equal(status('0000000000000001'), 'missed');
assert.equal(status('0000000000000002'), 'failed');

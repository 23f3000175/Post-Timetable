import fs from 'node:fs';
const f = 'data/timetable.json',
    d = JSON.parse(fs.readFileSync(f));
if (JSON.stringify(d).includes('SEKRET')) throw 'secret saved';
if (d.vault) d.accounts = JSON.parse(d.vault);
delete d.vault;
d.accounts ??= {};
d.accounts.youtube = { label: 'Story House', clientId: 'c', clientSecret: 's', refreshToken: 'r', connectedAt: 1 };
d.accounts.x = { label: '@storyhouse', username: 'storyhouse', clientId: 'c', clientSecret: 's', refreshToken: 'r', expiresAt: 0, connectedAt: 1 };
fs.writeFileSync(f, JSON.stringify(d));
console.log('mode', (fs.statSync(f).mode & 0o777).toString(8));

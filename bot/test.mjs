// node bot/items.mjs && node bot/test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { generateKeyPairSync, sign } from 'node:crypto';
import { announcement } from './annonce.mjs';
import { answer, POST, search } from './api/interactions.js';

const { publicKey, privateKey } = generateKeyPairSync('ed25519');
process.env.DISCORD_PUBLIC_KEY = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32).toString('hex');
const call = (body, spoil = '') => {
  const text = JSON.stringify(body), at = String(Date.now());
  return POST(new Request('http://x/', { method: 'POST', body: text + spoil, headers: { 'x-signature-timestamp': at, 'x-signature-ed25519': sign(null, Buffer.from(at + text), privateKey).toString('hex') } }));
};
assert.deepEqual(await (await call({ type: 1 })).json(), { type: 1 });
assert.equal((await call({ type: 1 }, ' ')).status, 401);
assert.equal((await POST(new Request('http://x/', { method: 'POST', body: '{}' }))).status, 401);

const command = (name, value, locale = 'fr') => answer({ type: 2, locale, data: { name, options: value === undefined ? [] : [{ value }] } });
assert.equal(search('draco', 1)[0][0][0], 'Draco');
assert.match((await command('item', 'draco')).data.content, /^\*\*Draco\*\*\nRoues · Exotique/);
assert.match((await command('item', 'draco', 'de')).data.content, /Wheels/);
const nothing = (await command('item', '@everyone zzz')).data;
assert.ok(!nothing.content.includes('@') && nothing.allowed_mentions.parse.length === 0);
assert.match((await command('item', '#99999999')).data.content, /Aucun/);
const { choices } = (await answer({ type: 4, locale: 'fr', data: { name: 'item', options: [{ value: '' }] } })).data;
assert.ok(choices.length === 25 && choices.every((c) => c.name.length <= 100));
assert.match((await command('item', choices[3].value)).data.content, /^\*\*/);
for (const name of ['bug', 'help', 'download']) assert.ok((await command(name)).data.content.length > 20);

const news = '## 1.2.0\n- du neuf à 5 $&\n\n## 1.1.0\n- du vieux\n';
assert.match(announcement('1.2.0', news).content, /^# Wrap 1\.2\.0 [^]*\n- du neuf à 5 \$&\n/);
assert.ok(!announcement('1.2.0', news).content.includes('du vieux'));
assert.match(announcement('1.3.0', news).content, /corrections/); // no text written for it
const latest = announcement(readFileSync(new URL('nouveautes.md', import.meta.url), 'utf8').match(/^## (\S+)/m)[1]);
assert.ok(!/\{\w+\}/.test(latest.content) && latest.content.length <= 2000, 'Discord refuses more than 2000 characters');
console.log('OK: the bot answers, and only to Discord.');

// Announces a version in #annonces: annonce.md filled with that version's part
// of nouveautes.md. Run by .github/workflows/annonce.yml.
// To see the message without sending it: node bot/annonce.mjs 0.6.2
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8');

export function announcement(version, news = read('nouveautes.md')) {
  const part = news.split(/^## /m).find((p) => p.split('\n')[0].trim() === version);
  const text = part?.slice(part.indexOf('\n')).trim() || 'Des corrections et des améliorations.';
  return {
    username: 'Wrap',
    avatar_url: 'https://cdn.discordapp.com/app-icons/1584909775911522377/83e2eed902aa4474febfcc0c3d04f4ef.png',
    content: read('annonce.md').replaceAll('{version}', () => version).replace('{nouveautes}', () => text).trim(),
    embeds: [{ image: { url: 'https://raw.githubusercontent.com/dxwyy/wrap/main/docs/screenshots/banner.png' } }],
    allowed_mentions: { parse: [] },
  };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const version = process.argv[2]?.replace(/^v/, '');
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('Usage: node annonce.mjs <version>');
  const message = announcement(version), to = process.env.DISCORD_WEBHOOK?.trim();
  if (!to) {
    console.log(message.content);
  } else {
    // The address is a secret: it must not show in an error either.
    if (!to.startsWith('https://discord.com/api/webhooks/')) throw new Error('DISCORD_WEBHOOK is not a Discord webhook');
    const res = await fetch(`${to}?wait=true`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(message) });
    if (!res.ok) throw new Error(`Discord refused the message (${res.status}): ${await res.text()}`);
    console.log(`Announced ${version}.`);
  }
}

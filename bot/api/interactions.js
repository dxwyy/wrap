// Wrap — GPL-3.0-only.
// The Discord bot of Wrap: Discord calls this address when someone uses a
// command. It answers and stops: no server to keep running, no bot token here.
import { createPublicKey, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';

const RELEASES = 'https://github.com/dxwyy/wrap/releases/latest';
// Written by items.mjs: [name, category, rarity, painted versions exist, car].
const ITEMS = JSON.parse(readFileSync(new URL('../items.json', import.meta.url)));

const TEXT = {
  fr: {
    download: (v) => `**Wrap${v ? ` ${v}` : ''}** pour Windows 10 et 11 : ${RELEASES}\nPrends le fichier \`setup\` : il se met à jour tout seul. Ne télécharge jamais Wrap ailleurs.`,
    bug: 'Dans Wrap, va dans **Paramètres → Signaler…** : le rapport est copié et le salon des bugs s’ouvre. Crée un post, colle le rapport avec Ctrl+V et explique ce qui s’est passé. Un post par bug, avec une capture si tu peux.',
    help: '`/telecharger` : la dernière version de Wrap\n`/item` : chercher un item\n`/bug` : signaler un problème',
    none: (n) => `Aucun item ne correspond à « ${n} ».`,
    painted: 'Versions peintes : oui', plain: 'Versions peintes : non', car: 'Voiture',
    cats: { body: 'Voiture', wheels: 'Roues', boost: 'Boost', goal_explosion: 'Goal explosion', trail: 'Trail', antenna: 'Antenne', topper: 'Topper', decal: 'Décal', banner: 'Bannière', avatar_border: 'Bordure' },
    rarities: { Common: 'Commun', Uncommon: 'Peu commun', VeryRare: 'Très rare', Exotic: 'Exotique', BlackMarket: 'Black Market', Limited: 'Limité' },
  },
  en: {
    download: (v) => `**Wrap${v ? ` ${v}` : ''}** for Windows 10 and 11: ${RELEASES}\nTake the \`setup\` file: it updates itself. Never download Wrap from anywhere else.`,
    bug: 'In Wrap, go to **Settings → Report…**: the report is copied and the bug channel opens. Create a post, paste the report with Ctrl+V and explain what happened. One post per bug, with a screenshot if you can.',
    help: '`/download`: the latest version of Wrap\n`/item`: search an item\n`/bug`: report a problem',
    none: (n) => `No item matches “${n}”.`,
    painted: 'Painted versions: yes', plain: 'Painted versions: no', car: 'Car',
    cats: { body: 'Car', wheels: 'Wheels', boost: 'Boost', goal_explosion: 'Goal explosion', trail: 'Trail', antenna: 'Antenna', topper: 'Topper', decal: 'Decal', banner: 'Banner', avatar_border: 'Border' },
    rarities: { VeryRare: 'Very Rare', BlackMarket: 'Black Market' },
  },
};

const norm = (s) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

/** Items whose name holds every word, the closest names first. */
export function search(query, count) {
  const words = norm(query).split(/\s+/).filter(Boolean);
  return ITEMS.map((item, i) => [item, i, norm(item[0])])
    .filter(([item, , name]) => words.every((w) => name.includes(w) || norm(item[4] || '').includes(w)))
    .sort((a, b) => a[2].length - b[2].length || a[2].localeCompare(b[2]))
    .slice(0, count);
}

async function latest() {
  try {
    const res = await fetch(`${RELEASES}/download/latest.json`, { signal: AbortSignal.timeout(1500) });
    return (await res.json()).version;
  } catch { return ''; } // the link works without it
}

// Names come from the item list, or were typed by someone: never let them ping.
// Flags: 4 hides link previews, 64 shows the answer to its asker only.
const say = (content, onlyMe) => ({ type: 4, data: { content: content.slice(0, 2000), allowed_mentions: { parse: [] }, flags: 4 | (onlyMe ? 64 : 0) } });

export async function answer(call) {
  const t = TEXT[call.locale === 'fr' ? 'fr' : 'en'];
  if (call.type === 1) return { type: 1 }; // Discord checks the address
  const typed = String(call.data?.options?.[0]?.value ?? '').slice(0, 100);
  const label = ([name, cat, , , car]) => `${name} (${t.cats[cat] || cat}${car ? `, ${car}` : ''})`.slice(0, 100);
  if (call.type === 4) { // suggestions while typing
    return { type: 8, data: { choices: search(typed, 25).map(([item, i]) => ({ name: label(item), value: `#${i}` })) } };
  }
  switch (call.data?.name) {
    case 'download': return say(t.download(await latest()));
    case 'bug': return say(t.bug, true);
    case 'help': return say(t.help, true);
    case 'item': {
      const item = /^#\d+$/.test(typed) ? ITEMS[typed.slice(1)] : search(typed, 1)[0]?.[0];
      if (!item) return say(t.none(typed.replace(/[`*_~|<>@]/g, '')), true);
      const [name, cat, rarity, painted, car] = item;
      return say([`**${name}**`, [t.cats[cat] || cat, t.rarities[rarity] || rarity].filter(Boolean).join(' · '), car && `${t.car} : ${car}`, painted ? t.painted : t.plain].filter(Boolean).join('\n'));
    }
    default: return say(t.help, true);
  }
}

/** Only Discord may call: every request is signed with the application's key. */
export function signed(body, signature, timestamp, key = process.env.DISCORD_PUBLIC_KEY) {
  try {
    const publicKey = createPublicKey({ key: Buffer.from(`302a300506032b6570032100${key}`, 'hex'), format: 'der', type: 'spki' });
    return verify(null, Buffer.from(timestamp + body), publicKey, Buffer.from(signature, 'hex'));
  } catch { return false; }
}

export async function POST(request) {
  const body = await request.text();
  if (!signed(body, request.headers.get('x-signature-ed25519'), request.headers.get('x-signature-timestamp'))) return new Response('bad signature', { status: 401 });
  return Response.json(await answer(JSON.parse(body)));
}

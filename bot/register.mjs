// Tells Discord the bot's commands. To run again only when commands.json
// changes: node bot/register.mjs <application id>
// The bot token is asked for, never shown nor stored.
import { readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';

const id = process.argv[2];
if (!/^\d{17,20}$/.test(id)) throw new Error('Usage: node register.mjs <application id>');
process.stdout.write('Colle le token du bot, puis Entrée (rien ne s’affiche) : ');
const input = createInterface({ input: process.stdin, output: null, terminal: true });
const token = await new Promise((done) => input.question('', done));
input.close();
// A bot token starts with the application id, in base64: tells a wrong paste
// from a refused token, without showing it.
const clean = token.replace(/\x1b\[20[01]~|\s/g, '');
const parts = clean.split('.');
const wrong = !clean ? 'Rien n’a été collé.'
  : clean === id ? 'C’est l’identifiant de l’application, pas le token.'
  : /^[0-9a-f]{64}$/.test(clean) ? 'C’est la clé publique, pas le token.'
  : parts.length !== 3 ? `Ce n’est pas un token de bot (${clean.length} caractères, sans les deux points attendus). Le « secret client » de la page OAuth2 ne marche pas : prends le token de la page Bot.`
  : Buffer.from(parts[0], 'base64').toString() !== id ? 'C’est le token d’un autre bot, pas de celui-ci.' : '';
if (wrong) { console.log(`\n${wrong}`); process.exit(1); }
const res = await fetch(`https://discord.com/api/v10/applications/${id}/commands`, {
  method: 'PUT',
  headers: { authorization: `Bot ${clean}`, 'content-type': 'application/json' },
  body: readFileSync(new URL('commands.json', import.meta.url)),
});
console.log(res.ok ? `\nOK : ${(await res.json()).length} commandes enregistrées.` : res.status === 401 ? '\nCe token n’est plus valable : réinitialise-le sur la page Bot et colle le nouveau.' : `\nRefusé (${res.status}) : ${await res.text()}`);

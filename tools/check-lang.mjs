// Every text of the page, and every message of the engine, must exist in all
// the languages of ui/lang.js. Run from the repository root: node tools/check-lang.mjs
import { readFileSync, readdirSync } from 'node:fs';

const app = readFileSync('ui/app.js', 'utf8');
const used = new Set();

// t`…`, with its values replaced by {0}, {1}… (they can hold templates too).
function template(at) {
  let key = '', n = 0;
  for (let i = at; ; i++) {
    if (app[i] === '`') return key;
    if (!app.startsWith('${', i)) { key += app[i]; continue; }
    key += `{${n++}}`;
    for (let depth = 1, i0 = i += 2; depth; i++) {
      if (i - i0 > 400) throw new Error(`unclosed value near ${app.slice(i0, i0 + 60)}`);
      if (app[i] === '{') depth++;
      if (app[i] === '}' && !--depth) break;
    }
  }
}
for (const m of app.matchAll(/(?<![\w$])t`/g)) used.add(template(m.index + 2));
for (const m of app.matchAll(/(?<![\w$])t\('([^']+)'\)/g)) used.add(m[1]);
for (const m of app.matchAll(/plural\([^']+, '([^']+)', '([^']+)'\)/g)) used.add(m[1]).add(m[2]);
for (const m of readFileSync('ui/index.html', 'utf8').matchAll(/<span>([^<]+)<\/span>|class="hint">([^<]+)<|aria-label="([^"]+)"/g)) used.add(m[1] || m[2] || m[3]);
for (const m of app.match(/const PAINT_FR = {[^}]+}/)[0].matchAll(/(?:'([^']+)'|(\w+)): '/g)) used.add(m[1] || m[2]);
['Dossier choisi'].forEach((k) => used.add(k));

if (process.argv.includes('--list')) { console.log([...used].join('\n')); process.exit(); }

globalThis.window = { prefs: { get: () => window.lang } };
globalThis.document = { documentElement: {} };
const { LANGS, TEXTS, ERRORS } = await import('../ui/lang.js');
const others = Object.keys(LANGS).filter((l) => l !== 'fr');
const bad = [];
const holes = (s) => [...s.matchAll(/\{\d\}|<\/?\w+>/g)].map(String).sort().join();
for (const k of used) if (!TEXTS[k]) bad.push(`not translated: ${k}`);
for (const k in TEXTS) if (!used.has(k)) bad.push(`no longer used: ${k}`);
for (const [k, all] of Object.entries({ ...TEXTS, ...ERRORS })) {
  if (all.length !== others.length) bad.push(`${all.length} languages out of ${others.length}: ${k}`);
  for (const text of all) if (!text || holes(text) !== holes(k)) bad.push(`wrong {n} or tags: ${text} <- ${k}`);
}

// Engine messages, as they reach the page. The ones written in English are
// about damaged files, and stay as they are.
const INTERNAL = /^(\{package\}: |items\.json|no backup for|\{name\}: restored|\{name\} is too)/;
window.lang = 'en';
const { tError } = await import('../ui/lang.js?en');
const sources = ['src-tauri/src/main.rs', ...readdirSync('crates/wrap-core/src').filter((f) => f.endsWith('.rs')).map((f) => `crates/wrap-core/src/${f}`)];
let messages = 0;
for (const file of sources) {
  const code = readFileSync(file, 'utf8').split('#[cfg(test)]\nmod')[0];
  for (const m of code.matchAll(/(?:Error::msg\((?:format!\()?|ok_or\(|Err\((?:format!\()?|write!\(f, |f\.write_str\()"((?:[^"\\]|\\.)*)"/g)) {
    if (INTERNAL.test(m[1])) continue;
    messages++;
    const said = m[1].replace(/\{[^}]*\}/g, 'X7');
    if (tError(said) === said) bad.push(`engine message not translated (${file}): ${m[1]}`);
  }
}

if (bad.length) { console.log(bad.join('\n')); process.exit(1); }
console.log(`OK: ${used.size} texts and ${messages} engine messages in ${others.length + 1} languages.`);

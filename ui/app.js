import { api, isMock } from './api.js';
import { icons } from './icons.js';
import { lang, LANGS, t, tError } from './lang.js';
import { viewer } from './model.js';
import { calm, countTo, glide, movePill, reveal, wave } from './motion.js';

const { prefs } = window; // prefs.js, loaded in <head>

// ------------------------------------------------------------- constants --
const CATEGORIES = [
  { id: 'all', label: t('Tout') },
  { id: 'body', label: t('Voitures') },
  { id: 'wheels', label: t('Roues') },
  { id: 'boost', label: t('Boosts') },
  { id: 'goal_explosion', label: t('Goal explosions') },
  { id: 'trail', label: t('Trails') },
  { id: 'antenna', label: t('Antennes') },
  { id: 'topper', label: t('Toppers') },
  { id: 'decal', label: t('Décals') },
  { id: 'banner', label: t('Bannières') },
  { id: 'avatar_border', label: t('Bordures') },
];
const CAT = Object.fromEntries(CATEGORIES.map((c) => [c.id, c]));
CAT.ball = { id: 'ball', label: t('Ballon') };
CAT.title = { id: 'title', label: t('Titre') };
CAT.gauge = { id: 'gauge', label: t('Jauge') };

// Light tints so the rarity label stays readable on the dark tiles.
const RARITY = {
  Common: { label: t('Commun'), color: '#c6cad8' },
  Uncommon: { label: t('Peu commun'), color: '#8ee6a8' },
  Rare: { label: t('Rare'), color: '#8db4ff' },
  VeryRare: { label: t('Très rare'), color: '#b9a2ff' },
  Import: { label: 'Import', color: '#ff8f8f' },
  Exotic: { label: t('Exotique'), color: '#f8d65a' },
  BlackMarket: { label: 'Black Market', color: '#f58ac9' },
  Limited: { label: t('Limité'), color: '#ffa766' },
  Legacy: { label: 'Legacy', color: '#4fe0c8' },
  Premium: { label: 'Premium', color: '#5ee0a0' },
};
const rarity = (q) => RARITY[q] || { label: q || '—', color: '#9ca3af' };


// ----------------------------------------------------------------- state --
const state = {
  items: [],
  byId: new Map(),
  counts: {},
  status: null,
  presets: [],
  view: 'catalog',
  category: 'all',
  query: '',
  rarity: null,
  colour: '', // '' = every version, 'none' = unpainted, else a paint name
  sameCar: prefs.get('sameCar'),
  owned: null,
  target: null,
  paint: null,
  paints: [],
  active: 'owned',
  results: [],
  favOnly: false,
  ball: null, // { mesh, picture } read from the game
  ballPick: null, // picture chosen, not applied yet
  car: null, // { id, mesh } of the last car shown
  decalPick: null, // same as ballPick, for a decal
};

// --------------------------------------------------------------- helpers --
const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
// The ball, the gauge and the title are not items of the game: Wrap names them.
const itemName = (it) => (it.ID < 0 ? t(it.Product) : it.Product);
const ico = (name) => `<span class="nav-icon" data-icon="${name}">${icons[name] || ''}</span>`;
const norm = (s) => String(s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
const plural = (n, one, many) => `${n.toLocaleString(lang)} ${t(n === 1 || (n === 0 && lang === 'fr') ? one : many)}`;

function hydrateIcons(root = document) {
  root.querySelectorAll('[data-icon]').forEach((el) => {
    if (!el.firstChild) el.innerHTML = icons[el.dataset.icon] || '';
  });
}

// CSP forbids inline style attributes, so custom properties are set here.
function applyVars(root) {
  root.querySelectorAll('[data-rc]').forEach((el) => el.style.setProperty('--rc', el.dataset.rc));
  root.querySelectorAll('[data-bg]').forEach((el) => { el.style.background = el.dataset.bg; });
}

// ------------------------------------------------------------ pictures --
// Pictures come from the player's own install, through the backend. Cards
// ask for them as they appear; a missing one keeps the category icon.
const thumbs = new Map(); // id -> data URL | null
const thumbQueue = new Set();
let thumbTimer;

function thumbInner(item) {
  const url = thumbs.get(item.ID);
  return url ? `<img src="${url}" alt="" draggable="false">` : ico(item.Category);
}

function wantThumbs(ids) {
  for (const id of ids) if (!thumbs.has(id)) thumbQueue.add(id);
  clearTimeout(thumbTimer);
  thumbTimer = setTimeout(flushThumbs, 40);
}

async function flushThumbs() {
  // Cards already scrolled away can wait until they come back.
  for (const id of thumbQueue) if (!$(`[data-thumb="${id}"]`)) thumbQueue.delete(id);
  const ids = [...thumbQueue].slice(0, 48);
  if (!ids.length) return;
  ids.forEach((id) => { thumbQueue.delete(id); thumbs.set(id, null); });
  let got = {};
  try { got = await api.getThumbnails(ids); } catch { /* keep icons */ }
  for (const [id, url] of Object.entries(got || {})) {
    if (!url) continue;
    thumbs.set(Number(id), url);
    document.querySelectorAll(`[data-thumb="${id}"]`).forEach((el) => {
      el.innerHTML = `<img src="${url}" alt="" draggable="false">`;
      el.classList.add('has-img');
    });
  }
  if (thumbQueue.size) flushThumbs();
}

function thumbMini(item) {
  const r = rarity(item.Quality);
  const has = thumbs.get(item.ID) ? 'has-img' : '';
  return `<span class="thumb-mini card-thumb-mini ${has}" data-rc="${r.color}" data-thumb="${item.ID}">${thumbInner(item)}</span>`;
}

function relTime(ts) {
  const s = Math.round((Date.now() - ts) / 1000);
  if (s < 60) return t('à l’instant');
  const m = Math.round(s / 60); if (m < 60) return t`il y a ${m} min`;
  const h = Math.round(m / 60); if (h < 24) return t`il y a ${h} h`;
  return t`il y a ${Math.round(h / 24)} j`;
}

// ------------------------------------------------------------ fuzzy find --
// Every word of the query must match, as a substring (best) or as an
// in-order subsequence (typos, abbreviations). Word starts score higher.
function fuzzyScore(tokens, key) {
  let score = 0;
  for (const t of tokens) {
    const at = key.indexOf(t);
    if (at >= 0) {
      score += 100 - Math.min(at, 40) + (at === 0 || key[at - 1] === ' ' ? 40 : 0) + t.length * 2;
      continue;
    }
    let ki = 0, gaps = 0, first = -1;
    for (const ch of t) {
      const found = key.indexOf(ch, ki);
      if (found < 0) return -1;
      if (first < 0) first = found;
      gaps += found - ki;
      ki = found + 1;
    }
    if (gaps > t.length * 3) return -1;
    score += 40 - gaps - Math.min(first, 20) / 2;
  }
  return score;
}

// Painted versions are listed as items of their own when choosing what to
// see: a result is an item, plus a paint for its painted versions.
const PAINT_FR = {
  Crimson: 'Rouge', Lime: 'Vert citron', Black: 'Noir', 'Sky Blue': 'Bleu ciel', Cobalt: 'Cobalt', 'Burnt Sienna': 'Terre de Sienne',
  'Forest Green': 'Vert forêt', Purple: 'Violet', Pink: 'Rose', Orange: 'Orange', Grey: 'Gris', 'Titanium White': 'Blanc titane', Saffron: 'Safran',
};
const PAINT_ALIASES = {
  Crimson: ['crimson', 'rouge', 'red'], Lime: ['lime', 'citron'], Black: ['black', 'noir', 'noire'], 'Sky Blue': ['skyblue', 'ciel'],
  Cobalt: ['cobalt'], 'Burnt Sienna': ['sienna', 'sienne', 'marron'], 'Forest Green': ['forest', 'foret'], Purple: ['purple', 'violet', 'violette'],
  Pink: ['pink', 'rose'], Orange: ['orange'], Grey: ['grey', 'gris', 'grise'], 'Titanium White': ['titanium', 'titane', 'blanc', 'blanche', 'white', 'tw'],
  Saffron: ['saffron', 'safran', 'jaune'],
};
const paintName = (p) => (lang === 'fr' && PAINT_FR[p.name]) || t(p.name);
// The colour words of the language in use find painted versions too.
for (const name in PAINT_ALIASES) PAINT_ALIASES[name].push(...norm(paintName({ name })).split(' ').filter((w) => w.length > 2));

function versionsOf(list, wanted) {
  const out = [];
  for (const it of list) {
    if (!wanted && state.colour !== 'none' && state.colour) { /* one colour only */ } else if (!wanted) out.push({ it, paint: null });
    if (!it.Paintable || state.colour === 'none') continue;
    if (!wanted && !state.colour && !prefs.get('painted') && it.Category !== 'body') continue; // a car's paints are its only choices
    for (const p of state.paints) {
      if (wanted ? wanted.includes(p.name) : !state.colour || state.colour === p.name) out.push({ it, paint: p });
    }
  }
  return out;
}

function computeResults() {
  const picking = state.active === 'target' && state.owned;
  const all = norm(state.query).split(/\s+/).filter(Boolean);
  // "draco noir": colour words choose the painted version. When they also
  // belong to an item's name, the plain search below still finds it.
  const colours = picking ? Object.keys(PAINT_ALIASES).filter((n) => all.some((t) => PAINT_ALIASES[n].includes(t))) : [];
  const isColour = (t) => colours.some((n) => PAINT_ALIASES[n].includes(t));
  const tokens = all;
  let list = state.items;
  if (state.category !== 'all') list = list.filter((i) => i.Category === state.category);
  if (state.rarity) list = list.filter((i) => i.Quality === state.rarity);
  if (state.favOnly) { const favs = new Set(prefs.get('favourites')); list = list.filter((i) => favs.has(i.ID)); }
  if (state.active === 'target' && state.owned && state.owned.Category === 'decal' && state.sameCar && state.owned.CompatibleBodyId != null) {
    list = list.filter((i) => i.CompatibleBodyId === state.owned.CompatibleBodyId);
  }
  // Cars are painted, never replaced: only the car's own versions.
  if (picking && state.owned.Category === 'body') list = [state.owned];
  const search = (words) => {
    if (!words.length) return list;
    const scored = [];
    for (const it of list) {
      const s = fuzzyScore(words, it._key);
      if (s >= 0) scored.push([s, it]);
    }
    scored.sort((a, b) => b[0] - a[0] || a[1].Product.localeCompare(b[1].Product));
    return scored.map((x) => x[1]);
  };
  if (!picking) state.results = search(tokens).map((it) => ({ it, paint: null }));
  else if (colours.length) state.results = [...versionsOf(search(tokens.filter((t) => !isColour(t))), colours), ...versionsOf(search(tokens))];
  else state.results = versionsOf(search(tokens));
}

// ---------------------------------------------------------------- toasts --
const lastErrors = []; // for the bug report
function toast(msg, kind = 'ok') {
  if (kind === 'err') { lastErrors.unshift(`${new Date().toLocaleTimeString('fr-FR')} ${msg}`); lastErrors.length = Math.min(lastErrors.length, 5); msg = tError(msg); }
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = `${ico(kind === 'ok' ? 'check' : 'alert')}<div>${esc(msg)}</div>`;
  $('#toasts').append(el);
  while ($('#toasts').children.length > 4) $('#toasts').firstChild.remove();
  setTimeout(() => { el.classList.add('out'); setTimeout(() => el.remove(), 300); }, kind === 'ok' ? 3200 : 5200);
}

function modal({ title, text, input, value = '', max = 60, confirm = t('Confirmer'), danger = false }) {
  return new Promise((resolve) => {
    const root = $('#modal-root');
    root.querySelector('[data-a="cancel"]')?.click(); // one question at a time
    root.innerHTML = `
      <div class="modal-bg"><div class="modal" role="dialog" aria-modal="true">
        <h3>${esc(title)}</h3>${text ? `<p>${esc(text)}</p>` : ''}
        ${input ? `<input id="modal-input" placeholder="${esc(input)}" value="${esc(value)}" maxlength="${max}">` : ''}
        <div class="actions">
          <button class="btn ghost" data-a="cancel">${t`Annuler`}</button>
          <button class="btn ${danger ? 'danger' : 'primary'}" data-a="ok">${esc(confirm)}</button>
        </div>
      </div></div>`;
    const inp = $('#modal-input');
    (inp || root.querySelector('[data-a="ok"]')).focus();
    if (value) inp.select();
    const box = root.firstElementChild;
    const done = (v) => {
      if (calm()) box.remove();
      else { box.classList.add('closing'); setTimeout(() => box.remove(), 190); }
      document.removeEventListener('keydown', onKey); resolve(v); };
    const ok = () => {
      if (inp && !inp.value.trim()) { inp.focus(); return; }
      done(inp ? inp.value.trim() : true);
    };
    const onKey = (e) => { if (e.key === 'Escape') done(null); if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') ok(); }; // a button answers for itself
    document.addEventListener('keydown', onKey);
    root.querySelector('.modal-bg').addEventListener('click', (e) => {
      const a = e.target.closest('[data-a]')?.dataset.a;
      if (a === 'cancel' || e.target.classList.contains('modal-bg')) done(null);
      if (a === 'ok') ok();
    });
  });
}

async function withLoading(btn, fn) {
  btn?.classList.add('loading');
  try { return await fn(); }
  catch (e) { toast(String(e?.message || e), 'err'); }
  finally { btn?.classList.remove('loading'); }
}

async function copy(text, done, title) {
  try { await navigator.clipboard.writeText(text); toast(done); }
  catch { await modal({ title, text: t`Copie ce texte en entier.`, input: t`Texte`, value: text, max: 100000, confirm: t`Fermer` }); }
}

// What helps to find a bug, and nothing about the person: no game path, no
// Windows user name, no text they typed. Cut to fit in one Discord message.
// Always in French, for the people who fix the bugs.
async function bugReport() {
  const { version, game, gameRunning, changedFiles, swaps } = state.status;
  const os = await navigator.userAgentData?.getHighEntropyValues(['platformVersion']);
  const windows = os?.platform === 'Windows' ? `Windows ${parseInt(os.platformVersion) >= 13 ? 11 : 10}` : os?.platform || '?';
  const lines = [
    `Wrap ${version} · ${windows} · ${lang}`,
    `Jeu : ${game.valid ? SOURCE[game.source] || '?' : 'introuvable'}${gameRunning ? ', lancé' : ''}`,
    ...(lastErrors.length ? ['Dernières erreurs :', ...lastErrors.map((e) => `- ${e.replace(/[a-z]:\\(?:[^\\\n]*\\)*/gi, '…\\')}`)] : ['Aucune erreur affichée.']),
    ...(changedFiles.length ? [`Changés par le jeu : ${changedFiles.join(', ')}`] : []),
    `Swaps actifs : ${swaps.length}`,
    ...swaps.map((s) => `- ${s.owned.Product} → ${s.target.Product}${s.paint ? ` (${s.paint.name})` : ''} [${s.file}]`),
  ];
  return `\`\`\`\n${lines.join('\n').slice(0, 1800)}\n\`\`\`\n`;
}

// -------------------------------------------------------------- sidebar --
function renderNav() {
  $('#nav-categories').innerHTML = CATEGORIES.map((c) => `
    <button class="nav-item ${state.view === 'catalog' && state.category === c.id ? 'active' : ''}" data-cat="${c.id}">
      ${ico(c.id)}<span>${c.label}</span><span class="count">${(state.counts[c.id] || 0).toLocaleString(lang)}</span>
    </button>`).join('');
  document.querySelectorAll('.nav-item[data-view]').forEach((b) => b.classList.toggle('active', state.view === b.dataset.view));
  $('#preset-count').textContent = state.presets.length || '';
}

function setSwapCount(n) {
  $('#swap-count').textContent = n || '';
}

const SOURCE = { epic: 'Epic Games', steam: 'Steam', manual: 'Dossier choisi' };

function renderGameCard() {
  const { game, gameRunning } = state.status;
  const dot = !game.valid ? 'warn' : '';
  const label = !game.valid ? t`Jeu introuvable` : gameRunning ? t`Jeu lancé` : t`Prêt à modifier`;
  setHtml($('#game-card'), `
    <div class="row"><span class="dot ${dot}"></span><span class="src">${label}</span></div>
    ${game.valid ? `<div class="label">${t(SOURCE[game.source] || '')}</div>` : ''}
    ${game.valid ? `<div class="path" title="${esc(game.path)}">${esc(game.path)}</div>` : `<div class="label">${t`Indique le dossier CookedPCConsole du jeu.`}</div>`}
    <div class="actions">
      <button class="btn xs" data-act="detect">${t`Détecter`}</button>
      <button class="btn xs" data-act="choose">${ico('folder')}${t`Choisir…`}</button>
    </div>`);
}

// Only touch the DOM when the markup really changed (status is polled).
function setHtml(el, html) {
  if (el._html !== html) { el._html = html; el.innerHTML = html; }
}

// -------------------------------------------------------------- banners --
function renderBanners() {
  const { game, gameRunning, changedFiles } = state.status;
  const out = [];
  const up = state.update;
  const UPDATE_TEXT = {
    downloading: [t`Mise à jour ${up?.version} en cours de téléchargement`, t`Wrap va se fermer quelques secondes puis se rouvrir tout seul. Tes swaps restent en place.`],
    installing: [t`Installation de la version ${up?.version}`, t`Wrap se rouvre dans un instant.`],
    available: [t`La version ${up?.version} est disponible`, t`Tu utilises la version portable, qui ne peut pas se remplacer elle-même. Télécharge la nouvelle version.`],
    failed: [t`La mise à jour ${up?.version} n’a pas pu s’installer`, t`Wrap réessaiera au prochain lancement. Tu peux aussi la télécharger à la main.`],
  }[up?.state];
  if (UPDATE_TEXT) {
    out.push(`<div class="banner info">${ico('download')}<div class="txt"><strong>${esc(UPDATE_TEXT[0])}</strong><span class="sub">${esc(UPDATE_TEXT[1])}</span></div>
      ${['available', 'failed'].includes(up.state) ? `<button class="btn sm primary" data-act="release-page">${t`Télécharger`}</button>` : ''}</div>`);
  }
  if (gameRunning) {
    out.push(`<div class="banner info">${ico('play')}<div class="txt"><strong>${t`Le jeu est lancé`}</strong>
      <span class="sub">${t`Tu peux quand même modifier tes items. Un changement se voit quand le jeu recharge l’item : en relançant une partie ou en redémarrant le jeu.`}</span></div></div>`);
  }
  if (!game.valid) {
    out.push(`<div class="banner warn">${ico('folder')}<div class="txt"><strong>${t`Dossier du jeu introuvable`}</strong>
      <span class="sub">${t`Lance la détection automatique (Epic et Steam) ou choisis le dossier à la main.`}</span></div>
      <button class="btn sm" data-act="detect">${t`Détecter`}</button><button class="btn sm primary" data-act="choose">${t`Choisir…`}</button></div>`);
  }
  if (changedFiles?.length) {
    out.push(`<div class="banner warn">${ico('restore')}<div class="txt"><strong>${t`Mise à jour du jeu détectée`}</strong>
      <span class="sub">${changedFiles.length > 1 ? t`${changedFiles.length} fichiers swappés ont été remplacés par le jeu (mise à jour ou réparation).` : t`1 fichier swappé a été remplacé par le jeu (mise à jour ou réparation).`} ${t`Wrap peut refaire tes swaps sur les nouveaux fichiers.`}</span></div>
      <button class="btn sm ghost" data-act="dismiss">${t`Oublier ces swaps`}</button><button class="btn sm primary" data-act="redo">${t`Refaire mes swaps`}</button></div>`);
  } else if (state.status.swaps.some((s) => s.outdated)) {
    out.push(`<div class="banner info">${ico('restore')}<div class="txt"><strong>${t`Tes swaps viennent d’une ancienne version de Wrap`}</strong>
      <span class="sub">${t`Leurs fichiers peuvent avoir un petit défaut, corrigé depuis. Refais-les une fois, jeu fermé.`}</span></div>
      <button class="btn sm primary" data-act="redo">${t`Refaire mes swaps`}</button></div>`);
  }
  setHtml($('#banners'), out.join(''));
}

// ------------------------------------------------------------- composer --
function slotHtml(kind) {
  // Painting the owned item: the target slot shows it in its new colour.
  const it = state[kind] || (kind === 'target' && state.paint ? state.owned : null);
  const active = state.view === 'catalog' && state.active === kind;
  const step = kind === 'owned' ? t`Je possède` : t`À voir à la place`;
  const hint = kind === 'owned' ? t`Choisis un item de ton inventaire` : state.owned ? t`Choisis un item « ${CAT[state.owned.Category].label} »` : t`Choisis d’abord ton item`;
  if (!it) {
    return `<div class="slot ${kind} ${active ? 'active' : ''}" role="button" tabindex="${active ? -1 : 0}" data-slot="${kind}">
      <span class="thumb-mini blank">${ico(kind === 'owned' ? 'plus' : 'swap')}</span>
      <div class="slot-body"><div class="step">${step}</div>${active ? '<div class="slot-search"></div>' : `<div class="hint">${hint}</div>`}</div></div>`;
  }
  const r = rarity(it.Quality);
  return `<div class="slot ${kind} filled ${active ? 'active' : ''}" role="button" tabindex="${active ? -1 : 0}" data-slot="${kind}">
    <span class="thumb-mini ${thumbs.get(it.ID) ? 'has-img' : ''}" data-rc="${r.color}" data-thumb="${it.ID}">${thumbInner(it)}</span>
    <div class="slot-body"><div class="step">${step}</div><div class="name">${esc(it.Product)}${kind === 'target' && state.paint ? ` <span class="paint-chip"><span class="rdot" data-bg="${hex(state.paint.rgb)}"></span>${esc(paintLabel(state.paint))}</span>` : ''}</div>
    ${active ? '<div class="slot-search"></div>' : `<div class="hint">${it.Category === 'decal' && it.CompatibleBodyName ? t`Pour ${esc(it.CompatibleBodyName)}` : CAT[it.Category].label}</div>`}</div>
    <span class="clear" role="button" aria-label="${t`Retirer`}" data-clear="${kind}">${icons.x}</span></div>`;
}

const rgbOf = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const hex = (rgb) => '#' + rgb.map((v) => v.toString(16).padStart(2, '0')).join('');

// Paint: recolours what you will see (the owned item, or the item shown
// instead). Applied with or without a swap.
// Swatches in palette order: neutrals first, then the colour wheel.
const PAINT_ORDER = ['Titanium White', 'Grey', 'Black', 'Crimson', 'Orange', 'Saffron', 'Lime', 'Forest Green', 'Sky Blue', 'Cobalt', 'Purple', 'Pink', 'Burnt Sienna'];
const NEUTRALS = 3;
const isLight = (rgb) => 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2] > 150;
const paintLabel = (p) => (p.name === 'Custom' ? hex(p.rgb).toUpperCase() : paintName(p));

function paintRowHtml() {
  if (!state.owned) return '';
  const cur = state.paint;
  const isCustom = cur && cur.name === 'Custom';
  const ordered = state.paints
    .map((p, i) => ({ p, i }))
    .sort((a, b) => PAINT_ORDER.indexOf(a.p.name) - PAINT_ORDER.indexOf(b.p.name));
  const chip = ({ p, i }) => {
    const on = cur && cur.name === p.name;
    return `<button class="swatch ${on ? 'on' : ''} ${isLight(p.rgb) ? 'light' : ''}" data-paint="${i}" data-rc="${hex(p.rgb)}" title="${esc(paintName(p))}" aria-label="${esc(paintName(p))}" aria-pressed="${!!on}">${on ? icons.check : ''}</button>`;
  };
  return `<div class="paint-row">
    <span class="paint-label">${t`Couleur de <strong>${esc((state.target || state.owned).Product)}</strong>`}</span>
    <div class="palette" role="group" aria-label="${t`Peinture`}">
      <button class="paint-origin ${!cur ? 'on' : ''}" data-paint="" aria-pressed="${!cur}">${t`D’origine`}</button>
      <span class="palette-sep"></span>
      ${ordered.slice(0, NEUTRALS).map(chip).join('')}
      <span class="palette-sep"></span>
      ${ordered.slice(NEUTRALS).map(chip).join('')}
      <span class="palette-sep"></span>
      <label class="paint-custom ${isCustom ? 'on' : ''}" title="${t`Choisir n’importe quelle couleur`}" ${isCustom ? `data-rc="${hex(cur.rgb)}"` : ''}>
        <span class="ring">${isCustom ? '' : icons.plus}</span>${t`Perso`}
        <input type="color" id="paint-custom" value="${isCustom ? hex(cur.rgb) : '#f26cb4'}" aria-label="${t`Couleur personnalisée`}">
      </label>
    </div>
    <span class="paint-current ${cur ? '' : 'none'}" ${cur ? `data-rc="${hex(cur.rgb)}"` : ''}><span class="dot"></span>${cur ? esc(paintLabel(cur)) : t`Couleur du jeu`}</span>
  </div>`;
}

// The search box lives in the slot being filled: first the owned item, then
// the one to see. It is one element that moves, so it keeps its text; focus
// and caret are put back because moving an element drops them.
function placeSearch(el, focused) {
  const wrap = $('#search-wrap');
  const input = $('#search');
  const host = el.hidden ? null : el.querySelector('.slot.active .slot-search');
  wrap.hidden = !host;
  if (!host) return;
  const caret = [input.selectionStart, input.selectionEnd];
  host.append(wrap);
  // Slide in only when it changes slot, not on every keystroke.
  wrap.classList.toggle('moved', wrap.dataset.slot !== state.active);
  wrap.dataset.slot = state.active;
  input.placeholder = state.active === 'target' ? t`Rechercher, ex. « draco noir »` : t`Rechercher ton item…`;
  if (focused) {
    input.focus({ preventScroll: true });
    try { input.setSelectionRange(...caret); } catch { /* not a text caret */ }
  }
}

function renderComposer() {
  const el = $('#composer');
  const focused = document.activeElement === $('#search');
  $('.topbar').append($('#search-wrap')); // parked while the slots are rebuilt
  const ready = !!(state.owned && (state.target || state.paint));
  const blocked = !state.status.game.valid;
  el.hidden = state.view !== 'catalog';
  el.classList.toggle('ready', ready);
  el.innerHTML = `${slotHtml('owned')}<span class="link">${ico('arrow')}</span>${slotHtml('target')}
    <button class="btn primary go" data-act="apply" ${ready && !blocked ? '' : 'disabled'}>${ico('swap')}${t`Appliquer`}</button>
    ${paintRowHtml()}`;
  applyVars(el);
  placeSearch(el, focused);
}

// ----------------------------------------------------------------- views --
const MENU = [...CATEGORIES.map((c) => c.id), 'custom', 'swaps', 'presets', 'settings'];
const placeInMenu = () => MENU.indexOf(state.view === 'catalog' ? state.category : state.view);

function renderView() {
  renderNav();
  renderComposer();
  const v = state.view;
  if (v === 'catalog') return renderCatalog();
  if (v === 'swaps') return renderSwaps();
  if (v === 'presets') return renderPresets();
  if (v === 'custom') return renderCustom();
  if (v === 'settings') return renderSettings();
}

function setTitle(title, sub) {
  $('#view-title').textContent = title;
  $('#view-sub').textContent = sub;
}

let listed = '';
function renderCatalog() {
  const at = $('#view').scrollTop;
  const cat = CAT[state.category];
  const picking = state.active === 'target' && state.owned;
  setTitle(cat.label, picking && state.owned.Category === 'body'
    ? t`Choisis la peinture de ta ${state.owned.Product}. Elle colore les garnitures, comme la version peinte du jeu.`
    : picking
    ? t`Choisis ce que tu veux voir à la place de « ${state.owned.Product} ».`
    : t`Choisis un item que tu possèdes, puis celui que tu veux voir à sa place.`);

  const rarities = [...new Set(state.items.filter((i) => state.category === 'all' || i.Category === state.category).map((i) => i.Quality))]
    .filter(Boolean).sort((a, b) => Object.keys(RARITY).indexOf(a) - Object.keys(RARITY).indexOf(b));
  const decalPick = picking && state.owned.Category === 'decal' && state.owned.CompatibleBodyName;

  computeResults();
  const view = $('#view');
  view.innerHTML = `
    <div class="toolbar">
      <select class="select" id="rarity-select" aria-label="${t`Rareté`}">
        <option value="">${t`Toutes les raretés`}</option>
        ${rarities.map((q) => `<option value="${q}" ${state.rarity === q ? 'selected' : ''}>${rarity(q).label}</option>`).join('')}
      </select>
      ${picking ? `<select class="select" id="colour-select" aria-label="${t`Couleur`}">
        <option value="">${t`Toutes les couleurs`}</option>
        <option value="none" ${state.colour === 'none' ? 'selected' : ''}>${t`Sans peinture`}</option>
        ${state.paints.map((p) => `<option value="${esc(p.name)}" ${state.colour === p.name ? 'selected' : ''}>${esc(paintName(p))}</option>`).join('')}
      </select>` : ''}
      ${decalPick ? `<label class="toggle"><input type="checkbox" class="switch" id="same-car" ${state.sameCar ? 'checked' : ''}>${t`Seulement pour ${esc(state.owned.CompatibleBodyName)}`}</label>` : ''}
      <button class="btn sm fav-filter" data-act="fav-only" aria-pressed="${state.favOnly}">${ico('star')}${t`Favoris`}</button>
      <span class="spacer"></span>
      <span class="result-count" id="result-count"></span>
    </div>
    <div class="grid" id="grid"></div>`;
  countTo($('#result-count'), state.results.length, (n) => plural(n, 'item', 'items'));
  if (!state.results.length) {
    $('#grid').outerHTML = `<div class="empty">${ico('search')}${state.favOnly && !state.query ? `<h3>${t`Pas encore de favori ici`}</h3><div>${t`Clique sur l’étoile d’un item pour le retrouver ici.`}</div>` : `<h3>${t`Aucun item ne correspond`}</h3><div>${t`Essaie un autre mot ou une autre catégorie.`}</div>`}</div>`;
    return;
  }
  layGrid();
  // The same list drawn again stays where it was; another one starts at its top.
  const list = JSON.stringify([state.category, state.active, state.owned?.ID, state.query, state.rarity, state.colour, state.favOnly, state.sameCar]);
  view.scrollTop = list === listed ? at : 0;
  listed = list;
  fillGrid();
}

function cardHtml({ it, paint }) {
  const r = rarity(it.Quality);
  const isTarget = state.target ? state.target.ID === it.ID : !!(state.paint && state.owned?.ID === it.ID && paint);
  const sel = !paint && state.owned?.ID === it.ID ? 'sel-owned' : isTarget && (state.paint?.name || '') === (paint?.name || '') ? 'sel-target' : '';
  const dim = state.active === 'target' && state.owned && it.Category !== state.owned.Category ? 'dim' : '';
  const swapped = state.status.swaps.find((s) => s.owned.ID === it.ID);
  const tag = sel === 'sel-owned' ? `<span class="tag owned">${t`Possédé`}</span>`
    : sel === 'sel-target' && !paint ? `<span class="tag target">${t`À voir`}</span>`
    : swapped && !paint ? `<span class="tag swapped" title="${t`Remplacé par ${esc(swapped.target.Product)}`}">${t`Swappé`}</span>` : '';
  return `<button class="card ${sel} ${dim}" data-id="${it.ID}" data-paint-name="${esc(paint?.name || '')}" data-rc="${r.color}">
    ${tag}${paint ? `<span class="paint-badge ${isLight(paint.rgb) ? 'light' : ''}" title="${esc(paintName(paint))}" data-bg="${hex(paint.rgb)}">${esc(paintName(paint))}</span>` : ''}<div class="thumb ${thumbs.get(it.ID) ? 'has-img' : ''}" data-thumb="${it.ID}">${thumbInner(it)}</div>
    <span class="fav ${prefs.get('favourites').includes(it.ID) ? 'on' : ''}" data-fav="${it.ID}" title="${t`Favori (touche F)`}">${icons.star}</span>
    <div class="name" title="${esc(it.Product)}">${esc(it.Product)}</div>
    <div class="meta"><span class="rdot" data-bg="${r.color}"></span>${r.label}${it.Category === 'decal' && it.CompatibleBodyName ? `<span class="car">${esc(it.CompatibleBodyName)}</span>` : state.category === 'all' ? `<span class="car">${CAT[it.Category].label}</span>` : ''}</div>
  </button>`;
}

function toggleFav(star) {
  const id = Number(star.dataset.fav);
  const favs = prefs.get('favourites');
  const on = !favs.includes(id);
  prefs.set('favourites', on ? [...favs, id] : favs.filter((x) => x !== id));
  document.querySelectorAll(`[data-fav="${id}"]`).forEach((s) => s.classList.toggle('on', on));
  if (state.favOnly) glide(renderView);
}

// Only the rows near the screen exist: scrolling through thousands of items
// takes no more memory than looking at fifty. Empty space stands for the rest.
const NEAR = 3; // rows kept ready above and below
let shown = { from: 0, to: 0, cols: 1, row: 1 };

function cardsFor(from, to) {
  const tmp = document.createElement('div');
  tmp.innerHTML = state.results.slice(from, to).map(cardHtml).join('');
  applyVars(tmp);
  wantThumbs(state.results.slice(from, to).map((x) => x.it.ID));
  return [...tmp.children];
}

/** Starts the grid again, for its present width. */
function layGrid() {
  const grid = $('#grid');
  if (!grid) return;
  grid.style.cssText = '';
  grid.replaceChildren(...cardsFor(0, 24));
  const { gridTemplateColumns, rowGap } = getComputedStyle(grid);
  const height = Math.max(...[...grid.children].map((c) => c.offsetHeight));
  grid.style.gridAutoRows = `${height}px`;
  shown = { from: 0, to: grid.children.length, cols: gridTemplateColumns.split(' ').length, row: height + parseFloat(rowGap), width: grid.clientWidth };
  fillGrid();
}

function fillGrid() {
  const grid = $('#grid');
  if (!grid) return;
  const { cols, row } = shown;
  const view = $('#view');
  const top = view.getBoundingClientRect().top - grid.getBoundingClientRect().top;
  const total = state.results.length, rows = Math.ceil(total / cols);
  const first = Math.max(0, Math.min(rows - 1, Math.floor(top / row) - NEAR));
  const last = Math.max(first + 1, Math.min(rows, Math.ceil((top + view.clientHeight) / row) + NEAR));
  const from = first * cols, to = Math.min(total, last * cols);
  if (from >= shown.to || to <= shown.from) grid.replaceChildren(...cardsFor(from, to));
  else {
    for (let i = shown.from; i < from; i++) grid.firstChild.remove();
    for (let i = shown.to; i > to; i--) grid.lastChild.remove();
    if (from < shown.from) grid.prepend(...cardsFor(from, shown.from));
    if (to > shown.to) grid.append(...cardsFor(shown.to, to));
  }
  shown.from = from; shown.to = to;
  grid.style.paddingTop = `${first * row}px`;
  grid.style.paddingBottom = `${(rows - last) * row}px`;
}

let filling = 0;
$('#view').addEventListener('scroll', () => { filling ||= requestAnimationFrame(() => { filling = 0; fillGrid(); }); }, { passive: true });
new ResizeObserver(() => { const grid = $('#grid'); if (grid && grid.clientWidth !== shown.width) layGrid(); else fillGrid(); }).observe($('#view'));

function renderSwaps() {
  const { swaps, changedFiles } = state.status;
  setTitle(t`Swaps actifs`, swaps.length
    ? t`${plural(swaps.length, 'swap appliqué', 'swaps appliqués')}. Chaque fichier d’origine est sauvegardé avec son empreinte SHA-256.`
    : t`Rien de modifié pour le moment. Le jeu est dans son état d’origine.`);
  const blocked = false;
  const view = $('#view');
  if (!swaps.length) {
    view.innerHTML = `<div class="empty">${ico('layers')}<h3>${t`Aucun swap actif`}</h3><div>${t`Va dans le catalogue pour créer ton premier swap.`}</div>
      <button class="btn primary" data-cat="all">${t`Ouvrir le catalogue`}</button></div>`;
    return;
  }
  view.innerHTML = `
    <div class="section-head">
      <button class="btn sm" data-act="open-backups">${ico('folder')}${t`Dossier des sauvegardes`}</button>
      <button class="btn sm" data-act="redo" title="${t`Réapplique tous tes swaps sur les fichiers actuels du jeu`}">${ico('swap')}${t`Tout refaire`}</button>
      <span class="spacer"></span>
      <button class="btn sm danger" data-act="restore-all" ${blocked ? 'disabled' : ''}>${ico('restore')}${t`Tout restaurer`}</button>
    </div>
    <div class="list">${swaps.map((s, i) => {
      const changed = changedFiles.includes(s.file) || (s.state && s.state !== 'active');
      return `<div class="row-card" data-swap="${s.id}">
        <div class="pill-item">${thumbMini(s.owned)}<div><div class="n">${esc(itemName(s.owned))}</div><div class="s">${CAT[s.owned.Category].label}</div></div></div>
        <span class="arrow">${icons.arrow}</span>
        ${s.skin != null ? `<div class="pill-item"><span class="thumb-mini">${s.owned.ID === -2 ? icons.title : s.owned.ID === -3 ? icons.gauge : s.owned.ID >= 0 ? icons.decal : icons.upload_img}</span><div><div class="n">${esc(s.skin || t`Couleur de la barre`)}</div><div class="s">${esc(s.file)}</div></div></div>` : `<div class="pill-item">${thumbMini(s.target)}<div><div class="n">${esc(s.target.Product)}${s.paint ? ` <span class="paint-chip"><span class="rdot" data-bg="${hex(s.paint.rgb)}"></span>${esc(paintLabel(s.paint))}</span>` : ''}</div><div class="s">${esc(s.file)}</div></div></div>`}
        <div class="end">
          <span class="status ${changed ? 'changed' : ''}">${changed ? ico('alert') + t`Remplacé par une mise à jour` : relTime(s.appliedAt)}</span>
          <button class="btn sm" data-act="revert" data-id="${s.id}" ${blocked ? 'disabled' : ''}>${ico('undo')}${t`Retirer`}</button>
        </div></div>`;
    }).join('')}</div>`;
  view.querySelectorAll('.row-card').forEach((r) => { r.style.viewTransitionName = `swap-${r.dataset.swap}`; });
  paintMinis(view);
  wantThumbs(swaps.flatMap((s) => [s.owned.ID, s.target.ID]).filter((id) => id >= 0));
}

function paintMinis(root) {
  applyVars(root);
}

// Your own decals: the file picked, shown on its car, then the list in place.
function decalCard(off) {
  const pick = state.decalPick;
  const active = state.status.swaps.filter((s) => s.owned.ID >= 0 && s.skin != null);
  const car = pick && (state.byId.get(pick.bodyId)?.Product || t`cette voiture`);
  const owned = pick ? state.items.filter((i) => i.Category === 'decal' && i.CompatibleBodyId === pick.bodyId) : [];
  return `<section class="ball-card decal-card">
      ${pick ? `<div class="car-stage" id="car-stage"></div>` : ''}
      <div class="ball-body">
        <div class="n">${pick ? t`Décal : ${esc(pick.name)}` : t`Décal`}</div>
        <div class="s">${pick
    ? t`Pour ${esc(car)}. Choisis un décal que tu possèdes : le tien s’affichera à sa place. L’aperçu est simplifié, le jeu ajoute ses reflets et tes couleurs.`
    : t`Le fichier <code>.json</code> d’un décal perso (format AlphaConsole ou BakkesMod), avec ses images à côté. Tu le vois en 3D sur la voiture avant de l’appliquer.`}</div>
        ${pick ? `<div class="fields">
          ${pick.names.length > 1 ? `<label class="field" for="decal-which">${t`Version`}<select class="select" id="decal-which">${pick.names.map((n, i) => `<option value="${i}" ${i === pick.which ? 'selected' : ''}>${esc(n)}</option>`).join('')}</select></label>` : ''}
          <label class="field" for="decal-owned">${t`À la place de`}<input id="decal-owned" list="decal-list" autocomplete="off" spellcheck="false" placeholder="${t`Ton décal sur ${esc(car)}`}"></label>
          <datalist id="decal-list">${owned.map((i) => `<option value="${esc(i.Product)}"></option>`).join('')}</datalist></div>` : ''}
        <div class="ball-actions">${pick
    ? `<button class="btn primary" data-act="decal-apply" ${off}>${icons.check}${t`Mettre sur la voiture`}</button><button class="btn" data-act="decal-pick">${t`Autre fichier`}</button><button class="btn ghost" data-act="decal-drop">${t`Laisser tomber`}</button>`
    : `<button class="btn primary" data-act="decal-pick" ${off}>${icons.decal}${t`Choisir un décal`}</button>`}</div>
        ${active.map((s) => `<div class="decal-on"><span>${t`<strong>${esc(s.skin)}</strong> à la place de ${esc(s.owned.Product)}`}</span><button class="btn xs" data-act="revert" data-id="${s.id}">${ico('undo')}${t`Retirer`}</button></div>`).join('')}
      </div>
    </section>`;
}

// Your own ball, decals, boost gauge and title, on one page.
function renderCustom() {
  setTitle(t`Perso`, t`Tes images et tes textes dans le jeu. Toi seul les vois.`);
  const active = (id) => state.status.swaps.find((s) => s.owned.ID === id);
  const [ball, gauge, title] = [active(-1), active(-3), active(-2)];
  const pick = state.ballPick;
  const off = state.status.game.valid ? '' : 'disabled';
  const undo = (s) => (s ? `<button class="btn" type="button" data-act="revert" data-id="${s.id}">${ico('undo')}${t`Remettre l’original`}</button>` : '');
  const [owned, custom] = (title?.skin || '').split(' → ');
  const field = (id, label, value, hint) => `<label class="field" for="${id}">${label}<input id="${id}" maxlength="40" autocomplete="off" spellcheck="false" value="${esc(value)}" placeholder="${hint}"></label>`;
  $('#view').innerHTML = `<div class="custom">
    <section class="ball-card">
      <div class="ball-icon" id="ball-stage">${icons.ball}</div>
      <div class="ball-body">
        <div class="n">${t`Ballon`}</div>
        <div class="s">${pick ? t`Aperçu de « ${esc(pick.name)} ». Fais tourner le ballon à la souris, puis applique.` : `${ball ? `${t`Texture active : ${esc(ball.skin)}.`} ` : ''}${t`Une image PNG faite pour le ballon standard (2048×2048), ou le fichier <code>item.json</code> d’un pack de textures pour BakkesMod. Modes classiques : 1v1, 2v2, 3v3.`}`}</div>
        <div class="ball-actions">${pick
    ? `<button class="btn primary" data-act="ball-skin" ${off}>${icons.check}${t`Mettre sur le ballon`}</button><button class="btn" data-act="ball-pick">${t`Autre image`}</button><button class="btn ghost" data-act="ball-drop">${t`Laisser tomber`}</button>`
    : `<button class="btn primary" data-act="ball-pick" ${off}>${icons.upload_img}${ball ? t`Changer` : t`Choisir une texture`}</button>${undo(ball)}`}
        </div>
      </div>
    </section>
    ${decalCard(off)}
    <section class="ball-card">
      <div class="gauge" role="img" aria-label="${t`Aperçu de la jauge`}">
        <img id="gauge-img" alt="" hidden>
        <svg viewBox="0 0 256 256" fill="none"><mask id="gauge-fill"><path d="M128 220a92 92 0 1 1 0-184" stroke="#fff" stroke-width="30" pathLength="1"/></mask>
          <path class="ticks" d="M128 220a92 92 0 1 1 0-184" mask="url(#gauge-fill)"/><text x="128" y="149">75</text></svg>
      </div>
      <div class="ball-body">
        <div class="n">${t`Jauge de boost`}</div>
        <div class="s">${gauge?.skin ? `${t`Logo actif : ${esc(gauge.skin)}.`} ` : ''}${t`Ton logo derrière le chiffre du boost, et la barre dans ta couleur. Le chiffre et le bout de la barre, au-dessus de 80, gardent les couleurs du jeu.`}</div>
        <div class="ball-actions">
          <label class="btn primary file ${off}">${icons.upload_img}${gauge?.skin ? t`Changer de logo` : t`Choisir un logo`}<input type="file" id="gauge-file" accept="image/*" ${off}></label>
          <label class="btn ${off}">${t`Couleur de la barre`}<input type="color" id="bar-color" value="${gauge?.paint ? hex(gauge.paint.rgb) : '#ffae2b'}" ${off}></label>
          ${gauge?.paint ? `<button class="btn ghost" data-act="bar-reset">${t`Couleur du jeu`}</button>` : ''}${undo(gauge)}
        </div>
      </div>
    </section>
    <form class="ball-card title-card" id="title-form">
      <div class="title-preview" id="title-preview" aria-label="${t`Aperçu`}"></div>
      <div class="fields">${field('title-owned', t`Titre équipé dans le jeu`, owned, t`Ex. : ROOKIE`)}${field('title-custom', t`Texte à afficher`, custom, t`Ex. : LE PLUS FORT`)}</div>
      <div class="s">${t`Écris ton titre exactement comme le jeu l’affiche, dans la même langue. Un autre joueur qui porte le même titre aura aussi ton texte sur ton écran.`}</div>
      <div class="banner warn">${ico('alert')}<div class="txt"><strong>${t`Titre : fonction expérimentale`}</strong><span class="sub">${t`Un titre modifie l’interface du jeu, et plus seulement une image. C’est plus risqué, pour ton compte comme pour le démarrage du jeu.`}</span></div></div>
      <div class="ball-actions">
        <button class="btn primary" type="submit" ${off}>${title ? t`Changer le titre` : t`Appliquer le titre`}</button>
        <label class="btn">${t`Couleur du néon`}<input type="color" id="title-color" value="${title?.paint ? hex(title.paint.rgb) : '#ff3fd0'}"></label>${undo(title)}
      </div>
    </form></div>`;
  previewTitle();
  previewBar();
  previewBall();
  previewCar();
  api.gaugePicture().then((src) => {
    const img = $('#gauge-img');
    if (img && src) { img.src = src; img.hidden = false; }
  }).catch(() => {}); // no game folder yet: the gauge is drawn without its background
}

const showBall = viewer({ label: t`Aperçu du ballon, à faire tourner à la souris`, width: 132, height: 132, size: 0.94 });
const showCar = viewer({ label: t`Aperçu de la voiture, à faire tourner à la souris`, width: 640, height: 250, size: 1.75, yaw: -0.9, pitch: 0.24 });

async function previewCar() {
  const pick = state.decalPick;
  const stage = $('#car-stage');
  if (!pick || !stage) return;
  try {
    // Only the last car is kept: each is thousands of points.
    if (state.car?.id !== pick.bodyId) state.car = { id: pick.bodyId, mesh: await api.carModel(pick.bodyId) };
    if (stage.isConnected) await showCar(stage, state.car.mesh, pick.picture, calm());
  } catch (e) { stage.textContent = tError(e?.message || e); }
}

async function previewBall() {
  const stage = $('#ball-stage');
  try {
    state.ball ||= await api.ballModel();
    if (stage.isConnected) await showBall(stage, state.ball.mesh, (state.ballPick || state.ball).picture, calm());
  } catch { /* no game folder, or no 3D on this PC: the drawing stays */ }
}

function previewBar() {
  $('.gauge').style.setProperty('--rc', $('#bar-color').value);
}

// Any picture the page can read, as a PNG of at most 512 pixels.
async function toPng(file) {
  const img = await createImageBitmap(file).catch(() => { throw new Error(t`Image illisible. Essaie un fichier PNG, JPG ou WebP.`); });
  const k = Math.min(1, 512 / Math.max(img.width, img.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(img.width * k));
  canvas.height = Math.max(1, Math.round(img.height * k));
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL('image/png').split(',')[1];
}

// Same shades as `Title::neon` in title.rs.
function previewTitle() {
  const color = $('#title-color').value;
  const text = $('#title-preview');
  text.textContent = $('#title-custom').value.trim().toUpperCase() || t`LE PLUS FORT`;
  text.style.color = hex(rgbOf(color).map((v) => v + Math.floor((255 - v) / 3)));
  text.style.setProperty('--rc', color);
}

const ACCENTS = [['blue', t('Bleu'), '#0071e3'], ['purple', t('Violet'), '#7a3ff2'], ['pink', t('Rose'), '#cf2468'], ['red', t('Rouge'), '#d70015'], ['orange', t('Orange'), '#b84a00'], ['green', t('Vert'), '#0b7d4f'], ['grey', t('Graphite'), '#636366']];

// Name, and the accent that goes with it.
const THEMES = [['auto', t('Auto')], ['light', t('Clair')], ['dark', t('Sombre')], ['violet', t('Violet'), 'purple'], ['ocean', t('Bleu'), 'blue'], ['ruby', t('Rouge'), 'red'], ['emerald', t('Vert'), 'green']];

function renderSettings() {
  setTitle(t`Paramètres`, t`Tes réglages restent sur ce PC.`);
  const { game, swaps, version } = state.status;
  const row = (name, sub, control) => `<div class="set-row"><div><div>${name}</div>${sub ? `<div class="s">${sub}</div>` : ''}</div>${control}</div>`;
  const choice = (key, label, options) => `<div class="segmented" role="group" aria-label="${label}">${options.map(([v, text]) => `<button data-pref="${key}" data-value="${v}" aria-pressed="${prefs.get(key) === v}">${text}</button>`).join('')}</div>`;
  const toggle = (key, label) => `<input type="checkbox" class="switch" data-pref="${key}" aria-label="${label}" ${prefs.get(key) ? 'checked' : ''}>`;
  const group = (title, rows) => `<section><h2>${title}</h2><div class="set-group">${rows.join('')}</div></section>`;
  const view = $('#view');
  view.innerHTML = `<div class="settings">
    ${group(t`Apparence`, [
      `<div class="set-row themes"><div>${t`Thème`}</div><div class="theme-list" role="group" aria-label="${t`Thème`}">${THEMES.map(([v, name]) => `<button class="theme" data-pref="theme" data-value="${v}" data-theme="${v === 'auto' ? 'dark' : v}" aria-pressed="${prefs.get('theme') === v}"><span class="sample"><i></i><i></i><i></i>${v === 'auto' ? '<span class="half" data-theme="light"></span>' : ''}</span><em>${name}</em></button>`).join('')}</div></div>`,
      row(t`Couleur des boutons`, '', `<div class="accents" role="group" aria-label="${t`Couleur`}">${ACCENTS.map(([v, name, c]) => `<button data-pref="accent" data-value="${v}" data-rc="${c}" title="${name}" aria-label="${name}" aria-pressed="${prefs.get('accent') === v}"></button>`).join('')}</div>`),
      row(t`Taille des items`, '', choice('size', t`Taille des items`, [['small', t`Petite`], ['medium', t`Moyenne`], ['large', t`Grande`]])),
      row(t`Réduire les animations`, '', toggle('calm', t`Réduire les animations`)),
      row(t`Langue`, '', `<select class="select" id="lang-select" aria-label="${t`Langue`}"><option value="auto">${t`Celle de Windows`}</option>${Object.entries(LANGS).map(([v, name]) => `<option value="${v}" ${prefs.get('lang') === v ? 'selected' : ''}>${name}</option>`).join('')}</select>`),
    ])}
    ${group(t`Catalogue`, [
      row(t`Afficher les versions peintes`, t`Chaque couleur officielle apparaît comme un item à part.`, toggle('painted', t`Afficher les versions peintes`)),
      row(t`Décals de la même voiture seulement`, t`Le jeu ne sait pas afficher un décal prévu pour une autre voiture.`, toggle('sameCar', t`Décals de la même voiture seulement`)),
    ])}
    ${group(t`Jeu`, [
      row(t`Dossier du jeu`, game.valid ? esc(game.path) : t`Introuvable`, `<div class="end"><button class="btn sm" data-act="detect">${t`Détecter`}</button><button class="btn sm" data-act="choose">${t`Choisir…`}</button></div>`),
      row(t`Sauvegardes`, t`Les fichiers d’origine de chaque item modifié.`, `<button class="btn sm" data-act="open-backups">${t`Ouvrir le dossier`}</button>`),
      row(t`Tout restaurer`, swaps.length ? plural(swaps.length, 'swap actif', 'swaps actifs') : t`Aucun swap actif`, `<button class="btn sm danger" data-act="restore-all" ${swaps.length ? '' : 'disabled'}>${t`Restaurer`}</button>`),
    ])}
    ${group('Discord', [
      row(t`Rejoindre le Discord`, t`Les nouveautés, de l’aide, et les idées des autres.`, `<button class="btn sm" data-act="discord">${t`Ouvrir Discord`}</button>`),
      row(t`Signaler un bug`, t`Wrap prépare un rapport, il ne te reste qu’à le coller.`, `<button class="btn sm" data-act="bug">${t`Signaler…`}</button>`),
    ])}
    ${group(t`À propos`, [
      row(`Wrap ${esc(version)}`, t`La version installée se met à jour toute seule au lancement. La version portable te prévient.`, `<button class="btn sm" data-act="release-page">${t`Voir la dernière version`}</button>`),
    ])}
  </div>`;
  applyVars(view);
  view.querySelectorAll('.segmented').forEach(movePill);
}

// The window's title bar only knows light, dark and Windows' choice.
const tellTheme = () => { const t = prefs.get('theme'); api.setTheme(['light', 'auto'].includes(t) ? t : 'dark'); };

function setPref(key, value) {
  prefs.set(key, value);
  if (key === 'theme') {
    tellTheme();
    // A colour theme comes with its accent; another can be picked after.
    const accent = THEMES.find(([v]) => v === value)[2];
    if (accent) {
      prefs.set('accent', accent);
      document.querySelectorAll('[data-pref="accent"]').forEach((b) => b.setAttribute('aria-pressed', b.dataset.value === accent));
    }
  }
  if (key === 'sameCar') state.sameCar = value;
}

function renderPresets() {
  setTitle(t`Presets`, t`Sauvegarde un ensemble de swaps, réapplique-le en un clic, partage-le avec un code.`);
  const view = $('#view');
  const head = `<div class="section-head">
      <button class="btn sm primary" data-act="save-preset" ${state.status.swaps.length ? '' : 'disabled'}>${ico('plus')}${t`Sauvegarder les swaps actuels`}</button>
      <button class="btn sm" data-act="import-preset">${ico('upload')}${t`Importer un fichier`}</button>
      <button class="btn sm" data-act="paste-code">${ico('copy')}${t`Coller un code`}</button>
    </div>`;
  if (!state.presets.length) {
    view.innerHTML = head + `<div class="empty">${ico('bookmark')}<h3>${t`Aucun preset`}</h3><div>${t`Applique quelques swaps, puis sauvegarde-les ici.`}</div></div>`;
    return;
  }
  const blocked = !state.status.game.valid;
  view.innerHTML = head + `<div class="list">${state.presets.map((p, i) => {
    const names = p.swaps.slice(0, 6).map((s) => state.byId.get(s.targetId)?.Product).filter(Boolean);
    return `<div class="preset">
      <div><div class="n">${esc(p.name)}</div><div class="s">${t`${plural(p.swaps.length, 'swap', 'swaps')}, créé ${relTime(p.createdAt)}`}</div>
        <div class="chips">${names.map((n) => `<span class="mini-chip">${esc(n)}</span>`).join('')}${p.swaps.length > 6 ? `<span class="mini-chip">+${p.swaps.length - 6}</span>` : ''}</div></div>
      <div class="end">
        <button class="btn sm primary" data-act="apply-preset" data-id="${p.id}" ${blocked || !p.swaps.length ? 'disabled' : ''}>${ico('play')}${t`Appliquer`}</button>
        <button class="btn sm" data-act="copy-code" data-id="${p.id}" ${p.swaps.length ? '' : 'disabled'}>${ico('copy')}${t`Copier le code`}</button>
        <button class="btn sm" data-act="export-preset" data-id="${p.id}" title="${t`Exporter dans un fichier`}">${ico('download')}</button>
        <button class="btn sm ghost" data-act="delete-preset" data-id="${p.id}" title="${t`Supprimer`}">${ico('trash')}</button>
      </div></div>`;
  }).join('')}</div>`;
  applyVars(view);
}

// --------------------------------------------------------------- actions --
async function refreshStatus() {
  const { path } = state.status.game;
  [state.status, state.update] = await Promise.all([api.getStatus(), api.updateStatus()]);
  // Pictures the last folder did not have may be in this one.
  if (state.status.game.path !== path) for (const [id, url] of thumbs) if (!url) thumbs.delete(id);
  setSwapCount(state.status.swaps.length);
  renderGameCard();
  renderBanners();
}

function pickItem(id, paintKey = '', card = null) {
  const it = state.byId.get(id);
  if (!it) return;
  const slot = state.active === 'owned' || !state.owned ? 'owned' : 'target';
  if (slot === 'owned') {
    state.owned = it;
    state.target = state.target && state.target.Category === it.Category ? state.target : null;
    state.active = 'target';
    state.category = it.Category;
    state.query = '';
    $('#search').value = '';
    state.rarity = null;
    state.colour = '';
  } else {
    const paint = state.paints.find((p) => p.name === paintKey) || null;
    if (it.ID === state.owned.ID && !paint) return toast(t`C’est déjà l’item que tu possèdes. Choisis une de ses versions peintes, ou un autre item.`, 'err');
    // A painted version of the owned item itself is a paint, not a swap.
    state.target = it.ID === state.owned.ID ? null : it;
    state.paint = paint;
  }
  // The picture flies from its card to its slot.
  const fly = (el, name) => { if (el) el.style.viewTransitionName = name; };
  fly(card?.querySelector('.thumb'), 'picked');
  Promise.resolve(glide(() => {
    renderView();
    if (card) fly($(`.slot.${slot} .thumb-mini`), 'picked');
    if (state.owned && (state.target || state.paint)) $('#composer .go')?.focus({ preventScroll: true });
    else $('#search').focus({ preventScroll: true });
  })).finally(() => fly($(`.slot.${slot} .thumb-mini`), ''));
}

// The texts of index.html.
document.querySelectorAll('.nav-item > span:not([class]), #search-wrap .hint').forEach((el) => { el.textContent = t(el.textContent); });
document.querySelectorAll('.nav, #composer').forEach((el) => { el.ariaLabel = t(el.ariaLabel); });

const actions = {
  async detect(btn) {
    await withLoading(btn, async () => {
      const g = await api.detectGame();
      toast(g.valid ? t`Jeu trouvé (${t(SOURCE[g.source])}).` : t`Aucune installation trouvée. Choisis le dossier à la main.`, g.valid ? 'ok' : 'err');
    });
    await refreshStatus(); renderView();
  },
  async choose(btn) {
    await withLoading(btn, async () => { const g = await api.chooseGameDir(`${t`Dossier du jeu`} (TAGame\\CookedPCConsole)`); if (g?.valid) toast(t`Dossier du jeu enregistré.`); });
    await refreshStatus(); renderView();
  },
  async apply(btn) {
    const { owned, target, paint } = state;
    await withLoading(btn, async () => {
      await api.applySwap(owned.ID, target ? target.ID : null, paint);
      const what = `${owned.Product}${target ? ` → ${target.Product}` : ''}${paint ? ` (${paintLabel(paint)})` : ''}`;
      toast(t`${what}. Lance le jeu pour voir le résultat.`);
      state.owned = state.target = state.paint = null;
      state.active = 'owned';
    });
    await refreshStatus(); glide(renderView);
  },
  async revert(btn) {
    const row = btn.closest('.row-card');
    await withLoading(btn, async () => {
      await api.revertSwap(btn.dataset.id);
      state.ball = null;
      if (row) {
        row.classList.add('leaving');
        await new Promise((r) => setTimeout(r, 330));
      }
      toast(t`Fichier d’origine restauré.`);
    });
    await refreshStatus(); glide(renderView);
  },
  async 'restore-all'(btn) {
    const ok = await modal({ title: t`Tout restaurer ?`, text: t`Tous les fichiers d’origine seront remis en place depuis les sauvegardes. Ton jeu reviendra exactement à son état initial.`, confirm: t`Tout restaurer`, danger: true });
    if (!ok) return;
    await withLoading(btn, async () => { const c = await api.restoreAll(); state.ball = null; toast(`${plural(c, 'fichier restauré', 'fichiers restaurés')}.`); });
    await refreshStatus(); renderView();
  },
  async redo(btn) {
    await withLoading(btn, async () => {
      const [ok, errors] = await api.redoSwaps();
      if (ok) toast(`${plural(ok, 'swap refait', 'swaps refaits')}.`);
      errors.forEach((e) => toast(e, 'err'));
    });
    await refreshStatus(); glide(renderView);
  },
  async 'ball-pick'(btn) {
    await withLoading(btn, async () => { state.ballPick = await api.pickBallSkin(t`Texture du ballon`) || state.ballPick; });
    glide(renderView);
  },
  'ball-drop'() { state.ballPick = null; glide(renderView); },
  async 'decal-pick'(btn) {
    await withLoading(btn, async () => { state.decalPick = await api.pickDecal(null, t`Décal perso (le fichier .json)`) || state.decalPick; });
    glide(renderView);
  },
  'decal-drop'() { state.decalPick = null; glide(renderView); },
  async 'decal-apply'(btn) {
    const { bodyId, name } = state.decalPick;
    const field = $('#decal-owned');
    const wanted = norm(field.value.trim());
    const owned = state.items.find((i) => i.Category === 'decal' && i.CompatibleBodyId === bodyId && norm(i.Product) === wanted);
    if (!owned) { field.focus(); return toast(t`Choisis dans la liste un décal que tu possèdes sur cette voiture.`, 'err'); }
    await withLoading(btn, async () => {
      await api.applyDecal(owned.ID);
      state.decalPick = null;
      toast(t`« ${name} » s’affichera à la place de ${owned.Product}.`);
    });
    await refreshStatus(); glide(renderView);
  },
  async 'ball-skin'(btn) {
    await withLoading(btn, async () => { const r = await api.applyBallSkin(); state.ballPick = state.ball = null; toast(t`Texture « ${r.skin} » appliquée au ballon.`); });
    await refreshStatus(); glide(renderView);
  },
  async 'bar-reset'(btn) {
    const gauge = state.status.swaps.find((s) => s.owned.ID === -3);
    await withLoading(btn, async () => { await (gauge.skin ? api.applyGauge('', null, null) : api.revertSwap(gauge.id)); toast(t`Barre de boost remise à sa couleur d’origine.`); });
    await refreshStatus(); glide(renderView);
  },
  'fav-only'() { state.favOnly = !state.favOnly; $('#view').scrollTop = 0; glide(renderView); },
  async 'copy-code'(btn) {
    await withLoading(btn, async () => {
      const code = await api.presetCode(btn.dataset.id);
      await copy(code, t`Code copié. Colle-le à ton pote.`, t`Code du preset`);
    });
  },
  async 'paste-code'(btn) {
    const code = await modal({ title: t`Coller un code`, text: t`Colle le code reçu, de WRAP- jusqu’à la fin. Rien n’est appliqué : il devient un preset.`, input: 'WRAP-…', max: 100000, confirm: t`Ajouter` });
    if (!code) return;
    await withLoading(btn, async () => { const p = await api.importCode(code); toast(t`Preset « ${p.name} » ajouté.`); });
    state.presets = await api.listPresets(); glide(renderView);
  },
  async 'release-page'() { await api.openReleasePage(); },
  async discord() { await api.openDiscord(false); },
  async bug() {
    const report = await bugReport();
    if (!await modal({ title: t`Signaler un bug`, text: t`Wrap copie un rapport : version, Windows, swaps actifs et dernières erreurs, sans ton nom ni tes dossiers. Puis il ouvre le salon des bugs : crée un post, colle le rapport avec Ctrl+V et explique ce qui s’est passé.`, confirm: t`Copier et ouvrir Discord` })) return;
    await copy(report, t`Rapport copié. Colle-le dans Discord avec Ctrl+V.`, t`Rapport de bug`);
    await api.openDiscord(true);
  },
  async dismiss(btn) {
    await withLoading(btn, async () => { const n = await api.dismissChanges(); toast(t`${plural(n, 'swap oublié', 'swaps oubliés')}. Aucun fichier du jeu n’a été touché.`); });
    await refreshStatus(); renderView();
  },
  async 'same-car'() { state.sameCar = !state.sameCar; renderView(); },
  async 'open-backups'() { await api.openBackupDir(); if (isMock) toast('Ouvrirait le dossier des sauvegardes.'); },
  async 'save-preset'(btn) {
    const name = await modal({ title: t`Nouveau preset`, text: t`Donne un nom à ta config actuelle.`, input: t`Ex. : Garage du dimanche`, confirm: t`Sauvegarder` });
    if (!name) return;
    await withLoading(btn, async () => { await api.savePreset(name); toast(t`Preset « ${name} » sauvegardé.`); });
    state.presets = await api.listPresets(); renderView();
  },
  async 'apply-preset'(btn) {
    await withLoading(btn, async () => { const n = await api.applyPreset(btn.dataset.id); toast(`${plural(n, 'swap appliqué', 'swaps appliqués')}.`); });
    await refreshStatus(); renderView();
  },
  async 'export-preset'(btn) {
    await withLoading(btn, async () => { const p = await api.exportPreset(btn.dataset.id); if (p) toast(t`Exporté : ${p}`); });
  },
  async 'import-preset'(btn) {
    await withLoading(btn, async () => { const p = await api.importPreset(); if (p) toast(t`Preset « ${p.name} » importé.`); });
    state.presets = await api.listPresets(); renderView();
  },
  async 'delete-preset'(btn) {
    const p = state.presets.find((x) => x.id === btn.dataset.id);
    const ok = await modal({ title: t`Supprimer ce preset ?`, text: t`« ${p.name} » sera supprimé. Les swaps déjà appliqués ne changent pas.`, confirm: t`Supprimer`, danger: true });
    if (!ok) return;
    await api.deletePreset(p.id);
    state.presets = await api.listPresets(); renderView();
  },
};

// ---------------------------------------------------------------- events --
document.addEventListener('click', (e) => {
  const clear = e.target.closest('[data-clear]');
  if (clear) {
    e.stopPropagation();
    const k = clear.dataset.clear;
    state[k] = null;
    if (k === 'owned') state.target = null;
    state.paint = null;
    state.active = k;
    return glide(renderView);
  }
  const fav = e.target.closest('[data-fav]');
  if (fav) return toggleFav(fav);
  const act = e.target.closest('[data-act]');
  if (act && !act.disabled) return actions[act.dataset.act]?.(act);
  const cat = e.target.closest('[data-cat]');
  if (cat) {
    const from = placeInMenu();
    state.view = 'catalog'; state.category = cat.dataset.cat; state.rarity = null;
    return glide(() => { $('#view').scrollTop = 0; renderView(); }, placeInMenu() - from);
  }
  const view = e.target.closest('[data-view]');
  if (view) {
    const from = placeInMenu();
    state.view = view.dataset.view;
    return glide(() => { $('#view').scrollTop = 0; renderView(); }, placeInMenu() - from);
  }
  if (e.target.closest('#search-wrap')) return;
  const slot = e.target.closest('[data-slot]');
  if (slot) {
    if (slot.dataset.slot === 'target' && !state.owned) return;
    state.active = slot.dataset.slot; state.view = 'catalog';
    if (state.active === 'owned') state.category = state.owned?.Category || state.category;
    return glide(renderView);
  }
  const sw = e.target.closest('button[data-paint]');
  if (sw) {
    state.paint = sw.dataset.paint === '' ? null : state.paints[Number(sw.dataset.paint)];
    return glide(renderComposer);
  }
  const pref = e.target.closest('button[data-pref]');
  if (pref) {
    const change = () => {
      setPref(pref.dataset.pref, pref.dataset.value);
      pref.parentElement.querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', b === pref));
      movePill(pref.parentElement);
    };
    if (pref.dataset.pref === 'theme') return reveal(change, e.clientX, e.clientY);
    if (pref.dataset.pref === 'accent') return wave(change, pref, pref.dataset.rc);
    return change();
  }
  const r = e.target.closest('[data-rarity]');
  if (r) { state.rarity = r.dataset.rarity || null; return glide(renderView); }
  const card = e.target.closest('.card[data-id]');
  if (card) pickItem(Number(card.dataset.id), card.dataset.paintName, card);
});

document.addEventListener('change', (e) => {
  if (e.target.id === 'colour-select') { state.colour = e.target.value; glide(renderView); }
  if (e.target.id === 'rarity-select') { state.rarity = e.target.value || null; glide(renderView); }
  if (e.target.dataset.pref) setPref(e.target.dataset.pref, e.target.checked);
  // Every text is read once, at the start: open the page again, on this view.
  if (e.target.id === 'lang-select') { prefs.set('lang', e.target.value); location.hash = 'settings'; location.reload(); }
  if (e.target.id === 'same-car') { setPref('sameCar', e.target.checked); glide(renderView); }
  if (e.target.id === 'decal-which') {
    const kept = $('#decal-owned').value;
    api.pickDecal(Number(e.target.value), '').then((d) => { state.decalPick = d; renderView(); $('#decal-owned').value = kept; }).catch((x) => toast(String(x?.message || x), 'err'));
  }
  if (e.target.id === 'bar-color') {
    const rgb = rgbOf(e.target.value);
    withLoading(e.target.parentElement, async () => { await api.applyGauge('', null, rgb); toast(t`Barre de boost à ta couleur.`); })
      .then(refreshStatus).then(() => glide(renderView));
  }
  if (e.target.id === 'gauge-file' && e.target.files[0]) {
    const [file] = e.target.files;
    const name = file.name.replace(/\.[^.]+$/, '');
    withLoading(e.target.parentElement, async () => { await api.applyGauge(name, await toPng(file), state.status.swaps.find((s) => s.owned.ID === -3)?.paint?.rgb || null); toast(t`Logo « ${name} » placé dans la jauge.`); })
      .then(refreshStatus).then(() => glide(renderView));
  }
  if (e.target.id === 'paint-custom') {
    const v = e.target.value;
    state.paint = { name: 'Custom', rgb: rgbOf(v) };
    renderComposer();
  }
});

document.addEventListener('submit', async (e) => {
  if (e.target.id !== 'title-form') return;
  e.preventDefault();
  const custom = $('#title-custom').value;
  const color = rgbOf($('#title-color').value);
  await withLoading($('button[type=submit]', e.target), async () => { await api.applyTitle($('#title-owned').value, custom, color); toast(t`Titre « ${custom.trim().toUpperCase()} » appliqué. Lance le jeu pour le voir.`); });
  await refreshStatus(); glide(renderView);
});

document.addEventListener('input', (e) => { if (['title-custom', 'title-color'].includes(e.target.id)) previewTitle(); if (e.target.id === 'bar-color') previewBar(); });

let searchTimer;
$('#search').addEventListener('input', (e) => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => { state.query = e.target.value; state.view = 'catalog'; glide(renderView); }, 90);
});

document.addEventListener('keydown', (e) => {
  if ((e.key === 'Enter' || e.key === ' ') && e.target.matches?.('.slot')) { e.preventDefault(); e.target.click(); }
  if (e.key.toLowerCase() === 'f' && !e.ctrlKey && !e.metaKey && e.target.matches?.('.card')) toggleFav($('.fav', e.target));
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); $('#search').focus(); $('#search').select(); }
  if (e.key === 'Escape' && !$('#modal-root').firstChild && (state.owned || state.target)) {
    state.owned = state.target = state.paint = null; state.active = 'owned'; glide(renderView);
  }
});

// The app opens once: the menu falls into place line by line.
function intro() {
  if (calm()) return;
  const app = $('.app');
  document.querySelectorAll('.sidebar .nav-item').forEach((el, i) => el.style.setProperty('--i', i));
  app.classList.add('intro');
  setTimeout(() => app.classList.remove('intro'), 1500);
}

// An action that fails outside `withLoading` says so too.
addEventListener('unhandledrejection', (e) => { if (!(e.reason instanceof DOMException)) toast(String(e.reason?.message || e.reason), 'err'); });

// ------------------------------------------------------------------ boot --
async function boot() {
  hydrateIcons();
  if (location.hash === '#settings') { state.view = 'settings'; history.replaceState(null, '', location.pathname + location.search); }
  tellTheme();
  const [items, status, presets, paints] = await Promise.all([api.listItems(), api.getStatus(), api.listPresets(), api.listPaints()]);
  state.paints = paints;
  state.items = items.map((i) => ({ ...i, _key: norm(`${i.Product} ${i.CompatibleBodyName || ''} ${i.AssetPackage}`) }));
  state.items.forEach((i) => state.byId.set(i.ID, i));
  state.counts = { all: state.items.length };
  for (const i of state.items) state.counts[i.Category] = (state.counts[i.Category] || 0) + 1;
  state.status = status;
  state.update = await api.updateStatus();
  state.presets = presets;
  setSwapCount(status.swaps.length);
  renderGameCard();
  renderBanners();
  renderView();
  intro();
  if (isMock) demoFromUrl();
  // The game can be started or closed at any time; keep the lock state fresh.
  // One look at a time, none while the window is minimised.
  const watch = async () => {
    const seen = () => JSON.stringify([state.status.gameRunning, state.status.changedFiles]);
    const before = seen();
    if (!document.hidden) await refreshStatus().catch(() => {});
    if (before !== seen()) renderComposer();
    setTimeout(watch, 3000);
  };
  setTimeout(watch, 3000);
}

// Browser preview only (never inside the app): ?view=swaps|presets and
// ?pick=<ownedId>,<targetId> set up a screen for screenshots.
function demoFromUrl() {
  const q = new URLSearchParams(location.search);
  const [owned, target] = (q.get('pick') || '').split(',').map(Number);
  if (owned) pickItem(owned);
  if (target) pickItem(target);
  if (q.get('view')) { state.view = q.get('view'); renderView(); }
}

boot().catch((e) => {
  console.error(e);
  $('#view').innerHTML = `<div class="empty">${ico('alert')}<h3>${t`Impossible de démarrer`}</h3><div>${esc(tError(e?.message || e))}</div></div>`;
});

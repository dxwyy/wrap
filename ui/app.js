import { api, isMock } from './api.js';
import { icons } from './icons.js';

// ------------------------------------------------------------- constants --
const CATEGORIES = [
  { id: 'all', label: 'Tout' },
  { id: 'wheels', label: 'Roues' },
  { id: 'boost', label: 'Boosts' },
  { id: 'goal_explosion', label: 'Goal explosions' },
  { id: 'trail', label: 'Trails' },
  { id: 'antenna', label: 'Antennes' },
  { id: 'topper', label: 'Toppers' },
  { id: 'decal', label: 'Décals' },
];
const CAT = Object.fromEntries(CATEGORIES.map((c) => [c.id, c]));

// Light tints so the rarity label stays readable on the dark tiles.
const RARITY = {
  Common: { label: 'Commun', color: '#c6cad8' },
  Uncommon: { label: 'Peu commun', color: '#8ee6a8' },
  Rare: { label: 'Rare', color: '#8db4ff' },
  VeryRare: { label: 'Très rare', color: '#b9a2ff' },
  Import: { label: 'Import', color: '#ff8f8f' },
  Exotic: { label: 'Exotique', color: '#f8d65a' },
  BlackMarket: { label: 'Black Market', color: '#f58ac9' },
  Limited: { label: 'Limité', color: '#ffa766' },
  Legacy: { label: 'Legacy', color: '#4fe0c8' },
  Premium: { label: 'Premium', color: '#5ee0a0' },
};
const rarity = (q) => RARITY[q] || { label: q || '—', color: '#9ca3af' };

const PAGE = 96;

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
  sameCar: true,
  owned: null,
  target: null,
  paint: null,
  paints: [],
  active: 'owned',
  results: [],
  rendered: 0,
};

// --------------------------------------------------------------- helpers --
const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const ico = (name) => `<span class="nav-icon" data-icon="${name}">${icons[name] || ''}</span>`;
const norm = (s) => String(s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
const plural = (n, one, many) => `${n.toLocaleString('fr-FR')} ${n > 1 ? many : one}`;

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
  if (s < 60) return "à l'instant";
  const m = Math.round(s / 60); if (m < 60) return `il y a ${m} min`;
  const h = Math.round(m / 60); if (h < 24) return `il y a ${h} h`;
  return `il y a ${Math.round(h / 24)} j`;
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

function computeResults() {
  const tokens = norm(state.query).split(/\s+/).filter(Boolean);
  let list = state.items;
  if (state.category !== 'all') list = list.filter((i) => i.Category === state.category);
  if (state.rarity) list = list.filter((i) => i.Quality === state.rarity);
  if (state.active === 'target' && state.owned && state.owned.Category === 'decal' && state.sameCar && state.owned.CompatibleBodyId != null) {
    list = list.filter((i) => i.CompatibleBodyId === state.owned.CompatibleBodyId);
  }
  if (tokens.length) {
    const scored = [];
    for (const it of list) {
      const s = fuzzyScore(tokens, it._key);
      if (s >= 0) scored.push([s, it]);
    }
    scored.sort((a, b) => b[0] - a[0] || a[1].Product.localeCompare(b[1].Product));
    list = scored.map((x) => x[1]);
  }
  state.results = list;
  state.rendered = 0;
}

// ---------------------------------------------------------------- toasts --
function toast(msg, kind = 'ok') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = `${ico(kind === 'ok' ? 'check' : 'alert')}<div>${esc(msg)}</div>`;
  $('#toasts').append(el);
  setTimeout(() => { el.classList.add('out'); setTimeout(() => el.remove(), 300); }, kind === 'ok' ? 3200 : 5200);
}

function modal({ title, text, input, confirm = 'Confirmer', danger = false }) {
  return new Promise((resolve) => {
    const root = $('#modal-root');
    root.innerHTML = `
      <div class="modal-bg"><div class="modal" role="dialog" aria-modal="true">
        <h3>${esc(title)}</h3>${text ? `<p>${esc(text)}</p>` : ''}
        ${input ? `<input id="modal-input" placeholder="${esc(input)}" maxlength="60">` : ''}
        <div class="actions">
          <button class="btn ghost" data-a="cancel">Annuler</button>
          <button class="btn ${danger ? 'danger' : 'primary'}" data-a="ok">${esc(confirm)}</button>
        </div>
      </div></div>`;
    const inp = $('#modal-input');
    (inp || root.querySelector('[data-a="ok"]')).focus();
    const done = (v) => { root.innerHTML = ''; document.removeEventListener('keydown', onKey); resolve(v); };
    const ok = () => {
      if (inp && !inp.value.trim()) { inp.focus(); return; }
      done(inp ? inp.value.trim() : true);
    };
    const onKey = (e) => { if (e.key === 'Escape') done(null); if (e.key === 'Enter') ok(); };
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

// -------------------------------------------------------------- sidebar --
function renderNav() {
  $('#nav-categories').innerHTML = CATEGORIES.map((c) => `
    <button class="nav-item ${state.view === 'catalog' && state.category === c.id ? 'active' : ''}" data-cat="${c.id}">
      ${ico(c.id)}<span>${c.label}</span><span class="count">${(state.counts[c.id] || 0).toLocaleString('fr-FR')}</span>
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
  const label = !game.valid ? 'Jeu introuvable' : gameRunning ? 'Jeu lancé' : 'Prêt à modifier';
  setHtml($('#game-card'), `
    <div class="row"><span class="dot ${dot}"></span><span class="src">${label}</span></div>
    ${game.valid ? `<div class="label">${SOURCE[game.source] || ''}</div>` : ''}
    ${game.valid ? `<div class="path" title="${esc(game.path)}">${esc(game.path)}</div>` : '<div class="label">Indique le dossier CookedPCConsole du jeu.</div>'}
    <div class="actions">
      <button class="btn xs" data-act="detect">Détecter</button>
      <button class="btn xs" data-act="choose">${ico('folder')}Choisir…</button>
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
  if (gameRunning) {
    out.push(`<div class="banner info">${ico('play')}<div class="txt"><strong>Le jeu est lancé</strong>
      <span class="sub">Tu peux quand même modifier tes items. Un changement se voit quand le jeu recharge l'item : en relançant une partie ou en redémarrant le jeu.</span></div></div>`);
  }
  if (!game.valid) {
    out.push(`<div class="banner warn">${ico('folder')}<div class="txt"><strong>Dossier du jeu introuvable</strong>
      <span class="sub">Lance la détection automatique (Epic et Steam) ou choisis le dossier à la main.</span></div>
      <button class="btn sm" data-act="detect">Détecter</button><button class="btn sm primary" data-act="choose">Choisir…</button></div>`);
  }
  if (changedFiles?.length) {
    out.push(`<div class="banner warn">${ico('restore')}<div class="txt"><strong>Mise à jour du jeu détectée</strong>
      <span class="sub">${changedFiles.length > 1 ? `${changedFiles.length} fichiers swappés ont été remplacés` : '1 fichier swappé a été remplacé'} par le jeu (mise à jour ou réparation). Ces swaps ne sont plus actifs ; tes anciennes sauvegardes ne seront jamais remises par-dessus.</span></div>
      <button class="btn sm ghost" data-act="dismiss">Oublier ces swaps</button><button class="btn sm primary" data-act="restore-all">Tout restaurer</button></div>`);
  }
  setHtml($('#banners'), out.join(''));
}

// ------------------------------------------------------------- composer --
function slotHtml(kind) {
  const it = state[kind];
  const active = state.view === 'catalog' && state.active === kind;
  const step = kind === 'owned' ? 'Je possède' : 'À voir à la place';
  const hint = kind === 'owned' ? 'Choisis un item de ton inventaire' : state.owned ? `Choisis un item « ${CAT[state.owned.Category].label} »` : "Choisis d'abord ton item";
  if (!it) {
    return `<button class="slot ${kind} ${active ? 'active' : ''}" data-slot="${kind}">
      <span class="thumb-mini blank">${ico(kind === 'owned' ? 'plus' : 'swap')}</span>
      <span><div class="step">${step}</div><div class="hint">${hint}</div></span></button>`;
  }
  const r = rarity(it.Quality);
  return `<button class="slot ${kind} filled ${active ? 'active' : ''}" data-slot="${kind}">
    <span class="thumb-mini ${thumbs.get(it.ID) ? 'has-img' : ''}" data-rc="${r.color}" data-thumb="${it.ID}">${thumbInner(it)}</span>
    <span><div class="step">${step}</div><div class="name">${esc(it.Product)}</div>
    <div class="hint">${it.Category === 'decal' && it.CompatibleBodyName ? `Pour ${esc(it.CompatibleBodyName)}` : CAT[it.Category].label}</div></span>
    <span class="clear" role="button" aria-label="Retirer" data-clear="${kind}">${icons.x}</span></button>`;
}

const hex = (rgb) => '#' + rgb.map((v) => v.toString(16).padStart(2, '0')).join('');

// Paint: recolours what you will see (the owned item, or the item shown
// instead). Applied with or without a swap.
// Swatches in palette order: neutrals first, then the colour wheel.
const PAINT_ORDER = ['Titanium White', 'Grey', 'Black', 'Crimson', 'Orange', 'Saffron', 'Lime', 'Forest Green', 'Sky Blue', 'Cobalt', 'Purple', 'Pink', 'Burnt Sienna'];
const NEUTRALS = 3;
const isLight = (rgb) => 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2] > 150;
const paintLabel = (p) => (p.name === 'Custom' ? hex(p.rgb).toUpperCase() : p.name);

function paintRowHtml() {
  if (!state.owned) return '';
  const cur = state.paint;
  const isCustom = cur && cur.name === 'Custom';
  const ordered = state.paints
    .map((p, i) => ({ p, i }))
    .sort((a, b) => PAINT_ORDER.indexOf(a.p.name) - PAINT_ORDER.indexOf(b.p.name));
  const chip = ({ p, i }) => {
    const on = cur && cur.name === p.name;
    return `<button class="swatch ${on ? 'on' : ''} ${isLight(p.rgb) ? 'light' : ''}" data-paint="${i}" data-rc="${hex(p.rgb)}" title="${esc(p.name)}" aria-label="${esc(p.name)}" aria-pressed="${!!on}">${on ? icons.check : ''}</button>`;
  };
  return `<div class="paint-row">
    <span class="paint-label">Couleur de <strong>${esc((state.target || state.owned).Product)}</strong></span>
    <div class="palette" role="group" aria-label="Peinture">
      <button class="paint-origin ${!cur ? 'on' : ''}" data-paint="" aria-pressed="${!cur}">D'origine</button>
      <span class="palette-sep"></span>
      ${ordered.slice(0, NEUTRALS).map(chip).join('')}
      <span class="palette-sep"></span>
      ${ordered.slice(NEUTRALS).map(chip).join('')}
      <span class="palette-sep"></span>
      <label class="paint-custom ${isCustom ? 'on' : ''}" title="Choisir n'importe quelle couleur" ${isCustom ? `data-rc="${hex(cur.rgb)}"` : ''}>
        <span class="ring">${isCustom ? '' : icons.plus}</span>Perso
        <input type="color" id="paint-custom" value="${isCustom ? hex(cur.rgb) : '#f26cb4'}" aria-label="Couleur personnalisée">
      </label>
    </div>
    <span class="paint-current ${cur ? '' : 'none'}" ${cur ? `data-rc="${hex(cur.rgb)}"` : ''}><span class="dot"></span>${cur ? esc(paintLabel(cur)) : 'Couleur du jeu'}</span>
  </div>`;
}

function renderComposer() {
  const el = $('#composer');
  const ready = !!(state.owned && (state.target || state.paint));
  const blocked = !state.status.game.valid;
  el.hidden = state.view !== 'catalog';
  el.classList.toggle('ready', ready);
  el.innerHTML = `${slotHtml('owned')}<span class="link">${ico('arrow')}</span>${slotHtml('target')}
    <button class="btn primary go" data-act="apply" ${ready && !blocked ? '' : 'disabled'}>${ico('swap')}Appliquer</button>
    ${paintRowHtml()}`;
  applyVars(el);
}

// ----------------------------------------------------------------- views --
function renderView() {
  // Park the search box outside the view before the view is rebuilt.
  $('.topbar').append($('#search-wrap'));
  renderNav();
  renderComposer();
  const v = state.view;
  if (v === 'catalog') return renderCatalog();
  if (v === 'swaps') return renderSwaps();
  if (v === 'presets') return renderPresets();
}

function setTitle(title, sub) {
  $('#view-title').textContent = title;
  $('#view-sub').textContent = sub;
}

function renderCatalog() {
  const cat = CAT[state.category];
  const picking = state.active === 'target' && state.owned;
  setTitle(cat.label, picking
    ? `Choisis ce que tu veux voir à la place de « ${state.owned.Product} ».`
    : 'Choisis un item que tu possèdes, puis celui que tu veux voir à sa place.');
  $('#search-wrap').hidden = false;

  const rarities = [...new Set(state.items.filter((i) => state.category === 'all' || i.Category === state.category).map((i) => i.Quality))]
    .filter(Boolean).sort((a, b) => Object.keys(RARITY).indexOf(a) - Object.keys(RARITY).indexOf(b));
  const decalPick = picking && state.owned.Category === 'decal' && state.owned.CompatibleBodyName;

  computeResults();
  const view = $('#view');
  view.innerHTML = `
    <div class="toolbar">
      <select class="select" id="rarity-select" aria-label="Rareté">
        <option value="">Toutes les raretés</option>
        ${rarities.map((q) => `<option value="${q}" ${state.rarity === q ? 'selected' : ''}>${rarity(q).label}</option>`).join('')}
      </select>
      ${decalPick ? `<label class="toggle"><input type="checkbox" id="same-car" ${state.sameCar ? 'checked' : ''}>Seulement pour ${esc(state.owned.CompatibleBodyName)}</label>` : ''}
      <span class="spacer"></span>
      <span class="result-count">${plural(state.results.length, 'item', 'items')}</span>
    </div>
    <div class="grid" id="grid"></div>
    <div class="sentinel" id="sentinel"></div>`;
  // The search box sits right above the items (moved, so it keeps focus and text).
  view.querySelector('.toolbar').prepend($('#search-wrap'));
  if (!state.results.length) {
    $('#grid').outerHTML = `<div class="empty">${ico('search')}<h3>Aucun item ne correspond</h3><div>Essaie un autre mot ou une autre catégorie.</div></div>`;
    return;
  }
  appendCards();
  observeSentinel();
}

function cardHtml(it, i) {
  const r = rarity(it.Quality);
  const sel = state.owned?.ID === it.ID ? 'sel-owned' : state.target?.ID === it.ID ? 'sel-target' : '';
  const dim = state.active === 'target' && state.owned && it.Category !== state.owned.Category ? 'dim' : '';
  const swapped = state.status.swaps.find((s) => s.owned.ID === it.ID);
  const tag = sel === 'sel-owned' ? '<span class="tag owned">Possédé</span>'
    : sel === 'sel-target' ? '<span class="tag target">À voir</span>'
    : swapped ? `<span class="tag swapped" title="Remplacé par ${esc(swapped.target.Product)}">Swappé</span>` : '';
  return `<button class="card ${sel} ${dim}" data-id="${it.ID}" data-rc="${r.color}">
    ${tag}<div class="thumb ${thumbs.get(it.ID) ? 'has-img' : ''}" data-thumb="${it.ID}">${thumbInner(it)}</div>
    <div class="name" title="${esc(it.Product)}">${esc(it.Product)}</div>
    <div class="meta"><span class="rdot" data-bg="${r.color}"></span>${r.label}${it.Category === 'decal' && it.CompatibleBodyName ? `<span class="car">${esc(it.CompatibleBodyName)}</span>` : state.category === 'all' ? `<span class="car">${CAT[it.Category].label}</span>` : ''}</div>
  </button>`;
}

function appendCards() {
  const grid = $('#grid');
  if (!grid) return;
  const next = state.results.slice(state.rendered, state.rendered + PAGE);
  if (!next.length) return;
  const tmp = document.createElement('div');
  tmp.innerHTML = next.map((it, k) => cardHtml(it, state.rendered + k)).join('');
  applyVars(tmp);
  grid.append(...tmp.children);
  state.rendered += next.length;
  wantThumbs(next.map((it) => it.ID));
}

let io;
function observeSentinel() {
  io?.disconnect();
  io = new IntersectionObserver((entries) => { if (entries.some((e) => e.isIntersecting)) appendCards(); }, { root: $('#view'), rootMargin: '600px' });
  io.observe($('#sentinel'));
}

function renderSwaps() {
  const { swaps, changedFiles } = state.status;
  setTitle('Swaps actifs', swaps.length
    ? `${plural(swaps.length, 'swap appliqué', 'swaps appliqués')}. Chaque fichier d'origine est sauvegardé avec son empreinte SHA-256.`
    : 'Rien de modifié pour le moment. Le jeu est dans son état d’origine.');
  $('#search-wrap').hidden = true;
  const blocked = false;
  const view = $('#view');
  if (!swaps.length) {
    view.innerHTML = `<div class="empty">${ico('layers')}<h3>Aucun swap actif</h3><div>Va dans le catalogue pour créer ton premier swap.</div>
      <button class="btn primary" data-cat="all">Ouvrir le catalogue</button></div>`;
    return;
  }
  view.innerHTML = `
    <div class="section-head">
      <button class="btn sm" data-act="open-backups">${ico('folder')}Dossier des sauvegardes</button>
      <span class="spacer"></span>
      <button class="btn sm danger" data-act="restore-all" ${blocked ? 'disabled' : ''}>${ico('restore')}Tout restaurer</button>
    </div>
    <div class="list">${swaps.map((s, i) => {
      const changed = changedFiles.includes(s.file);
      return `<div class="row-card" data-swap="${s.id}">
        <div class="pill-item">${thumbMini(s.owned)}<div><div class="n">${esc(s.owned.Product)}</div><div class="s">${CAT[s.owned.Category].label}</div></div></div>
        <span class="arrow">${icons.arrow}</span>
        <div class="pill-item">${thumbMini(s.target)}<div><div class="n">${esc(s.target.Product)}${s.paint ? ` <span class="paint-chip"><span class="rdot" data-bg="${hex(s.paint.rgb)}"></span>${esc(s.paint.name === 'Custom' ? hex(s.paint.rgb) : s.paint.name)}</span>` : ''}</div><div class="s">${esc(s.file)}</div></div></div>
        <div class="end">
          <span class="status ${changed ? 'changed' : ''}">${changed ? ico('alert') + 'Remplacé par une mise à jour' : relTime(s.appliedAt)}</span>
          <button class="btn sm" data-act="revert" data-id="${s.id}" ${blocked ? 'disabled' : ''}>${ico('undo')}Annuler</button>
        </div></div>`;
    }).join('')}</div>`;
  paintMinis(view);
  wantThumbs(swaps.flatMap((s) => [s.owned.ID, s.target.ID]));
}

function paintMinis(root) {
  applyVars(root);
}

function renderPresets() {
  setTitle('Presets', 'Sauvegarde un ensemble de swaps, réapplique-le en un clic, partage-le en JSON.');
  $('#search-wrap').hidden = true;
  const view = $('#view');
  const head = `<div class="section-head">
      <button class="btn sm primary" data-act="save-preset" ${state.status.swaps.length ? '' : 'disabled'}>${ico('plus')}Sauvegarder les swaps actuels</button>
      <button class="btn sm" data-act="import-preset">${ico('upload')}Importer un JSON</button>
    </div>`;
  if (!state.presets.length) {
    view.innerHTML = head + `<div class="empty">${ico('bookmark')}<h3>Aucun preset</h3><div>Applique quelques swaps, puis sauvegarde-les ici.</div></div>`;
    return;
  }
  const blocked = !state.status.game.valid;
  view.innerHTML = head + `<div class="list">${state.presets.map((p, i) => {
    const names = p.swaps.slice(0, 6).map((s) => state.byId.get(s.targetId)?.Product).filter(Boolean);
    return `<div class="preset">
      <div><div class="n">${esc(p.name)}</div><div class="s">${plural(p.swaps.length, 'swap', 'swaps')}, créé ${relTime(p.createdAt)}</div>
        <div class="chips">${names.map((n) => `<span class="mini-chip">${esc(n)}</span>`).join('')}${p.swaps.length > 6 ? `<span class="mini-chip">+${p.swaps.length - 6}</span>` : ''}</div></div>
      <div class="end">
        <button class="btn sm primary" data-act="apply-preset" data-id="${p.id}" ${blocked || !p.swaps.length ? 'disabled' : ''}>${ico('play')}Appliquer</button>
        <button class="btn sm" data-act="export-preset" data-id="${p.id}" title="Exporter en JSON">${ico('download')}</button>
        <button class="btn sm ghost" data-act="delete-preset" data-id="${p.id}" title="Supprimer">${ico('trash')}</button>
      </div></div>`;
  }).join('')}</div>`;
  applyVars(view);
}

// --------------------------------------------------------------- actions --
async function refreshStatus() {
  state.status = await api.getStatus();
  setSwapCount(state.status.swaps.length);
  renderGameCard();
  renderBanners();
}

function pickItem(id) {
  const it = state.byId.get(id);
  if (!it) return;
  if (state.active === 'owned' || !state.owned) {
    state.owned = it;
    state.target = state.target && state.target.Category === it.Category ? state.target : null;
    state.active = 'target';
    state.category = it.Category;
    state.query = '';
    $('#search').value = '';
    state.rarity = null;
  } else {
    if (it.ID === state.owned.ID) return toast("C'est déjà l'item que tu possèdes.", 'err');
    state.target = it;
  }
  renderView();
  if (state.owned && state.target) $('#composer .go')?.focus({ preventScroll: true });
}

const actions = {
  async detect(btn) {
    await withLoading(btn, async () => {
      const g = await api.detectGame();
      toast(g.valid ? `Jeu trouvé (${SOURCE[g.source]}).` : 'Aucune installation trouvée. Choisis le dossier à la main.', g.valid ? 'ok' : 'err');
    });
    await refreshStatus(); renderView();
  },
  async choose(btn) {
    await withLoading(btn, async () => { const g = await api.chooseGameDir(); if (g?.valid) toast('Dossier du jeu enregistré.'); });
    await refreshStatus(); renderView();
  },
  async apply(btn) {
    const { owned, target, paint } = state;
    await withLoading(btn, async () => {
      await api.applySwap(owned.ID, target ? target.ID : null, paint);
      const colour = paint ? (paint.name === 'Custom' ? 'couleur perso' : paint.name) : '';
      const what = target ? `${owned.Product} → ${target.Product}${paint ? ` en ${colour}` : ''}` : `${owned.Product} peint en ${colour}`;
      toast(`${what}. Lance le jeu pour voir le résultat.`);
      state.owned = state.target = state.paint = null;
      state.active = 'owned';
    });
    await refreshStatus(); renderView();
  },
  async revert(btn) {
    const row = btn.closest('.row-card');
    await withLoading(btn, async () => {
      await api.revertSwap(btn.dataset.id);
      row.classList.add('leaving');
      await new Promise((r) => setTimeout(r, 330));
      toast('Fichier d’origine restauré.');
    });
    await refreshStatus(); renderView();
  },
  async 'restore-all'(btn) {
    const n = state.status.swaps.length;
    const ok = await modal({ title: 'Tout restaurer ?', text: `Les ${plural(n, 'fichier', 'fichiers')} d'origine seront remis en place depuis les sauvegardes. Ton jeu reviendra exactement à son état initial.`, confirm: 'Tout restaurer', danger: true });
    if (!ok) return;
    await withLoading(btn, async () => { const c = await api.restoreAll(); toast(`${plural(c, 'fichier restauré', 'fichiers restaurés')}.`); });
    await refreshStatus(); renderView();
  },
  async dismiss(btn) {
    await withLoading(btn, async () => { const n = await api.dismissChanges(); toast(`${plural(n, 'swap oublié', 'swaps oubliés')}. Aucun fichier du jeu n'a été touché.`); });
    await refreshStatus(); renderView();
  },
  async 'same-car'() { state.sameCar = !state.sameCar; renderView(); },
  async 'open-backups'() { await api.openBackupDir(); if (isMock) toast('Ouvrirait le dossier des sauvegardes.'); },
  async 'save-preset'(btn) {
    const name = await modal({ title: 'Nouveau preset', text: 'Donne un nom à ta config actuelle.', input: 'Ex. : Garage du dimanche', confirm: 'Sauvegarder' });
    if (!name) return;
    await withLoading(btn, async () => { await api.savePreset(name); toast(`Preset « ${name} » sauvegardé.`); });
    state.presets = await api.listPresets(); renderView();
  },
  async 'apply-preset'(btn) {
    await withLoading(btn, async () => { const n = await api.applyPreset(btn.dataset.id); toast(`${plural(n, 'swap appliqué', 'swaps appliqués')}.`); });
    await refreshStatus(); renderView();
  },
  async 'export-preset'(btn) {
    await withLoading(btn, async () => { const p = await api.exportPreset(btn.dataset.id); if (p) toast(`Exporté : ${p}`); });
  },
  async 'import-preset'(btn) {
    await withLoading(btn, async () => { const p = await api.importPreset(); if (p) toast(`Preset « ${p.name} » importé.`); });
    state.presets = await api.listPresets(); renderView();
  },
  async 'delete-preset'(btn) {
    const p = state.presets.find((x) => x.id === btn.dataset.id);
    const ok = await modal({ title: 'Supprimer ce preset ?', text: `« ${p.name} » sera supprimé. Les swaps déjà appliqués ne changent pas.`, confirm: 'Supprimer', danger: true });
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
    if (k === 'owned') { state.target = null; }
    state.active = k;
    return renderView();
  }
  const act = e.target.closest('[data-act]');
  if (act && !act.disabled) return actions[act.dataset.act]?.(act);
  const cat = e.target.closest('[data-cat]');
  if (cat) {
    state.view = 'catalog'; state.category = cat.dataset.cat; state.rarity = null;
    $('#view').scrollTop = 0;
    return renderView();
  }
  const view = e.target.closest('[data-view]');
  if (view) { state.view = view.dataset.view; $('#view').scrollTop = 0; return renderView(); }
  const slot = e.target.closest('[data-slot]');
  if (slot) {
    if (slot.dataset.slot === 'target' && !state.owned) return;
    state.active = slot.dataset.slot; state.view = 'catalog';
    if (state.active === 'owned') state.category = state.owned?.Category || state.category;
    return renderView();
  }
  const sw = e.target.closest('button[data-paint]');
  if (sw) {
    state.paint = sw.dataset.paint === '' ? null : state.paints[Number(sw.dataset.paint)];
    return renderComposer();
  }
  const r = e.target.closest('[data-rarity]');
  if (r) { state.rarity = r.dataset.rarity || null; return renderView(); }
  const card = e.target.closest('.card[data-id]');
  if (card) pickItem(Number(card.dataset.id));
});

document.addEventListener('change', (e) => {
  if (e.target.id === 'rarity-select') { state.rarity = e.target.value || null; renderView(); }
  if (e.target.id === 'same-car') { state.sameCar = e.target.checked; renderView(); }
  if (e.target.id === 'paint-custom') {
    const v = e.target.value;
    state.paint = { name: 'Custom', rgb: [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16)) };
    renderComposer();
  }
});

let searchTimer;
$('#search').addEventListener('input', (e) => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => { state.query = e.target.value; state.view = 'catalog'; renderView(); }, 90);
});

document.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); $('#search').focus(); $('#search').select(); }
  if (e.key === 'Escape' && !$('#modal-root').firstChild && (state.owned || state.target)) {
    state.owned = state.target = state.paint = null; state.active = 'owned'; renderView();
  }
});

// ------------------------------------------------------------------ boot --
async function boot() {
  hydrateIcons();
  const [items, status, presets, paints] = await Promise.all([api.listItems(), api.getStatus(), api.listPresets(), api.listPaints()]);
  state.paints = paints;
  state.items = items.map((i) => ({ ...i, _key: norm(`${i.Product} ${i.CompatibleBodyName || ''} ${i.AssetPackage}`) }));
  state.items.forEach((i) => state.byId.set(i.ID, i));
  state.counts = { all: state.items.length };
  for (const i of state.items) state.counts[i.Category] = (state.counts[i.Category] || 0) + 1;
  state.status = status;
  state.presets = presets;
  setSwapCount(status.swaps.length);
  renderGameCard();
  renderBanners();
  renderView();
  if (isMock) demoFromUrl();
  // The game can be started or closed at any time; keep the lock state fresh.
  setInterval(async () => {
    const before = JSON.stringify([state.status.gameRunning, state.status.changedFiles]);
    await refreshStatus();
    if (before !== JSON.stringify([state.status.gameRunning, state.status.changedFiles])) renderComposer();
  }, 3000);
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
  $('#view').innerHTML = `<div class="empty">${ico('alert')}<h3>Impossible de démarrer</h3><div>${esc(e?.message || e)}</div></div>`;
});

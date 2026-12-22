// Thin bridge to the Rust backend. When the page runs outside Tauri (plain
// browser, for UI work on any OS), an in-memory mock answers instead, so the
// interface can be built and tested without the game or Windows.

const tauri = window.__TAURI__;

async function call(cmd, args = {}) {
  return tauri.core.invoke(cmd, args);
}

export const isMock = !tauri;

const real = {
  getStatus: () => call('get_status'),
  listItems: () => call('list_items'),
  detectGame: () => call('detect_game'),
  chooseGameDir: (title) => call('choose_game_dir', { title }),
  applySwap: (ownedId, targetId, paint) => call('apply_swap', { ownedId, targetId, paint }),
  pickBallSkin: (title) => call('pick_ball_skin', { title }),
  applyBallSkin: () => call('apply_ball_skin'),
  ballModel: () => call('ball_model'),
  pickDecal: (which, title) => call('pick_decal', { which, title }),
  applyDecal: (ownedId) => call('apply_decal', { ownedId }),
  carModel: (bodyId) => call('car_model', { bodyId }),
  redoSwaps: () => call('redo_swaps'),
  presetCode: (presetId) => call('preset_code', { presetId }),
  importCode: (code) => call('import_code', { code }),
  applyGauge: (name, png, color) => call('apply_gauge', { name, png, color }),
  gaugePicture: () => call('gauge_picture'),
  applyTitle: (owned, custom, color) => call('apply_title', { owned, custom, color }),
  setTheme: (theme) => call('set_theme', { theme }),
  listPaints: () => call('list_paints'),
  revertSwap: (swapId) => call('revert_swap', { swapId }),
  restoreAll: () => call('restore_all'),
  dismissChanges: () => call('dismiss_changes'),
  listPresets: () => call('list_presets'),
  savePreset: (name) => call('save_preset', { name }),
  applyPreset: (presetId) => call('apply_preset', { presetId }),
  deletePreset: (presetId) => call('delete_preset', { presetId }),
  exportPreset: (presetId) => call('export_preset', { presetId }),
  importPreset: () => call('import_preset'),
  openBackupDir: () => call('open_backup_dir'),
  openDiscord: (bugs) => call('open_discord', { bugs }),
  updateStatus: () => call('update_status'),
  openReleasePage: () => call('open_release_page'),
  // Paths to cached PNGs, turned into local asset URLs (no network).
  getThumbnails: async (ids) => {
    const paths = await call('get_thumbnails', { ids });
    return Object.fromEntries(Object.entries(paths).map(([id, p]) => [id, p ? tauri.core.convertFileSrc(p) : null]));
  },
};

// ---------------------------------------------------------------- mock ----
// URL flags for demos: ?running=1 (game open), ?updated=1 (game update
// detected), ?nogame=1 (no install found).
const flags = new URLSearchParams(location.search);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const PAINTS = [
  ['Crimson', [0xd0, 0x24, 0x24]], ['Lime', [0x86, 0xd9, 0x2a]], ['Black', [0x1a, 0x1a, 0x1a]],
  ['Sky Blue', [0x2d, 0xb4, 0xf0]], ['Cobalt', [0x2f, 0x56, 0xe0]], ['Burnt Sienna', [0x9a, 0x46, 0x1e]],
  ['Forest Green', [0x2f, 0x8a, 0x3e]], ['Purple', [0x8e, 0x35, 0xd6]], ['Pink', [0xf2, 0x6c, 0xb4]],
  ['Orange', [0xf5, 0x82, 0x1f]], ['Grey', [0x8a, 0x8a, 0x8a]], ['Titanium White', [0xf4, 0xf4, 0xf4]],
  ['Saffron', [0xf5, 0xd0, 0x2a]],
];
let itemsCache = null;
let nextId = 1;
const mock = {
  status: {
    game: flags.has('nogame')
      ? { path: null, source: null, valid: false }
      : { path: 'C:\\Program Files\\Epic Games\\rocketleague\\TAGame\\CookedPCConsole', source: 'epic', valid: true },
    gameRunning: flags.has('running'),
    changedFiles: [],
    swaps: [],
    version: '0.1.0',
  },
  presets: [
    { id: 'p1', name: 'Exemple', createdAt: Date.now() - 86400e3 * 3, swaps: [] },
  ],
};

async function items() {
  if (!itemsCache) {
    const res = await fetch('../src-tauri/resources/items.json');
    itemsCache = (await res.json()).items;
  }
  return itemsCache;
}

function ensureGame() {
  if (!mock.status.game.valid) throw new Error("Aucun dossier de jeu sélectionné.");
}

async function seed() {
  const list = await items();
  const find = (name, cat) => list.find((i) => i.Product === name && i.Category === cat);
  const pairs = [['OEM', 'Draco', 'wheels'], ['Standard', 'Sparkles', 'boost'], ['8-Ball', 'Dollar Sign', 'antenna']];
  for (const [a, b, c] of pairs) {
    const o = find(a, c), t = find(b, c);
    if (o && t) mock.status.swaps.push(swapRecord(o, t, Date.now() - 3600e3 * (nextId + 1)));
  }
  mock.presets[0].swaps = mock.status.swaps.map((s) => ({ ownedId: s.owned.ID, targetId: s.target.ID }));
  if (flags.has('updated')) mock.status.changedFiles = mock.status.swaps.slice(0, 2).map((s) => s.file);
}

function swapRecord(o, t, at = Date.now()) {
  return {
    id: `s${nextId++}`,
    owned: o, target: t,
    file: `${o.AssetPackage}.upk`,
    appliedAt: at,
    sha256: 'a3f1…' + Math.random().toString(16).slice(2, 8),
  };
}

// Stand-ins for the ball read from the game: a sphere, and a striped picture.
function demoSphere(n = 32, [sx, sy, sz] = [1, 1, 1]) {
  const [positions, uvs, indices] = [[], [], []];
  for (let i = 0; i <= n; i++) for (let j = 0; j <= n; j++) {
    const [a, b] = [(i / n) * Math.PI, (j / n) * 2 * Math.PI];
    positions.push(sx * Math.sin(a) * Math.cos(b), sy * Math.sin(a) * Math.sin(b), sz * Math.cos(a));
    uvs.push(j / n, i / n);
    if (i < n && j < n) { const k = i * (n + 1) + j; indices.push(k, k + n + 1, k + 1, k + 1, k + n + 1, k + n + 2); }
  }
  return { positions, normals: positions, uvs, indices, shown: [[0, indices.length]] };
}

function demoBall(a, b) {
  const c = document.createElement('canvas');
  c.width = c.height = 256;
  const x = c.getContext('2d');
  for (let i = 0; i < 64; i++) { x.fillStyle = (i + (i >> 3)) % 2 ? a : b; x.fillRect((i % 8) * 32, (i >> 3) * 32, 32, 32); }
  return c.toDataURL();
}

const mockApi = {
  async getStatus() { if (!mock.seeded) { mock.seeded = true; await seed(); } await wait(120); return structuredClone(mock.status); },
  listItems: items,
  async detectGame() { await wait(400); mock.status.game = { path: 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\rocketleague\\TAGame\\CookedPCConsole', source: 'steam', valid: true }; return mock.status.game; },
  async chooseGameDir() { await wait(300); mock.status.game = { path: 'D:\\Jeux\\rocketleague\\TAGame\\CookedPCConsole', source: 'manual', valid: true }; return mock.status.game; },
  async listPaints() { return PAINTS.map(([name, rgb]) => ({ name, rgb })); },
  async applySwap(ownedId, targetId, paint = null) {
    ensureGame();
    const list = await items();
    const o = list.find((i) => i.ID === ownedId), t = list.find((i) => i.ID === (targetId ?? ownedId));
    if (!o || !t) throw new Error('Item introuvable.');
    if (o.Category !== t.Category) throw new Error('Les deux items doivent être de la même catégorie.');
    if (t === o && !paint) throw new Error('Choisis un item à voir à la place, ou une peinture.');
    await wait(700);
    mock.status.swaps = mock.status.swaps.filter((s) => s.owned.ID !== ownedId);
    const rec = swapRecord(o, t);
    rec.paint = paint;
    mock.status.swaps.unshift(rec);
    return rec;
  },
  async pickBallSkin() { await wait(200); return { name: 'udg', picture: demoBall('#ff4d6d', '#1c1c1e') }; },
  async ballModel() { await wait(150); return { mesh: demoSphere(), picture: demoBall('#d8d8dc', '#8e8e93') }; },
  async pickDecal(which) {
    await wait(200);
    const names = ['Blossom', 'Blossom nuit'];
    return { name: names[which || 0], names, which: which || 0, bodyId: 23, skinId: 8945, picture: which ? demoBall('#5b6cff', '#101018') : demoBall('#ff5a96', '#101014') };
  },
  async carModel() { await wait(200); return demoSphere(24, [1, 0.62, 0.4]); },
  async applyDecal(ownedId) {
    ensureGame();
    await wait(700);
    const list = await items();
    const o = list.find((i) => i.ID === ownedId);
    mock.status.swaps = mock.status.swaps.filter((s) => s.owned.ID !== ownedId);
    const rec = { ...swapRecord(o, list.find((i) => i.ID === 8945)), skin: 'Blossom' };
    mock.status.swaps.unshift(rec);
    return rec;
  },
  async redoSwaps() {
    ensureGame();
    await wait(900);
    mock.status.changedFiles = [];
    mock.status.swaps.forEach((s) => { s.outdated = false; });
    return [mock.status.swaps.length, []];
  },
  async presetCode(id) { return `WRAP-${btoa(id)}eNqrVkrLL8pNLFGyUlIqTi0qS1WyMtRRKkssVrJSio-OBQA`; },
  async importCode(code) {
    if (!code.startsWith('WRAP-')) throw new Error("Ce code n'est pas valide. Copie-le en entier, de WRAP- jusqu'à la fin.");
    const p = { id: `p${Date.now()}`, name: 'Preset partagé', createdAt: Date.now(), swaps: structuredClone(mock.presets[0]?.swaps || []) };
    mock.presets.unshift(p);
    return p;
  },
  async applyBallSkin() {
    ensureGame();
    await wait(600);
    const ball = { ID: -1, Product: 'Ballon', Slot: 'Ball', Category: 'ball', Quality: null, AssetPackage: 'GameInfo_Soccar' };
    mock.status.swaps = mock.status.swaps.filter((s) => s.owned.ID !== -1);
    const rec = { ...swapRecord(ball, ball), file: 'GameInfo_Soccar_SF.upk', skin: 'udg' };
    mock.status.swaps.unshift(rec);
    return rec;
  },
  async applyGauge(name, png, color) {
    ensureGame();
    await wait(600);
    const gauge = { ID: -3, Product: 'Jauge de boost', Slot: 'Gauge', Category: 'gauge', Quality: null, AssetPackage: 'GFX_Hud' };
    const before = mock.status.swaps.find((s) => s.owned.ID === -3);
    mock.status.swaps = mock.status.swaps.filter((s) => s.owned.ID !== -3);
    mock.status.swaps.unshift({ ...swapRecord(gauge, gauge), file: 'GFX_Hud_SF.upk', skin: png ? name : before?.skin || '', paint: color && { name: 'Custom', rgb: color } });
    if (png) mock.gauge = `data:image/png;base64,${png}`;
  },
  async gaugePicture() { return mock.status.swaps.some((s) => s.owned.ID === -3) ? mock.gauge : null; },
  async applyTitle(owned, custom, color) {
    ensureGame();
    await wait(600);
    const title = { ID: -2, Product: 'Titre', Slot: 'Title', Category: 'title', Quality: null, AssetPackage: 'Startup' };
    mock.status.swaps = mock.status.swaps.filter((s) => s.owned.ID !== -2);
    mock.status.swaps.unshift({ ...swapRecord(title, title), file: 'Startup.upk', paint: { name: 'Custom', rgb: color }, skin: `${owned.trim().toUpperCase()} → ${custom.trim().toUpperCase()}` });
  },
  async revertSwap(id) { ensureGame(); await wait(350); mock.status.swaps = mock.status.swaps.filter((s) => s.id !== id); },
  async restoreAll() { ensureGame(); await wait(700); const n = mock.status.swaps.length; mock.status.swaps = []; mock.status.changedFiles = []; return n; },
  async dismissChanges() {
    const stale = new Set(mock.status.changedFiles);
    const before = mock.status.swaps.length;
    mock.status.swaps = mock.status.swaps.filter((s) => !stale.has(s.file));
    mock.status.changedFiles = [];
    return before - mock.status.swaps.length;
  },
  async listPresets() { await wait(80); return structuredClone(mock.presets); },
  async savePreset(name) {
    const p = { id: `p${Date.now()}`, name, createdAt: Date.now(), swaps: mock.status.swaps.map((s) => ({ ownedId: s.owned.ID, targetId: s.target.ID })) };
    mock.presets.unshift(p); return p;
  },
  async applyPreset(id) {
    ensureGame();
    const p = mock.presets.find((x) => x.id === id);
    for (const s of p.swaps) await mockApi.applySwap(s.ownedId, s.targetId, s.paint || null);
    return p.swaps.length;
  },
  async deletePreset(id) { mock.presets = mock.presets.filter((p) => p.id !== id); },
  async exportPreset(id) { await wait(200); return `C:\\Users\\toi\\Documents\\${mock.presets.find((p) => p.id === id).name}.json`; },
  async importPreset() { await wait(200); const p = { id: `p${Date.now()}`, name: 'Preset importé', createdAt: Date.now(), swaps: [] }; mock.presets.unshift(p); return p; },
  async openBackupDir() {},
  async openDiscord() {},
  // ?update=downloading|installing|available|failed shows the update banner.
  async updateStatus() { return { state: flags.get('update') || '', version: '9.9.9' }; },
  async openReleasePage() {},
  async setTheme() {},
  // ?thumbs=1 draws obvious demo pictures, to work on the UI without the game.
  async getThumbnails(ids) {
    await wait(150);
    const list = await items();
    return Object.fromEntries(ids.map((id) => [id, flags.has('thumbs') ? demoThumb(list.find((i) => i.ID === id)) : null]));
  },
};

function demoThumb(it) {
  // Neutral stand-in: a pale silhouette with the item's initials.
  if (!it) return null;
  const c = document.createElement('canvas');
  c.width = c.height = 128;
  const g = c.getContext('2d');
  g.fillStyle = '#5b5c60';
  g.beginPath(); g.roundRect(22, 34, 84, 60, 14); g.fill();
  g.fillStyle = '#d9d6cf';
  g.font = '600 26px system-ui';
  g.textAlign = 'center'; g.textBaseline = 'middle';
  g.fillText(it.Product.replace(/[^A-Za-z0-9]/g, '').slice(0, 2).toUpperCase(), 64, 65);
  return c.toDataURL('image/png');
}

export const api = tauri ? real : mockApi;

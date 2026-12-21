// Movement of the app. Every change of screen is one gesture: pages slide the
// way the menu goes, cards fly to their new place, the theme opens from the
// click. Nothing moves, or costs anything, at rest.

const root = document.documentElement;
export const calm = () => window.prefs.get('calm') || matchMedia('(prefers-reduced-motion: reduce)').matches;

const EASE = 'cubic-bezier(.22, 1, .36, 1)';

// While a page moves, the browser shows pictures of it and clicks fall through
// them. A press ends the movement, and the click goes to what is really there.
let moving = null, missed = false;
function start(update) {
  const move = document.startViewTransition(update);
  moving = move;
  move.finished.finally(() => { if (moving === move) moving = null; });
  return move;
}
addEventListener('pointerdown', () => { missed = !!moving; moving?.skipTransition(); }, true);
addEventListener('click', (e) => {
  if (!missed || !e.isTrusted || e.detail === 0) return;
  missed = false;
  const real = document.elementFromPoint(e.clientX, e.clientY);
  if (!real || real === e.target) return;
  e.stopImmediatePropagation();
  real.closest('input, select, button, [tabindex]')?.focus({ preventScroll: true });
  real.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: e.clientX, clientY: e.clientY }));
}, true);

// Cards wholly on screen, each named once so the browser can follow it.
function nameCards() {
  const view = document.querySelector('#view').getBoundingClientRect();
  const named = new Map();
  for (const card of document.querySelectorAll('#view .card')) {
    const r = card.getBoundingClientRect();
    if (r.top > view.bottom || named.size === 32) break;
    const name = `card-${card.dataset.id}-${card.dataset.paintName.replace(/\W/g, '')}`;
    if (r.top < view.top || r.bottom > view.bottom || named.has(name)) continue;
    card.style.viewTransitionName = name;
    named.set(name, card);
  }
  return named;
}
const unname = (named) => named.forEach((card) => { card.style.viewTransitionName = ''; });

/**
 * Runs `update` (a change of the page) as one movement.
 * `way`: 1 or -1 when going down or up the menu, 0 to stay on the page.
 */
export function glide(update, way = 0) {
  if (!document.startViewTransition || calm()) return update();
  root.dataset.move = way > 0 ? 'down' : way < 0 ? 'up' : 'stay';
  let before = way ? new Map() : nameCards(), after = new Map();
  const move = start(() => {
    unname(before);
    update();
    after = nameCards();
  });
  move.ready.then(() => {
    // Cards that were not there rise one after the other.
    let i = 0;
    for (const name of after.keys()) {
      if (before.has(name)) continue;
      root.animate(
        { opacity: [0, 1], transform: [`translateY(${way < 0 ? -26 : 26}px) scale(.94)`, 'none'] },
        { pseudoElement: `::view-transition-new(${name})`, duration: 520, delay: 40 + 18 * i++, easing: EASE, fill: 'backwards' },
      );
    }
  }).catch(() => {}); // replaced by a newer one: the change itself still happened
  return move.finished.finally(() => unname(after));
}

/** Changes the theme in a circle that opens from the click. */
export function reveal(update, x, y) {
  if (!document.startViewTransition || calm()) return update();
  root.dataset.move = 'reveal';
  const move = start(update);
  move.ready.then(() => {
    const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
    root.animate(
      { clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] },
      { pseudoElement: '::view-transition-new(root)', duration: 620, easing: 'cubic-bezier(.4, 0, .1, 1)' },
    );
  }).catch(() => {});
}

// What wears the accent colour where the wave is seen.
const TINTED = '.nav-item, .switch, .theme-list, .theme';
const COLORS = ['--base', '--accent', '--accent-soft'];
const tints = new Map(); // running colour change of each element

/**
 * Changes the accent colour: a wave of the new `color` leaves the dot that was
 * clicked, and each thing takes the colour as the wave reaches it. The page
 * stays live all along: another colour can be picked at any time.
 */
export function wave(update, dot, color) {
  if (calm()) return update();
  bounce(dot);
  const r = dot.getBoundingClientRect();
  const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
  const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y)) + 60;
  const duration = 1900;
  const colors = (el) => { const s = getComputedStyle(el); return COLORS.map((c) => s.getPropertyValue(c)); };

  // Colours as they are now, even halfway through an earlier wave.
  const things = [...document.querySelectorAll(TINTED)];
  const before = things.map(colors);
  tints.forEach((a) => a.cancel());
  tints.clear();
  update();
  things.forEach((el, i) => {
    const after = colors(el);
    const change = {};
    COLORS.forEach((c, k) => { if (before[i][k] !== after[k]) change[c] = [before[i][k], after[k]]; });
    if (!Object.keys(change).length) return;
    const b = el.getBoundingClientRect();
    // Moment the wave, which starts and lands gently, is over the middle.
    const reached = Math.min(1, Math.hypot(b.left + b.width / 2 - x, b.top + b.height / 2 - y) / far);
    const delay = Math.max(0, (Math.acos(1 - 2 * reached) / Math.PI) * duration - 380);
    const a = el.animate(change, { duration: 760, delay, easing: 'ease-in-out', fill: 'backwards' });
    tints.set(el, a);
    a.onfinish = () => { if (tints.get(el) === a) tints.delete(el); };
  });

  const crest = document.createElement('div');
  crest.className = 'wave';
  crest.style.left = `${x}px`;
  crest.style.top = `${y}px`;
  crest.style.setProperty('--rc', color);
  document.body.append(crest);
  // Its brightest ring sits at 130px of the drawing.
  const steps = Array.from({ length: 25 }, (_, k) => k / 24);
  crest.animate({
    transform: steps.map((p) => `scale(${((1 - Math.cos(Math.PI * p)) / 2) * (far / 130)})`),
    opacity: steps.map((p) => Math.min(1, p / 0.18, (1 - p) / 0.5)),
  }, { duration, fill: 'both' }).onfinish = () => crest.remove();
}

// The dot drops and springs back; its neighbours are pushed aside in turn.
function bounce(dot) {
  const dots = [...dot.parentElement.children];
  const at = dots.indexOf(dot);
  dots.forEach((d) => d.getAnimations().forEach((a) => { if (a.id === 'bounce') a.cancel(); }));
  dot.animate({ scale: [1, 0.55, 1.5, 0.84, 1.14, 0.96, 1], offset: [0, 0.12, 0.34, 0.54, 0.72, 0.87, 1] }, { id: 'bounce', duration: 950, easing: 'ease-in-out' });
  dots.forEach((other, i) => {
    const d = i - at;
    if (!d) return;
    const push = Math.sign(d) * 11 / Math.abs(d);
    other.animate(
      { translate: ['0', `${push}px`, `${-push * 0.4}px`, `${push * 0.15}px`, '0'], scale: [1, 1 - 0.16 / Math.abs(d), 1.05, 0.99, 1] },
      { id: 'bounce', duration: 800, delay: 110 + 45 * Math.abs(d), easing: 'ease-in-out' },
    );
  });
}

/** Slides the pill of a segmented control under its chosen button. */
export function movePill(group) {
  const on = group.querySelector('[aria-pressed="true"]');
  if (!on) return;
  group.style.setProperty('--x', `${on.offsetLeft}px`);
  group.style.setProperty('--w', `${on.offsetWidth}px`);
}

/** Counts from the last number shown to `to`. */
let shown = 0;
export function countTo(el, to, text) {
  const from = shown;
  shown = to;
  if (calm() || from === to || !document.hasFocus()) { el.textContent = text(to); return; }
  const start = performance.now();
  const tick = (now) => {
    const k = Math.min(1, (now - start) / 480);
    el.textContent = text(Math.round(from + (to - from) * (1 - (1 - k) ** 4)));
    if (k < 1 && el.isConnected) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

// The menu's light goes to the line under the pointer, and follows it there.
const light = document.querySelector('#nav-light');
const menu = light.parentElement;
menu.addEventListener('pointermove', (e) => {
  const item = e.target.closest('.nav-item');
  if (!item || e.pointerType === 'touch') { light.classList.remove('on'); return; }
  const [r, m] = [item.getBoundingClientRect(), menu.getBoundingClientRect()];
  // Coming from elsewhere, it lights up in place instead of crossing the menu.
  light.classList.toggle('jump', !light.classList.contains('on'));
  light.style.width = `${r.width}px`;
  light.style.height = `${r.height}px`;
  light.style.transform = `translate(${r.left - m.left - menu.clientLeft}px, ${r.top - m.top - menu.clientTop}px)`;
  light.style.setProperty('--gx', `${e.clientX - r.left}px`);
  light.classList.add('on');
}, { passive: true });
for (const [target, event] of [[menu, 'pointerleave'], [menu.querySelector('.nav'), 'scroll']]) target.addEventListener(event, () => light.classList.remove('on'), { passive: true });

// A card leans towards the pointer, and light follows it.
let leaning = null;
const straighten = () => { leaning?.classList.remove('lean'); leaning = null; };
document.addEventListener('pointermove', (e) => {
  const card = e.target.closest?.('.card');
  if (card !== leaning) straighten();
  if (!card || e.pointerType === 'touch' || calm()) return;
  const r = card.getBoundingClientRect();
  const [x, y] = [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  card.style.setProperty('--rx', `${(0.5 - y) * 9}deg`);
  card.style.setProperty('--ry', `${(x - 0.5) * 11}deg`);
  card.style.setProperty('--gx', `${x * 100}%`);
  card.style.setProperty('--gy', `${y * 100}%`);
  card.classList.add('lean');
  leaning = card;
}, { passive: true });
document.addEventListener('pointerleave', straighten);

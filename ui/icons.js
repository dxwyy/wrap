// Generic, hand-drawn icons (24x24, currentColor): solid shapes for the
// sidebar and the items, thin lines for the actions.
// No official artwork is used anywhere in Wrap.
const P = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

// Solid shape (holes with the even-odd rule), and shape drawn with thick lines.
const F = (d) => `<svg viewBox="0 0 24 24" fill="currentColor" fill-rule="evenodd" aria-hidden="true">${d}</svg>`;
const L = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

export const icons = {
  all: F('<rect x="3" y="3" width="8" height="8" rx="2.6"/><rect x="13" y="3" width="8" height="8" rx="2.6"/><rect x="3" y="13" width="8" height="8" rx="2.6"/><rect x="13" y="13" width="8" height="8" rx="2.6"/>'),
  body: F('<path d="M5.5 10 7 5.9A2.6 2.6 0 0 1 9.4 4.2h5.2A2.6 2.6 0 0 1 17 5.9L18.5 10a2.8 2.8 0 0 1 1.9 2.7v5.6c0 .8-.6 1.4-1.4 1.4h-.8c-.8 0-1.4-.6-1.4-1.4v-.9H7.2v.9c0 .8-.6 1.4-1.4 1.4H5c-.8 0-1.4-.6-1.4-1.4v-5.6c0-1.2.8-2.3 1.9-2.7ZM7.5 9.7h9l-1.1-3.1a.9.9 0 0 0-.8-.6H9.4a.9.9 0 0 0-.8.6ZM5.95 13.5a1.25 1.25 0 1 0 2.5 0a1.25 1.25 0 1 0 -2.5 0ZM15.55 13.5a1.25 1.25 0 1 0 2.5 0a1.25 1.25 0 1 0 -2.5 0Z"/>'),
  wheels: L('<circle cx="12" cy="12" r="8.1" stroke-width="2.8"/><path stroke-width="1.9" d="M12 12 12 5.6M12 12 18.09 10.02M12 12 15.76 17.18M12 12 8.24 17.18M12 12 5.91 10.02"/><circle cx="12" cy="12" r="1.7" fill="currentColor"/>'),
  boost: F('<path d="M12.9 2.1c.4 3-1 4.8-2.7 6.7-.4-1-1-1.7-1.9-2.2 0 1.9-.7 3.1-1.5 4.5-.8 1.3-1.5 2.7-1.5 4.3 0 3.7 3 6.5 6.7 6.5s6.7-2.8 6.7-6.5c0-5.5-4.3-7.4-5.8-13.3ZM12 19.8c-1.7 0-2.9-1.1-2.9-2.7 0-1.9 1.8-2.6 2.4-4.7 1.8 1 3.4 2.6 3.4 4.7 0 1.6-1.2 2.7-2.9 2.7Z"/>'),
  goal_explosion: L('<path stroke-width="2.4" d="M12 6.4 12 2.3M15.96 8.04 17.87 6.13M17.6 12 21.7 12M15.96 15.96 17.87 17.87M12 17.6 12 21.7M8.04 15.96 6.13 17.87M6.4 12 2.3 12M8.04 8.04 6.13 6.13"/><circle cx="12" cy="12" r="2.7" fill="currentColor" stroke="none"/>'),
  trail: L('<path stroke-width="2.2" d="M4.5 7.8h6.2M2.5 12h7M5.5 16.2h5.2"/><circle cx="17" cy="12" r="4.4" fill="currentColor" stroke="none"/>'),
  antenna: F('<path stroke="currentColor" stroke-width="2.2" stroke-linecap="round" d="M5.4 3.6v17"/><path d="M8 4.5c2-.9 4-.8 6 .1s3.7.9 5.4.2c.6-.2 1.1.1 1.1.7v7.3c0 .5-.3.9-.7 1.1-1.9.8-3.8.7-5.8-.2s-4-.9-6 .1Z"/>'),
  topper: F('<path d="M7 5.7c-.1-1.1.8-2.1 1.9-2.1h6.2c1.1 0 2 1 1.9 2.1l-.5 5.5h-9ZM7.4 12.9h9.2l-.2 2.4H7.6Z"/><rect x="2.6" y="16.8" width="18.8" height="3.4" rx="1.7"/>'),
  decal: F('<path d="M6.8 3.2h10.4a3.6 3.6 0 0 1 3.6 3.6v6.3h-4.1a3.6 3.6 0 0 0-3.6 3.6v4.1H6.8a3.6 3.6 0 0 1-3.6-3.6V6.8a3.6 3.6 0 0 1 3.6-3.6ZM12.9 6 7.6 11.8h2.7L9 16l5.3-5.8h-2.7Z"/><path d="M14.9 20.4v-3.7c0-1 .8-1.8 1.8-1.8h3.7Z"/>'),
  banner: F('<path d="M5.6 5.4h12.8a3.4 3.4 0 0 1 3.4 3.4v6.4a3.4 3.4 0 0 1-3.4 3.4H5.6a3.4 3.4 0 0 1-3.4-3.4V8.8a3.4 3.4 0 0 1 3.4-3.4ZM5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0ZM12.9 9.3h5a.9.9 0 0 1 0 1.8h-5a.9.9 0 0 1 0-1.8ZM12.9 12.9h2.9a.9.9 0 0 1 0 1.8h-2.9a.9.9 0 0 1 0-1.8Z"/>'),
  avatar_border: L('<circle cx="12" cy="12" r="8.9" stroke-width="2"/><g fill="currentColor" stroke="none"><circle cx="12" cy="9.5" r="2.8"/><path d="M6.7 16.6c.9-2.1 2.9-3.4 5.3-3.4s4.4 1.3 5.3 3.4A7 7 0 0 1 12 19a7 7 0 0 1-5.3-2.4Z"/></g>'),
  wand: F('<path stroke="currentColor" stroke-width="3" stroke-linecap="round" d="m4.6 19.4 7.7-7.7"/><path stroke="currentColor" stroke-width="3" d="m13.7 10.3 1-1"/><path d="M18.2 1.8q0.58 3.02 3.6 3.6q-3.02 0.58 -3.6 3.6q-0.58 -3.02 -3.6 -3.6q3.02 -0.58 3.6 -3.6ZM8 2.9q0.4 2.1 2.5 2.5q-2.1 0.4 -2.5 2.5q-0.4 -2.1 -2.5 -2.5q2.1 -0.4 2.5 -2.5ZM18.8 12.3q0.4 2.1 2.5 2.5q-2.1 0.4 -2.5 2.5q-0.4 -2.1 -2.5 -2.5q2.1 -0.4 2.5 -2.5Z"/>'),
  gauge: L('<path stroke-width="2.6" d="M12 20.2a8.2 8.2 0 1 1 5.8-14"/><path stroke-width="2.2" d="m12 12 3.4-3.4"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/>'),
  title: L('<path stroke-width="2.5" d="M5 7.4V5h14v2.4M12 5v14M9.3 19h5.4"/>'),
  sliders: F('<path stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" d="M10.29 5.62 10.53 3.22 13.47 3.22 13.71 5.62 15.3 6.28 17.17 4.75 19.25 6.83 17.72 8.7 18.38 10.29 20.78 10.53 20.78 13.47 18.38 13.71 17.72 15.3 19.25 17.17 17.17 19.25 15.3 17.72 13.71 18.38 13.47 20.78 10.53 20.78 10.29 18.38 8.7 17.72 6.83 19.25 4.75 17.17 6.28 15.3 5.62 13.71 3.22 13.47 3.22 10.53 5.62 10.29 6.28 8.7 4.75 6.83 6.83 4.75 8.7 6.28ZM8.3 12a3.7 3.7 0 1 0 7.4 0a3.7 3.7 0 1 0 -7.4 0Z"/>'),
  ball: L('<circle cx="12" cy="12" r="8.9" stroke-width="1.9"/><path stroke-width="1.5" d="M12 8.7 12 5.8M15.14 10.98 17.9 10.08M13.94 14.67 15.64 17.02M10.06 14.67 8.36 17.02M8.86 10.98 6.1 10.08"/><path fill="currentColor" stroke="none" d="M12 8.7 15.14 10.98 13.94 14.67 10.06 14.67 8.86 10.98ZM12 6.3 8.92 3.97 12 3.1 15.08 3.97ZM17.42 10.24 18.68 6.59 20.46 9.25 20.59 12.45ZM15.35 16.61 19.21 16.68 17.23 19.2 14.23 20.31ZM8.65 16.61 9.77 20.31 6.77 19.2 4.79 16.68ZM6.58 10.24 3.41 12.45 3.54 9.25 5.32 6.59Z"/>'),
  star: P('<path d="m12 3.6 2.6 5.3 5.8.8-4.2 4.1 1 5.8-5.2-2.8-5.2 2.8 1-5.8-4.2-4.1 5.8-.8Z"/>'),
  copy: P('<rect x="8.5" y="8.5" width="12" height="12" rx="3"/><path d="M15.5 5.5a2.5 2.5 0 0 0-2.5-2H6.5a3 3 0 0 0-3 3V13a2.5 2.5 0 0 0 2 2.5"/>'),
  upload_img: P('<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="m20.5 16-4.8-4.8L7 19.5"/>'),
  search: P('<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.3-4.3"/>'),
  swap: P('<path d="M4 8h13l-3.5-3.5M20 16H7l3.5 3.5"/>'),
  arrow: P('<path d="M4 12h15m-5-5 5 5-5 5"/>'),
  layers: L('<path fill="currentColor" stroke-width="1.6" d="m12 3.4 8.6 4.3L12 12 3.4 7.7Z"/><path stroke-width="2.1" d="m3.6 12.3 8.4 4.2 8.4-4.2M3.6 16.6 12 20.8l8.4-4.2"/>'),
  bookmark: F('<path d="M8 2.9h8a2.6 2.6 0 0 1 2.6 2.6v14.4c0 .9-1 1.5-1.8.9L12 17.4l-4.8 3.4c-.8.6-1.8 0-1.8-.9V5.5A2.6 2.6 0 0 1 8 2.9Z"/>'),
  shield: P('<path d="M12 3 4.5 6v5.6c0 4.4 3.1 8.2 7.5 9.4 4.4-1.2 7.5-5 7.5-9.4V6Z"/><path d="m8.8 12 2.2 2.2 4.4-4.4"/>'),
  folder: P('<path d="M3.5 7.5c0-1.1.9-2 2-2h4l2 2h7c1.1 0 2 .9 2 2v8c0 1.1-.9 2-2 2h-13c-1.1 0-2-.9-2-2Z"/>'),
  undo: P('<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>'),
  restore: P('<path d="M3.5 12a8.5 8.5 0 1 0 2.5-6"/><path d="M3.5 4v4.5H8"/><path d="M12 8v4l2.8 2"/>'),
  trash: P('<path d="M4 7h16M10 11v6M14 11v6M5.5 7l1 12.5c.1 1 .9 1.5 1.8 1.5h7.4c.9 0 1.7-.5 1.8-1.5L18.5 7M9 7V4.5h6V7"/>'),
  download: P('<path d="M12 4v11m-4.5-4.5L12 15l4.5-4.5"/><path d="M4.5 19.5h15"/>'),
  upload: P('<path d="M12 15V4m-4.5 4.5L12 4l4.5 4.5"/><path d="M4.5 19.5h15"/>'),
  play: P('<path d="M7 4.5v15l12.5-7.5Z"/>'),
  alert: P('<path d="M12 4 2.8 19.5h18.4Z"/><path d="M12 10v4.2M12 17h.01"/>'),
  check: P('<path d="m5 12.5 4.5 4.5L19 7.5"/>'),
  x: P('<path d="M6 6l12 12M18 6 6 18"/>'),
  plus: P('<path d="M12 5v14M5 12h14"/>'),
  car: null,
};
icons.car = icons.body;

// Generic, hand-drawn line icons (24x24, stroke = currentColor).
// No official artwork is used anywhere in Wrap.
const P = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

export const icons = {
  all: P('<rect x="3.5" y="3.5" width="7" height="7" rx="2"/><rect x="13.5" y="3.5" width="7" height="7" rx="2"/><rect x="3.5" y="13.5" width="7" height="7" rx="2"/><rect x="13.5" y="13.5" width="7" height="7" rx="2"/>'),
  body: P('<path d="M2.5 15.5v-2.2c0-.9.6-1.6 1.4-1.8l3.6-.9 2.6-2.7c.4-.4.9-.6 1.4-.6h4.1c.6 0 1.2.3 1.6.8l2.1 2.6 1.6.4c.8.2 1.3.9 1.3 1.7v2.7"/><path d="M2.5 15.5h2.2M9.3 15.5h5.4M19.3 15.5h2.2"/><circle cx="7" cy="15.8" r="2.2"/><circle cx="17" cy="15.8" r="2.2"/><path d="M10.3 10.9h8.4"/>'),
  wheels: P('<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="2.4"/><path d="M12 3.5v6.1M12 14.4v6.1M3.5 12h6.1M14.4 12h6.1M6 6l4.3 4.3M13.7 13.7 18 18M18 6l-4.3 4.3M10.3 13.7 6 18"/>'),
  boost: P('<path d="M12 21c-3.6 0-6-2.5-6-5.8 0-3.6 3.2-5.4 3.8-9.7 2.7 1.6 4.3 4 4.4 6.4.9-.6 1.5-1.6 1.7-2.8 1.5 1.5 2.1 3.6 2.1 5.9 0 3.6-2.5 6-6 6Z"/><path d="M12 21c-1.5 0-2.6-1.1-2.6-2.6 0-1.7 1.5-2.4 1.9-4.2 1.7 1 2.9 2.3 2.9 4.2 0 1.5-.8 2.6-2.2 2.6Z"/>'),
  goal_explosion: P('<path d="M12 2.8v3.4M12 17.8v3.4M2.8 12h3.4M17.8 12h3.4M5.5 5.5l2.4 2.4M16.1 16.1l2.4 2.4M18.5 5.5l-2.4 2.4M7.9 16.1l-2.4 2.4"/><path d="m12 8.6 1 2.4 2.4 1-2.4 1-1 2.4-1-2.4-2.4-1 2.4-1Z"/>'),
  trail: P('<path d="M3 8.5h9.5M3 12h13M3 15.5h9.5"/><circle cx="18.5" cy="12" r="2.8"/><path d="M6 5.5h4M6 18.5h4"/>'),
  antenna: P('<path d="M12 21V9.5"/><circle cx="12" cy="6.5" r="3"/><path d="M8.5 21h7"/><path d="M13.4 3.8c1.2.5 2.1 1.5 2.4 2.7"/>'),
  topper: P('<path d="M4 17.5h16"/><path d="M6.5 17.5c0-5 1.6-10 5.5-10s5.5 5 5.5 10"/><path d="M7 14.2c3.3.9 6.7.9 10 0"/><path d="M3.5 20h17"/>'),
  decal: P('<path d="M4 16.5c2.5-1 4-3.5 5.5-6.2C11 7.6 13 5 16.5 4"/><path d="M7.5 19.5c2.6-1.4 4.6-3.8 6.2-6.4 1.3-2.2 3-4.3 6.3-5.6"/><path d="M14 20c1.6-.9 3-2.1 4.2-3.6"/>'),
  banner: P('<path d="M6.5 3.5h11v16.5l-5.5-3.6-5.5 3.6Z"/><path d="M9.5 8h5M9.5 11.5h5"/>'),
  avatar_border: P('<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="5.5"/><path d="M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2"/>'),
  sliders: P('<path d="M4 7h9M19 7h1M4 17h1M11 17h9"/><circle cx="16" cy="7" r="2.6"/><circle cx="8" cy="17" r="2.6"/>'),
  ball: P('<circle cx="12" cy="12" r="8.5"/><path d="m12 8.2 3.3 2.4-1.3 3.9h-4l-1.3-3.9Z"/><path d="M12 3.5v4.7M15.3 10.6l4.6-1.5M14 14.5l2.8 3.9M10 14.5l-2.8 3.9M8.7 10.6 4.1 9.1"/>'),
  upload_img: P('<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="m20.5 16-4.8-4.8L7 19.5"/>'),
  search: P('<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.3-4.3"/>'),
  swap: P('<path d="M4 8h13l-3.5-3.5M20 16H7l3.5 3.5"/>'),
  arrow: P('<path d="M4 12h15m-5-5 5 5-5 5"/>'),
  layers: P('<path d="m12 3.5 8.5 4.5L12 12.5 3.5 8Z"/><path d="m3.5 12 8.5 4.5 8.5-4.5"/><path d="m3.5 16 8.5 4.5 8.5-4.5"/>'),
  bookmark: P('<path d="M6.5 3.5h11v17l-5.5-4-5.5 4Z"/>'),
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

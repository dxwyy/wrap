// Display preferences, kept on this PC only. Loaded in <head> before the page
// is drawn, so a light theme does not flash black on start.
window.prefs = (() => {
  const KEY = 'wrap-prefs';
  const values = { lang: 'auto', theme: 'dark', accent: 'blue', size: 'medium', calm: false, painted: true, sameCar: true, favourites: [] };
  try {
    const saved = JSON.parse(localStorage.getItem(KEY));
    for (const k in saved) if (saved[k]?.constructor === values[k]?.constructor) values[k] = saved[k];
  } catch { /* unreadable: keep the defaults */ }

  const systemLight = matchMedia('(prefers-color-scheme: light)');
  function apply() {
    const root = document.documentElement;
    root.dataset.theme = values.theme === 'auto' ? (systemLight.matches ? 'light' : 'dark') : values.theme;
    root.dataset.accent = values.accent;
    root.dataset.size = values.size;
    root.toggleAttribute('data-calm', values.calm);
  }
  systemLight.addEventListener('change', apply);
  apply();

  return {
    get: (key) => values[key],
    set(key, value) {
      values[key] = value;
      try { localStorage.setItem(KEY, JSON.stringify(values)); } catch { /* applies until Wrap closes */ }
      apply();
    },
  };
})();

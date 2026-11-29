// store.js —— 极简可订阅状态（不做持久化，持久化在 app.js）
const state = {
  theme: "warm",
  topbarCollapsed: false,
  quickbarWidth: 196,
  quickbarHidden: false,
  meta: null,
  stats: null,
  health: null,
  settings: null,
  topbarStats: ["cards", "diy"],
  cardsSelection: 0,
  focusCardSearch: false,
  statusOverride: null,
  deckNewMode: "official",
  loading: false
};

const listeners = new Set();

export const store = {
  get(key) {
    return key === undefined ? state : state[key];
  },
  set(patch) {
    Object.assign(state, patch);
    for (const fn of listeners) {
      try { fn(state, patch); } catch (e) { console.error(e); }
    }
  },
  subscribe(fn) {
    listeners.add(fn);
    return () => listeners.delete(fn);
  }
};
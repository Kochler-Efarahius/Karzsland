// router.js —— hash 路由（无需服务端 SPA fallback）
const loaders = {
  home: () => import("./pages/home.js"),
  cards: () => import("./pages/cards.js"),
  decks: () => import("./pages/decks.js"),
  "deck-new": () => import("./pages/deck-new.js"),
  "deck-edit": () => import("./pages/deck-edit.js"),
  boards: () => import("./pages/boards.js"),
  analysis: () => import("./pages/analysis.js"),
  diy: () => import("./pages/diy.js"),
  settings: () => import("./pages/settings.js")
};

const ROUTES = [
  { re: /^\/$/, page: "home", nav: "/", title: "首页" },
  { re: /^\/cards$/, page: "cards", nav: "/cards", title: "卡牌库" },
  { re: /^\/decks$/, page: "decks", nav: "/decks", title: "卡组库" },
  { re: /^\/decks\/new$/, page: "deck-new", nav: "/decks", title: "新建卡组" },
  { re: /^\/decks\/([^/]+)\/edit$/, page: "deck-edit", nav: "/decks", title: "卡组编辑器", keys: ["id"] },
  { re: /^\/boards$/, page: "boards", nav: "/boards", title: "卡牌测评白板" },
  { re: /^\/analysis$/, page: "analysis", nav: "/analysis", title: "卡组数据分析" },
  { re: /^\/diy$/, page: "diy", nav: "/diy", title: "DIY 编辑器" },
  { re: /^\/settings$/, page: "settings", nav: "/settings", title: "设置" }
];

function fallbackHome() {
  try { history.replaceState(null, "", "#/"); } catch (e) { location.hash = "#/"; }
}

export class Router {
  constructor({ view, onNavigate }) {
    this.view = view;
    this.onNavigate = onNavigate || (() => {});
    this.current = null;
    this.token = 0;
    this.cleanup = null;
  }

  start() {
    window.addEventListener("hashchange", () => this.handle());
    if (!location.hash) fallbackHome();
    this.handle();
  }

  navigate(path) {
    if (location.hash === "#" + path) return;
    location.hash = path;
  }

  async handle() {
    const path = (location.hash || "#/").slice(1) || "/";
    const match = ROUTES.find((r) => r.re.test(path));
    if (!match) {
      fallbackHome();
      return this.handle();
    }

    let params = {};
    if (match.keys && match.keys.length) {
      const raw = path.match(match.re);
      try {
        match.keys.forEach((key, i) => { params[key] = decodeURIComponent(raw[i + 1]); });
      } catch (err) {
        // 畸形百分号编码：回到首页，避免卡在错误页
        fallbackHome();
        return this.handle();
      }
    }

    // 上一次页面的清理钩子（事件监听/AbortController）
    if (typeof this.cleanup === "function") {
      try { this.cleanup(); } catch (err) { console.error(err); }
      this.cleanup = null;
    }
    // 以 token 保证「最后一次导航」获胜：快速连点不会错页
    const token = ++this.token;
    this.current = { page: match.page, params, path };
    this.onNavigate(match.nav, path, match.title);
    document.title = match.title + " · 卡兹大陆";
    this.view.scrollTop = 0;

    try {
      const mod = await loaders[match.page]();
      if (token !== this.token) return;
      this.view.innerHTML = "";
      const result = await mod.default({ view: this.view, params, path, navigate: (p) => this.navigate(p) });
      if (token !== this.token) {
        if (typeof result === "function") result();
        return;
      }
      this.cleanup = typeof result === "function" ? result : null;
    } catch (err) {
      if (token !== this.token) return;
      console.error(err);
      this.view.innerHTML =
        '<section class="page"><div class="empty"><div class="e-title">页面加载失败</div>' +
        '<div class="e-desc">' + String(err && err.message ? err.message : err) + "</div></div></section>";
    }
  }
}
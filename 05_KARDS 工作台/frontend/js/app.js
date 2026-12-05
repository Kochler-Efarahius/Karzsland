// app.js —— 外壳装配：主题、顶栏、统计、快捷栏、路由、设置同步
import { api, getHealth, getMeta, getSettings, putSettings } from "./api.js";
import { store } from "./store.js";
import { Router } from "./router.js";
import { toast } from "./ui/toast.js";
import { el } from "./ui/empty.js";
import { openModal } from "./ui/modal.js";
import { THEME_LIST } from "./themes.js";
import "./ui/num-field.js";

const THEMES = THEME_LIST.map((t) => t.id);
const UI_KEYS = ["topbarCollapsed", "quickbarWidth", "quickbarHidden"];
const STAT_DEFS = [
  { key: "cards", field: "cards", label: "总卡牌数" },
  { key: "diy", field: "diyCards", label: "DIY 卡牌数" },
  { key: "decks", field: "decks", label: "卡组数" },
  { key: "boards", field: "boards", label: "白板数" }
];
const $ = (sel, root = document) => root.querySelector(sel);

let syncTimer = null;
let statusBase = { text: "本地模式 · 无网络请求", tone: "" };

function loadLocal() {
  const patch = {};
  try {
    const ui = JSON.parse(localStorage.getItem("kz.ui") || "{}");
    if (ui.topbarCollapsed) patch.topbarCollapsed = true;
    if (ui.quickbarHidden) patch.quickbarHidden = true;
    if (Number.isFinite(ui.quickbarWidth)) patch.quickbarWidth = Math.min(280, Math.max(160, ui.quickbarWidth));
  } catch (e) { /* 忽略损坏的本地数据 */ }
  try {
    const theme = localStorage.getItem("kz.theme");
    if (theme && THEMES.includes(theme)) patch.theme = theme;
  } catch (e) { /* ignore */ }
  if (Object.keys(patch).length) store.set(patch);
}

function applyDom() {
  const s = store.get();
  document.documentElement.dataset.theme = s.theme;
  document.documentElement.dataset.topbar = s.topbarCollapsed ? "collapsed" : "";
  document.documentElement.dataset.quick = s.quickbarHidden ? "hidden" : "";
  document.documentElement.style.setProperty("--quick-w", s.quickbarWidth + "px");
  const collapse = $("#btnCollapse");
  if (collapse) collapse.title = (s.topbarCollapsed ? "展开顶栏" : "收起顶栏") + "（Ctrl+Shift+B）";
  for (const btn of document.querySelectorAll("[data-theme-opt]")) {
    btn.setAttribute("aria-checked", btn.dataset.themeOpt === s.theme ? "true" : "false");
  }
}

function persist(patch) {
  try {
    if ("theme" in patch) localStorage.setItem("kz.theme", patch.theme);
    const ui = {};
    for (const key of UI_KEYS) if (key in patch) ui[key] = patch[key];
    if (Object.keys(ui).length) {
      const current = JSON.parse(localStorage.getItem("kz.ui") || "{}");
      localStorage.setItem("kz.ui", JSON.stringify(Object.assign(current, ui)));
    }
  } catch (e) { /* localStorage 不可用时静默 */ }
  scheduleSync();
}

function scheduleSync() {
  clearTimeout(syncTimer);
  syncTimer = setTimeout(async () => {
    const s = store.get();
    try {
      await putSettings({
        theme: s.theme,
        topbarCollapsed: s.topbarCollapsed,
        quickbarWidth: s.quickbarWidth,
        quickbarHidden: s.quickbarHidden,
        topbarStats: s.topbarStats
      });
    } catch (err) {
      console.warn("设置同步失败", err);
    }
  }, 500);
}

function setStatus(text, tone) {
  const node = $("#status");
  const label = $("#statusText");
  if (label) label.textContent = text;
  if (node) {
    node.classList.remove("warn", "bad");
    if (tone) node.classList.add(tone);
  }
}

function renderStatus() {
  const override = store.get("statusOverride");
  if (override) {
    setStatus(override, "");
    return;
  }
  const selected = store.get("cardsSelection") || 0;
  if (selected > 0) {
    setStatus("已选 " + selected + " 张 · 可送入测评白板");
  } else {
    setStatus(statusBase.text, statusBase.tone);
  }
}

function focusCardSearch() {
  if (location.hash === "#/cards") {
    window.dispatchEvent(new Event("kz:focus-search"));
  } else {
    store.set({ focusCardSearch: true });
    location.hash = "#/cards";
  }
}

function closeMenus() {
  for (const id of ["themeMenu", "statMenu"]) {
    const menu = $("#" + id);
    if (menu) menu.hidden = true;
  }
  for (const id of ["btnTheme", "statsBtn"]) {
    const btn = $("#" + id);
    if (btn) btn.setAttribute("aria-expanded", "false");
  }
}

function toggleMenu(menuId, btnId) {
  const menu = $("#" + menuId);
  const btn = $("#" + btnId);
  if (!menu || !btn) return;
  const open = menu.hidden;
  closeMenus();
  menu.hidden = !open;
  btn.setAttribute("aria-expanded", open ? "true" : "false");
}

function buildThemeMenu() {
  const menu = $("#themeMenu");
  if (!menu) return;
  menu.innerHTML = "";
  for (const [title, mode] of [["浅色", "light"], ["深色", "dark"]]) {
    const group = document.createElement("div");
    group.className = "theme-group";
    group.textContent = title;
    menu.appendChild(group);
    for (const theme of THEME_LIST.filter((t) => t.mode === mode)) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.dataset.themeOpt = theme.id;
      btn.setAttribute("role", "menuitemradio");
      btn.setAttribute("aria-checked", "false");
      const swatch = document.createElement("span");
      swatch.className = "sw";
      swatch.style.background = "linear-gradient(135deg, " + theme.base + " 50%, " + theme.accent + " 50%)";
      const label = document.createElement("span");
      label.textContent = theme.name;
      btn.appendChild(swatch);
      btn.appendChild(label);
      menu.appendChild(btn);
    }
  }
}

function buildStatMenu() {
  const menu = $("#statMenu");
  if (!menu) return;
  menu.innerHTML = "";
  const title = document.createElement("div");
  title.className = "menu-title";
  title.textContent = "顶栏数据";
  menu.appendChild(title);
  for (const def of STAT_DEFS) {
    const label = document.createElement("label");
    label.className = "menu-check";
    const box = document.createElement("input");
    box.type = "checkbox";
    box.dataset.stat = def.key;
    const text = document.createElement("span");
    text.textContent = def.label;
    label.appendChild(box);
    label.appendChild(text);
    menu.appendChild(label);
  }
  menu.addEventListener("change", (ev) => {
    const box = ev.target.closest("input[data-stat]");
    if (!box) return;
    const key = box.dataset.stat;
    const current = new Set(store.get("topbarStats") || []);
    if (box.checked) current.add(key); else current.delete(key);
    const next = STAT_DEFS.map((d) => d.key).filter((k) => current.has(k));
    store.set({ topbarStats: next });
  });
}

function renderStats() {
  const slots = $("#statSlots");
  if (!slots) return;
  const stats = store.get("stats") || {};
  const keys = (store.get("topbarStats") || []).filter((k) => STAT_DEFS.some((d) => d.key === k));
  slots.innerHTML = "";
  if (!keys.length) {
    const hint = document.createElement("span");
    hint.className = "stat-empty";
    hint.textContent = "数据";
    slots.appendChild(hint);
    return;
  }
  for (const key of keys) {
    const def = STAT_DEFS.find((d) => d.key === key);
    const node = document.createElement("span");
    node.className = "stat";
    const value = document.createElement("b");
    value.textContent = stats[def.field] === undefined ? "—" : String(stats[def.field]);
    const label = document.createElement("span");
    label.textContent = def.label;
    node.appendChild(value);
    node.appendChild(label);
    slots.appendChild(node);
  }
  const menu = $("#statMenu");
  if (menu) {
    for (const box of menu.querySelectorAll("input[data-stat]")) {
      box.checked = keys.includes(box.dataset.stat);
    }
  }
}

// ---- 快捷栏 · 压缩包四按钮（DIY / 卡组库）----
// 直接锚点下载：必须在点击手势内同步触发（fetch→blob 的程序化下载会被
// 浏览器「自动下载多个文件」拦截）；文件名取服务端 Content-Disposition。
function downloadPack(path) {
  const a = document.createElement("a");
  a.href = path;
  // 兜底文件名：成功路径以服务端 Content-Disposition 为准；失败（无该头）
  // 时触发下载而非整页导航到错误 JSON
  a.download = "kards-pack.zip";
  document.body.appendChild(a);
  a.click();
  a.remove();
}

function showPackReport(data) {
  const body = el("div", "trash-list");
  const groups = [
    ["已导入（" + ((data.decks || []).length) + "）", data.decks || [], (d) => [d.name, d.cards + " 张"]],
    ["跳过（" + ((data.skipped || []).length) + "）", data.skipped || [], (s) => [s.name || "（未命名）", s.reason || ""]],
    ["失败（" + ((data.errors || []).length) + "）", data.errors || [], (e) => [e.name || "（未命名）", e.error || ""]]
  ];
  for (const [heading, rows, fmt] of groups) {
    if (!rows.length) continue;
    body.appendChild(el("div", "menu-title", heading));
    for (const row of rows) {
      const [left, right] = fmt(row);
      const line = el("div", "trash-row");
      line.appendChild(el("span", "", left));
      line.appendChild(el("span", "tiny", right));
      body.appendChild(line);
    }
  }
  openModal({
    title: "卡组库导入报告",
    body,
    footer: [{ label: "关闭", onClick: (close) => close() }]
  });
}

function importDecksPack(file) {
  if (!file) return;
  if (!/\.zip$/i.test(file.name)) { toast("请选择 .zip 压缩包", "warn"); return; }
  const reader = new FileReader();
  reader.onload = async () => {
    try {
      const data = await api("/api/import/decks", { method: "POST", body: { data: String(reader.result || "").split(",")[1] || "" } });
      const skipped = data.skipped || [];
      const errors = data.errors || [];
      toast(
        "已导入 " + data.imported + " 套卡组"
        + (skipped.length ? "，跳过 " + skipped.length + " 条" : "")
        + (errors.length ? "，失败 " + errors.length + " 条" : ""),
        data.imported ? "ok" : "warn"
      );
      if (skipped.length || errors.length) showPackReport(data);
      // 卡组库页若开着会响应 kz:data 刷新列表；不在本页则下次进入自然重载
      window.dispatchEvent(new Event("kz:data"));
    } catch (err) { toast("导入失败：" + err.message, "bad"); }
  };
  reader.readAsDataURL(file);
}

function bindChrome() {
  $("#btnCollapse").addEventListener("click", () => {
    store.set({ topbarCollapsed: !store.get("topbarCollapsed") });
  });

  const searchmini = $(".searchmini");
  if (searchmini) {
    searchmini.title = "搜索卡牌 / 卡组（Ctrl+K）";
    searchmini.addEventListener("click", focusCardSearch);
  }

  $("#btnTheme").addEventListener("click", (ev) => {
    ev.stopPropagation();
    toggleMenu("themeMenu", "btnTheme");
  });
  $("#themeMenu").addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-theme-opt]");
    if (!btn) return;
    store.set({ theme: btn.dataset.themeOpt });
    closeMenus();
    toast("主题已切换：" + btn.textContent.trim());
  });

  $("#statsBtn").addEventListener("click", (ev) => {
    ev.stopPropagation();
    toggleMenu("statMenu", "statsBtn");
  });

  document.addEventListener("click", (ev) => {
    if (!ev.target.closest(".menu") && !ev.target.closest("#btnTheme") && !ev.target.closest("#statsBtn")) {
      closeMenus();
    }
  });

  const quick = $("#quick");
  const grip = $("#quickGrip");
  let dragging = false;
  grip.addEventListener("pointerdown", (ev) => {
    dragging = true;
    grip.setPointerCapture(ev.pointerId);
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
  });
  grip.addEventListener("pointermove", (ev) => {
    if (!dragging) return;
    const width = Math.min(280, Math.max(160, ev.clientX));
    store.set({ quickbarWidth: Math.round(width) });
  });
  const stopDrag = () => {
    dragging = false;
    document.body.style.cursor = "";
    document.body.style.userSelect = "";
  };
  grip.addEventListener("pointerup", stopDrag);
  grip.addEventListener("pointercancel", stopDrag);
  grip.addEventListener("dblclick", () => {
    store.set({ quickbarHidden: !store.get("quickbarHidden") });
  });
  const restore = $("#quickRestore");
  if (restore) restore.addEventListener("click", () => store.set({ quickbarHidden: false }));

  for (const btn of document.querySelectorAll("[data-soon]")) {
    btn.addEventListener("click", () => toast(btn.dataset.soon + " 将在后续阶段接入", "warn"));
  }

  const decksPackFile = $("#decksPackFile");
  if (decksPackFile) {
    decksPackFile.addEventListener("change", () => {
      const file = decksPackFile.files && decksPackFile.files[0];
      decksPackFile.value = "";
      importDecksPack(file);
    });
  }
  for (const btn of document.querySelectorAll("[data-pack]")) {
    btn.addEventListener("click", () => {
      const kind = btn.dataset.pack;
      if (kind === "decks-export") downloadPack("/api/export/decks");
      else if (kind === "diy-export") downloadPack("/api/export/diy");
      else if (kind === "decks-import") { if (decksPackFile) decksPackFile.click(); }
      else if (kind === "diy-import") { location.hash = "#/diy"; toast("请在 DIY 页导入"); }
    });
  }

  document.addEventListener("keydown", (ev) => {
    const mod = ev.ctrlKey || ev.metaKey;
    if (!mod && ev.key !== "Escape") return;
    if (mod && ev.key.toLowerCase() === "k") {
      ev.preventDefault();
      focusCardSearch();
    } else if (mod && ev.shiftKey && ev.key.toLowerCase() === "b") {
      ev.preventDefault();
      store.set({ topbarCollapsed: !store.get("topbarCollapsed") });
    } else if (mod && ev.shiftKey && ev.key.toLowerCase() === "l") {
      ev.preventDefault();
      store.set({ quickbarHidden: !store.get("quickbarHidden") });
    } else if (mod && ev.key.toLowerCase() === "b") {
      ev.preventDefault();
      store.set({ quickbarHidden: !store.get("quickbarHidden") });
    } else if (mod && ev.key === ",") {
      ev.preventDefault();
      location.hash = "#/settings";
    } else if (ev.key === "Escape") {
      closeMenus();
    }
  });

  window.addEventListener("resize", closeMenus);
}

function updateNav(nav) {
  for (const btn of document.querySelectorAll(".navbtn[data-route]")) {
    btn.classList.toggle("active", btn.dataset.route === nav);
  }
}

async function loadHealth() {
  try {
    const health = await getHealth();
    store.set({ health });
    const official = health.official || {};
    if (official.ok) {
      statusBase = {
        text: "本地模式 · 127.0.0.1:" + health.port + " · 官方库 " + official.cards + " 卡 / " + official.relations + " 关系",
        tone: ""
      };
    } else {
      statusBase = { text: "官方库异常：" + (official.error || "数量与预期不符"), tone: "warn" };
    }
    if (!health.userDb || !health.userDb.exists) statusBase = { text: "用户库未就绪", tone: "bad" };
    renderStatus();
    window.dispatchEvent(new Event("kz:data"));
  } catch (err) {
    statusBase = { text: "本地服务未就绪：" + err.message, tone: "bad" };
    renderStatus();
  }
}

async function loadMeta() {
  try {
    store.set({ meta: await getMeta() });
    window.dispatchEvent(new Event("kz:data"));
  } catch (err) {
    console.warn("meta 读取失败", err);
  }
}

async function loadStats() {
  try {
    const stats = await api("/api/stats");
    store.set({ stats });
    window.dispatchEvent(new Event("kz:data"));
  } catch (err) {
    console.warn("stats 读取失败", err);
  }
}

async function loadSettings() {
  try {
    const data = await getSettings();
    const settings = (data && data.settings) || {};
    store.set({ settings });
    const patch = {};
    const localTheme = localStorage.getItem("kz.theme");
    if (!localTheme && settings.theme && THEMES.includes(settings.theme)) patch.theme = settings.theme;
    if (!localStorage.getItem("kz.ui")) {
      if (settings.topbarCollapsed) patch.topbarCollapsed = true;
      if (settings.quickbarHidden) patch.quickbarHidden = true;
      if (Number.isFinite(settings.quickbarWidth)) patch.quickbarWidth = settings.quickbarWidth;
    }
    if (Array.isArray(settings.topbarStats)) {
      patch.topbarStats = STAT_DEFS.map((d) => d.key).filter((k) => settings.topbarStats.includes(k));
    }
    if (Object.keys(patch).length) store.set(patch);
  } catch (err) {
    console.warn("设置读取失败", err);
  }
}

async function boot() {
  loadLocal();
  applyDom();
  buildThemeMenu();
  buildStatMenu();
  renderStats();
  store.subscribe((_state, patch) => {
    if ("theme" in patch || "topbarCollapsed" in patch || "quickbarWidth" in patch || "quickbarHidden" in patch) applyDom();
    if ("stats" in patch || "topbarStats" in patch) renderStats();
    if ("cardsSelection" in patch || "statusOverride" in patch) renderStatus();
    if ("theme" in patch || "topbarStats" in patch || UI_KEYS.some((key) => key in patch)) persist(patch);
  });
  bindChrome();
  const router = new Router({
    view: $("#view"),
    onNavigate: (nav) => {
      updateNav(nav);
      if (store.get("cardsSelection")) store.set({ cardsSelection: 0 });
      if (store.get("statusOverride")) store.set({ statusOverride: null });
    }
  });
  router.start();
  await Promise.allSettled([loadHealth(), loadMeta(), loadStats(), loadSettings()]);
  if (!router.current) updateNav("/");
}

boot();
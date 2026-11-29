// analysis.js —— P6 卡组数据分析：三栏 + F1–F36 + SVG 图表
import { api } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";
import { openModal, confirmDialog } from "../ui/modal.js";
import { lineChart, barChart, comboBars, PALETTE, fmt } from "../charts.js";

const PCT = (v) => v == null || Number.isNaN(Number(v)) ? "—" : (Number(v) * 100).toFixed(2) + "%";
const NUM = (v, d = 2) => v == null || Number.isNaN(Number(v)) ? "—" : Number(v).toFixed(d);

const state = {
  deck: null,
  params: null,
  result: null,
  p: "first",
  loading: false,
  pending: false,
  timer: null,
  dirty: false,
  overlay: null,
  routeCount: 2
};

let page = null;
let refs = {};

function sumDeck(deck) {
  return (deck.counts ? Object.values(deck.counts).reduce((a, c) => a + (Number(c) || 0), 0) : 0);
}

function defaultParams(deck) {
  const total = deck.totalWithHq || (deck.validation && deck.validation.totalWithHq) || (sumDeck(deck) + (deck.hqCode ? 1 : 0));
  return {
    M: total || 40,
    deckTotal: total || 40,
    x_s: 4, h_s: 4, k: 1, b: 0, q: 0.9,
    tstar: 4, t1: 2, t2: 5, t: 1,
    strategy: "new", p: "first",
    targets: [],
    retrievalEnabled: false, ts: 3, j: 0,
    routesEnabled: false, routes: []
  };
}

function targetIds() {
  return (state.params && state.params.targets || []).map((t) => t.cardId);
}

function targetById(id) {
  if (!state.deck) return null;
  return (state.deck.cards || []).find((c) => c.cardId === id) || null;
}

function paramsForApi() {
  const p = state.params;
  return {
    M: p.M, deckTotal: p.deckTotal, x_s: p.x_s, h_s: p.h_s, k: p.k, b: p.b, q: p.q,
    tstar: p.tstar, t: p.t, t1: p.t1, t2: p.t2, strategy: p.strategy, p: p.p,
    targets: p.targets.map((t) => ({ cardId: t.cardId, c: t.c })),
    retrievalEnabled: !!p.retrievalEnabled, ts: p.ts, j: p.j,
    routesEnabled: !!p.routesEnabled, routeCount: state.routeCount, routes: p.routes
  };
}

async function loadDeck(deckId) {
  try {
    const deck = await api("/api/decks/" + encodeURIComponent(deckId));
    state.deck = deck;
    let defaults = defaultParams(deck);
    let saved = null;
    try {
      const s = await api("/api/analysis/" + encodeURIComponent(deckId));
      saved = s && s.params;
    } catch (e) { /* ignore */ }
    if (saved && Array.isArray(saved.targets) && saved.targets.length) {
      const valid = saved.targets.filter((t) => targetById(t.cardId));
      if (valid.length) {
        defaults = Object.assign(defaults, saved, { targets: valid.map((t) => ({ cardId: t.cardId, c: Math.max(1, Number(t.c) || 1) })) });
        const total2 = deck.totalWithHq || (deck.validation && deck.validation.totalWithHq) || (sumDeck(deck) + (deck.hqCode ? 1 : 0));
        if (saved.deckTotal && Number(saved.deckTotal) !== Number(total2)) defaults.M = total2;
        defaults.deckTotal = total2;
        state.routeCount = Math.max(1, Math.min(6, Number(saved.routeCount) || (Array.isArray(saved.routes) ? saved.routes.length : 0) || 2));
      }
    }
    if (!defaults.targets.length && deck.cards && deck.cards.length) {
      defaults.targets = [{ cardId: deck.cards[0].cardId, c: 1 }];
    }
    state.params = defaults;
    state.p = defaults.p || "first";
    state.dirty = false;
    renderAll();
    await compute(true);
  } catch (err) {
    toast("导入卡组失败：" + err.message, "bad");
  }
}

function toggleTarget(cardId) {
  if (!state.params) return;
  const row = (state.deck.cards || []).find((c) => c.cardId === cardId);
  if (!row) return;
  const idx = state.params.targets.findIndex((t) => t.cardId === cardId);
  if (idx >= 0) state.params.targets.splice(idx, 1);
  else {
    if (state.params.targets.length >= 4) { toast("目标种类最多 4 种，请先移除一张", "warn"); return; }
    state.params.targets.push({ cardId, c: 1 });
  }
  state.params.routes = [];
  renderAll();
  scheduleCompute();
}

function renderAll() {
  renderDeck();
  renderParams();
  refs.kpi = page.querySelector("#anKpi");
  refs.margins = page.querySelector("#anMargins");
  refs.empty.hidden = !!state.deck;
  renderKpis();
  renderCharts();
  renderStatus();
  page.classList.toggle("has-deck", !!state.deck);
}

function renderDeck() {
  if (!refs.deckList) return;
  refs.deckList.innerHTML = "";
  if (!state.deck) {
    refs.deckName.textContent = "未导入卡组";
    refs.deckMeta.textContent = "从卡组库导入后，点选目标牌";
    refs.deckImport.hidden = false;
    refs.deckClear.hidden = true;
    refs.empty.hidden = false;
    return;
  }
  refs.deckName.textContent = state.deck.name || "未命名卡组";
  const hq = state.deck.hq ? " · " + (state.deck.hq.name || "总部") : "";
  const total = state.deck.totalWithHq || (state.deck.validation && state.deck.validation.totalWithHq) || (sumDeck(state.deck) + (state.deck.hqCode ? 1 : 0));
  refs.deckMeta.textContent = total + " 张（M=" + state.params.M + "）" + hq;
  refs.deckImport.textContent = "换卡组";
  refs.deckImport.hidden = false;
  refs.deckClear.hidden = false;
  refs.empty.hidden = true;
  const ids = targetIds();
  for (const row of state.deck.cards || []) {
    const card = row.card || {};
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "an-card" + (ids.includes(row.cardId) ? " on" : "");
    btn.dataset.id = row.cardId;
    const img = document.createElement("img");
    img.loading = "lazy";
    img.src = card.thumb || "";
    img.alt = "";
    btn.appendChild(img);
    const info = document.createElement("span");
    info.className = "an-card-info";
    info.appendChild(el("b", "", card.name || row.cardId));
    info.appendChild(el("i", "", "费用 " + (card.cost == null ? "—" : card.cost) + " · ×" + row.count));
    btn.appendChild(info);
    const target = state.params.targets.find((t) => t.cardId === row.cardId);
    if (target) btn.appendChild(el("em", "an-target", "y=" + row.count + " · c=" + target.c));
    refs.deckList.appendChild(btn);
  }
}

function targetParamRows() {
  if (!state.params || !state.params.targets.length) return '<div class="an-hint">在左侧卡组面板点选 1–4 张目标牌</div>';
  return state.params.targets.map((t) => {
    const row = targetById(t.cardId) || {};
    const card = row.card || {};
    return '<div class="an-target-row"><span class="an-target-name">' + esc(card.name || t.cardId) + '<i>y=' + (row.count || "?") + '</i></span>' +
      '<label>c <input type="number" min="1" max="' + Math.max(1, row.count || 9) + '" value="' + t.c + '" data-target-c="' + esc(t.cardId) + '"></label>' +
      '<button type="button" class="iconbtn" data-target-remove="' + esc(t.cardId) + '">×</button></div>';
  }).join("");
}

function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function renderParams() {
  if (!refs.params) return;
  const p = state.params;
  if (!p) { refs.params.innerHTML = '<div class="an-hint">未导入卡组</div>'; return; }
  const num = (label, key, step = 1, min = 0, max = 99) => '<label class="an-field">' + label + '<input type="number" data-param="' + key + '" value="' + p[key] + '" min="' + min + '" max="' + max + '" step="' + step + '"></label>';
  refs.params.innerHTML =
    '<div class="an-group"><h3><b>1</b> 模型输入</h3>' +
      '<div class="an-grid2">' + num("M 卡组总张数", "M", 1, 1, 60) + '<div class="an-readonly">n 目标种类 <b>' + p.targets.length + '</b></div>' +
      '<div class="an-readonly">Y 目标总张数 <b id="anY">' + (state.result ? state.result.Y : "—") + '</b></div><div class="an-readonly">T_c 最晚牌位 <b id="anTc">' + (state.result ? state.result.kpi[state.p].T_c : "—") + '</b></div></div>' +
      '<div class="an-label">起手优先（KPI/图表口径）</div><div class="an-seg" id="anP"><button data-p="first" class="' + (state.p === "first" ? "on" : "") + '">先手</button><button data-p="second" class="' + (state.p === "second" ? "on" : "") + '">后手</button></div>' +
      '<div class="an-grid2">' + num("先手起手 x_s", "x_s", 1, 1, 10) + num("后手起手 h_s", "h_s", 1, 1, 10) + '</div></div>' +
    '<div class="an-group"><h3><b>2</b> 起手与调度</h3><div class="an-targets" id="anTargets">' + targetParamRows() + '</div>' +
      '<label class="an-field">调度策略<select data-param="strategy"><option value="new"' + (p.strategy === "new" ? " selected" : "") + '>新：每种留到 c_i（当前）</option><option value="old"' + (p.strategy === "old" ? " selected" : "") + '>旧：全留目标</option><option value="none"' + (p.strategy === "none" ? " selected" : "") + '>不调度</option></select></label></div>' +
    '<div class="an-group"><h3><b>3</b> 时间轴</h3><div class="an-grid2">' + num("回合游标 t", "t", 1, 1, 30) + num("关键回合 t*", "tstar", 1, 1, 30) + '</div><div class="an-grid2">' + num("窗口起 t1", "t1", 1, 1, 30) + num("窗口止 t2", "t2", 1, 1, 30) + '</div><div class="an-grid2">' + num("分位点 q", "q", 0.01, 0.01, 0.99) + '<div class="an-readonly">口径 <b>概率百分比</b></div></div></div>' +
    '<div class="an-group"><h3><b>4</b> 核心指标 <span class="an-pill">只读</span></h3><div class="an-kpi" id="anKpi"></div></div>' +
    '<div class="an-group"><h3><b>5</b> 调度与构筑边际</h3><div id="anMargins" class="an-margins"></div></div>' +
    '<div class="an-group"><h3><b>6</b> 可变过牌速度</h3><div class="an-grid2">' + num("每回合抽牌 k", "k", 1, 1, 10) + num("调度后额外抽 b", "b", 1, 0, 30) + '</div><div class="an-hint">k=1、b=0 时退化为 F1–F31 基线；KPI 中的 E[Z_s] 已按 L(t) 重算。</div></div>' +
    '<div class="an-group"><h3><b>7</b> 检索</h3><label class="an-check"><input type="checkbox" data-param="retrievalEnabled"' + (p.retrievalEnabled ? " checked" : "") + '> 启用单次检索（F35）</label><div class="an-grid2">' + num("检索回合 t_s", "ts", 1, 1, 30) + '<label class="an-field">检索种类 j<select data-param="j">' + p.targets.map((t, i) => '<option value="' + i + '"' + (Number(p.j) === i ? " selected" : "") + '>' + esc((targetById(t.cardId) || {}).card?.name || t.cardId) + '</option>').join("") + '</select></label></div><div class="an-hint">检索关时图表显示基线；开启后对比检索前后 S_t。</div></div>' +
    '<div class="an-group"><h3><b>8</b> 多路线</h3><label class="an-check"><input type="checkbox" data-param="routesEnabled"' + (p.routesEnabled ? " checked" : "") + '> 启用多路线并集（F36）</label><div class="an-grid2"><label class="an-field">路线数<input type="number" id="anRouteCount" min="1" max="6" value="' + state.routeCount + '"></label><span class="an-hint">每条路线按当前目标顺序设置 c</span></div><div id="anRoutes" class="an-routes"></div></div>' +
    '<div class="an-group an-persist"><button class="btn" id="anReset" type="button">参数恢复默认</button><span class="an-hint">参数随计算写入 analysis_states，重开恢复。</span></div>';
  refs.kpi = page.querySelector("#anKpi");
  refs.margins = page.querySelector("#anMargins");
  renderTargetRows();
  renderMargins();
  renderRoutes();
  bindParamEvents();
}

function renderTargetRows() {
  const box = page && page.querySelector("#anTargets");
  if (box) {
    box.innerHTML = targetParamRows();
    bindTargetEvents();
  }
}

function bindTargetEvents() {
  const box = page.querySelector("#anTargets");
  if (!box) return;
  for (const inp of box.querySelectorAll("[data-target-c]")) {
    inp.addEventListener("change", () => {
      const t = state.params.targets.find((x) => x.cardId === inp.dataset.targetC);
      if (t) t.c = Math.max(1, Math.min(9, Number(inp.value) || 1));
      scheduleCompute();
    });
  }
  for (const btn of box.querySelectorAll("[data-target-remove]")) {
    btn.addEventListener("click", () => {
      state.params.targets = state.params.targets.filter((x) => x.cardId !== btn.dataset.targetRemove);
      renderAll();
      scheduleCompute();
    });
  }
}

function bindParamEvents() {
  const root = refs.params;
  for (const input of root.querySelectorAll("[data-param]")) {
    const key = input.dataset.param;
    const handler = () => {
      if (input.type === "checkbox") state.params[key] = input.checked;
      else if (key === "strategy") state.params[key] = input.value;
      else if (key === "j") state.params[key] = Number(input.value) || 0;
      else state.params[key] = Number(input.value);
      state.dirty = true;
      if (key === "M") {
        const meta = page.querySelector("#anDeckMeta");
        const total = state.deck ? (state.deck.totalWithHq || (state.deck.validation && state.deck.validation.totalWithHq) || (sumDeck(state.deck) + (state.deck.hqCode ? 1 : 0))) : 0;
        if (meta) meta.textContent = total + " 张（M=" + state.params.M + "）";
      }
      if (key === "retrievalEnabled" || key === "routesEnabled") { renderParams(); }
      if (key === "routesEnabled") renderRoutes();
      scheduleCompute();
    };
    input.addEventListener(input.tagName === "SELECT" || input.type === "checkbox" ? "change" : "input", handler);
    input.addEventListener("change", handler);
  }
  const pSeg = root.querySelector("#anP");
  if (pSeg) {
    pSeg.addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-p]");
      if (!btn) return;
      state.p = btn.dataset.p;
      state.params.p = state.p;
      renderParams();
      scheduleCompute();
    });
  }
  const routeCount = root.querySelector("#anRouteCount");
  if (routeCount) routeCount.addEventListener("change", () => {
    state.routeCount = Math.max(1, Math.min(6, Number(routeCount.value) || 1));
    state.params.routes = [];
    renderRoutes();
    renderParams();
    scheduleCompute();
  });
  const reset = root.querySelector("#anReset");
  if (reset) reset.addEventListener("click", () => {
    const deck = state.deck;
    state.params = defaultParams(deck);
    state.params.targets = [{ cardId: deck.cards[0].cardId, c: 1 }];
    state.p = "first";
    renderAll();
    scheduleCompute();
  });
}

function renderRoutes() {
  const box = page && page.querySelector("#anRoutes");
  if (!box) return;
  const p = state.params;
  if (!p || !p.routesEnabled) {
    box.innerHTML = '<div class="an-hint">开启后，任意一条路线达标即算达标；单次调度统一按各路线 c 的最大值保留。</div>';
    return;
  }
  while (p.routes.length < state.routeCount) p.routes.push(p.targets.map((t) => t.c));
  p.routes = p.routes.slice(0, state.routeCount).map((r) => p.targets.map((t, i) => Math.max(0, Math.min(9, Number(r[i] == null ? t.c : r[i]) || 0))));
  box.innerHTML = p.routes.map((route, ri) => '<div class="an-route"><b>路线 ' + (ri + 1) + '</b>' +
    p.targets.map((t, i) => '<label>' + esc((targetById(t.cardId) || {}).card?.name || t.cardId) + ' <input type="number" min="0" max="9" value="' + route[i] + '" data-route="' + ri + ':' + i + '"></label>').join("") + '</div>').join("");
  for (const inp of box.querySelectorAll("[data-route]")) {
    inp.addEventListener("change", () => {
      const [ri, i] = inp.dataset.route.split(":").map(Number);
      if (!p.routes[ri]) return;
      p.routes[ri][i] = Math.max(0, Math.min(9, Number(inp.value) || 0));
      scheduleCompute();
    });
  }
}

function renderKpis() {
  if (!refs.kpi) return;
  if (page) {
    const yNode = page.querySelector("#anY"), tcNode = page.querySelector("#anTc");
    if (yNode) yNode.textContent = state.result ? String(state.result.Y) : "—";
    if (tcNode) tcNode.textContent = state.result ? String(state.result.kpi[state.p].T_c) : "—";
  }
  refs.kpi.innerHTML = "";
  if (!state.result) { refs.kpi.innerHTML = '<div class="an-hint">选目标牌后自动计算</div>'; return; }
  const k = state.result.kpi[state.p];
  const items = [
    ["S_t", PCT(k.S_cursor)], ["S_t*", PCT(k.S_tstar)], ["E[D]", NUM(k.E_D)], ["Z_D", String(k.Z_D)], ["E[Z_s]", NUM(k.E_Zs)],
    ["σ_D", NUM(k.sigma)], ["CV_D", NUM(k.CV)], ["η_D", NUM(k.eta_D)], ["η_Z*", NUM(k.eta_Zstar)],
    ["C_b", NUM(k.Cb)], ["C_b^phys", NUM(k.Cb_phys)], ["t_q", String(k.t_q)], ["CTE_q", NUM(k.CTE)], ["S_nat", PCT(k.S_nat)],
    ["E[d]", NUM(k.E_d)], ["E[Z_phys]", NUM(k.E_Zphys)]
  ];
  for (const [label, value] of items) {
    const div = el("div", "an-kpi-item");
    div.appendChild(el("span", "", label));
    div.appendChild(el("b", "", value));
    refs.kpi.appendChild(div);
  }
}

function renderMargins() {
  const box = refs.margins || (page && page.querySelector("#anMargins"));
  if (!box) return;
  if (!state.result) { box.innerHTML = '<div class="an-hint">—</div>'; return; }
  const r = state.result;
  const p = state.p;
  const names = (state.deck?.cards || []).filter((c) => targetIds().includes(c.cardId)).map((c) => c.card?.name || c.cardId);
  const strat = r.strategies[p] || {};
  const rows = ["none", "old", "new"].map((st) => '<tr><td>' + ({ none: "不调度", old: "旧：全留", new: "新：留到 c_i" }[st]) + '</td><td>' + NUM(strat[st]?.E_D) + '</td><td>' + PCT(strat[st]?.S_tstar) + '</td></tr>').join("");
  const m = r.margins[p] || {};
  const swaps = (m.swaps || []).map((x) => '<div class="an-margin-row"><span>换入 ' + esc(names[x.i] || x.i) + '</span><b>' + (x.delta == null ? "—" : (x.delta >= 0 ? "+" : "") + NUM(x.delta)) + '</b></div>').join("");
  const thin = '<div class="an-margin-row"><span>压缩 1 张非目标</span><b>' + (m.thin ? "+" + NUM(m.thin.delta) : "—") + '</b></div>';
  const bots = (m.bottlenecks || []).map((x) => '<div class="an-margin-row"><span>阈值 +1 · ' + esc(names[x.i] || x.i) + '</span><b>' + (x.B == null ? "—" : "+" + NUM(x.B) + (x.beta == null ? "" : " · β=" + PCT(x.beta))) + '</b></div>').join("");
  const d = r.delta || {};
  box.innerHTML = '<table class="an-mini"><thead><tr><th>调度策略</th><th>E[D]</th><th>S_t*</th></tr></thead><tbody>' + rows + '</tbody></table>' +
    '<div class="an-margin-row"><span>先后手 ΔE[D]（先−后）</span><b>' + (d.E_D == null ? "—" : (d.E_D >= 0 ? "+" : "") + NUM(d.E_D)) + '</b></div>' +
    '<div class="an-margin-title">换牌 / 压缩边际（正=更快）</div>' + swaps + thin + '<div class="an-margin-title">阈值瓶颈 B_i / β_i（正=更慢）</div>' + bots;
}

function tAt(S, q) {
  for (let t = 1; t < S.length; t++) if (S[t] >= q) return t;
  return S.length - 1;
}

function chartDefs() {
  if (!state.result) return [];
  const r = state.result;
  const p = state.p;
  const q = r.params.q;
  const k = r.kpi[p];
  const ser = r.series[p];
  const t = ser.t;
  const defs = [];
  const xs = (arr) => arr.map((y, i) => ({ x: t[i], y }));
  const add = (key, title, sub, svg, unit = "") => defs.push({ key, title, sub, svg, unit });
  add("St", "S_t · 累计达标概率", "F12/F8 · 纵轴概率，竖线 t*", lineChart({ series: [{ label: "S_t", values: xs(ser.S), color: PALETTE[0] }], xMax: k.Z_D, tStar: r.params.tstar, xLabel: "回合 t", yLabel: "S_t" }));
  add("ft", "f_t · 恰好达标概率", "F12 · 每回合增量", barChart({ items: xs(ser.f).map((d) => ({ label: String(d.x), value: d.y })), xLabel: "回合 t", yLabel: "f_t", percent: true, tStar: r.params.tstar }));
  add("ht", "h_t · 条件达标率", "F23 · 风险率", lineChart({ series: [{ label: "h_t", values: xs(ser.h), color: PALETTE[2] }], xMax: k.Z_D, tStar: r.params.tstar, xLabel: "回合 t", yLabel: "h_t" }));
  add("Rt", "R_t · 条件剩余回合", "F24 · 已拖到 t 的平均剩余", lineChart({ series: [{ label: "R_rem", values: xs(ser.R), color: PALETTE[3] }], xMax: k.Z_D, tStar: r.params.tstar, xLabel: "回合 t", yLabel: "回合" }));
  add("quant", "分位 / 尾部 CTE", "F19/F25 · q=" + q.toFixed(2) + " · t_q=" + k.t_q, barChart({ items: [
    { label: "t_q", value: k.t_q, color: PALETTE[0] }, { label: "t50", value: tAt(r.series[p].S, 0.5) },
    { label: "t70", value: tAt(r.series[p].S, 0.7) }, { label: "t90", value: tAt(r.series[p].S, 0.9) },
    { label: "CTE", value: k.CTE, color: PALETTE[2] }
  ], xLabel: "指标", yLabel: "回合" }));
  const bots = (r.margins[p]?.bottlenecks || []);
  const targetName = (i) => {
    const id = (r.targets && r.targets[i] && r.targets[i].cardId) || targetIds()[i];
    const row = state.deck && (state.deck.cards || []).find((c) => c.cardId === id);
    return (row && row.card && row.card.name) || ("类型" + (i + 1));
  };
  add("bottleneck", "瓶颈 β_i", "F29 · 哪类牌拖慢达标", barChart({ items: bots.map((x) => ({ label: targetName(x.i), value: x.beta || 0 })), percent: true, xLabel: "目标种类", yLabel: "β_i" }));
  const strat = r.strategies[p] || {};
  const baseE = strat.new?.E_D || 0;
  add("strategy", "调度策略 G_π", "F27 · 相对当前规则的期望回合差", barChart({ items: [
    { label: "不调度", value: (strat.none?.E_D || baseE) - baseE, color: PALETTE[2] }, { label: "旧·全留", value: (strat.old?.E_D || baseE) - baseE, color: PALETTE[3] }, { label: "新·留 c", value: (strat.new?.E_D || baseE) - baseE, color: PALETTE[0] }
  ], xLabel: "策略", yLabel: "G_π 回合" }));
  const sw = r.margins[p]?.swaps || [];
  add("margin", "换牌 / 压缩边际", "F28 · 正=期望回合减少", barChart({ items: sw.map((x, i) => ({ label: "换入" + (i + 1), value: x.delta || 0 })).concat([{ label: "压缩", value: r.margins[p]?.thin?.delta || 0 }]), xLabel: "操作", yLabel: "ΔE[D]" }));
  add("hand", "起手分布 A_k", "F1–F3 · 概率最高的 8 个 k 向量", barChart({ items: (r.hands[p] || []).slice(0, 8).map((h) => ({ label: "(" + h.k.join(",") + ")", value: h.p })), percent: true, xLabel: "手牌向量 k", yLabel: "概率" }));
  const ret = r.retrieval;
  if (ret.enabled) {
    add("retrieval", "检索前后对比", "F35 · t_s=" + ret.ts + " · 种类 " + (ret.j + 1), lineChart({ series: [
      { label: "基线", values: xs(ret.series[p].baseline.slice(1)), color: PALETTE[4], dash: true },
      { label: "检索", values: xs(ret.series[p].search.slice(1)), color: PALETTE[1] }
    ], xMax: k.Z_D, tStar: r.params.tstar, xLabel: "回合 t", yLabel: "S_t" }));
  } else {
    add("retrieval", "检索对比", "F35 · 未启用", '<div class="chart-placeholder">在参数第 7 节开启检索后显示</div>');
  }
  if (r.routes) {
    add("routes", "多路线并集", "F36 · 任一满足即达标", lineChart({ series: [
      { label: "并集", values: xs(r.routes.series[p].S.slice(1)), color: PALETTE[0] }
    ], xMax: k.Z_D, tStar: r.params.tstar, xLabel: "回合 t", yLabel: "S_t" }));
  } else {
    add("routes", "多路线并集", "F36 · 未启用", '<div class="chart-placeholder">在参数第 8 节开启多路线后显示</div>');
  }
  add("eff", "物理 / 归一化效率", "F14/F17/F18 · 越高越好", barChart({ items: [
    { label: "η_D", value: k.eta_D }, { label: "η_Z*", value: k.eta_Zstar },
    { label: "1/(1+C_b)", value: 1 / (1 + k.Cb) }, { label: "1/(1+C_b^phys)", value: 1 / (1 + (k.Cb_phys || 0)) }
  ], percent: true, xLabel: "指标", yLabel: "归一化值" }));
  return defs;
}

function renderCharts() {
  if (!refs.grid) return;
  refs.grid.innerHTML = "";
  const defs = chartDefs();
  if (!defs.length) {
    refs.grid.innerHTML = '<div class="an-chart-empty">导入卡组并点选目标牌后显示图表</div>';
    return;
  }
  const countNode = page.querySelector("#anChartCount");
  if (countNode) countNode.textContent = defs.length + " 张";
  for (const def of defs) {
    const card = el("button", "an-chart-card");
    card.type = "button";
    card.dataset.chart = def.key;
    card.appendChild(el("div", "an-chart-title", def.title));
    card.appendChild(el("div", "an-chart-sub", def.sub));
    const svg = el("div", "an-chart-svg");
    svg.innerHTML = def.svg;
    card.appendChild(svg);
    refs.grid.appendChild(card);
  }
  if (state.overlay) renderOverlay();
}

function renderStatus() {
  if (!refs.status) return;
  if (!state.deck) {
    refs.status.textContent = "未导入卡组";
    return;
  }
  if (!state.result) {
    refs.status.textContent = state.loading ? "计算中…" : "选目标牌后计算";
    return;
  }
  const k = state.result.kpi[state.p];
  refs.status.textContent = "已计算 · " + (state.p === "first" ? "先手" : "后手") + " · S" + state.result.params.tstar + "=" + PCT(k.S_tstar) + " · 期望 " + NUM(k.E_D) + " 回合";
}

function scheduleCompute() {
  state.dirty = true;
  clearTimeout(state.timer);
  state.timer = setTimeout(() => compute(false), 260);
}

async function compute(silent) {
  if (!state.deck || !state.params.targets.length) {
    state.result = null;
    renderKpis(); renderCharts(); renderStatus();
    return;
  }
  if (state.loading) { state.pending = true; return; }
  state.loading = true;
  const deckId = state.deck.id;
  renderStatus();
  try {
    const result = await api("/api/analysis/compute", { method: "POST", body: { deckId, params: paramsForApi() } });
    if (!state.deck || state.deck.id !== deckId) return;
    state.result = result;
    state.dirty = false;
    if (result.M && Number(result.M) !== Number(state.params.M)) {
      state.params.M = result.M;
      const mInput = page && page.querySelector('[data-param="M"]');
      if (mInput) mInput.value = String(result.M);
    }
    for (const tgt of (result.targets || [])) {
      const local = state.params.targets.find((x) => x.cardId === tgt.cardId);
      if (local) local.c = tgt.c;
      const cInput = page && page.querySelector('[data-target-c="' + CSS.escape(tgt.cardId) + '"]');
      if (cInput) cInput.value = String(tgt.c);
    }
    renderKpis(); renderMargins(); renderCharts(); renderStatus();
    if (!silent && result.warnings && result.warnings.length) toast("分析提示：" + result.warnings[0], "warn");
  } catch (err) {
    if (!silent && state.deck && state.deck.id === deckId) toast("计算失败：" + err.message, "bad");
  } finally {
    state.loading = false;
    if (state.pending) { state.pending = false; compute(false); }
    else renderStatus();
  }
}

function renderOverlay() {
  if (!refs.overlay) return;
  const key = state.overlay;
  const def = chartDefs().find((d) => d.key === key);
  if (!def) { closeOverlay(); return; }
  refs.overlay.hidden = false;
  page.classList.add("overlay-open");
  refs.overlayTitle.textContent = def.title;
  const chart = refs.overlay.querySelector("#anOverlayChart");
  chart.innerHTML = def.svg;
  refs.overlaySub.textContent = def.sub;
  refs.overlayT.value = state.params.tstar;
}

function openOverlay(key) {
  state.overlay = key;
  renderOverlay();
}

function closeOverlay() {
  state.overlay = null;
  if (refs.overlay) refs.overlay.hidden = true;
  if (page) page.classList.remove("overlay-open");
}

async function importDeckModal() {
  try {
    const data = await api("/api/decks?mode=official");
    const body = el("div", "an-import-list");
    if (!(data.items || []).length) {
      body.appendChild(el("div", "an-hint", "卡组库为空，先去卡组库新建一套。"));
    }
    for (const deck of data.items || []) {
      const btn = el("button", "an-import-row");
      btn.type = "button";
      btn.appendChild(el("b", "", deck.name));
      btn.appendChild(el("span", "", (deck.mainName || "") + (deck.allyName ? " · " + deck.allyName : "") + " · " + (deck.totalWithHq || deck.cardCount || 0) + " 张"));
      btn.addEventListener("click", () => { close(); loadDeck(deck.id); });
      body.appendChild(btn);
    }
    const modal = openModal({
      title: "从卡组库导入", body, className: "an-import-modal",
      footer: [{ label: "取消", onClick: (close) => close() }]
    });
    const close = () => modal.close();
  } catch (err) {
    toast("读取卡组库失败：" + err.message, "bad");
  }
}

async function clearDeck() {
  if (!state.deck) return;
  if (state.dirty) {
    const ok = await confirmDialog({
      title: "清空导入",
      message: "当前参数有未保存修改。清空后会移除本卡组已保存的分析参数（卡组库数据不受影响），继续吗？",
      okText: "清空", cancelText: "取消", danger: true
    });
    if (!ok) return;
  }
  const deckId = state.deck.id;
  try { await api("/api/analysis/" + encodeURIComponent(deckId), { method: "DELETE" }); } catch (e) { /* ignore */ }
  state.deck = null; state.params = null; state.result = null; state.overlay = null;
  closeOverlay();
  renderAll();
  toast("已清空导入");
}

function renderShell() {
  page = el("section", "analysis-page");
  page.innerHTML =
    '<aside class="an-deck-panel">' +
      '<div class="an-panel-head"><div><span class="an-eyebrow">卡组</span><h2 id="anDeckName">未导入卡组</h2><p id="anDeckMeta">从卡组库导入后，点选目标牌</p></div><button class="btn" id="anImport" type="button">导入</button></div>' +
      '<div class="an-deck-list" id="anDeckList"></div>' +
      '<div class="an-deck-foot"><button class="btn danger" id="anClear" type="button">清空导入</button><span class="an-hint">清空分析导入并删除保存参数，不删除卡组库数据。</span></div>' +
    '</aside>' +
    '<aside class="an-param-panel"><div class="an-panel-head an-param-head"><div><span class="an-eyebrow">参数</span><h2>F1–F36</h2></div><span class="an-pill">1–8 节</span></div><div class="an-params" id="anParams"></div><div class="an-param-status" id="anStatus">未导入卡组</div></aside>' +
    '<main class="an-chart-panel">' +
      '<div class="an-chart-head"><div><span class="an-eyebrow">图表</span><h2>卡组数据分析</h2></div><div class="an-chart-actions"><span id="anChartCount"></span><button class="btn" id="anRefresh" type="button">重算</button></div></div>' +
      '<div class="an-chart-grid" id="anChartGrid"></div>' +
      '<div class="an-empty" id="anEmpty"><div class="an-empty-inner"><h3>还没有导入卡组</h3><p>从卡组库导入一套卡组，点选 1–4 张目标牌即可开始 F1–F36 分析。</p><button class="btn primary" id="anEmptyImport" type="button">从卡组库导入</button></div></div>' +
      '<div class="an-overlay" id="anOverlay" hidden><div class="an-overlay-box"><div class="an-overlay-head"><div><span class="an-eyebrow">图表放大</span><h3 id="anOverlayTitle"></h3><p id="anOverlaySub"></p></div><div class="an-overlay-actions"><label class="an-field">t* <input type="number" id="anOverlayT" min="1" max="30"></label><button class="btn" id="anOverlayClose" type="button">关闭</button></div></div><div class="an-overlay-chart" id="anOverlayChart"></div></div></div>' +
    '</main>';
  return page;
}

function getOrCreateEl(container, tag, className) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  container.appendChild(node);
  return node;
}

export default async function render({ view }) {
  view.innerHTML = "";
  const shell = renderShell();
  view.appendChild(shell);
  refs = {
    deckList: shell.querySelector("#anDeckList"), deckName: shell.querySelector("#anDeckName"),
    deckMeta: shell.querySelector("#anDeckMeta"), deckImport: shell.querySelector("#anImport"),
    deckClear: shell.querySelector("#anClear"), params: shell.querySelector("#anParams"),
    status: shell.querySelector("#anStatus"), grid: shell.querySelector("#anChartGrid"),
    empty: shell.querySelector("#anEmpty"), overlay: shell.querySelector("#anOverlay"),
    overlayTitle: shell.querySelector("#anOverlayTitle"), overlaySub: shell.querySelector("#anOverlaySub"),
    overlayT: shell.querySelector("#anOverlayT"),
    kpi: null, margins: null
  };
  refs.deckImport.addEventListener("click", importDeckModal);
  refs.deckList.addEventListener("click", (ev) => {
    const card = ev.target.closest(".an-card");
    if (card) toggleTarget(card.dataset.id);
  });
  const emptyImport = shell.querySelector("#anEmptyImport");
  if (emptyImport) emptyImport.addEventListener("click", importDeckModal);
  refs.deckClear.addEventListener("click", clearDeck);
  refs.grid.addEventListener("click", (ev) => {
    const card = ev.target.closest(".an-chart-card");
    if (card) openOverlay(card.dataset.chart);
  });
  shell.querySelector("#anOverlayClose").addEventListener("click", closeOverlay);
  shell.querySelector("#anRefresh").addEventListener("click", () => compute(false));
  shell.querySelector("#anOverlayT").addEventListener("change", () => {
    state.params.tstar = Math.max(1, Math.min(30, Number(shell.querySelector("#anOverlayT").value) || 1));
    scheduleCompute();
  });
  shell.querySelector("#anOverlay").addEventListener("click", (ev) => { if (ev.target.id === "anOverlay") closeOverlay(); });
  const wanted = store.get("analysisDeckId");
  if (wanted) {
    store.set({ analysisDeckId: null });
    await loadDeck(wanted);
  } else {
    renderAll();
  }
  return () => {};
}
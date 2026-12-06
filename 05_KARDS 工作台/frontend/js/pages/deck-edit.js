// deck-edit.js —— P4 卡组编辑器（三栏 / 拖拽 / 自动保存 / 撤销重做）
import { api, getSettings } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";
import { openModal } from "../ui/modal.js";
import { barChart } from "../charts.js";
import { NATIONS, nationInfo, nationIcon } from "./decks.js";

const COSTS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 15];
const TYPES = [
  { value: "步兵单位", label: "步兵" },
  { value: "坦克单位", label: "坦克" },
  { value: "火炮单位", label: "火炮" },
  { value: "战斗机单位", label: "战斗机" },
  { value: "轰炸机单位", label: "轰炸机" },
  { value: "指令", label: "指令" },
  { value: "反制", label: "反制" }
];
const RARITIES = ["铁卡", "铜卡", "银卡", "金卡"];
const RELATIONS = [
  { value: "衍生", label: "从属" },
  { value: "老兵", label: "老兵" },
  { value: "衍生物", label: "衍生物" }
];
const POOLS = [
  { value: "活跃", label: "现役" },
  { value: "预备", label: "预备" }
];
const LIMIT = { 铁卡: 4, 铜卡: 3, 银卡: 2, 金卡: 1 };

const state = {
  deck: null,
  counts: {},
  order: [],
  candidates: [],
  filters: { q: "", cost: new Set(), type: new Set(), rarity: new Set(), relation: new Set(), pool: new Set() },
  inverse: false,
  sort: "cost",
  undo: [],
  redo: [],
  saveTimer: null,
  saving: false,
  dirty: false,
  dragFromRow: null,
  rowOver: false,
  lastOverOverview: false
};

let page = null;
let refs = {};

function snapshot() {
  return JSON.stringify({ counts: state.counts, order: state.order });
}

function pushUndo() {
  state.undo.push(snapshot());
  if (state.undo.length > 80) state.undo.shift();
  state.redo = [];
}

function applySnapshot(text) {
  const data = JSON.parse(text);
  state.counts = data.counts;
  state.order = data.order;
  renderAll();
  scheduleSave();
}

function canUndo() { return state.undo.length > 0; }
function canRedo() { return state.redo.length > 0; }

function undo() {
  if (!canUndo()) return;
  state.redo.push(snapshot());
  applySnapshot(state.undo.pop());
}

function redo() {
  if (!canRedo()) return;
  state.undo.push(snapshot());
  applySnapshot(state.redo.pop());
}

function cardById(id) {
  return state.candidates.find((c) => c.id === id) || null;
}

function maxOf(rarity) {
  return LIMIT[rarity] || 4;
}

function allyGoldBlocked(card) {
  if (!state.deck) return false;
  if (state.deck.allyGoldAllowed) return false;
  return card.nation === state.deck.allyNation && card.rarity === "金卡";
}

function canAdd(card) {
  if (!card || !card.playable) return false;
  if (allyGoldBlocked(card)) return false;
  return (state.counts[card.id] || 0) < maxOf(card.rarity);
}

function changeCard(cardId, delta) {
  const card = cardById(cardId);
  if (!card) return;
  const before = state.counts[cardId] || 0;
  let next = before + delta;
  if (next < 0) next = 0;
  if (next > maxOf(card.rarity)) {
    toast("「" + card.name + "」同名上限 " + maxOf(card.rarity) + " 张", "warn");
    next = maxOf(card.rarity);
  }
  if (next === before) return;
  pushUndo();
  state.counts[cardId] = next;
  if (next === 0) {
    delete state.counts[cardId];
    state.order = state.order.filter((id) => id !== cardId);
  } else if (before === 0) {
    state.order.push(cardId);
  }
  renderAll();
  scheduleSave();
}

function scheduleSave() {
  state.dirty = true;
  updateStatus();
  clearTimeout(state.saveTimer);
  state.saveTimer = setTimeout(save, 800);
}

async function save({ silent = true } = {}) {
  if (!state.deck || state.saving) return;
  state.saving = true;
  updateStatus();
  clearTimeout(state.saveTimer);
  try {
    const name = refs.name.value.trim() || state.deck.name;
    const cards = Object.entries(state.counts).map(([cardId, count]) => ({ cardId, count }));
    const data = await api("/api/decks/" + encodeURIComponent(state.deck.id), {
      method: "PUT", body: { name, cards }
    });
    state.deck = Object.assign({}, state.deck, data);
    state.dirty = false;
    if (!silent) toast("已保存");
    renderStats();
    updateStatus();
  } catch (err) {
    toast("自动保存失败：" + err.message, "bad");
  } finally {
    state.saving = false;
    updateStatus();
  }
}

function updateStatus() {
  if (!state.deck || !page || !page.isConnected) return;
  const v = (state.deck && state.deck.validation) || {};
  const total = (v.totalWithHq || 0) + "/40";
  const name = refs.name ? refs.name.value.trim() || state.deck.name : state.deck.name;
  const badge = state.saving ? "保存中…" : state.dirty ? "未保存…" : "自动保存";
  store.set({ statusOverride: badge + " · " + name + " · " + total + (v.errors && v.errors.length ? " · 有校验问题" : " 合规") });
}

function filteredCandidates() {
  const q = state.filters.q.toLowerCase();
  const nations = [state.deck.mainNation, state.deck.allyNation, "11中立"];
  return state.candidates.filter((card) => {
    if (!nations.includes(card.nation)) return false;
    if (!card.playable) return false;
    if (q && !(card.name + " " + (card.english || "")).toLowerCase().includes(q)) return false;
    const selected = (key) => state.filters[key];
    const pick = (selectedSet, hit) => {
      if (!selectedSet.size) return true;
      return state.inverse ? !hit : hit;
    };
    if (!pick(selected("cost"), selected("cost").has(card.cost))) return false;
    if (!pick(selected("type"), selected("type").has(card.type))) return false;
    if (!pick(selected("rarity"), selected("rarity").has(card.rarity))) return false;
    if (!pick(selected("relation"), (card.relations || []).some((r) => selected("relation").has(r)))) return false;
    if (!pick(selected("pool"), selected("pool").has(card.pool))) return false;
    return true;
  });
}

function candidateTile(card) {
  const node = el("article", "cand" + (canAdd(card) ? "" : " full"));
  node.dataset.id = card.id;
  node.draggable = canAdd(card);
  const img = document.createElement("img");
  img.loading = "lazy";
  img.src = card.thumb;
  img.alt = card.name;
  node.appendChild(img);
  const plus = el("button", "cand-plus", "+");
  plus.type = "button";
  plus.disabled = !canAdd(card);
  plus.title = canAdd(card) ? "加入卡组" : allyGoldBlocked(card) ? "盟国不可带金卡" : "已达同名上限";
  plus.addEventListener("click", (ev) => {
    ev.stopPropagation();
    changeCard(card.id, 1);
  });
  node.appendChild(plus);
  const count = state.counts[card.id] || 0;
  if (count) node.appendChild(el("span", "cand-count", "×" + count));
  const foot = el("div", "cand-foot");
  foot.appendChild(el("span", "cand-cost", String(card.cost)));
  foot.appendChild(el("span", "cand-name", card.name));
  node.appendChild(foot);
  if (card.nation === "11中立") node.appendChild(el("span", "cand-tag", "中立"));
  else if (card.nation === state.deck.allyNation) node.appendChild(el("span", "cand-tag ally", "盟"));
  node.addEventListener("dragstart", (ev) => {
    if (!canAdd(card)) { ev.preventDefault(); return; }
    ev.dataTransfer.setData("text/plain", card.id);
    ev.dataTransfer.effectAllowed = "copy";
  });
  return node;
}

function renderCandidates() {
  const items = filteredCandidates();
  refs.candCount.textContent = String(items.length);
  refs.candSelected.textContent = String(Object.values(state.counts).reduce((a, b) => a + b, 0));
  refs.candGrid.innerHTML = "";
  for (const card of items) refs.candGrid.appendChild(candidateTile(card));
  if (!items.length) refs.candGrid.appendChild(el("div", "tiny", "没有符合条件的候选卡"));
}

function overviewList() {
  const rows = state.order.map((id) => ({ id, card: cardById(id), count: state.counts[id] || 0 })).filter((r) => r.card && r.count > 0);
  if (state.sort === "cost-desc") rows.sort((a, b) => (b.card.cost - a.card.cost) || a.card.name.localeCompare(b.card.name));
  else if (state.sort === "type") rows.sort((a, b) => String(a.card.type).localeCompare(String(b.card.type)) || (a.card.cost - b.card.cost));
  else if (state.sort === "rarity") {
    const order = { 铁卡: 0, 铜卡: 1, 银卡: 2, 金卡: 3 };
    rows.sort((a, b) => (order[a.card.rarity] - order[b.card.rarity]) || (a.card.cost - b.card.cost));
  } else rows.sort((a, b) => (a.card.cost - b.card.cost) || a.card.name.localeCompare(b.card.name));
  return rows;
}

function renderOverview() {
  const rows = overviewList();
  refs.ovList.innerHTML = "";
  refs.ovCount.textContent = String(rows.reduce((a, r) => a + r.count, 0));
  if (!rows.length) {
    refs.ovList.appendChild(el("div", "tiny", "空卡组：从左侧搜索加卡，或把候选卡拖进来"));
  }
  rows.forEach((row, idx) => {
    const node = el("div", "ov-row");
    node.draggable = true;
    node.dataset.id = row.id;
    const cost = el("div", "ov-cost");
    cost.appendChild(el("b", "", String(row.card.cost)));
    if (row.card.actionCost !== null && row.card.actionCost !== undefined) cost.appendChild(el("i", "", String(row.card.actionCost)));
    node.appendChild(cost);
    node.appendChild(el("div", "ov-name", row.card.name));
    const star = el("span", "ov-star" + (row.card.nation === state.deck.mainNation ? " main" : row.card.nation === "11中立" ? " neutral" : " ally"), "★");
    star.title = row.card.nation === state.deck.mainNation ? "主国" : "盟国";
    node.appendChild(star);
    const art = document.createElement("img");
    art.className = "ov-art";
    art.loading = "lazy";
    art.src = "/art/" + encodeURIComponent(row.id) + ".jpg";
    art.alt = "";
    node.appendChild(art);
    const qty = el("div", "ov-qty");
    const minus = el("button", "ov-btn", "−");
    minus.type = "button";
    minus.addEventListener("click", (ev) => { ev.stopPropagation(); changeCard(row.id, -1); });
    const num = el("b", "", String(row.count));
    const plus = el("button", "ov-btn", "+");
    plus.type = "button";
    plus.addEventListener("click", (ev) => { ev.stopPropagation(); changeCard(row.id, 1); });
    qty.appendChild(minus); qty.appendChild(num); qty.appendChild(plus);
    node.appendChild(qty);
    const grip = el("span", "ov-grip", "⠿");
    node.appendChild(grip);
    node.addEventListener("dragstart", (ev) => {
      state.dragFromRow = row.id;
      ev.dataTransfer.setData("text/plain", row.id);
      ev.dataTransfer.effectAllowed = "move";
      node.classList.add("dragging");
    });
    node.addEventListener("dragend", () => {
      node.classList.remove("dragging");
      if (state.dragFromRow && !state.lastOverOverview) changeCard(state.dragFromRow, -1);
      state.dragFromRow = null;
    });
    node.addEventListener("dragover", (ev) => {
      ev.preventDefault();
      state.rowOver = true;
      node.classList.add("drop-target");
    });
    node.addEventListener("dragleave", () => node.classList.remove("drop-target"));
    node.addEventListener("drop", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      node.classList.remove("drop-target");
      const incoming = ev.dataTransfer.getData("text/plain");
      if (!incoming) return;
      if (state.counts[incoming] !== undefined && state.order.includes(incoming)) {
        state.order = state.order.filter((id) => id !== incoming);
        const at = state.order.indexOf(row.id);
        state.order.splice(at >= 0 ? at : state.order.length, 0, incoming);
        pushUndo();
        renderOverview();
        return;
      }
      changeCard(incoming, 1);
    });
    refs.ovList.appendChild(node);
  });
}

function renderStats() {
  const v = (state.deck && state.deck.validation) || {};
  const vals = {
    main: v.mainCount || 0,
    ally: v.allyCount || 0,
    total: v.totalWithHq || 0
  };
  refs.statMain.textContent = vals.main;
  refs.statAlly.textContent = vals.ally;
  refs.statTotal.textContent = vals.total;
  refs.statMain.parentNode.classList.toggle("over", vals.main > (v.mainCap || 28));
  refs.statAlly.parentNode.classList.toggle("over", vals.ally > (v.allyCap || 12));
  refs.statTotal.parentNode.classList.toggle("over", vals.total > (v.totalCap || 40));
  refs.badgeAllyGold.textContent = (v.errors || []).some((e) => String(e).startsWith("盟国金卡")) ? "盟国金卡 ×" : "盟国无金卡 ✓";
  refs.badgeAllyGold.classList.toggle("bad", (v.errors || []).some((e) => String(e).startsWith("盟国金卡")));
  refs.badgeLimit.textContent = (v.errors || []).some((e) => String(e).startsWith("同名上限")) ? "同名上限 ×" : "同名上限 ✓";
  refs.badgeLimit.classList.toggle("bad", (v.errors || []).some((e) => String(e).startsWith("同名上限")));
  if (refs.capsBtn) refs.capsBtn.hidden = state.deck.mode !== "diy";
}

function renderAll() {
  renderCandidates();
  renderOverview();
  renderStats();
  updateStatus();
}

function renderFilters() {
  refs.filterChips.innerHTML = "";
  const groups = [
    { key: "cost", title: "费用", items: COSTS.map((c) => ({ value: c, label: String(c) })) },
    { key: "type", title: "类型", items: TYPES },
    { key: "rarity", title: "稀有度", items: RARITIES.map((r) => ({ value: r, label: r })) },
    { key: "relation", title: "关系", items: RELATIONS },
    { key: "pool", title: "卡池", items: POOLS }
  ];
  for (const group of groups) {
    const box = el("div", "fgroup");
    box.appendChild(el("div", "fg-title", group.title));
    const chips = el("div", "fg-chips");
    for (const item of group.items) {
      const active = state.filters[group.key].has(item.value);
      const chip = el("button", "chip fchip" + (active ? " on" : ""), item.label);
      chip.type = "button";
      chip.addEventListener("click", () => {
        if (state.filters[group.key].has(item.value)) state.filters[group.key].delete(item.value);
        else state.filters[group.key].add(item.value);
        renderFilters();
        renderCandidates();
      });
      chips.appendChild(chip);
    }
    box.appendChild(chips);
    refs.filterChips.appendChild(box);
  }
}

async function openCaps() {
  const body = el("div", "caps-body");
  const mainLabel = el("label", "caps-row", "主国上限");
  const mainInput = document.createElement("input");
  mainInput.type = "number"; mainInput.min = "0"; mainInput.max = "40";
  mainInput.className = "textinput";
  mainInput.value = String(state.deck.mainCap || 28);
  mainLabel.appendChild(mainInput);
  const allyLabel = el("label", "caps-row", "盟国上限");
  const allyInput = document.createElement("input");
  allyInput.type = "number"; allyInput.min = "0"; allyInput.max = "40";
  allyInput.className = "textinput";
  allyInput.value = String(state.deck.allyCap || 12);
  allyLabel.appendChild(allyInput);
  body.appendChild(mainLabel); body.appendChild(allyLabel);
  openModal({
    title: "DIY 自定义上限",
    body,
    footer: [
      { label: "取消", onClick: (close) => close() },
      { label: "保存", primary: true, onClick: async (close) => {
        try {
          const data = await api("/api/decks/" + encodeURIComponent(state.deck.id), { method: "PUT", body: { mainCap: Number(mainInput.value) || 0, allyCap: Number(allyInput.value) || 0 } });
          state.deck = Object.assign({}, state.deck, data);
          renderStats();
          close();
          toast("上限已保存");
        } catch (err) { toast("保存失败：" + err.message, "bad"); }
      } }
    ]
  });
}

function costCurveData() {
  const bins = [0, 0, 0, 0, 0, 0, 0, 0]; // 0..6 费各一桶，7 费及以上并入最后一桶
  const kinds = { unit: 0, order: 0, counter: 0 };
  for (const [id, count] of Object.entries(state.counts)) {
    const card = cardById(id);
    if (!card || count <= 0) continue;
    const cost = Math.min(7, Math.max(0, Math.round(Number(card.cost) || 0)));
    bins[cost] += count;
    const type = String(card.type || "");
    if (type.indexOf("单位") >= 0) kinds.unit += count;
    else if (type === "指令") kinds.order += count;
    else if (type === "反制") kinds.counter += count;
  }
  return { bins, kinds };
}

function openCostCurve() {
  if (!state.deck) return;
  const { bins, kinds } = costCurveData();
  const body = el("div", "curve-body");
  body.appendChild(el("div", "curve-title", state.deck.name));
  const chartBox = el("div", "curve-chart");
  const peak = Math.max(1, ...bins);
  chartBox.innerHTML = barChart({
    items: bins.map((value, i) => ({ label: i === 7 ? "7+" : String(i), value, color: "var(--accent)" })),
    yMax: Math.max(4, Math.ceil(peak / 2) * 2),
    width: 520, height: 240, xLabel: "费用"
  });
  body.appendChild(chartBox);
  body.appendChild(el("div", "curve-stats",
    "单位牌 " + kinds.unit + " · 指令牌 " + kinds.order + " · 反制牌 " + kinds.counter));
  openModal({
    title: "费用曲线", body, className: "curve-modal",
    footer: [{ label: "关闭", onClick: (close) => close() }]
  });
}

export default async function render({ view, params }) {
  view.innerHTML = "";
  page = el("section", "editor-page");
  page.innerHTML = `
    <aside class="editor-left">
      <div class="ed-name">
        <input class="textinput" id="edName" maxlength="100" placeholder="卡组名称">
        <span class="tiny">默认：主国 + 卡组 + 序号；回车/失焦保存</span>
      </div>
      <div class="ed-section">
        <div class="fp-filter-head"><span class="fp-label">卡组内筛选</span><button class="linkbtn" id="edInverse" type="button" aria-pressed="false">反选</button></div>
        <div class="ed-nations" id="edNations"></div>
        <div class="ct-search ed-search"><svg class="i"><use href="#i-search"/></svg><input id="edSearch" type="search" placeholder="搜索卡组内卡牌"></div>
        <div id="edFilters"></div>
      </div>
    </aside>
    <div class="editor-mid">
      <div class="ed-toolbar">
        <span>候选 <b id="candCount">0</b></span>
        <span>已选 <b id="candSelected">0</b></span>
        <button class="btn" id="edUndo" type="button" title="撤销 Ctrl+Z">↶</button>
        <button class="btn" id="edRedo" type="button" title="重做 Ctrl+Y">↷</button>
        <span class="tiny">把卡牌拖到右侧大览加入；从大览向外拖移除</span>
      </div>
      <div class="cand-grid" id="candGrid"></div>
    </div>
    <aside class="editor-overview" id="overview">
      <div class="ov-head">
        <span>卡牌大览 <b id="ovCount">0</b> 张</span>
        <div class="ov-head-actions">
          <button class="btn ov-curve" id="btnCostCurve" type="button" title="费用曲线">▦ 费用曲线</button>
          <select class="textinput ov-sort" id="ovSort">
            <option value="cost">费用升序</option>
            <option value="cost-desc">费用降序</option>
            <option value="type">类型</option>
            <option value="rarity">稀有度</option>
          </select>
        </div>
      </div>
      <div class="ov-list" id="ovList"></div>
      <div class="ov-bottom">
        <button class="btn caps-btn" id="capsBtn" type="button" hidden>DIY 自定义上限</button>
        <div class="ov-stats">
          <span>主国 <b id="statMain">0</b></span>
          <span>盟国 <b id="statAlly">0</b></span>
          <span>总计 <b id="statTotal">0</b> / 40</span>
        </div>
        <div class="ov-badges">
          <span id="badgeAllyGold">盟国无金卡 ✓</span>
          <span id="badgeLimit">同名上限 ✓</span>
          <button class="btn primary" id="btnSaveExit" type="button">√ 保存并退出</button>
        </div>
      </div>
    </aside>`;
  view.appendChild(page);
  refs = {
    name: page.querySelector("#edName"),
    nations: page.querySelector("#edNations"),
    search: page.querySelector("#edSearch"),
    filterChips: page.querySelector("#edFilters"),
    candGrid: page.querySelector("#candGrid"),
    candCount: page.querySelector("#candCount"),
    candSelected: page.querySelector("#candSelected"),
    ovList: page.querySelector("#ovList"),
    ovCount: page.querySelector("#ovCount"),
    ovSort: page.querySelector("#ovSort"),
    statMain: page.querySelector("#statMain"),
    statAlly: page.querySelector("#statAlly"),
    statTotal: page.querySelector("#statTotal"),
    badgeAllyGold: page.querySelector("#badgeAllyGold"),
    badgeLimit: page.querySelector("#badgeLimit"),
    capsBtn: page.querySelector("#capsBtn"),
    undo: page.querySelector("#edUndo"),
    inverseBtn: page.querySelector("#edInverse"),
    redo: page.querySelector("#edRedo")
  };
  let deck;
  try {
    deck = await api("/api/decks/" + encodeURIComponent(params.id));
  } catch (err) {
    view.innerHTML = "";
    view.appendChild(el("div", "empty", "卡组不存在：" + err.message));
    return;
  }
  state.deck = deck;
  state.counts = {};
  for (const [cid, n] of Object.entries(deck.counts || {})) state.counts[cid] = n;
  state.order = (deck.cards || []).map((c) => c.cardId);
  const nations = [deck.mainNation, deck.allyNation, "11中立"];
  refs.name.value = deck.name;
  refs.nations.innerHTML = "";
  for (const nation of nations) {
    const chip = el("span", "chip on", nation === "11中立" ? "中立" : (nationInfo(nation) || {}).short || nation);
    refs.nations.appendChild(chip);
  }
  refs.name.addEventListener("change", () => { state.dirty = true; scheduleSave(); });
  refs.name.addEventListener("keydown", (ev) => { if (ev.key === "Enter") { ev.target.blur(); } });
  refs.search.addEventListener("input", () => { state.filters.q = refs.search.value.trim(); renderCandidates(); });
  refs.ovSort.addEventListener("change", () => { state.sort = refs.ovSort.value; renderOverview(); });
  page.querySelector("#btnCostCurve").addEventListener("click", openCostCurve);
  refs.undo.addEventListener("click", undo);
  refs.redo.addEventListener("click", redo);
  refs.inverseBtn.addEventListener("click", () => {
    state.inverse = !state.inverse;
    refs.inverseBtn.classList.toggle("on", state.inverse);
    refs.inverseBtn.textContent = state.inverse ? "反选：开" : "反选";
    refs.inverseBtn.setAttribute("aria-pressed", state.inverse ? "true" : "false");
    renderCandidates();
  });
  refs.capsBtn.addEventListener("click", openCaps);
  page.querySelector("#btnSaveExit").addEventListener("click", async () => {
    await save({ silent: false });
    location.hash = "#/decks";
  });
  const ov = page.querySelector("#overview");
  refs.ovList.addEventListener("dragover", (ev) => { ev.preventDefault(); state.lastOverOverview = true; });
  refs.ovList.addEventListener("drop", (ev) => {
    ev.preventDefault();
    state.lastOverOverview = true;
    const incoming = ev.dataTransfer.getData("text/plain");
    if (incoming && !ev.target.closest(".ov-row")) changeCard(incoming, 1);
  });
  ov.addEventListener("dragover", (ev) => { ev.preventDefault(); state.lastOverOverview = true; ov.classList.add("drop-active"); });
  ov.addEventListener("dragleave", (ev) => { if (!ov.contains(ev.relatedTarget)) state.lastOverOverview = false; });
  ov.addEventListener("drop", (ev) => { ev.preventDefault(); state.lastOverOverview = false; ov.classList.remove("drop-active"); });
  page.addEventListener("keydown", (ev) => {
    if (!(ev.ctrlKey || ev.metaKey)) return;
    if (ev.key.toLowerCase() === "z") { ev.preventDefault(); if (ev.shiftKey) redo(); else undo(); }
    else if (ev.key.toLowerCase() === "y") { ev.preventDefault(); redo(); }
  });
  try {
    const params2 = new URLSearchParams();
    params2.set("mode", deck.mode === "diy" ? "mixed" : "official");
    params2.set("nation", nations.join(","));
    params2.set("limit", "2000");
    const data = await api("/api/cards?" + params2.toString());
    state.candidates = data.items || [];
  } catch (err) {
    toast("候选卡加载失败：" + err.message, "bad");
  }
  renderFilters();
  renderAll();
  updateStatus();
}
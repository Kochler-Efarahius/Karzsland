// cards.js —— P3 卡牌库：六组筛选 / 双视图 / 详情抽屉 / 测评白板
import { api } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";

const MODES = [
  { id: "official", label: "官方" },
  { id: "mixed", label: "混合" },
  { id: "diy", label: "DIY" }
];
const VIEWS = [
  { id: "grid", label: "卡图形式" },
  { id: "list", label: "紧凑列表" }
];
const GROUPS = [
  { key: "cost", title: "费用" },
  { key: "series", title: "套装" },
  { key: "pool", title: "卡池" },
  { key: "nation", title: "国家" },
  { key: "rarity", title: "稀有度" },
  { key: "type", title: "类型＋类别" },
  { key: "relation", title: "关系" }
];
const CHUNK = 160;

const state = {
  mode: "official",
  view: "grid",
  q: "",
  filters: { cost: [], series: [], pool: [], nation: [], rarity: [], type: [], relation: [] },
  inverse: false,
  data: null,
  loading: false,
  panelOpen: true,
  selection: new Set(),
  selectedId: null,
  focusSearch: false,
  token: 0,
  timer: null,
  mounted: false
};

let page = null;
let refs = {};

function svgIcon(id) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "i");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", "#" + id);
  svg.appendChild(use);
  return svg;
}

function selectedInGroup(key) {
  return state.filters[key];
}

function hasFilters() {
  return Boolean(state.q) || GROUPS.some((g) => state.filters[g.key].length);
}

function queryString() {
  const params = new URLSearchParams();
  params.set("mode", state.mode);
  params.set("limit", "2000");
  if (state.q) params.set("q", state.q);
  for (const group of GROUPS) {
    const values = state.filters[group.key];
    if (values.length) params.set(group.key, values.join(","));
  }
  if (state.inverse) params.set("inverse", "1");
  return params.toString();
}

async function refresh() {
  const token = ++state.token;
  state.loading = true;
  if (refs.loading) refs.loading.hidden = false;
  try {
    const data = await api("/api/cards?" + queryString());
    if (token !== state.token) return;
    state.data = data;
    renderFilterGroups();
    renderResults();
  } catch (err) {
    if (token === state.token) toast("卡牌加载失败：" + err.message, "bad");
  } finally {
    if (token === state.token) {
      state.loading = false;
      if (refs.loading) refs.loading.hidden = true;
    }
  }
}

function scheduleRefresh() {
  clearTimeout(state.timer);
  state.timer = setTimeout(refresh, 90);
}

function renderSegments() {
  for (const [node, list, active] of [
    [refs.modeSeg, MODES, state.mode],
    [refs.viewSeg, VIEWS, state.view]
  ]) {
    if (!node) continue;
    node.innerHTML = "";
    for (const item of list) {
      const btn = el("button", "segbtn" + (item.id === active ? " on" : ""), item.label);
      btn.type = "button";
      btn.dataset.value = item.id;
      btn.setAttribute("aria-pressed", item.id === active ? "true" : "false");
      node.appendChild(btn);
    }
  }
}

function renderInverse() {
  if (!refs.btnInverse) return;
  refs.btnInverse.classList.toggle("on", state.inverse);
  refs.btnInverse.textContent = state.inverse ? "反选：开" : "反选";
  refs.btnInverse.setAttribute("aria-pressed", state.inverse ? "true" : "false");
}

function renderFilterGroups() {
  const facets = (state.data && state.data.facets) || {};
  const box = refs.filterGroups;
  if (!box) return;
  box.innerHTML = "";
  for (const group of GROUPS) {
    const values = facets[group.key] || [];
    const section = el("div", "fgroup");
    const head = el("div", "fg-head");
    head.appendChild(el("span", "fg-title", group.title));
    const chosen = selectedInGroup(group.key);
    if (chosen.length) {
      const clear = el("button", "fg-clear", "清除");
      clear.type = "button";
      clear.addEventListener("click", () => {
        state.filters[group.key] = [];
        renderFilterGroups();
        scheduleRefresh();
      });
      head.appendChild(clear);
    }
    section.appendChild(head);
    const chips = el("div", "fg-chips");
    for (const facet of values) {
      const active = chosen.includes(String(facet.value));
      const chip = el("button", "chip fchip" + (active ? " on" : ""));
      chip.type = "button";
      chip.dataset.group = group.key;
      chip.dataset.value = String(facet.value);
      chip.setAttribute("aria-pressed", active ? "true" : "false");
      chip.appendChild(el("span", "fc-label", facet.label));
      chip.appendChild(el("em", "fc-count", String(facet.count)));
      chip.addEventListener("click", () => {
        const list = state.filters[group.key];
        const value = String(facet.value);
        const index = list.indexOf(value);
        if (index >= 0) list.splice(index, 1);
        else list.push(value);
        renderFilterGroups();
        scheduleRefresh();
      });
      chips.appendChild(chip);
    }
    if (!values.length) chips.appendChild(el("span", "fg-none", "无可用选项"));
    section.appendChild(chips);
    box.appendChild(section);
  }
}

function cardMatchesSelection(card) {
  return state.selection.has(card.id);
}

function buildGridCard(card) {
  const node = el("article", "cc");
  node.dataset.id = card.id;
  node.tabIndex = 0;
  node.setAttribute("role", "button");
  node.setAttribute("aria-label", card.name + "，点击查看详情");

  const img = document.createElement("img");
  img.className = "cc-img";
  img.loading = "lazy";
  img.decoding = "async";
  img.src = card.thumb;
  img.alt = card.name;
  node.appendChild(img);

  const check = el("button", "cc-check");
  check.type = "button";
  check.title = "选择这张卡（送入测评白板）";
  check.setAttribute("aria-pressed", cardMatchesSelection(card) ? "true" : "false");
  check.appendChild(svgIcon("i-check"));
  check.addEventListener("click", (ev) => {
    ev.stopPropagation();
    toggleSelect(card.id);
  });
  node.appendChild(check);

  const tags = el("div", "cc-tags");
  if (card.isDiy) tags.appendChild(el("span", "tag tag-diy", "DIY"));
  if (!card.playable) tags.appendChild(el("span", "tag tag-token", "衍生物"));
  if (card.relations && card.relations.includes("从属")) tags.appendChild(el("span", "tag tag-rel", "从属"));
  if (tags.childNodes.length) node.appendChild(tags);

  node.classList.toggle("selected", cardMatchesSelection(card));
  node.addEventListener("click", () => openDetail(card.id));
  node.addEventListener("dblclick", () => toast("卡组编辑器（P4）接入后可双击加入卡组", "warn"));
  node.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") { ev.preventDefault(); openDetail(card.id); }
    if (ev.key === " ") { ev.preventDefault(); toggleSelect(card.id); }
  });
  return node;
}

function buildListRow(card) {
  const row = el("div", "lr");
  row.dataset.id = card.id;
  row.tabIndex = 0;

  const check = el("button", "lr-check");
  check.type = "button";
  check.setAttribute("aria-pressed", cardMatchesSelection(card) ? "true" : "false");
  check.appendChild(svgIcon("i-check"));
  check.addEventListener("click", (ev) => {
    ev.stopPropagation();
    toggleSelect(card.id);
  });
  row.appendChild(check);

  const thumb = el("div", "lr-thumb");
  const img = document.createElement("img");
  img.loading = "lazy";
  img.decoding = "async";
  img.src = card.thumb;
  img.alt = "";
  thumb.appendChild(img);
  row.appendChild(thumb);

  row.appendChild(el("span", "lr-cost", card.cost === null ? "—" : String(card.cost)));
  const name = el("span", "lr-name");
  name.appendChild(el("b", "", card.name));
  if (card.english) name.appendChild(el("span", "lr-en", card.english));
  row.appendChild(name);
  row.appendChild(el("span", "lr-type", card.typeName || "—"));
  row.appendChild(el("span", "lr-nation", card.nationName || "—"));
  row.appendChild(el("span", "lr-rarity", card.rarity || "—"));
  row.appendChild(el("span", "lr-series", card.series || "—"));
  const stats = card.type && card.type.indexOf("单位") >= 0 ? (card.attack || 0) + " / " + (card.defense || 0) : "—";
  row.appendChild(el("span", "lr-stats", stats));
  const flags = el("span", "lr-flags");
  if (!card.playable) flags.appendChild(el("span", "tag tag-token", "衍生物"));
  if (card.isDiy) flags.appendChild(el("span", "tag tag-diy", "DIY"));
  row.appendChild(flags);

  row.classList.toggle("selected", cardMatchesSelection(card));
  row.addEventListener("click", () => openDetail(card.id));
  row.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") { ev.preventDefault(); openDetail(card.id); }
    if (ev.key === " ") { ev.preventDefault(); toggleSelect(card.id); }
  });
  return row;
}

function renderResults() {
  const data = state.data;
  if (!data) return;
  const items = data.items || [];
  if (refs.resultCount) refs.resultCount.textContent = data.total + " 张";
  if (refs.matchCount) refs.matchCount.textContent = String(data.total);

  refs.grid.hidden = state.view !== "grid";
  refs.list.hidden = state.view !== "list";
  refs.empty.hidden = items.length > 0;

  if (!items.length) {
    buildEmptyState();
    refs.grid.innerHTML = "";
    refs.list.innerHTML = "";
    return;
  }

  refs.grid.innerHTML = "";
  refs.list.innerHTML = "";
  if (state.view === "grid") {
    for (const card of items) refs.grid.appendChild(buildGridCard(card));
  } else {
    const head = el("div", "lr lr-head");
    head.innerHTML =
      '<span class="lr-check"></span><span class="lr-thumb"></span><span class="lr-cost">费</span>' +
      '<span class="lr-name">卡名</span><span class="lr-type">类型</span><span class="lr-nation">国家</span>' +
      '<span class="lr-rarity">稀有度</span><span class="lr-series">套装</span><span class="lr-stats">攻 / 防</span><span class="lr-flags">标记</span>';
    refs.list.appendChild(head);
    for (const card of items) refs.list.appendChild(buildListRow(card));
  }
  refs.more.textContent = "共 " + data.total + " 张";
}

function buildEmptyState() {
  const data = state.data;
  refs.empty.innerHTML = "";
  const wrap = el("div", "empty");
  if (state.mode === "diy" && !hasFilters()) {
    wrap.appendChild(el("div", "e-title", "DIY 卡库还是空的"));
    wrap.appendChild(el("div", "e-desc", "先在 DIY 编辑器里做一张卡，再回来看它出现在这里。"));
    const actions = el("div", "e-actions");
    const go = el("a", "btn primary", "去 DIY 编辑器");
    go.href = "#/diy";
    actions.appendChild(go);
    wrap.appendChild(actions);
  } else {
    wrap.appendChild(el("div", "e-title", "没有符合条件的卡牌"));
    wrap.appendChild(el("div", "e-desc", "试着放宽筛选条件，或一键清空全部筛选。"));
    const actions = el("div", "e-actions");
    const reset = el("button", "btn primary", "重置全部筛选");
    reset.type = "button";
    reset.addEventListener("click", resetFilters);
    actions.appendChild(reset);
    wrap.appendChild(actions);
  }
  refs.empty.appendChild(wrap);
}

function resetFilters() {
  state.q = "";
  for (const group of GROUPS) state.filters[group.key] = [];
  state.inverse = false;
  renderInverse();
  if (refs.search) refs.search.value = "";
  if (refs.clearSearch) refs.clearSearch.hidden = true;
  renderFilterGroups();
  refresh();
}

function toggleSelect(id) {
  if (state.selection.has(id)) state.selection.delete(id);
  else state.selection.add(id);
  updateSelectionUI();
}

function updateSelectionUI() {
  const count = state.selection.size;
  if (refs.selBar) refs.selBar.hidden = count === 0;
  if (refs.selCount) refs.selCount.textContent = String(count);
  for (const node of document.querySelectorAll(".cc, .lr")) {
    const id = node.dataset.id;
    if (!id) continue;
    const on = state.selection.has(id);
    node.classList.toggle("selected", on);
    const check = node.querySelector(".cc-check, .lr-check");
    if (check) check.setAttribute("aria-pressed", on ? "true" : "false");
  }
  store.set({ cardsSelection: count });
}

function clearSelection() {
  state.selection.clear();
  updateSelectionUI();
}

async function openDetail(id) {
  state.selectedId = id;
  if (refs.drawer) {
    refs.drawer.hidden = false;
    refs.drawer.classList.add("open");
    if (page) page.classList.add("drawer-open");
    refs.drawer.innerHTML = '<div class="dd-loading">读取卡牌…</div>';
  }
  try {
    const card = await api("/api/cards/" + encodeURIComponent(id));
    if (state.selectedId !== id) return;
    renderDetail(card);
  } catch (err) {
    if (state.selectedId === id && refs.drawer) refs.drawer.innerHTML = '<div class="dd-loading">读取失败：' + err.message + "</div>";
  }
}

function closeDetail() {
  state.selectedId = null;
  if (page) page.classList.remove("drawer-open");
  if (refs.drawer) {
    refs.drawer.classList.remove("open");
    setTimeout(() => {
      if (!state.selectedId && refs.drawer) refs.drawer.hidden = true;
    }, 180);
  }
}

function renderDetail(card) {
  const drawer = refs.drawer;
  drawer.innerHTML = "";

  const head = el("div", "dd-head");
  const close = el("button", "iconbtn", "×");
  close.type = "button";
  close.setAttribute("aria-label", "关闭详情");
  close.addEventListener("click", closeDetail);
  head.appendChild(el("div", "dd-eyebrow", (card.nationName || "") + " · " + (card.typeName || "")));
  head.appendChild(close);
  drawer.appendChild(head);
  const body = el("div", "dd-body");

  const img = document.createElement("img");
  img.className = "dd-img";
  img.src = card.image;
  img.alt = card.name;
  body.appendChild(img);

  const title = el("div", "dd-title");
  title.appendChild(el("h2", "", card.name));
  if (card.english) title.appendChild(el("span", "dd-en", card.english));
  const cost = el("span", "dd-cost", card.cost === null ? "—" : String(card.cost));
  cost.title = "费用";
  title.appendChild(cost);
  body.appendChild(title);

  if (card.text) body.appendChild(el("p", "dd-text", card.text));

  const keywords = card.keywords || [];
  if (keywords.length) {
    const kw = el("div", "dd-kw");
    for (const word of keywords) kw.appendChild(el("span", "chip on", word));
    body.appendChild(kw);
  }

  const stats = el("div", "dd-stats");
  const rows = [
    ["费用", card.cost === null ? "—" : String(card.cost)],
    ["行动费用", card.actionCost === null || card.actionCost === undefined ? "—" : String(card.actionCost)],
    ["攻击", card.attack === null || card.attack === undefined ? "—" : String(card.attack)],
    ["防御", card.defense === null || card.defense === undefined ? "—" : String(card.defense)],
    ["稀有度", card.rarity || "—"],
    ["套装", card.series || "—"],
    ["卡池", card.pool || "—"],
    ["导入码", card.importCode || "—"]
  ];
  for (const [key, value] of rows) {
    const row = el("div", "dd-stat");
    row.appendChild(el("span", "k", key));
    row.appendChild(el("span", "v" + (key === "导入码" ? " mono" : ""), value));
    stats.appendChild(row);
  }
  body.appendChild(stats);

  const flags = el("div", "dd-flags");
  flags.appendChild(el("span", "tag " + (card.playable ? "tag-ok" : "tag-token"), card.playable ? "可构筑" : "不可构筑"));
  if (card.isDiy) flags.appendChild(el("span", "tag tag-diy", "DIY"));
  if ((card.relations || []).includes("老兵")) flags.appendChild(el("span", "tag", "老兵"));
  if ((card.relations || []).includes("从属")) flags.appendChild(el("span", "tag", "从属"));
  body.appendChild(flags);

  const related = card.related || [];
  if (related.length) {
    const box = el("div", "dd-related");
    box.appendChild(el("div", "dd-sec-title", "关系卡（" + related.length + "）"));
    for (const item of related) {
      const btn = el("button", "dd-rel");
      btn.type = "button";
      if (item.thumb) {
        const thumb = document.createElement("img");
        thumb.loading = "lazy";
        thumb.src = item.thumb;
        thumb.alt = "";
        btn.appendChild(thumb);
      }
      btn.appendChild(el("span", "dd-rel-name", item.name));
      btn.appendChild(el("span", "pill", item.type + (item.direction === "out" ? " →" : " ←")));
      btn.addEventListener("click", () => openDetail(item.id));
      box.appendChild(btn);
    }
    body.appendChild(box);
  }

  drawer.appendChild(body);
  const actions = el("div", "dd-actions");
  const selectBtn = el("button", "btn gold", state.selection.has(card.id) ? "取消选择" : "加入测评选择");
  selectBtn.type = "button";
  selectBtn.addEventListener("click", () => {
    toggleSelect(card.id);
    selectBtn.textContent = state.selection.has(card.id) ? "取消选择" : "加入测评选择";
  });
  actions.appendChild(selectBtn);
  if (card.importCode) {
    const copy = el("button", "btn", "复制导入码");
    copy.type = "button";
    copy.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(card.importCode);
        toast("已复制导入码：" + card.importCode);
      } catch (e) {
        toast("复制失败，导入码：" + card.importCode, "warn");
      }
    });
    actions.appendChild(copy);
  }
  drawer.appendChild(actions);
}

async function openEvalDialog() {
  const ids = [...state.selection];
  if (!ids.length) {
    toast("先在卡牌上勾选，再送入测评白板", "warn");
    return;
  }
  if (!refs.modal) return;
  refs.modalBody.innerHTML = '<div class="dd-loading">读取白板…</div>';
  refs.modal.hidden = false;
  try {
    const data = await api("/api/boards?type=eval");
    const boards = data.items || [];
    refs.modalBody.innerHTML = "";
    const note = el("p", "modal-note");
    const covered = boards.reduce((sum, board) => {
      const overlap = board.cardIds.filter((id) => state.selection.has(id)).length;
      return sum + (overlap ? 1 : 0);
    }, 0);
    note.textContent = boards.length
      ? "已有 " + boards.length + " 块测评白板" + (covered ? "，其中列出的白板已含部分所选卡（同板重复会自动去重）" : "")
      : "还没有测评白板，先新建一块。";
    refs.modalBody.appendChild(note);

    for (const board of boards) {
      const overlap = board.cardIds.filter((id) => state.selection.has(id)).length;
      const label = el("label", "eval-board");
      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = "evalTarget";
      radio.value = board.id;
      label.appendChild(radio);
      label.appendChild(el("span", "eb-title", board.title));
      label.appendChild(el("span", "eb-count", board.cardCount + " 张"));
      if (overlap) label.appendChild(el("span", "eb-overlap", "含 " + overlap + " 张所选"));
      label.addEventListener("click", () => {
        refs.evalTitle.disabled = true;
      });
      refs.modalBody.appendChild(label);
    }

    const newLabel = el("label", "eval-board eval-board-new");
    const newRadio = document.createElement("input");
    newRadio.type = "radio";
    newRadio.name = "evalTarget";
    newRadio.value = "__new";
    newRadio.checked = true;
    newLabel.appendChild(newRadio);
    newLabel.appendChild(el("span", "eb-title", "新建白板"));
    const titleInput = document.createElement("input");
    titleInput.className = "textinput";
    titleInput.id = "evalTitle";
    titleInput.maxLength = 100;
    titleInput.placeholder = "测评白板 " + (boards.length + 1);
    titleInput.value = "测评白板 " + (boards.length + 1);
    refs.evalTitle = titleInput;
    newLabel.appendChild(titleInput);
    newLabel.addEventListener("click", () => { titleInput.disabled = false; newRadio.checked = true; });
    refs.modalBody.appendChild(newLabel);
    for (const radio of refs.modalBody.querySelectorAll("input[name=evalTarget]")) {
      radio.addEventListener("change", () => {
        if (refs.evalTitle) refs.evalTitle.disabled = radio.value !== "__new";
      });
    }
  } catch (err) {
    refs.modalBody.innerHTML = '<div class="dd-loading">白板读取失败：' + err.message + "</div>";
  }
}

async function confirmEval() {
  const chosen = refs.modalBody.querySelector("input[name=evalTarget]:checked");
  if (!chosen) { toast("先选择一块白板", "warn"); return; }
  const ids = [...state.selection];
  const confirmBtn = refs.evalConfirm;
  confirmBtn.disabled = true;
  try {
    let result;
    if (chosen.value === "__new") {
      const title = (refs.evalTitle && refs.evalTitle.value.trim()) || ("测评白板 " + (document.querySelectorAll(".eval-board").length));
      result = await api("/api/boards", { method: "POST", body: { title, type: "eval", cardIds: ids } });
      toast("已新建白板《" + result.board.title + "》，送入 " + result.added.length + " 张");
    } else {
      const board = (refs.modalBody.querySelector("input[value='" + chosen.value + "']") || {});
      result = await api("/api/boards/" + encodeURIComponent(chosen.value) + "/cards", { method: "POST", body: { cardIds: ids } });
      toast("已送入 " + result.added.length + " 张" + (result.skipped.length ? "，去重跳过 " + result.skipped.length + " 张" : ""));
    }
    if (result.invalid && result.invalid.length) toast("有 " + result.invalid.length + " 张卡不在卡库中，已忽略", "warn");
    closeEvalDialog();
    clearSelection();
  } catch (err) {
    toast("送入失败：" + err.message, "bad");
  } finally {
    confirmBtn.disabled = false;
  }
}

function closeEvalDialog() {
  if (refs.modal) refs.modal.hidden = true;
}

function togglePanel() {
  state.panelOpen = !state.panelOpen;
  if (page) page.classList.toggle("panel-collapsed", !state.panelOpen);
}

function bindEvents() {
  refs.modeSeg.addEventListener("click", (ev) => {
    const btn = ev.target.closest(".segbtn");
    if (!btn) return;
    state.mode = btn.dataset.value;
    renderSegments();
    refresh();
  });
  refs.viewSeg.addEventListener("click", (ev) => {
    const btn = ev.target.closest(".segbtn");
    if (!btn) return;
    state.view = btn.dataset.value;
    renderSegments();
    renderResults();
  });
  refs.fpToggle.addEventListener("click", togglePanel);
  refs.fpExpand.addEventListener("click", togglePanel);
  refs.btnReset.addEventListener("click", resetFilters);
  refs.btnInverse.addEventListener("click", () => {
    state.inverse = !state.inverse;
    renderInverse();
    refresh();
  });
  refs.btnEval.addEventListener("click", openEvalDialog);
  refs.btnSendEval.addEventListener("click", openEvalDialog);
  refs.btnClearSel.addEventListener("click", clearSelection);
  refs.search.addEventListener("input", () => {
    state.q = refs.search.value.trim();
    if (refs.clearSearch) refs.clearSearch.hidden = !state.q;
    scheduleRefresh();
  });
  refs.clearSearch.addEventListener("click", () => {
    state.q = "";
    refs.search.value = "";
    refs.clearSearch.hidden = true;
    scheduleRefresh();
  });
  refs.modalClose.addEventListener("click", closeEvalDialog);
  refs.evalCancel.addEventListener("click", closeEvalDialog);
  refs.evalConfirm.addEventListener("click", confirmEval);
  refs.modal.addEventListener("click", (ev) => { if (ev.target === refs.modal) closeEvalDialog(); });
  document.addEventListener("keydown", onKeydown);
}

function onKeydown(ev) {
  if (!page || !page.isConnected) {
    document.removeEventListener("keydown", onKeydown);
    return;
  }
  if (ev.key === "Escape") {
    if (refs.modal && !refs.modal.hidden) { closeEvalDialog(); return; }
    if (state.selectedId) { closeDetail(); return; }
  }
}

export default async function render({ view }) {
  state.selection = state.selection || new Set();
  view.innerHTML = "";
  page = el("section", "cards-page" + (state.panelOpen ? "" : " panel-collapsed"));
  page.innerHTML = `
    <aside class="filter-panel" id="filterPanel">
      <div class="fp-head">
        <span class="fp-title">筛选</span>
        <button class="iconbtn" id="fpToggle" title="收起筛选面板" aria-label="收起筛选面板"><svg class="i"><use href="#i-panel"/></svg></button>
      </div>
      <div class="fp-body">
        <div class="fp-section">
          <div class="fp-label">模式</div>
          <div class="seg" id="modeSeg"></div>
        </div>
        <div class="fp-section">
          <div class="fp-label">呈现形式</div>
          <div class="seg" id="viewSeg"></div>
        </div>
        <button class="btn gold eval-btn" id="btnEval" type="button"><svg class="i"><use href="#i-chart"/></svg>测评</button>
        <div class="fp-section fp-filters">
          <div class="fp-filter-head"><span class="fp-label">筛选项</span><div class="fp-filter-actions"><button class="linkbtn" id="btnInverse" type="button" aria-pressed="false">反选</button><button class="linkbtn" id="btnResetFilters" type="button">重置</button></div></div>
          <div class="filter-groups" id="filterGroups"></div>
        </div>
        <div class="fp-foot"><b id="matchCount">—</b> 张命中</div>
      </div>
      <button class="fp-expand" id="fpExpand" type="button" title="展开筛选面板"><svg class="i"><use href="#i-panel"/></svg><span>筛选</span></button>
    </aside>
    <div class="cards-main">
      <div class="cards-toolbar">
        <div class="ct-left"><h1>卡牌库</h1><span class="ct-count" id="resultCount">—</span></div>
        <div class="ct-search">
          <svg class="i"><use href="#i-search"/></svg>
          <input id="cardSearch" type="search" placeholder="搜索卡名 / 英文 / 卡牌文本" autocomplete="off" spellcheck="false">
          <button class="ct-clear" id="btnClearSearch" type="button" hidden>×</button>
        </div>
      </div>
      <div class="sel-bar" id="selBar" hidden>
        <span>已选 <b id="selCount">0</b> 张</span>
        <button class="btn primary" id="btnSendEval" type="button">送入测评白板</button>
        <button class="btn" id="btnClearSel" type="button">清空</button>
      </div>
      <div class="cards-scroll" id="cardsScroll">
        <div class="card-grid" id="cardGrid"></div>
        <div class="card-list" id="cardList" hidden></div>
        <div class="cards-empty" id="cardsEmpty" hidden></div>
        <div class="cards-more" id="cardsMore"></div>
        <div class="cards-loading" id="cardsLoading" hidden>正在筛选…</div>
      </div>
    </div>
    <aside class="detail-drawer" id="detailDrawer" hidden aria-label="卡牌详情"></aside>
    <div class="modal-backdrop" id="evalModal" hidden>
      <div class="modal" role="dialog" aria-modal="true" aria-label="送入测评白板">
        <div class="modal-head"><h2>送入测评白板</h2><button class="iconbtn" id="evalClose" type="button" aria-label="关闭">×</button></div>
        <div class="modal-body" id="evalBody"></div>
        <div class="modal-foot">
          <button class="btn" id="evalCancel" type="button">取消</button>
          <button class="btn primary" id="evalConfirm" type="button">送入</button>
        </div>
      </div>
    </div>`;
  view.appendChild(page);

  refs = {
    modeSeg: page.querySelector("#modeSeg"),
    viewSeg: page.querySelector("#viewSeg"),
    filterGroups: page.querySelector("#filterGroups"),
    matchCount: page.querySelector("#matchCount"),
    resultCount: page.querySelector("#resultCount"),
    fpToggle: page.querySelector("#fpToggle"),
    fpExpand: page.querySelector("#fpExpand"),
    btnReset: page.querySelector("#btnResetFilters"),
    btnInverse: page.querySelector("#btnInverse"),
    btnEval: page.querySelector("#btnEval"),
    btnSendEval: page.querySelector("#btnSendEval"),
    btnClearSel: page.querySelector("#btnClearSel"),
    selBar: page.querySelector("#selBar"),
    selCount: page.querySelector("#selCount"),
    search: page.querySelector("#cardSearch"),
    clearSearch: page.querySelector("#btnClearSearch"),
    grid: page.querySelector("#cardGrid"),
    list: page.querySelector("#cardList"),
    empty: page.querySelector("#cardsEmpty"),
    more: page.querySelector("#cardsMore"),
    loading: page.querySelector("#cardsLoading"),
    drawer: page.querySelector("#detailDrawer"),
    modal: page.querySelector("#evalModal"),
    modalBody: page.querySelector("#evalBody"),
    modalClose: page.querySelector("#evalClose"),
    evalCancel: page.querySelector("#evalCancel"),
    evalConfirm: page.querySelector("#evalConfirm"),
    evalNote: null,
    evalTitle: null
  };
  refs.search.value = state.q;
  if (state.q) refs.clearSearch.hidden = false;

  renderSegments();
  renderInverse();
  bindEvents();
  updateSelectionUI();

  const wantedFocus = store.get("focusCardSearch");
  if (wantedFocus) {
    store.set({ focusCardSearch: false });
    refs.search.focus();
    refs.search.select();
  }
  const focusHandler = () => {
    if (!page || !page.isConnected) return;
    refs.search.focus();
    refs.search.select();
  };
  window.addEventListener("kz:focus-search", focusHandler);

  await refresh();
  return () => window.removeEventListener("kz:focus-search", focusHandler);
}
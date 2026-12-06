// decks.js —— P4 卡组库
import { api } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";
import { confirmDialog, openModal } from "../ui/modal.js";

export const NATIONS = [
  { nation: "01德国", short: "德国", en: "GERMANY", icon: "ger" },
  { nation: "02英国", short: "英国", en: "BRITAIN", icon: "eng" },
  { nation: "03日本", short: "日本", en: "JAPAN", icon: "jap" },
  { nation: "04苏联", short: "苏联", en: "SOVIET", icon: "sov" },
  { nation: "05美国", short: "美国", en: "USA", icon: "usa" },
  { nation: "06法国", short: "法国", en: "FRANCE", icon: "fra" },
  { nation: "07意大利", short: "意大利", en: "ITALY", icon: "ita" },
  { nation: "08波兰", short: "波兰", en: "POLAND", icon: "pol" },
  { nation: "09芬兰", short: "芬兰", en: "FINLAND", icon: "fin" },
  { nation: "10澳新", short: "澳新", en: "ANZAC", icon: "anz" }
];
export const MAIN_NATIONS = NATIONS.slice(0, 5);

export function nationInfo(nation) {
  return NATIONS.find((n) => n.nation === nation) || null;
}

export function nationIcon(nation, variant = "k") {
  const info = nationInfo(nation);
  if (!info) return "";
  return "/assets/nations/" + info.icon + "_" + variant + ".png";
}

const state = {
  mode: "official",
  view: "grid",
  main: null,
  ally: null,
  pool: null,
  inverse: false,
  highlighted: false,
  items: [],
  selected: null,
  deleting: false,
  trashCount: 0,
  loading: false
};

let page = null;
let refs = {};

function modeSeg() {
  return [
    { id: "official", label: "官方" },
    { id: "diy", label: "DIY" }
  ];
}

function renderChrome() {
  refs.modeSeg.innerHTML = "";
  for (const item of modeSeg()) {
    const btn = el("button", "segbtn" + (item.id === state.mode ? " on" : ""), item.label);
    btn.type = "button";
    btn.dataset.mode = item.id;
    refs.modeSeg.appendChild(btn);
  }
  refs.viewSeg.innerHTML = "";
  for (const item of [{ id: "grid", label: "卡图形式" }, { id: "list", label: "列表" }]) {
    const btn = el("button", "segbtn" + (item.id === state.view ? " on" : ""), item.label);
    btn.type = "button";
    btn.dataset.view = item.id;
    refs.viewSeg.appendChild(btn);
  }
  if (refs.poolBox) {
    for (const btn of refs.poolBox.querySelectorAll("[data-pool]")) {
      btn.classList.toggle("on", btn.dataset.pool === state.pool);
      btn.setAttribute("aria-pressed", btn.dataset.pool === state.pool ? "true" : "false");
    }
  }
  if (refs.inverseBtn) {
    refs.inverseBtn.classList.toggle("on", state.inverse);
    refs.inverseBtn.textContent = state.inverse ? "反选：开" : "反选";
    refs.inverseBtn.setAttribute("aria-pressed", state.inverse ? "true" : "false");
  }
  for (const btn of page.querySelectorAll("[data-main]")) {
    btn.classList.toggle("on", btn.dataset.main === state.main);
  }
  for (const btn of page.querySelectorAll("[data-ally]")) {
    btn.classList.toggle("on", btn.dataset.ally === state.ally);
    btn.disabled = !state.main || btn.dataset.ally === state.main;
  }
  refs.highlightBtn.classList.toggle("on", state.highlighted);
  refs.trashBtn.querySelectorAll("span")[1].textContent = "回收站" + (state.trashCount ? "（" + state.trashCount + "）" : "");
  refs.filterPanel.hidden = Boolean(state.selected);
  refs.dataPanel.hidden = !state.selected;
  refs.count.textContent = String(state.items.length);
  if (state.selected) {
    refs.dataTitle.textContent = state.selected.name;
    if (refs.btnHighlight) refs.btnHighlight.lastElementChild.textContent = state.selected.highlighted ? "取消高亮" : "高亮";
  }
}

async function load() {
  state.loading = true;
  refs.empty.hidden = true;
  try {
    const params = new URLSearchParams();
    params.set("mode", state.mode);
    if (state.main) params.set("main", state.main);
    if (state.ally) params.set("ally", state.ally);
    if (state.pool) params.set("pool", state.pool);
    if (state.inverse) params.set("inverse", "1");
    if (state.highlighted) params.set("highlighted", "1");
    const data = await api("/api/decks?" + params.toString());
    state.items = data.items || [];
    if (state.selected) {
      state.selected = state.items.find((d) => d.id === state.selected.id) || null;
    }
    try {
      const trash = await api("/api/decks/trash");
      state.trashCount = trash.total || 0;
    } catch (e) { state.trashCount = 0; }
    renderAll();
  } catch (err) {
    toast("卡组加载失败：" + err.message, "bad");
  } finally {
    state.loading = false;
  }
}

function renderAll() {
  renderChrome();
  renderDecks();
  renderDataPanel();
}

function renderDataPanel() {
  if (!state.selected) return;
  const deck = state.selected;
  refs.dataTitle.textContent = deck.name;
  refs.dataMeta.textContent = (deck.mainName || "") + (deck.allyName ? " · 盟国 " + deck.allyName : "") + (deck.hqName ? " · " + deck.hqName : "");
}

function deckTile(deck) {
  const node = el("article", "deck-tile" + (deck.highlighted ? " highlighted" : "") + (state.selected && state.selected.id === deck.id ? " selected" : "") + (deck.mode === "diy" ? " diy" : ""));
  node.dataset.id = deck.id;
  node.tabIndex = 0;
  if (deck.highlighted) {
    const star = el("button", "dt-star on", "★");
    star.type = "button";
    star.title = "取消高亮";
    star.addEventListener("click", async (ev) => {
      ev.stopPropagation();
      await toggleHighlight(deck);
    });
    node.appendChild(star);
  }
  const icon = document.createElement("img");
  icon.className = "dt-icon";
  icon.src = nationIcon(deck.mainNation, "k");
  icon.alt = "";
  node.appendChild(icon);
  node.appendChild(el("div", "dt-name", deck.name));
  const ally = el("div", "dt-ally");
  if (deck.allyNation) {
    const ai = document.createElement("img");
    ai.src = nationIcon(deck.allyNation, "k");
    ai.alt = "";
    ally.appendChild(ai);
    ally.appendChild(el("span", "", "盟国 · " + (deck.allyName || "")));
  }
  node.appendChild(ally);
  node.appendChild(el("div", "dt-count", ((deck.totalWithHq != null ? deck.totalWithHq : deck.cardCount + 1)) + " / 40"));
  if (deck.mode === "diy") node.appendChild(el("span", "dt-diy", "DIY"));
  node.addEventListener("click", () => selectDeck(deck));
  node.addEventListener("dblclick", () => editDeck(deck));
  node.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") { ev.preventDefault(); selectDeck(deck); }
  });
  return node;
}

function newTile() {
  const node = el("button", "deck-tile deck-new-tile");
  node.type = "button";
  node.innerHTML = '<span class="plus">+</span><span>新建卡组</span>';
  node.addEventListener("click", () => {
    store.set({ deckNewMode: state.mode });
    location.hash = "#/decks/new";
  });
  return node;
}

function renderDecks() {
  const grid = refs.grid;
  grid.innerHTML = "";
  refs.list.innerHTML = "";
  grid.hidden = state.view !== "grid";
  refs.list.hidden = state.view !== "list";
  refs.grid.appendChild(newTile());
  if (state.view === "list") {
    const head = el("div", "deck-row deck-row-head");
    head.innerHTML = '<span>#</span><span>主国</span><span class="cell-ally">盟国</span><span>名称</span><span class="cell-count">卡数</span><span class="cell-flags"></span>';
    refs.list.appendChild(head);
  }
  const items = state.items;
  if (!items.length) {
    refs.empty.hidden = false;
    refs.empty.innerHTML = "";
    const box = el("div", "empty");
    box.appendChild(el("div", "e-title", state.mode === "diy" ? "还没有 DIY 卡组" : "还没有卡组"));
    box.appendChild(el("div", "e-desc", "先新建一套卡组，或在右侧粘贴卡组代码导入。"));
    const actions = el("div", "e-actions");
    const create = el("button", "btn primary", "新建卡组");
    create.type = "button";
    create.addEventListener("click", () => { store.set({ deckNewMode: state.mode }); location.hash = "#/decks/new"; });
    actions.appendChild(create);
    box.appendChild(actions);
    refs.empty.appendChild(box);
    return;
  }
  refs.empty.hidden = true;
  items.forEach((deck, idx) => {
    if (state.view === "grid") grid.appendChild(deckTile(deck));
    else {
      const row = el("div", "deck-row" + (state.selected && state.selected.id === deck.id ? " selected" : ""));
      row.appendChild(el("span", "num", String(idx + 1)));
      const main = el("span", "cell-nation");
      const mi = document.createElement("img");
      mi.src = nationIcon(deck.mainNation, "k"); mi.alt = "";
      main.appendChild(mi); main.appendChild(el("span", "", deck.mainName || ""));
      row.appendChild(main);
      const ally = el("span", "cell-nation cell-ally");
      if (deck.allyNation) {
        const ai = document.createElement("img");
        ai.src = nationIcon(deck.allyNation, "k"); ai.alt = "";
        ally.appendChild(ai); ally.appendChild(el("span", "", deck.allyName || ""));
      }
      row.appendChild(ally);
      row.appendChild(el("span", "cell-name", deck.name));
      row.appendChild(el("span", "cell-count", ((deck.totalWithHq != null ? deck.totalWithHq : deck.cardCount + 1)) + " / 40"));
      const flags = el("span", "cell-flags");
      if (deck.highlighted) flags.appendChild(el("span", "tag", "高亮"));
      if (deck.mode === "diy") flags.appendChild(el("span", "tag tag-diy", "DIY"));
      row.appendChild(flags);
      row.tabIndex = 0;
      row.addEventListener("click", () => selectDeck(deck));
      row.addEventListener("keydown", (ev) => { if (ev.key === "Enter") { ev.preventDefault(); selectDeck(deck); } });
      row.addEventListener("dblclick", () => editDeck(deck));
      refs.list.appendChild(row);
    }
  });
}

function selectDeck(deck) {
  state.selected = deck;
  renderAll();
}

async function toggleHighlight(deck) {
  try {
    await api("/api/decks/" + encodeURIComponent(deck.id), { method: "PUT", body: { highlighted: !deck.highlighted } });
    toast(deck.highlighted ? "已取消高亮" : "已高亮并置顶");
    await load();
  } catch (err) { toast("操作失败：" + err.message, "bad"); }
}

function editDeck(deck) {
  location.hash = "#/decks/" + encodeURIComponent(deck.id) + "/edit";
}

async function deleteDeck() {
  const deck = state.selected;
  if (!deck || state.deleting) return;
  state.deleting = true;
  try {
    const needConfirm = (store.get("settings") || {}).confirmDeleteDeck !== false;
    if (needConfirm) {
      const ok = await confirmDialog({ title: "删除卡组", message: "确定删除「" + deck.name + "」？删除后进入回收站。", okText: "删除", danger: true });
      if (!ok) return;
    }
    await api("/api/decks/" + encodeURIComponent(deck.id), { method: "DELETE" });
    state.selected = null;
    toast("已删除「" + deck.name + "」");
    await load();
  } catch (err) { toast("删除失败：" + err.message, "bad"); }
  finally { state.deleting = false; }
}

async function cloneDeck() {
  const deck = state.selected;
  if (!deck) return;
  try {
    const copy = await api("/api/decks/" + encodeURIComponent(deck.id) + "/clone", { method: "POST" });
    toast("已克隆为「" + copy.name + "」");
    state.selected = copy;
    await load();
    selectDeck(copy);
  } catch (err) { toast("克隆失败：" + err.message, "bad"); }
}

async function toggleHighlightSelected() {
  if (!state.selected) return;
  await toggleHighlight(state.selected);
  const fresh = state.items.find((d) => d.id === state.selected.id);
  if (fresh) state.selected = fresh;
  renderAll();
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch (err) {
    return false;
  }
}

async function exportSelected() {
  const deck = state.selected;
  if (!deck) return;
  // 直链下载无法感知 404（错误体会被浏览器存成 .png），先确认卡组还在列表里
  if (!state.items.some((d) => d.id === deck.id)) {
    toast("卡组已不存在，请刷新列表", "bad");
    state.selected = null;
    renderAll();
    return;
  }
  const mode = (store.get("settings") || {}).exportDefault || "code";
  // 图片走直接锚点：必须在点击手势内同步触发下载（服务端已带
  // Content-Disposition: attachment）。fetch→blob 的程序化下载首个会消耗
  // 手势授权，后续下载被浏览器「自动下载多个文件」拦截而静默丢失。
  if (mode === "image" || mode === "both") {
    const a = document.createElement("a");
    a.href = "/api/decks/" + encodeURIComponent(deck.id) + "/export?format=image";
    a.download = deck.name + "-" + new Date().toISOString().slice(0, 10) + ".png";
    document.body.appendChild(a);
    a.click();
    a.remove();
    toast("已导出卡组图片");
  }
  try {
    // 剪贴板复制是异步 await，会消耗手势授权，所以放在同步下载之后做
    if (mode === "code" || mode === "both") {
      const data = await api("/api/decks/" + encodeURIComponent(deck.id) + "/export?format=code");
      if (!data.content) throw new Error("卡组代码为空");
      const ok = await copyText(data.content);
      toast(ok ? "已复制卡组代码：" + data.content.slice(0, 18) + "…" : "复制失败，代码：" + data.content, ok ? "ok" : "warn");
    }
  } catch (err) { toast("导出失败：" + err.message, "bad"); }
}

function openImportModal() {
  const body = el("div", "import-body");
  body.appendChild(el("p", "tiny", "支持官方卡组代码 %%…、文本卡表（Major power / Ally / 1x (3K) 名称…），可含 |DIY| 段。"));
  const ta = document.createElement("textarea");
  ta.className = "textinput import-textarea";
  ta.placeholder = "粘贴卡组代码或文本卡表…";
  body.appendChild(ta);
  const err = el("div", "import-errors");
  body.appendChild(err);
  const modal = openModal({
    title: "粘贴代码导入卡组",
    body,
    className: "import-modal",
    footer: [
      { label: "取消", onClick: (close) => close() },
      {
        label: "解析并导入", primary: true, onClick: async (close) => {
          err.textContent = "";
          const text = ta.value.trim();
          if (!text) { err.textContent = "内容为空"; return; }
          try {
            const data = await api("/api/decks/import", { method: "POST", body: { text } });
            if (!data.ok) {
              err.innerHTML = "";
              for (const line of data.errors || ["导入失败"]) err.appendChild(el("div", "import-error", line));
              return;
            }
            close();
            toast("已导入「" + data.deck.name + "」");
            location.hash = "#/decks/" + encodeURIComponent(data.deck.id) + "/edit";
          } catch (e2) { err.textContent = e2.message; }
        }
      }
    ]
  });
  ta.focus();
  modal.root.querySelector(".modal-foot .btn.primary");
}

async function openTrash() {
  try {
    const data = await api("/api/decks/trash");
    const body = el("div", "trash-list");
    if (!(data.items || []).length) {
      body.appendChild(el("div", "tiny", "回收站为空"));
    }
    for (const item of data.items || []) {
      const row = el("div", "trash-row");
      row.appendChild(el("span", "", item.name));
      row.appendChild(el("span", "tiny", (item.deletedAt || "").replace("T", " ")));
      const btn = el("button", "btn", "恢复");
      btn.type = "button";
      btn.addEventListener("click", async () => {
        try {
          await api("/api/decks/trash/restore", { method: "POST", body: { id: item.id } });
          row.remove();
          toast("已恢复「" + item.name + "」");
          await load();
        } catch (err) { toast("恢复失败：" + err.message, "bad"); }
      });
      row.appendChild(btn);
      body.appendChild(row);
    }
    openModal({
      title: "回收站",
      body,
      footer: [{ label: "关闭", onClick: (close) => close() }]
    });
  } catch (err) { toast("回收站读取失败：" + err.message, "bad"); }
}

function renderDataButtons() {
  const buttons = [
    { key: "delete", label: "删除", icon: "×", run: deleteDeck },
    { key: "clone", label: "克隆", icon: "⧉", run: cloneDeck },
    { key: "import", label: "导入", icon: "↧", run: openImportModal },
    { key: "export", label: "导出", icon: "↥", run: exportSelected },
    { key: "highlight", label: "☆ 高亮", icon: "★", run: toggleHighlightSelected },
    { key: "edit", label: "编辑", icon: "✎", run: () => state.selected && editDeck(state.selected) },
    { key: "data", label: "数据", icon: "▤", run: () => {
      if (!state.selected) return;
      store.set({ analysisDeckId: state.selected.id, analysisDeckName: state.selected.name });
      toast("已选择卡组「" + state.selected.name + "」，可在数据分析页使用");
      location.hash = "#/analysis";
    } }
  ];
  refs.dataPanel.innerHTML = "";
  const head = el("div", "dp-head");
  const back = el("button", "btn", "← 返回筛选");
  back.type = "button";
  back.addEventListener("click", () => { state.selected = null; renderAll(); });
  head.appendChild(back);
  refs.dataTitle = el("div", "dp-title");
  head.appendChild(refs.dataTitle);
  refs.dataMeta = el("div", "dp-meta");
  head.appendChild(refs.dataMeta);
  refs.dataPanel.appendChild(head);
  refs.btnHighlight = null;
  for (const item of buttons) {
    const btn = el("button", "dp-btn dp-" + item.key);
    btn.type = "button";
    btn.appendChild(el("span", "dp-ico", item.icon));
    btn.appendChild(el("span", "", item.label));
    btn.addEventListener("click", item.run);
    refs.dataPanel.appendChild(btn);
    if (item.key === "highlight") refs.btnHighlight = btn;
  }
}

export default async function render({ view }) {
  view.innerHTML = "";
  page = el("section", "decks-page");
  page.innerHTML = `
    <aside class="filter-panel deck-filter" id="deckFilter">
      <div class="fp-head"><span class="fp-title">卡组库</span><div class="fp-filter-actions"><button class="linkbtn" id="deckInverse" type="button" aria-pressed="false">反选</button><button class="linkbtn" id="deckReset" type="button">重置</button></div></div>
      <div class="fp-body" id="deckFilterPanel">
        <div class="fp-section"><div class="fp-label">模式与呈现</div><div class="seg" id="deckModeSeg"></div><div class="seg" id="deckViewSeg"></div></div>
        <div class="fp-section">
          <div class="fp-filter-head"><span class="fp-label">主国</span><span class="tiny">5 选 1</span></div>
          <div class="nation-grid main-grid" id="mainNations"></div>
        </div>
        <div class="fp-section">
          <div class="fp-filter-head"><span class="fp-label">盟国</span><span class="tiny">主国除外</span></div>
          <div class="nation-grid ally-grid" id="allyNations"></div>
          <div class="tiny">先选主国后选盟国；主国格置灰。</div>
        </div>
        <div class="fp-section">
          <div class="fp-filter-head"><span class="fp-label">卡池</span><span class="tiny">按卡组内卡牌</span></div>
          <div class="seg" id="deckPools">
            <button class="segbtn" type="button" data-pool="活跃">现役</button>
            <button class="segbtn" type="button" data-pool="预备">预备</button>
          </div>
        </div>
        <div class="fp-section">
          <button class="fp-link" id="deckHighlight"><span>★</span> 只看高亮</button>
          <button class="fp-link" id="deckTrash"><span>♻</span> <span>回收站</span></button>
        </div>
        <div class="fp-foot"><b id="deckCount">0</b> 套命中</div>
      </div>
      <div class="fp-body data-panel" id="deckDataPanel" hidden></div>
    </aside>
    <div class="decks-main">
      <div class="cards-toolbar">
        <div class="ct-left"><h1>卡组库</h1><span class="ct-count" id="deckTotal">—</span></div>
        <div class="ct-actions">
          <button class="btn primary" id="btnNewDeck" type="button">＋ 新建卡组</button>
          <button class="btn" id="btnImportDeck" type="button">粘贴代码导入</button>
        </div>
      </div>
      <div class="deck-scroll">
        <div class="deck-grid" id="deckGrid"></div>
        <div class="deck-list" id="deckList" hidden></div>
        <div class="cards-empty" id="deckEmpty" hidden></div>
      </div>
    </div>`;
  view.appendChild(page);
  refs = {
    modeSeg: page.querySelector("#deckModeSeg"),
    viewSeg: page.querySelector("#deckViewSeg"),
    filterPanel: page.querySelector("#deckFilterPanel"),
    dataPanel: page.querySelector("#deckDataPanel"),
    count: page.querySelector("#deckCount"),
    total: page.querySelector("#deckTotal"),
    grid: page.querySelector("#deckGrid"),
    list: page.querySelector("#deckList"),
    empty: page.querySelector("#deckEmpty"),
    highlightBtn: page.querySelector("#deckHighlight"),
    trashBtn: page.querySelector("#deckTrash"),
    inverseBtn: page.querySelector("#deckInverse"),
    resetBtn: page.querySelector("#deckReset"),
    poolBox: page.querySelector("#deckPools"),
    dataTitle: null,
    dataMeta: null,
    btnHighlight: null
  };
  // 主国按钮
  const mainBox = page.querySelector("#mainNations");
  for (const info of MAIN_NATIONS) {
    const btn = el("button", "nation-btn");
    btn.type = "button";
    btn.dataset.main = info.nation;
    const img = document.createElement("img");
    img.src = nationIcon(info.nation, "k"); img.alt = "";
    btn.appendChild(img);
    btn.appendChild(el("span", "nb-name", info.short));
    btn.addEventListener("click", () => {
      state.main = state.main === info.nation ? null : info.nation;
      if (state.main && state.ally === state.main) state.ally = null;
      if (!state.main) state.ally = null;
      renderChrome();
      load();
    });
    mainBox.appendChild(btn);
  }
  // 盟国两行（10 格）
  const allyBox = page.querySelector("#allyNations");
  for (const info of NATIONS) {
    const btn = el("button", "nation-btn");
    btn.type = "button";
    btn.dataset.ally = info.nation;
    const img = document.createElement("img");
    img.src = nationIcon(info.nation, "k"); img.alt = "";
    btn.appendChild(img);
    btn.appendChild(el("span", "nb-name", info.short));
    btn.addEventListener("click", () => {
      if (!state.main || info.nation === state.main) return;
      state.ally = state.ally === info.nation ? null : info.nation;
      renderChrome();
      load();
    });
    allyBox.appendChild(btn);
  }
  refs.modeSeg.addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-mode]");
    if (!btn) return;
    state.mode = btn.dataset.mode;
    state.selected = null;
    renderChrome();
    load();
  });
  refs.viewSeg.addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-view]");
    if (!btn) return;
    state.view = btn.dataset.view;
    renderChrome();
    renderDecks();
  });
  refs.poolBox.addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-pool]");
    if (!btn) return;
    state.pool = state.pool === btn.dataset.pool ? null : btn.dataset.pool;
    renderChrome();
    load();
  });
  refs.inverseBtn.addEventListener("click", () => {
    state.inverse = !state.inverse;
    renderChrome();
    load();
  });
  refs.resetBtn.addEventListener("click", () => {
    state.main = null;
    state.ally = null;
    state.pool = null;
    state.inverse = false;
    state.highlighted = false;
    state.selected = null;
    renderChrome();
    load();
  });
  refs.highlightBtn.addEventListener("click", () => {
    state.highlighted = !state.highlighted;
    renderChrome();
    load();
  });
  refs.trashBtn.addEventListener("click", openTrash);
  page.querySelector("#btnNewDeck").addEventListener("click", () => {
    store.set({ deckNewMode: state.mode });
    location.hash = "#/decks/new";
  });
  page.querySelector("#btnImportDeck").addEventListener("click", openImportModal);
  renderDataButtons();
  // 快捷栏导入卡组包成功后会派发 kz:data；本页开着时跟随刷新（同 home.js 约定）
  const onData = () => { if (!state.loading) load(); };
  window.addEventListener("kz:data", onData);
  await load();
  renderAll();
  return () => window.removeEventListener("kz:data", onData);
}
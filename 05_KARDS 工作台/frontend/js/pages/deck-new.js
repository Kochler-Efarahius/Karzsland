// deck-new.js —— P4 新建卡组（整页模糊 + 5×2 国家网格）
import { api } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";
import { NATIONS, nationIcon } from "./decks.js";

const state = {
  mode: store.get("deckNewMode") || "official",
  main: null,
  ally: null,
  decks: [],
  hq: null,
  saving: false
};

let page = null;
let els = {};

function shortOf(nation) {
  const info = NATIONS.find((n) => n.nation === nation);
  return info ? info.short : nation;
}

function defaultName() {
  if (!state.main) return "";
  let max = 0;
  const prefix = shortOf(state.main) + "卡组 ";
  for (const deck of state.decks) {
    if (deck.mode !== state.mode) continue;
    const m = String(deck.name || "").match(new RegExp("^" + prefix + "(\\d+)$"));
    if (m) max = Math.max(max, Number(m[1]));
  }
  return prefix + (max + 1);
}

function renderNations() {
  els.grid.innerHTML = "";
  for (const info of NATIONS) {
    const cell = el("button", "dn-nation");
    cell.type = "button";
    cell.dataset.nation = info.nation;
    const img = document.createElement("img");
    img.src = nationIcon(info.nation, "k");
    img.alt = "";
    cell.appendChild(img);
    cell.appendChild(el("span", "dn-name", info.short));
    cell.appendChild(el("span", "dn-en", info.en));
    const badge = el("span", "dn-badge");
    if (state.main === info.nation) {
      cell.classList.add("is-main");
      badge.textContent = "主国";
    } else if (state.ally === info.nation) {
      cell.classList.add("is-ally");
      badge.textContent = "盟国";
    } else if (info.nation === state.main) {
      // main cannot be ally
    }
    if (state.main && info.nation === state.main && !state.ally) {
      cell.classList.add("is-main");
    }
    if (badge.textContent) cell.appendChild(badge);
    cell.addEventListener("click", () => pick(info.nation));
    els.grid.appendChild(cell);
  }
  for (const cell of els.grid.querySelectorAll(".dn-nation")) {
    const nation = cell.dataset.nation;
    const isMain = nation === state.main;
    const clickable = isMain || !state.main || nation !== state.main;
    cell.disabled = !clickable;
    if (state.main && !isMain && nation !== state.main && state.ally && nation !== state.ally) {
      // still clickable
    }
  }
}

async function pick(nation) {
  if (!state.main) {
    state.main = nation;
    state.ally = null;
    await loadHq();
    refresh();
    return;
  }
  if (nation === state.main) {
    state.main = null;
    state.ally = null;
    state.hq = null;
    refresh();
    return;
  }
  if (nation === state.ally) state.ally = null;
  else state.ally = nation;
  refresh();
}

async function loadHq() {
  if (!state.main) { state.hq = null; return; }
  try {
    const data = await api("/api/hqs?nation=" + encodeURIComponent(state.main));
    state.hq = data.default || (data.items && data.items[0]) || null;
  } catch (e) { state.hq = null; }
}

function refresh() {
  renderNations();
  els.name.textContent = defaultName() || "先选主国";
  els.hq.textContent = state.hq ? state.hq.name + "（自动）" : "—";
  els.create.disabled = !state.main || !state.ally || state.saving;
  els.hint.textContent = !state.main ? "请选择主国" : !state.ally ? "请选择盟国" : "主国：" + shortOf(state.main) + " · 盟国：" + shortOf(state.ally);
  const isDiy = state.mode === "diy";
  els.caps.hidden = !isDiy;
  els.mode.textContent = isDiy ? "DIY 卡组" : "官方卡组";
}

async function create() {
  if (!state.main || !state.ally || state.saving) return;
  state.saving = true;
  els.create.disabled = true;
  try {
    const payload = { mode: state.mode, mainNation: state.main, allyNation: state.ally };
    if (state.mode === "diy") {
      payload.mainCap = Number(els.mainCap.value) || 28;
      payload.allyCap = Number(els.allyCap.value) || 12;
    }
    const deck = await api("/api/decks", { method: "POST", body: payload });
    toast("已新建「" + deck.name + "」");
    location.hash = "#/decks/" + encodeURIComponent(deck.id) + "/edit";
  } catch (err) {
    toast("创建失败：" + err.message, "bad");
    state.saving = false;
    els.create.disabled = false;
  }
}

export default async function render({ view }) {
  state.mode = store.get("deckNewMode") || "official";
  state.main = null;
  state.ally = null;
  state.hq = null;
  try {
    const data = await api("/api/decks");
    state.decks = data.items || [];
  } catch (e) { state.decks = []; }
  view.innerHTML = "";
  page = el("section", "deck-new-page");
  page.innerHTML = `
    <div class="dn-backdrop"></div>
    <div class="dn-modal">
      <div class="dn-head">
        <span class="eyebrow">卡组 · 新建</span>
        <h1>新建卡组 · 选择主国与盟国</h1>
        <p>点主国 → 盟国解锁，再点即作盟国；选主国阶段盟国卡置灰、按不动；主国自身不可作盟国。</p>
        <span class="dn-mode" id="dnMode"></span>
      </div>
      <div class="dn-grid" id="dnGrid"></div>
      <div class="dn-foot">
        <div class="dn-default">
          <span>默认名称 <b id="dnName">先选主国</b></span>
          <span>HQ <b id="dnHq">—</b></span>
          <span class="dn-hint" id="dnHint">请选择主国</span>
        </div>
        <div class="dn-caps" id="dnCaps" hidden>
          <label>主国上限 <input class="textinput" id="dnMainCap" type="number" min="0" max="40" value="28"></label>
          <label>盟国上限 <input class="textinput" id="dnAllyCap" type="number" min="0" max="40" value="12"></label>
        </div>
        <div class="dn-actions">
          <button class="btn" id="dnCancel" type="button">取消</button>
          <button class="btn primary" id="dnCreate" type="button" disabled>创建并进入编辑器</button>
        </div>
      </div>
    </div>`;
  view.appendChild(page);
  els = {
    grid: page.querySelector("#dnGrid"),
    name: page.querySelector("#dnName"),
    hq: page.querySelector("#dnHq"),
    hint: page.querySelector("#dnHint"),
    create: page.querySelector("#dnCreate"),
    cancel: page.querySelector("#dnCancel"),
    caps: page.querySelector("#dnCaps"),
    mainCap: page.querySelector("#dnMainCap"),
    allyCap: page.querySelector("#dnAllyCap"),
    mode: page.querySelector("#dnMode")
  };
  els.cancel.addEventListener("click", () => { location.hash = "#/decks"; });
  els.create.addEventListener("click", create);
  refresh();
}
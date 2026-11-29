// diy.js —— P7 DIY 编辑器：1000×1404 制卡画布
import { api } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";
import { confirmDialog } from "../ui/modal.js";
import { renderCard, ensureFonts as ensureRenderFonts } from "./diy-render.js";

const CW = 1000, CH = 1404;
const ASSET = "/diy-assets/CardMake/";
const PLACEHOLDER = "/diy-assets/placeholder.jpg";
const NATIONS = [
  { code: "01德国", name: "德国", icon: "ger", short: "ger" },
  { code: "02英国", name: "英国", icon: "eng", short: "eng" },
  { code: "03日本", name: "日本", icon: "jap", short: "jap" },
  { code: "04苏联", name: "苏联", icon: "sov", short: "sov" },
  { code: "05美国", name: "美国", icon: "usa", short: "usa" },
  { code: "06法国", name: "法国", icon: "fra", short: "fra" },
  { code: "07意大利", name: "意大利", icon: "ita", short: "ita" },
  { code: "08波兰", name: "波兰", icon: "pol", short: "pol" },
  { code: "09芬兰", name: "芬兰", icon: "fin", short: "fin" },
  { code: "10澳新", name: "澳新", icon: "anz", short: "anz" },
  { code: "11中立", name: "中立", icon: "neutral", short: "neutral" }
];
const TYPES = [
  { value: "步兵单位", short: "步兵" }, { value: "坦克单位", short: "坦克" },
  { value: "火炮单位", short: "炮兵" }, { value: "战斗机单位", short: "战斗机" },
  { value: "轰炸机单位", short: "轰炸机" }, { value: "指令", short: "指令" },
  { value: "反制", short: "反制" }
];
const RARITIES = ["普通", "限定", "特殊", "精英"];
const SETS = ["基础", "军团", "冬季战争", "忠诚", "战区", "战友", "秘密行动", "突破", "血与铁", "海战", "世纪大战"];
const KEYWORDS = ["闪击", "烟幕", "守护", "山地", "伏击", "老兵", "动员", "情报", "重甲", "流亡", "收缴", "奋战", "冲击", "隐蔽", "精英"];
const FLASH_COLORS = ["金色", "红色", "绿色", "蓝色", "黑色", "青色"];
const FLASH_BRANCHES = [{ value: "陆军", dir: "land" }, { value: "空军", dir: "air" }, { value: "指令", dir: "command" }];
const TEMPLATES = [{ id: "unit", label: "单位" }, { id: "order", label: "指令" }, { id: "location", label: "总部" }, { id: "flash", label: "闪卡" }];
const FONT_FACES = ["KZ-Roboto", "KZ-FrankDemi", "KZ-FrankMed", "KZ-Franklin", "KZ-Siyuan", "KZ-SiyuanNormal"];

const state = {
  id: null, code: null, art: null, artPath: null, artName: "",
  template: "unit", type: "步兵单位", nation: "04苏联", name: "新制卡", englishName: "",
  cost: 1, actionCost: 0, attack: 1, defense: 1, hqDefense: 20,
  rarity: "特殊", series: "基础", setIcon: "基础", text: "", keywords: [],
  triggers: [], effects: [], targets: [], playable: true, showNumber: true, symbolHeight: 1, overallHeight: 1, artScale: 1, offsetX: 0, offsetY: 0,
  flashColor: "金色", flashBranch: "陆军",
  dirty: false, saving: false, renderSeq: 0, zoom: 0, panX: 0, panY: 0, zoomMode: "fit", cards: [], mounted: false
};

let page = null;
let refs = {};
let drag = null;   // 当前拖动会话：{id,x,y,panX,panY,moved}
let imgCache = new Map();
let fontReady = null;

function asset(path) {
  return ASSET + path.split("/").map(encodeURIComponent).join("/");
}

function loadImg(src) {
  if (!src) return Promise.resolve(null);
  if (imgCache.has(src)) return Promise.resolve(imgCache.get(src));
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => { imgCache.set(src, img); resolve(img); };
    img.onerror = () => { imgCache.set(src, null); resolve(null); };
    img.src = src;
  });
}

function ensureFonts() {
  // 字体由 diy-render 统一注册（FontFace + document.fonts.add），这里只做一次性等待
  if (fontReady) return fontReady;
  fontReady = ensureRenderFonts(asset);
  return fontReady;
}

function nationInfo(code) {
  return NATIONS.find((n) => n.code === code) || NATIONS[0];
}

function typeShort(value) {
  return (TYPES.find((t) => t.value === value) || TYPES[0]).short;
}

function frameAsset() {
  if (state.template === "flash") {
    const branch = FLASH_BRANCHES.find((b) => b.value === state.flashBranch) || FLASH_BRANCHES[0];
    const suffix = branch.value;
    return asset("flashCard/frame/" + branch.dir + "/" + state.flashColor + "框架-" + suffix + ".png");
  }
  if (state.template === "location") return asset("frame/基地边框.png");
  if (state.template === "order") return asset("frame/指令边框.png");
  return asset("frame/单位边框.png");
}

function artSrc() {
  return state.art || (state.artPath ? state.artPath : null);
}

function setDirty(value) {
  state.dirty = value;
  store.set({ statusOverride: "DIY · 导入码 " + (state.code || "发号中…") + " · " + (state.saving ? "保存中…" : value ? "未保存" : "本地保存") });
}

function scheduleRender() {
  state.dirty = true;
  setDirty(true);
  clearTimeout(state.renderTimer);
  state.renderTimer = setTimeout(() => renderCanvas(), 35);
}

function roundRect(ctx, x, y, w, h, r) {
  r = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawCover(ctx, img, x, y, w, h, ox, oy) {
  if (!img || !img.naturalWidth) return;
  const s = Math.max(w / img.naturalWidth, h / img.naturalHeight);
  const iw = img.naturalWidth * s, ih = img.naturalHeight * s;
  ctx.drawImage(img, x + (w - iw) / 2 + (ox || 0), y + (h - ih) / 2 + (oy || 0), iw, ih);
}

function font(size, family) {
  return '700 ' + size + 'px "' + (family || "KZ-Siyuan") + '", "Microsoft YaHei", sans-serif';
}

function fitText(ctx, text, maxWidth, startSize, family) {
  let size = startSize;
  while (size > 16) {
    ctx.font = font(size, family);
    if (ctx.measureText(text).width <= maxWidth) break;
    size -= 2;
  }
  return size;
}

function wrapText(ctx, text, maxWidth, size) {
  const lines = [];
  const paras = String(text || "").split(/\n/);
  for (const para of paras) {
    let line = "";
    for (const ch of para) {
      const test = line + ch;
      if (ctx.measureText(test).width > maxWidth && line) {
        lines.push(line); line = ch;
      } else line = test;
    }
    lines.push(line);
  }
  return lines;
}

async function renderCanvas() {
  if (!refs.canvas) return;
  const seq = ++state.renderSeq;
  await ensureFonts();
  if (seq !== state.renderSeq) return;
  const nation = nationInfo(state.nation);
  const nationName = nation.name === "澳新" ? "英国" : nation.name;
  const flash = state.template === "flash";
  const isLoc = state.template === "location";
  const num = state.cost >= 10 ? "K_10" : "K_0_9";
  const imgs = await Promise.all([
    loadImg(artSrc() || PLACEHOLDER),
    loadImg(frameAsset()),
    loadImg(asset("playerCustomization/cornerIcon/" + (SETS.includes(state.setIcon) ? state.setIcon : "基础") + ".png")),
    loadImg(asset("country/" + nationName + ".png")),
    loadImg(asset("category/" + typeShort(state.type) + ".png")),
    loadImg(asset("rarity/" + state.rarity + ".png")),
    loadImg(asset("cardNumber/" + num + ".png")),
    isLoc ? loadImg(asset("location/" + nationName + "_白.png")) : Promise.resolve(null),
    isLoc ? loadImg(asset("location/shields/" + nationName + "_遮罩.png")) : Promise.resolve(null),
    flash ? loadImg(asset("flashCard/bottomCountryIcon/底部_" + nation.short + ".png")) : Promise.resolve(null),
    flash ? loadImg(asset("flashCard/rarity/" + state.rarity + "_黑.png")) : Promise.resolve(null)
  ]);
  if (seq !== state.renderSeq) return;
  const [artImg, frameImg, setImg, countryImg, catImg, rarityImg, numImg, emblemImg, shieldImg, bottomImg, flashRarityImg] = imgs;
  const ctx = refs.canvas.getContext("2d");
  renderCard(ctx, state, {
    art: artImg || null,
    frame: frameImg,
    setIcon: setImg,
    country: countryImg,
    category: catImg,
    rarity: rarityImg,
    number: numImg,
    numberHi: numImg,
    locationEmblem: emblemImg,
    locationShield: shieldImg,
    flashBottom: bottomImg,
    flashRarity: flashRarityImg,
    placeholder: !artSrc()
  });
  refs.canvas.dataset.ready = "1";
}

function grouped(keywords) {
  return keywords || [];
}

async function refreshCode() {
  try {
    const data = await api("/api/diy/codes/next");
    state.code = data.code;
    if (refs.code) refs.code.textContent = state.code;
    setDirty(state.dirty);
  } catch (e) { /* ignore */ }
}

async function refreshLibrary() {
  try {
    const data = await api("/api/diy/cards");
    state.cards = data.items || [];
    renderLibrary();
  } catch (e) { toast("读取 DIY 库失败：" + e.message, "bad"); }
}

function renderLibrary() {
  if (!refs.lib) return;
  refs.lib.innerHTML = "";
  if (!state.cards.length) { refs.lib.appendChild(el("div", "diy-lib-empty", "DIY 库为空")); return; }
  for (const card of state.cards) {
    const row = document.createElement("button");
    row.type = "button"; row.className = "diy-lib-row";
    const img = document.createElement("img");
    img.loading = "lazy"; img.src = card.image || PLACEHOLDER; img.alt = "";
    row.appendChild(img);
    row.appendChild(el("span", "", card.name || "未命名"));
    row.appendChild(el("i", "", (card.template === "location" ? "总部" : card.template === "flash" ? "闪卡" : card.template === "order" ? "指令" : "单位")));
    row.dataset.id = card.id;
    row.addEventListener("click", () => loadCard(card.id));
    refs.lib.appendChild(row);
  }
}

function setFormValues() {
  if (!refs.left) return;
  for (const input of refs.left.querySelectorAll("[data-field]")) {
    const key = input.dataset.field;
    if (key === "keywords") continue;
    if (input.type === "checkbox") input.checked = !!state[key];
    else input.value = state[key] == null ? "" : state[key];
  }
  const kwBox = refs.left.querySelector("#diyKeywords");
  if (kwBox) {
    kwBox.innerHTML = "";
    for (const kw of KEYWORDS) {
      const b = document.createElement("button");
      b.type = "button"; b.className = "on".repeat(0);
      if (state.keywords.includes(kw)) b.classList.add("on");
      b.textContent = kw;
      b.addEventListener("click", () => {
        if (state.keywords.includes(kw)) state.keywords = state.keywords.filter((x) => x !== kw);
        else state.keywords = state.keywords.concat([kw]);
        renderKeywords(); scheduleRender();
      });
      kwBox.appendChild(b);
    }
  }
  renderNations();
  renderTemplateButtons();
  updateTemplateVisibility();
  if (refs.code) refs.code.textContent = state.code || "—";
  if (refs.info) {
    refs.info.innerHTML = "<div>模板 <b>" + (TEMPLATES.find((t) => t.id === state.template)?.label || "") + "</b></div><div>国家 <b>" + nationInfo(state.nation).name + "</b></div><div>导入码 <b>" + (state.code || "—") + "</b></div>";
  }
}

function renderKeywords() {
  const box = refs.left && refs.left.querySelector("#diyKeywords");
  if (!box) return;
  for (const b of box.querySelectorAll("button")) b.classList.toggle("on", state.keywords.includes(b.textContent));
}

function renderNations() {
  if (!refs.nations) return;
  refs.nations.innerHTML = "";
  for (const n of NATIONS) {
    const b = document.createElement("button");
    b.type = "button"; b.className = "diy-nation" + (state.nation === n.code ? " on" : "");
    const img = document.createElement("img");
    img.src = "/assets/nations/" + n.icon + "_k.png"; img.alt = n.name;
    b.appendChild(img); b.appendChild(el("span", "", n.name));
    b.addEventListener("click", () => { state.nation = n.code; setDirty(true); setFormValues(); scheduleRender(); });
    refs.nations.appendChild(b);
  }
}

function renderTemplateButtons() {
  if (!refs.templates) return;
  for (const b of refs.templates.querySelectorAll("[data-template]")) b.classList.toggle("on", b.dataset.template === state.template);
}

function updateTemplateVisibility() {
  if (!refs.left) return;
  for (const node of refs.left.querySelectorAll("[data-only]")) {
    node.hidden = !node.dataset.only.split(",").includes(state.template);
  }
  const flash = refs.left.querySelector("#diyFlashFields");
  if (flash) flash.hidden = state.template !== "flash";
}

function readField(input) {
  const key = input.dataset.field;
  if (!key) return;
  let value = input.type === "checkbox" ? input.checked : input.value;
  if (input.type === "number" || input.type === "range") value = Number(value) || 0;
  state[key] = value;
  if (key === "setIcon") state.setIcon = value;
  if (key === "type") {
    if (String(value).includes("指令") || value === "反制") { /* keep template */ }
  }
  setDirty(true);
  if (key === "template") { renderTemplateButtons(); updateTemplateVisibility(); }
  if (key === "nation") renderNations();
  scheduleRender();
}

function payload() {
  return {
    name: state.name, englishName: state.englishName, template: state.template, type: state.type,
    nation: state.nation, cost: state.cost, actionCost: state.actionCost, attack: state.attack,
    defense: state.defense, hqDefense: state.hqDefense, rarity: state.rarity, series: state.series,
    setIcon: state.setIcon, text: state.text, keywords: state.keywords,
    triggers: typeof state.triggers === "string" ? state.triggers.split(/[,，、]/).map((x) => x.trim()).filter(Boolean) : (state.triggers || []),
    effects: typeof state.effects === "string" ? state.effects.split(/[,，、]/).map((x) => x.trim()).filter(Boolean) : (state.effects || []),
    targets: typeof state.targets === "string" ? state.targets.split(/[,，、]/).map((x) => x.trim()).filter(Boolean) : (state.targets || []),
    playable: state.playable,
    showNumber: state.showNumber, symbolHeight: state.symbolHeight, overallHeight: state.overallHeight,
    artScale: state.artScale,
    offsetX: state.offsetX, offsetY: state.offsetY, flashColor: state.flashColor, flashBranch: state.flashBranch,
    image: state.art || undefined,
    thumb: refs.canvas ? thumbCanvas().toDataURL("image/png") : undefined
  };
}

async function saveCard() {
  if (state.saving) return;
  state.saving = true; setDirty(true);
  try {
    await renderCanvas();   // 先出当前帧，缩略图不能拿旧画面

    const data = state.id
      ? await api("/api/diy/cards/" + encodeURIComponent(state.id), { method: "PUT", body: payload() })
      : await api("/api/diy/cards", { method: "POST", body: payload() });
    state.id = data.id; state.code = data.id; state.artPath = data.image || state.artPath;
    state.saving = false; state.dirty = false;
    refs.code.textContent = state.code;
    setDirty(false);
    toast("已保存到 DIY 库：" + state.code);
    await refreshLibrary();
  } catch (err) {
    state.saving = false; setDirty(true);
    toast("保存失败：" + err.message, "bad");
  }
}

async function loadCard(id) {
  try {
    const card = await api("/api/diy/cards/" + encodeURIComponent(id));
    state.id = card.id; state.code = card.id; state.template = card.template || "unit";
    state.type = card.type || "步兵单位"; state.nation = card.nation || "04苏联";
    state.name = card.name || "未命名"; state.cost = card.cost ?? 1; state.actionCost = card.actionCost ?? 0;
    state.attack = card.attack ?? 1; state.defense = card.defense ?? 1; state.hqDefense = card.hqDefense ?? 20;
    state.rarity = card.rarity || "特殊"; state.series = card.series || "基础";
    state.englishName = card.englishName || "";
    state.setIcon = card.setIcon || "基础";
    state.flashColor = card.flashColor || "金色";
    state.flashBranch = card.flashBranch || "陆军";
    state.showNumber = card.showNumber !== false;
    state.offsetX = card.offsetX || 0; state.offsetY = card.offsetY || 0;
    state.symbolHeight = card.symbolHeight || 1; state.overallHeight = card.overallHeight || 1;
    state.artScale = card.artScale || 1;
    state.text = card.text || ""; state.keywords = card.keywords || []; state.playable = !!card.playable;
    state.artPath = card.image || null; state.art = null;
    state.artName = card.image ? "已保存插画" : "";
    state.dirty = false; state.saving = false;
    setFormValues(); updateTemplateVisibility(); scheduleRender(); setZoom("fit"); setDirty(false);
    toast("已载入 " + (card.name || card.id));
  } catch (err) { toast("载入失败：" + err.message, "bad"); }
}

async function deleteCard(id) {
  const ok = await confirmDialog({ title: "删除 DIY 卡", message: "确定从 DIY 库删除这张卡？", okText: "删除", cancelText: "取消", danger: true });
  if (!ok) return;
  try {
    await api("/api/diy/cards/" + encodeURIComponent(id), { method: "DELETE" });
    if (state.id === id) newCard();
    await refreshLibrary(); toast("已删除");
  } catch (err) { toast("删除失败：" + err.message, "bad"); }
}

function clearState() {
  state.id = null; state.code = null; state.art = null; state.artPath = null; state.artName = "";
  state.template = "unit"; state.type = "步兵单位"; state.nation = "04苏联"; state.name = "新制卡";
  state.englishName = "";
  state.cost = 1; state.actionCost = 0; state.attack = 1; state.defense = 1; state.hqDefense = 20;
  state.rarity = "特殊"; state.series = "基础"; state.setIcon = "基础"; state.text = ""; state.keywords = [];
  state.triggers = ""; state.effects = ""; state.targets = "";
  state.playable = true; state.showNumber = true; state.symbolHeight = 1; state.overallHeight = 1; state.artScale = 1;
  state.offsetX = 0; state.offsetY = 0; state.flashColor = "金色"; state.flashBranch = "陆军";
  state.zoomMode = "fit"; drag = null;
  state.dirty = false;
}

function newCard() {
  clearState();
  setFormValues(); updateTemplateVisibility();
  if (refs.artName) refs.artName.textContent = "未选择插画";
  scheduleRender(); setZoom("fit"); refreshCode(); setDirty(false);
}

// 416×585 成品缩略：官方卡图尺寸，卡牌库与卡组图都用它
function thumbCanvas() {
  const c = document.createElement("canvas");
  c.width = 416; c.height = 585;
  const g = c.getContext("2d");
  g.imageSmoothingQuality = "high";
  g.drawImage(refs.canvas, 0, 0, 416, 585);
  return c;
}

function download(blob, name) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url; a.download = name; a.click();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}

async function exportPng() {
  await renderCanvas();
  const stamp = Date.now();
  const base = state.name || "DIY";
  refs.canvas.toBlob((blob) => {
    if (!blob) { toast("导出失败", "bad"); return; }
    download(blob, base + "_1000x1404_" + stamp + ".png");
    thumbCanvas().toBlob((small) => {
      if (small) download(small, base + "_416x585_" + stamp + ".png");
      toast("已导出 1000×1404 + 416×585 PNG");
    }, "image/png");
  }, "image/png");
}

async function exportZip() {
  try {
    const res = await fetch("/api/export/diy");
    if (!res.ok) throw new Error("导出失败 " + res.status);
    const blob = await res.blob();
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = "kards-diy.zip"; a.click();
    URL.revokeObjectURL(url);
    toast("已导出 DIY zip");
  } catch (err) { toast("导出 zip 失败：" + err.message, "bad"); }
}

// ---- 视图：自由缩放与拖动（只动 CSS transform，画布位图永远 1000×1404）----
const VIEW_MIN = 0.25;   // 最小缩放 = 适应 × 0.25
const VIEW_MAX = 4;      // 最大缩放 = 400%
const VIEW_INSET = 16;   // 与旧 padding 一致，保证「适应」后的显示尺寸不变
const VIEW_KEEP = 80;    // 平移时至少留在容器内的像素，避免把卡拖丢

function viewBox() {
  const el = refs.canvasWrap;
  if (!el) return { w: CW, h: CH };
  return { w: Math.max(40, el.clientWidth - VIEW_INSET * 2), h: Math.max(40, el.clientHeight - VIEW_INSET * 2) };
}

function fitScale() {
  const box = viewBox();
  return Math.min(1, box.w / CW, box.h / CH);
}

function clampScale(s) {
  const v = Number(s);
  const safe = Number.isFinite(v) && v > 0 ? v : fitScale();
  return Math.max(fitScale() * VIEW_MIN, Math.min(VIEW_MAX, safe));
}

function centerView(scale) {
  const el = refs.canvasWrap;
  const w = el ? el.clientWidth : CW, h = el ? el.clientHeight : CH;
  return { x: (w - CW * scale) / 2, y: (h - CH * scale) / 2 };
}

function clampPan(x, y, scale) {
  const el = refs.canvasWrap;
  if (!el) return { x: x, y: y };
  const keep = Math.min(VIEW_KEEP, CW * scale * 0.5);
  const loX = keep - CW * scale, hiX = el.clientWidth - keep;
  const loY = keep - CH * scale, hiY = el.clientHeight - keep;
  return { x: Math.min(hiX, Math.max(loX, x)), y: Math.min(hiY, Math.max(loY, y)) };
}

function applyView(opts) {
  const el = refs.canvasWrap;
  if (!el || !refs.canvas) return;
  state.zoom = clampScale(state.zoom);
  // 滚轮要保住光标下的那个像素，不能被「最小可视」夹取拽走；拖动/档位/重排才夹取
  if (!opts || opts.clamp !== false) {
    const p = clampPan(state.panX, state.panY, state.zoom);
    state.panX = p.x; state.panY = p.y;
  }
  refs.canvas.style.transform = "translate(" + state.panX.toFixed(2) + "px," + state.panY.toFixed(2) + "px) scale(" + state.zoom.toFixed(5) + ")";
  el.classList.toggle("dragging", !!drag);
  if (refs.zoomHint) refs.zoomHint.textContent = Math.round(state.zoom * 100) + "%" + (state.zoomMode === "fit" ? " · 适应" : "");
  const buttons = refs.zoomBtns || [];
  for (const b of buttons) b.classList.toggle("on", b.dataset.zoom === state.zoomMode);
}

function setZoom(mode) {
  if (!refs.canvasWrap) return;
  drag = null;
  const scale = mode === "fit" ? fitScale() : mode === "100" ? 1 : 2;
  state.zoomMode = mode;
  state.zoom = clampScale(scale);
  const c = centerView(state.zoom);
  state.panX = c.x; state.panY = c.y;
  applyView();
}

function onWheel(ev) {
  if (!refs.canvasWrap) return;
  ev.preventDefault();
  drag = null;
  const rect = refs.canvasWrap.getBoundingClientRect();
  const px = ev.clientX - rect.left, py = ev.clientY - rect.top;
  const from = state.zoom > 0 ? state.zoom : fitScale();
  // deltaMode：0=像素，1=行（Firefox 鼠标轮），2=页
  const dy = ev.deltaMode === 1 ? ev.deltaY * 16 : ev.deltaMode === 2 ? ev.deltaY * refs.canvasWrap.clientHeight : ev.deltaY;
  const to = clampScale(from * Math.exp(-dy * 0.001));
  if (Math.abs(to - from) < 1e-6) return;
  const cx = (px - state.panX) / from, cy = (py - state.panY) / from;
  state.zoomMode = "";
  state.zoom = to;
  state.panX = px - cx * to;
  state.panY = py - cy * to;
  applyView({ clamp: false });
}

function onPointerDown(ev) {
  if (!refs.canvasWrap || ev.button !== 0 || drag) return;
  drag = { id: ev.pointerId, x: ev.clientX, y: ev.clientY, panX: state.panX, panY: state.panY, moved: false };
  try { refs.canvasWrap.setPointerCapture(ev.pointerId); } catch (e) { /* 无指针捕获时退化为普通拖动 */ }
}

function onPointerMove(ev) {
  if (!drag || ev.pointerId !== drag.id) return;
  const dx = ev.clientX - drag.x, dy = ev.clientY - drag.y;
  if (!drag.moved && Math.abs(dx) + Math.abs(dy) < 3) return;
  drag.moved = true;
  state.panX = drag.panX + dx;
  state.panY = drag.panY + dy;
  applyView();
}

function onPointerUp(ev) {
  if (!drag || ev.pointerId !== drag.id) return;
  drag = null;
  applyView();
  try { refs.canvasWrap.releasePointerCapture(ev.pointerId); } catch (e) { /* 忽略 */ }
}

function onViewportResize() {
  if (!refs.canvasWrap) return;
  if (state.zoomMode === "fit") { setZoom("fit"); return; }
  applyView();
}

function renderShell() {
  page = el("section", "diy-page");
  page.innerHTML = [
    '<aside class="diy-left">',
      '<div class="diy-panel-head"><div><span class="diy-eyebrow">制卡器</span><h2>DIY 编辑器</h2><p>1000×1404 · 本地素材</p></div></div>',
      '<div class="diy-left-scroll" id="diyLeft">',
        '<div class="diy-group"><h3><b>1</b> 模板</h3><div class="diy-seg" id="diyTemplates">' + TEMPLATES.map((t) => '<button type="button" data-template="' + t.id + '">' + t.label + '</button>').join("") + '</div><button class="btn" id="diyNew" type="button">＋ 新卡</button></div>',
        '<div class="diy-group"><h3><b>2</b> 插画</h3><button class="btn" id="diyArtBtn" type="button">选择插画</button><input id="diyArt" type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden><div class="diy-hint" id="diyArtName">未选择插画</div><div class="diy-grid2"><label class="diy-field">水平偏移<input type="range" data-field="offsetX" min="-300" max="300" step="1"></label><label class="diy-field">竖直偏移<input type="range" data-field="offsetY" min="-500" max="300" step="1"></label></div><div class="diy-grid2"><label class="diy-field">符号高度<input type="range" data-field="symbolHeight" min="0.4" max="1.5" step="0.05"></label><label class="diy-field">整体高度<input type="range" data-field="overallHeight" min="0.8" max="1.15" step="0.01"></label></div><label class="diy-field">插画缩放<input type="range" data-field="artScale" min="0.2" max="3" step="0.05"></label></div>',
        '<div class="diy-group"><h3><b>3</b> 数值</h3><div class="diy-grid2"><label class="diy-field">卡名<input type="text" data-field="name" maxlength="60"></label><label class="diy-field">英文名<input type="text" data-field="englishName" maxlength="60"></label></div><div class="diy-grid2"><label class="diy-field">费用<input type="number" data-field="cost" min="0" max="99"></label><label class="diy-field">行动费<input type="number" data-field="actionCost" min="0" max="99"></label></div><div class="diy-grid2" data-only="unit,flash"><label class="diy-field">攻击<input type="number" data-field="attack" min="0" max="99"></label><label class="diy-field">防御<input type="number" data-field="defense" min="0" max="99"></label></div><div class="diy-grid2" data-only="location"><label class="diy-field">总部血量<input type="number" data-field="hqDefense" min="0" max="999"></label></div></div>',
        '<div class="diy-group"><h3><b>4</b> 兵种 / 国家 / 套装</h3><label class="diy-field">兵种<select data-field="type">' + TYPES.map((t) => '<option value="' + t.value + '">' + t.value + '</option>').join("") + '</select></label><label class="diy-field">扩展包<select data-field="series">' + SETS.map((s) => '<option value="' + s + '">' + s + '</option>').join("") + '</select></label><label class="diy-field">扩展包角标<select data-field="setIcon">' + SETS.map((s) => '<option value="' + s + '">' + s + '</option>').join("") + '</select></label><div class="diy-grid2"><label class="diy-field">稀有度<select data-field="rarity">' + RARITIES.map((r) => '<option value="' + r + '">' + r + '</option>').join("") + '</select></label><label class="diy-field">闪卡颜色<select data-field="flashColor" data-only="flash">' + FLASH_COLORS.map((c) => '<option value="' + c + '">' + c + '</option>').join("") + '</select></label></div><label class="diy-field" data-only="flash">闪卡兵种<select data-field="flashBranch">' + FLASH_BRANCHES.map((b) => '<option value="' + b.value + '">' + b.value + '</option>').join("") + '</select></label></div>',
        '<div class="diy-group"><h3><b>5</b> 词条</h3><div class="diy-kw" id="diyKeywords"></div></div>',
        '<div class="diy-group"><h3><b>6</b> 正文与开关</h3><label class="diy-field">卡牌正文<textarea data-field="text" maxlength="2000" rows="3"></textarea></label><div class="diy-grid2"><label class="diy-field">触发（逗号分隔）<input type="text" data-field="triggers" maxlength="120"></label><label class="diy-field">效果（逗号分隔）<input type="text" data-field="effects" maxlength="120"></label></div><label class="diy-field">目标（逗号分隔）<input type="text" data-field="targets" maxlength="120"></label><label class="diy-check"><input type="checkbox" data-field="playable"> 可构筑</label><label class="diy-check"><input type="checkbox" data-field="showNumber"> 显示卡号</label></div>',
      '</div>',
    '</aside>',
    '<main class="diy-stage" id="diyStage">',
      '<div class="diy-stage-bar"><span class="tiny">模板预设</span><span class="spacer"></span><div class="diy-zoom"><button type="button" data-zoom="fit" class="on">适应</button><button type="button" data-zoom="100">100%</button><button type="button" data-zoom="200">200%</button></div></div>',
      '<div class="diy-canvas-wrap" id="diyCanvasWrap"><canvas id="diyCanvas" width="1000" height="1404" aria-label="DIY 卡面画布"></canvas></div>',
      '<div class="diy-stage-foot"><span>1000 × 1404 · PNG</span><span id="diyZoomHint">适应窗口</span></div>',
    '</main>',
    '<aside class="diy-right">',
      '<div class="diy-panel-head"><div><span class="diy-eyebrow">导出与库</span><h2>导入码</h2><p>16 位 · 服务端发号</p></div></div>',
      '<div class="diy-right-scroll">',
        '<div class="diy-code-box"><span>IMPORT CODE</span><b id="diyCode">—</b><div class="diy-code-actions"><button class="btn" id="diyCopyCode" type="button">复制</button><button class="btn" id="diyNewCode" type="button">重新发号</button></div></div>',
        '<div class="diy-info" id="diyInfo"></div>',
        '<div class="diy-group"><h3>国家 · 原版图标</h3><div class="diy-nations" id="diyNations"></div></div>',
        '<div class="diy-actions"><button class="btn primary" id="diySave" type="button">保存到 DIY 库</button><button class="btn" id="diyPng" type="button">导出 PNG（1000×1404）</button><button class="btn" id="diyZip" type="button">打包 DIY zip</button></div>',
        '<div class="diy-group"><h3>DIY 库</h3><div class="diy-lib" id="diyLib"></div></div>',
      '</div>',
    '</aside>'
  ].join("");
  return page;
}

function bind() {
  refs.templates.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-template]");
    if (!b) return;
    state.template = b.dataset.template;
    setFormValues(); updateTemplateVisibility(); scheduleRender();
  });
  refs.left.addEventListener("input", (ev) => {
    const input = ev.target.closest("[data-field]");
    if (input) readField(input);
  });
  refs.left.addEventListener("change", (ev) => {
    const input = ev.target.closest("[data-field]");
    if (input && (input.tagName === "SELECT" || input.type === "checkbox" || input.type === "range")) readField(input);
  });
  refs.artBtn.addEventListener("click", () => refs.art.click());
  refs.art.addEventListener("change", () => {
    const file = refs.art.files && refs.art.files[0];
    if (!file) return;
    if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) { toast("图片格式不支持（png/jpg/webp/gif）", "warn"); return; }
    if (file.size > 8 * 1024 * 1024) { toast("图片不能超过 8MB", "warn"); return; }
    const reader = new FileReader();
    reader.onload = () => {
      state.art = String(reader.result); state.artPath = null; state.artName = file.name;
      refs.artName.textContent = file.name; scheduleRender();
    };
    reader.readAsDataURL(file);
  });
  refs.stage.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-zoom]");
    if (b) setZoom(b.dataset.zoom);
  });
  refs.canvasWrap.addEventListener("wheel", onWheel, { passive: false });
  refs.canvasWrap.addEventListener("pointerdown", onPointerDown);
  refs.canvasWrap.addEventListener("pointermove", onPointerMove);
  refs.canvasWrap.addEventListener("pointerup", onPointerUp);
  refs.canvasWrap.addEventListener("pointercancel", onPointerUp);
  refs.save.addEventListener("click", saveCard);
  refs.png.addEventListener("click", exportPng);
  refs.zip.addEventListener("click", exportZip);
  refs.copyCode.addEventListener("click", async () => {
    try { await navigator.clipboard.writeText(state.code || ""); toast("已复制导入码"); }
    catch (e) { toast("复制失败：" + (state.code || ""), "warn"); }
  });
  refs.newCode.addEventListener("click", refreshCode);
  document.querySelector("#diyNew").addEventListener("click", newCard);
  refs.lib.addEventListener("click", (ev) => {
    const row = ev.target.closest(".diy-lib-row");
    if (!row) return;
    loadCard(row.dataset.id);
  });
}

export default async function render({ view }) {
  view.innerHTML = "";
  const shell = renderShell();
  view.appendChild(shell);
  refs = {
    left: shell.querySelector("#diyLeft"), templates: shell.querySelector("#diyTemplates"),
    artBtn: shell.querySelector("#diyArtBtn"), art: shell.querySelector("#diyArt"), artName: shell.querySelector("#diyArtName"),
    canvasWrap: shell.querySelector("#diyCanvasWrap"), canvas: shell.querySelector("#diyCanvas"),
    stage: shell.querySelector("#diyStage"), nations: shell.querySelector("#diyNations"),
    code: shell.querySelector("#diyCode"), info: shell.querySelector("#diyInfo"), lib: shell.querySelector("#diyLib"),
    save: shell.querySelector("#diySave"), png: shell.querySelector("#diyPng"), zip: shell.querySelector("#diyZip"),
    copyCode: shell.querySelector("#diyCopyCode"), newCode: shell.querySelector("#diyNewCode"),
    zoomHint: shell.querySelector("#diyZoomHint"),
    zoomBtns: [...shell.querySelectorAll("[data-zoom]")]
  };
  setZoom("fit");   // 首帧就摆正：不等字体/发号/库这三条 await，避免加载期按 100% 裁切
  bind();
  window.__kzDiy = state;
  setFormValues();
  await ensureFonts();
  state.code = null;
  await refreshCode();
  await refreshLibrary();
  await renderCanvas();
  if (state.zoomMode === "fit") setZoom("fit");   // 加载期间容器尺寸可能变了，只在仍是「适应」时重算
  setDirty(false);
  const onKey = (ev) => {
    if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s") { ev.preventDefault(); saveCard(); }
  };
  document.addEventListener("keydown", onKey);
  window.addEventListener("resize", onViewportResize);
  return () => {
    document.removeEventListener("keydown", onKey);
    window.removeEventListener("resize", onViewportResize);
    refs.canvasWrap.removeEventListener("wheel", onWheel);
    refs.canvasWrap.removeEventListener("pointerdown", onPointerDown);
    refs.canvasWrap.removeEventListener("pointermove", onPointerMove);
    refs.canvasWrap.removeEventListener("pointerup", onPointerUp);
    refs.canvasWrap.removeEventListener("pointercancel", onPointerUp);
    drag = null;
  };
}
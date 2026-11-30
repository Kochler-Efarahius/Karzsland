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
const COMMAND_TYPES = new Set(["指令", "反制"]);
function typesFor(template) {
  if (template === "order") return TYPES.filter((t) => COMMAND_TYPES.has(t.value));
  if (template === "unit") return TYPES.filter((t) => !COMMAND_TYPES.has(t.value));
  return TYPES;
}
function updateTypeOptions() {
  if (!refs || !refs.typeSelect) return;
  const allowed = typesFor(state.template);
  if (!allowed.some((t) => t.value === state.type)) state.type = allowed[0].value;
  refs.typeSelect.innerHTML = allowed.map((t) => '<option value="' + t.value + '">' + t.value + "</option>").join("");
  refs.typeSelect.value = state.type;
}
const RARITIES = ["普通", "限定", "特殊", "精英"];
const SETS = ["基础", "军团", "冬季战争", "忠诚", "战区", "战友", "秘密行动", "突破", "血与铁", "海战", "世纪大战"];
const KEYWORDS = ["闪击", "烟幕", "守护", "山地", "伏击", "老兵", "动员", "情报", "重甲", "流亡", "收缴", "奋战", "冲击", "隐蔽", "精英"];
const FLASH_COLORS = ["金色", "红色", "绿色", "蓝色", "黑色", "青色"];
const FLASH_BRANCHES = [{ value: "陆军", dir: "land" }, { value: "空军", dir: "air" }, { value: "指令", dir: "command" }];
const MODES = [
  { id: "common", label: "单位 / 指令" }, { id: "location", label: "总部" },
  { id: "flash", label: "闪卡" }, { id: "preset", label: "模板预设" }
];
const FONT_FACES = ["KZ-Roboto", "KZ-FrankDemi", "KZ-FrankMed", "KZ-Franklin", "KZ-Siyuan", "KZ-SiyuanNormal"];

const state = {
  id: null, code: null, art: null, artPath: null, artName: "",
  mode: "common", template: "unit", type: "步兵单位", nation: "04苏联", name: "新制卡", englishName: "",
  cost: 1, actionCost: 0, attack: 1, defense: 1, hqDefense: 20,
  rarity: "特殊", series: "基础", setIcon: "基础", text: "", keywords: [],
  triggers: [], effects: [], targets: [], playable: true, showNumber: true,
  symbolHeight: 0, overallHeight: 0, artScale: 1, artHeight: 1, offsetX: 0, offsetY: 0,
  flashColor: "金色", flashBranch: "陆军", flashText: "white",
  layoutVersion: 2, nameSize: 90, nameColor: "light", nameDday: false, nameLatinOffset: 0,
  textSize: 65, textCustom: false, textOffset: 0, textLatinOffset: 4, keywordHeight: 0,
  costOffset: 0, actionOffset: 0, statOffset: 0,
  showCountry: true, countryScale: 1, countryOffsetX: 0, countryOffsetY: 0,
  showCategory: true, categoryScale: 1, categoryOffsetX: 0, categoryOffsetY: 0,
  setIconScale: 1, setIconOffsetX: 0, setIconOffsetY: 0,
  barShow: false, barRgb: "",
  showFooter: false, footerText: "", footerSize: 60, footerOffsetX: 0, footerOffsetY: 0,
  typeImage: null, cornerImage: null, typeImageData: null, cornerImageData: null,
  templates: [], presetKind: "corner", presetImageData: null,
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
    // 原版由“兵种”推导框架分支，不由独立分支字段决定
    const air = /战斗机|轰炸机/.test(state.type);
    const command = state.type === "指令" || state.type === "反制";
    const dir = air ? "air" : command ? "command" : "land";
    const suffix = air ? "空军" : command ? "指令" : "陆军";
    return asset("flashCard/frame/" + dir + "/" + state.flashColor + "框架-" + suffix + ".png");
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
  const typeName = typeShort(state.type);
  const baseType = flash
    ? asset("flashCard/type/" + typeName + ".png")
    : asset("category/" + (typeName === "反制" ? "反制指令" : typeName) + ".png");
  const typeSrc = state.typeImage || baseType;
  const cornerSrc = state.cornerImage || (state.setIcon
    ? asset("playerCustomization/cornerIcon/" + (SETS.includes(state.setIcon) ? state.setIcon : "基础") + ".png")
    : null);
  const airType = /战斗机|轰炸机/.test(state.type);
  const neutral = nation.name === "中立";
  const flashShort = nation.short === "anz" ? "eng" : nation.short;
  const flashCountryFile = neutral
    ? asset("country/中立.png")
    : asset("flashCard/country/" + flashShort + (airType ? "_air" : "") + ".png");
  const barCountryFile = flash
    ? flashCountryFile
    : (state.template === "order"
      ? asset("country/" + nationName + ".png")
      : asset("country/" + (neutral ? "中立单位" : nationName + "陆军") + ".png"));
  const imgs = await Promise.all([
    loadImg(artSrc()),
    loadImg(frameAsset()),
    loadImg(cornerSrc),
    loadImg(asset("country/" + nationName + ".png")),
    loadImg(typeSrc),
    loadImg(asset("rarity/" + state.rarity + ".png")),
    loadImg(asset("cardNumber/" + num + ".png")),
    isLoc ? loadImg(asset("location/" + nationName + "_白.png")) : Promise.resolve(null),
    isLoc ? loadImg(asset("location/shields/" + nationName + "_遮罩.png")) : Promise.resolve(null),
    flash && !neutral ? loadImg(asset("flashCard/bottomCountryIcon/底部_" + flashShort + ".png")) : Promise.resolve(null),
    flash ? loadImg(asset("flashCard/rarity/" + state.rarity + "_黑.png")) : Promise.resolve(null),
    loadImg(baseType),
    loadImg(barCountryFile),
    flash ? loadImg(flashCountryFile) : Promise.resolve(null)
  ]);
  if (seq !== state.renderSeq) return;
  const [artImg, frameImg, setImg, countryImg, catImg, rarityImg, numImg, emblemImg, shieldImg, bottomImg, flashRarityImg, baseCatImg, barCountryImg, flashCountryImg] = imgs;
  const ctx = refs.canvas.getContext("2d");
  renderCard(ctx, state, {
    art: artImg || null,
    frame: frameImg,
    setIcon: setImg,
    country: countryImg,
    category: catImg,
    baseCategory: baseCatImg,
    barCountry: barCountryImg,
    flashCountry: flashCountryImg,
    rarity: rarityImg,
    number: numImg,
    numberHi: numImg,
    typeImage: state.typeImage ? catImg : null,
    typeCustom: !!state.typeImage,
    cornerImage: state.cornerImage ? setImg : null,
    locationEmblem: emblemImg,
    locationShield: shieldImg,
    flashBottom: bottomImg,
    flashRarity: flashRarityImg,
    placeholder: false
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
  renderKeywords();
  renderNations();
  updateModeVisibility();
  if (refs.code) refs.code.textContent = state.code || "—";
  if (refs.info) {
    const modeLabel = (MODES.find((m) => m.id === state.mode) || MODES[0]).label;
    refs.info.innerHTML = "<div>模式 <b>" + modeLabel + "</b></div><div>国家 <b>" + nationInfo(state.nation).name + "</b></div><div>导入码 <b>" + (state.code || "—") + "</b></div>";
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
  if (key === "template") { updateModeVisibility(); }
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
    code: state.id ? undefined : state.code,
    showNumber: state.showNumber, symbolHeight: state.symbolHeight, overallHeight: state.overallHeight,
    artScale: state.artScale, artHeight: state.artHeight, layoutVersion: 2,
    nameSize: state.nameSize, nameColor: state.nameColor, nameDday: state.nameDday,
    nameLatinOffset: state.nameLatinOffset, textSize: state.textSize, textCustom: state.textCustom,
    textOffset: state.textOffset, textLatinOffset: state.textLatinOffset, keywordHeight: state.keywordHeight,
    costOffset: state.costOffset, actionOffset: state.actionOffset, statOffset: state.statOffset,
    showCountry: state.showCountry, countryScale: state.countryScale,
    countryOffsetX: state.countryOffsetX, countryOffsetY: state.countryOffsetY,
    showCategory: state.showCategory, categoryScale: state.categoryScale,
    categoryOffsetX: state.categoryOffsetX, categoryOffsetY: state.categoryOffsetY,
    setIconScale: state.setIconScale, setIconOffsetX: state.setIconOffsetX, setIconOffsetY: state.setIconOffsetY,
    barShow: state.barShow, barRgb: state.barRgb,
    showFooter: state.showFooter, footerText: state.footerText, footerSize: state.footerSize,
    footerOffsetX: state.footerOffsetX, footerOffsetY: state.footerOffsetY,
    offsetX: state.offsetX, offsetY: state.offsetY, flashColor: state.flashColor, flashBranch: state.flashBranch, flashText: state.flashText,
    typeImage: state.typeImageData || undefined,
    cornerImage: state.cornerImageData || undefined,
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
    state.typeImage = data.typeImage || null; state.cornerImage = data.cornerImage || null;
    state.typeImageData = null; state.cornerImageData = null;
    state.saving = false; state.dirty = false;
    refs.code.textContent = state.code;
    setDirty(false);
    toast("已保存到 DIY 库：" + state.code);
    await refreshLibrary(); await refreshVersions();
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
    state.flashText = card.flashText || "white";
    state.showNumber = card.showNumber !== false;
    state.offsetX = card.offsetX || 0; state.offsetY = card.offsetY || 0;
    state.symbolHeight = card.symbolHeight ?? 0; state.overallHeight = card.overallHeight ?? 0;
    state.artScale = card.artScale || 1; state.artHeight = card.artHeight ?? 1;
    state.layoutVersion = card.layoutVersion ?? 2;
    state.nameSize = card.nameSize ?? 90; state.nameColor = card.nameColor || "light";
    state.nameDday = card.nameDday === true; state.nameLatinOffset = card.nameLatinOffset ?? 0;
    state.textSize = card.textSize ?? 65; state.textCustom = !!card.textCustom;
    state.textOffset = card.textOffset ?? 0; state.textLatinOffset = card.textLatinOffset ?? 4;
    state.keywordHeight = card.keywordHeight ?? 0;
    state.costOffset = card.costOffset ?? 0; state.actionOffset = card.actionOffset ?? 0; state.statOffset = card.statOffset ?? 0;
    state.showCountry = card.showCountry !== false; state.countryScale = card.countryScale ?? 1;
    state.countryOffsetX = card.countryOffsetX ?? 0; state.countryOffsetY = card.countryOffsetY ?? 0;
    state.showCategory = card.showCategory !== false; state.categoryScale = card.categoryScale ?? 1;
    state.categoryOffsetX = card.categoryOffsetX ?? 0; state.categoryOffsetY = card.categoryOffsetY ?? 0;
    state.setIconScale = card.setIconScale ?? 1;
    state.setIconOffsetX = card.setIconOffsetX ?? 0; state.setIconOffsetY = card.setIconOffsetY ?? 0;
    state.barShow = !!card.barShow; state.barRgb = card.barRgb || "";
    state.showFooter = !!card.showFooter; state.footerText = card.footerText || "";
    state.footerSize = card.footerSize ?? 60; state.footerOffsetX = card.footerOffsetX ?? 0;
    state.footerOffsetY = card.footerOffsetY ?? 0;
    state.typeImage = card.typeImage || null; state.cornerImage = card.cornerImage || null;
    state.typeImageData = null; state.cornerImageData = null;
    state.mode = state.template === "location" ? "location" : state.template === "flash" ? "flash" : "common";
    state.text = card.text || ""; state.keywords = card.keywords || []; state.playable = card.playable !== false;
    state.triggers = card.triggers || []; state.effects = card.effects || []; state.targets = card.targets || [];
    state.artPath = card.image || null; state.art = null;
    state.artName = card.image ? "已保存插画" : "";
    state.dirty = false; state.saving = false;
    updateTypeOptions(); setFormValues(); updateModeVisibility(); scheduleRender(); setZoom("fit"); setDirty(false);
    refreshVersions();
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
  state.mode = "common"; state.template = "unit"; state.type = "步兵单位"; state.nation = "04苏联"; state.name = "新制卡";
  state.englishName = "";
  state.cost = 1; state.actionCost = 0; state.attack = 1; state.defense = 1; state.hqDefense = 20;
  state.rarity = "特殊"; state.series = "基础"; state.setIcon = "基础"; state.text = ""; state.keywords = [];
  state.triggers = []; state.effects = []; state.targets = [];
  state.playable = true; state.showNumber = true; state.symbolHeight = 0; state.overallHeight = 0; state.artScale = 1;
  state.offsetX = 0; state.offsetY = 0; state.artHeight = 1; state.flashColor = "金色"; state.flashBranch = "陆军"; state.flashText = "white";
  state.layoutVersion = 2; state.nameSize = 90; state.nameColor = "light"; state.nameDday = false; state.nameLatinOffset = 0;
  state.textSize = 65; state.textCustom = false; state.textOffset = 0; state.textLatinOffset = 4; state.keywordHeight = 0;
  state.costOffset = 0; state.actionOffset = 0; state.statOffset = 0;
  state.showCountry = true; state.countryScale = 1; state.countryOffsetX = 0; state.countryOffsetY = 0;
  state.showCategory = true; state.categoryScale = 1; state.categoryOffsetX = 0; state.categoryOffsetY = 0;
  state.setIconScale = 1; state.setIconOffsetX = 0; state.setIconOffsetY = 0;
  state.barShow = false; state.barRgb = "";
  state.showFooter = false; state.footerText = ""; state.footerSize = 60; state.footerOffsetX = 0; state.footerOffsetY = 0;
  state.typeImage = null; state.cornerImage = null; state.typeImageData = null; state.cornerImageData = null;
  state.presetKind = "corner"; state.presetImageData = null;
  state.zoomMode = "fit"; drag = null;
  state.dirty = false;
}

function newCard() {
  clearState();
  setFormValues(); updateModeVisibility();
  if (refs.artName) refs.artName.textContent = "未选择插画";
  updateTypeOptions(); scheduleRender(); setZoom("fit"); refreshCode(); refreshVersions(); setDirty(false);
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
  try {
    await renderCanvas();
    const stamp = Date.now();
    const base = state.name || "DIY";
    refs.canvas.toBlob((blob) => {
      if (!blob) { toast("导出失败：画布为空", "bad"); return; }
      download(blob, base + "_1000x1404_" + stamp + ".png");
      thumbCanvas().toBlob((small) => {
        if (small) download(small, base + "_416x585_" + stamp + ".png");
        toast("已导出 1000×1404 + 416×585 PNG");
      }, "image/png");
    }, "image/png");
  } catch (err) {
    console.error(err);
    toast("导出失败：" + err.message, "bad");
  }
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

function modeButtons() {
  return MODES.map((m) => '<button type="button" data-mode="' + m.id + '">' + m.label + "</button>").join("");
}

function group(n, title, body, hint) {
  return '<div class="diy-group"><h3><b>' + n + "</b>" + title + (hint ? '<span class="diy-hint-inline">' + hint + "</span>" : "") + "</h3>" + body + "</div>";
}

function renderShell() {
  const typeOptions = typesFor(state.template).map((t) => '<option value="' + t.value + '">' + t.value + "</option>").join("");
  const rarityOptions = RARITIES.map((r) => '<option value="' + r + '">' + r + "</option>").join("");
  const setOptions = SETS.map((s) => '<option value="' + s + '">' + s + "</option>").join("");
  const flashColorOptions = FLASH_COLORS.map((c) => '<option value="' + c + '">' + c + "</option>").join("");
  const flashBranchOptions = FLASH_BRANCHES.map((b) => '<option value="' + b.value + '">' + b.value + "</option>").join("");
  const keywordChips = KEYWORDS.map((k) => '<button type="button" data-kw="' + k + '">' + k + "</button>").join("");

  page = el("section", "diy-page");
  page.innerHTML = [
    '<aside class="diy-left">',
      '<div class="diy-panel-head"><div><span class="diy-eyebrow">制卡器</span><h2>DIY 编辑器</h2><p>1000×1404 · 原版素材</p></div></div>',
      '<div class="diy-modes" id="diyModes">' + modeButtons() + "</div>",
      '<button class="btn" id="diyNew" type="button" style="width:112px!important;min-width:112px;max-width:112px;height:28px;padding:0 14px;margin:8px 14px 0;font-size:10px;display:inline-flex;align-items:center;justify-content:center">＋ 新卡</button>',
      '<div class="diy-left-scroll" id="diyLeft">',
        '<div id="diyCardForm">',
          group("1", "类型", '<div class="diy-seg" id="diyCommonType"><button type="button" data-template="unit">单位</button><button type="button" data-template="order">指令</button></div>' +
            '<div class="diy-grid2" style="margin-top:6px"><label class="diy-field" data-only="common,flash">兵种<select data-field="type">' + typeOptions + '</select></label>' +
            '<label class="diy-field">国家<select data-field="nation">' + NATIONS.map((n) => '<option value="' + n.code + '">' + n.name + "</option>").join("") + "</select></label></div>" +
            '<div class="diy-grid2" data-only="flash"><label class="diy-field">闪卡颜色<select data-field="flashColor">' + flashColorOptions + "</select></label></div>", "单位 / 指令 / 总部 / 闪卡"),
          group("2", "图片", '<button class="btn" id="diyArtBtn" type="button">选择插画</button><input id="diyArt" type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden><div class="diy-hint" id="diyArtName">未选择插画</div>' +
            '<div class="diy-grid2"><label class="diy-field">水平偏移<input type="range" data-field="offsetX" min="-300" max="300" step="1"></label><label class="diy-field">竖直偏移<input type="range" data-field="offsetY" min="-500" max="300" step="1"></label></div>' +
            '<div class="diy-grid2"><label class="diy-field">插画缩放<input type="range" data-field="artScale" min="0.2" max="3" step="0.05"></label><label class="diy-field">插画高度<input type="number" data-field="artHeight" min="0.2" max="3" step="0.05"></label></div>', "拖动 / 滚轮"),
          group("3", "卡名与设置",
            '<div class="diy-grid2"><label class="diy-field">卡名<input type="text" data-field="name" maxlength="60"></label><label class="diy-field" data-only="location">英文名<input type="text" data-field="englishName" maxlength="60"></label></div>' +
            '<div class="diy-grid2"><label class="diy-field">字号<input type="range" data-field="nameSize" min="20" max="200" step="1"></label><label class="diy-field">字距<input type="range" data-field="nameLatinOffset" min="-20" max="40" step="1"></label></div>' +
            '<div class="diy-grid2"><label class="diy-field" data-only="common">卡名色<select data-field="nameColor"><option value="dark">深色</option><option value="light">浅色</option></select></label><label class="diy-check"><input type="checkbox" data-field="nameDday"> 英文用 D-DAY</label></div>' +
            '<div class="diy-grid2" data-only="flash"><label class="diy-field">字色<select data-field="flashText"><option value="white">白字</option><option value="black">黑字</option></select></label></div>'),
          group("4", "数值",
            '<div class="diy-grid2"><label class="diy-field" data-only="common,flash">费用<input type="number" data-field="cost" min="0" max="99"></label><label class="diy-field" data-only="common,flash">行动费<input type="number" data-field="actionCost" min="0" max="99"></label></div>' +
            '<div class="diy-grid2" data-only="common,flash"><label class="diy-field">攻击<input type="number" data-field="attack" min="0" max="99"></label><label class="diy-field">防御<input type="number" data-field="defense" min="0" max="99"></label></div>' +
            '<div class="diy-grid2" data-only="location"><label class="diy-field">总部血量<input type="number" data-field="hqDefense" min="0" max="999"></label></div>',
            "common / location / flash"),
          group("5", "正文 / 词条 / 稀有",
            '<label class="diy-field">卡牌正文<textarea data-field="text" maxlength="2000" rows="3"></textarea></label>' +
            '<div class="diy-grid2"><label class="diy-field">触发（逗号分隔）<input type="text" data-field="triggers" maxlength="120"></label><label class="diy-field">效果（逗号分隔）<input type="text" data-field="effects" maxlength="120"></label></div>' +
            '<label class="diy-field">目标（逗号分隔）<input type="text" data-field="targets" maxlength="120"></label>' +
            '<label class="diy-check"><input type="checkbox" data-field="playable"> 可构筑</label>' +
            '<div class="diy-kw" id="diyKeywords" data-only="common,flash">' + keywordChips + "</div>" +
            '<div class="diy-grid2" data-only="common,flash" style="margin-top:6px"><label class="diy-field">稀有度<select data-field="rarity">' + rarityOptions + '</select></label><label class="diy-field">词条高度<input type="number" data-field="keywordHeight" min="-50" max="50" step="1"></label></div>' +
            '<label class="diy-field" data-only="common,flash">扩展包角标<select data-field="setIcon">' + setOptions + "</select></label>"),
          group("6", "高级版式",
            '<details class="diy-adv"><summary>展开：位置 / 缩放 / 色条 / 正文</summary>' +
              '<div class="diy-grid2"><label class="diy-check"><input type="checkbox" data-field="showNumber"> 显示卡号</label><label class="diy-check"><input type="checkbox" data-field="textCustom"> 正文 # 标记</label></div>' +
              '<div class="diy-grid2"><label class="diy-field">正文大小<input type="number" data-field="textSize" min="20" max="120" step="1"></label><label class="diy-field">正文偏移<input type="number" data-field="textOffset" min="-200" max="200" step="1"></label></div>' +
              '<div class="diy-grid2"><label class="diy-field">符号高度<input type="number" data-field="symbolHeight" min="-100" max="100" step="1"></label><label class="diy-field">整体高度<input type="number" data-field="overallHeight" min="-100" max="100" step="1"></label></div>' +
              '<div class="diy-grid2" data-only="common,flash"><label class="diy-field">种类缩放<input type="number" data-field="categoryScale" min="0" max="3" step="0.05"></label><label class="diy-field">角标缩放<input type="number" data-field="setIconScale" min="0" max="3" step="0.05"></label></div>' +
              '<div class="diy-grid2"><label class="diy-field">种类 H<input type="number" data-field="categoryOffsetX" min="-500" max="500" step="1"></label><label class="diy-field">种类 V<input type="number" data-field="categoryOffsetY" min="-500" max="500" step="1"></label></div>' +
              '<div class="diy-grid2"><label class="diy-field">徽记 H<input type="number" data-field="countryOffsetX" min="-500" max="500" step="1"></label><label class="diy-field">徽记 V<input type="number" data-field="countryOffsetY" min="-500" max="500" step="1"></label></div>' +
              '<div class="diy-grid2"><label class="diy-field">角标 H<input type="number" data-field="setIconOffsetX" min="-500" max="500" step="1"></label><label class="diy-field">角标 V<input type="number" data-field="setIconOffsetY" min="-500" max="500" step="1"></label></div>' +
              '<div class="diy-grid2"><label class="diy-check"><input type="checkbox" data-field="showCountry"> 显示徽记</label><label class="diy-check" data-only="common,flash"><input type="checkbox" data-field="showCategory"> 显示种类</label></div>' +
              '<div class="diy-grid2" data-only="common,flash"><label class="diy-check"><input type="checkbox" data-field="barShow"> 国标底色条</label><label class="diy-field">RGB<input type="text" data-field="barRgb" placeholder="32,40,46"></label></div><label class="diy-field" data-only="location">徽记缩放<input type="number" data-field="countryScale" min="0" max="3" step="0.05"></label>' +
            "</details>"),
          group("7", "作者署名",
            '<div class="diy-grid2"><label class="diy-check"><input type="checkbox" data-field="showFooter"> 显示署名</label><label class="diy-field">字号<input type="number" data-field="footerSize" min="8" max="40" step="1"></label></div>' +
            '<label class="diy-field">署名<input type="text" data-field="footerText" maxlength="60"></label>' +
            '<div class="diy-grid2"><label class="diy-field">X<input type="number" data-field="footerOffsetX" min="-500" max="500" step="1"></label><label class="diy-field">Y<input type="number" data-field="footerOffsetY" min="-500" max="500" step="1"></label></div>'),
        "</div>",
        '<div id="diyPresetForm" hidden>',
          group("P", "预设类型", '<div class="diy-seg diy-preset-kinds" id="diyPresetKinds">' +
            '<button type="button" data-kind="bar">国标底色</button><button type="button" data-kind="type">种类</button><button type="button" data-kind="keyword">词条</button><button type="button" data-kind="corner">角标</button></div>' +
            '<label class="diy-field" style="margin-top:6px">预设名<input type="text" id="diyPresetName" maxlength="40" placeholder="例如：冬季底色"></label>' +
            '<div id="diyPresetBar"><div class="diy-grid3"><label class="diy-field">R<input type="number" id="diyPresetR" min="0" max="255"></label><label class="diy-field">G<input type="number" id="diyPresetG" min="0" max="255"></label><label class="diy-field">B<input type="number" id="diyPresetB" min="0" max="255"></label></div></div>' +
            '<div id="diyPresetImageRow" hidden><button class="btn" id="diyPresetFileBtn" type="button">选择预设图</button><input id="diyPresetFile" type="file" accept="image/png,image/jpeg,image/webp" hidden><div class="diy-hint" id="diyPresetImageName">未选择图片</div></div>' +
            '<div id="diyPresetKeywordRow" hidden><label class="diy-field">词条文本<input type="text" id="diyPresetKeyword" maxlength="80" placeholder="例如：闪击"></label></div>' +
            '<div class="diy-grid2"><label class="diy-field">H<input type="number" id="diyPresetX" min="-500" max="500"></label><label class="diy-field">V<input type="number" id="diyPresetY" min="-500" max="500"></label></div>' +
            '<label class="diy-field">缩放<input type="number" id="diyPresetScale" min="0" max="3" step="0.05"></label>' +
            '<button class="btn primary" id="diyPresetSave" type="button">保存为预设</button>', "存进 diy_templates"),
          group("A", "应用到当前卡", '<p class="diy-hint">在右侧“本地模板库”点“应用”：底色/种类/角标会复制到当前卡；词条会追加。</p>'),
        "</div>",
      "</div>",
    "</aside>",
    '<main class="diy-stage" id="diyStage">',
      '<div class="diy-stage-bar"><span class="tiny" id="diyStageLabel">模板预设</span><span class="spacer"></span><div class="diy-zoom"><button type="button" data-zoom="fit" class="on">适应</button><button type="button" data-zoom="100">100%</button><button type="button" data-zoom="200">200%</button></div></div>',
      '<div class="diy-canvas-wrap" id="diyCanvasWrap"><canvas id="diyCanvas" width="1000" height="1404" aria-label="DIY 卡面画布"></canvas></div>',
      '<div class="diy-stage-foot"><span>1000 × 1404 · PNG</span><span id="diyZoomHint">适应窗口</span></div>',
    "</main>",
    '<aside class="diy-right">',
      '<div class="diy-right-scroll">',
        '<div id="diyCardSide">',
          '<div class="diy-panel-head"><div><span class="diy-eyebrow">导出与库</span><h2>导入码</h2><p>16 位 · 服务端发号</p></div></div>',
          '<div class="diy-code-box"><span>IMPORT CODE</span><b id="diyCode">—</b><div class="diy-code-actions"><button class="btn" id="diyCopyCode" type="button">复制</button></div></div>',
          '<div class="diy-info" id="diyInfo"></div>',
          '<div class="diy-group"><h3>国家 · 原版图标</h3><div class="diy-nations" id="diyNations"></div></div>',
          '<div class="diy-actions"><button class="btn primary" id="diySave" type="button">保存到 DIY 库</button><button class="btn" id="diyPng" type="button">导出 PNG（1000×1404）</button><button class="btn" id="diyZip" type="button">打包 DIY zip</button><button class="btn" id="diyImport" type="button">导入 DIY zip</button><input id="diyImportFile" type="file" accept=".zip,application/zip" hidden></div>',
          '<div class="diy-group"><h3>版本历史</h3><div class="diy-version-list" id="diyVersions"></div></div>',
          '<div class="diy-group"><h3>DIY 库</h3><div class="diy-lib" id="diyLib"></div></div>',
        "</div>",
        '<div id="diyPresetSide" hidden>',
          '<div class="diy-panel-head"><div><span class="diy-eyebrow">模板预设</span><h2>本地模板库</h2><p>国标底色 / 种类 / 词条 / 角标</p></div></div>',
          '<div class="diy-group"><div class="diy-lib" id="diyPresetList"></div><button class="btn" id="diyPresetRefresh" type="button" style="width:100%;margin-top:6px">刷新预设</button></div>',
          '<div class="diy-group"><h3>说明</h3><p class="diy-hint">预设保存在 user.db，随备份/zip 走；应用到卡时图片会复制到卡目录，删预设不影响旧卡。</p></div>',
        "</div>",
      "</div>",
    "</aside>"
  ].join("");
  return page;
}

function setMode(mode) {
  if (!MODES.some((m) => m.id === mode)) return;
  state.mode = mode;
  if (mode !== "preset") {
    state.template = mode === "common" ? (state.template === "order" ? "order" : "unit") : mode;
  }
  setFormValues();
  updateModeVisibility();
  scheduleRender();
  if (mode === "preset") refreshTemplates();
}

function updateModeVisibility() {
  updateTypeOptions();
  if (!refs.cardForm) return;
  const preset = state.mode === "preset";
  refs.cardForm.hidden = preset;
  refs.presetForm.hidden = !preset;
  refs.cardSide.hidden = preset;
  refs.presetSide.hidden = !preset;
  for (const b of refs.modes.querySelectorAll("[data-mode]")) b.classList.toggle("on", b.dataset.mode === state.mode);
  if (refs.commonType) refs.commonType.hidden = state.mode !== "common";
  for (const node of refs.cardForm.querySelectorAll("[data-only]")) {
    node.hidden = !node.dataset.only.split(",").includes(state.mode);
  }
  if (refs.stageLabel) refs.stageLabel.textContent = (MODES.find((m) => m.id === state.mode) || MODES[0]).label;
  if (refs.cardForm) for (const b of refs.commonType.querySelectorAll("[data-template]")) b.classList.toggle("on", b.dataset.template === state.template);
}

function updatePresetFields() {
  if (!refs.presetKinds) return;
  for (const b of refs.presetKinds.querySelectorAll("[data-kind]")) b.classList.toggle("on", b.dataset.kind === state.presetKind);
  refs.presetBar.hidden = state.presetKind !== "bar";
  refs.presetImageRow.hidden = !(state.presetKind === "type" || state.presetKind === "corner");
  refs.presetKeywordRow.hidden = state.presetKind !== "keyword";
}

function renderPresetList() {
  if (!refs.presetList) return;
  refs.presetList.innerHTML = "";
  if (!state.templates.length) {
    refs.presetList.appendChild(el("div", "diy-lib-empty", "还没有预设，先在上面保存一个。"));
    return;
  }
  const labels = { bar: "国标底色", type: "种类", keyword: "词条", corner: "角标" };
  for (const tpl of state.templates) {
    const row = document.createElement("div");
    row.className = "diy-preset-row";
    row.dataset.id = tpl.id;
    if (tpl.image) {
      const img = document.createElement("img");
      img.src = tpl.image; img.alt = ""; row.appendChild(img);
    } else {
      const sw = document.createElement("i");
      sw.className = "diy-preset-swatch";
      sw.style.background = tpl.colorRgb ? "rgb(" + tpl.colorRgb + ")" : "var(--line)";
      row.appendChild(sw);
    }
    const info = document.createElement("div");
    info.className = "diy-preset-info";
    info.innerHTML = "<b>" + (tpl.name || "未命名") + "</b><span>" + (labels[tpl.kind] || tpl.kind) + "</span>";
    row.appendChild(info);
    const apply = document.createElement("button");
    apply.type = "button"; apply.className = "btn"; apply.dataset.action = "apply"; apply.textContent = "应用";
    const del = document.createElement("button");
    del.type = "button"; del.className = "btn"; del.dataset.action = "delete"; del.textContent = "删除";
    row.appendChild(apply); row.appendChild(del);
    refs.presetList.appendChild(row);
  }
}

async function refreshTemplates() {
  try {
    const data = await api("/api/diy/templates");
    state.templates = data.items || [];
    renderPresetList();
  } catch (err) { toast("读取预设失败：" + err.message, "bad"); }
}

async function applyTemplate(tpl) {
  try {
    if (tpl.kind === "bar") {
      state.barShow = true; state.barRgb = tpl.colorRgb || "";
    } else if (tpl.kind === "keyword") {
      const text = tpl.text || tpl.name;
      if (text && !state.keywords.includes(text)) state.keywords = state.keywords.concat([text]);
    } else if (tpl.image) {
      const blob = await (await fetch(tpl.image)).blob();
      const dataUrl = await new Promise((resolve) => {
        const fr = new FileReader();
        fr.onload = () => resolve(String(fr.result));
        fr.readAsDataURL(blob);
      });
      if (tpl.kind === "type") {
        state.typeImage = tpl.image; state.typeImageData = dataUrl;
        state.categoryOffsetX = tpl.offsetX || 0; state.categoryOffsetY = tpl.offsetY || 0;
        state.categoryScale = tpl.scale || 1;
      }
      if (tpl.kind === "corner") {
        state.cornerImage = tpl.image; state.cornerImageData = dataUrl;
        state.setIconOffsetX = tpl.offsetX || 0; state.setIconOffsetY = tpl.offsetY || 0;
        state.setIconScale = tpl.scale || 1;
      }
    }
    setFormValues(); updateModeVisibility(); scheduleRender();
    toast("已应用预设：" + (tpl.name || tpl.kind));
  } catch (err) { toast("应用预设失败：" + err.message, "bad"); }
}

async function removeTemplate(tpl) {
  const ok = await confirmDialog({ title: "删除预设", message: "确定删除「" + (tpl.name || tpl.kind) + "」？已应用的卡不受影响。", okText: "删除", cancelText: "取消", danger: true });
  if (!ok) return;
  try { await api("/api/diy/templates/" + encodeURIComponent(tpl.id), { method: "DELETE" }); await refreshTemplates(); toast("已删除预设"); }
  catch (err) { toast("删除预设失败：" + err.message, "bad"); }
}

async function savePreset() {
  const name = (refs.presetName.value || "").trim();
  if (!name) { toast("先填预设名", "warn"); return; }
  const payload = {
    kind: state.presetKind, name,
    offsetX: Number(refs.presetX.value) || 0, offsetY: Number(refs.presetY.value) || 0,
    scale: Number(refs.presetScale.value) || 1,
    colorRgb: [refs.presetR.value, refs.presetG.value, refs.presetB.value].join(","),
    text: refs.presetKeyword.value || "",
  };
  if (payload.kind === "bar") {
    payload.colorRgb = [refs.presetR.value, refs.presetG.value, refs.presetB.value].join(",");
  } else if (state.presetImageData) {
    payload.image = state.presetImageData;
  } else if (payload.kind === "type" || payload.kind === "corner") {
    toast("种类/角标预设需要一张图片", "warn"); return;
  }
  try {
    await api("/api/diy/templates", { method: "POST", body: payload });
    state.presetImageData = null;
    refs.presetName.value = ""; refs.presetImageName.textContent = "未选择图片";
    await refreshTemplates(); toast("已保存预设：" + name);
  } catch (err) { toast("保存预设失败：" + err.message, "bad"); }
}

async function refreshVersions() {
  if (!refs.versions) return;
  refs.versions.innerHTML = "";
  if (!state.id) { refs.versions.appendChild(el("div", "diy-lib-empty", "保存后显示版本")); return; }
  try {
    const data = await api("/api/diy/cards/" + encodeURIComponent(state.id) + "/versions");
    const items = data.items || [];
    if (!items.length) { refs.versions.appendChild(el("div", "diy-lib-empty", "暂无版本")); return; }
    for (const v of items) {
      const row = document.createElement("button");
      row.type = "button"; row.className = "diy-version-row";
      row.innerHTML = "<b>v" + v.version + "</b><span>" + (v.created_at || "") + "</span>";
      row.addEventListener("click", () => revertVersion(v.version));
      refs.versions.appendChild(row);
    }
  } catch (err) { refs.versions.appendChild(el("div", "diy-lib-empty", "版本读取失败")); }
}

async function revertVersion(version) {
  if (!state.id) return;
  const ok = await confirmDialog({ title: "回滚版本", message: "回滚到 v" + version + "？当前未保存修改会丢失。", okText: "回滚", cancelText: "取消", danger: true });
  if (!ok) return;
  try {
    await api("/api/diy/cards/" + encodeURIComponent(state.id) + "/revert", { method: "POST", body: { version } });
    await loadCard(state.id);
    await refreshVersions();
    toast("已回滚到 v" + version);
  } catch (err) { toast("回滚失败：" + err.message, "bad"); }
}

async function importZipFile() {
  const file = refs.importFile.files && refs.importFile.files[0];
  if (!file) return;
  const reader = new FileReader();
  reader.onload = async () => {
    try {
      const raw = String(reader.result || "").split(",")[1] || "";
      const data = await api("/api/import/diy", { method: "POST", body: { data: raw } });
      toast("已导入 " + data.imported + " 张，跳过 " + (data.skipped || []).length + " 条" + (data.templatesImported ? "，预设 " + data.templatesImported : ""));
      await refreshLibrary(); await refreshTemplates();
      if (state.id) await refreshVersions();
    } catch (err) { toast("导入失败：" + err.message, "bad"); }
    refs.importFile.value = "";
  };
  reader.readAsDataURL(file);
}

function bind() {
  refs.modes.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-mode]"); if (!b) return; setMode(b.dataset.mode);
  });
  refs.commonType.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-template]"); if (!b) return;
    state.template = b.dataset.template; updateModeVisibility(); updateTypeOptions(); scheduleRender();
  });
  refs.left.addEventListener("input", (ev) => {
    const input = ev.target.closest("[data-field]"); if (input) readField(input);
  });
  refs.left.addEventListener("change", (ev) => {
    const input = ev.target.closest("[data-field]");
    if (input && (input.tagName === "SELECT" || input.type === "checkbox" || input.type === "range" || input.type === "number")) readField(input);
  });
  refs.kwBox.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-kw]"); if (!b) return;
    const kw = b.dataset.kw;
    if (state.keywords.includes(kw)) state.keywords = state.keywords.filter((x) => x !== kw);
    else state.keywords = state.keywords.concat([kw]);
    renderKeywords(); scheduleRender();
  });
  refs.artBtn.addEventListener("click", () => refs.art.click());
  refs.art.addEventListener("change", () => {
    const file = refs.art.files && refs.art.files[0]; if (!file) return;
    if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) { toast("图片格式不支持（png/jpg/webp/gif）", "warn"); return; }
    if (file.size > 8 * 1024 * 1024) { toast("图片不能超过 8MB", "warn"); return; }
    const reader = new FileReader();
    reader.onload = () => { state.art = String(reader.result); state.artPath = null; state.artName = file.name; refs.artName.textContent = file.name; scheduleRender(); };
    reader.readAsDataURL(file);
  });
  refs.stage.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-zoom]"); if (b) setZoom(b.dataset.zoom);
  });
  refs.canvasWrap.addEventListener("wheel", onWheel, { passive: false });
  refs.canvasWrap.addEventListener("pointerdown", onPointerDown);
  refs.canvasWrap.addEventListener("pointermove", onPointerMove);
  refs.canvasWrap.addEventListener("pointerup", onPointerUp);
  refs.canvasWrap.addEventListener("pointercancel", onPointerUp);
  refs.save.addEventListener("click", saveCard);
  refs.png.addEventListener("click", exportPng);
  refs.zip.addEventListener("click", exportZip);
  refs.importBtn.addEventListener("click", () => refs.importFile.click());
  refs.importFile.addEventListener("change", importZipFile);
  refs.copyCode.addEventListener("click", async () => {
    try { await navigator.clipboard.writeText(state.code || ""); toast("已复制导入码"); }
    catch (e) { toast("复制失败：" + (state.code || ""), "warn"); }
  });
  refs.presetKinds.addEventListener("click", (ev) => {
    const b = ev.target.closest("[data-kind]"); if (!b) return;
    state.presetKind = b.dataset.kind; updatePresetFields();
  });
  refs.presetSave.addEventListener("click", savePreset);
  refs.presetRefresh.addEventListener("click", refreshTemplates);
  refs.presetFileBtn.addEventListener("click", () => refs.presetFile.click());
  refs.presetFile.addEventListener("change", () => {
    const file = refs.presetFile.files && refs.presetFile.files[0]; if (!file) return;
    const reader = new FileReader();
    reader.onload = () => { state.presetImageData = String(reader.result); refs.presetImageName.textContent = file.name; };
    reader.readAsDataURL(file);
  });
  refs.presetList.addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-action]"); if (!btn) return;
    const row = btn.closest(".diy-preset-row"); if (!row) return;
    const tpl = state.templates.find((t) => t.id === row.dataset.id); if (!tpl) return;
    if (btn.dataset.action === "apply") applyTemplate(tpl);
    else if (btn.dataset.action === "delete") removeTemplate(tpl);
  });
  document.querySelector("#diyNew").addEventListener("click", newCard);
  refs.lib.addEventListener("click", (ev) => {
    const row = ev.target.closest(".diy-lib-row"); if (!row) return; loadCard(row.dataset.id);
  });
}

export default async function render({ view }) {
  view.innerHTML = "";
  const shell = renderShell();
  view.appendChild(shell);
  refs = {
    left: shell.querySelector("#diyLeft"), modes: shell.querySelector("#diyModes"),
    cardForm: shell.querySelector("#diyCardForm"), presetForm: shell.querySelector("#diyPresetForm"),
    commonType: shell.querySelector("#diyCommonType"), stageLabel: shell.querySelector("#diyStageLabel"),
    artBtn: shell.querySelector("#diyArtBtn"), art: shell.querySelector("#diyArt"), artName: shell.querySelector("#diyArtName"),
    canvasWrap: shell.querySelector("#diyCanvasWrap"), canvas: shell.querySelector("#diyCanvas"),
    stage: shell.querySelector("#diyStage"), nations: shell.querySelector("#diyNations"),
    code: shell.querySelector("#diyCode"), info: shell.querySelector("#diyInfo"), lib: shell.querySelector("#diyLib"),
    kwBox: shell.querySelector("#diyKeywords"),
    typeSelect: shell.querySelector('[data-field="type"]'),
    save: shell.querySelector("#diySave"), png: shell.querySelector("#diyPng"), zip: shell.querySelector("#diyZip"),
    importBtn: shell.querySelector("#diyImport"), importFile: shell.querySelector("#diyImportFile"),
    versions: shell.querySelector("#diyVersions"),
    copyCode: shell.querySelector("#diyCopyCode"),
    zoomHint: shell.querySelector("#diyZoomHint"), zoomBtns: [...shell.querySelectorAll("[data-zoom]")],
    presetKinds: shell.querySelector("#diyPresetKinds"), presetName: shell.querySelector("#diyPresetName"),
    presetBar: shell.querySelector("#diyPresetBar"), presetImageRow: shell.querySelector("#diyPresetImageRow"),
    presetKeywordRow: shell.querySelector("#diyPresetKeywordRow"), presetR: shell.querySelector("#diyPresetR"),
    presetG: shell.querySelector("#diyPresetG"), presetB: shell.querySelector("#diyPresetB"),
    presetFileBtn: shell.querySelector("#diyPresetFileBtn"), presetFile: shell.querySelector("#diyPresetFile"),
    presetImageName: shell.querySelector("#diyPresetImageName"), presetKeyword: shell.querySelector("#diyPresetKeyword"),
    presetX: shell.querySelector("#diyPresetX"), presetY: shell.querySelector("#diyPresetY"),
    presetScale: shell.querySelector("#diyPresetScale"), presetSave: shell.querySelector("#diyPresetSave"),
    presetList: shell.querySelector("#diyPresetList"), presetRefresh: shell.querySelector("#diyPresetRefresh"),
    presetSide: shell.querySelector("#diyPresetSide"), cardSide: shell.querySelector("#diyCardSide")
  };
  setZoom("fit");
  bind();
  window.__kzDiy = state; window.__kzDiyRender = renderCanvas;
  setFormValues();
  updateModeVisibility();
  updatePresetFields();
  setDirty(state.dirty);
  await ensureFonts();
  if (state.id) {
    state.code = state.id;
    if (refs.code) refs.code.textContent = state.code;
  } else {
    state.code = null;
    await refreshCode();
  }
  await refreshLibrary();
  await renderCanvas();
  await refreshVersions();
  if (state.zoomMode === "fit") setZoom("fit");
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
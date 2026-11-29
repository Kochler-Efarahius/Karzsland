// mock.js —— DIY 页面设计稿：真实画布 + 真实素材，仅用于看布局
import { renderCard, ensureFonts } from "/js/pages/diy-render.js";

const PAGE = new URLSearchParams(location.search).get("page") || "common";
const ASSET = "/diy-assets/CardMake/";
const ART = "/art/m4a1";
const asset = (p) => ASSET + p.split("/").map(encodeURIComponent).join("/");

const cache = new Map();
function load(src) {
  if (!src) return Promise.resolve(null);
  if (cache.has(src)) return cache.get(src);
  const p = new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
  cache.set(src, p);
  return p;
}

let artCache = null;
function artImage() {
  if (artCache) return artCache;
  artCache = (async () => {
    const img = await load(ART);
    if (!img) return null;
    const c = document.createElement("canvas");
    c.width = 920; c.height = 960;
    const g = c.getContext("2d");
    g.imageSmoothingQuality = "high";
    g.drawImage(img, 0, 0, 920, 960);
    return c;
  })();
  return artCache;
}

const states = {
  common: {
    template: "unit", type: "坦克单位", nation: "05美国", cost: 4, actionCost: 1,
    attack: 5, defense: 4, hqDefense: 20, rarity: "精英", series: "基础", setIcon: "基础",
    name: "谢尔曼", englishName: "M4A1", text: "闪击。部署：抽一张牌。", keywords: ["闪击"],
    showNumber: true, symbolHeight: 1, overallHeight: 1, artScale: 1, offsetX: 0, offsetY: 0,
    flashColor: "金色", flashBranch: "陆军",
  },
  location: {
    template: "location", type: "指令", nation: "04苏联", cost: 0, actionCost: 0,
    attack: 0, defense: 0, hqDefense: 20, rarity: "特殊", series: "基础", setIcon: "基础",
    name: "莫斯科", englishName: "MOSCOW", text: "总部。初始防御 20。", keywords: [],
    showNumber: false, symbolHeight: 1, overallHeight: 1, artScale: 1, offsetX: 0, offsetY: 0,
    flashColor: "金色", flashBranch: "陆军",
  },
  flash: {
    template: "flash", type: "坦克单位", nation: "05美国", cost: 4, actionCost: 1,
    attack: 5, defense: 4, hqDefense: 20, rarity: "精英", series: "基础", setIcon: "基础",
    name: "谢尔曼", englishName: "M4A1", text: "", keywords: [],
    showNumber: true, symbolHeight: 1, overallHeight: 1, artScale: 1, offsetX: 0, offsetY: 0,
    flashColor: "金色", flashBranch: "陆军",
  },
};

async function imagesFor(kind) {
  const s = states[kind];
  const isLoc = kind === "location";
  const isFlash = kind === "flash";
  const num = s.cost >= 10 ? "K_10" : "K_0_9";
  const [art, frame, setIcon, country, category, rarity, number, emblem, shield, flashBottom, flashRarity] =
    await Promise.all([
      isLoc ? Promise.resolve(null) : artImage(),
      load(isLoc ? asset("frame/基地边框.png")
        : isFlash ? asset("flashCard/frame/land/金色框架-陆军.png")
        : asset("frame/单位边框.png")),
      load(asset("playerCustomization/cornerIcon/基础.png")),
      load(asset(isLoc ? "country/苏联.png" : "country/美国.png")),
      load(asset(isFlash ? "flashCard/type/坦克.png" : "category/坦克.png")),
      load(asset(isFlash ? "flashCard/rarity/精英_黑.png" : "rarity/精英.png")),
      load(asset("cardNumber/" + num + ".png")),
      isLoc ? load(asset("location/苏联_白.png")) : null,
      isLoc ? load(asset("location/shields/苏联_遮罩.png")) : null,
      isFlash ? load(asset("flashCard/bottomCountryIcon/底部_usa.png")) : null,
      isFlash ? load(asset("flashCard/rarity/精英_黑.png")) : null,
    ]);
  return { art, frame, setIcon, country, category, rarity, number, numberHi: number,
    locationEmblem: emblem, locationShield: shield, flashBottom, flashRarity, placeholder: false };
}

async function paint(canvas, kind) {
  const imgs = await imagesFor(kind);
  renderCard(canvas.getContext("2d"), states[kind], imgs);
}

const offscreen = new Map();
function cardCanvas(kind) {
  if (!offscreen.has(kind)) {
    const c = document.createElement("canvas");
    c.width = 1000; c.height = 1404;
    offscreen.set(kind, paint(c, kind).then(() => c));
  }
  return offscreen.get(kind);
}

async function thumb(kind, w = 208, h = 292) {
  const src = await cardCanvas(kind);
  const c = document.createElement("canvas");
  c.width = w; c.height = h;
  c.getContext("2d").drawImage(src, 0, 0, w, h);
  return c;
}

function copyInto(canvas, src) {
  canvas.width = src.width; canvas.height = src.height;
  canvas.getContext("2d").drawImage(src, 0, 0);
}

// ---------- 小工具 ----------
const seg = (items, active) => '<div class="mk-seg">' + items.map((x) => '<button class="' + (x === active ? "on" : "") + '">' + x + "</button>").join("") + "</div>";
const slider = (label, value, min, max, stepv = 1) =>
  '<label class="mk-field"><span>' + label + '</span><div class="mk-slider"><input type="range" min="' + min + '" max="' + max + '" step="' + stepv + '" value="' + value + '"><span class="v">' + value + "</span></div></label>";
const stepper = (label, value) =>
  '<div class="mk-field"><span>' + label + '</span><div class="mk-step"><button>−</button><div class="n">' + value + '</div><button>＋</button></div></div>';
const field = (label, value, ph = "") =>
  '<label class="mk-field"><span>' + label + '</span><input class="mk-input" value="' + value + '" placeholder="' + ph + '"></label>';
const area = (label, value) =>
  '<label class="mk-field"><span>' + label + '</span><textarea class="mk-area">' + value + "</textarea></label>";
const toggle = (label, on) =>
  '<div class="mk-switchrow"><span>' + label + '</span><span class="mk-switch ' + (on ? "on" : "") + '"></span></div>';
const sec = (n, title, body, hint = "") =>
  '<section class="mk-sec"><h3><b>' + n + "</b>" + title + (hint ? '<span class="hint">' + hint + "</span>" : "") + "</h3>" + body + "</section>";

const ic = (name) => '<svg class="i"><use href="#i-' + name + '"/></svg>';

// ---------- 共用壳 ----------
const modeTabs = (active) => '<div class="mk-modes">' +
  [["common", "单位 / 指令"], ["location", "总部"], ["flash", "闪卡"], ["preset", "模板预设"]]
    .map(([k, label]) => '<a class="' + (k === active ? "on" : "") + '" href="?page=' + k + '">' + label + "</a>").join("") +
  "</div>";

function sidePanel(code) {
  return '<h2>导出与库</h2>' +
    '<div class="mk-code"><span>IMPORT CODE</span><b>' + code + '</b><div class="mini"><button>复制</button><button>重新发号</button></div></div>' +
    '<div class="mk-side-actions">' +
      '<button class="btn primary">保存到 DIY 库</button>' +
      '<button class="btn">导出 PNG（1000×1404）</button>' +
      '<button class="btn">预览</button>' +
      '<button class="btn">打包 DIY zip</button>' +
    '</div>' +
    '<div class="mk-side-sec"><h3>版本历史</h3>' +
      '<div class="mk-version cur"><span class="dot"></span><b>v3</b><span>当前</span><span class="tail">刚刚</span></div>' +
      '<div class="mk-version"><span class="dot"></span><b>v2</b><span>字段调整</span><span class="tail">06:12</span></div>' +
      '<div class="mk-version"><span class="dot"></span><b>v1</b><span>创建</span><span class="tail">06:04</span></div>' +
    '</div>' +
    '<div class="mk-side-sec"><h3>DIY 库</h3><div class="mk-mini-list">' +
      '<button class="mk-mini"><span class="th"><canvas data-kind="common"></canvas></span><span class="tt"><b>谢尔曼</b><span>单位 · v3</span></span></button>' +
      '<button class="mk-mini"><span class="th"><canvas data-kind="location"></canvas></span><span class="tt"><b>莫斯科</b><span>总部 · v1</span></span></button>' +
      '<button class="mk-mini"><span class="th"><canvas data-kind="flash"></canvas></span><span class="tt"><b>谢尔曼</b><span>闪卡 · v2</span></span></button>' +
    '</div></div>';
}

function stageHTML(crumb, foot) {
  return '<main class="mk-stage">' +
    '<div class="mk-stage-bar"><div class="mk-crumb">DIY <span style="color:var(--muted-2)">/</span> <b>' + crumb + '</b></div>' +
      '<div class="mk-zoom"><button class="on">适应</button><button>100%</button><button>200%</button></div></div>' +
    '<div class="mk-canvas-wrap"><canvas id="stage" width="1000" height="1404"></canvas></div>' +
    '<div class="mk-stage-foot"><span>1000 × 1404 · PNG</span><span class="r">' + foot + '</span></div>' +
    '</main>';
}

function editorShell(active, title, sub, crumb, form, code, foot) {
  return '<div class="mk-editor">' +
    '<aside class="mk-form"><div class="mk-form-head"><div class="ttl"><b>' + title + '</b><span>' + sub + "</span></div></div>" + modeTabs(active) + form + "</aside>" +
    stageHTML(crumb, foot) +
    '<aside class="mk-side">' + sidePanel(code) + "</aside>" +
    "</div>";
}

// ---------- 页面：菜单 ----------
function menuPage() {
  const entries = [
    { href: "?page=common", ic: "card", title: "单位 / 指令", desc: "四类模板、符号与数值，最常见的制卡入口。", tag: "3 个页面 · 12 个字段", tint: "#E7EEF9", ink: "#33507A", line: "#C9D8EE" },
    { href: "?page=location", ic: "shield", title: "总部", desc: "英文名、国徽、血量盾与总部版式。", tag: "9 国徽记 · 血量盾", tint: "#F1E8D8", ink: "#6E5320", line: "#E2D2B6" },
    { href: "?page=flash", ic: "flash", title: "闪卡", desc: "6 色 × 3 兵种的闪卡框与白/黑字色。", tag: "18 种组合", tint: "#F8EBC8", ink: "#7A5A12", line: "#EAD7A4" },
    { href: "?page=template", ic: "layers", title: "模板预设", desc: "国标底色、种类、词条、角标，存进本地库。", tag: "4 类预设", tint: "#EDE8F7", ink: "#5A447E", line: "#D8CFEC" },
    { href: "?page=tutorial", ic: "check", title: "审核标准", desc: "投稿前的图片、格式、内容检查清单。", tag: "3 类问题", tint: "#F9E6DD", ink: "#8A452C", line: "#EFCFC0" },
  ];
  return '<div class="mk-menu">' +
    '<section class="mk-hero"><div class="mk-hero-copy">' +
      '<span class="mk-eyebrow">DIY · 制卡工作台</span>' +
      '<h1 class="mk-h1">做一张<br><em>自己的 KARDS 卡</em></h1>' +
      '<p class="mk-sub">四类模板、原版素材、1000×1404 出图。字段、偏移、字号都按原版 diykard 的常量对齐；从选模板到导出 PNG，都在本机完成。</p>' +
      '<div class="mk-actions"><a class="btn primary" href="?page=common">开始制卡</a><a class="btn" href="#recent">我的 DIY 卡</a></div>' +
      '<div class="mk-hero-meta"><div class="m"><b>1,646</b><span>官方卡</span></div><div class="m"><b>180</b><span>制卡素材</span></div><div class="m"><b>1000×1404</b><span>PNG 出图</span></div></div>' +
    '</div><div class="mk-hero-cards">' +
      '<div class="mk-hcard c1"><canvas data-hero="common"></canvas></div>' +
      '<div class="mk-hcard c2"><canvas data-hero="location"></canvas></div>' +
      '<div class="mk-hcard c3"><canvas data-hero="flash"></canvas></div>' +
    '</div></section>' +
    '<div class="mk-entries">' + entries.map((e) =>
      '<a class="mk-entry" href="' + e.href + '" style="--tint:' + e.tint + ';--tint-ink:' + e.ink + ';--tint-line:' + e.line + '">' +
        '<span class="ic">' + ic(e.ic) + "</span>" +
        '<span class="arrow">' + ic("arrow") + "</span>" +
        "<h3>" + e.title + "</h3><p>" + e.desc + "</p><span class=\"tag\">" + e.tag + "</span></a>").join("") + "</div>" +
    '<section class="mk-recent" id="recent"><div class="mk-recent-head"><h2>我的 DIY 卡</h2><span class="n">共 12 张 · 最近更新</span><a class="link" href="#">查看全部 →</a></div>' +
      '<div class="mk-cards">' +
        '<a class="mk-card" href="?page=common"><span class="thumb"><canvas data-recent="common"></canvas></span><span class="nm"><b>谢尔曼</b><span>v3</span></span><span class="meta">单位 · 美国 · 06:12</span></a>' +
        '<a class="mk-card" href="?page=location"><span class="thumb"><canvas data-recent="location"></canvas></span><span class="nm"><b>莫斯科</b><span>v1</span></span><span class="meta">总部 · 苏联 · 06:08</span></a>' +
        '<a class="mk-card" href="?page=flash"><span class="thumb"><canvas data-recent="flash"></canvas></span><span class="nm"><b>谢尔曼</b><span>v2</span></span><span class="meta">闪卡 · 金色 · 06:04</span></a>' +
        '<a class="mk-card" href="#"><span class="thumb"><canvas data-recent="blank"></canvas></span><span class="nm"><b>未命名</b><span>v1</span></span><span class="meta">指令 · 英国 · 昨天</span></a>' +
        '<a class="mk-card new" href="?page=common"><span class="plus">' + ic("plus") + "</span><b>新建卡片</b><span>从模板开始</span></a>" +
        '<a class="mk-card new" href="#"><span class="plus">' + ic("up") + "</span><b>从 zip 导入</b><span>恢复备份</span></a>" +
      "</div></section></div>";
}

// ---------- 页面：单位 / 指令 ----------
function commonPage() {
  const form =
    sec("01", "模板与兵种", seg(["单位", "指令"], "单位") +
      '<div class="mk-row2" style="margin-top:8px">' +
        '<label class="mk-field"><span>兵种</span><select class="mk-select"><option>坦克单位</option><option>步兵单位</option><option>火炮单位</option></select></label>' +
        '<label class="mk-field"><span>国家</span><select class="mk-select"><option>美国</option><option>苏联</option><option>英国</option></select></label>' +
      "</div>", "单位 / 指令") +
    sec("02", "图片", '<button class="btn" style="width:100%">选择插画</button><div class="mk-note" style="margin-top:4px">m4a1_art.jpg · 已裁切</div>' +
      slider("水平偏移", 0, -300, 300) + slider("竖直偏移", 0, -500, 300) + slider("缩放", 1, 0.2, 3, 0.05), "拖动 / 滚轮") +
    sec("03", "卡名与设置", field("卡名", "谢尔曼") +
      '<div class="mk-row2">' + slider("字号", 72, 35, 90) + slider("字距", 0, -10, 20) + "</div>" +
      toggle("英文 D-DAY", true) + toggle("深色卡名", true) +
      '<div class="mk-swatchrow" style="margin-top:6px"><span class="mk-note">卡名色</span><span class="mk-swatch" style="background:#3b3a40"></span><span class="mk-swatch on" style="background:#afae94"></span></div>') +
    sec("04", "数值", '<div class="mk-row2">' +
      '<label class="mk-field"><span>费用</span><input class="mk-input" value="4"></label>' +
      '<label class="mk-field"><span>行动费</span><input class="mk-input" value="1"></label>' +
      '<label class="mk-field"><span>攻击</span><input class="mk-input" value="5"></label>' +
      '<label class="mk-field"><span>防御</span><input class="mk-input" value="4"></label></div>') +
    sec("05", "词条与稀有", '<div class="mk-chips"><span class="chip on">闪击</span><span class="chip">守护</span><span class="chip">重甲 2</span><span class="chip">烟幕</span><span class="chip">伏击</span><span class="chip">+</span></div>' +
      '<div style="margin-top:8px">' + seg(["普通", "限定", "特殊", "精英"], "精英") + "</div>" + slider("词条高度", 0, -20, 20)) +
    sec("06", "高级", toggle("显示卡号", true) +
      '<div class="mk-row2">' + stepper("符号高度", "1.00") + stepper("整体高度", "1.00") + "</div>" +
      toggle("开启自定义", true) +
      '<div class="mk-advanced">' +
        '<div class="mk-note">国标底色条</div>' +
        '<div class="mk-colorbar"><span class="lbl">R</span><input type="range" min="0" max="255" value="32"><span class="mk-swatch" style="width:16px;height:16px;background:rgb(32,40,46)"></span></div>' +
        '<div class="mk-colorbar"><span class="lbl">G</span><input type="range" min="0" max="255" value="40"></div>' +
        '<div class="mk-colorbar"><span class="lbl">B</span><input type="range" min="0" max="255" value="46"></div>' +
        '<div class="mk-row2">' + stepper("种类缩放", "1.00") + stepper("角标缩放", "1.25") + "</div>" +
        '<div class="mk-row2">' + stepper("种类 H", "0") + stepper("种类 V", "0") + "</div>" +
      "</div>") +
    sec("07", "作者署名", field("底部署名", "谢尔曼 · DIY") + slider("字号", 16, 8, 32) + toggle("显示署名", true));

  return editorShell("common", "单位 / 指令", "COMMON · 1000×1404", "单位 / 指令", form, "202611300655X0PE", "模板：单位 · 美国 · 精英");
}

// ---------- 页面：总部 ----------
function locationPage() {
  const form =
    sec("01", "模板", '<div class="mk-chips"><span class="chip on">莫斯科</span><span class="chip">华盛顿</span><span class="chip">伦敦</span><span class="chip">阿登</span><span class="chip">仰光</span><span class="chip">自定义</span></div>', "5 个预设") +
    sec("02", "图片", '<button class="btn" style="width:100%">选择插画</button><div class="mk-note" style="margin-top:4px">未选择 · 使用羊皮纸底</div>' +
      slider("水平偏移", 0, -300, 300) + slider("竖直偏移", 0, -500, 300)) +
    sec("03", "英文名称", field("英文名", "MOSCOW") +
      '<div class="mk-row2"><label class="mk-field"><span>字体</span><select class="mk-select"><option>Sov</option><option>Ger</option><option>Eng</option></select></label>' + slider("字号", 92, 40, 160) + "</div>" +
      slider("字距", 0, -10, 20)) +
    sec("04", "数值", stepper("总部血量", "20") + '<div class="mk-note">血量盾按国家遮罩裁切，数字居中。</div>') +
    sec("05", "名称与正文", field("名称", "莫斯科") + area("正文", "总部。初始防御 20。")) +
    sec("06", "高级", '<div class="mk-row2">' + stepper("符号高度", "1.00") + stepper("整体高度", "1.00") + "</div>" +
      toggle("启用遮罩", true) + toggle("显示国徽", true)) +
    sec("07", "作者署名", field("底部署名", "总部预设 · 莫斯科") + toggle("显示署名", true));

  return editorShell("location", "总部", "LOCATION · 1000×1404", "总部", form, "202611300655L0CA", "模板：总部 · 苏联 · 莫斯科");
}

// ---------- 页面：闪卡 ----------
function flashPage() {
  const colors = ["金色", "红色", "绿色", "蓝色", "黑色", "青色"];
  const form =
    sec("01", "模板", '<div class="mk-swatchrow">' + colors.map((c, i) =>
      '<span class="mk-swatch ' + (i === 0 ? "on" : "") + '" title="' + c + '" style="background:' +
      ["#d8b25a", "#b4453f", "#4d7a4a", "#3f5f8f", "#2f3330", "#3f7f7f"][i] + '"></span>').join("") + "</div>" +
      '<div style="margin-top:8px">' + seg(["陆军", "空军", "指令"], "陆军") + "</div>", "6 色 × 3 兵种") +
    sec("02", "图片", '<button class="btn" style="width:100%">选择插画</button><div class="mk-note" style="margin-top:4px">m4a1_art.jpg · 金色框</div>' +
      slider("水平偏移", 0, -300, 300) + slider("竖直偏移", 0, -500, 300) + slider("缩放", 1, 0.2, 3, 0.05)) +
    sec("03", "卡名与设置", field("卡名", "谢尔曼") + toggle("英文 D-DAY", true) + '<div class="mk-note" style="margin:4px 0 5px">字色</div>' + seg(["白字", "黑字"], "白字")) +
    sec("04", "数值", '<div class="mk-row2">' +
      '<label class="mk-field"><span>费用</span><input class="mk-input" value="4"></label>' +
      '<label class="mk-field"><span>行动费</span><input class="mk-input" value="1"></label>' +
      '<label class="mk-field"><span>攻击</span><input class="mk-input" value="5"></label>' +
      '<label class="mk-field"><span>防御</span><input class="mk-input" value="4"></label></div>') +
    sec("05", "词条与稀有", area("正文", "") + '<div class="mk-chips" style="margin-top:8px"><span class="chip on">闪击</span><span class="chip">守护</span><span class="chip">重甲 2</span><span class="chip">+</span></div>' +
      '<div style="margin-top:8px">' + seg(["普通", "限定", "特殊", "精英"], "精英") + "</div>") +
    sec("06", "高级", toggle("显示卡号", true) +
      '<div class="mk-row2">' + stepper("符号高度", "1.00") + stepper("整体高度", "1.00") + "</div>" +
      toggle("开启自定义", true)) +
    sec("07", "作者署名", field("底部署名", "谢尔曼 · DIY") + toggle("显示署名", true));

  return editorShell("flash", "闪卡", "FLASH · 1000×1404", "闪卡", form, "202611300655F1A8", "模板：闪卡 · 金色 · 陆军");
}

// ---------- 页面：模板预设 ----------
function templatePage() {
  const form =
    '<div class="mk-form-head"><div class="ttl"><b>模板预设</b><span>PRESET · 本地库</span></div></div>' + modeTabs("preset") +
    '<details open><summary><span class="n">01</span>国标与底色</summary><div class="body">' +
      '<div class="mk-note">R / G / B 控制国标底色条；也可上传一张底色图。</div>' +
      '<div class="mk-colorbar"><span class="lbl">R</span><input type="range" min="0" max="255" value="32"><span class="v">32</span></div>' +
      '<div class="mk-colorbar"><span class="lbl">G</span><input type="range" min="0" max="255" value="40"><span class="v">40</span></div>' +
      '<div class="mk-colorbar"><span class="lbl">B</span><input type="range" min="0" max="255" value="46"><span class="v">46</span></div>' +
      '<div class="mk-swatchrow"><span class="mk-swatch" style="width:52px;background:rgb(32,40,46)"></span><span class="mk-note">当前底色</span></div>' +
      '<button class="btn">上传底色图</button></div></details>' +
    '<details open><summary><span class="n">02</span>种类</summary><div class="body">' +
      '<div class="mk-row2">' + stepper("H", "0") + stepper("V", "0") + "</div>" + slider("缩放", 1, 0, 2, 0.05) +
      '<button class="btn">上传种类图标</button><div class="mk-note">默认取官方 category 精灵图中间格。</div></div></details>' +
    '<details><summary><span class="n">03</span>词条</summary><div class="body">' +
      field("词条名", "闪击") + field("英文/缩写", "BLITZ") + '<button class="btn">上传词条图标</button></div></details>' +
    '<details><summary><span class="n">04</span>角标</summary><div class="body">' +
      '<div class="mk-row2">' + stepper("H", "0") + stepper("V", "0") + "</div>" + slider("缩放", 1, 0, 2, 0.05) +
      '<button class="btn">上传角标</button></div></details>';

  const side = '<h2>本地模板库</h2>' +
    '<div class="mk-tpl-grid">' +
      ["基础", "军团", "冬季战争", "忠诚", "战区", "战友"].map((n) =>
        '<div class="mk-tpl-item"><img src="/diy-assets/CardMake/playerCustomization/cornerIcon/' + encodeURIComponent(n) + '.png" alt=""><span>' + n + "</span></div>").join("") +
    "</div>" +
    '<div class="mk-side-actions"><button class="btn primary">保存当前模板</button><button class="btn">导入预设</button><button class="btn">导出预设</button></div>' +
    '<div class="mk-side-sec"><h3>说明</h3><div class="mk-note">预设保存在本地库，随 DIY 备份/zip 一起走；不写入官方数据。</div></div>';

  return '<div class="mk-tpl">' +
    '<aside class="mk-tpl-form">' + form + "</aside>" +
    '<main class="mk-stage mk-tpl-stage">' +
      '<div class="mk-stage-bar"><div class="mk-crumb">DIY <span style="color:var(--muted-2)">/</span> <b>模板预设</b></div><div class="mk-zoom"><button class="on">适应</button><button>100%</button></div></div>' +
      '<div class="mk-canvas-wrap"><canvas id="stage" width="1000" height="1404"></canvas></div>' +
      '<div class="mk-stage-foot"><span>预览：单位卡 · 基础角标</span><span class="r">应用后回单位页继续调</span></div>' +
    "</main>" +
    '<aside class="mk-tpl-side">' + side + "</aside></div>";
}

// ---------- 页面：审核标准 ----------
function tutorialPage() {
  return '<div class="mk-doc">' +
    '<aside class="mk-doc-nav"><a class="on" href="#">01 图片问题</a><a href="#">02 格式问题</a><a href="#">03 内容问题</a><a href="#">投稿检查清单</a></aside>' +
    '<main class="mk-doc-body"><h1>审核标准</h1><p class="lead">投稿前先按这三类问题自查。下面是小标题与检查点；最终文案在 S1 从原版页面逐字提取。</p>' +
      '<details open><summary>图片问题</summary><div class="body"><ul>' +
        "<li>插画是否清晰、没有被拉伸或压扁；主体是否被卡框裁掉。</li>" +
        "<li>插画比例与卡面 5:7 的关系；小图放大后是否糊。</li>" +
        "<li>是否使用了未授权的官方美术或他人作品。</li>" +
      "</ul></div></details>" +
      '<details open><summary>格式问题</summary><div class="body"><ul>' +
        "<li>导出必须是 1000×1404 PNG；不要二次压缩成 JPG。</li>" +
        "<li>卡名、费用、攻击/防御的位置是否与原版一致；中英混排是否歪。</li>" +
        "<li>费用 ≥10、攻击/防御 ≥10 时是否用了两位数版式。</li>" +
      "</ul></div></details>" +
      '<details><summary>内容问题</summary><div class="body"><ul>' +
        "<li>数值是否明显失衡；词条是否与描述一致。</li>" +
        "<li>国家、兵种、稀有度是否与卡面素材匹配。</li>" +
        "<li>正文错别字、标点、换行；是否超出卡面安全区。</li>" +
      "</ul></div></details>" +
      '<p class="mk-note" style="margin-top:12px">注：以上为设计稿示意文案，不是原版逐字文本；S1 会从 base.apk 的审核页提取原文。</p>' +
    "</main>" +
    '<aside class="mk-doc-side"><h3>投稿前检查</h3>' +
      '<div class="mk-check done"><span class="box"></span><span>1000×1404 PNG</span></div>' +
      '<div class="mk-check done"><span class="box"></span><span>卡名/费用无裁切</span></div>' +
      '<div class="mk-check"><span class="box"></span><span>正文 ≤ 6 行</span></div>' +
      '<div class="mk-check"><span class="box"></span><span>词条与描述一致</span></div>' +
      '<div class="mk-check"><span class="box"></span><span>插画授权确认</span></div>' +
      '<div class="mk-divider"></div><div class="mk-note">检查清单是设计稿新增的桌面辅助，不改变原版审核文案。</div>' +
    "</aside></div>";
}

// ---------- 装配 ----------
const VIEW = document.getElementById("view");
VIEW.innerHTML = PAGE === "location" ? locationPage()
  : PAGE === "flash" ? flashPage()
  : (PAGE === "preset" || PAGE === "template") ? templatePage()
  : PAGE === "menu" ? menuPage()
  : PAGE === "tutorial" ? tutorialPage()
  : commonPage();

async function paintThumbs() {
  const jobs = [];
  for (const c of document.querySelectorAll("canvas[data-kind]")) {
    const kind = c.dataset.kind;
    jobs.push(thumb(kind, 208, 292).then((t) => { c.width = t.width; c.height = t.height; c.getContext("2d").drawImage(t, 0, 0); }));
  }
  for (const c of document.querySelectorAll("canvas[data-hero]")) {
    const kind = c.dataset.hero;
    jobs.push(cardCanvas(kind).then((src) => copyInto(c, src)));
  }
  for (const c of document.querySelectorAll("canvas[data-recent]")) {
    const kind = c.dataset.recent;
    if (kind === "blank") {
      c.width = 208; c.height = 292;
      const g = c.getContext("2d");
      g.fillStyle = "#e7e2d2"; g.fillRect(0, 0, 208, 292);
      g.strokeStyle = "rgba(90,80,60,.25)"; g.lineWidth = 2; g.strokeRect(8, 8, 192, 276);
      g.fillStyle = "rgba(90,80,60,.45)"; g.font = "12px sans-serif"; g.textAlign = "center";
      g.fillText("未选择插画", 104, 146);
    } else {
      jobs.push(thumb(kind, 208, 292).then((t) => { c.width = t.width; c.height = t.height; c.getContext("2d").drawImage(t, 0, 0); }));
    }
  }
  await Promise.all(jobs);
}

async function paintStage() {
  const c = document.getElementById("stage");
  if (!c) return;
  const kind = PAGE === "location" ? "location" : PAGE === "flash" ? "flash" : "common";
  await cardCanvas(kind).then((src) => copyInto(c, src));
}

(async () => {
  await ensureFonts(asset);
  await paintThumbs();
  await paintStage();
  document.body.dataset.ready = "1";
  window.__ready = true;
})().catch((err) => {
  console.error(err);
  document.body.dataset.ready = "error";
});

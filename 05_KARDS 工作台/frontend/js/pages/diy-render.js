// diy-render.js —— DIY 卡面渲染器（2026-11-30 复刻版）
// 逐层对齐原版 diykard（index-CTw2cKeY.js）的 common / location / flash 三段函数。
// 这里只画，不管状态与素材加载；调用方传 (ctx, state, imgs)。
export const CW = 1000;
export const CH = 1404;
const RADIUS = 29;

// 8 个卡面字族 + 5 个国家英文名字体（原版 CSS/FontFace 组合）
export const FONT_FILES = [
  ["Roboto-Black", "fonts/Roboto-Black.ttf"],
  ["Frank-Gothic-Demi-Cond", "fonts/FRADMCN.ttf"],
  ["Frank-Gothic-Medium-Cond", "fonts/FRAMDCN.ttf"],
  ["Franklin-Gothic-Demi", "fonts/Franklin-Gothic-Demi.ttf"],
  ["SiYuanHeiTiBold", "fonts/SourceHanSansCN-Bold.otf"],
  ["SiYuanHeiTiNormal", "fonts/SiYuanHeiTi-Normal.otf"],
  ["FangZhengKaiTi", "fonts/locationEngNameFonts/FangZhengKaiTiJianTi-1.ttf"],
  ["D-DAY", "fonts/D-DAY.ttf"],
  ["Ger", "fonts/locationEngNameFonts/Ger.woff2"],
  ["Eng", "fonts/locationEngNameFonts/Eng.woff2"],
  ["Usa", "fonts/locationEngNameFonts/Usa.woff2"],
  ["Jap", "fonts/locationEngNameFonts/Jap.woff2"],
  ["Sov", "fonts/locationEngNameFonts/Sov.woff2"],
];

let fontsPromise = null;

export function ensureFonts(assetUrl) {
  if (fontsPromise) return fontsPromise;
  const jobs = FONT_FILES.map(([name, file]) => {
    try {
      const face = new FontFace(name, "url(\"" + assetUrl(file) + "\")");
      document.fonts.add(face);
      return face.load().catch(() => null);
    } catch (e) {
      return Promise.resolve(null);
    }
  });
  fontsPromise = Promise.all(jobs).then(() => document.fonts.ready).catch(() => null);
  return fontsPromise;
}

// 原版卡名分流：只认 ASCII 字母/数字/半角符号；中文走思源黑体
const ASCII_LATIN = /[a-zA-Z\d!@#$%^&*()_+\-=\[\]{};':"\\|,.<>\/?]/;
// 正文/词条分流：额外把中文标点算作拉丁侧的“Frank”候选（原版正则如此）
const TEXT_LATIN = /[a-zA-Z\d!@#$%^&*()_+\-=\[\]{};':"\\|,.<>\/?。，、；：？！“”‘’（）【】《》…～·]/;
const CJK_RE = /[\u4e00-\u9fff]/;

const CJK_BOLD = "SiYuanHeiTiBold";
const CJK_NORMAL = "SiYuanHeiTiNormal";
const FRANK_DEMI = "Frank-Gothic-Demi-Cond";
const FRANK_MED = "Frank-Gothic-Medium-Cond";
const ROBOTO = "Roboto-Black";

const font = (size, family) => size + "px " + family;
const num = (v, d = 0) => {
  const n = Number(v);
  return Number.isFinite(n) ? n : d;
};
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const pctScale = (v, d = 0) => clamp(1 + num(v, d) / 100, 0.05, 3);

function clipRound(ctx, w, h, r) {
  const s = r || RADIUS;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(w - s, 0);
  ctx.quadraticCurveTo(w, 0, w, s);
  ctx.lineTo(w, h - s);
  ctx.quadraticCurveTo(w, h, w - s, h);
  ctx.lineTo(s, h);
  ctx.quadraticCurveTo(0, h, 0, h - s);
  ctx.lineTo(0, s);
  ctx.quadraticCurveTo(0, 0, s, 0);
  ctx.closePath();
  ctx.clip();
}

function rgbText(value, fallback = "46,51,47") {
  const parts = String(value || "").split(",");
  if (parts.length !== 3) return fallback;
  const nums = parts.map((x) => clamp(Math.round(Number(x) || 0), 0, 255));
  return nums.join(",");
}

// 卡名：逐字混排；拉丁字体与中文不同，拉丁基线可下移
function drawMixed(ctx, text, x, y, size, latinFamily, latinDy) {
  let cx = x;
  ctx.textBaseline = "middle";
  for (const ch of String(text || "")) {
    const latin = ASCII_LATIN.test(ch);
    ctx.font = font(size, latin ? latinFamily : CJK_BOLD);
    ctx.fillText(ch, cx, latin ? y + (latinDy || 0) : y);
    cx += ctx.measureText(ch).width;
  }
  return cx - x;
}

function measureMixed(ctx, text, size, latinFamily) {
  let w = 0;
  for (const ch of String(text || "")) {
    const latin = ASCII_LATIN.test(ch);
    ctx.font = font(size, latin ? latinFamily : CJK_BOLD);
    w += ctx.measureText(ch).width;
  }
  return w;
}

// 正文标记：# 切换“粗体中文”；非 # 段按字符自动分流
function markupStyles(text) {
  const chars = [];
  let bold = false;
  for (const ch of String(text || "")) {
    if (ch === "#") { bold = !bold; continue; }
    chars.push({ ch, style: bold ? 1 : (TEXT_LATIN.test(ch) ? 2 : 3) });
  }
  return chars;
}

function lineWidth(ctx, chars, size) {
  let w = 0;
  for (const c of chars) {
    ctx.font = font(size, c.style === 2 ? FRANK_MED : c.style === 1 ? CJK_BOLD : CJK_NORMAL);
    w += ctx.measureText(c.ch).width;
  }
  return w;
}

// 856 宽折行；保留每行的起始字符下标，供 # 标记分段
function wrapMarkup(ctx, text, size, max = 856) {
  const lines = [];
  for (const para of String(text || "").split("\n")) {
    const chars = markupStyles(para);
    let cur = [];
    for (const c of chars) {
      const next = cur.concat([c]);
      if (lineWidth(ctx, next, size) > max && cur.length) {
        lines.push(cur);
        cur = [c];
      } else {
        cur = next;
      }
    }
    lines.push(cur);
  }
  return lines;
}

function drawLine(ctx, chars, x, y, size, latinDy) {
  let cx = x;
  ctx.textBaseline = "top";
  for (const c of chars) {
    const family = c.style === 2 ? FRANK_MED : c.style === 1 ? CJK_BOLD : CJK_NORMAL;
    ctx.font = font(size, family);
    ctx.fillText(c.ch, cx, y + (c.style === 2 ? latinDy : 0));
    cx += ctx.measureText(c.ch).width;
  }
}

// 正文块：非末行左对齐 x=72，末行居中；common 行距 size+10，location/flash 70
function drawText(ctx, text, opts) {
  if (!text) return;
  const size = opts.size || 62;
  const lineH = opts.lineH || size + 10;
  const lines = wrapMarkup(ctx, text, size);
  lines.forEach((chars, i) => {
    const y = opts.y + i * lineH;
    const w = lineWidth(ctx, chars, size);
    const x = i === lines.length - 1 ? (CW - w) / 2 : 72;
    drawLine(ctx, chars, x, y + (opts.offset || 0), size, opts.latinDy || 0);
  });
}

function drawKeywords(ctx, list, y, size, latinDy) {
  if (!list || !list.length) return;
  const text = list.join(", ");
  const parts = text.split(/(\d+|,)/);
  let total = 0;
  for (const part of parts) {
    ctx.font = /\d|,/.test(part) ? font(size, FRANK_DEMI) : font(size, CJK_BOLD);
    total += ctx.measureText(part).width;
  }
  let x = (CW - total) / 2;
  ctx.textBaseline = "top";
  for (const part of parts) {
    if (!part) continue;
    const isNum = /\d|,/.test(part);
    ctx.font = isNum ? font(size, FRANK_DEMI) : font(size, CJK_BOLD);
    ctx.fillText(part, isNum ? x + 2 : x, y + (isNum ? 5 + (latinDy || 0) : 0));
    x += ctx.measureText(part).width;
  }
}

// 攻/防/种类底板
function plateCircle(ctx, cx, cy, r) {
  ctx.beginPath(); ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.fillStyle = "rgb(46,51,47)"; ctx.fill();
  ctx.lineWidth = 7; ctx.strokeStyle = "#d9d5c8"; ctx.stroke();
}
function plateShield(ctx, cx, cy, r) {
  ctx.beginPath();
  ctx.moveTo(cx - r, cy - r + 12);
  ctx.quadraticCurveTo(cx - r, cy - r, cx - r + 20, cy - r);
  ctx.lineTo(cx + r - 20, cy - r);
  ctx.quadraticCurveTo(cx + r, cy - r, cx + r, cy - r + 12);
  ctx.lineTo(cx + r, cy + r * 0.15);
  ctx.quadraticCurveTo(cx + r, cy + r * 0.75, cx, cy + r);
  ctx.quadraticCurveTo(cx - r, cy + r * 0.75, cx - r, cy + r * 0.15);
  ctx.closePath();
  ctx.fillStyle = "rgb(46,51,47)"; ctx.fill();
  ctx.lineWidth = 7; ctx.strokeStyle = "#d9d5c8"; ctx.stroke();
}
function plateSquare(ctx, cx, cy, size, radius) {
  const x = cx - size, y = cy - size, w = size * 2, h = size * 2, r2 = radius || 16;
  ctx.beginPath();
  ctx.moveTo(x + r2, y); ctx.lineTo(x + w - r2, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r2);
  ctx.lineTo(x + w, y + h - r2);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r2, y + h);
  ctx.lineTo(x + r2, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r2);
  ctx.lineTo(x, y + r2);
  ctx.quadraticCurveTo(x, y, x + r2, y);
  ctx.closePath();
  ctx.fillStyle = "rgb(46,51,47)"; ctx.fill();
  ctx.lineWidth = 7; ctx.strokeStyle = "#d9d5c8"; ctx.stroke();
}

function drawArt(ctx, s, imgs, w, h) {
  if (!imgs.art) return;
  const ov = pctScale(s.overallHeight, 0);
  if (imgs.placeholder) {
    const sc = Math.max(w / imgs.art.width, (h * ov) / imgs.art.height);
    const aw = imgs.art.width * sc, ah = imgs.art.height * sc;
    ctx.drawImage(imgs.art, w / 2 - aw / 2 + num(s.offsetX), h / 2 - ah / 2 + num(s.offsetY), aw, ah);
  } else {
    const asc = clamp(num(s.artScale, 1), 0.2, 3);
    const aw = imgs.art.width * asc, ah = imgs.art.height * ov * asc;
    ctx.drawImage(imgs.art, w / 2 - aw / 2 + num(s.offsetX), h / 2 - ah / 2 + num(s.offsetY), aw, ah);
  }
}

function setIconImage(s, imgs) {
  return imgs.cornerImage || imgs.setIcon;
}

function categoryImage(s, imgs) {
  return imgs.typeImage || imgs.category;
}

// ---------------- 主渲染 ----------------
export function renderCard(ctx, s, imgs) {
  ctx.clearRect(0, 0, CW, CH);
  ctx.save();
  clipRound(ctx, CW, CH, RADIUS);
  ctx.fillStyle = "#e7e2d2";
  ctx.fillRect(0, 0, CW, CH);

  if (s.template === "location") {
    renderLocation(ctx, s, imgs);
    ctx.restore();
    return;
  }
  if (s.template === "flash") {
    renderFlash(ctx, s, imgs);
    ctx.restore();
    return;
  }
  renderCommon(ctx, s, imgs);
  ctx.restore();
}

function renderCommon(ctx, s, imgs) {
  const order = s.template === "order";
  const t = order ? 0 : 1;
  drawArt(ctx, s, imgs, CW, CH);
  if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);

  // 国标底色条
  if (s.barShow) {
    ctx.fillStyle = "rgb(" + rgbText(s.barRgb) + ")";
    ctx.fillRect(192, 28, 784, 154);
  }

  // 国家徽记：中心 (895,105)，符号高度/偏移
  if (s.showCountry !== false && imgs.country) {
    const sym = pctScale(s.symbolHeight, 0);
    const w = imgs.country.width * sym, h = imgs.country.height * sym;
    ctx.drawImage(imgs.country, 895 - w / 2 + num(s.countryOffsetX), 105 - h / 2 + num(s.countryOffsetY), w, h);
  }

  // 卡号 K：<10 在 (131,56)，>=10 在 (144,68)
  const cost = Math.round(num(s.cost));
  ctx.textBaseline = "top";
  if (imgs.number) {
    if (cost < 10) ctx.drawImage(imgs.number, 131, 56);
    else ctx.drawImage(imgs.number, 144, 68);
  }

  // 种类底板 + 图标（仅单位）
  const cat = categoryImage(s, imgs);
  if (t === 1) {
    plateCircle(ctx, 212, 985, 70);
    plateSquare(ctx, 500, 1032, 62, 16);
    plateShield(ctx, 783, 985, 70);
    if (s.showCategory !== false && cat) {
      const sc = clamp(num(s.categoryScale, 1), 0.2, 3);
      const cellW = 220, cellH = 179;
      const w = 120 * sc, h = (cellH * (120 / cellW)) * sc;
      ctx.drawImage(cat, cellW, 0, cellW, cellH,
        500 - w / 2 + num(s.categoryOffsetX), 1030 - h / 2 + num(s.categoryOffsetY), w, h);
    }
  }

  // 费用
  ctx.fillStyle = "#b9b8a0";
  const costY = num(s.costOffset);
  if (cost < 10) {
    ctx.font = font(160, ROBOTO);
    ctx.fillText(String(cost), 32, 45 + costY);
  } else {
    ctx.font = font(109, ROBOTO);
    ctx.fillText(String(Math.floor(cost / 10)), 28, 60 + costY);
    ctx.fillText(String(cost % 10), 79, 60 + costY);
  }

  // 行动 / 攻 / 防
  if (t === 1) {
    const act = Math.round(num(s.actionCost));
    const atk = Math.round(num(s.attack));
    const def = Math.round(num(s.defense));
    ctx.fillStyle = "#b9b8a0";
    ctx.font = font(cost < 10 ? 65 : 40, ROBOTO);
    ctx.fillText(String(act), cost < 10 ? 128 : 144, (cost < 10 ? 111 : 109) + num(s.actionOffset));
    ctx.font = font(atk < 10 ? 124 : 84, ROBOTO);
    ctx.fillText(String(atk), atk < 10 ? 223 : 208, (atk < 10 ? 986 : 1001) + num(s.statOffset));
    ctx.font = font(def < 10 ? 124 : 84, ROBOTO);
    ctx.fillText(String(def), def < 10 ? 705 : 690, (def < 10 ? 986 : 1001) + num(s.statOffset));
  }

  // 卡名
  const name = String(s.name || "");
  const nameSize = clamp(num(s.nameSize, 72), 20, 200);
  const nameFamily = (s.nameDday !== false && !CJK_RE.test(name)) ? "D-DAY" : FRANK_DEMI;
  const nameColor = order ? "#4e4e4e" : (s.nameColor === "light" ? "#afae94" : "#3b3a40");
  if (name) {
    ctx.fillStyle = nameColor;
    const w = measureMixed(ctx, name, nameSize, nameFamily);
    if (t === 1) {
      ctx.textBaseline = "middle";
      drawMixed(ctx, name, 521 - w / 2, 105, nameSize, nameFamily, num(s.nameLatinOffset));
    } else {
      ctx.textBaseline = "top";
      drawMixed(ctx, name, (CW - w) / 2, 1010, nameSize, nameFamily, num(s.nameLatinOffset));
    }
  }

  // 词条
  const kwY = t === 1 ? 1114 + num(s.keywordHeight) : 1010 + nameSize + num(s.keywordHeight);
  drawKeywords(ctx, s.keywords, kwY, 60, 0);

  // 正文
  if (s.text) {
    const first = t === 1
      ? (s.keywords && s.keywords.length ? 1177 : 1117) + num(s.textOffset)
      : 1010 + nameSize + (s.keywords && s.keywords.length ? 60 : 0) + 5 + num(s.textOffset);
    ctx.fillStyle = "#4e4e4e";
    drawText(ctx, s.text, {
      size: clamp(num(s.textSize, 62), 20, 120),
      lineH: clamp(num(s.textSize, 62), 20, 120) + 10,
      y: first, offset: 0, latinDy: num(s.textLatinOffset, 4),
    });
  }

  // 稀有度 / 角标
  if (s.rarity && imgs.rarity) ctx.drawImage(imgs.rarity, 500 - imgs.rarity.width / 2, 1348);
  const corner = setIconImage(s, imgs);
  if (corner) {
    const sc = clamp(num(s.setIconScale, 1.25), 0, 3);
    const w = corner.width * sc, h = corner.height * sc;
    ctx.drawImage(corner, 950 - w / 2 + num(s.setIconOffsetX), 1360 - h / 2 + num(s.setIconOffsetY), w, h);
  }

  drawFooter(ctx, s, "#4e4e4e");
}

function renderLocation(ctx, s, imgs) {
  drawArt(ctx, s, imgs, CW, CH);
  const shieldScale = clamp(num(s.countryScale, 1), 0.2, 3);
  if (s.showCountry !== false && imgs.locationShield) {
    const w = imgs.locationShield.width * shieldScale, h = imgs.locationShield.height * shieldScale;
    ctx.drawImage(imgs.locationShield, 500 - w / 2 + num(s.countryOffsetX), 100 + num(s.countryOffsetY), w, h);
  }
  if (imgs.locationEmblem) {
    const sym = pctScale(s.symbolHeight, 0);
    const w = imgs.locationEmblem.width * sym, h = imgs.locationEmblem.height * sym;
    ctx.drawImage(imgs.locationEmblem, 500 - w / 2 + num(s.categoryOffsetX), 202 + num(s.categoryOffsetY), w, h);
  }
  if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);

  const nameSize = clamp(num(s.nameSize, 62), 20, 200);
  if (s.englishName) {
    const size = clamp(nameSize + 30, 40, 200);
    ctx.fillStyle = "#b9b8a0";
    ctx.textBaseline = "top";
    const w = measureMixed(ctx, s.englishName, size, FRANK_DEMI);
    drawMixed(ctx, s.englishName, (CW - w) / 2, 90, size, FRANK_DEMI, 0);
  }

  const hp = String(Math.round(num(s.hqDefense, 20)));
  ctx.font = font(180, ROBOTO);
  ctx.fillStyle = "#b9b8a0";
  ctx.textBaseline = "top";
  let hx = 500 - Array.from(hp).reduce((w, ch) => w + ctx.measureText(ch).width, 0) / 2;
  for (const ch of hp) { ctx.fillText(ch, hx, 777); hx += ctx.measureText(ch).width; }

  if (s.name) {
    ctx.fillStyle = "#4e4e4e";
    const w = measureMixed(ctx, s.name, nameSize, FRANK_DEMI);
    drawMixed(ctx, s.name, (CW - w) / 2, 1056, nameSize, FRANK_DEMI, num(s.nameLatinOffset));
  }
  if (s.text) {
    ctx.fillStyle = "#4e4e4e";
    drawText(ctx, s.text, {
      size: clamp(num(s.textSize, 62), 20, 120),
      lineH: 70, y: 1056 + nameSize + 5 + num(s.textOffset), offset: 0,
      latinDy: num(s.textLatinOffset, 4),
    });
  }
  drawFooter(ctx, s, "#4e4e4e");
}

function renderFlash(ctx, s, imgs) {
  const order = s.template === "flash" && (s.flashBranch === "指令");
  drawArt(ctx, s, imgs, CW, CH);
  if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);

  if (s.showCountry !== false && imgs.country) {
    const sym = pctScale(s.symbolHeight, 0);
    const w = imgs.country.width * sym, h = imgs.country.height * sym;
    ctx.drawImage(imgs.country, 895 - w / 2 + num(s.countryOffsetX), 105 - h / 2 + num(s.countryOffsetY), w, h);
  }

  const cat = categoryImage(s, imgs);
  if (cat) {
    const sc = clamp(num(s.categoryScale, 1), 0.2, 3);
    const cellW = 220, cellH = 179;
    const w = 120 * sc, h = (cellH * (120 / cellW)) * sc;
    ctx.drawImage(cat, cellW, 0, cellW, cellH,
      500 - w / 2 + num(s.categoryOffsetX), 1030 - h / 2 + num(s.categoryOffsetY), w, h);
  }

  const cost = Math.round(num(s.cost));
  const black = s.flashText === "black";
  const color = black ? "rgb(0,0,0)" : "rgb(255,255,255)";
  ctx.fillStyle = color;
  ctx.textBaseline = "top";
  if (imgs.number) {
    if (cost < 10) ctx.drawImage(imgs.number, 131, 56);
    else ctx.drawImage(imgs.number, 144, 68);
  }
  if (cost < 10) {
    ctx.font = font(160, ROBOTO);
    ctx.fillText(String(cost), 32, 45 + num(s.costOffset));
  } else {
    ctx.font = font(109, ROBOTO);
    ctx.fillText(String(Math.floor(cost / 10)), 28, 60 + num(s.costOffset));
    ctx.fillText(String(cost % 10), 79, 60 + num(s.costOffset));
  }

  if (!order) {
    const atk = Math.round(num(s.attack));
    const def = Math.round(num(s.defense));
    ctx.font = font(cost < 10 ? 65 : 40, ROBOTO);
    ctx.fillText(String(Math.round(num(s.actionCost))), cost < 10 ? 128 : 144, (cost < 10 ? 111 : 109) + num(s.actionOffset));
    ctx.font = font(atk < 10 ? 124 : 84, ROBOTO);
    ctx.fillText(String(atk), atk < 10 ? 223 : 208, (atk < 10 ? 986 : 1001) + num(s.statOffset));
    ctx.font = font(def < 10 ? 124 : 84, ROBOTO);
    ctx.fillText(String(def), def < 10 ? 705 : 690, (def < 10 ? 986 : 1001) + num(s.statOffset));
  }

  const name = String(s.name || "");
  if (name) {
    const nameSize = clamp(num(s.nameSize, 72), 20, 200);
    const family = (s.nameDday !== false && !CJK_RE.test(name)) ? "D-DAY" : FRANK_DEMI;
    ctx.fillStyle = color;
    const w = measureMixed(ctx, name, nameSize, family);
    if (!order) {
      ctx.textBaseline = "middle";
      drawMixed(ctx, name, 521 - w / 2, 105, nameSize, family, num(s.nameLatinOffset));
    } else {
      ctx.textBaseline = "top";
      drawMixed(ctx, name, (CW - w) / 2, 1010, nameSize, family, num(s.nameLatinOffset));
    }
  }

  drawKeywords(ctx, s.keywords, order ? 1010 + num(s.nameSize, 72) + num(s.keywordHeight) : 1114 + num(s.keywordHeight), 60, 0);
  if (s.text) {
    ctx.fillStyle = color;
    const first = order
      ? 1010 + num(s.nameSize, 72) + (s.keywords && s.keywords.length ? 60 : 0) + 5 + num(s.textOffset)
      : (s.keywords && s.keywords.length ? 1177 : 1117) + num(s.textOffset);
    drawText(ctx, s.text, {
      size: clamp(num(s.textSize, 62), 20, 120), lineH: 70, y: first,
      offset: 0, latinDy: num(s.textLatinOffset, 4),
    });
  }

  if (imgs.flashRarity) {
    const x = s.rarity === "精英" ? 450 : s.rarity === "特殊" ? 462 : s.rarity === "限定" ? 450 : 437;
    ctx.drawImage(imgs.flashRarity, x, 1342);
  }
  const corner = setIconImage(s, imgs);
  if (corner) {
    const sc = clamp(num(s.setIconScale, 1.25), 0, 3);
    const w = corner.width * sc, h = corner.height * sc;
    ctx.drawImage(corner, 950 - w / 2 + num(s.setIconOffsetX), 1360 - h / 2 + num(s.setIconOffsetY), w, h);
  }
  drawFooter(ctx, s, color);
}

function drawFooter(ctx, s, color) {
  if (!s.showFooter || !s.footerText) return;
  ctx.fillStyle = color;
  ctx.textBaseline = "top";
  ctx.font = clamp(num(s.footerSize, 16), 8, 40) + "px FangZhengKaiTi";
  let x = 65 + num(s.footerOffsetX);
  const y = 1320 + num(s.footerOffsetY);
  for (const ch of String(s.footerText)) {
    ctx.fillText(ch, x, y);
    x += ctx.measureText(ch).width;
  }
}

// diy-render.js —— DIY 卡面渲染器（2026-11-30 复刻版）
// 逐层对齐原版 diykard（index-CTw2cKeY.js）的 common / location / flash 三段函数。
// 这里只画，不管状态与素材加载；调用方传 (ctx, state, imgs)。
export const CW = 1000;
export const CH = 1404;
const RADIUS = 29;

// 8 个卡面字族 + 5 个国家英文名字体（原版 CSS/FontFace 组合）
// 第三项是「开源替代」：公开仓库不含商业字体（方正楷体），缺失时自动改载 OFL 字体，
// 本地有原字体则行为完全不变。见 fonts/OFL-NotoSerifSC.txt。
export const FONT_FILES = [
  ["Roboto-Black", "fonts/Roboto-Black.ttf"],
  ["Frank-Gothic-Demi-Cond", "fonts/FRADMCN.ttf"],
  ["Frank-Gothic-Medium-Cond", "fonts/FRAMDCN.ttf"],
  ["Franklin-Gothic-Demi", "fonts/Franklin-Gothic-Demi.ttf"],
  ["SiYuanHeiTiBold", "fonts/SourceHanSansCN-Bold.otf"],
  ["SiYuanHeiTiNormal", "fonts/SiYuanHeiTi-Normal.otf"],
  ["FangZhengKaiTi", "fonts/locationEngNameFonts/FangZhengKaiTiJianTi-1.ttf",
    "fonts/locationEngNameFonts/NotoSerifSC-Regular.ttf"],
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
  const loadFace = (name, file) => {
    const face = new FontFace(name, "url(\"" + assetUrl(file) + "\")");
    document.fonts.add(face);
    return face.load();
  };
  const jobs = FONT_FILES.map(([name, file, fallback]) => {
    try {
      // 先试原字体；失败（公开仓库里没有这个商业字体）再试开源替代
      return loadFace(name, file)
        .catch(() => (fallback ? loadFace(name, fallback) : Promise.reject(new Error("missing"))))
        .catch(() => null);
    } catch (e) {
      return Promise.resolve(null);
    }
  });
  fontsPromise = Promise.all(jobs).then(() => document.fonts.ready).catch(() => null);
  return fontsPromise;
}

// 原版卡名分流：只认 ASCII 字母/数字/半角符号；中文走思源黑体
const ASCII_LATIN = /[a-zA-Z\d!@#$%^&*()_+\-=\[\]{};':"\\|,.<>\/?]/;
// 正文/词条分流：ASCII 符号走 Frank 侧；中文标点不在此列——Frank 字体没有
// 中文标点字形（。会落到浏览器系统兜底，反而更不像原版），中文标点走思源 Normal
const TEXT_LATIN = /[a-zA-Z\d!@#$%^&*()_+\-=\[\]{};':"\\|,.<>\/?]/;
const CJK_RE = /[\u4e00-\u9fff]/;
// 原版正文关键词表：命中串用 SiYuanHeiTiBold，非 # 分支也要加粗
const KEYWORDS = ["部署：", "闪击", "烟幕", "守护", "山地", "伏击", "老兵", "动员", "情报", "重甲",
  "流亡", "收缴", "奋战", "冲击", "隐蔽", "钳击", "亡计", "揭示", "压制", "撤退", "抑制",
  "抉择", "转换", "抽取", "溃军", "生产"];
function keywordLen(text, i) {
  for (const k of KEYWORDS) if (text.startsWith(k, i)) return k.length;
  return 0;
}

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
function drawMixed(ctx, text, x, y, size, latinFamily, latinDy, baseline) {
  let cx = x;
  ctx.textBaseline = baseline || "middle";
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
function markupStyles(text, custom) {
  const chars = [];
  const s = String(text || "");
  let bold = false;
  for (let i = 0; i < s.length;) {
    const ch = s[i];
    if (ch === "#" && custom) { bold = !bold; i++; continue; }
    if (bold) { chars.push({ ch, style: 1 }); i++; continue; }
    const n = keywordLen(s, i);
    if (n) {
      for (let j = 0; j < n; j++) chars.push({ ch: s[i + j], style: 1 });
      i += n;
      continue;
    }
    chars.push({ ch, style: TEXT_LATIN.test(ch) ? 2 : 3 });
    i++;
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
function wrapMarkup(ctx, text, size, max = 856, custom = false) {
  const lines = [];
  for (const para of String(text || "").split("\n")) {
    const chars = markupStyles(para, custom);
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
  const lines = wrapMarkup(ctx, text, size, 856, !!opts.custom);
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
  if (imgs.placeholder) {
    const sc = Math.max(w / imgs.art.width, h / imgs.art.height);
    const aw = imgs.art.width * sc, ah = imgs.art.height * sc;
    ctx.drawImage(imgs.art, w / 2 - aw / 2 + num(s.offsetX), h / 2 - ah / 2 + num(s.offsetY), aw, ah);
  } else {
    const asc = clamp(num(s.artScale, 1), 0.2, 3);
    const ahs = clamp(num(s.artHeight, 1), 0.2, 3);
    const aw = imgs.art.width * asc, ah = imgs.art.height * ahs * asc;
    // 原版三处都是中心 (500,600)，不是画布几何中心 702
    ctx.drawImage(imgs.art, 500 - aw / 2 + num(s.offsetX), 600 - ah / 2 + num(s.offsetY), aw, ah);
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
  ctx.fillStyle = "#fff";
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

  // 顶部国标条：单位原尺寸 (192,25)，指令 (844,49)；关闭时退回徽记 (895,105)
  if (s.showCountry !== false && imgs.barCountry) {
    if (t === 1) ctx.drawImage(imgs.barCountry, 192, 25);
    else ctx.drawImage(imgs.barCountry, 844, 49);
  } else if (imgs.country) {
    const sym = pctScale(s.symbolHeight, 0) * clamp(num(s.countryScale, 1), 0.2, 3);
    const w = imgs.country.width * sym, h = imgs.country.height * sym;
    ctx.drawImage(imgs.country, 895 - w / 2 + num(s.countryOffsetX), 105 - h / 2 + num(s.countryOffsetY), w, h);
  }
  // 国标底色条盖在横幅上（原版顺序：先横幅再 fillRect）
  if (s.barShow && t === 1) {
    ctx.fillStyle = "rgb(" + rgbText(s.barRgb) + ")";
    ctx.fillRect(192, 28, 784, 154);
  }

  // 卡号 K：<10 在 (131,56)，>=10 在 (144,68)
  const hasCost = s.cost !== "" && s.cost != null;
  const cost = hasCost ? Math.round(num(s.cost)) : 0;
  ctx.textBaseline = "top";
  if (s.showNumber !== false && imgs.number) {
    if (cost < 10) ctx.drawImage(imgs.number, 131, 56);
    else ctx.drawImage(imgs.number, 144, 68);
  }

  // 底部合成图：单位整张 660×179 @ (163,937)，指令取中格 90×90 @ (455,909)
  const base = imgs.baseCategory || imgs.category;
  const cat = categoryImage(s, imgs);
  if (t === 1) {
    if (s.showCategory !== false && base) {
      ctx.drawImage(base, 163, 937);
      if (imgs.typeCustom && cat) {
        const sc = clamp(num(s.categoryScale, 1), 0.2, 3);
        const w = 120 * sc, h = 120 * sc;
        ctx.drawImage(cat, 500 - w / 2 + num(s.categoryOffsetX), 1030 - h / 2 + num(s.categoryOffsetY), w, h);
      }
    } else if (s.showCategory === false) {
      // 关掉“种类”只藏图标，底板仍要在，避免攻/防数字悬空
      plateCircle(ctx, 259, 1026, 70);
      plateSquare(ctx, 500, 1032, 70, 16);
      plateShield(ctx, 740, 1026, 70);
    }
  } else if (s.showCategory !== false && base) {
    ctx.drawImage(base, 455, 909);
  }

  // 费用 / 行动 / 攻 / 防：固定米色，不受卡名色影响
  ctx.fillStyle = "#b9b8a0";
  const costY = num(s.costOffset);
  if (!hasCost) {
    // 空白卡不画 0
  } else if (cost < 10) {
    ctx.font = font(160, ROBOTO);
    ctx.fillText(String(cost), 32, 45 + costY);
  } else {
    ctx.font = font(109, ROBOTO);
    ctx.fillText(String(Math.floor(cost / 10)), 28, 60 + costY);
    ctx.fillText(String(cost % 10), 79, 60 + costY);
  }

  // 行动 / 攻 / 防
  if (t === 1 && s.attack !== "" && s.attack != null) {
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
      drawMixed(ctx, name, (CW - w) / 2, 1010, nameSize, nameFamily, num(s.nameLatinOffset), "top");
    }
  }

  // 词条
  const kwY = t === 1 ? 1114 + num(s.keywordHeight) : 1010 + nameSize + num(s.keywordHeight);
  ctx.fillStyle = "#4e4e4e";
  drawKeywords(ctx, s.keywords, kwY, 60, 0);

  // 正文
  if (s.text) {
    const first = (t === 1
      ? (s.keywords && s.keywords.length ? 1177 : 1117)
      : 1010 + nameSize + (s.keywords && s.keywords.length ? 60 : 0) + 5) + 1 + num(s.textOffset) + num(s.overallHeight);
    ctx.fillStyle = "#4e4e4e";
    drawText(ctx, s.text, {
      size: clamp(num(s.textSize, 62), 20, 120),
      lineH: clamp(num(s.textSize, 62), 20, 120) + 10,
      y: first, offset: 0, latinDy: num(s.textLatinOffset, 4) + num(s.symbolHeight), custom: !!s.textCustom,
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
  const nameSize = clamp(num(s.nameSize, 62), 20, 200);
  // 英文名在遮罩/徽记/框之前，字号 120+偏移，y=58
  if (s.englishName) {
    const size = clamp(nameSize + 120, 40, 300);
    const nationFont = { "01德国": "Ger", "02英国": "Eng", "03日本": "Jap", "04苏联": "Sov", "05美国": "Usa" }[s.nation] || "FangZhengKaiTi";
    ctx.fillStyle = "#dbd5c8";
    ctx.textBaseline = "top";
    const w = measureMixed(ctx, s.englishName, size, nationFont);
    drawMixed(ctx, s.englishName, (CW - w) / 2, 58, size, nationFont, 0, "top");
  }
  const shieldScale = clamp(num(s.countryScale, 1), 0.2, 3);
  if (s.showCountry !== false && imgs.locationShield) {
    const w = imgs.locationShield.width * shieldScale, h = imgs.locationShield.height * shieldScale;
    ctx.drawImage(imgs.locationShield, 500 - w / 2 + num(s.countryOffsetX), 100 + num(s.countryOffsetY), w, h);
  }
  if (imgs.locationEmblem) {
    const sym = pctScale(s.symbolHeight, 0) * clamp(num(s.countryScale, 1), 0.2, 3);
    const w = imgs.locationEmblem.width * sym, h = imgs.locationEmblem.height * sym;
    ctx.drawImage(imgs.locationEmblem, 500 - w / 2 + num(s.categoryOffsetX), 202 + num(s.categoryOffsetY), w, h);
  }
  if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);

  const hp = String(Math.round(num(s.hqDefense, 20)));
  ctx.font = font(180, ROBOTO);
  ctx.fillStyle = "#b9b8a0";
  ctx.textBaseline = "top";
  let hx = 500 - Array.from(hp).reduce((w, ch) => w + ctx.measureText(ch).width, 0) / 2;
  for (const ch of hp) { ctx.fillText(ch, hx, 777); hx += ctx.measureText(ch).width; }

  if (s.name) {
    ctx.fillStyle = "#4e4e4e";
    const w = measureMixed(ctx, s.name, nameSize, FRANK_DEMI);
    drawMixed(ctx, s.name, (CW - w) / 2, 1056, nameSize, FRANK_DEMI, num(s.nameLatinOffset), "top");
  }
  if (s.text) {
    ctx.fillStyle = "#4e4e4e";
    drawText(ctx, s.text, {
      size: clamp(num(s.textSize, 62), 20, 120),
      lineH: 70, y: 1056 + nameSize + 5 + num(s.textOffset) + num(s.overallHeight), offset: 0,
      latinDy: 0, custom: !!s.textCustom,
    });
  }
  drawFooter(ctx, s, "#4e4e4e");
}

function renderFlash(ctx, s, imgs) {
  const order = s.type === "指令" || s.type === "反制";
  drawArt(ctx, s, imgs, CW, CH);
  if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);

  const fc = imgs.flashCountry || imgs.country;
  if (s.showCountry !== false && fc) {
    const sym = pctScale(s.symbolHeight, 0);
    const w = fc.width * sym, h = fc.height * sym;
    ctx.drawImage(fc, 900 - w / 2, 105 - h / 2, w, h);
  }

  const base = imgs.baseCategory || imgs.category;
  const cat = categoryImage(s, imgs);
  if (!order) {
    if (s.showCategory !== false && base) {
      ctx.drawImage(base, 163, 937);
      if (imgs.typeCustom && cat) {
        const sc = clamp(num(s.categoryScale, 1), 0.2, 3);
        const w = 120 * sc, h = 120 * sc;
        ctx.drawImage(cat, 500 - w / 2 + num(s.categoryOffsetX), 1030 - h / 2 + num(s.categoryOffsetY), w, h);
      }
    } else if (s.showCategory === false) {
      plateCircle(ctx, 259, 1026, 70);
      plateSquare(ctx, 500, 1032, 70, 16);
      plateShield(ctx, 740, 1026, 70);
    }
  } else if (s.showCategory !== false && base) {
    ctx.drawImage(base, 455, 909);
  }

  const cost = Math.round(num(s.cost));
  const black = s.flashText === "black";
  const color = black ? "rgb(0,0,0)" : "rgb(255,255,255)";
  // 闪卡的费用/行动/攻/防也固定白色，闪卡字色只影响名称/正文
  ctx.fillStyle = "rgb(255,255,255)";
  ctx.textBaseline = "top";
  if (s.showNumber !== false && imgs.number) {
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
    ctx.font = font(cost < 10 ? 65 : 40, ROBOTO);
    ctx.fillText(String(Math.round(num(s.actionCost))), cost < 10 ? 128 : 144, (cost < 10 ? 111 : 109) + num(s.actionOffset));
    if (s.attack !== "" && s.attack != null) {
      const atk = Math.round(num(s.attack));
      const def = Math.round(num(s.defense));
      ctx.font = font(atk < 10 ? 124 : 84, ROBOTO);
      ctx.fillText(String(atk), atk < 10 ? 223 : 208, (atk < 10 ? 986 : 1001) + num(s.statOffset));
      ctx.font = font(def < 10 ? 124 : 84, ROBOTO);
      ctx.fillText(String(def), def < 10 ? 705 : 690, (def < 10 ? 986 : 1001) + num(s.statOffset));
    }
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
      drawMixed(ctx, name, (CW - w) / 2, 1010, nameSize, family, num(s.nameLatinOffset), "top");
    }
  }

  drawKeywords(ctx, s.keywords, order ? 1010 + num(s.nameSize, 72) + num(s.keywordHeight) : 1114 + num(s.keywordHeight), 60, 0);
  if (s.text) {
    ctx.fillStyle = color;
    const first = (order
      ? 1010 + num(s.nameSize, 72) + (s.keywords && s.keywords.length ? 60 : 0) + 5
      : (s.keywords && s.keywords.length ? 1177 : 1117)) + num(s.textOffset) + num(s.overallHeight);
    drawText(ctx, s.text, {
      size: clamp(num(s.textSize, 62), 20, 120), lineH: 70, y: first,
      offset: 0, latinDy: 0, custom: !!s.textCustom,
    });
  }

  if (imgs.flashBottom) ctx.drawImage(imgs.flashBottom, 0, 0);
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

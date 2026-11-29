// diy-render.js —— DIY 卡面渲染器
// 逐层复刻原版 diykard（Android WebView 产物）的绘制常量：
// 依据 D:\桌面\破解实验室\docs\diykard-apk-analysis.md §6 与反编译片段
// （index-CTw2cKeY.js 中 drawImage/fillText/fillRect 的实参）。
// 这里只画，不管状态与素材加载；调用方传 (ctx, state, imgs)。

export const CW = 1000;
export const CH = 1404;
const RADIUS = 29;              // 反编译：const St=29，四角 quadraticCurveTo

// 字体表：名字必须与原版 canvas 里的字体族名一致，否则分流逻辑无从对齐
export const FONT_FILES = [
  ["Roboto-Black", "fonts/Roboto-Black.ttf"],
  ["Frank-Gothic-Demi-Cond", "fonts/FRADMCN.ttf"],
  ["Frank-Gothic-Medium-Cond", "fonts/FRAMDCN.ttf"],
  ["Franklin-Gothic-Demi", "fonts/Franklin-Gothic-Demi.ttf"],
  ["SiYuanHeiTiBold", "fonts/SourceHanSansCN-Bold.otf"],
  ["SiYuanHeiTiNormal", "fonts/SiYuanHeiTi-Normal.otf"],
  ["FangZhengKaiTi", "fonts/locationEngNameFonts/FangZhengKaiTiJianTi-1.ttf"],
  ["D-DAY", "fonts/D-DAY.ttf"],
];

let fontsPromise = null;

// 首次调用时把 8 个字体注册进 document.fonts，并等 fonts.ready
export function ensureFonts(assetUrl) {
  if (fontsPromise) return fontsPromise;
  const jobs = FONT_FILES.map(([name, file]) => {
    try {
      const face = new FontFace(name, "url(\"" + assetUrl(file) + "\")");
      document.fonts.add(face);
      return face.load().catch(() => null);
    } catch (e) {
      return Promise.resolve(null);   // 字体坏掉不阻断出图，退回系统字体
    }
  });
  fontsPromise = Promise.all(jobs).then(() => document.fonts.ready).catch(() => null);
  return fontsPromise;
}

// 原版分流正则：拉丁字符/半角符号/中文标点走 Frank，其余走思源黑体。
// 注意：测量、折行、绘制必须用同一个判定，否则含标点的正文居中会偏。
const LATIN = /[a-zA-Z\d!@#$%^&*()_+\-=\[\]{};':"\\|,.<>\/?。，、；：？！“”‘’（）【】《》…～·]/;
const CJK_RE = /[\u4e00-\u9fff]/;

const CJK_BOLD = "SiYuanHeiTiBold";
const CJK_NORMAL = "SiYuanHeiTiNormal";
const FRANK_DEMI = "Frank-Gothic-Demi-Cond";
const FRANK_MED = "Frank-Gothic-Medium-Cond";
const ROBOTO = "Roboto-Black";

function font(size, family) {
  return size + "px " + family;
}

// 原版：先画圆角矩形再 clip，半径 29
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

// 逐字混排：latinDy 是原版给拉丁字符的基线补偿（S.value，中英混排不歪的关键）
function drawMixed(ctx, text, x, y, cjkSize, latinFamily, latinDy) {
  let cx = x;
  for (const ch of String(text)) {
    const latin = LATIN.test(ch);
    ctx.font = latin ? font(cjkSize, latinFamily) : font(cjkSize, CJK_BOLD);
    ctx.fillText(ch, cx, latin ? y + (latinDy || 0) : y);
    cx += ctx.measureText(ch).width;
  }
  return cx - x;
}

function measureMixed(ctx, text, cjkSize, latinFamily) {
  let w = 0;
  for (const ch of String(text)) {
    const latin = LATIN.test(ch);
    ctx.font = latin ? font(cjkSize, latinFamily) : font(cjkSize, CJK_BOLD);
    w += ctx.measureText(ch).width;
  }
  return w;
}

// 按宽度自动缩字号（卡名过长时用），下限 28px
function fitSize(ctx, text, maxWidth, start, latinFamily) {
  let size = start;
  while (size > 28 && measureMixed(ctx, text, size, latinFamily) > maxWidth) size -= 2;
  return size;
}

// 正文折行：满 856 换行（反编译常量），中文按字断、拉丁按词聚合由调用方预处理
// 折行：逐字宽度累加（不再对整串重复 measure，避免长文 O(n²)）
function wrapLines(ctx, text, size, max) {
  const limit = max || 856;
  const lines = [];
  for (const para of String(text || "").split("\n")) {
    let cur = "", curW = 0;
    for (const ch of para) {
      ctx.font = LATIN.test(ch) ? font(size, FRANK_MED) : font(size, CJK_NORMAL);
      const w = ctx.measureText(ch).width;
      if (curW + w > limit && cur) { lines.push(cur); cur = ch; curW = w; } else { cur += ch; curW += w; }
    }
    lines.push(cur);
  }
  return lines;
}

function drawTextLines(ctx, lines, size, firstY, centerX, latinDy) {
  const lineH = size + 10;
  lines.forEach((line, i) => {
    const w = measureMixed(ctx, line, size, FRANK_MED);
    let x = (centerX - w) / 2;
    let y = firstY + i * lineH;
    ctx.textBaseline = "top";
    for (const ch of line) {
      const latin = LATIN.test(ch);
      ctx.font = latin ? font(size, FRANK_MED) : font(size, CJK_NORMAL);
      ctx.fillText(ch, x, latin ? y + 4 + (latinDy || 0) : y);
      x += ctx.measureText(ch).width;
    }
  });
}

// 词条行：60px，逐段混排，居中
function drawKeywords(ctx, list, y, centerX) {
  if (!list || !list.length) return;
  const text = list.join(", ");
  const size = 60;
  const parts = text.split(/(\d+|,)/);
  let total = 0;
  for (const part of parts) {
    ctx.font = /\d|,/.test(part) ? font(size, FRANK_DEMI) : font(size, CJK_BOLD);
    total += ctx.measureText(part).width;
  }
  let x = (centerX - total) / 2;
  ctx.fillStyle = "#4e4e4e";
  ctx.textBaseline = "top";
  for (const part of parts) {
    if (!part) continue;
    const num = /\d|,/.test(part);
    ctx.font = num ? font(size, FRANK_DEMI) : font(size, CJK_BOLD);
    ctx.fillText(part, num ? x + 2 : x, y + (num ? 5 : 0));
    x += ctx.measureText(part).width;
  }
}

// 攻/防/兵种底板：真实卡面是「深色底 + 米色描边」的圆 / 盾 / 方框
function plateCircle(ctx, cx, cy, r) {
  ctx.beginPath();
  ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.fillStyle = "rgb(46, 51, 47)";
  ctx.fill();
  ctx.lineWidth = 7;
  ctx.strokeStyle = "#d9d5c8";
  ctx.stroke();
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
  ctx.fillStyle = "rgb(46, 51, 47)";
  ctx.fill();
  ctx.lineWidth = 7;
  ctx.strokeStyle = "#d9d5c8";
  ctx.stroke();
}

function plateSquare(ctx, cx, cy, size, radius) {
  const x = cx - size, y = cy - size, w = size * 2, h = size * 2, r2 = radius || 16;
  ctx.beginPath();
  ctx.moveTo(x + r2, y);
  ctx.lineTo(x + w - r2, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r2);
  ctx.lineTo(x + w, y + h - r2);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r2, y + h);
  ctx.lineTo(x + r2, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r2);
  ctx.lineTo(x, y + r2);
  ctx.quadraticCurveTo(x, y, x + r2, y);
  ctx.closePath();
  ctx.fillStyle = "rgb(46, 51, 47)";
  ctx.fill();
  ctx.lineWidth = 7;
  ctx.strokeStyle = "#d9d5c8";
  ctx.stroke();
}

// ---------------- 主渲染 ----------------
// state: {template,type,nation,cost,actionCost,attack,defense,hqDefense,rarity,name,englishName,text,keywords,showNumber,setColor,flashColor,flashBranch,offsetX,offsetY,symbolHeight,overallHeight}
// imgs: {art,frame,setIcon,country,category,rarity,number,numberHi,locationEmblem,locationShield,flashBottom,flashRarity}
export function renderCard(ctx, s, imgs) {
  const t = s.template === "order" ? 0 : 1;   // 1=单位/闪卡（卡名在上），0=指令（卡名在下）
  ctx.clearRect(0, 0, CW, CH);
  ctx.save();
  clipRound(ctx, CW, CH, RADIUS);
  // 先铺底色：插画小于画布/未上传时不能留透明洞（导出 PNG 与预览要一致）
  ctx.fillStyle = "#e7e2d2";
  ctx.fillRect(0, 0, CW, CH);

  const oh = Math.max(0.8, Math.min(1.15, Number(s.overallHeight) || 1));
  const asc = Math.max(0.2, Math.min(3, Number(s.artScale) || 1));   // 插画自由缩放

  if (s.template === "location") {
    // ---- 总部：基地边框 + 徽记(y=202) + 血盾(y=100) + 180px 血量(y=777) + 名称(y=1056) ----
    if (imgs.art) {
      if (imgs.placeholder) {
        const sc = Math.max(CW / imgs.art.width, CH / imgs.art.height);
        const w = imgs.art.width * sc, h = imgs.art.height * sc;
        ctx.drawImage(imgs.art, 500 - w / 2, 600 - h / 2, w, h);
      } else {
        const w = imgs.art.width * asc, h = imgs.art.height * asc;
        ctx.drawImage(imgs.art, 500 - w / 2 + (s.offsetX || 0), 600 - h / 2 + (s.offsetY || 0), w, h);
      }
    }
    if (imgs.locationShield) ctx.drawImage(imgs.locationShield, 500 - imgs.locationShield.width / 2, 100);
    if (imgs.locationEmblem) ctx.drawImage(imgs.locationEmblem, 500 - imgs.locationEmblem.width / 2, 202);
    if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);
    if (s.englishName) {
      ctx.fillStyle = "#b9b8a0";
      ctx.textBaseline = "top";
      const size = 92;
      const w = measureMixed(ctx, s.englishName, size, FRANK_DEMI);
      drawMixed(ctx, s.englishName, (CW - w) / 2, 90, size, FRANK_DEMI, 0);
    }
    const hp = String(Math.round(Number(s.hqDefense) || 0));
    ctx.font = font(180, ROBOTO);
    ctx.fillStyle = "#b9b8a0";
    ctx.textBaseline = "top";
    let hx = 500;
    for (const ch of hp) hx -= ctx.measureText(ch).width / 2;
    for (const ch of hp) { ctx.fillText(ch, hx, 777); hx += ctx.measureText(ch).width; }
    if (s.name) {
      ctx.fillStyle = "#4e4e4e";
      const w = measureMixed(ctx, s.name, 62, FRANK_DEMI);
      drawMixed(ctx, s.name, (CW - w) / 2, 1056, 62, FRANK_DEMI, 6);
    }
    if (s.text) {
      ctx.fillStyle = "#4e4e4e";
      drawTextLines(ctx, wrapLines(ctx, s.text, 62), 62, 1150, CW, 4);
    }
    ctx.restore();
    return;
  }

  // ---- 单位 / 指令 / 闪卡 ----
  if (imgs.art) {
    if (imgs.placeholder) {
      // 占位图按 cover 铺满，避免成品里出现透明窗
      const sc = Math.max(CW / imgs.art.width, (CH * oh) / imgs.art.height);
      const w = imgs.art.width * sc, h = imgs.art.height * sc;
      ctx.drawImage(imgs.art, 500 - w / 2 + (s.offsetX || 0), 600 - h / 2 + (s.offsetY || 0), w, h);
    } else {
      const aw = imgs.art.width * asc, ah = imgs.art.height * oh * asc;
      ctx.drawImage(imgs.art, 500 - aw / 2 + (s.offsetX || 0), 600 - ah / 2 + (s.offsetY || 0), aw, ah);
    }
  }
  if (imgs.frame) ctx.drawImage(imgs.frame, 0, 0, CW, CH);

  // 扩展包角标：单位 (192,25)，指令 (844,49)
  if (imgs.setIcon) {
    // 真实卡面：扩展包/版本角标在右下角（反编译里的水印位 (950,1360)）
    const w = imgs.setIcon.width * 1.25, h = imgs.setIcon.height * 1.25;
    ctx.drawImage(imgs.setIcon, 950 - w / 2, 1360 - h / 2, w, h);
  }
  // 角标底色条（原版 Re 开关；本程序固定不画颜色条）

  // 国家徽记：中心 (895,105)，整体高度系数放大
  if (imgs.country) {
    // 国家徽记固定尺寸：符号高度只作用于兵种符号，不再缩放徽记
    ctx.drawImage(imgs.country, 895 - imgs.country.width / 2, 105 - imgs.country.height / 2);
  }

  // 卡号 K 贴图：真实卡面此处没有，已删除（2026-11-30 按实卡反馈）

  // 兵种图标：底板 rgb(46,51,47) (440,972,120,120)，图标中心 (500,1030)
  // 注意：category/*.png 是 660×179 的三格精灵图（220×179/格），必须裁中间格，
  // 否则整张精灵图会被当成图标，符号高度一拉就盖住攻防与徽记。
  if (t === 1 && s.template !== "flash") {
    // 单位/指令边框不自带这三块，按实卡补：左下圆、中间方、右下盾
    plateCircle(ctx, 212, 985, 70);
    plateSquare(ctx, 500, 1032, 62, 16);
    plateShield(ctx, 783, 985, 70);
  }

  if (t === 1 && imgs.category) {
    const sc = Math.max(0.2, Number(s.symbolHeight) || 1);
    const cellW = 220, cellH = 179;
    const w = 120 * sc, h = (cellH * (120 / cellW)) * sc;
    ctx.drawImage(imgs.category, cellW, 0, cellW, cellH, 500 - w / 2, 1030 - h / 2, w, h);
  }

  // 费用：<10 160px@(32,45)；≥10 109px 十位(28,60)/个位(79,60)，均为 top 基线
  const cost = Math.round(Number(s.cost) || 0);
  ctx.fillStyle = "#b9b8a0";
  ctx.textBaseline = "top";
  if (cost < 10) {
    ctx.font = font(160, ROBOTO);
    ctx.fillText(String(cost), 32, 45);
  } else {
    ctx.font = font(109, ROBOTO);
    ctx.fillText(String(Math.floor(cost / 10)), 28, 60);
    ctx.fillText(String(cost % 10), 79, 60);
  }
  // 费用框里的 "K" 贴图（原版紧跟费用绘制）
  if (imgs.numberHi) ctx.drawImage(imgs.numberHi, 131, 56);

  // 三个数字（仅单位/闪卡）。原版实参：
  //   行动费：费用框内 (128,111) 65px / (144,109) 40px，位置随费用位数变化
  //   攻：左下 (223,986) 124px / (208,1001) 84px
  //   防：右下 (705,986) 124px / (690,1001) 84px
  if (t === 1) {
    const atk = Math.round(Number(s.attack) || 0);
    const def = Math.round(Number(s.defense) || 0);
    const act = Math.round(Number(s.actionCost) || 0);
    ctx.fillStyle = "#b9b8a0";
    ctx.textBaseline = "top";
    if (act > 0) {
      ctx.font = font(cost < 10 ? 65 : 40, ROBOTO);
      ctx.fillText(String(act), cost < 10 ? 128 : 144, cost < 10 ? 111 : 109);
    }
    ctx.font = font(atk < 10 ? 124 : 84, ROBOTO);
    ctx.fillText(String(atk), atk < 10 ? 223 : 208, atk < 10 ? 986 : 1001);
    ctx.font = font(def < 10 ? 124 : 84, ROBOTO);
    ctx.fillText(String(def), def < 10 ? 705 : 690, def < 10 ? 986 : 1001);
  }

  // 卡名：单位居中 x=521 / y=105（middle）；指令居中 / y=1010（top）
  const nameSize = t === 1 ? fitSize(ctx, s.name || "", 780, 72, FRANK_DEMI) : fitSize(ctx, s.name || "", 780, 62, FRANK_DEMI);
  if (s.name) {
    ctx.fillStyle = t === 1 ? "#3b3a40" : "#4e4e4e";
    const nameFamily = CJK_RE.test(s.name) ? FRANK_DEMI : "D-DAY";
    const w = measureMixed(ctx, s.name, nameSize, nameFamily);
    if (t === 1) {
      ctx.textBaseline = "middle";
      drawMixed(ctx, s.name, 521 - w / 2, 105, nameSize, nameFamily, nameSize * 0.12);
    } else {
      ctx.textBaseline = "top";
      drawMixed(ctx, s.name, (CW - w) / 2, 1010, nameSize, nameFamily, nameSize * 0.12);
    }
  }

  // 词条：单位 y=1114，指令 y=1010+名称字号
  drawKeywords(ctx, s.keywords, t === 1 ? 1114 : 1010 + nameSize, CW);

  // 正文：单位有词条时 1177，否则 1117；指令 1010+名称字号(+60)
  if (s.text) {
    const size = 62;
    const first = t === 1
      ? (s.keywords && s.keywords.length ? 1177 : 1117)
      : 1010 + nameSize + (s.keywords && s.keywords.length ? 60 : 0) + 5;
    ctx.fillStyle = "#4e4e4e";
    // 只画到卡框内：最多 6 行，超出用省略号收尾（原版没有软换行兜底）
    const all = wrapLines(ctx, s.text, size);
    const lines = all.slice(0, 6);
    if (all.length > 6) lines[5] = lines[5].slice(0, Math.max(0, lines[5].length - 1)) + "…";
    drawTextLines(ctx, lines, size, first, CW, 4);
  }

  // 闪卡：底部国家条 + 黑色系稀有度
  if (s.template === "flash") {
    if (imgs.flashBottom) ctx.drawImage(imgs.flashBottom, 0, 1244, 785, 160);
    if (imgs.flashRarity) ctx.drawImage(imgs.flashRarity, 500 - imgs.flashRarity.width / 2, 1348);
  } else if (imgs.rarity) {
    ctx.drawImage(imgs.rarity, 500 - imgs.rarity.width / 2, 1348);
  }

  ctx.restore();
}

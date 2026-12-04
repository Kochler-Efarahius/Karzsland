// charts.js —— 自写 SVG 图表（P6）
const PALETTE = ["#B08D57", "#4F7CAC", "#A45A52", "#6B8E5A", "#7B5EA7", "#C07C3E"];

function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
}

function fmt(v, digits = 2) {
  if (v == null || Number.isNaN(Number(v))) return "—";
  return Number(v).toFixed(digits).replace(/\.?0+$/, "");
}

function niceMax(values, fallback = 1) {
  let max = 0;
  for (const v of values) if (Number.isFinite(Number(v))) max = Math.max(max, Number(v));
  if (max <= 0) return fallback;
  if (max <= 1) return 1;
  const pow = Math.pow(10, Math.floor(Math.log10(max)));
  const n = Math.ceil(max / pow * 2) / 2;
  return n * pow;
}

export function lineChart(opts) {
  const width = opts.width || 420;
  const height = opts.height || 190;
  const pad = { l: 38, r: 12, t: 16, b: 30 };
  const series = opts.series || [];
  const all = series.flatMap((s) => s.values || []);
  const xMax = Math.max(1, opts.xMax || 1, ...all.map((p) => p.x));
  const yMax = opts.yMax == null ? niceMax(all.map((p) => p.y), 1) : opts.yMax;
  const iw = width - pad.l - pad.r;
  const ih = height - pad.t - pad.b;
  const sx = (x) => pad.l + (Number(x) / xMax) * iw;
  const sy = (y) => pad.t + ih - (Number(y) / yMax) * ih;
  let out = '<svg class="chart-svg" viewBox="0 0 ' + width + " " + height + '" role="img" aria-label="' + esc(opts.aria || opts.title || "图表") + '">';
  out += '<rect x="0" y="0" width="' + width + '" height="' + height + '" fill="transparent"/>';
  for (let i = 0; i <= 4; i++) {
    const y = pad.t + (ih * i) / 4;
    const v = yMax * (1 - i / 4);
    out += '<line x1="' + pad.l + '" y1="' + y.toFixed(1) + '" x2="' + (width - pad.r) + '" y2="' + y.toFixed(1) + '" class="chart-grid"/>';
    out += '<text x="' + (pad.l - 6) + '" y="' + (y + 3).toFixed(1) + '" class="chart-tick" text-anchor="end">' + (yMax <= 1 ? (v * 100).toFixed(0) + "%" : fmt(v, 1)) + "</text>";
  }
  const step = Math.max(1, Math.ceil(xMax / 6));
  for (let x = 0; x <= xMax; x += step) {
    out += '<line x1="' + sx(x).toFixed(1) + '" y1="' + pad.t + '" x2="' + sx(x).toFixed(1) + '" y2="' + (pad.t + ih) + '" class="chart-grid"/>';
    out += '<text x="' + sx(x).toFixed(1) + '" y="' + (height - 9) + '" class="chart-tick" text-anchor="middle">' + x + "</text>";
  }
  if (opts.tStar && opts.tStar >= 1 && opts.tStar <= xMax) {
    const tx = sx(opts.tStar);
    out += '<line x1="' + tx.toFixed(1) + '" y1="' + pad.t + '" x2="' + tx.toFixed(1) + '" y2="' + (pad.t + ih) + '" class="chart-tstar"/>';
    // 交点读数标签：画在第一条系列与竖线交点旁；无值时退回图顶
    let labelY = null;
    if (opts.tStarValue != null) labelY = sy(Number(opts.tStarValue));
    if (labelY == null && opts.series && opts.series[0] && (opts.series[0].values || []).length) {
      const p0 = opts.series[0].values.find((q) => Number(q.x) === Number(opts.tStar));
      if (p0) labelY = sy(p0.y);
    }
    const label = "t*=" + opts.tStar + (opts.tStarLabel ? " · " + opts.tStarLabel : "");
    if (labelY != null) {
      out += '<text x="' + (tx + 6).toFixed(1) + '" y="' + (labelY - 8).toFixed(1) + '" class="chart-tstar-label">' + esc(label) + "</text>";
    } else {
      out += '<text x="' + (tx + 4).toFixed(1) + '" y="' + (pad.t + 10) + '" class="chart-tstar-label">' + esc(label) + "</text>";
    }
  }
  series.forEach((ser, idx) => {
    const color = ser.color || PALETTE[idx % PALETTE.length];
    if (!(ser.values || []).length) return;
    const pts = ser.values.map((p) => sx(p.x).toFixed(1) + "," + sy(p.y).toFixed(1)).join(" ");
    out += '<polyline points="' + pts + '" fill="none" stroke="' + color + '" stroke-width="2"' + (ser.dash ? ' stroke-dasharray="5 4"' : "") + ' stroke-linejoin="round" stroke-linecap="round"/>';
    if (ser.dots !== false && (ser.values.length <= 14)) {
      for (const p of ser.values) out += '<circle cx="' + sx(p.x).toFixed(1) + '" cy="' + sy(p.y).toFixed(1) + '" r="1.8" fill="' + color + '"/>';
    }
    if (opts.tStar) {
      const p = ser.values.find((q) => Number(q.x) === Number(opts.tStar));
      if (p) out += '<circle cx="' + sx(p.x).toFixed(1) + '" cy="' + sy(p.y).toFixed(1) + '" r="3.4" fill="' + color + '" stroke="var(--surface)" stroke-width="1.5"/>';
    }
  });
  out += '<text x="' + (width / 2) + '" y="' + (height - 1) + '" class="chart-axis" text-anchor="middle">' + esc(opts.xLabel || "回合 t") + "</text>";
  out += '<text transform="translate(11 ' + (pad.t + ih / 2) + ') rotate(-90)" class="chart-axis" text-anchor="middle">' + esc(opts.yLabel || "概率") + "</text>";
  let lx = pad.l;
  (opts.legend || []).forEach((item, i) => {
    out += '<rect x="' + lx + '" y="4" width="8" height="8" rx="2" fill="' + (item.color || PALETTE[i % PALETTE.length]) + '"/>';
    out += '<text x="' + (lx + 12) + '" y="11" class="chart-legend">' + esc(item.label) + "</text>";
    lx += 16 + String(item.label).length * 7;
  });
  out += "</svg>";
  return out;
}

export function barChart(opts) {
  const width = opts.width || 420;
  const height = opts.height || 190;
  const pad = { l: 38, r: 12, t: 16, b: 36 };
  const items = opts.items || [];
  const max = niceMax(items.map((i) => i.value), 1);
  const iw = width - pad.l - pad.r;
  const ih = height - pad.t - pad.b;
  const bw = items.length ? Math.min(46, (iw / items.length) * 0.62) : 20;
  let out = '<svg class="chart-svg" viewBox="0 0 ' + width + " " + height + '">';
  for (let i = 0; i <= 4; i++) {
    const y = pad.t + (ih * i) / 4;
    out += '<line x1="' + pad.l + '" y1="' + y + '" x2="' + (width - pad.r) + '" y2="' + y + '" class="chart-grid"/>';
    out += '<text x="' + (pad.l - 6) + '" y="' + (y + 3) + '" class="chart-tick" text-anchor="end">' + (opts.percent ? ((max * (1 - i / 4)) * 100).toFixed(0) + "%" : fmt(max * (1 - i / 4), 1)) + "</text>";
  }
  if (opts.tStar && opts.tStar >= 1 && opts.tStar <= items.length) {
    const tx = pad.l + (iw * (opts.tStar - 0.5)) / Math.max(1, items.length);
    out += '<line x1="' + tx.toFixed(1) + '" y1="' + pad.t + '" x2="' + tx.toFixed(1) + '" y2="' + (pad.t + ih) + '" class="chart-tstar"/>';
    out += '<text x="' + (tx + 4).toFixed(1) + '" y="' + (pad.t + 10) + '" class="chart-tstar-label">t*=' + opts.tStar + "</text>";
  }
  const labelEvery = Math.max(1, Math.ceil(items.length / 8));
  const showValues = items.length <= 14;
  items.forEach((item, i) => {
    const x = pad.l + (iw * (i + 0.5)) / Math.max(1, items.length) - bw / 2;
    const h = Math.max(0, (Number(item.value) || 0) / max * ih);
    out += '<rect x="' + x.toFixed(1) + '" y="' + (pad.t + ih - h).toFixed(1) + '" width="' + bw.toFixed(1) + '" height="' + h.toFixed(1) + '" rx="3" fill="' + (item.color || PALETTE[i % PALETTE.length]) + '" opacity=".9"/>';
    if (showValues) out += '<text x="' + (x + bw / 2).toFixed(1) + '" y="' + (pad.t + ih - h - 4).toFixed(1) + '" class="chart-value" text-anchor="middle">' + (item.display || (opts.percent ? ((Number(item.value) || 0) * 100).toFixed(1) + "%" : fmt(item.value))) + "</text>";
    if (i % labelEvery === 0 || i === items.length - 1) out += '<text x="' + (x + bw / 2).toFixed(1) + '" y="' + (height - 10) + '" class="chart-tick" text-anchor="middle">' + esc(item.label) + "</text>";
  });
  out += '<text x="' + (width / 2) + '" y="' + (height - 1) + '" class="chart-axis" text-anchor="middle">' + esc(opts.xLabel || "") + "</text>";
  out += "</svg>";
  return out;
}

export function comboBars(opts) {
  const width = opts.width || 420;
  const height = opts.height || 190;
  const groups = opts.groups || [];
  const max = niceMax(groups.flatMap((g) => g.values || []), 1);
  const pad = { l: 38, r: 12, t: 16, b: 36 };
  const iw = width - pad.l - pad.r;
  const ih = height - pad.t - pad.b;
  const gw = iw / Math.max(1, groups.length);
  let out = '<svg class="chart-svg" viewBox="0 0 ' + width + " " + height + '">';
  for (let i = 0; i <= 4; i++) {
    const y = pad.t + (ih * i) / 4;
    out += '<line x1="' + pad.l + '" y1="' + y + '" x2="' + (width - pad.r) + '" y2="' + y + '" class="chart-grid"/>';
    out += '<text x="' + (pad.l - 6) + '" y="' + (y + 3) + '" class="chart-tick" text-anchor="end">' + (opts.percent ? ((max * (1 - i / 4)) * 100).toFixed(0) + "%" : fmt(max * (1 - i / 4), 1)) + "</text>";
  }
  const colors = opts.colors || PALETTE;
  groups.forEach((g, gi) => {
    const vals = g.values || [];
    const bw = Math.min(20, (gw * 0.7) / Math.max(1, vals.length));
    vals.forEach((v, vi) => {
      const x = pad.l + gw * gi + gw / 2 - (bw * vals.length) / 2 + vi * bw;
      const h = Math.max(0, (Number(v) || 0) / max * ih);
      out += '<rect x="' + x.toFixed(1) + '" y="' + (pad.t + ih - h).toFixed(1) + '" width="' + Math.max(1, bw - 2).toFixed(1) + '" height="' + h.toFixed(1) + '" rx="2" fill="' + colors[vi % colors.length] + '"/>';
    });
    out += '<text x="' + (pad.l + gw * gi + gw / 2) + '" y="' + (height - 10) + '" class="chart-tick" text-anchor="middle">' + esc(g.label) + "</text>";
  });
  let lx = pad.l;
  (opts.legend || []).forEach((label, i) => {
    out += '<rect x="' + lx + '" y="4" width="8" height="8" rx="2" fill="' + colors[i % colors.length] + '"/>';
    out += '<text x="' + (lx + 12) + '" y="11" class="chart-legend">' + esc(label) + "</text>";
    lx += 16 + String(label).length * 7;
  });
  out += "</svg>";
  return out;
}

export function barsFromObject(obj, order, opts = {}) {
  return barChart({ ...opts, items: order.filter((k) => obj && obj[k] != null).map((k) => ({ label: opts.labels?.[k] || k, value: obj[k] })) });
}

export { PALETTE, fmt };
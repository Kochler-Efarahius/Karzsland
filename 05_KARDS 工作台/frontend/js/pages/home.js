// home.js —— P2 宣传落地页（素材全部本地，无外链）
import { store } from "../store.js";

const FEATURES = [
  {
    title: "卡牌库",
    desc: "1646 张官方卡、11 个国家、7 个类型。按费用、套装、国家、稀有度与关系筛选，卡图与紧凑列表双视图。",
    route: "#/cards",
    icon: "#i-card",
    stage: "P3 · 已完成"
  },
  {
    title: "卡组库",
    desc: "主国 → 盟国筛选、7 项数据面板、卡组代码与文本互转，官方卡组可导出 4×10 图片。",
    route: "#/decks",
    icon: "#i-deck",
    stage: "P4 · 已完成"
  },
  {
    title: "卡组数据分析",
    desc: "起手、达标回合、风险率与瓶颈。F1–F36 公式全部在本机计算，图表可放大并画回合竖线。",
    route: "#/analysis",
    icon: "#i-chart",
    stage: "P6 · 建设中"
  }
];

function featureCard(item) {
  const a = document.createElement("a");
  a.className = "feature";
  a.href = item.route;
  a.innerHTML =
    '<span class="f-icon"><svg class="i"><use href="' + item.icon + '"/></svg></span>' +
    "<h3>" + item.title + "</h3>" +
    "<p>" + item.desc + "</p>" +
    '<span class="f-stage pill">' + item.stage + "</span>";
  return a;
}

export default async function render({ view }) {
  view.innerHTML = "";
  const page = document.createElement("section");
  page.className = "home-page";
  page.innerHTML = `
  <div class="hero">
    <img class="hero-bg" src="/assets/home/hero.webp" alt="">
    <div class="hero-cardwall" id="heroCardwall" aria-hidden="true" hidden></div>
    <div class="hero-shade"></div>
    <div class="hero-inner">
      <div class="hero-copy">
        <div class="hero-eyebrow">KARDS · 卡兹大陆 · 本地卡组工作台</div>
        <h1>把 1646 张卡<br>搬进你的桌面</h1>
        <p class="hero-sub">官方卡库、卡组编辑、测评白板、概率分析与 DIY 制卡，全部在本机离线运行。没有账号，没有云同步，数据只留在你自己的硬盘上。</p>
        <div class="hero-cta">
          <a class="btn primary lg" href="#/cards">进入卡牌库</a>
          <a class="btn lg" href="#/decks">打开卡组库</a>
        </div>
        <div class="hero-meta" id="heroMeta">1646 张官方卡 · 382 条关系 · 15 个总部 · 完全离线</div>
      </div>
      <div class="hero-side">
        <div class="hero-fan">
          <img class="fan-1" src="/assets/home/card-1.webp" alt="">
          <img class="fan-2" src="/assets/home/card-2.webp" alt="">
          <img class="fan-3" src="/assets/home/card-3.webp" alt="">
        </div>
        <img class="hero-logo" src="/assets/home/logo.webp" alt="KARDS">
      </div>
    </div>
  </div>
  <div class="home-body">
    <div class="feature-grid" id="featureGrid"></div>
    <div class="home-foot">
      <span>本地离线</span><span class="dot-sep">·</span><span>无需账号</span><span class="dot-sep">·</span>
      <span>user.db 自带每日备份</span><span class="dot-sep">·</span><span>12 套主题</span>
      <a class="home-foot-link" href="#/diy">去看看 DIY 制卡 →</a>
    </div>
  </div>`;
  view.appendChild(page);

  const grid = page.querySelector("#featureGrid");
  for (const item of FEATURES) grid.appendChild(featureCard(item));

  // 用于在路由离开时中止背景图请求
  const controller = new AbortController();

  // 首页背景：砖块式密集卡墙（10 列 × 6 行，行间半格错位），整体顺时针旋转 22.5°，
  // 容器放大到 220% 并居中，保证旋转后仍覆盖整个 hero。
  const wall = page.querySelector("#heroCardwall");
  const fallback = page.querySelector(".hero-bg");
  (async () => {
    try {
      const resp = await fetch("/api/cards/random?count=60", { cache: "no-store", signal: controller.signal });
      if (!resp.ok) return;
      const data = await resp.json();
      const items = data.items || [];
      if (!items.length || !page.isConnected) return;
      const seen = new Set();
      const picked = [];
      for (const card of items) {
        if (seen.has(card.id)) continue;
        seen.add(card.id);
        picked.push(card);
      }
      const perRow = 10;
      const rows = Math.ceil(picked.length / perRow);
      const frag = document.createDocumentFragment();
      for (let r = 0; r < rows; r++) {
        const row = document.createElement("div");
        row.className = "brick-row" + (r % 2 ? " offset" : "");
        for (let c = 0; c < perRow; c++) {
          const card = picked[r * perRow + c];
          if (!card) break;
          const img = document.createElement("img");
          img.src = card.thumb;
          img.alt = "";
          img.decoding = "async";
          img.loading = "eager";
          img.title = card.name;
          row.appendChild(img);
        }
        frag.appendChild(row);
      }
      wall.appendChild(frag);
      wall.hidden = false;
      fallback.style.opacity = "0";
    } catch (e) {
      // AbortError / 接口异常时保留静态 hero.webp 兜底
    }
  })();

  const metaNode = page.querySelector("#heroMeta");
  const refresh = () => {
    const stats = store.get("stats");
    if (!stats) return;
    metaNode.textContent =
      stats.cards + " 张官方卡 · " + stats.relations + " 条关系 · 15 个总部 · 12 套主题 · 0 外网请求";
  };
  refresh();
  const onData = () => refresh();
  window.addEventListener("kz:data", onData);
  return () => {
    controller.abort();
    window.removeEventListener("kz:data", onData);
  };
}
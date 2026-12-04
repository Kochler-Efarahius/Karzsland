import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, "app-shots");
mkdirSync(OUT, { recursive: true });
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9520 + Math.floor(Math.random() * 80);
const PROFILE = join(tmpdir(), "kz-cards-" + Date.now());
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port=" + PORT,"--user-data-dir=" + PROFILE,"--window-size=1440,900","about:blank"], { stdio: "ignore" });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch("http://127.0.0.1:"+PORT+"/json/list")).json(); const p=l.find(t=>t.type==="page"); if(p?.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); const problems = [];
ws.onmessage = (ev) => { const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); return; }
  if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") problems.push("console: " + m.params.args.map(a=>a.value??a.description??a.type).join(" "));
  if (m.method === "Runtime.exceptionThrown") problems.push("exception: " + (m.params.exceptionDetails?.exception?.description || m.params.exceptionDetails?.text));
};
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evaluate = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
const ev = (code) => evaluate("(() => { " + code + " })()");
const shot = async (name) => { const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false }); writeFileSync(join(OUT, name + ".png"), Buffer.from(r.data, "base64")); console.log("shot", name); };
const results = [];
const check = (name, ok, detail) => results.push((ok ? "PASS " : "FAIL ") + name + (detail !== undefined ? " :: " + JSON.stringify(detail) : ""));

await send("Page.enable"); await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
const t0 = Date.now();
await send("Page.navigate", { url: "http://127.0.0.1:8787/#/cards" });
let loadMs = 0;
for (let i = 0; i < 120; i++) {
  await sleep(50);
  const ready = await ev("return document.querySelectorAll('.cc').length");
  if (ready === 1646) { loadMs = Date.now() - t0; break; }
}
await sleep(300);

const init = await ev("return { count: document.querySelector('#resultCount').textContent, match: document.querySelector('#matchCount').textContent, cards: document.querySelectorAll('.cc').length, groups: document.querySelectorAll('.fgroup').length, chips: document.querySelectorAll('.fchip').length, img: document.querySelector('.cc-img').getAttribute('src') }");
check("初始加载 1646 张卡", init.count === "1646 张" && init.cards === 1646, { count: init.count, cards: init.cards });
check("七组筛选全部渲染", init.groups === 7 && init.chips > 40, { groups: init.groups, chips: init.chips });
check("卡图走本地 /thumbs/", init.img.startsWith("/thumbs/"), init.img);
await shot("16-cards-grid");

await ev("document.querySelector('[data-group=\"nation\"][data-value=\"04苏联\"]').click()");
await sleep(700);
const byNation = await ev("return { count: document.querySelector('#resultCount').textContent, cards: document.querySelectorAll('.cc').length }");
check("国家筛选 → 277", byNation.count === "277 张", byNation);
await ev("document.querySelector('[data-group=\"cost\"][data-value=\"1\"]').click()");
await sleep(700);
const combined = await ev("return { count: document.querySelector('#resultCount').textContent, on: document.querySelectorAll('[data-group=\"cost\"] .fchip.on').length }");
check("费用+国家叠加生效", parseInt(combined.count, 10) > 0 && parseInt(combined.count, 10) < 277, combined);
await shot("17-cards-filtered");

await ev("document.querySelector('#viewSeg .segbtn[data-value=\"list\"]').click()");
await sleep(500);
const listView = await ev("return { rows: document.querySelectorAll('.lr:not(.lr-head)').length, head: !!document.querySelector('.lr-head') }");
check("紧凑列表视图", listView.rows > 0 && listView.head, listView);
await shot("18-cards-list");

await ev("document.querySelector('#btnResetFilters').click()");
await sleep(800);
await ev("document.querySelector('#viewSeg .segbtn[data-value=\"grid\"]').click()");
await sleep(400);
await ev("document.querySelector('.cc').click()");
await sleep(800);
const detail = await ev("return { open: document.querySelector('.cards-page').classList.contains('drawer-open'), title: document.querySelector('.dd-title h2') ? document.querySelector('.dd-title h2').textContent : '', img: document.querySelector('.dd-img') ? document.querySelector('.dd-img').getAttribute('src') : '', stats: document.querySelectorAll('.dd-stat').length }");
check("点击卡牌打开详情抽屉", detail.open && detail.title.length > 0 && detail.img.startsWith("/images/") && detail.stats === 8, detail);
await shot("19-card-detail");

await ev("document.querySelector('#detailDrawer .iconbtn').click()");
await sleep(400);
await ev("[...document.querySelectorAll('.cc-check')].slice(0, 3).forEach(function(b){ b.click(); })");
await sleep(400);
const sel = await ev("return { bar: !document.querySelector('#selBar').hidden, count: document.querySelector('#selCount').textContent, status: document.querySelector('#statusText').textContent, selected: document.querySelectorAll('.cc.selected').length }");
check("勾选后顶栏与选择条", sel.bar && sel.count === "3" && sel.status.indexOf("已选 3 张") === 0 && sel.selected === 3, sel);
await shot("19b-cards-selected");
await ev("document.querySelector('#btnSendEval').click()");
await sleep(800);
const modal = await ev("return { open: !document.querySelector('#evalModal').hidden, boards: document.querySelectorAll('.eval-board').length, radios: document.querySelectorAll('input[name=\"evalTarget\"]').length, title: document.querySelector('#evalTitle') ? document.querySelector('#evalTitle').value : '' }");
check("测评弹窗可打开", modal.open && modal.radios >= 1, modal);
await shot("20-eval-modal");
const boardsAtStart = await (await fetch("http://127.0.0.1:8787/api/boards?type=eval")).json();
const startIds = new Set(boardsAtStart.items.map(function(b){ return b.id; }));
const before = boardsAtStart;
await ev("document.querySelector('#evalConfirm').click()");
await sleep(1100);
const after = await (await fetch("http://127.0.0.1:8787/api/boards?type=eval")).json();
const toast1 = await ev("var t = document.querySelectorAll('.toast'); return t.length ? t[t.length-1].textContent : ''");
check("新建测评白板并送入 3 张", after.total === before.total + 1 && toast1.indexOf("3 张") >= 0, { before: before.total, after: after.total, toast: toast1 });

await ev("[...document.querySelectorAll('.cc-check')].slice(0, 3).forEach(function(b){ b.click(); })");
await sleep(400);
await ev("document.querySelector('#btnSendEval').click()");
await sleep(800);
const dedupe = await ev("return { overlap: [...document.querySelectorAll('.eb-overlap')].map(function(n){ return n.textContent; }), note: document.querySelector('.modal-note') ? document.querySelector('.modal-note').textContent : '' }");
check("弹窗提示已有白板含所选卡", dedupe.overlap.length > 0, dedupe);
await ev("var rs = [...document.querySelectorAll('input[name=\"evalTarget\"]')].filter(function(r){ return r.value !== '__new'; }); rs[0].checked = true; rs[0].dispatchEvent(new Event('change', { bubbles: true }));");
await ev("document.querySelector('#evalConfirm').click()");
await sleep(1100);
const toast2 = await ev("var t = document.querySelectorAll('.toast'); return t.length ? t[t.length-1].textContent : ''");
check("同板去重提示", toast2.indexOf("去重跳过 3 张") >= 0, toast2);

await ev("document.querySelector('#modeSeg .segbtn[data-value=\"diy\"]').click()");
await sleep(800);
const diy = await ev("return { cards: document.querySelectorAll('.cc').length, hidden: document.querySelector('#cardsEmpty').hidden, title: document.querySelector('.cards-empty .e-title') ? document.querySelector('.cards-empty .e-title').textContent : '', desc: document.querySelector('.cards-empty .e-desc') ? document.querySelector('.cards-empty .e-desc').textContent : '' }");
// 库里已有 DIY 卡时空态应隐藏；完全没有 DIY 卡时才要求引导文案
check("DIY 模式空态引导", (diy.cards > 0 && diy.hidden) || (diy.title.indexOf("DIY") >= 0 && diy.desc.length > 0), diy);
await shot("21-cards-diy-empty");

await ev("document.querySelector('#modeSeg .segbtn[data-value=\"official\"]').click()");
await sleep(900);

// 搜索
await ev("var i = document.querySelector('#cardSearch'); i.value = '虎'; i.dispatchEvent(new Event('input', { bubbles: true }));");
await sleep(700);
const search = await ev("return { count: document.querySelector('#resultCount').textContent, cards: document.querySelectorAll('.cc').length, clear: !document.querySelector('#btnClearSearch').hidden }");
check("搜索『虎』即时过滤", parseInt(search.count, 10) > 0 && parseInt(search.count, 10) < 50 && search.clear, search);
await ev("document.querySelector('#btnClearSearch').click()");
await sleep(700);
const cleared = await ev("return document.querySelector('#resultCount').textContent");
check("清空搜索恢复全部", cleared === "1646 张", cleared);

// 关系卡跳转
await ev("var i = document.querySelector('#cardSearch'); i.value = '（老兵）'; i.dispatchEvent(new Event('input', { bubbles: true }));");
await sleep(700);
await ev("document.querySelector('.cc').click()");
await sleep(700);
const relTitle = await ev("return { before: document.querySelector('.dd-title h2').textContent, rels: document.querySelectorAll('.dd-rel').length }");
await ev("var rel = document.querySelector('.dd-rel'); if (rel) rel.click();");
await sleep(700);
const relAfter = await ev("return document.querySelector('.dd-title h2') ? document.querySelector('.dd-title h2').textContent : ''");
check("详情内关系卡可跳转", relTitle.rels > 0 && relAfter.length > 0 && relAfter !== relTitle.before, { before: relTitle.before, after: relAfter });
await ev("var c = document.querySelector('#detailDrawer .iconbtn'); if (c) c.click(); var q = document.querySelector('#btnClearSearch'); if (q) q.click();");
await sleep(700);

const cleaned = await (await fetch("http://127.0.0.1:8787/api/boards?type=eval")).json();
for (const b of cleaned.items) {
  if (!startIds.has(b.id)) await fetch("http://127.0.0.1:8787/api/boards/" + encodeURIComponent(b.id), { method: "DELETE" });
}
check("1646 卡首屏渲染 < 4s", loadMs > 0 && loadMs < 4000, loadMs + "ms");
console.log(results.join("\n"));
const failed = results.filter(function(r){ return r.indexOf("FAIL") === 0; }).length;
console.log("summary: " + (results.length - failed) + "/" + results.length + " passed");
if (problems.length) console.log("PROBLEMS:\n" + problems.join("\n"));
ws.close(); child.kill(); process.exit(failed ? 1 : 0);
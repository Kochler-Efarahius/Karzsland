import { spawn } from "node:child_process";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { mkdirSync } from "node:fs";
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9950 + Math.floor(Math.random() * 40);
const PROFILE = join(tmpdir(), "kz-p2-" + Date.now());
mkdirSync(PROFILE, { recursive: true });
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
const evaluate = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) return { __exception: r.exceptionDetails.exception?.description || r.exceptionDetails.text }; return r.result.value; };
const results = [];
const check = (name, ok, detail) => results.push((ok ? "PASS " : "FAIL ") + name + (detail !== undefined ? " :: " + JSON.stringify(detail) : ""));

await send("Page.enable"); await send("Runtime.enable");
await send("Page.navigate", { url: "http://127.0.0.1:8787/#/" });
await sleep(1700);

// 1) 首页宣传内容
const home = await evaluate(`(() => ({
  title: document.querySelector(".hero-copy h1")?.textContent.replace(/\\s+/g, " ").trim() || "",
  meta: document.querySelector("#heroMeta")?.textContent || "",
  features: document.querySelectorAll(".feature").length,
  heroImg: document.querySelector(".hero-bg")?.getAttribute("src") || ""
}))()`);
check("首页标题与素材", home.title.includes("1646") && home.heroImg === "/assets/home/hero.webp", home);
check("首页数据条来自 /api/stats", /1646 张官方卡/.test(home.meta), home.meta);
check("首页三个入口卡", home.features === 3, home.features);

// 2) 12 套主题
const themes = await evaluate(`(async () => {
  const out = [];
  for (const name of ["warm","ink","sand","navy","teal","clay","charcoal","violet","retro","iron","oxblood","champagne"]) {
    document.querySelector("#btnTheme").click();
    document.querySelector('[data-theme-opt="' + name + '"]').click();
    await new Promise(r => requestAnimationFrame(r));
    const cs = getComputedStyle(document.documentElement);
    out.push([name, cs.getPropertyValue("--bg").trim() + "|" + cs.getPropertyValue("--accent").trim(), localStorage.getItem("kz.theme")]);
  }
  return out;
})()`);
check("12 套主题可切换且配色组合各不相同", themes.length === 12 && new Set(themes.map(t => t[1])).size === 12, themes.map(t => t[0]).join(","));
check("主题持久化（localStorage）", themes.every(t => t[0] === t[2]), themes.slice(0, 3));

// 3) 顶栏数据菜单
const stats = await evaluate(`(async () => {
  document.querySelector("#statsBtn").click();
  const open = !document.querySelector("#statMenu").hidden;
  const boxes = [...document.querySelectorAll("#statMenu input[data-stat]")];
  const decks = boxes.find(b => b.dataset.stat === "decks");
  decks.checked = true; decks.dispatchEvent(new Event("change", { bubbles: true }));
  await new Promise(r => requestAnimationFrame(r));
  const labels = [...document.querySelectorAll("#statSlots .stat span")].map(n => n.textContent);
  decks.checked = false; decks.dispatchEvent(new Event("change", { bubbles: true }));
  await new Promise(r => requestAnimationFrame(r));
  document.body.click();
  return { open, labels, boxes: boxes.length };
})()`);
check("顶栏数据菜单可开启且有 4 项", stats.open && stats.boxes === 4, stats);
check("勾选后顶栏出现「卡组数」", stats.labels.includes("卡组数"), stats.labels);

// 4) num-field（动态挂载，避免首页移除后无控件可测）
const nf = await evaluate(`(() => {
  const n = document.createElement("num-field");
  n.setAttribute("label", "费用"); n.setAttribute("value", "6");
  n.setAttribute("min", "0"); n.setAttribute("max", "12"); n.setAttribute("decimals", "2"); n.setAttribute("unit", "费");
  document.body.appendChild(n);
  const read = () => ({ v: n.value, input: n.querySelector(".nf-num").value });
  const type = (t) => { const i = n.querySelector(".nf-num"); i.focus(); i.value = t; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); return read(); };
  const click = (d) => { n.querySelector('[data-delta="' + d + '"]').click(); return read(); };
  const a = click("-0.1"), b = click("-0.1");
  const high = type("999"), bad = type("abc");
  const slider = n.querySelector(".nf-slider"); slider.value = "3";
  slider.dispatchEvent(new Event("input", { bubbles: true })); slider.dispatchEvent(new Event("change", { bubbles: true }));
  const afterSlider = read();
  n.setAttribute("disabled", ""); const disabled = n.querySelector(".nf-num").disabled; n.removeAttribute("disabled");
  const p = document.createElement("num-field"); p.setAttribute("percent", ""); p.setAttribute("value", "0.6235");
  p.setAttribute("min", "0"); p.setAttribute("max", "1"); p.setAttribute("decimals", "2");
  document.body.appendChild(p);
  const pi = p.querySelector(".nf-num"); pi.focus(); pi.value = "62.35"; pi.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  const pct = { v: p.value, shown: pi.value };
  n.remove(); p.remove();
  return { a, b, high, bad, afterSlider, disabled, pct };
})()`);
check("num-field ±0.1 与夹取/非法回退", Math.abs(nf.a.v - 5.9) < 1e-9 && Math.abs(nf.b.v - 5.8) < 1e-9 && nf.high.v === 12 && nf.bad.v === 12, nf.high);
check("num-field 滑杆同步与 disabled", nf.afterSlider.v === 3 && nf.disabled === true, nf.afterSlider);
check("num-field 概率 62.35%", Math.abs(nf.pct.v - 0.6235) < 1e-9 && nf.pct.shown === "62.35%", nf.pct);

// 5) 路由与竞态
const race = await evaluate(`(async () => {
  location.hash = "#/";
  await new Promise(r => setTimeout(r, 700));
  document.querySelector('[data-route="/cards"]').click();
  await new Promise(r => setTimeout(r, 1));
  document.querySelector('[data-route="/decks"]').click();
  await new Promise(r => setTimeout(r, 1500));
  return { hash: location.hash, h1: (document.querySelector(".ct-left h1") || document.querySelector(".page-head h1"))?.textContent || "", active: document.querySelector(".navbtn.active")?.dataset.route || "" };
})()`);
check("路由竞态：地址/内容/导航一致", race.hash === "#/decks" && race.h1 === "卡组库" && race.active === "/decks", race);

const demoDeck = await evaluate("fetch('/api/decks',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'04苏联',allyNation:'05美国'})}).then(r=>r.json())");
await evaluate("location.hash = '#/decks/" + demoDeck.id + "/edit'"); await sleep(1200);
const paramRoute = await evaluate("({ hash: location.hash, name: document.querySelector('#edName')?.value || '', cand: !!document.querySelector('.cand-grid') })");
check("带参路由", paramRoute.hash.includes("/edit") && paramRoute.name === demoDeck.name && paramRoute.cand, paramRoute);
await fetch("http://127.0.0.1:8787/api/decks/" + demoDeck.id, { method: "DELETE" });
await evaluate("location.hash = '#/no-such-page'"); await sleep(700);
check("未知路由回退首页", (await evaluate("document.querySelector('.hero-copy h1') ? 'home' : ''")) === "home");

// 6) 顶栏/快捷栏/恢复条
const chrome = await evaluate(`(async () => {
  document.querySelector("#btnCollapse").click();
  const collapsed = document.documentElement.dataset.topbar;
  document.querySelector("#btnCollapse").click();
  document.querySelector("#quickGrip").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  await new Promise(r => requestAnimationFrame(r));
  const hidden = document.documentElement.dataset.quick;
  const btn = document.querySelector("#quickRestore");
  const visible = btn && getComputedStyle(btn).display !== "none";
  if (visible) btn.click();
  await new Promise(r => requestAnimationFrame(r));
  return { collapsed, hidden, visible, restored: document.documentElement.dataset.quick !== "hidden" };
})()`);
check("顶栏可收起 / 快捷栏可隐藏", chrome.collapsed === "collapsed" && chrome.hidden === "hidden", chrome);
check("快捷栏恢复条可用", chrome.visible && chrome.restored, chrome);

// 复位
await evaluate("localStorage.removeItem('kz.theme'); localStorage.removeItem('kz.ui'); document.documentElement.dataset.theme='warm'; document.documentElement.dataset.topbar=''; document.documentElement.dataset.quick=''; location.hash='#/';");
await fetch("http://127.0.0.1:8787/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ settings: { theme: "warm", topbarCollapsed: false, quickbarHidden: false, quickbarWidth: 196, topbarStats: ["cards", "diy"] } }) });

console.log(results.join("\n"));
const failed = results.filter(r => r.startsWith("FAIL")).length;
console.log("summary: " + (results.length - failed) + "/" + results.length + " passed");
if (problems.length) console.log("PROBLEMS:\n" + problems.join("\n"));
ws.close(); child.kill(); process.exit(failed ? 1 : 0);
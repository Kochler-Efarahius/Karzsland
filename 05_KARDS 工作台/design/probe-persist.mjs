// 验证 P2「开关与记忆」：顶栏数据选择、快捷栏宽度、隐藏状态刷新后保留
import { spawn } from "node:child_process";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { mkdirSync } from "node:fs";
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9620 + Math.floor(Math.random() * 60);
const PROFILE = join(tmpdir(), "kz-persist-" + Date.now());
mkdirSync(PROFILE, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port=" + PORT,"--user-data-dir=" + PROFILE,"--window-size=1440,900","about:blank"], { stdio: "ignore" });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch("http://127.0.0.1:"+PORT+"/json/list")).json(); const p=l.find(t=>t.type==="page"); if(p?.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); } };
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evaluate = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.text); return r.result.value; };
const results = [];
const check = (name, ok, detail) => results.push((ok ? "PASS " : "FAIL ") + name + (detail !== undefined ? " :: " + JSON.stringify(detail) : ""));

await send("Page.enable"); await send("Runtime.enable");
await send("Page.navigate", { url: "http://127.0.0.1:8787/#/" });
await sleep(1600);

// 顶栏数据：勾选「卡组数」→ 等同步 → 刷新 → 仍在
await evaluate(`(async () => {
  document.querySelector("#statsBtn").click();
  const box = document.querySelector('#statMenu input[data-stat="decks"]');
  box.checked = true; box.dispatchEvent(new Event("change", { bubbles: true }));
})()`);
await sleep(1200);
const before = await evaluate("[...document.querySelectorAll('#statSlots .stat span')].map(n => n.textContent)");
await send("Page.reload", { ignoreCache: false });
await sleep(1600);
const after = await evaluate("[...document.querySelectorAll('#statSlots .stat span')].map(n => n.textContent)");
check("顶栏数据勾选重启后保留", after.includes("卡组数"), { before, after });

// 快捷栏宽度拖到 240 → 刷新 → 仍 240
await evaluate(`(async () => {
  const grip = document.querySelector("#quickGrip");
  const r = grip.getBoundingClientRect();
  grip.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerId: 1, clientX: r.left + 4, clientY: r.top + 10 }));
  grip.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerId: 1, clientX: 240, clientY: r.top + 10 }));
  grip.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 1, clientX: 240, clientY: r.top + 10 }));
})()`);
await sleep(1200);
const widthBefore = await evaluate("getComputedStyle(document.documentElement).getPropertyValue('--quick-w').trim()");
await send("Page.reload", { ignoreCache: false });
await sleep(1600);
const widthAfter = await evaluate("getComputedStyle(document.documentElement).getPropertyValue('--quick-w').trim()");
check("快捷栏宽度刷新后保留", widthAfter === "240px" && widthBefore === "240px", { widthBefore, widthAfter });

// 隐藏状态刷新后保留 + 恢复条
await evaluate("document.querySelector('#quickGrip').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))");
await sleep(1100);
await send("Page.reload", { ignoreCache: false });
await sleep(1600);
const hidden = await evaluate("({ quick: document.documentElement.dataset.quick, restore: getComputedStyle(document.querySelector('#quickRestore')).display })");
check("快捷栏隐藏状态刷新后保留", hidden.quick === "hidden" && hidden.restore !== "none", hidden);

// 复位
await evaluate("document.querySelector('#quickRestore').click();");
await sleep(1000);
await fetch("http://127.0.0.1:8787/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ settings: { quickbarWidth: 196, quickbarHidden: false, topbarStats: ["cards", "diy"] } }) });
await evaluate("localStorage.removeItem('kz.ui'); localStorage.removeItem('kz.theme');");

console.log(results.join("\n"));
const failed = results.filter(r => r.startsWith("FAIL")).length;
console.log("summary: " + (results.length - failed) + "/" + results.length + " passed");
ws.close(); child.kill(); process.exit(failed ? 1 : 0);

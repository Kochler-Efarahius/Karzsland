import { spawn } from "node:child_process";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { mkdirSync, writeFileSync } from "node:fs";

const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9850 + Math.floor(Math.random() * 90);
const PROFILE = join(tmpdir(), "kz-net-" + Date.now());
const OUT = join(process.cwd(), "design", "app-shots");
mkdirSync(PROFILE, { recursive: true });
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port=" + PORT,"--user-data-dir=" + PROFILE,"--window-size=1440,900","about:blank"], { stdio: "ignore" });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch("http://127.0.0.1:"+PORT+"/json/list")).json(); const p=l.find(t=>t.type==="page"); if(p?.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
const requests = []; const bad = []; const problems = [];
ws.onmessage = (ev) => { const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); return; }
  if (m.method === "Network.requestWillBeSent") requests.push(m.params.request.url);
  if (m.method === "Network.responseReceived") { const r = m.params.response; if (r.status >= 400) bad.push(r.status + " " + r.url); }
  if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") problems.push("console: " + m.params.args.map(a=>a.value??a.description??a.type).join(" "));
  if (m.method === "Runtime.exceptionThrown") problems.push("exception: " + (m.params.exceptionDetails?.exception?.description || m.params.exceptionDetails?.text));
};
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evaluate = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) return { __exception: r.exceptionDetails.exception?.description || r.exceptionDetails.text }; return r.result.value; };
const shot = async (name) => { const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false }); writeFileSync(join(OUT, name + ".png"), Buffer.from(r.data, "base64")); console.log("shot", name); };

await send("Page.enable"); await send("Runtime.enable"); await send("Network.enable");
await send("Page.navigate", { url: "http://127.0.0.1:8787/#/" });
await sleep(1500);

// 深色主题 + 收起顶栏 + 隐藏快捷栏
const state = await evaluate(`(() => {
  document.querySelector("#btnTheme").click();
  document.querySelector('[data-theme-opt="ink"]').click();
  document.querySelector("#btnCollapse").click();
  document.querySelector("#quickGrip").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  return { theme: document.documentElement.dataset.theme, topbar: document.documentElement.dataset.topbar, quick: document.documentElement.dataset.quick };
})()`);
console.log("state:", JSON.stringify(state));
await sleep(500);
await shot("10-dark-collapsed");

// 展开回来，深色下的卡牌库
await evaluate("document.querySelector('#btnCollapse').click(); document.querySelector('#quickGrip').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));");
await sleep(400);
await send("Page.navigate", { url: "http://127.0.0.1:8787/#/analysis" });
await sleep(1200);
await shot("11-dark-analysis");

const external = requests.filter((u) => !u.startsWith("http://127.0.0.1:8787/") && !u.startsWith("data:") && !u.startsWith("about:") && !u.startsWith("blob:"));
console.log("requests:", requests.length, "external:", JSON.stringify(external));
console.log("bad responses:", JSON.stringify(bad));
console.log("problems:", problems.length ? JSON.stringify(problems) : "none");

// 复位
await evaluate("localStorage.removeItem('kz.theme'); localStorage.removeItem('kz.ui'); document.documentElement.dataset.theme='warm'; document.documentElement.dataset.topbar=''; document.documentElement.dataset.quick='';");
await fetch("http://127.0.0.1:8787/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ settings: { theme: "warm", topbarCollapsed: false, quickbarHidden: false } }) });
ws.close(); child.kill(); process.exit(0);

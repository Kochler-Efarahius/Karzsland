// design/shot-themes.mjs —— 逐主题截首页，供配色核对
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, "theme-shots");
mkdirSync(OUT, { recursive: true });
const BASE = process.argv[2] || "http://127.0.0.1:8787";
const THEMES = ["warm", "ink", "sand", "navy", "teal", "clay", "charcoal", "violet", "retro", "iron", "oxblood", "champagne"];

const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9750 + Math.floor(Math.random() * 150);
const PROFILE = join(tmpdir(), "kz-themes-" + Date.now());
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port=" + PORT,"--user-data-dir=" + PROFILE,"--window-size=1280,760","about:blank"], { stdio: "ignore" });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch("http://127.0.0.1:"+PORT+"/json/list")).json(); const p=l.find(t=>t.type==="page"); if(p?.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); const problems = [];
ws.onmessage = (ev) => { const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); return; }
  if (m.method === "Runtime.exceptionThrown") problems.push("exception: " + (m.params.exceptionDetails?.exception?.description || m.params.exceptionDetails?.text));
};
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evaluate = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.text); return r.result.value; };

await send("Page.enable"); await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 760, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url: BASE + "/#/" });
await sleep(1600);
for (const theme of THEMES) {
  await evaluate("document.documentElement.dataset.theme = '" + theme + "'; localStorage.setItem('kz.theme', '" + theme + "');");
  await sleep(320);
  const shot = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
  writeFileSync(join(OUT, theme + ".png"), Buffer.from(shot.data, "base64"));
  console.log("shot", theme);
}
await evaluate("localStorage.setItem('kz.theme','warm'); document.documentElement.dataset.theme='warm';");
if (problems.length) { console.log("PROBLEMS:\n" + problems.join("\n")); process.exitCode = 1; } else console.log("no exceptions");
ws.close(); child.kill();

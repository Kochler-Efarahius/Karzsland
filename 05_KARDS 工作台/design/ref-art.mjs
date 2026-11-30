import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9855;
const PROFILE = join(process.cwd(), "data", "cache", "ref-art-profile");
const SLEEP = (ms) => new Promise((r) => setTimeout(r, ms));
rmSync(PROFILE, { recursive: true, force: true }); mkdirSync(PROFILE, { recursive: true });
const child = spawn(EDGE, ["--headless=new", "--disable-gpu", "--no-first-run", "--no-sandbox", "--disable-breakpad", "--disable-crash-reporter", "--remote-debugging-port=" + PORT, "--user-data-dir=" + PROFILE, "--window-size=1440,900", "about:blank"], { stdio: "ignore" });
async function wsUrl() { for (let i = 0; i < 100; i++) { try { const l = await (await fetch("http://127.0.0.1:" + PORT + "/json/list")).json(); const p = l.find((t) => t.type === "page"); if (p && p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; } catch (e) {} await SLEEP(250); } throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl()); await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); } };
const send = (method, params = {}) => new Promise((resolve, reject) => { const mid = ++id; pending.set(mid, { resolve, reject }); ws.send(JSON.stringify({ id: mid, method, params })); });
const evl = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
await send("Page.enable"); await send("Runtime.enable"); await send("DOM.enable");
await send("Page.navigate", { url: "http://127.0.0.1:5178/#/card/maker/common" }); await SLEEP(6000);
const doc = await send("DOM.getDocument", { depth: -1, pierce: true });
const files = await send("DOM.querySelectorAll", { nodeId: doc.root.nodeId, selector: "input[type=file]" });
console.log("FILES", files.nodeIds.length);
if (files.nodeIds.length) {
  await send("DOM.setFileInputFiles", { nodeId: files.nodeIds[0], files: [join(process.cwd(), "design", "ref", "art-test.png")] });
  await SLEEP(2500);
}
console.log("STATE", JSON.stringify(await evl("({files:[...document.querySelectorAll('input[type=file]')].map(x=>x.files.length),text:(document.body.innerText||'').slice(0,300)})")));
const data = await evl("document.querySelector('canvas').toDataURL('image/png')");
writeFileSync(join(process.cwd(), "design", "ref", "ref-art-canvas.png"), Buffer.from(String(data).split(",")[1], "base64"));
console.log("written ref-art-canvas.png");
child.kill(); ws.close();

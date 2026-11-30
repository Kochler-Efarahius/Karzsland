import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9854;
const PROFILE = join(process.cwd(), "data", "cache", "ref-numeric-profile");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
rmSync(PROFILE, { recursive: true, force: true }); mkdirSync(PROFILE, { recursive: true });
const child = spawn(EDGE, ["--headless=new", "--disable-gpu", "--no-first-run", "--no-sandbox", "--disable-breakpad", "--disable-crash-reporter", "--remote-debugging-port=" + PORT, "--user-data-dir=" + PROFILE, "--window-size=1440,900", "about:blank"], { stdio: "ignore" });
async function wsUrl() { for (let i = 0; i < 100; i++) { try { const l = await (await fetch("http://127.0.0.1:" + PORT + "/json/list")).json(); const p = l.find((t) => t.type === "page"); if (p && p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; } catch (e) {} await sleep(250); } throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl()); await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); } };
const send = (method, params = {}) => new Promise((resolve, reject) => { const mid = ++id; pending.set(mid, { resolve, reject }); ws.send(JSON.stringify({ id: mid, method, params })); });
const evl = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
const boxOf = async (expr) => evl("(()=>{const b=" + expr + ";if(!b)return null;b.scrollIntoView({block:'center'});const r=b.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2};})()");
const click = async (expr) => {
  const box = await boxOf(expr);
  if (!box || !box.x) return false;
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x, y: box.y, button: "left", clickCount: 1 });
  return true;
};
const fill = async (expr, text) => {
  await click(expr);
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: 2 });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: 2 });
  await send("Input.insertText", { text });
  await sleep(250);
};
await send("Page.enable"); await send("Runtime.enable");
await send("Page.navigate", { url: "http://127.0.0.1:5178/#/card/maker/common" }); await sleep(6000);
await fill("document.querySelector('input[placeholder*=\"\u540d\u79f0\"]')", "数值卡");
await fill("document.querySelector('textarea')", "闪击");
await click("[...document.querySelectorAll('div,span,button')].find(x=>(x.innerText||'').trim()==='数值')");
await sleep(800);
const inputs = "document.querySelectorAll('input[type=text]')";
for (const [idx, val] of [[2, "5"], [3, "2"], [4, "6"], [5, "7"]]) {
  await fill(inputs + "[" + idx + "]", val);
}
await sleep(1200);
const vals = await evl("({name:document.querySelector('input[placeholder*=\"\u540d\u79f0\"]')?.value,ta:document.querySelector('textarea')?.value,texts:[...document.querySelectorAll('input[type=text]')].map(x=>x.value)})");
console.log("VALUES", JSON.stringify(vals));
const data = await evl("document.querySelector('canvas').toDataURL('image/png')");
writeFileSync(join(process.cwd(), "design", "ref", "ref-numeric-canvas.png"), Buffer.from(String(data).split(",")[1], "base64"));
console.log("written ref-numeric-canvas.png");
child.kill(); ws.close();

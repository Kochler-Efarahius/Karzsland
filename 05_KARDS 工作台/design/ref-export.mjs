import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync, readdirSync, readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9844;
const PROFILE = join(process.cwd(), "data", "cache", "ref-export-profile");
const OUT = "D:\\桌面\\破解实验室\\desktop\\output";
const REF = join(process.cwd(), "design", "ref");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
rmSync(PROFILE, { recursive: true, force: true }); mkdirSync(PROFILE, { recursive: true }); mkdirSync(REF, { recursive: true });
const child = spawn(EDGE, ["--headless=new", "--disable-gpu", "--no-first-run", "--no-sandbox", "--disable-breakpad", "--disable-crash-reporter", "--remote-debugging-port=" + PORT, "--user-data-dir=" + PROFILE, "--window-size=1440,900", "about:blank"], { stdio: "ignore" });
async function wsUrl() { for (let i = 0; i < 100; i++) { try { const l = await (await fetch("http://127.0.0.1:" + PORT + "/json/list")).json(); const p = l.find((t) => t.type === "page"); if (p && p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; } catch (e) {} await sleep(250); } throw new Error("no devtools"); }
const ws = new WebSocket(await wsUrl()); await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); } };
const send = (method, params = {}) => new Promise((resolve, reject) => { const mid = ++id; pending.set(mid, { resolve, reject }); ws.send(JSON.stringify({ id: mid, method, params })); });
const evl = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
await send("Page.enable"); await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url: "http://127.0.0.1:5178/#/card/make/option" }); await sleep(5000);
await send("Page.navigate", { url: "http://127.0.0.1:5178/#/card/maker/common" }); await sleep(4000);
const fill = "(() => {" +
  "const set=(el,v)=>{el.value=v;el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}));};" +
  "const name=document.querySelector('input[placeholder*=\"名称\"]'); if(name)set(name,'验收卡');" +
  "const ta=document.querySelector('textarea'); if(ta)set(ta,'闪击。');" +
  "const ss=[...document.querySelectorAll('.van-stepper__input')]; ss.forEach(el=>set(el,'5'));" +
  "return {name:name&&name.value,ta:ta&&ta.value,steppers:ss.map(x=>x.value)};" +
  "})()";
console.log("FILL", JSON.stringify(await evl(fill)));
await sleep(1200);
await evl("window.__DIY_SAVE_ENDPOINT='/__save';1");
const box = await evl("(()=>{const b=[...document.querySelectorAll('.van-button')].find(x=>x.innerText.includes('保存图片'));if(!b)return null;b.scrollIntoView({block:'center'});const r=b.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2};})()");
console.log("BOX", JSON.stringify(box));
if (box && box.x) {
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x, y: box.y, button: "left", clickCount: 1 });
}
await sleep(5000);
const files = existsSync(OUT) ? readdirSync(OUT).filter((f) => f.endsWith(".png")) : [];
if (files.length) {
  const src = join(OUT, files[0]);
  writeFileSync(join(REF, "ref-unit.png"), readFileSync(src));
  console.log("SAVED", join(REF, "ref-unit.png"), files[0]);
} else console.log("NO_OUTPUT");
child.kill(); ws.close();

// 重新导出原版基准图（flash/location/numeric），修正基准侧字体环境：
// 原版代码引用 "Roboto-Black"（Android 系统字体），桌面 Chromium 没有 →
// 旧 ref 数字走了系统 fallback。这里注入 APK 自带的
// /assets/CardMake/fonts/Roboto-Black.ttf 再导出，与本机渲染器同字体公平对比。
// 注意：原版 app 是 SPA，模式状态会残留 —— 每张图必须用全新 Edge 会话。
import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const withSession = async (name, fn) => {
  const PORT = 9858 + Math.floor(Math.random() * 30);
  const PROFILE = join(process.cwd(), "data", "cache", "ref-rebaseline-" + name);
  rmSync(PROFILE, { recursive: true, force: true }); mkdirSync(PROFILE, { recursive: true });
  const child = spawn(EDGE, ["--headless=new", "--disable-gpu", "--no-first-run", "--no-sandbox", "--disable-breakpad", "--disable-crash-reporter", "--remote-debugging-port=" + PORT, "--user-data-dir=" + PROFILE, "--window-size=1440,900", "about:blank"], { stdio: "ignore" });
  try {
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
    const out = await fn({ send, evl, click, fill });
    ws.close();
    return out;
  } finally { child.kill(); await sleep(500); }
};

const injectFont = (evl) => evl(`(async () => {
  try {
    const f = new FontFace('Roboto-Black', "url('/assets/CardMake/fonts/Roboto-Black.ttf')");
    await f.load(); document.fonts.add(f);
    return "added";
  } catch (e) { return "error:" + e.message; }
})()`);
const fontInfo = (evl) => evl(`(() => {
  const c = document.createElement('canvas').getContext('2d');
  c.font = '100px Roboto-Black'; const a = c.measureText('Test').width;
  c.font = '100px sans-serif'; const b = c.measureText('Test').width;
  return { rb: +a.toFixed(2), sans: +b.toFixed(2), diff: +Math.abs(a - b).toFixed(2) };
})()`);
const snap = async (evl, name) => {
  const data = await evl("document.querySelector('canvas').toDataURL('image/png')");
  const buf = Buffer.from(String(data).split(",")[1], "base64");
  writeFileSync(join(process.cwd(), "design", "ref", name), buf);
  console.log("written", name, buf.length, "bytes");
};

const APP = "http://127.0.0.1:5178";

// ---- 闪卡：option 页注入字体 → 点「闪卡」→ 默认金闪卡 ----
await withSession("flash", async ({ send, evl, click }) => {
  await send("Page.enable"); await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: APP + "/#/card/make/option" }); await sleep(6000);
  console.log("FONT", JSON.stringify(await injectFont(evl)), JSON.stringify(await fontInfo(evl)));
  const clicked = await click("[...document.querySelectorAll('button,.van-button')].find(x=>(x.innerText||x.textContent||'').includes('闪卡'))");
  console.log("CLICK_FLASH", clicked);
  await sleep(4500);
  await snap(evl, "ref-flash-canvas.png");
});

// ---- 总部：option 页注入字体 → 路由直进 location ----
await withSession("location", async ({ send, evl }) => {
  await send("Page.enable"); await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: APP + "/#/card/make/option" }); await sleep(6000);
  console.log("FONT", JSON.stringify(await injectFont(evl)), JSON.stringify(await fontInfo(evl)));
  await send("Page.navigate", { url: APP + "/#/card/maker/location" }); await sleep(4500);
  console.log("FONT_AFTER_ROUTE", JSON.stringify(await fontInfo(evl)));
  await snap(evl, "ref-location-canvas.png");
});

// ---- 数值单位卡：必须先经 option 页（关键词词典在那里加载，决定名称/正文字重），
//      再进 common 页注入字体 → 填 名称/正文/数值 ----
await withSession("numeric", async ({ send, evl, fill, click }) => {
  await send("Page.enable"); await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: APP + "/#/card/make/option" }); await sleep(6000);
  await send("Page.navigate", { url: APP + "/#/card/maker/common" }); await sleep(4500);
  console.log("FONT", JSON.stringify(await injectFont(evl)), JSON.stringify(await fontInfo(evl)));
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
  await snap(evl, "ref-numeric-canvas.png");
});

// ---- 句号基准：同数值卡路径（option → common），正文带中文句号 ----
await withSession("punct", async ({ send, evl, fill }) => {
  await send("Page.enable"); await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: APP + "/#/card/make/option" }); await sleep(6000);
  await send("Page.navigate", { url: APP + "/#/card/maker/common" }); await sleep(4500);
  console.log("FONT", JSON.stringify(await injectFont(evl)), JSON.stringify(await fontInfo(evl)));
  await fill("document.querySelector('input[placeholder*=\"\u540d\u79f0\"]')", "\u9a8c\u6536\u5361");
  await fill("document.querySelector('textarea')", "\u95ea\u51fb\u3002");
  await sleep(1200);
  await snap(evl, "ref-unit-canvas-punct.png");
});
console.log("DONE");

// design/shot.mjs — 用 Edge headless 渲染 design/mockup.html，导出总览图与 9 张单页图
// 用法: node shot.mjs
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { tmpdir } from 'node:os';

const HERE = dirname(fileURLToPath(import.meta.url));
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const PORT = 9600 + Math.floor(Math.random() * 300);
const PROFILE = join(tmpdir(), 'kards-mockup-prof-' + Date.now());
mkdirSync(PROFILE, { recursive: true });
mkdirSync(join(HERE, 'mockups'), { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, [
  '--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run',
  '--no-default-browser-check', '--disable-extensions', '--force-device-scale-factor=1',
  '--remote-debugging-port=' + PORT, '--user-data-dir=' + PROFILE,
  '--window-size=4000,2700', 'about:blank',
], { stdio: 'ignore' });

async function getWs() {
  for (let i = 0; i < 120; i++) {
    try {
      const list = await (await fetch('http://127.0.0.1:' + PORT + '/json/list')).json();
      const p = list.find((t) => t.type === 'page');
      if (p && p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl;
    } catch (e) { /* devtools not up yet */ }
    await sleep(250);
  }
  throw new Error('devtools not ready');
}

const ws = new WebSocket(await getWs());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0;
const pending = new Map();
const logs = [];
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    const p = pending.get(m.id); pending.delete(m.id);
    if (m.error) p.reject(new Error(JSON.stringify(m.error))); else p.resolve(m.result);
    return;
  }
  if (m.method === 'Runtime.consoleAPICalled') logs.push('[' + m.params.type + '] ' + m.params.args.map((a) => a.value ?? a.description ?? a.type).join(' '));
  if (m.method === 'Runtime.exceptionThrown') logs.push('[exception] ' + (m.params.exceptionDetails?.exception?.description || m.params.exceptionDetails?.text));
};
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const mid = ++id; pending.set(mid, { resolve, reject });
  ws.send(JSON.stringify({ id: mid, method, params }));
});
const evaluate = async (expression) => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result?.value;
};

await send('Page.enable');
await send('Runtime.enable');
const url = pathToFileURL(join(HERE, 'mockup.html')).href;
await send('Page.navigate', { url });
await sleep(1500);
await send('Emulation.setDeviceMetricsOverride', { width: 4000, height: 2700, deviceScaleFactor: 1, mobile: false });
await sleep(600);

const metrics = await send('Page.getLayoutMetrics');
const cw = Math.ceil(metrics.cssContentSize.width);
const ch = Math.ceil(metrics.cssContentSize.height);
console.log('page content size:', cw + 'x' + ch);

async function shot(clip, file) {
  const r = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip });
  writeFileSync(file, Buffer.from(r.data, 'base64'));
  console.log('wrote', file);
}

await shot({ x: 0, y: 0, width: cw, height: ch, scale: 1 }, join(HERE, '页面布局总览.png'));

const panels = await evaluate(`(() => {
  const out = [];
  document.querySelectorAll('.shot').forEach((s) => {
    const cap = s.querySelector('.cap');
    const num = cap.querySelector('.num')?.textContent?.trim() || '';
    const name = cap.querySelector('b')?.textContent?.trim() || '';
    const a = s.querySelector('.app').getBoundingClientRect();
    out.push({ num, name, x: a.left + window.scrollX, y: a.top + window.scrollY, w: a.width, h: a.height });
  });
  return out;
})()`);
console.log(JSON.stringify(panels, null, 1));

const safe = (s) => s.replace(/[\\/:*?"<>|]/g, '-');
for (const p of panels) {
  const file = join(HERE, 'mockups', safe(p.num + ' ' + p.name) + '.png');
  await shot({ x: p.x, y: p.y, width: p.w, height: p.h, scale: 1 }, file);
}

if (logs.length) console.log('console:\n' + logs.join('\n'));
ws.close();
child.kill();
console.log('done');
process.exit(0);

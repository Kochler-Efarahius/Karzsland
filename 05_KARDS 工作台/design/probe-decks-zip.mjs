// probe-decks-zip.mjs —— 快捷栏「卡组库压缩包」导出/导入闭环探针（T22-b）
// 覆盖：API 导出 zip 结构断言 → UI 导出按钮 → UI 导入（file input + DataTransfer）
//       → 报告 toast 断言 → 全部临时/导入数据 DELETE+purge 自清 → stats 前后对照。
// 方法说明：zip 内容断言在 Node 层做——页面 fetch 返回 base64，Node 用 stdlib zlib
// inflateRawSync 解析中央目录后逐条解出 manifest.json / decks.json / README.md 验内容；
// 导入闭环再由服务端 zipfile 全量解析一次（缺 decks.json 会 400），双保险。
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync, readFileSync, readdirSync } from 'node:fs';
import { inflateRawSync } from 'node:zlib';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, 'app-shots');
mkdirSync(OUT, { recursive: true });
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
let HTTP = 8787;
try { HTTP = JSON.parse(readFileSync(join(HERE, '..', 'data', 'runtime.json'), 'utf8')).port || 8787; } catch (e) {}
const PORT = 9450 + Math.floor(Math.random() * 40);
const PROFILE = join(tmpdir(), 'kz-zipprobe-' + Date.now());
const DOWNLOADS = join(PROFILE, 'downloads');
mkdirSync(DOWNLOADS, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ['--headless=new','--disable-gpu','--hide-scrollbars','--no-first-run','--remote-debugging-port=' + PORT,'--user-data-dir=' + PROFILE,'--window-size=1440,900','about:blank'], { stdio: 'ignore' });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch('http://127.0.0.1:'+PORT+'/json/list')).json(); const p=l.find(t=>t.type==='page'); if(p&&p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error('no devtools'); }
const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); const problems = []; const shots = []; const results = [];
ws.onmessage = (ev) => { const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); return; }
  if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') problems.push('console: ' + m.params.args.map(a=>a.value||a.description||a.type).join(' '));
  if (m.method === 'Runtime.exceptionThrown') problems.push('exception: ' + (m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text));
};
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evl = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
const shot = async (name) => { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(OUT, name + '.png'), Buffer.from(r.data, 'base64')); shots.push(name); };
const check = (name, ok, extra) => { results.push([name, !!ok]); console.log((ok ? 'PASS' : 'FAIL') + '  ' + name + (extra ? '  :: ' + extra : '')); };
// 轮询等页面就绪（冷启动 + 懒加载模块 + 首次 API 都慢，固定 sleep 不可靠）
const waitFor = async (expression, times = 40) => {
  for (let i = 0; i < times; i++) {
    try { if (await evl(expression)) return true; } catch (e) { /* 页面未就绪时求值可能抛错，继续等 */ }
    await sleep(500);
  }
  return false;
};
const delPurge = async (deckId) => {
  const st = await evl("fetch('/api/decks/" + deckId + "', {method:'DELETE'}).then(r=>r.status)");
  const pg = await evl("fetch('/api/trash/purge', {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({type:'deck',id:'" + deckId + "'})}).then(r=>r.json()).then(j=>!!j.ok)");
  return st === 200 && pg === true;
};
function readZip(buf) {
  let eocd = -1;
  for (let i = buf.length - 22; i >= 0 && i >= buf.length - 22 - 65557; i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) { eocd = i; break; }
  }
  if (eocd < 0) throw new Error('zip: EOCD 缺失');
  const count = buf.readUInt16LE(eocd + 10);
  let off = buf.readUInt32LE(eocd + 16);
  const entries = {};
  for (let n = 0; n < count; n++) {
    if (buf.readUInt32LE(off) !== 0x02014b50) throw new Error('zip: 中央目录损坏');
    const method = buf.readUInt16LE(off + 10);
    const csize = buf.readUInt32LE(off + 20);
    const nlen = buf.readUInt16LE(off + 28);
    const elen = buf.readUInt16LE(off + 30);
    const clen = buf.readUInt16LE(off + 32);
    const lho = buf.readUInt32LE(off + 42);
    const name = buf.toString('utf8', off + 46, off + 46 + nlen);
    const lnlen = buf.readUInt16LE(lho + 26);
    const lelen = buf.readUInt16LE(lho + 28);
    const start = lho + 30 + lnlen + lelen;
    entries[name] = method === 0 ? Buffer.from(buf.subarray(start, start + csize)) : inflateRawSync(buf.subarray(start, start + csize));
    off += 46 + nlen + elen + clen;
  }
  return entries;
}
await send('Page.enable'); await send('Runtime.enable');
await send('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: DOWNLOADS, eventsEnabled: false });
await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: 'http://127.0.0.1:' + HTTP + '/#/decks' });
const ready = await waitFor("document.querySelectorAll('.deck-tile').length > 0 || !!document.querySelector('.e-title')");
check('0 卡组库页就绪（有卡组块或空态）', ready);

const statsBefore = await evl("fetch('/api/stats').then(r=>r.json())");
const beforeIds = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>x.id))");
console.log('stats before:', JSON.stringify({ decks: statsBefore.decks }));

// 1) 建临时卡组（名称带时间戳）
const ts = Date.now();
const probeName = 'zip-probe-' + ts;
const created = await evl("fetch('/api/decks', {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'04苏联',allyNation:'05美国',name:'" + probeName + "'})}).then(r=>r.json())");
check('A POST /api/decks 建临时卡组 ' + probeName, !!(created && created.id), created && created.name);

// 2) 页面内 fetch GET /api/export/decks → Node 解 zip 断言
const exp = await evl("(async () => { const r = await fetch('/api/export/decks'); const ct = r.headers.get('content-type') || ''; const buf = new Uint8Array(await r.arrayBuffer()); let s = ''; for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000)); return { status: r.status, ct: ct, size: buf.length, magic: [buf[0], buf[1]], b64: btoa(s) }; })()");
check('B 导出 200 + content-type zip', exp.status === 200 && exp.ct.indexOf('application/zip') === 0, 'status=' + exp.status + ' ct=' + exp.ct + ' size=' + exp.size);
check('C PK 头 (50 4B)', exp.magic[0] === 0x50 && exp.magic[1] === 0x4b, String(exp.magic));
let entries = null, manifest = null, deckEntries = null;
try {
  entries = readZip(Buffer.from(exp.b64, 'base64'));
  manifest = JSON.parse(entries['manifest.json'].toString('utf8'));
  deckEntries = JSON.parse(entries['decks.json'].toString('utf8'));
} catch (e) { problems.push('zip parse: ' + e.message); }
check('D 包内 manifest.json / decks.json / README.md 齐全', !!(entries && entries['manifest.json'] && entries['decks.json'] && entries['README.md']), entries ? Object.keys(entries).join(',') : 'parse failed');
check('E manifest kind=decks 且 count 与 decks.json 一致', !!(manifest && manifest.kind === 'decks' && Array.isArray(deckEntries) && deckEntries.length === manifest.count && deckEntries.length > 0), manifest ? ('kind=' + manifest.kind + ' count=' + manifest.count + ' skipped=' + (manifest.skipped || []).length) : 'no manifest');
check('F README 含「卡兹大陆 · 卡组库」', !!(entries && entries['README.md'].toString('utf8').indexOf('卡兹大陆 · 卡组库') >= 0));
check('G decks.json 每条带 code', !!(deckEntries && deckEntries.every((d) => typeof d.code === 'string' && d.code.length > 0)));

// 3) DELETE + purge 临时卡组
check('H 临时卡组 DELETE+purge', await delPurge(created.id));

// 4a) UI：快捷栏「卡组库压缩包·导出」按钮
const btnExport = await evl("!!document.querySelector('[data-pack=\"decks-export\"]')");
check('I 快捷栏导出按钮存在（无 data-soon）', btnExport);
if (btnExport) {
  await evl("document.querySelector('[data-pack=\"decks-export\"]').click()");
  await sleep(1500);
  let landed = null;
  for (let i = 0; i < 10; i++) {
    try { landed = readdirSync(DOWNLOADS).filter((f) => f.endsWith('.zip')); } catch (e) { landed = null; }
    if (landed && landed.length) break;
    await sleep(500);
  }
  console.log('   headless 落盘（不强求）: ' + (landed && landed.length ? landed.join(',') : '未捕获，跳过'));
}
await shot('48-decks-zip-export');

// 4b) UI：导入按钮 → file input + DataTransfer 塞第 2 步的 zip
const setInput = await evl("(async () => { const bin = atob('" + exp.b64 + "'); const bytes = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i); const dt = new DataTransfer(); dt.items.add(new File([bytes], 'probe-decks.zip', { type: 'application/zip' })); const input = document.querySelector('#decksPackFile'); if (!input) return { ok: false, why: 'no #decksPackFile' }; input.files = dt.files; input.dispatchEvent(new Event('change', { bubbles: true })); return { ok: true }; })()");
check('J zip 塞进隐藏 file input 并派发 change', setInput.ok, setInput.why || '');
let toastText = '';
for (let i = 0; i < 30; i++) {
  await sleep(400);
  toastText = await evl("[...document.querySelectorAll('.toast .t-msg')].map(n=>n.textContent).join(' | ')");
  if (/已导入/.test(toastText || '')) break;
}
const m = /已导入 (\d+) 套卡组/.exec(toastText || '');
check('K 成功报告 toast 出现（已导入 N 套卡组）', !!m, toastText.slice(0, 160));
const modalTitle = await evl("document.querySelector('.modal-head h2') ? document.querySelector('.modal-head h2').textContent : ''");
console.log('   导入报告弹窗: ' + (modalTitle || '无（无跳过/失败条目时只 toast）'));
if (modalTitle) {
  const report = await evl("[...document.querySelectorAll('.modal .menu-title, .modal .trash-row')].map(n=>n.textContent.trim()).join(' ; ')");
  console.log('   报告内容: ' + report.slice(0, 300));
  await evl("document.querySelector('.modal-backdrop .iconbtn').click()");
  await sleep(400);
}
await shot('49-decks-zip-import');

// 5) 清理：导入产生的卡组（与开头快照取差集）全部 DELETE+purge
const afterIds = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>x.id))");
const beforeSet = {}; for (const bid of beforeIds) beforeSet[bid] = 1;
const newIds = afterIds.filter((x) => !beforeSet[x]);
let cleaned = 0;
for (const nid of newIds) { if (await delPurge(nid)) cleaned++; }
check('L 导入产物清理（DELETE+purge）', cleaned === newIds.length, cleaned + '/' + newIds.length);
const leftover = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.filter(x=>x.id!=='" + created.id + "' && x.name.indexOf('zip-probe-')===0).map(x=>x.name))");
check('M 无 zip-probe 残留（临时与导入改名产物）', leftover.length === 0, leftover.join(','));

const statsAfter = await evl("fetch('/api/stats').then(r=>r.json())");
console.log('stats before/after:', JSON.stringify({ decksBefore: statsBefore.decks, decksAfter: statsAfter.decks }));

const passed = results.filter((r) => r[1]).length;
for (const [name, ok] of results) if (!ok) console.log('FAILED: ' + name);
console.log('summary: ' + passed + '/' + results.length + ' passed');
console.log(problems.length ? 'PROBLEMS:\n' + problems.join('\n') : 'no console errors');
console.log('shots:', shots.join(','));
ws.close(); child.kill(); process.exit(passed === results.length && problems.length === 0 ? 0 : 1);

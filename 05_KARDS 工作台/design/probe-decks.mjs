import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, 'app-shots');
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const PORT = 9450 + Math.floor(Math.random() * 40);
const PROFILE = join(tmpdir(), 'kz-p4probe-' + Date.now());
mkdirSync(PROFILE, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ['--headless=new','--disable-gpu','--hide-scrollbars','--no-first-run','--remote-debugging-port=' + PORT,'--user-data-dir=' + PROFILE,'--window-size=1440,900','about:blank'], { stdio: 'ignore' });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch('http://127.0.0.1:'+PORT+'/json/list')).json(); const p=l.find(t=>t.type==='page'); if(p&&p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error('no devtools'); }
const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); const problems = []; const shots = [];
ws.onmessage = (ev) => { const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); return; }
  if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') problems.push('console: ' + m.params.args.map(a=>a.value||a.description||a.type).join(' '));
  if (m.method === 'Runtime.exceptionThrown') problems.push('exception: ' + (m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text));
};
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evl = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
const shot = async (name) => { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(OUT, name + '.png'), Buffer.from(r.data, 'base64')); shots.push(name); };
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: 'http://127.0.0.1:8787/#/decks' });
await sleep(1800);
console.log('A empty:', JSON.stringify(await evl("({ tiles: document.querySelectorAll('.deck-tile').length, empty: document.querySelector('.e-title')?.textContent })")));
// 快照：本次运行开始前已存在的卡组 id 与高亮态，清理时只动差集，绝不动用户数据
const beforeIds = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>x.id))");
const beforeHl = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>({id:x.id,h:x.highlighted})))");
await evl("document.querySelector('#btnNewDeck').click()"); await sleep(1300);
console.log('B new:', JSON.stringify(await evl("({ cells: document.querySelectorAll('.dn-nation').length, disabled: [...document.querySelectorAll('.dn-nation')].filter(e=>e.disabled).length, create: document.querySelector('#dnCreate').disabled })")));
await shot('38-deck-new-initial');
await evl("document.querySelector('.dn-nation[data-nation=\"04苏联\"]').click()"); await sleep(700);
console.log('C main:', JSON.stringify(await evl("({ disabled: [...document.querySelectorAll('.dn-nation')].filter(e=>e.disabled).length, create: document.querySelector('#dnCreate').disabled, badge: document.querySelector('.dn-badge')?.textContent, hq: document.querySelector('#dnHq')?.textContent })")));
await evl("document.querySelector('.dn-nation[data-nation=\"05美国\"]').click()"); await sleep(700);
console.log('D ally:', JSON.stringify(await evl("({ create: document.querySelector('#dnCreate').disabled, name: document.querySelector('#dnName')?.textContent, hint: document.querySelector('#dnHint')?.textContent })")));
await shot('38-deck-new-ready');
await evl("document.querySelector('#dnCreate').click()"); await sleep(2200);
const deckId = await evl("location.hash.split('/')[2]");
console.log('E editor:', deckId, JSON.stringify(await evl("({ cand: document.querySelectorAll('.cand').length, status: document.querySelector('#statusText')?.textContent })")));
await evl("document.querySelector('.cand .cand-plus').click()"); await sleep(1300);
await evl("document.querySelector('.cand .cand-plus').click()"); await sleep(1300);
const saved = await evl("fetch('/api/decks/' + location.hash.split('/')[2]).then(r=>r.json()).then(d=>({counts:d.counts, name:d.name, cards:d.cards.length}))");
console.log('F autosave:', JSON.stringify(saved));
await evl("(()=>{const n=document.querySelector('#edName'); n.value='测试卡组 A'; n.dispatchEvent(new Event('change')); return 1;})()"); await sleep(1200);
const renamed = await evl("fetch('/api/decks/' + location.hash.split('/')[2]).then(r=>r.json()).then(d=>d.name)");
console.log('G rename:', renamed);
await evl("document.querySelector('#edUndo').click()"); await sleep(1300);
const undone = await evl("fetch('/api/decks/' + location.hash.split('/')[2]).then(r=>r.json()).then(d=>({counts:d.counts, name:d.name}))");
console.log('H undo:', JSON.stringify(undone));
await shot('39-editor-filled');
await evl("document.querySelector('#btnSaveExit').click()"); await sleep(1800);
console.log('I decks:', JSON.stringify(await evl("({ hash: location.hash, tiles: document.querySelectorAll('.deck-tile').length })")));
await evl("document.querySelectorAll('.deck-tile')[1].click()"); await sleep(500);
console.log('J data panel:', JSON.stringify(await evl("({ buttons: [...document.querySelectorAll('.dp-btn span:last-child')].map(n=>n.textContent), title: document.querySelector('.dp-title')?.textContent })")));
await shot('40-decks-data');
await evl("document.querySelector('.dp-highlight').click()"); await sleep(1200);
const hl = await evl("fetch('/api/decks/' + location.hash.split('/')[2] || '').then(r=>r.json()).catch(()=>null)");
console.log('K highlight fetch(ignore):', hl ? 'ok' : 'na');
const highlighted = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>({name:x.name,h:x.highlighted,total:x.totalWithHq})))");
console.log('L decks after highlight:', JSON.stringify(highlighted));
await evl("document.querySelector('.dp-clone').click()"); await sleep(1300);
console.log('M clone:', JSON.stringify(await evl("({ tiles: document.querySelectorAll('.deck-tile').length })")));
const code = await evl("fetch('/api/decks/' + location.hash.split('/')[2]).then(r=>r.json()).then(d=>d.code)");
console.log('N code:', code);
await evl("document.querySelector('#btnImportDeck').click()"); await sleep(600);
await evl("(()=>{const t=document.querySelector('.import-textarea'); t.value='" + code + "'; return 1;})()");
await evl("document.querySelector('.modal-foot .btn.primary').click()"); await sleep(1800);
console.log('O import result:', JSON.stringify(await evl("({ hash: location.hash, title: document.querySelector('.dp-title')?.textContent, body: document.body.innerText.slice(0,60) })")));
await shot('41-import-success');
// cleanup: 删除本次新建/导入/克隆的卡组（快照差集），并把被动过的高亮恢复原值
const afterIds = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>x.id))");
const beforeSet = {}; for (const id of beforeIds) beforeSet[id] = 1;
const created = afterIds.filter(id => !beforeSet[id]);
for (const did of created) { await evl("fetch('/api/decks/' + '" + did + "', {method:'DELETE'}).then(r=>r.status)"); }
let hlFixed = 0;
for (const d of beforeHl) {
  const now = await evl("fetch('/api/decks/' + '" + d.id + "').then(r=>r.json()).then(x=>x.highlighted).catch(()=>null)");
  if (now !== null && !!now !== !!d.h) {
    await evl("fetch('/api/decks/' + '" + d.id + "', {method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify({highlighted:" + (d.h ? "true" : "false") + "})}).then(r=>r.status)");
    hlFixed++;
  }
}
console.log('P cleanup created:', created.length, 'highlight-restored:', hlFixed);
console.log(problems.length ? 'PROBLEMS:\n' + problems.join('\n') : 'no console errors');
console.log('shots:', shots.join(','));
ws.close(); child.kill(); process.exit(0);
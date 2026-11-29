import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, 'app-shots');
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const PORT = 9490 + Math.floor(Math.random() * 30);
const PROFILE = join(tmpdir(), 'kz-p4imp-' + Date.now());
mkdirSync(PROFILE, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, ['--headless=new','--disable-gpu','--hide-scrollbars','--no-first-run','--remote-debugging-port=' + PORT,'--user-data-dir=' + PROFILE,'--window-size=1440,900','about:blank'], { stdio: 'ignore' });
async function wsUrl(){ for(let i=0;i<100;i++){ try{ const l=await (await fetch('http://127.0.0.1:'+PORT+'/json/list')).json(); const p=l.find(t=>t.type==='page'); if(p&&p.webSocketDebuggerUrl) return p.webSocketDebuggerUrl; }catch(e){} await sleep(250);} throw new Error('no devtools'); }
const ws = new WebSocket(await wsUrl()); await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); const problems = [];
ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); return; } if (m.method === 'Runtime.exceptionThrown') problems.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text); };
const send = (method, params={}) => new Promise((resolve,reject)=>{ const mid=++id; pending.set(mid,{resolve,reject}); ws.send(JSON.stringify({id:mid,method,params})); });
const evl = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
const shot = async (name) => { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(OUT, name + '.png'), Buffer.from(r.data, 'base64')); };
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: 'http://127.0.0.1:8787/#/decks' }); await sleep(1500);
// create deck with cards via API
const created = await evl("fetch('/api/decks',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'04苏联',allyNation:'05美国'})}).then(r=>r.json())");
const did = created.id;
await evl("fetch('/api/decks/'+ '" + did + "',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify({name:'导入测试',cards:[{cardId:'war_production',count:3},{cardId:'kv1_1939',count:2}]})}).then(r=>r.json())");
await send('Page.reload'); await sleep(1600);
console.log('tiles:', await evl("document.querySelectorAll('.deck-tile').length"));
await evl("document.querySelectorAll('.deck-tile')[1].click()"); await sleep(400);
// highlight
await evl("document.querySelector('.dp-highlight').click()"); await sleep(900);
console.log('highlight:', JSON.stringify(await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.find(x=>x.id==='" + did + "')?.highlighted)")));
await shot('42-decks-highlight');
// export code via api then import modal
const code = await evl("fetch('/api/decks/'+ '" + did + "' +'/export?format=code').then(r=>r.json()).then(d=>d.content)");
console.log('code:', code);
await evl("document.querySelector('#btnImportDeck').click()"); await sleep(500);
await evl("(()=>{const t=document.querySelector('.import-textarea'); t.value='" + code + "'; return 1;})()");
await evl("document.querySelector('.modal-foot .btn.primary').click()"); await sleep(2000);
console.log('import:', JSON.stringify(await evl("({hash:location.hash, name:document.querySelector('#edName')?.value, rows:document.querySelectorAll('.ov-row').length})")));
await shot('43-imported-editor');
// save exit then delete confirm
await evl("document.querySelector('#btnSaveExit').click()"); await sleep(1600);
await evl("document.querySelectorAll('.deck-tile')[1].click()"); await sleep(400);
await evl("document.querySelector('.dp-delete').click()"); await sleep(500);
console.log('confirm:', JSON.stringify(await evl("({title:document.querySelector('.modal h2')?.textContent, msg:document.querySelector('.confirm-body')?.textContent})")));
await shot('44-delete-confirm');
await evl("document.querySelector('.modal-foot .btn:last-child').click()"); await sleep(900);
// filters
await evl("document.querySelector('[data-main=\"04苏联\"]').click()"); await sleep(900);
console.log('filters:', JSON.stringify(await evl("({main:document.querySelector('[data-main=\"04苏联\"]')?.classList.contains('on'), allyDisabled:document.querySelector('[data-ally=\"04苏联\"]')?.disabled, tiles:document.querySelectorAll('.deck-tile').length})")));
await shot('45-decks-filter');
// cleanup all decks
const ids = await evl("fetch('/api/decks').then(r=>r.json()).then(d=>d.items.map(x=>x.id))");
for (const did2 of ids) await evl("fetch('/api/decks/'+ '" + did2 + "',{method:'DELETE'}).then(r=>r.status)");
console.log('cleanup', ids.length);
console.log(problems.length ? 'PROBLEMS:\n' + problems.join('\n') : 'no console errors');
ws.close(); child.kill(); process.exit(0);
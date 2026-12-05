import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9791; const PROFILE=join(tmpdir(),"kz-p6ui-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const child=spawn(EDGE,["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port="+PORT,"--user-data-dir="+PROFILE,"--window-size=1440,900","about:blank"],{stdio:"ignore"});
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch("http://127.0.0.1:"+PORT+"/json/list")).json();const p=l.find(t=>t.type==="page");if(p&&p.webSocketDebuggerUrl)return p.webSocketDebuggerUrl;}catch(e){}await sleep(250);}throw new Error("no devtools");}
const ws=new WebSocket(await wsUrl());await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pending=new Map();const problems=[];const results=[];
ws.onmessage=(ev)=>{const m=JSON.parse(ev.data);if(m.id&&pending.has(m.id)){const p=pending.get(m.id);pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);return;}if(m.method==="Runtime.exceptionThrown")problems.push(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text);if(m.method==="Runtime.consoleAPICalled"&&m.params.type==="error")problems.push("console:"+m.params.args.map(a=>a.value||a.description||a.type).join(" "));};
const send=(method,params={})=>new Promise((resolve,reject)=>{const mid=++id;pending.set(mid,{resolve,reject});ws.send(JSON.stringify({id:mid,method,params}));});
const evl=async(expression)=>{const r=await send("Runtime.evaluate",{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
const check=(n,ok,x)=>results.push((ok?"PASS ":"FAIL ")+n+" :: "+JSON.stringify(x));
await send("Page.enable");await send("Runtime.enable");await send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/decks"});await sleep(1800);
// 自备卡组：找不到历史「P6」卡组就自建演示卡组（复制若干官方卡），finally 里删除，不依赖用户数据
const demo=await evl("(async()=>{const t=[...document.querySelectorAll('.deck-tile')].find(x=>x.textContent.includes('P6')); if(t){t.click(); return {made:false};} const r=await fetch('/api/decks',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'04苏联',allyNation:'05美国'})}).then(x=>x.json()); const items=(await fetch('/api/decks').then(x=>x.json())).items; const src=items.find(x=>x.id!==r.id); const d=src?await fetch('/api/decks/'+src.id).then(x=>x.json()):{cards:[]}; const ids=(d.cards||[]).slice(0,6).map(c=>c.cardId); for(const cid of ids){ await fetch('/api/decks/'+r.id+'/cards',{method:'PATCH',headers:{'Content-Type':'application/json'},body:JSON.stringify({cardId:cid,count:2})}); } return {made:true,id:r.id,cards:ids.length};})()");
await sleep(900);
if (demo.made) {
  // 创建是走 API 的，当前列表 DOM 是旧的：绕行首页强制重渲染列表
  await evl("location.hash='#/home'; 1"); await sleep(800);
  await evl("location.hash='#/decks'; 1"); await sleep(1500);
  await evl("(()=>{const t=[...document.querySelectorAll('.deck-tile')].find(x=>x.dataset.id==='"+demo.id+"'); if(t)t.click(); return !!t;})()"); await sleep(700);
}
try {
await evl("document.querySelector('.dp-data').click()"); await sleep(3500);
// 目标牌：页面会自动预选一部分；只补点未选中的，直到选中数 ≥2，避免把预选点反
await evl("(()=>{const chips=[...document.querySelectorAll('.an-card')]; let on=chips.filter(c=>c.classList.contains('on')).length; for(const c of chips){ if(on>=2)break; if(!c.classList.contains('on')){c.click(); on++;} } return on;})()"); await sleep(2500);
const pageState=await evl("({analysis:!!document.querySelector('.analysis-page'),groups:document.querySelectorAll('#anParams .an-group h3').length,deck:document.querySelector('#anDeckName')?.textContent,targets:document.querySelectorAll('.an-card.on').length,cards:document.querySelectorAll('#anChartGrid .an-chart-card').length,kpi:document.querySelectorAll('#anKpi .an-kpi-item').length,tstar:document.querySelectorAll('.chart-tstar').length,status:document.querySelector('#anStatus')?.textContent})");
check("P6 页面加载", pageState.analysis&&pageState.deck&&pageState.targets>=1, pageState);
check("参数 1–8 节与图表", pageState.groups===8&&pageState.cards===12, pageState);
check("KPI 与 x=t* 竖线", pageState.kpi>=8&&pageState.tstar>=1, pageState);
// chart overlay
await evl("document.querySelector('.an-chart-card').click()"); await sleep(400);
const overlay=await evl("({hidden:document.querySelector('#anOverlay').hidden,title:document.querySelector('#anOverlayTitle').textContent})");
check("点击图表放大", overlay.hidden===false&&overlay.title.includes("S_t"), overlay);
// t* input in overlay
await evl("(()=>{const i=document.querySelector('#anOverlayT');i.value=6;i.dispatchEvent(new Event('change'));return 1;})()");await sleep(2200);
const after=await evl("({tstar:document.querySelectorAll('#anOverlay .chart-tstar').length,status:document.querySelector('#anStatus').textContent})");
check("放大后改 t* 重算", after.tstar>=1, after);
await evl("document.querySelector('#anOverlayClose').click()");await sleep(300);
const shot=await send("Page.captureScreenshot",{format:"png"});mkdirSync(join(process.cwd(),"design","app-shots"),{recursive:true});writeFileSync(join(process.cwd(),"design","app-shots","52-analysis.png"),Buffer.from(shot.data,"base64"));
} finally {
if (demo.made) { await evl("fetch('/api/decks/' + '"+demo.id+"', {method:'DELETE'}).then(r=>r.status).catch(e=>0)"); console.log("cleanup demo deck:", demo.id); }
}
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
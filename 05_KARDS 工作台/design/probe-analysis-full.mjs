import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9801; const PROFILE=join(tmpdir(),"kz-p6full-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/decks"});await sleep(1600);
// 自备卡组：找不到历史「P6」卡组就自建演示卡组（复制若干官方卡），结束时删除
const demo=await evl("(async()=>{const t=[...document.querySelectorAll('.deck-tile')].find(x=>x.textContent.includes('P6')); if(t){t.click(); return {made:false};} const r=await fetch('/api/decks',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'04苏联',allyNation:'05美国'})}).then(x=>x.json()); const items=(await fetch('/api/decks').then(x=>x.json())).items; const src=items.find(x=>x.id!==r.id); if(!src){ await fetch('/api/decks/'+r.id,{method:'DELETE'}); return {made:false,empty:true}; } const d=await fetch('/api/decks/'+src.id).then(x=>x.json()); const ids=(d.cards||[]).slice(0,6).map(c=>c.cardId); for(const cid of ids){ await fetch('/api/decks/'+r.id+'/cards',{method:'PATCH',headers:{'Content-Type':'application/json'},body:JSON.stringify({cardId:cid,count:2})}); } return {made:true,id:r.id};})()");
if (demo.empty) { console.log("需要卡组库中已有至少一套卡组作为数据源（当前为空）"); process.exit(1); }
await sleep(700);
if (demo.made) {
  await evl("location.hash='#/home'; 1"); await sleep(800);
  await evl("location.hash='#/decks'; 1"); await sleep(1400);
  await evl("(()=>{const t=[...document.querySelectorAll('.deck-tile')].find(x=>x.dataset.id==='"+demo.id+"'); if(t)t.click(); return !!t;})()"); await sleep(600);
}
try {
await evl("document.querySelector('.dp-data').click()");await sleep(3200);
const before=await evl("({targets:document.querySelectorAll('.an-card.on').length,rows:document.querySelectorAll('.an-target-row').length})");
await evl("(()=>{const b=document.querySelector('.an-card:not(.on)');if(b)b.click();return 1;})()");await sleep(2800);
const after=await evl("({targets:document.querySelectorAll('.an-card.on').length,rows:document.querySelectorAll('.an-target-row').length,kpi:document.querySelectorAll('#anKpi .an-kpi-item').length,status:document.querySelector('#anStatus').textContent})");
check("点第二张卡自动加入并重算", after.targets>=2&&after.rows>=2&&after.kpi>0, after);
// c_i edit
await evl("(()=>{const i=document.querySelector('[data-target-c]');if(i){i.value=2;i.dispatchEvent(new Event('change'));}return 1;})()");await sleep(2200);
const cval=await evl("document.querySelector('[data-target-c]').value");
check("c_i 可修改并重算", cval==="2", {cval});
// retrieval toggle
await evl("(()=>{const x=document.querySelector('[data-param=retrievalEnabled]');if(x)x.click();return 1;})()");await sleep(3000);
const ret=await evl("({checked:document.querySelector('[data-param=retrievalEnabled]')?.checked,cards:document.querySelectorAll('#anChartGrid .an-chart-card').length,lines:document.querySelectorAll('#anChartGrid .chart-svg polyline').length})");
check("检索开关可开启并重算", ret.checked===true&&ret.cards===12, ret);
// routes toggle
await evl("(()=>{const x=document.querySelector('[data-param=routesEnabled]');if(x)x.click();return 1;})()");await sleep(3500);
const routes=await evl("({checked:document.querySelector('[data-param=routesEnabled]')?.checked,routeRows:document.querySelectorAll('.an-route').length,cards:document.querySelectorAll('#anChartGrid .an-chart-card').length})");
check("多路线开关可开启并显示路线", routes.checked===true&&routes.routeRows>=1, routes);
// persistence: reload analysis? navigate away/back via deck library data
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/decks"});await sleep(1200);
await evl(demo.made
  ? "(()=>{const t=[...document.querySelectorAll('.deck-tile')].find(x=>x.dataset.id==='" + demo.id + "'); if(t)t.click(); return !!t;})()"
  : "(()=>{const t=[...document.querySelectorAll('.deck-tile')].find(x=>x.textContent.includes('P6'));if(t)t.click();return !!t;})()");await sleep(400);
await evl("document.querySelector('.dp-data').click()");await sleep(2800);
const persisted=await evl("({targets:document.querySelectorAll('.an-card.on').length,ret:document.querySelector('[data-param=retrievalEnabled]')?.checked,routes:document.querySelector('[data-param=routesEnabled]')?.checked})");
check("analysis_states 重开恢复参数", persisted.targets>=2&&persisted.ret===true&&persisted.routes===true, persisted);
// clear
await evl("document.querySelector('#anClear').click()");await sleep(900);
const cleared=await evl("Promise.all([fetch('/api/decks').then(r=>r.json()),Promise.resolve(!!document.querySelector('#anEmpty:not([hidden])'))])");
check("清空导入即时生效且卡组仍在", cleared[1]===true&&cleared[0].items.some(x=>demo.made? x.id===demo.id : x.name.includes('P6')), {empty:cleared[1],decks:cleared[0].total});
} finally {
if (demo.made) {
  await evl("fetch('/api/decks/' + '" + demo.id + "', {method:'DELETE'}).then(r=>r.status).catch(e=>0)");
  console.log("cleanup demo deck:", demo.id);
}
}
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
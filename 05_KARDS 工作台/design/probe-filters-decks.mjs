import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9761; const PROFILE=join(tmpdir(),"kz-deckfilter-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const child=spawn(EDGE,["--headless=new","--disable-gpu","--no-first-run","--remote-debugging-port="+PORT,"--user-data-dir="+PROFILE,"--window-size=1440,900","about:blank"],{stdio:"ignore"});
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch("http://127.0.0.1:"+PORT+"/json/list")).json();const p=l.find(t=>t.type==="page");if(p&&p.webSocketDebuggerUrl)return p.webSocketDebuggerUrl;}catch(e){}await sleep(250);}throw new Error("no devtools");}
const ws=new WebSocket(await wsUrl());await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pending=new Map();const problems=[];const results=[];
ws.onmessage=(ev)=>{const m=JSON.parse(ev.data);if(m.id&&pending.has(m.id)){const p=pending.get(m.id);pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);return;}if(m.method==="Runtime.exceptionThrown")problems.push(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text);if(m.method==="Runtime.consoleAPICalled"&&m.params.type==="error")problems.push("console:"+m.params.args.map(a=>a.value||a.description||a.type).join(" "));};
const send=(method,params={})=>new Promise((resolve,reject)=>{const mid=++id;pending.set(mid,{resolve,reject});ws.send(JSON.stringify({id:mid,method,params}));});
const evl=async(expression)=>{const r=await send("Runtime.evaluate",{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
const check=(n,ok,x)=>results.push((ok?"PASS ":"FAIL ")+n+" :: "+JSON.stringify(x));
await send("Page.enable");await send("Runtime.enable");await send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/decks"});await sleep(1600);
const active=await evl("fetch('/api/decks',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'04苏联',allyNation:'05美国',name:'现役卡组'})}).then(r=>r.json())");
const reserve=await evl("fetch('/api/decks',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({mode:'official',mainNation:'01德国',allyNation:'02英国',name:'预备卡组'})}).then(r=>r.json())");
await evl("fetch('/api/decks/'+ '"+active.id+"' +'/cards',{method:'PATCH',headers:{'Content-Type':'application/json'},body:JSON.stringify({cardId:'kv1_1939',count:1})}).then(r=>r.status)");
await evl("fetch('/api/decks/'+ '"+reserve.id+"' +'/cards',{method:'PATCH',headers:{'Content-Type':'application/json'},body:JSON.stringify({cardId:'war_production',count:1})}).then(r=>r.status)");
await send("Page.reload");await sleep(1800);
const base=await evl("({tiles:document.querySelectorAll('.deck-tile').length,inverse:!!document.querySelector('#deckInverse'),pools:!!document.querySelector('#deckPools')})");
check("卡组库卡池/反选控件", base.pools&&base.inverse, base);
await evl("document.querySelector('[data-pool=\"活跃\"]').click()"); await sleep(900);
const activeCount=await evl("document.querySelectorAll('.deck-tile:not(.deck-new-tile)').length");
await evl("document.querySelector('[data-pool=\"活跃\"]').click()"); await sleep(600);
await evl("document.querySelector('[data-pool=\"预备\"]').click()"); await sleep(900);
const reserveCount=await evl("document.querySelectorAll('.deck-tile:not(.deck-new-tile)').length");
await evl("document.querySelector('#deckInverse').click()"); await sleep(900);
const inverseNames=await evl("[...document.querySelectorAll('.deck-tile:not(.deck-new-tile) .dt-name')].map(n=>n.textContent)");
const inverseCount=inverseNames.length;
check("卡组库卡池筛选与反选", activeCount===1&&reserveCount===1&&inverseNames.includes("现役卡组")&&!inverseNames.includes("预备卡组"), {activeCount,reserveCount,inverseNames});
// 编辑器
await evl("location.hash='#/decks/'+ '"+active.id+"' +'/edit'"); await sleep(2200);
const ed=await evl("({pool:!![...document.querySelectorAll('.fgroup .fg-title')].find(n=>n.textContent==='卡池'),inverse:!!document.querySelector('#edInverse'),cands:document.querySelectorAll('.cand').length})");
check("编辑器卡池/反选控件", ed.pool&&ed.inverse, ed);
const beforeCand=ed.cands;
await evl("(()=>{const g=[...document.querySelectorAll('.fgroup')].find(x=>x.querySelector('.fg-title')?.textContent==='卡池');const b=g&&[...g.querySelectorAll('.fchip')].find(x=>x.textContent.includes('预备'));if(b)b.click();return 1;})()"); await sleep(500);
const poolCand=await evl("document.querySelectorAll('.cand').length");
await evl("document.querySelector('#edInverse').click()"); await sleep(500);
const invCand=await evl("document.querySelectorAll('.cand').length");
check("编辑器反选生效", poolCand<beforeCand && invCand>poolCand, {beforeCand,poolCand,invCand});
// cleanup
for (const d of [active,reserve]) { await evl("fetch('/api/decks/'+ '"+d.id+"' +'/purge',{method:'DELETE'}).then(r=>r.status)"); }
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
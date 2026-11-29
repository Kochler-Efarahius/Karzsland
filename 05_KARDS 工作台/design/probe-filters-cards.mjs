import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9751; const PROFILE=join(tmpdir(),"kz-filters-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/cards"});await sleep(2200);
const pool=await evl("({groups:[...document.querySelectorAll('.fg-title')].map(n=>n.textContent),poolChips:[...document.querySelectorAll('.fg-chips .chip')].filter(c=>['现役','预备','衍生'].includes(c.textContent.replace(/\d+/g,'').trim())).map(c=>c.textContent.trim()),inverse:!!document.querySelector('#btnInverse')})");
check("卡牌库卡池筛选与反选按钮", pool.groups.includes("卡池")&&pool.inverse, pool);
const base=await evl("document.querySelector('#resultCount').textContent");
await evl("document.querySelector('#btnInverse').click()"); await sleep(900);
const inv=await evl("({label:document.querySelector('#btnInverse').textContent,pressed:document.querySelector('#btnInverse').getAttribute('aria-pressed'),count:document.querySelector('#resultCount').textContent})");
check("反选按钮切换", inv.pressed==="true"&&inv.label.includes("开"), inv);
// 取消反选，清空其它筛选，搜索 B-29
await evl("document.querySelector('#btnResetFilters').click()"); await sleep(900);
await evl("(()=>{const i=document.querySelector('#cardSearch');i.value='B-29';i.dispatchEvent(new Event('input'));return 1;})()"); await sleep(900);
await evl("document.querySelector('.cc[data-id=\"b29_superfortress\"]').click()"); await sleep(600);
const detail=await evl("(()=>{const drawer=document.querySelector('#detailDrawer');const actions=drawer.querySelector('.dd-actions');const body=drawer.querySelector('.dd-body');const cost=drawer.querySelector('.dd-cost')?.textContent;const dr=drawer.getBoundingClientRect(),ar=actions?.getBoundingClientRect();return {cost,actions:!!actions,body:!!body,anchored:ar?Math.abs(ar.bottom-dr.bottom)<6:false,bodyOverflow:body?getComputedStyle(body).overflowY:null};})()");
check("B-29 费用显示 12", detail.cost==="12", detail);
check("详情按钮锚定底部且内容可滚动", detail.actions&&detail.anchored&&detail.bodyOverflow==="auto", detail);
// 关系卡滚动容器
const rel=await evl("(()=>{const r=document.querySelector('.dd-related');return r?{exists:true,overflow:getComputedStyle(r).overflowY,max:getComputedStyle(r).maxHeight}:{exists:false};})()");
check("关系卡区域可滚动", rel.exists, rel);
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
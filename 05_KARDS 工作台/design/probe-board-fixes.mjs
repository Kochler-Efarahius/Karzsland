import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9721; const PROFILE=join(tmpdir(),"kz-fix-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/boards"});await sleep(2800);
// H1 delete note -> links/arrows cleaned and after reload
const h1=await evl("(()=>{const s=window.__kzBoard,c=s.canvas;const notes=c.getObjects().filter(o=>o.kind==='note');if(notes.length<2)return {skip:true};c.remove(notes[0]);return {links:c.getObjects().filter(o=>o.kind==='link').length,arrows:c.getObjects().filter(o=>o.kind==='linkArrow').length,notes:c.getObjects().filter(o=>o.kind==='note').length};})()");
await sleep(1000);
check("删除便签后链接/箭头清理", h1.skip || (h1.notes===1&&h1.links===0&&h1.arrows===0), h1);
await send("Page.reload"); await sleep(2600);
const h1r=await evl("({notes:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length,links:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='link').length,arrows:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='linkArrow').length})");
check("刷新后无残留箭头", h1r.links===0&&h1r.arrows===0, h1r);
// M3 saved data URLs relative
await evl("window.__kzBoard.dirty=true;window.__kzBoard.saving=false;null");await sleep(1000);
const m3=await evl("fetch('/api/boards/'+window.__kzBoard.boardId).then(r=>r.json()).then(d=>{const objs=(d.data?.objects||[]);const imgs=objs.filter(o=>o.type==='image').map(o=>o.src);return {imgs};})");
check("白板图片 src 归一为相对路径", m3.imgs.every(s=>typeof s==='string'&&!s.startsWith('http')), m3);
// H2 add note then immediate reload (pagehide flush)
const beforeH2=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length");
await evl("document.querySelector('#noteBtn').click()"); await sleep(350);
await evl("document.querySelector('.note-text').value='即时保存测试'; document.querySelector('.modal-foot .btn.primary').click()");
await sleep(80);
await send("Page.reload"); await sleep(2800);
const afterH2=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length");
check("刷新前 800ms 内编辑不丢", afterH2===beforeH2+1, {beforeH2,afterH2});
// M1 dblclick non-current tab rename target
const tabs=await evl("({count:document.querySelectorAll('.board-tab').length,current:document.querySelector('.board-tab.on')?.dataset.id,second:document.querySelectorAll('.board-tab')[1]?.dataset.id})");
if(tabs.count>1){await evl("document.querySelectorAll('.board-tab')[1].dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))");await sleep(400);const m1=await evl("({val:document.querySelector('.modal input')?.value,secondTitle:document.querySelectorAll('.board-tab')[1]?.innerText.replace('×','').trim()})");check("双击非当前标签重命名目标正确", (m1.val||'')===m1.secondTitle, m1);await evl("document.querySelector('.modal-foot .btn')?.click()");}else check("双击非当前标签重命名目标正确", false, {tabs});
// M2 visible rows
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/"});await sleep(2200);
const m2=await evl("(()=>{const rows=[...document.querySelectorAll('.brick-row')];const hero=document.querySelector('.hero').getBoundingClientRect();const visible=rows.filter(r=>{const b=r.getBoundingClientRect();return b.bottom>hero.top&&b.top<hero.bottom}).length;return {rows:rows.length,visible};})()");
check("砖墙 6 行均有可见部分", m2.rows===6&&m2.visible===6, m2);
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(0);
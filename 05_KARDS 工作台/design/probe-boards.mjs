import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9650; const PROFILE=join(tmpdir(),"kz-board-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const child=spawn(EDGE,["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port="+PORT,"--user-data-dir="+PROFILE,"--window-size=1440,900","about:blank"],{stdio:"ignore"});
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch("http://127.0.0.1:"+PORT+"/json/list")).json();const p=l.find(t=>t.type==="page");if(p&&p.webSocketDebuggerUrl)return p.webSocketDebuggerUrl;}catch(e){}await sleep(250);}throw new Error("no devtools");}
const ws=new WebSocket(await wsUrl());await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pending=new Map();const problems=[];
ws.onmessage=(ev)=>{const m=JSON.parse(ev.data);if(m.id&&pending.has(m.id)){const p=pending.get(m.id);pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);return;}if(m.method==="Runtime.exceptionThrown")problems.push(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text);if(m.method==="Runtime.consoleAPICalled"&&m.params.type==="error")problems.push("console:"+m.params.args.map(a=>a.value||a.description||a.type).join(" "));};
const send=(method,params={})=>new Promise((resolve,reject)=>{const mid=++id;pending.set(mid,{resolve,reject});ws.send(JSON.stringify({id:mid,method,params}));});
const evl=async(expression)=>{const r=await send("Runtime.evaluate",{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
await send("Page.enable");await send("Runtime.enable");await send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/boards"});await sleep(3000);
console.log("load",JSON.stringify(await evl("({page:!!document.querySelector('.boards-page'), canvas:!!document.querySelector('.upper-canvas'), tabs:document.querySelectorAll('.board-tab').length, board:document.querySelector('.board-tab.on span')?.textContent, status:document.querySelector('#statusText')?.textContent, objects:window.__kzBoard?.canvas?.getObjects().length})")));
// create note 1
await evl("document.querySelector('#noteBtn').click()"); await sleep(500);
await evl("document.querySelector('.note-text').value='第一个便签'; document.querySelector('.modal-foot .btn.primary').click()"); await sleep(700);
await evl("document.querySelector('#noteBtn').click()"); await sleep(500);
await evl("document.querySelector('.note-text').value='第二个便签'; document.querySelector('.modal-foot .btn.primary').click()"); await sleep(700);
console.log("notes",JSON.stringify(await evl("({objects:window.__kzBoard.canvas.getObjects().length, notes:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length})")));
// link tool: click two notes via fabric event
await evl("document.querySelector('[data-tool=\"link\"]').click()"); await sleep(300);
const link=await evl("(()=>{const s=window.__kzBoard;const notes=s.canvas.getObjects().filter(o=>o.kind==='note');const c=s.canvas;function clickAt(pt){const el=c.upperCanvasEl;const r=el.getBoundingClientRect();const ev=new MouseEvent('mousedown',{bubbles:true,clientX:r.left+pt.x,clientY:r.top+pt.y});el.dispatchEvent(ev);}const a=notes[0].getCenterPoint(),b=notes[1].getCenterPoint();clickAt(a);clickAt(b);return 1;})()");
await sleep(700);
console.log("links",JSON.stringify(await evl("({objects:window.__kzBoard.canvas.getObjects().length,links:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='link').length})")));
// export
await evl("document.querySelector('#exportBtn').click()"); await sleep(500);
console.log("toast",JSON.stringify(await evl("document.querySelector('.toast, .toasts')?.textContent || document.body.innerText.slice(-80)")));
const data=await evl("fetch('/api/boards?type=eval').then(r=>r.json()).then(d=>d.items.map(b=>({id:b.id,title:b.title,images:b.imageAssets.length})))");
console.log("boards",JSON.stringify(data));
// save then verify data
await evl("window.__kzBoard.saving=false; window.__kzBoard.dirty=true; null");
await new Promise(r=>setTimeout(r,1200));
const bd=await evl("fetch('/api/boards/'+window.__kzBoard.boardId).then(r=>r.json()).then(d=>({objects:d.data?.objects?.length||0,notes:(d.data?.objects||[]).filter(o=>o.kind==='note').length,links:(d.data?.objects||[]).filter(o=>o.kind==='link').length}))");
console.log("saved",JSON.stringify(bd));
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(0);
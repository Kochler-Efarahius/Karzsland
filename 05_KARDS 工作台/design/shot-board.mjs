import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9731; const PROFILE=join(tmpdir(),"kz-shotboard-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const child=spawn(EDGE,["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port="+PORT,"--user-data-dir="+PROFILE,"--window-size=1440,900","about:blank"],{stdio:"ignore"});
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch("http://127.0.0.1:"+PORT+"/json/list")).json();const p=l.find(t=>t.type==="page");if(p&&p.webSocketDebuggerUrl)return p.webSocketDebuggerUrl;}catch(e){}await sleep(250);}throw new Error("no devtools");}
const ws=new WebSocket(await wsUrl());await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pending=new Map();
ws.onmessage=(ev)=>{const m=JSON.parse(ev.data);if(m.id&&pending.has(m.id)){const p=pending.get(m.id);pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);}};
const send=(method,params={})=>new Promise((resolve,reject)=>{const mid=++id;pending.set(mid,{resolve,reject});ws.send(JSON.stringify({id:mid,method,params}));});
const evl=async(expression)=>{const r=await send("Runtime.evaluate",{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
const click=async(x,y)=>{await send("Input.dispatchMouseEvent",{type:"mousePressed",x,y,button:"left",clickCount:1});await send("Input.dispatchMouseEvent",{type:"mouseReleased",x,y,button:"left",clickCount:1});await sleep(160);};
await send("Page.enable");await send("Runtime.enable");await send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/boards"});await sleep(3000);
if (await evl("document.querySelectorAll('.board-tab').length")===0) { await evl("document.querySelector('#boardNew').click()"); await sleep(1200); }
for (const txt of ["起手路线：先手 4 张","核心组合：KV-1 + 战时生产"]) { await evl("document.querySelector('#noteBtn').click()"); await sleep(450); await evl("document.querySelector('.note-text').value='" + txt + "'; document.querySelector('.modal-foot .btn.primary').click()"); await sleep(650); }
await evl("(()=>{const s=window.__kzBoard;const notes=s.canvas.getObjects().filter(o=>o.kind==='note');if(notes[1]){notes[1].set({left:notes[1].left+120});notes[1].setCoords();s.canvas.fire('object:moving',{target:notes[1]});s.canvas.renderAll();}return 1;})()"); await sleep(300);
const pts=await evl("(()=>{const c=window.__kzBoard.canvas,r=c.upperCanvasEl.getBoundingClientRect(),vt=c.viewportTransform;return c.getObjects().filter(o=>o.kind==='note').map(o=>{const p=o.getCenterPoint();return {x:r.left+p.x*vt[0]+vt[4],y:r.top+p.y*vt[3]+vt[5]};});})()");
await evl("document.querySelector('[data-tool=link]').click()"); await sleep(200);
await click(pts[0].x,pts[0].y); await click(pts[1].x,pts[1].y); await sleep(400);
await evl("document.querySelector('[data-tool=card]').click()"); await sleep(700);
await evl("document.querySelector('.card-pick').click()"); await sleep(700);
await evl("(()=>{const s=window.__kzBoard;const card=s.canvas.getObjects().find(o=>o.kind==='card');if(card){card.set({left:70,top:90});card.setCoords();}s.canvas.discardActiveObject();s.canvas.renderAll();return 1;})()");
await evl("document.querySelector('#linkViewBtn').click()"); await evl("document.querySelector('[data-tool=select]').click()"); await sleep(500);
await evl("window.__kzBoard.dirty=true;window.__kzBoard.saving=false;null"); await sleep(1300);
const shot=await send("Page.captureScreenshot",{format:"png"});
writeFileSync(join(process.cwd(),"design","app-shots","48-board.png"),Buffer.from(shot.data,"base64"));
console.log("board objects",await evl("window.__kzBoard.canvas.getObjects().map(o=>o.kind)"));
ws.close();child.kill();process.exit(0);
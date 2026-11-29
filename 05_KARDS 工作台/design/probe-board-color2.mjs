import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9811; const PROFILE=join(tmpdir(),"kz-color2-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
if (await evl("document.querySelectorAll('.board-tab').length")===0) { await evl("document.querySelector('#boardNew').click()"); await sleep(1200); }
const merged=await evl("(()=>{const s=document.querySelector('.color-section'),p=document.querySelector('#colorPanel');return {panelHidden:p.hidden,border:getComputedStyle(s).borderTopWidth,panelBorder:getComputedStyle(p).borderTopWidth,section:!!s};})()");
check("着色按钮与色板共用外框", merged.section&&merged.panelHidden&&merged.border==="1px", merged);
await evl("document.querySelector('#colorToggle').click()");await sleep(200);
await evl("document.querySelector('.color-swatch[data-color=\"#E67E22\"]').click()");await sleep(200);
const panelAfter=await evl("document.querySelector('#colorPanel').hidden");
check("点颜色后色板保持展开", panelAfter===false, {hidden:panelAfter});
// line 1 orange
await evl("document.querySelector('[data-tool=line]').click()");await sleep(200);
const rect=await evl("document.querySelector('.upper-canvas').getBoundingClientRect().toJSON()");
const draw=async(x1,y1,x2,y2)=>{await send("Input.dispatchMouseEvent",{type:"mousePressed",x:rect.left+x1,y:rect.top+y1,button:"left",clickCount:1});await send("Input.dispatchMouseEvent",{type:"mouseMoved",x:rect.left+x2,y:rect.top+y2,button:"left"});await send("Input.dispatchMouseEvent",{type:"mouseReleased",x:rect.left+x2,y:rect.top+y2,button:"left",clickCount:1});await sleep(300);};
await draw(220,160,420,220);
// switch blue and draw line2
await evl("document.querySelector('#colorToggle').click()");await sleep(100);await evl("document.querySelector('.color-swatch[data-color=\"#1E3A8A\"]').click()");await sleep(150);
await evl("document.querySelector('[data-tool=line]').click()");await sleep(150);
await draw(220,260,420,320);
const colors=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='line').map(o=>o.stroke)");
check("连续两次着色可改变新线条颜色", colors.length>=2&&colors[colors.length-2]==="#E67E22"&&colors[colors.length-1]==="#1E3A8A", colors);
// brush path color and recolor
await evl("document.querySelector('#colorToggle').click()");await sleep(100);await evl("document.querySelector('.color-swatch[data-color=\"#00BCD4\"]').click()");await sleep(100);
await evl("document.querySelector('[data-tool=brush]').click()");await sleep(200);
await send("Input.dispatchMouseEvent",{type:"mousePressed",x:rect.left+600,y:rect.top+180,button:"left",clickCount:1});await send("Input.dispatchMouseEvent",{type:"mouseMoved",x:rect.left+660,y:rect.top+220,button:"left"});await send("Input.dispatchMouseEvent",{type:"mouseReleased",x:rect.left+660,y:rect.top+220,button:"left",clickCount:1});await sleep(400);
const brush=await evl("(()=>{const s=window.__kzBoard;const d=s.canvas.getObjects().find(o=>o.kind==='draw');return d?{stroke:d.stroke}:null;})()");
check("画笔笔迹使用着色", brush&&brush.stroke==="#00BCD4", brush);
await evl("(()=>{const s=window.__kzBoard;const d=s.canvas.getObjects().find(o=>o.kind==='draw');s.canvas.setActiveObject(d);s.canvas.renderAll();return 1;})()");await sleep(150);
await evl("document.querySelector('#colorToggle').click()");await sleep(100);await evl("document.querySelector('.color-swatch[data-color=\"#8E44AD\"]').click()");await sleep(300);
const brush2=await evl("window.__kzBoard.canvas.getObjects().find(o=>o.kind==='draw').stroke");
check("选中画笔笔迹可改色", brush2==="#8E44AD", {brush2});
// select first line and recolor red
await evl("(()=>{const s=window.__kzBoard;const l=s.canvas.getObjects().filter(o=>o.kind==='line')[0];s.canvas.setActiveObject(l);s.canvas.renderAll();return 1;})()");await sleep(200);
await evl("document.querySelector('#colorToggle').click()");await sleep(100);await evl("document.querySelector('.color-swatch[data-color=\"#B71C1C\"]').click()");await sleep(300);
const first=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='line')[0].stroke");
check("选中已有对象可改颜色", first==="#B71C1C", {first});
// note frame color uses red after selection? set orange then add note
await evl("document.querySelector('.color-swatch[data-color=\"#E67E22\"]').click()");await sleep(100);
await evl("document.querySelector('#noteBtn').click()");await sleep(300);
await evl("(()=>{const t=document.querySelector('.note-text');t.value='颜色测试';t.dispatchEvent(new Event('input'));return 1;})()");
await evl("document.querySelector('.modal-foot .btn.primary').click()");await sleep(500);
const note=await evl("(()=>{const n=window.__kzBoard.canvas.getObjects().find(o=>o.kind==='note');return {stroke:n.stroke,frame:n.frameColor,child:n._objects[0].stroke};})()");
check("便签框体随色", note.stroke==="#E67E22"&&note.frame==="#E67E22"&&note.child==="#E67E22", note);
await sleep(1400);
await send("Page.reload");
await sleep(2600);
const reloaded=await evl("(()=>{const n=window.__kzBoard.canvas.getObjects().find(o=>o.kind==='note');return n?{frame:n.frameColor,stroke:n.stroke}:null;})()");
check("重开白板便签框色不丢失", reloaded&&reloaded.frame==="#E67E22"&&reloaded.stroke==="#E67E22", reloaded);
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
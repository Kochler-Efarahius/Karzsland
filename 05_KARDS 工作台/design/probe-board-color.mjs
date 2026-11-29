import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9741; const PROFILE=join(tmpdir(),"kz-color-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/boards"});await sleep(2800);
if (await evl("document.querySelectorAll('.board-tab').length")===0) { await evl("document.querySelector('#boardNew').click()"); await sleep(1200); }
const chrome=await evl("({color:!!document.querySelector('.color-section'),undo:!!document.querySelector('#undoBtn'),redo:!!document.querySelector('#redoBtn'),note:!!document.querySelector('#noteBtn')})");
check("着色区与撤销/前进按钮存在", chrome.color&&chrome.undo&&chrome.redo, chrome);
await evl("document.querySelector('#colorToggle').click()"); await sleep(200);
await evl("document.querySelector('.color-swatch[data-color=\"#E67E22\"]').click()"); await sleep(200);
const color=await evl("window.__kzBoard.drawColor");
check("选择橙色", color==="#E67E22", {color});
// 便签预览 + 框体色
await evl("document.querySelector('#noteBtn').click()"); await sleep(400);
await evl("document.querySelector('.note-text').value='橙色框体便签'; document.querySelector('.note-text').dispatchEvent(new Event('input'))"); await sleep(300);
const preview=await evl("({text:document.querySelector('.note-preview-text')?.textContent,border:getComputedStyle(document.querySelector('.note-preview')).borderColor,cols:document.querySelector('.note-modal')?.contains(document.querySelector('.note-preview'))})");
check("便签右侧预览加载文字", preview.text==='橙色框体便签'&&preview.cols, preview);
await evl("document.querySelector('.modal-foot .btn.primary').click()"); await sleep(700);
const note=await evl("(()=>{const n=window.__kzBoard.canvas.getObjects().find(o=>o.kind==='note');return {stroke:n.stroke,frameColor:n.frameColor,text:n._objects[1].text};})()");
check("便签框体使用着色且文字/内衬不变", note.stroke==="#E67E22"&&note.frameColor==="#E67E22"&&note.text==="橙色框体便签", note);
// 直线着色
await evl("document.querySelector('[data-tool=line]').click()"); await sleep(200);
const rect=await evl("document.querySelector('.upper-canvas').getBoundingClientRect().toJSON()");
const x1=rect.left+260,y1=rect.top+180,x2=rect.left+520,y2=rect.top+260;
await send("Input.dispatchMouseEvent",{type:"mousePressed",x:x1,y:y1,button:"left",clickCount:1});await send("Input.dispatchMouseEvent",{type:"mouseMoved",x:x2,y:y2,button:"left"});await send("Input.dispatchMouseEvent",{type:"mouseReleased",x:x2,y:y2,button:"left",clickCount:1});await sleep(500);
const line=await evl("(()=>{const o=window.__kzBoard.canvas.getObjects().find(o=>o.kind==='line');return o?{stroke:o.stroke}:null;})()");
check("直线使用着色", line&&line.stroke==="#E67E22", line);
// 圆形基本图形
await evl("document.querySelector('[data-tool=shape]').click()"); await sleep(200);
await evl("document.querySelector('[data-shape=circle]').click()"); await sleep(200);
await send("Input.dispatchMouseEvent",{type:"mousePressed",x:rect.left+700,y:rect.top+180,button:"left",clickCount:1});await send("Input.dispatchMouseEvent",{type:"mouseMoved",x:rect.left+780,y:rect.top+260,button:"left"});await send("Input.dispatchMouseEvent",{type:"mouseReleased",x:rect.left+780,y:rect.top+260,button:"left",clickCount:1});await sleep(500);
const shape=await evl("(()=>{const arr=window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='shape');const o=arr[arr.length-1];return o?{type:o.type,stroke:o.stroke,radius:o.radius}:null;})()");
check("圆形图形使用着色", shape&&shape.type==="circle"&&shape.stroke==="#E67E22", shape);
// 撤销/前进按钮
const before=await evl("window.__kzBoard.canvas.getObjects().length");
await evl("document.querySelector('#undoBtn').click()"); await sleep(500);
const afterUndo=await evl("window.__kzBoard.canvas.getObjects().length");
await evl("document.querySelector('#redoBtn').click()"); await sleep(500);
const afterRedo=await evl("window.__kzBoard.canvas.getObjects().length");
check("撤销/前进按钮生效", afterUndo<before&&afterRedo===before, {before,afterUndo,afterRedo});
const shot=await send("Page.captureScreenshot",{format:"png"});writeFileSync(join(process.cwd(),"design","app-shots","51-board-color.png"),Buffer.from(shot.data,"base64"));
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
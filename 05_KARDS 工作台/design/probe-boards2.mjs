import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9670; const PROFILE=join(tmpdir(),"kz-p5-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const child=spawn(EDGE,["--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--remote-debugging-port="+PORT,"--user-data-dir="+PROFILE,"--window-size=1440,900","about:blank"],{stdio:"ignore"});
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch("http://127.0.0.1:"+PORT+"/json/list")).json();const p=l.find(t=>t.type==="page");if(p&&p.webSocketDebuggerUrl)return p.webSocketDebuggerUrl;}catch(e){}await sleep(250);}throw new Error("no devtools");}
const ws=new WebSocket(await wsUrl());await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pending=new Map();const problems=[];const results=[];
ws.onmessage=(ev)=>{const m=JSON.parse(ev.data);if(m.id&&pending.has(m.id)){const p=pending.get(m.id);pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);return;}if(m.method==="Runtime.exceptionThrown")problems.push(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text);if(m.method==="Runtime.consoleAPICalled"&&m.params.type==="error")problems.push("console:"+m.params.args.map(a=>a.value||a.description||a.type).join(" "));};
const send=(method,params={})=>new Promise((resolve,reject)=>{const mid=++id;pending.set(mid,{resolve,reject});ws.send(JSON.stringify({id:mid,method,params}));});
const evl=async(expression)=>{const r=await send("Runtime.evaluate",{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
const click=async(x,y)=>{await send("Input.dispatchMouseEvent",{type:"mousePressed",x,y,button:"left",clickCount:1});await send("Input.dispatchMouseEvent",{type:"mouseReleased",x,y,button:"left",clickCount:1});await sleep(180);};
const check=(name,ok,extra)=>results.push((ok?"PASS ":"FAIL ")+name+" :: "+JSON.stringify(extra));
await send("Page.enable");await send("Runtime.enable");await send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/boards"});await sleep(3000);
const initial=await evl("({page:!!document.querySelector('.boards-page'),canvas:!!document.querySelector('.upper-canvas'),tabs:document.querySelectorAll('.board-tab').length,board:document.querySelector('.board-tab.on span')?.textContent})");
check("白板页与 Fabric 画布加载", initial.page&&initial.canvas&&initial.tabs>0, initial);
// 新建白板并加两个便签
await evl("document.querySelector('#boardNew').click()"); await sleep(1200);
for (const txt of ["便签甲","便签乙"]) { await evl("document.querySelector('#noteBtn').click()"); await sleep(500); await evl("document.querySelector('.note-text').value='" + txt + "'; document.querySelector('.modal-foot .btn.primary').click()"); await sleep(650); }
const notes=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length");
check("添加两个便签", notes===2, {notes});
// 撤销 / 重做
await send("Input.dispatchKeyEvent",{type:"keyDown",key:"z",code:"KeyZ",modifiers:2}); await send("Input.dispatchKeyEvent",{type:"keyUp",key:"z",code:"KeyZ",modifiers:2}); await sleep(500);
const undone=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length");
await send("Input.dispatchKeyEvent",{type:"keyDown",key:"y",code:"KeyY",modifiers:2}); await send("Input.dispatchKeyEvent",{type:"keyUp",key:"y",code:"KeyY",modifiers:2}); await sleep(500);
const redone=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length");
check("撤销 / 重做便签", undone===1&&redone===2, {undone,redone});
// 将第二个便签移开，避免重叠
await evl("(()=>{const s=window.__kzBoard; const notes=s.canvas.getObjects().filter(o=>o.kind==='note'); if(notes[1]){notes[1].set({left:notes[1].left+260,top:notes[1].top+80}); notes[1].setCoords(); s.canvas.renderAll();} return 1;})()"); await sleep(300);
const pts=await evl("(()=>{const s=window.__kzBoard,c=s.canvas,r=c.upperCanvasEl.getBoundingClientRect(),vt=c.viewportTransform;return c.getObjects().filter(o=>o.kind==='note').map(o=>{const p=o.getCenterPoint();return {x:r.left+p.x*c.getZoom()+vt[4],y:r.top+p.y*c.getZoom()+vt[5]};});})()");
await evl("document.querySelector('[data-tool=link]').click()"); await sleep(300);
await click(pts[0].x,pts[0].y); await click(pts[1].x,pts[1].y); await sleep(500);
const linkRes=await evl("({links:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='link').length,arrows:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='linkArrow').length})");
check("实际鼠标创建便签链接", linkRes.links===1&&linkRes.arrows>=1, linkRes);
await evl("document.querySelector('#linkViewBtn').click()"); await sleep(300);
const view=await evl("window.__kzBoard.linkView"); check("链接视图开关", view===true, {view});
// 文字 + 橡皮擦
await evl("document.querySelector('[data-tool=text]').click()"); await sleep(200);
const cr=await evl("(()=>{const r=document.querySelector('.upper-canvas').getBoundingClientRect();return {x:r.left+r.width*0.5,y:r.top+r.height*0.65};})()");
await click(cr.x,cr.y); await sleep(400);
const textCount=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='text').length");
await evl("document.querySelector('[data-tool=eraser]').click()"); await sleep(200);
await send("Input.dispatchMouseEvent",{type:"mousePressed",x:cr.x,y:cr.y,button:"left",clickCount:1}); await send("Input.dispatchMouseEvent",{type:"mouseReleased",x:cr.x,y:cr.y,button:"left",clickCount:1}); await sleep(400);
const eraseRes=await evl("({text:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='text').length,notes:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length})");
check("橡皮擦擦文字且不擦便签", textCount>=1 && eraseRes.text===0 && eraseRes.notes===2, {textCount,eraseRes});
// 导入卡牌
await evl("document.querySelector('[data-tool=card]').click()"); await sleep(700);
await evl("document.querySelector('.card-pick').click()"); await sleep(600);
const cardCount=await evl("window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='card').length");
check("导入卡牌对象", cardCount===1, {cardCount});
// 导出提示
await evl("document.querySelector('#exportBtn').click()"); await sleep(500);
const exportToast=await evl("[...document.querySelectorAll('.toast')].map(t=>t.textContent).join('|')");
check("白板导出 PNG 提示", exportToast.includes("已导出"), {exportToast});
// 保存后检查数据
await evl("window.__kzBoard.dirty=true; window.__kzBoard.saving=false; null"); await sleep(1300);
const saved=await evl("fetch('/api/boards/'+window.__kzBoard.boardId).then(r=>r.json()).then(d=>({notes:(d.data?.objects||[]).filter(o=>o.kind==='note').length,links:(d.data?.objects||[]).filter(o=>o.kind==='link').length,cards:(d.data?.objects||[]).filter(o=>o.kind==='card').length}))");
check("刷新后数据已保存", saved.notes===2&&saved.links===1&&saved.cards===1, saved);
await send("Page.reload"); await sleep(2800);
const reloaded=await evl("({notes:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='note').length,links:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='link').length,cards:window.__kzBoard.canvas.getObjects().filter(o=>o.kind==='card').length})");
check("刷新后对象完整恢复", reloaded.notes===2&&reloaded.links===1&&reloaded.cards===1, reloaded);
await send("Page.captureScreenshot",{format:"png"}).then(r=>writeFileSync(join(process.cwd(),"design","app-shots","48-board.png"),Buffer.from(r.data,"base64")));
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
// cleanup: 删掉本次新建的白板并彻底清除，不动用户已有白板
const delB = await evl("fetch('/api/boards/' + window.__kzBoard.boardId, {method:'DELETE'}).then(r=>r.status).catch(e=>0)");
await evl("fetch('/api/trash/purge',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({type:'board',id:window.__kzBoard.boardId})})");
console.log("cleanup board:", delB);
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
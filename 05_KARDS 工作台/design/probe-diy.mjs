import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9841; const PROFILE=join(tmpdir(),"kz-p7-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/diy"});await sleep(6500);
const base=await evl("({page:!!document.querySelector('.diy-page'),canvas:!!document.querySelector('#diyCanvas'),w:document.querySelector('#diyCanvas')?.width,h:document.querySelector('#diyCanvas')?.height,code:document.querySelector('#diyCode')?.textContent,template:document.querySelector('[data-template].on')?.textContent,nations:document.querySelectorAll('.diy-nation img').length,lib:document.querySelectorAll('.diy-lib-row').length,img:document.querySelector('.diy-nation img')?.naturalWidth||0,data:document.querySelector('#diyCanvas').toDataURL().length})");
check("DIY 页三栏与 1000×1404 画布", base.page&&base.canvas&&base.w===1000&&base.h===1404, base);
check("导入码 16 位且国家原版图标已加载", /^[0-9A-Z]{16}$/.test(base.code||"")&&base.img>0, {code:base.code,img:base.img});
check("画布已绘制（非空白）", base.data>20000, {len:base.data});
const d1=await evl("document.querySelector('#diyCanvas').toDataURL()");
await evl("document.querySelector('[data-template=order]').click()");await sleep(700);
const order=await evl("({t:document.querySelector('[data-template].on')?.textContent,data:document.querySelector('#diyCanvas').toDataURL().length})");
check("单位/指令模板切换并重绘", order.t==="指令"&&order.data!==d1.length, order);
await evl("document.querySelector('[data-template=location]').click()");await sleep(700);
const loc=await evl("document.querySelector('[data-template].on')?.textContent");
check("总部模板可切换", loc==="总部", {loc});
await evl("document.querySelector('[data-template=flash]').click()");await sleep(700);
const flash=await evl("document.querySelector('[data-template].on')?.textContent");
check("闪卡模板可切换", flash==="闪卡", {flash});
// 改名称/费用即重绘
await evl("(()=>{const i=document.querySelector('[data-field=name]');i.value='测试虎式';i.dispatchEvent(new Event('input',{bubbles:true}));const c=document.querySelector('[data-field=cost]');c.value=9;c.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");await sleep(700);
const val=await evl("({name:document.querySelector('[data-field=name]').value,tpl:document.querySelector('[data-template].on').textContent})");
check("左侧数值修改联动", val.name==="测试虎式", val);
// 保存
await evl("document.querySelector('#diySave').click()");await sleep(1800);
const saved=await evl("({code:document.querySelector('#diyCode').textContent,lib:document.querySelectorAll('.diy-lib-row').length})");
check("保存到 DIY 库", saved.lib>=1&&/^[0-9A-Z]{16}$/.test(saved.code), saved);
// 导出 PNG toast
await evl("document.querySelector('#diyPng').click()");await sleep(800);
const toast=await evl("[...document.querySelectorAll('.toast')].map(x=>x.textContent).join('|')");
check("PNG 导出提示", toast.includes("1000×1404"), {toast});
// art upload via File/DataTransfer
const beforeArt=await evl("document.querySelector('#diyCanvas').toDataURL().length");
await evl("(async()=>{const c=document.createElement('canvas');c.width=200;c.height=200;const x=c.getContext('2d');x.fillStyle='#7a4b2a';x.fillRect(0,0,200,200);x.fillStyle='#d9c08a';x.beginPath();x.arc(100,100,70,0,6.28);x.fill();const blob=await (await fetch(c.toDataURL())).blob();const dt=new DataTransfer();dt.items.add(new File([blob],'art.png',{type:'image/png'}));const inp=document.querySelector('#diyArt');inp.files=dt.files;inp.dispatchEvent(new Event('change',{bubbles:true}));return 1;})()");
await sleep(1000);
const art=await evl("({name:document.querySelector('#diyArtName').textContent,len:document.querySelector('#diyCanvas').toDataURL().length})");
check("插画上传并重绘", art.name==='art.png'&&art.len!==beforeArt, art);
await evl("document.querySelector('#diyZip').click()");await sleep(1000);
const zipToast=await evl("[...document.querySelectorAll('.toast')].map(x=>x.textContent).join('|')");
check("DIY zip 导出提示", zipToast.includes("DIY zip"), {zipToast});
const shot=await send("Page.captureScreenshot",{format:"png"});writeFileSync(join(process.cwd(),"design","app-shots","53-diy.png"),Buffer.from(shot.data,"base64"));
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
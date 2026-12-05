import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT=9851; const PROFILE=join(tmpdir(),"kz-p8-"+Date.now()); mkdirSync(PROFILE,{recursive:true});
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
await send("Page.navigate",{url:"http://127.0.0.1:8787/#/settings"});await sleep(2200);
// 快照：本探针会改主题/快捷栏/导出默认/上限，结束时恢复，避免污染真实 user.db
const settingsBefore = await evl("fetch('/api/settings').then(r=>r.json()).then(d=>d.settings)");
const base=await evl("({page:!!document.querySelector('.settings-page'),cards:document.querySelectorAll('.settings-grid .set-card').length,themes:document.querySelectorAll('.set-theme').length,stats:document.querySelectorAll('.set-stat-grid [data-stat]').length,backups:document.querySelectorAll('.set-backup-row').length,ver:document.querySelector('.set-about b')?.textContent})");
check("P8 设置页七张卡片（含数据分析说明）", base.page&&base.cards===7, base);
check("主题 12 套 / 顶栏统计 4 项 / 备份列表", base.themes===12&&base.stats===4&&base.backups>=1, base);
// theme
await evl("document.querySelector('[data-theme-id=\"navy\"]').click()");await sleep(900);
const theme=await evl("({theme:document.documentElement.dataset.theme,current:document.querySelector('#setThemeName').textContent})");
check("主题即时切换", theme.theme==="navy", theme);
// quickbar width + stats
await evl("(()=>{const i=document.querySelector('#setWidth');i.value=220;i.dispatchEvent(new Event('input',{bubbles:true}));i.dispatchEvent(new Event('change',{bubbles:true}));return 1;})()");await sleep(700);
const width=await evl("getComputedStyle(document.documentElement).getPropertyValue('--quick-w')");
check("快捷栏宽度即时生效", width.trim()==="220px", {width});
await evl("(()=>{const c=document.querySelector('[data-stat=boards]');c.checked=true;c.dispatchEvent(new Event('change',{bubbles:true}));return 1;})()");await sleep(900);
const saved=await evl("fetch('/api/settings').then(r=>r.json())");
check("顶栏统计写入设置", (saved.settings.topbarStats||[]).includes("boards"), saved.settings.topbarStats);
// export/confirm/diy
await evl("document.querySelector('#setExport').value='both';document.querySelector('#setExport').dispatchEvent(new Event('change',{bubbles:true}))");await sleep(500);
await evl("(()=>{const i=document.querySelector('#setMainCap');i.value=30;i.dispatchEvent(new Event('change',{bubbles:true}));return 1;})()");await sleep(500);
const s2=await evl("fetch('/api/settings').then(r=>r.json())");
check("导出默认/DIY 主国上限写入", s2.settings.exportDefault==="both"&&Number(s2.settings.diyMainCap)===30, {export:s2.settings.exportDefault,cap:s2.settings.diyMainCap});
// backup
await evl("document.querySelector('#setBackup').click()");await sleep(1400);
const bk=await evl("({rows:document.querySelectorAll('.set-backup-row').length,info:document.querySelector('#setInfo')?.textContent})");
check("立即备份并刷新列表", bk.rows>=1, bk);
// trash modal
await evl("document.querySelector('#setTrash').click()");await sleep(600);
const trash=await evl("({open:!!document.querySelector('.modal'),text:document.querySelector('.modal-body')?.textContent})");
check("回收站弹窗", trash.open, {open:trash.open});
await evl("document.querySelector('.modal .iconbtn').click()");await sleep(300);
// restore: 设置恢复快照（快照在 node 侧，经 base64 传进页面表达式）
const b64 = Buffer.from(encodeURIComponent(JSON.stringify(settingsBefore)), "utf8").toString("base64");
const restored = await evl("fetch('/api/settings',{method:'PUT',headers:{'Content-Type':'application/json'},body:decodeURIComponent(atob('" + b64 + "'))}).then(r=>r.status).catch(e=>0)");
check("设置已恢复快照", restored===200, restored);
await sleep(500);
const shot=await send("Page.captureScreenshot",{format:"png"});mkdirSync(join(process.cwd(),"design","app-shots"),{recursive:true});writeFileSync(join(process.cwd(),"design","app-shots","54-settings.png"),Buffer.from(shot.data,"base64"));
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
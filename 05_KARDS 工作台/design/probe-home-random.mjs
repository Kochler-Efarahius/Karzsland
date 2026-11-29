import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, 'app-shots');
const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const PORT = 9600 + Math.floor(Math.random() * 50);
const PROFILE = join(tmpdir(), 'kz-home-' + Date.now()); mkdirSync(PROFILE,{recursive:true});
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const child=spawn(EDGE,['--headless=new','--disable-gpu','--hide-scrollbars','--no-first-run','--remote-debugging-port='+PORT,'--user-data-dir='+PROFILE,'--window-size=1440,900','about:blank'],{stdio:'ignore'});
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch('http://127.0.0.1:'+PORT+'/json/list')).json();const p=l.find(t=>t.type==='page');if(p&&p.webSocketDebuggerUrl)return p.webSocketDebuggerUrl;}catch(e){}await sleep(250);}throw new Error('no devtools');}
const ws=new WebSocket(await wsUrl());await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pending=new Map();const problems=[];
ws.onmessage=(ev)=>{const m=JSON.parse(ev.data);if(m.id&&pending.has(m.id)){const p=pending.get(m.id);pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);return;}if(m.method==='Runtime.exceptionThrown')problems.push(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text);if(m.method==='Runtime.consoleAPICalled'&&m.params.type==='error')problems.push('console:'+m.params.args.map(a=>a.value||a.description||a.type).join(' '));};
const send=(method,params={})=>new Promise((resolve,reject)=>{const mid=++id;pending.set(mid,{resolve,reject});ws.send(JSON.stringify({id:mid,method,params}));});
const evl=async(expression)=>{const r=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
const shot=async(name)=>{const r=await send('Page.captureScreenshot',{format:'png'});writeFileSync(join(OUT,name+'.png'),Buffer.from(r.data,'base64'));};
await send('Page.enable');await send('Runtime.enable');await send('Emulation.setDeviceMetricsOverride',{width:1440,height:900,deviceScaleFactor:1,mobile:false});
await send('Page.navigate',{url:'http://127.0.0.1:8787/#/'});await sleep(2200);
const first=await evl("({imgs:document.querySelectorAll('.hero-cardwall img').length,unique:[...document.querySelectorAll('.hero-cardwall img')].map(i=>i.getAttribute('src')).filter((v,i,a)=>a.indexOf(v)===i).length,srcs:[...document.querySelectorAll('.hero-cardwall img')].map(i=>i.getAttribute('src')),fallback:getComputedStyle(document.querySelector('.hero-bg')).opacity,wallHidden:document.querySelector('#heroCardwall').hidden})");
await shot('47-home-random');
await send('Page.reload');await sleep(2400);
const second=await evl("({imgs:document.querySelectorAll('.hero-cardwall img').length,unique:[...document.querySelectorAll('.hero-cardwall img')].map(i=>i.getAttribute('src')).filter((v,i,a)=>a.indexOf(v)===i).length,srcs:[...document.querySelectorAll('.hero-cardwall img')].map(i=>i.getAttribute('src'))})");
const checks=[
  ["首页卡墙 60 张且不重复", first.imgs===60 && first.unique===60 && first.wallHidden===false],
  ["静态背景已让位（opacity 0）", first.fallback==="0"],
  ["刷新后仍 60 张不重复", second.imgs===60 && second.unique===60],
  ["刷新后随机换批", second.srcs.some((s,i)=>first.srcs[i]!==s)],
  ["无控制台异常", problems.length===0],
];
checks.forEach(([name,ok])=>console.log((ok?"PASS ":"FAIL ")+name));
console.log("summary: "+checks.filter(c=>c[1]).length+"/"+checks.length);
if(problems.length)console.log("PROBLEMS:\n"+problems.join("\n"));
ws.close();child.kill();process.exit(0);
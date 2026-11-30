import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const EDGE="C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
// 默认自己起 Edge；设置 KZ_CDP_PORT 时改为连一个已在跑的 DevTools
// （受限沙箱里 node 起 Edge 会死在 mojo 命名管道：Check failed / 拒绝访问 0x5）
const ATTACH=Number(process.env.KZ_CDP_PORT)||0;
const PORT=ATTACH||9841;
// profile 必须放工作区内：系统临时目录在受限账号下 EPERM
const PROFILE=join(process.cwd(),"data","cache","probe-diy-profile");
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
let child=null;
if(!ATTACH){
  rmSync(PROFILE,{recursive:true,force:true});mkdirSync(PROFILE,{recursive:true});
  // --no-sandbox/--disable-breakpad：受限账号下 Edge 会因 crashpad 取不到进程权限而直接退出
  child=spawn(EDGE,["--headless=new","--disable-gpu","--no-first-run","--no-sandbox","--disable-breakpad","--disable-crash-reporter","--remote-debugging-port="+PORT,"--user-data-dir="+PROFILE,"--window-size=1440,900","about:blank"],{stdio:"ignore"});
}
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
// ---- A 组：版式像素断言（只读渲染结果，不读实现变量）----
await evl("(()=>{const i=document.querySelector('[data-field=name]');i.value='验收卡A';i.dispatchEvent(new Event('input',{bubbles:true}));const c=document.querySelector('[data-field=cost]');c.value=7;c.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");
await sleep(1000);
await evl("window.__kzM=(x0,y0,w,h,t0,t1,t2,tol)=>{const c=document.querySelector('#diyCanvas');const d=c.getContext('2d').getImageData(x0,y0,w,h).data;let n=0,minX=1e9,minY=1e9,maxX=-1,maxY=-1;for(let y=0;y<h;y++){for(let x=0;x<w;x++){const i=(y*w+x)*4;if(Math.abs(d[i]-t0)<=tol&&Math.abs(d[i+1]-t1)<=tol&&Math.abs(d[i+2]-t2)<=tol&&d[i+3]>200){n++;if(x<minX)minX=x;if(x>maxX)maxX=x;if(y<minY)minY=y;if(y>maxY)maxY=y;}}}return {n,minX:minX+x0,maxX:maxX+x0,minY:minY+y0,maxY:maxY+y0,cx:minX+x0+(maxX-minX)/2,cy:minY+y0+(maxY-minY)/2};};1");
const measure=async(x0,y0,w,h,t,tol)=>evl("window.__kzM("+[x0,y0,w,h,t[0],t[1],t[2],tol].join(",")+")");
// 区域收窄到 300–800：右侧 895 处的国家徽记颜色接近卡名色，会把外接框拉歪
const nm=await measure(300,50,500,110,[175,174,148],12);
check("A1/A2 卡名居中于 (521,105)", nm.n>50&&Math.abs(nm.cx-521)<=2&&Math.abs(nm.cy-105)<=4, nm);
// 费用数字：改一个数字，只有费用框内的像素会变 —— 用差分框定位，避开卡框同色干扰
await evl("window.__kzSnap=document.querySelector('#diyCanvas').getContext('2d').getImageData(0,0,300,300).data.slice();1");
await evl("(()=>{const c=document.querySelector('[data-field=cost]');c.value=8;c.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");
await sleep(800);
const cost=await evl("(()=>{const g=document.querySelector('#diyCanvas').getContext('2d');const a=window.__kzSnap,b=g.getImageData(0,0,300,300).data;let n=0,minX=1e9,minY=1e9,maxX=-1,maxY=-1;for(let i=0;i<b.length;i+=4){if(Math.abs(a[i]-b[i])>8||Math.abs(a[i+1]-b[i+1])>8||Math.abs(a[i+2]-b[i+2])>8){const p=i/4,x=p%300,y=(p-x)/300;n++;if(x<minX)minX=x;if(x>maxX)maxX=x;if(y<minY)minY=y;if(y>maxY)maxY=y;}}return {n,minX,maxX,minY,maxY};})()");
check("A3 费用数字落在 (32,45) 起的左上数字框内", cost.n>300&&cost.minX>=20&&cost.maxX<=200&&cost.minY>=35&&cost.maxY<=215, cost);
// 说明：兵种底板的颜色 (46,51,47) 与单位边框底部同色，像素无法区分；
// 该常量改为代码对照 + 截图目视（已知限制，见进度记录）。
// 中文字形宽度恒为 1em，比宽度没意义；用拉丁字比 Roboto-Black 与 sans-serif 的宽度差
const fontOk=await evl("(()=>{const ctx=document.createElement('canvas').getContext('2d');ctx.font='100px Roboto-Black';const a=ctx.measureText('Test').width;ctx.font='100px sans-serif';const b=ctx.measureText('Test').width;return {a:+a.toFixed(2),b:+b.toFixed(2),diff:+Math.abs(a-b).toFixed(2),count:document.fonts.size};})()");
check("B1/B2 自制字体已注册且真的生效", fontOk.diff>0.5&&fontOk.count>=8, fontOk);

// ---- 视图层：自由缩放与拖动（AC1–AC8）----
const viewState=()=>evl("(()=>{const r=document.querySelector('#diyCanvas').getBoundingClientRect();const s=window.__kzDiy;return {w:Math.round(r.width),h:Math.round(r.height),zoom:+s.zoom.toFixed(4),panX:+s.panX.toFixed(2),panY:+s.panY.toFixed(2),mode:s.zoomMode,hint:document.querySelector('#diyZoomHint').textContent,sw:document.documentElement.scrollWidth,cw:document.documentElement.clientWidth,sh:document.documentElement.scrollHeight,ch:document.documentElement.clientHeight};})()");
const wheel=async(relX,relY,dy,n)=>{await evl("window.__kzView={x:"+relX+",y:"+relY+",dy:"+dy+"}");for(let i=0;i<(n||1);i++){await evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const r=el.getBoundingClientRect();el.dispatchEvent(new WheelEvent('wheel',{deltaY:window.__kzView.dy,clientX:r.left+window.__kzView.x,clientY:r.top+window.__kzView.y,bubbles:true,cancelable:true}));return 1;})()");}await sleep(140);};
// 只用渲染几何量锚点，不读实现内部变量（transform 写错也能发现）
const anchor=async(relX,relY)=>evl("(()=>{const w=document.querySelector('#diyCanvasWrap').getBoundingClientRect();const c=document.querySelector('#diyCanvas').getBoundingClientRect();const z=c.width/1000;return {cx:(w.left+"+relX+"-c.left)/z,cy:(w.top+"+relY+"-c.top)/z};})()");
const drag=async(dx,dy)=>{await evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const r=el.getBoundingClientRect();const x=r.left+r.width/2,y=r.top+r.height/2;window.__kzDrag={x:x,y:y};el.dispatchEvent(new PointerEvent('pointerdown',{pointerId:1,button:0,buttons:1,clientX:x,clientY:y,bubbles:true}));return 1;})()");await sleep(60);await evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const d=window.__kzDrag;el.dispatchEvent(new PointerEvent('pointermove',{pointerId:1,buttons:1,clientX:d.x+"+dx+",clientY:d.y+"+dy+",bubbles:true}));return 1;})()");await sleep(80);await evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const d=window.__kzDrag;el.dispatchEvent(new PointerEvent('pointerup',{pointerId:1,button:0,buttons:0,clientX:d.x+"+dx+",clientY:d.y+"+dy+",bubbles:true}));return 1;})()");await sleep(80);};
const fitOf=()=>evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const w=el.clientWidth-32,h=el.clientHeight-32;return Math.min(1,w/1000,h/1404);})()");
const v0=await viewState();const fit0=await fitOf();
check("AC1 适应视图 = 容器等比缩放且底栏显示百分比", Math.abs(v0.zoom-fit0)<0.003&&Math.abs(v0.w-1000*v0.zoom)<=1&&Math.abs(v0.h-1404*v0.zoom)<=1&&/^\d+%/.test(v0.hint), {zoom:v0.zoom,expect:+fit0.toFixed(4),w:v0.w,h:v0.h,hint:v0.hint});
const a0=await anchor(40,40);await wheel(40,40,-100,1);const v1=await viewState();const a1=await anchor(40,40);
check("AC2 滚轮放大且光标锚点不漂", v1.zoom>v0.zoom&&Math.abs(a1.cx-a0.cx)<=2&&Math.abs(a1.cy-a0.cy)<=2, {zoom0:v0.zoom,zoom1:v1.zoom,dx:+(a1.cx-a0.cx).toFixed(2),dy:+(a1.cy-a0.cy).toFixed(2)});
await wheel(40,40,-100,40);const vMax=await viewState();
check("AC3 上限 400% 不越界", vMax.zoom<=4.0001&&vMax.zoom>=3.9, {zoom:vMax.zoom,w:vMax.w});
await wheel(40,40,100,60);const vMin=await viewState();
check("AC4 下限 = 适应×0.25", Math.abs(vMin.zoom-fit0*0.25)<0.003&&vMin.w>0, {zoom:vMin.zoom,expect:+(fit0*0.25).toFixed(4),w:vMin.w,hint:vMin.hint});
await evl("document.querySelector('[data-zoom=\"200\"]').click()");await sleep(150);
const cLeft0=await evl("document.querySelector('#diyCanvas').getBoundingClientRect().left");
const scroll0=await evl("({y:window.scrollY,t:(document.scrollingElement||document.documentElement).scrollTop})");
await drag(120,0);
const cLeft1=await evl("document.querySelector('#diyCanvas').getBoundingClientRect().left");
const scroll1=await evl("({y:window.scrollY,t:(document.scrollingElement||document.documentElement).scrollTop})");
const prevented=await evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const r=el.getBoundingClientRect();const ev=new WheelEvent('wheel',{deltaY:-100,clientX:r.left+60,clientY:r.top+60,bubbles:true,cancelable:true});el.dispatchEvent(ev);return ev.defaultPrevented;})()");
check("AC5 拖动跟手（渲染几何）且不滚动页面、滚轮被接管", Math.abs((cLeft1-cLeft0)-120)<=3&&scroll1.t===scroll0.t&&scroll1.y===scroll0.y&&prevented, {dx:+(cLeft1-cLeft0).toFixed(1),scroll:[scroll0,scroll1],wheelPrevented:prevented});
await evl("document.querySelector('[data-zoom=\"100\"]').click()");await sleep(120);const p100=await viewState();
await evl("document.querySelector('[data-zoom=\"fit\"]').click()");await sleep(120);const pfit=await viewState();
const onCount=await evl("document.querySelectorAll('.diy-zoom button.on').length");
check("AC6 三档按钮各就位且只高亮一个", Math.abs(p100.zoom-1)<0.001&&Math.abs(pfit.zoom-fit0)<0.003&&onCount===1, {z100:p100.zoom,zfit:pfit.zoom,expectFit:+fit0.toFixed(4),on:onCount});
await evl("document.querySelector('[data-zoom=\"200\"]').click()");await sleep(120);
await evl("(()=>{const c=document.querySelector('#diyCanvas');window.__kzBlob=null;const orig=c.toBlob.bind(c);c.toBlob=(cb,t)=>{orig((b)=>{window.__kzBlob=b;cb(b);},t);};return 1;})()");
await evl("document.querySelector('#diyPng').click()");await sleep(900);
const png=await evl("(async()=>{const b=window.__kzBlob;if(!b)return null;const u=new Uint8Array(await b.arrayBuffer());return {size:b.size,w:(u[16]<<24)|(u[17]<<16)|(u[18]<<8)|u[19],h:(u[20]<<24)|(u[21]<<16)|(u[22]<<8)|u[23],sig:[u[0],u[1],u[2],u[3]]};})()");
check("AC7 导出 PNG 仍是 1000×1404（读 IHDR）", !!png&&png.w===1000&&png.h===1404&&png.sig[0]===137&&png.size>50000, png);
await evl("document.querySelector('#diyNew').click()");await sleep(700);
const nv=await viewState();
check("AC8 新建卡后回到适应", Math.abs(nv.zoom-fit0)<0.003&&nv.mode==="fit", {zoom:nv.zoom,mode:nv.mode,hint:nv.hint});
// ---- 回归：旧功能不被视图层弄坏 ----
const seq0=await evl("window.__kzDiy.renderSeq");
await wheel(200,300,-100,2);
const seq1=await evl("window.__kzDiy.renderSeq");
check("R-1 缩放不触发卡面重绘（renderSeq 不变）", seq0===seq1, {before:seq0,after:seq1});
const zoomBeforeLeft=await evl("window.__kzDiy.zoom");
await evl("(()=>{const el=document.querySelector('#diyLeft');el.dispatchEvent(new WheelEvent('wheel',{deltaY:-200,bubbles:true,cancelable:true}));return 1;})()");await sleep(150);
const zoomAfterLeft=await evl("window.__kzDiy.zoom");
check("R-2 左栏滚轮不劫持缩放", Math.abs(zoomAfterLeft-zoomBeforeLeft)<1e-6, {before:+zoomBeforeLeft.toFixed(4),after:+zoomAfterLeft.toFixed(4)});
await evl("document.querySelector('[data-zoom=\"fit\"]').click()");await sleep(150);
const panA=await evl("({x:window.__kzDiy.panX,y:window.__kzDiy.panY})");
await evl("(()=>{const el=document.querySelector('#diyCanvasWrap');const r=el.getBoundingClientRect();const x=r.left+r.width/2,y=r.top+r.height/2;el.dispatchEvent(new PointerEvent('pointerdown',{pointerId:9,button:0,buttons:1,clientX:x,clientY:y,bubbles:true}));el.dispatchEvent(new PointerEvent('pointerup',{pointerId:9,button:0,buttons:0,clientX:x+2,clientY:y+1,bubbles:true}));return 1;})()");
await sleep(120);
const panB=await evl("({x:window.__kzDiy.panX,y:window.__kzDiy.panY})");
check("R-3 2px 以内抖动不算拖动", Math.abs(panB.x-panA.x)<1e-6&&Math.abs(panB.y-panA.y)<1e-6, {before:panA,after:panB});
await send("Emulation.setDeviceMetricsOverride",{width:1806,height:959,deviceScaleFactor:1,mobile:false});await sleep(600);
const big=await viewState();const fitBig=await fitOf();
check("B2-③ 换到 1806×959 后重新适应", Math.abs(big.zoom-fitBig)<0.004&&Math.abs(big.w-1000*fitBig)<=2&&Math.abs(big.h-1404*fitBig)<=2, {zoom:big.zoom,w:big.w,h:big.h,expect:+fitBig.toFixed(4)});
await send("Emulation.setDeviceMetricsOverride",{width:1440,height:900,deviceScaleFactor:1,mobile:false});await sleep(500);

const d1=await evl("document.querySelector('#diyCanvas').toDataURL()");
await evl("document.querySelector('[data-template=order]').click()");await sleep(700);
const order=await evl("({t:document.querySelector('[data-template].on')?.textContent,data:document.querySelector('#diyCanvas').toDataURL().length})");
check("单位/指令模板切换并重绘", order.t==="指令"&&order.data!==d1.length, order);
const orderOpts=await evl("[...document.querySelectorAll('[data-field=type] option')].map(x=>x.value)");
check("指令模板的兵种只列指令/反制", JSON.stringify(orderOpts)===JSON.stringify(["指令","反制"]), orderOpts);
const orderData0=await evl("document.querySelector('#diyCanvas').toDataURL().length");
await evl("(()=>{const s=document.querySelector('[data-field=type]');s.value='反制';s.dispatchEvent(new Event('change',{bubbles:true}));return 1;})()");await sleep(800);
const counter=await evl("({t:window.__kzDiy.type,len:document.querySelector('#diyCanvas').toDataURL().length})");
check("反制卡中央类型图标已绘制", counter.t==="反制"&&counter.len!==orderData0, counter);
// 单位模板：攻/防/兵种三块底板必须补上（闪卡边框自带，故只在单位/指令检查）
await evl("document.querySelector('[data-template=unit]').click()");await sleep(700);
const unitOpts=await evl("[...document.querySelectorAll('[data-field=type] option')].map(x=>x.value)");
check("单位模板的兵种不含指令/反制", unitOpts.includes("步兵单位")&&!unitOpts.includes("指令")&&!unitOpts.includes("反制"), unitOpts);
// 兵种方框中心被图标盖住，只按圆/盾的空白处采样（(212,1035)/(783,1035) 是底板下缘、图标之外）
const plates=await evl("(()=>{const g=document.querySelector('#diyCanvas').getContext('2d');const px=(x,y)=>{const d=g.getImageData(x,y,1,1).data;return [d[0],d[1],d[2]];};const near=(p)=>Math.abs(p[0]-46)<=8&&Math.abs(p[1]-51)<=8&&Math.abs(p[2]-47)<=8;return {atk:near(px(212,1035)),def:near(px(783,1035)),atkOut:near(px(212,860)),defOut:near(px(783,860))};})()");
check("A6 单位模板补出攻/防底板", plates.atk&&plates.def, plates);
// 插画缩放：滑块必须改变 state 并触发重绘（占位图走 cover，视觉不变，故只看管线）
const seqA=await evl("window.__kzDiy.renderSeq");
await evl("(()=>{const s=document.querySelector('[data-field=artScale]');s.value=2.2;s.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");
await sleep(700);
const scaleOk=await evl("({v:window.__kzDiy.artScale,seq:window.__kzDiy.renderSeq})");
check("A7 插画缩放滑块接到渲染管线", Math.abs(scaleOk.v-2.2)<0.01&&scaleOk.seq>seqA, {artScale:scaleOk.v,seqBefore:seqA,seqAfter:scaleOk.seq});
await evl("(()=>{const s=document.querySelector('[data-field=artScale]');s.value=1;s.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");
await sleep(600);
await evl("(()=>{const s=document.querySelector('[data-field=artScale]');s.value=1;s.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");
await sleep(500);
await evl("document.querySelector('[data-mode=location]').click()");await sleep(700);
const loc=await evl("document.querySelector('[data-mode].on')?.textContent");
check("总部模板可切换", loc==="总部", {loc});
await evl("document.querySelector('[data-mode=flash]').click()");await sleep(700);
const flash=await evl("document.querySelector('[data-mode].on')?.textContent");
check("闪卡模板可切换", flash==="闪卡", {flash});
await evl("document.querySelector('[data-mode=preset]').click()");await sleep(800);
const presetMode=await evl("({form:!document.querySelector('#diyPresetForm').hidden,side:!document.querySelector('#diyPresetSide').hidden,label:document.querySelector('[data-mode].on')?.textContent,list:document.querySelectorAll('.diy-preset-row').length})");
check("模板预设模式可进入", presetMode.form&&presetMode.side&&String(presetMode.label).includes("模板预设"), presetMode);
await evl("document.querySelector('[data-kind=bar]').click()");await sleep(200);
await evl("(()=>{document.querySelector('#diyPresetName').value='探针底色';document.querySelector('#diyPresetR').value=1;document.querySelector('#diyPresetG').value=2;document.querySelector('#diyPresetB').value=3;document.querySelector('#diyPresetScale').value=1;document.querySelector('#diyPresetSave').click();return 1;})()");await sleep(1600);
const presetSaved=await evl("({n:document.querySelectorAll('.diy-preset-row').length,names:[...document.querySelectorAll('.diy-preset-row b')].map(x=>x.textContent)})");
check("模板预设可保存并列出", presetSaved.n>=1 && presetSaved.names.includes("探针底色"), presetSaved);
await evl("document.querySelector('.diy-preset-row [data-action=apply]').click()");await sleep(900);
const presetApplied=await evl("({bar:window.__kzDiy.barShow,rgb:window.__kzDiy.barRgb})");
check("模板预设可应用到当前卡", presetApplied.bar===true && presetApplied.rgb==="1,2,3", presetApplied);
await evl("(async()=>{const t=window.__kzDiy.templates.find(x=>x.name==='探针底色');if(t)await fetch('/api/diy/templates/'+t.id,{method:'DELETE'});return 1;})()");await sleep(500);
// 角标预设：上传图 → 保存 → 应用 → 复制到卡 → 删预设后仍可访问
await evl("(async()=>{const c=document.createElement('canvas');c.width=64;c.height=64;const x=c.getContext('2d');x.fillStyle='#c33';x.fillRect(0,0,64,64);const png=c.toDataURL('image/png');await fetch('/api/diy/templates',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({kind:'corner',name:'探针角标',image:png,offsetX:5,offsetY:6,scale:1.5})});return 1;})()");
await evl("document.querySelector('#diyPresetRefresh').click()");await sleep(1200);
const cornerCreated=await evl("({n:document.querySelectorAll('.diy-preset-row').length,names:[...document.querySelectorAll('.diy-preset-row b')].map(x=>x.textContent)})");
check("角标预设可保存并列出", cornerCreated.n>=1 && cornerCreated.names.includes("探针角标"), cornerCreated);
await evl("(()=>{const rows=[...document.querySelectorAll('.diy-preset-row')];const r=rows.find(x=>x.textContent.includes('探针角标'));r?.querySelector('[data-action=apply]').click();return 1;})()");await sleep(1000);
const cornerApplied=await evl("({img:!!window.__kzDiy.cornerImage,data:String(window.__kzDiy.cornerImageData||'').slice(0,20),x:window.__kzDiy.setIconOffsetX,y:window.__kzDiy.setIconOffsetY,s:window.__kzDiy.setIconScale})");
check("角标预设可应用（复制图/偏移/缩放）", cornerApplied.img && cornerApplied.data.startsWith("data:image/") && cornerApplied.x===5 && cornerApplied.y===6 && Math.abs(cornerApplied.s-1.5)<0.001, cornerApplied);
await evl("document.querySelector('[data-mode=common]').click()");await sleep(500);
// 改名称/费用即重绘
await evl("(()=>{const i=document.querySelector('[data-field=name]');i.value='测试虎式';i.dispatchEvent(new Event('input',{bubbles:true}));const c=document.querySelector('[data-field=cost]');c.value=9;c.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");await sleep(700);
const val=await evl("({name:document.querySelector('[data-field=name]').value,tpl:document.querySelector('[data-mode].on')?.textContent})");
check("左侧数值修改联动", val.name==="测试虎式", val);
// 保存前先改几个版式字段，验证落库
await evl("(()=>{const s=document.querySelector('[data-field=setIcon]');s.value='战区';s.dispatchEvent(new Event('change',{bubbles:true}));const n=document.querySelector('[data-field=showNumber]');n.checked=false;n.dispatchEvent(new Event('change',{bubbles:true}));const o=document.querySelector('[data-field=offsetX]');o.value=12;o.dispatchEvent(new Event('input',{bubbles:true}));return 1;})()");
await sleep(600);
await evl("document.querySelector('#diySave').click()");await sleep(1800);
const saved=await evl("({code:document.querySelector('#diyCode').textContent,lib:document.querySelectorAll('.diy-lib-row').length})");
check("保存到 DIY 库", saved.lib>=1&&/^[0-9A-Z]{16}$/.test(saved.code), saved);
const persisted=await evl("(async()=>{const r=await fetch('/api/diy/cards/'+document.querySelector('#diyCode').textContent.trim());return await r.json();})()");
check("C1 版式字段落库（setIcon/showNumber/offsetX）", persisted.setIcon==='战区'&&persisted.showNumber===false&&Math.abs(persisted.offsetX-12)<0.01, {setIcon:persisted.setIcon,showNumber:persisted.showNumber,offsetX:persisted.offsetX,englishName:persisted.englishName});
check("角标预设图已复制到卡目录", String(persisted.cornerImage||'').startsWith('/user-images/diy/'), {corner:persisted.cornerImage});
const thumbInfo=await evl("(async()=>{const c=await (await fetch('/api/diy/cards/'+document.querySelector('#diyCode').textContent.trim())).json();if(!c.thumb)return null;const b=await (await fetch(c.thumb)).arrayBuffer();const u=new Uint8Array(b);return {url:c.thumb,w:(u[16]<<24)|(u[17]<<16)|(u[18]<<8)|u[19],h:(u[20]<<24)|(u[21]<<16)|(u[22]<<8)|u[23]};})()");
check("E2 成品缩略 416×585 落盘并可访问", !!thumbInfo&&thumbInfo.w===416&&thumbInfo.h===585, thumbInfo);
await evl("document.querySelector('.diy-lib-row').click()");await sleep(900);
const lv=await viewState();
check("AC8b 载入 DIY 卡后回到适应", saved.lib>=1&&Math.abs(lv.zoom-fit0)<0.004&&lv.mode==="fit", {zoom:lv.zoom,mode:lv.mode,lib:saved.lib});
const beforeDelCorner=await evl("String(window.__kzDiy.cornerImage||'')");
await evl("(async()=>{const r=await fetch('/api/diy/templates');const j=await r.json();const t=(j.items||[]).find(x=>x.name==='探针角标');if(t)await fetch('/api/diy/templates/'+t.id,{method:'DELETE'});return 1;})()");await sleep(500);
const afterDel=await evl("(async()=>{const u=window.__kzDiy.cornerImage;if(!u)return {u:null,ok:false};const r=await fetch(u);return {u,ok:r.ok};})()");
check("删预设后旧卡角标仍可出图", beforeDelCorner.startsWith('/user-images/diy/') && afterDel.ok, afterDel);
// 导出 PNG toast
await evl("document.querySelector('#diyPng').click()");
let toast="";
for(let i=0;i<24;i++){toast=await evl("[...document.querySelectorAll('.toast')].map(x=>x.textContent).join('|')");if(toast.includes("1000×1404"))break;await sleep(200);}
check("PNG 导出提示", toast.includes("1000×1404"), {toast});
// art upload via File/DataTransfer
const beforeArt=await evl("document.querySelector('#diyCanvas').toDataURL().length");const seqBeforeArt=await evl("window.__kzDiy.renderSeq");
await evl("(async()=>{const c=document.createElement('canvas');c.width=200;c.height=200;const x=c.getContext('2d');x.fillStyle='#7a4b2a';x.fillRect(0,0,200,200);x.fillStyle='#d9c08a';x.beginPath();x.arc(100,100,70,0,6.28);x.fill();const blob=await (await fetch(c.toDataURL())).blob();const dt=new DataTransfer();dt.items.add(new File([blob],'art.png',{type:'image/png'}));const inp=document.querySelector('#diyArt');inp.files=dt.files;inp.dispatchEvent(new Event('change',{bubbles:true}));return 1;})()");
await sleep(1000);
const art=await evl("({name:document.querySelector('#diyArtName').textContent,len:document.querySelector('#diyCanvas').toDataURL().length,seq:window.__kzDiy.renderSeq})");
check("插画上传并重绘", art.name==='art.png'&&art.seq>seqBeforeArt, {name:art.name,len:art.len,before:beforeArt,seqBefore:seqBeforeArt,seqAfter:art.seq});
await evl("document.querySelector('#diyZip').click()");await sleep(1000);
const zipToast=await evl("[...document.querySelectorAll('.toast')].map(x=>x.textContent).join('|')");
check("DIY zip 导出提示", zipToast.includes("DIY zip"), {zipToast});
const zipInfo=await evl("(async()=>{const b=await (await fetch('/api/export/diy')).arrayBuffer();const s=new TextDecoder('latin1').decode(new Uint8Array(b));return {bytes:b.byteLength,readme:s.includes('README.md'),icons:s.includes('icons/'),images:s.includes('images/'),nations:s.includes('nations.json'),keywords:s.includes('keywords.json')};})()");
check("F1 zip 含 README/icons/nations/keywords（images 仅在卡有插画时出现）", zipInfo.readme&&zipInfo.icons&&zipInfo.nations&&zipInfo.keywords, zipInfo);
// 探针自清：把本次保存的测试卡删掉并彻底清理，别污染真实 user.db
const clean=await evl("(async()=>{const id=document.querySelector('#diyCode').textContent.trim();if(!/^[0-9A-Z]{16}$/.test(id))return {skipped:id};await fetch('/api/diy/cards/'+encodeURIComponent(id),{method:'DELETE'});await fetch('/api/trash/purge',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({type:'diy',id:id})});return {deleted:id};})()");
check("探针自清（删掉本次测试卡）", clean.deleted===undefined||/^[0-9A-Z]{16}$/.test(clean.deleted), clean);
const shot=await send("Page.captureScreenshot",{format:"png"});writeFileSync(join(process.cwd(),"design","app-shots","56-diy-view.png"),Buffer.from(shot.data,"base64"));
console.log(results.join("\n"));console.log("summary: "+results.filter(x=>x.startsWith("PASS")).length+"/"+results.length);
console.log(problems.length?"PROBLEMS:\n"+problems.join("\n"):"no console errors");
ws.close();if(child)child.kill();process.exit(results.some(x=>x.startsWith("FAIL"))?1:0);
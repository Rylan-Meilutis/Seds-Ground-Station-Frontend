// The web startup screen (docs/startup-screen.md), in the real release bundle
// served from loopback (no station; the app draws its first page and stops):
// 1. With the Wasm held back the first paint is the dark background (pixels
//    sampled from a screenshot) with the spinner, the app name and Loading…;
//    after the (shortened) timeout it adds the slow-start message and Retry,
//    still spinning.
// 2. Once the Wasm arrives and the app draws, the screen is gone: no element,
//    stylesheet or script of it, no animation of it in document.getAnimations(),
//    and every timer, observer and window listener the loader made is cleared
//    or disconnected. The page is still dark.
// 3. A missing Wasm (404) stops the spinner and shows the failure message with
//    Retry, which reloads the page. Reduced motion pulses instead of spinning.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/startup-screen-browser.mjs
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import zlib from 'node:zlib';
import assert from 'node:assert/strict';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}

const types={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.json':'application/json','.svg':'image/svg+xml','.png':'image/png'};
const server=http.createServer((req,res)=>{
 const pathname=decodeURIComponent(new URL(req.url,'http://x').pathname);
 let file=path.join(root,pathname);
 // Routes without an extension are the app document; anything else missing (the API) is a 404.
 if(!path.extname(pathname))file=path.join(root,'index.html');
 if(!file.startsWith(root)||!fs.existsSync(file)||fs.statSync(file).isDirectory()){res.statusCode=404;res.end();return;}
 res.setHeader('Content-Type',types[path.extname(file)]||'application/octet-stream');
 res.end(fs.readFileSync(file));
});
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const origin=`http://127.0.0.1:${server.address().port}`;

// Records what the loader script itself creates while it runs, and what is left.
const tracker=()=>{
 const T=window.__bootTrack={timers:new Set(),listeners:[],observers:new Set(),made:{timers:0,intervals:0,frames:0,listeners:0,observers:0}};
 const fromLoader=()=>document.currentScript?.id==='gs26-boot-js';
 const st=window.setTimeout,ct=window.clearTimeout,si=window.setInterval,raf=window.requestAnimationFrame;
 window.setTimeout=function(fn,ms,...rest){
  if(!fromLoader())return st.call(window,fn,ms,...rest);
  T.made.timers++;
  const id=st.call(window,function(){T.timers.delete(id);return fn.apply(this,arguments);},ms,...rest);
  T.timers.add(id);return id;
 };
 window.clearTimeout=function(id){T.timers.delete(id);return ct.call(window,id);};
 window.setInterval=function(...a){if(fromLoader())T.made.intervals++;return si.apply(window,a);};
 window.requestAnimationFrame=function(...a){if(fromLoader())T.made.frames++;return raf.apply(window,a);};
 const add=EventTarget.prototype.addEventListener,remove=EventTarget.prototype.removeEventListener;
 const capture=o=>typeof o==='boolean'?o:!!o?.capture;
 EventTarget.prototype.addEventListener=function(type,fn,o){
  if(fromLoader()&&(this===window||this===document)){T.made.listeners++;T.listeners.push([this,type,fn,capture(o)]);}
  return add.call(this,type,fn,o);
 };
 EventTarget.prototype.removeEventListener=function(type,fn,o){
  T.listeners=T.listeners.filter(([t,ty,f,c])=>!(t===this&&ty===type&&f===fn&&c===capture(o)));
  return remove.call(this,type,fn,o);
 };
 const MO=window.MutationObserver;
 window.MutationObserver=class extends MO{
  constructor(cb){super(cb);this.boot=fromLoader();if(this.boot)T.made.observers++;}
  observe(...a){if(this.boot)T.observers.add(this);return super.observe(...a);}
  disconnect(){T.observers.delete(this);return super.disconnect();}
 };
};

// Minimal PNG decoder for Playwright screenshots (8-bit RGB/RGBA, not interlaced).
function decodePng(buf){
 let pos=8,width=0,height=0,channels=4;const idat=[];
 while(pos<buf.length){
  const len=buf.readUInt32BE(pos),type=buf.toString('ascii',pos+4,pos+8),data=buf.subarray(pos+8,pos+8+len);
  if(type==='IHDR'){width=data.readUInt32BE(0);height=data.readUInt32BE(4);channels=data[9]===6?4:3;assert.equal(data[8],8);}
  if(type==='IDAT')idat.push(data);
  pos+=12+len;
 }
 const raw=zlib.inflateSync(Buffer.concat(idat)),stride=width*channels,out=Buffer.alloc(stride*height);
 for(let y=0;y<height;y++){
  const f=raw[y*(stride+1)],line=raw.subarray(y*(stride+1)+1,(y+1)*(stride+1)),o=y*stride;
  for(let x=0;x<stride;x++){
   const a=x>=channels?out[o+x-channels]:0,b=y?out[o-stride+x]:0,c=x>=channels&&y?out[o-stride+x-channels]:0;
   const p=a+b-c,pa=Math.abs(p-a),pb=Math.abs(p-b),pc=Math.abs(p-c);
   out[o+x]=(line[x]+[0,a,b,(a+b)>>1,pa<=pb&&pa<=pc?a:pb<=pc?b:c][f])&255;
  }
 }
 return {width,height,px:(x,y)=>[...out.subarray((y*width+x)*channels,(y*width+x)*channels+3)]};
}
const DARK=[0x02,0x06,0x17];
const near=(p,q,t=3)=>p.every((v,i)=>Math.abs(v-q[i])<=t);
async function samplePaint(page,label){
 const img=decodePng(await page.screenshot({type:'png'}));
 const {width:w,height:h}=img;
 for(const [x,y] of [[2,2],[w-3,2],[2,h-3],[w-3,h-3],[Math.floor(w/2),8],[8,Math.floor(h/2)]])
  assert(near(img.px(x,y),DARK),`${label}: pixel ${x},${y} is the dark background, got ${img.px(x,y)}`);
 // Nothing white anywhere (text is off-white at most): sampled on a fine grid.
 let whitest=0;
 for(let y=0;y<h;y+=3)for(let x=0;x<w;x+=3)whitest=Math.max(whitest,Math.min(...img.px(x,y)));
 assert(whitest<250,`${label}: no white on screen (whitest ${whitest})`);
}
const bootAnimations=page=>page.evaluate(()=>document.getAnimations().map(a=>a.animationName).filter(n=>/^gs26-boot/.test(n||'')));

const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
try {
 // 1 + 2. Wasm held back, slow-start message, then the app draws.
 {
  const context=await browser.newContext({viewport:{width:1024,height:700}});
  await context.addInitScript(tracker);
  await context.addInitScript(()=>{window.__gs26BootTimeoutMs=1500;});
  const page=await context.newPage();
  const errors=[];page.on('pageerror',e=>errors.push(e.message));
  let release;const gate=new Promise(r=>{release=r;});let wasmAsked=false;
  await page.route(/\.wasm(\?|$)/,async route=>{wasmAsked=true;await gate;await route.continue();});
  await page.goto(origin+'/',{waitUntil:'commit'});
  await page.locator('#gs26-boot').waitFor({state:'visible'});
  await samplePaint(page,'first paint');
  const boot=await page.evaluate(()=>({
   body:getComputedStyle(document.body).backgroundColor,html:getComputedStyle(document.documentElement).backgroundColor,
   text:document.getElementById('gs26-boot').innerText.replace(/\s+/g,' ').trim(),
   scheme:document.querySelector('meta[name=color-scheme]')?.content,theme:document.querySelector('meta[name=theme-color]')?.content,
   ring:(()=>{const r=document.querySelector('#gs26-boot i').getBoundingClientRect();return {x:r.x+r.width/2-innerWidth/2,y:r.y,w:r.width};})(),
   main:document.getElementById('main').childElementCount,
   made:{...window.__bootTrack.made}}));
  assert.equal(boot.body,'rgb(2, 6, 23)');assert.equal(boot.html,'rgb(2, 6, 23)');
  assert.equal(boot.scheme,'dark');assert.equal(boot.theme,'#020617');
  assert.match(boot.text,/UBSEDS GS/);assert.match(boot.text,/Loading/);
  assert(Math.abs(boot.ring.x)<2&&boot.ring.w>=24,'spinner centred '+JSON.stringify(boot.ring));
  assert.equal(boot.main,0,'the app has not drawn yet');
  assert.deepEqual(await bootAnimations(page),['gs26-boot-spin'],'the spinner spins');
  assert.deepEqual(boot.made,{timers:1,intervals:0,frames:0,listeners:2,observers:1},'what the loader set up '+JSON.stringify(boot.made));
  // The slow-start message after the shortened timeout, still spinning.
  await page.locator('#gs26-boot-retry').waitFor({state:'visible',timeout:5000});
  assert.match(await page.locator('#gs26-boot-help').innerText(),/taking longer than usual/);
  assert.deepEqual(await bootAnimations(page),['gs26-boot-spin'],'a slow start keeps spinning');
  await samplePaint(page,'slow start');
  assert(wasmAsked,'the Wasm was requested and held');
  // The app draws: everything of the screen is gone.
  release();
  await page.waitForFunction(()=>document.getElementById('main').childElementCount>0,null,{timeout:60000});
  await page.locator('#gs26-boot').waitFor({state:'detached',timeout:5000});
  const after=await page.evaluate(()=>({
   left:['gs26-boot','gs26-boot-css','gs26-boot-js','gs26-boot-help','gs26-boot-retry'].filter(id=>document.getElementById(id)),
   styles:[...document.querySelectorAll('style')].filter(s=>s.textContent.includes('gs26-boot')).length,
   timers:window.__bootTrack.timers.size,listeners:window.__bootTrack.listeners.map(([,t])=>t),observers:window.__bootTrack.observers.size,
   body:getComputedStyle(document.body).backgroundColor}));
  assert.deepEqual(after.left,[],'no element of the startup screen is left');
  assert.equal(after.styles,0,'its stylesheet is gone');
  assert.deepEqual(await bootAnimations(page),[],'no startup animation runs');
  assert.equal(after.timers,0,'its timer is cleared');
  assert.deepEqual(after.listeners,[],'its window listeners are removed');
  assert.equal(after.observers,0,'its observer is disconnected');
  // The app's theme takes over (the default dark theme is #030712): still dark.
  assert(after.body.match(/\d+/g).slice(0,3).every(v=>Number(v)<40),'the app keeps a dark background '+after.body);
  await page.waitForTimeout(500);
  assert.deepEqual(await bootAnimations(page),[],'still no startup animation');
  console.log(JSON.stringify({boot,after,errors}));
  await context.close();
 }
 // 3. Missing Wasm: failure message, Retry reloads.
 {
  const context=await browser.newContext({viewport:{width:390,height:844}});
  await context.addInitScript(()=>{window.__gs26BootTimeoutMs=1500;});
  const page=await context.newPage();
  await page.route(/\.wasm(\?|$)/,route=>route.fulfill({status:404,body:''}));
  await page.goto(origin+'/');
  await page.locator('#gs26-boot').waitFor({state:'visible'});
  await page.locator('#gs26-boot-retry').waitFor({state:'visible',timeout:6000});
  // The failure, not the slow-start message, once the start-up has failed (at the latest after the timeout).
  await page.waitForFunction(()=>document.getElementById('gs26-boot').className==='failed',null,{timeout:6000});
  await page.waitForTimeout(1800); // past the timeout: the slow-start message does not replace the failure
  const failed=await page.evaluate(()=>({help:document.getElementById('gs26-boot-help').innerText,ring:getComputedStyle(document.querySelector('#gs26-boot i')).display,main:document.getElementById('main').childElementCount}));
  assert.match(failed.help,/could not be loaded from the station/);
  assert.equal(failed.ring,'none','the spinner stops');
  assert.equal(failed.main,0);
  assert.deepEqual(await bootAnimations(page),[],'nothing animates on the failure screen');
  await samplePaint(page,'failure');
  const reload=page.waitForEvent('framenavigated');
  await page.locator('#gs26-boot-retry').click();
  await reload;
  await page.locator('#gs26-boot').waitFor({state:'visible'});
  console.log(JSON.stringify({failed}));
  await context.close();
 }
 // Reduced motion with a slow start: the ring pulses instead of spinning.
 {
  const context=await browser.newContext({viewport:{width:390,height:844},reducedMotion:'reduce'});
  const page=await context.newPage();
  await page.route(/\.wasm(\?|$)/,()=>{});
  await page.goto(origin+'/',{waitUntil:'domcontentloaded'});
  await page.locator('#gs26-boot').waitFor({state:'visible'});
  assert.deepEqual(await bootAnimations(page),['gs26-boot-pulse'],'reduced motion pulses');
  await context.close();
 }
 console.log('PASS startup screen: dark first paint with spinner, slow-start and failure Retry, nothing of it left once the app draws');
} finally {await browser.close();server.close();}

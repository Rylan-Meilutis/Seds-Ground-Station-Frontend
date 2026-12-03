// Popups (toast.rs): slide in, fade out, hold while hovered / touched /
// focused, reduced motion, and the card radius of every severity. Actual
// Wasm against a synthetic API/socket; no station or hardware.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/operation-workflow.mjs','utf8');
const boundary=source.indexOf('\ntry {\n const context=');
if(boundary<0)throw Error('Operation fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture+=`
const shots=process.env.GS_NOTIFICATION_SCREENSHOTS||process.env.GS_UI_ARTIFACTS||'';
let nextId=100;
async function open(options){
 const context=await browser.newContext(options);
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const sockets=new Set();await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{sockets.add(socket);socket.onClose(()=>sockets.delete(socket));});
 const page=await context.newPage(),errors=[];page.on('pageerror',error=>errors.push(error.message));
 await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
 const send=frame=>{for(const socket of sockets)socket.send(JSON.stringify(frame));};
 const notify=async message=>{const id=++nextId;send({ty:'Notification',data:{id,timestamp_ms:Date.now(),message,persistent:false}});
  const toast=page.locator('.gs26-toast[data-severity=info]').filter({hasText:message});await toast.waitFor();return toast;};
 return {context,page,errors,send,notify};
}
const animation=toast=>toast.evaluate(e=>{const s=getComputedStyle(e);return {name:s.animationName,duration:s.animationDuration,phase:e.dataset.phase,held:e.dataset.held,opacity:s.opacity}});
// Records the element's fade as it starts (it is removed ~0.3 s later).
const watchFade=toast=>toast.evaluate(e=>{e.__fade=new Promise(resolve=>{const seen=()=>{if(e.dataset.phase!=='leaving')return false;const s=getComputedStyle(e);resolve({name:s.animationName,duration:s.animationDuration});return true;};
 if(!seen())new MutationObserver((_,o)=>{if(seen())o.disconnect();}).observe(e,{attributes:true,attributeFilter:['data-phase']});});window.__fades=window.__fades||[];window.__fades.push(e.__fade);return window.__fades.length-1;});
const fadeOf=(page,index)=>page.evaluate(i=>window.__fades[i],index);
const radius=locator=>locator.first().evaluate(e=>getComputedStyle(e).borderTopLeftRadius);
const stays=async(toast,ms,why)=>{await new Promise(r=>setTimeout(r,ms));assert.equal(await toast.count(),1,why);assert.notEqual((await animation(toast)).phase,'leaving',why+': no fade while held');};
try {
 // Desktop: mouse hover and keyboard focus.
 {
  const {context,page,errors,notify}=await open({viewport:{width:1280,height:900}});
  const token=await page.evaluate(()=>getComputedStyle(document.documentElement).getPropertyValue('--gs-radius-lg').trim());
  assert.equal(token,'14px','card radius token');

  // Slide in: the enter animation starts off to the side and ends in place.
  const plain=await notify('Igniter fired: current rose to 5.9 A (estimated)');
  const enter=await plain.evaluate(e=>{const a=e.getAnimations().find(a=>a.animationName==='gs26-toast-in');if(!a)return null;a.pause();a.currentTime=0;const start=getComputedStyle(e).transform;a.finish();return {start,end:getComputedStyle(e).transform};});
  assert(enter,'slide-in animation runs');
  assert.notEqual(enter.start,'none','starts displaced');
  assert(/^matrix\\(1, 0, 0, 1, [1-9]/.test(enter.start),'starts to the right: '+enter.start);
  assert(enter.end==='none'||enter.end==='matrix(1, 0, 0, 1, 0, 0)','ends in place: '+enter.end);
  assert.equal(await radius(plain),token,'info popup radius');

  // Fade out after 5 s without interaction, then removal.
  const plainFade=await watchFade(plain);
  await plain.waitFor({state:'detached',timeout:8000});
  const leaving=await fadeOf(page,plainFade);
  assert.equal(leaving.name,'gs26-toast-out','fades out');assert.equal(leaving.duration,'0.28s');

  // Hover holds it past its 5 s; leaving resumes, fades and removes it.
  const hovered=await notify('Hovered notice');
  await hovered.hover();
  assert.equal((await animation(hovered)).held,'true','hover holds');
  await stays(hovered,6500,'hovered popup stays past 5 s');
  await page.mouse.move(5,450);
  assert.equal((await animation(hovered)).held,'false');
  await stays(hovered,1500,'at least 2 s more after the hover ends');
  await hovered.waitFor({state:'detached',timeout:4000});

  // A hover during the fade cancels it (no second slide-in).
  const late=await notify('Rescued notice');
  await new Promise(r=>setTimeout(r,500));const lateBox=await late.boundingBox();
  await page.waitForFunction(()=>[...document.querySelectorAll('.gs26-toast[data-phase=leaving]')].some(e=>e.textContent.includes('Rescued notice')),null,{polling:'raf',timeout:7000});
  // Straight onto it: the fade lasts 0.28 s.
  await page.mouse.move(lateBox.x+lateBox.width/2,lateBox.y+lateBox.height/2);
  const rescued=await animation(late);
  assert.equal(rescued.phase,'resumed','fade cancelled by the hover');
  assert.equal(rescued.name,'none');assert.equal(rescued.opacity,'1');
  await stays(late,2500,'rescued popup stays while hovered');
  await page.mouse.move(5,450);
  await late.waitFor({state:'detached',timeout:5000});

  // Keyboard focus inside holds it; leaving focus resumes.
  const focused=await notify('Focused notice');
  await focused.locator('.gs26-dismiss').focus();
  assert.equal((await animation(focused)).held,'true','focus holds');
  await stays(focused,6000,'focused popup stays past 5 s');
  await page.evaluate(()=>document.activeElement.blur());
  // About 4.7 s were left when the focus arrived.
  await focused.waitFor({state:'detached',timeout:7000});

  // The dismiss button fades the popup out at once.
  const closing=await notify('Dismissed notice');
  const closingFade=await watchFade(closing);
  await closing.locator('.gs26-dismiss').click();
  await closing.waitFor({state:'detached',timeout:1500});
  assert.equal((await fadeOf(page,closingFade)).name,'gs26-toast-out','dismiss fades out');
  assert.deepEqual(errors,[]);await context.close();
 }
 // Phone: touch hold, every severity's radius, screenshots.
 {
  const {context,page,errors,send,notify}=await open({viewport:{width:390,height:844},deviceScaleFactor:3,isMobile:true,hasTouch:true});
  const cdp=await context.newCDPSession(page);
  const touched=await notify('Igniter fired: current rose to 5.9 A (estimated)');
  await new Promise(r=>setTimeout(r,400));
  if(shots)await page.screenshot({path:shots+'/notification-info-iphone.png'});
  const box=await touched.locator('.gs26-message-body').boundingBox();
  const point={x:box.x+box.width/2,y:box.y+box.height/2};
  await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[point]});
  assert.equal((await animation(touched)).held,'true','a touch held on the popup holds it');
  await stays(touched,6500,'touched popup stays past 5 s');
  await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
  assert.equal((await animation(touched)).held,'false');
  await touched.waitFor({state:'detached',timeout:7000});

  send({ty:'Warning',data:{timestamp_ms:Date.now(),message:'Tank pressure above target'}});
  const warning=page.locator('.gs26-toast[data-severity=warning]');await warning.waitFor();
  await new Promise(r=>setTimeout(r,400));
  if(shots)await page.screenshot({path:shots+'/notification-warning-iphone.png'});
  assert.equal(await radius(warning),'14px','warning popup radius');
  assert.equal(await radius(warning.getByRole('button',{name:'View'})),'10px','popup buttons use the button radius');
  await new Promise(r=>setTimeout(r,5500));
  assert.equal(await warning.count(),1,'warnings stay until dismissed');
  send({ty:'Error',data:{timestamp_ms:Date.now(),message:'Board abort: VB tank PT disconnected'}});
  await page.getByRole('button',{name:/^Errors: /}).click();
  const errorCard=page.locator('.gs26-alert-card[data-severity=error]').filter({hasText:'Board abort: VB tank PT disconnected'});
  await errorCard.waitFor();
  if(shots)await page.screenshot({path:shots+'/notification-error-iphone.png'});
  assert.equal(await radius(errorCard),'14px','error card radius');
  await warning.getByRole('button',{name:'Dismiss warning notification'}).click();
  await warning.waitFor({state:'detached',timeout:1500});
  await page.getByRole('button',{name:/^Warnings: /}).click();
  const warningCard=page.locator('.gs26-alert-card[data-severity=warning]');await warningCard.first().waitFor();
  assert.equal(await radius(warningCard),'14px','warning card radius');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no horizontal scroll');
  assert.deepEqual(errors,[]);await context.close();
 }
 // Reduced motion: no slide, a short fade.
 {
  const {context,page,errors,notify}=await open({viewport:{width:1280,height:900},reducedMotion:'reduce'});
  const toast=await notify('Reduced motion notice');
  assert.equal((await animation(toast)).name,'none','no slide-in');
  const reducedFade=await watchFade(toast);
  await toast.waitFor({state:'detached',timeout:8000});
  const fade=await fadeOf(page,reducedFade);
  assert.equal(fade.name,'gs26-toast-out');assert.equal(fade.duration,'0.12s','quick fade');
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS popups: slide-in, fade-out, hover/touch/focus hold and resume, fade cancelled by interaction, dismiss fade, reduced motion, 14px radius for info/warning/error');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

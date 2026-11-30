// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings > General > Lock screen status says only what is missing on this device.
// The web build has no lock-screen status; the test stands in the phone's
// capability with window.__gs26LiveStatusCapability (native codes:
// availability 2 on / 1 turned off / 0 none; live_updates 2 / 1 off / 0 too old).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 const shots=process.env.GS_SETTINGS_SELECT_SHOTS||process.env.GS_UI_ARTIFACTS;
 async function open(capability,mode){
  const context=await browser.newContext({viewport:{width:1280,height:1000}});
  await context.addInitScript(({session,origin,capability,mode})=>{window.__gs26LiveStatusCapability=capability;localStorage.setItem('navigation-style','sidebar');localStorage.setItem('settings-client-section','general');if(mode)localStorage.setItem('gs_live_activity_mode',mode);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,capability,mode});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');await page.getByRole('link',{name:'Settings',exact:true}).click();
  const card=page.locator('[data-settings-card="live-activity"]');await card.waitFor();
  return {context,page,errors,card};
 }
 async function state(card){
  return card.evaluate(c=>({
   pressed:[...c.querySelectorAll('button')].filter(b=>b.getAttribute('aria-pressed')==='true').map(b=>b.textContent),
   disabled:[...c.querySelectorAll('button')].filter(b=>b.disabled).map(b=>b.textContent),
   note:c.querySelector('[data-live-status-note]')?.textContent??null,
   kind:c.querySelector('[data-live-status-note]')?.dataset.liveStatusNote??null}));
 }
 const ios=(os_version,in_build,availability)=>({platform:'ios',os_version,in_build,availability});
 const cases=[
  ['supported iPhone',ios('26.4',true,2),null,{pressed:['During operations'],disabled:[],note:null,kind:null}],
  ['iOS too old',ios('15.8',false,0),null,{pressed:['Off'],disabled:['During operations','While connected'],note:'Needs iOS 16.2 or later (this device runs iOS 15.8).',kind:'blocking'}],
  ['build without the Live Activity',ios('26.4',false,0),'connected',{pressed:['Off'],disabled:['During operations','While connected'],note:"This build doesn't include the Live Activity.",kind:'blocking'}],
  ['Live Activities turned off',ios('26.4',true,1),null,{pressed:['During operations'],disabled:[],note:'Live Activities are off for this app. Turn them on in iOS Settings to see the status on the lock screen.',kind:'warning'}],
  ['Android 16 with Live Updates',{platform:'android',os_version:'16',in_build:true,availability:2,live_updates:2},null,{pressed:['During operations'],disabled:[],note:null,kind:null}],
  ['Android 14',{platform:'android',os_version:'14',in_build:true,availability:2,live_updates:0},null,{pressed:['During operations'],disabled:[],note:'Shows as an ongoing notification. Live Updates (the status-bar chip) need Android 16 or later (this device runs Android 14).',kind:'info'}],
  ['Android notifications off',{platform:'android',os_version:'16',in_build:true,availability:1,live_updates:2},null,{pressed:['During operations'],disabled:[],note:'Notifications are off for this app. Allow them in Android Settings to see the status on the lock screen.',kind:'warning'}],
 ];
 for(const [name,capability,mode,expected] of cases){
  const {context,page,errors,card}=await open(capability,mode);
  assert.deepEqual(await state(card),expected,name);
  if(expected.kind==='blocking'){
   // The saved choice is kept for a device or build that can show it.
   assert.equal(await page.evaluate(()=>localStorage.getItem('gs_live_activity_mode')),mode,name+': saved choice untouched');
   if(shots&&mode){await page.setViewportSize({width:440,height:956});await card.scrollIntoViewIfNeeded();await card.screenshot({path:shots+'/after-lock-screen-not-in-build-440.png'});}
  }
  if(name==='supported iPhone'){
   // Off hides nothing here and the choice saves.
   await card.getByRole('button',{name:'While connected',exact:true}).click();
   assert.equal(await page.evaluate(()=>localStorage.getItem('gs_live_activity_mode')),'connected');
   if(shots){await page.setViewportSize({width:440,height:956});await card.scrollIntoViewIfNeeded();await card.screenshot({path:shots+'/after-lock-screen-supported-440.png'});}
  }
  assert.deepEqual(errors,[]);await context.close();
 }
 // Without a capability the web build shows no card (as before).
 {
  const context=await browser.newContext({viewport:{width:1280,height:1000}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('settings-client-section','general');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage();await page.goto(origin+'/dashboard');await page.getByRole('link',{name:'Settings',exact:true}).click();
  await page.getByLabel('Theme Preset',{exact:true}).waitFor();
  assert.equal(await page.locator('[data-settings-card="live-activity"]').count(),0);
  await context.close();
 }
 console.log('PASS lock screen status: a note only for what is missing (old iOS with its version, a build without the Live Activity, turned off, Android Live Updates), choices disabled with Off shown when it cannot run');
}finally{await browser.close();server.close();}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

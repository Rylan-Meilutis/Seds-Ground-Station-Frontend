// The station's fill mass limit (GSE status `fill_mass_limit`): the reopen button
// (grey with its reason, then confirmed POST), the switch grey while unavailable, its note while
// the limit cannot be watched (also unlocked), the reason and note while it refuses to open, its switch behind its own confirmation (Cancel
// posts nothing), the red "ignored" notice on every page, the switch back without a
// question, no switch for a viewer, nothing from a station without the field.
// Actual Wasm against the synthetic station of valve-toggle-browser.mjs.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import http from 'node:http';
import path from 'node:path';

const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const test=async({server,origin,browser,session,dashboardLayout,setPolicy,setGse})=>{
 try{
  const policy={key_enabled:true,software_buttons_enabled:true,controls:[{cmd:'Abort',enabled:true,blink:'none',actuated:false}]};setPolicy(policy);
  const confirm={title:'Ignore the fill mass limit?',message:'The fill valve may open above 8.9 kg.',button:'Ignore the limit'};
  const limit=(ignored)=>({limit_kg:8.9,release_below_kg:8.6,release_hold_s:10,cell:'kg50',reading_kg:9.05,watched:true,note:'The limit always reads the 50 kg cell.',locked:!ignored,
   ignored:ignored?{by:'ui-test',at_ms:Date.now(),reading_kg:9.05}:null,refuses_open:!ignored,reason:ignored?null:'Fill valve stays closed: 9.05 kg is at the 8.9 kg limit.',
   ignored_notice:ignored?'Fill mass limit ignored':null,storage_error:false,
   switch:{label:ignored?'Use the limit again':'Ignore the limit…',on:ignored,path:'/api/gse/fill-mass-limit/ignore',permission:'Nitrous',confirm:ignored?null:confirm}});
  let current=null;const status=()=>({phase:'idle',fill_mass_limit:current});
  setGse(status());
  const posts=[];
  const open=async(who)=>{
   const context=await browser.newContext({viewport:{width:1280,height:900}});
   session.permissions.send_commands=who!=='viewer';const shown=session; // The fixture serves this session too.
   await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(i,b)=>{try{return new URL(i,b);}catch{return null;}};},{session:shown,origin});
   await context.routeWebSocket(u=>u.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(u=>u.pathname==='/ws',s=>{const t=setInterval(()=>s.send(JSON.stringify({ty:'ActionPolicy',data:policy})),200);s.onClose(()=>clearInterval(t));});
   await context.route('**/api/gse/fill-mass-limit/ignore',async route=>{const body=JSON.parse(route.request().postData()||'{}');posts.push(body);current=limit(body.ignore);setGse(status());await route.fulfill({status:200,contentType:'application/json',body:JSON.stringify(current)});});
   const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
   await page.goto(origin+'/dashboard');
   return {context,page,errors};
  };
  // A station without the field: nothing.
  {const {context,page}=await open('operator');await page.waitForTimeout(3000);
   assert.equal(await page.locator('[data-fill-mass-limit]').count(),0,'no field, no notice');await context.close();}
  current=limit(false);setGse(status());
  // Unlocked, but the station cannot watch the limit: its note, no switch.
  current={...limit(false),locked:false,refuses_open:false,reason:null,watched:false,reading_kg:null,note:'The fill mass limit cannot be watched: no live 50 kg cell reading'};setGse(status());
  {const {context,page}=await open('operator');const notice=page.locator('[data-fill-mass-limit]');await notice.waitFor({timeout:20000});
   assert.equal(await notice.getAttribute('data-fill-mass-limit'),'not-watched');
   assert.match(await notice.innerText(),/cannot be watched: no live 50 kg cell reading/);
   assert.equal(await page.locator('[data-fill-mass-limit-switch]').count(),0,'nothing to switch while nothing is locked');await context.close();}
  current=limit(false);setGse(status());
  // A viewer sees the reason, never the switch.
  {const {context,page}=await open('viewer');const notice=page.locator('[data-fill-mass-limit]');await notice.waitFor({timeout:20000});
   assert.match(await notice.innerText(),/9\.05 kg is at the 8\.9 kg limit/);
   assert.equal(await page.locator('[data-fill-mass-limit-switch]').count(),0,'no switch without the permission');await context.close();}
  const {context,page,errors}=await open('operator');
  const notice=page.locator('[data-fill-mass-limit]');await notice.waitFor({timeout:20000});
  assert.equal(await notice.getAttribute('data-fill-mass-limit'),'refuses-open');
  const text=await notice.innerText();
  assert.match(text,/Fill valve stays closed/);assert.match(text,/The limit always reads the 50 kg cell\./);
  // Colours from the theme: the error colours while ignored, the warning colours before.
  const paint=()=>notice.evaluate(n=>({role:n.getAttribute('role'),bg:getComputedStyle(n).backgroundColor,border:getComputedStyle(n).borderTopColor}));
  const refusing=await paint();assert.equal(refusing.role,'status','refusing to open is a status, not the alert');
  const dialogs=page.locator('[role=alertdialog]:visible');
  await page.locator('[data-fill-mass-limit-switch]').click();
  assert.equal(await dialogs.count(),1,'the station confirmation shows');
  assert.equal(await dialogs.first().locator('h2').innerText(),confirm.title);
  assert.equal(await dialogs.first().locator('p').innerText(),confirm.message);
  await dialogs.first().getByRole('button',{name:'Cancel'}).click();
  await page.waitForTimeout(400);assert.deepEqual(posts,[],'Cancel posts nothing');
  await page.locator('[data-fill-mass-limit-switch]').click();
  await dialogs.first().getByRole('button',{name:confirm.button}).click();
  await page.waitForFunction(()=>document.querySelector('[data-fill-mass-limit]')?.dataset.fillMassLimit==='ignored',null,{timeout:10000});
  assert.deepEqual(posts,[{ignore:true}]);
  assert.match(await notice.innerText(),/Fill mass limit ignored/);
  const ignored=await paint();assert.equal(ignored.role,'alert','an ignored limit is the alert');
  assert.notDeepEqual([ignored.bg,ignored.border],[refusing.bg,refusing.border],'an ignored limit takes the error colours');
  // On every page.
  await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
  await page.waitForTimeout(500);assert.equal(await page.locator('[data-fill-mass-limit="ignored"]:visible').count(),1,'shown on the Actions page too');
  await page.locator('[data-fill-mass-limit-switch]').click();await page.waitForTimeout(600);
  assert.equal(await dialogs.count(),0,'turning the limit back on asks nothing');
  assert.deepEqual(posts,[{ignore:true},{ignore:false}]);
  await page.waitForFunction(()=>document.querySelector('[data-fill-mass-limit]')?.dataset.fillMassLimit==='refuses-open',null,{timeout:10000});
  // Locked: the station's reopen button, grey with its reason until the mass allows it.
  const reopenConfirm={title:'Allow Nitrous again?',message:'Nitrous opens are allowed again; nothing opens now.',button:'Allow Nitrous again'};
  // The station serves the switch available while locked; `switchOff` is the station saying it is not.
  const lockedAt=(ready,switchOff=false)=>({...limit(false),release_ready:ready,reason:ready?'The mass is now below 8.7 kg; press Allow Nitrous again.':'Nitrous is locked until the mass drops.',
   switch:{...limit(false).switch,available:!switchOff,unavailable_reason:switchOff?'The fill mass limit can be ignored only while it locks Nitrous or during a fill.':null},
   reopen:{label:'Allow Nitrous again',path:'/api/gse/fill-mass-limit/reopen',permission:'Nitrous',shown:true,available:ready,unavailable_reason:ready?null:'Nitrous can be allowed again once the 50 kg cell reads below 8.7 kg for 3 s.',confirm:reopenConfirm}});
  const reopens=[];
  await context.route('**/api/gse/fill-mass-limit/reopen',async route=>{reopens.push(route.request().headers()['authorization']||'');current={...limit(false),locked:false,refuses_open:false,reason:null,note:null,switch:{...limit(false).switch,available:true}};setGse(status());await route.fulfill({status:200,contentType:'application/json',body:JSON.stringify(current)});});
  current=lockedAt(false);setGse(status());
  const reopen=page.locator('[data-fill-mass-limit-reopen]');await reopen.waitFor({timeout:10000});
  assert.equal(await reopen.innerText(),'Allow Nitrous again');
  assert.equal(await reopen.isDisabled(),true,'grey until the mass allows it');
  assert.match(await notice.innerText(),/below 8\.7 kg for 3 s/);
  assert.equal(await page.locator('[data-fill-mass-limit-switch]').isDisabled(),false,'locked, the station serves the switch available');
  assert.doesNotMatch(await notice.innerText(),/can be ignored only while/);
  // The station says the switch is unavailable: grey with its reason.
  current=lockedAt(false,true);setGse(status());
  await page.waitForFunction(()=>document.querySelector('[data-fill-mass-limit-switch]')?.disabled===true,null,{timeout:10000});
  assert.match(await notice.innerText(),/can be ignored only while it locks Nitrous/);
  current=lockedAt(true);setGse(status());
  await page.waitForFunction(()=>document.querySelector('[data-fill-mass-limit-reopen]')?.disabled===false,null,{timeout:10000});
  await reopen.click();
  assert.equal(await dialogs.count(),1,'the station confirmation shows');
  assert.equal(await dialogs.first().locator('h2').innerText(),reopenConfirm.title);
  // The mass rises again while the dialog is open: the dialog ends and does not come back by itself.
  current=lockedAt(false);setGse(status());
  await page.waitForFunction(()=>!document.querySelector('[role=alertdialog]'),null,{timeout:10000});
  current=lockedAt(true);setGse(status());
  await page.waitForFunction(()=>document.querySelector('[data-fill-mass-limit-reopen]')?.disabled===false,null,{timeout:10000});
  await page.waitForTimeout(2500);assert.equal(await dialogs.count(),0,'a stale confirmation does not return');
  assert.deepEqual(reopens,[],'nothing posted');
  await reopen.click();assert.equal(await dialogs.count(),1);
  await dialogs.first().getByRole('button',{name:'Cancel'}).click();
  await page.waitForTimeout(400);assert.deepEqual(reopens,[],'Cancel posts nothing');
  await reopen.click();await dialogs.first().getByRole('button',{name:reopenConfirm.button}).click();
  await page.waitForFunction(()=>!document.querySelector('[data-fill-mass-limit-reopen]'),null,{timeout:10000});
  assert.equal(reopens.length,1,'one POST');assert.match(reopens[0],/ui-token/,'with the session token');
  assert.deepEqual(errors,[],'page errors');
  await context.close();
  // A viewer without the Nitrous permission: the reason, neither button.
  current=lockedAt(true);setGse(status());
  {const {context,page}=await open('viewer');const notice=page.locator('[data-fill-mass-limit]');await notice.waitFor({timeout:20000});
   assert.match(await notice.innerText(),/press Allow Nitrous again/);
   assert.equal(await page.locator('[data-fill-mass-limit-reopen]').count(),0,'no reopen button without the permission');
   assert.equal(await page.locator('[data-fill-mass-limit-switch]').count(),0,'no switch without the permission');await context.close();}
  console.log('PASS fill-mass-limit: reopen grey with its reason then confirmed POST, a stale confirmation does not return, reopen hidden for a viewer, switch available while locked and grey when the station says so, cannot-be-watched note while unlocked, station reason and note, confirmed ignore, red on every page, switch back without asking, hidden for a viewer');
 }finally{await browser.close();server.closeAllConnections?.();await new Promise(r=>server.close(r));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;},setGse:g=>{gseStatus=g;}});')(name=>import(name),assert,fs,http,path,process,test);

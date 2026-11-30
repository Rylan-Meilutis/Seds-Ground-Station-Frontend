// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// The proximity lock lives in Settings > Ground Station > Safety (status, this device, the
// station's settings), not on the Actions page; an old saved "proximity" tab opens it; the
// station's pad is a badge on the 2D map and a row in the Data tab's Positions card.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
// The station's proximity status (backend contract fixture: lock active, one device in range)
// and an antenna status with the saved pad.
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname.startsWith('/api/proximity')){if(req.method==='POST')for await(const _ of req);res.setHeader('Content-Type','application/json');res.end(fs.readFileSync('tests/fixtures/backend-contract/proximity/status-active.json','utf8'));return;}
  if(pathname==='/api/antenna/status'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({rocket:null,ground_station:{latitude:31.0035,longitude:-102.004,age_ms:800,stale:false,source:'GroundStation GPS',manual:false},rrls:null,pad:{latitude:31.0,longitude:-102.0,age_ms:0,stale:false,source:'Saved Pad (manual)',manual:true},rssi:null,gpsd_configured:true}));return;}
  if(pathname==='/api/checklists'||`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 async function open(saved){
  const context=await browser.newContext({viewport:{width:1280,height:1000}});
  await context.addInitScript(({session,origin,saved})=>{localStorage.setItem('navigation-style','sidebar');if(saved)localStorage.setItem('settings-client-section',saved);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,saved});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  return {context,page,errors};
 }
 async function safety(page){
  await page.getByRole('link',{name:'Settings',exact:true}).click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Safety',exact:true}).click();
  const status=page.locator('[data-proximity-status]');await status.waitFor();
  await page.locator('[data-proximity-status][data-proximity-state="active"]').waitFor();
  return status;
 }

 // Administrator: everything in Safety; nothing on Actions.
 {
  const {context,page,errors}=await open();
  await page.getByRole('link',{name:'Actions',exact:true}).click();
  await page.getByRole('heading',{name:'Actions',exact:true}).first().waitFor();
  await page.waitForTimeout(2500);
  assert.equal(await page.locator('[data-proximity-status],[data-proximity-actions],[data-proximity-override]').count(),0,'no proximity block on the Actions page');
  const status=await safety(page);
  const text=await status.innerText();
  assert.match(text,/1 person within 150 m of the pad \\(operator's iPhone\\)/);
  assert.match(text,/In range: operator's iPhone/);
  assert.match(text,/Pad: 31\\.00000, -102\\.00000/);
  assert.match(text,/Refused while active: /);assert.match(text,/Always allowed: /);
  await status.getByRole('button',{name:'Override proximity lock…',exact:true}).waitFor();
  await status.locator('[data-proximity-ignore-start]').waitFor();
  await status.locator('[data-proximity-device-list] summary').click();
  await status.locator('[data-proximity-devices] tr[data-state="out of range"]').waitFor();
  await page.locator('[data-proximity-user]').getByText('Take part on this device').waitFor();
  assert.equal(await page.locator('[data-proximity-enabled]').isDisabled(),false,'administrators edit the settings');
  if(artifacts)await page.screenshot({path:artifacts+'/proximity-settings-safety.png',fullPage:true});
  // The pad's button opens Administration at Station locations.
  await status.locator('[data-proximity-set-pad]').click();
  await page.getByRole('heading',{name:'Station locations',exact:true}).waitFor();
  assert.deepEqual(errors,[]);await context.close();
 }

 // An old saved "proximity" client tab opens Ground Station > Safety; the tab is gone.
 {
  const {context,page,errors}=await open('proximity');
  await page.getByRole('link',{name:'Settings',exact:true}).click();
  await page.locator('[data-proximity-status]').waitFor();
  await page.locator('[data-proximity-user]').waitFor();
  assert.equal(await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Safety',exact:true}).getAttribute('aria-pressed'),'true');
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Client',exact:true}).click();
  await page.getByRole('navigation',{name:'Settings sections'}).waitFor();
  assert.equal(await page.locator('[data-settings-tab="proximity"]').count(),0,'no separate proximity tab');
  assert.deepEqual(errors,[]);await context.close();
 }

 // An operator with command permission but not administrator sees the status and this
 // device's settings and may override or ignore a device (the same confirmations); the
 // pad and the station's settings stay administrator-only.
 {
  session.roles=[];session.permissions.send_commands=true;
  const {context,page,errors}=await open();
  const status=await safety(page);
  assert.match(await status.innerText(),/In range: operator's iPhone/);
  await status.getByRole('button',{name:'Override proximity lock…',exact:true}).waitFor();
  await status.locator('[data-proximity-ignore-start]').waitFor();
  assert.equal(await status.locator('[data-proximity-set-pad]').count(),0);
  await status.getByLabel('Reason').first().fill('pad team filling');
  await status.getByRole('button',{name:'Override proximity lock…',exact:true}).click();
  const confirm=page.locator('#gs26-proximity-override');await confirm.waitFor();
  await confirm.getByRole('button',{name:'Cancel',exact:true}).click();await confirm.waitFor({state:'detached'});
  await page.locator('[data-proximity-user]').getByText('Take part on this device').waitFor();
  assert.equal(await page.locator('[data-proximity-enabled]').isDisabled(),true,'read-only for non-administrators');
  assert.deepEqual(errors,[]);await context.close();
 }
 // A view-only session sees the status but no override or ignore controls.
 {
  session.roles=[];session.permissions.send_commands=false;
  const {context,page,errors}=await open();
  const status=await safety(page);
  assert.match(await status.innerText(),/In range: operator's iPhone/);
  assert.equal(await status.locator('[data-proximity-override],[data-proximity-ignore-start],[data-proximity-set-pad]').count(),0);
  await page.locator('[data-proximity-user]').waitFor();
  assert.deepEqual(errors,[]);await context.close();
  session.roles=['admin'];session.permissions.send_commands=true;
 }

 // The station's pad: a saved-style station badge on the 2D map, a row in Positions.
 {
  const {context,page,errors}=await open();
  await page.getByRole('link',{name:'Recovery Map',exact:true}).click();
  await page.waitForFunction(()=>Array.isArray(window.__gs26_pending_stations)&&window.__gs26_pending_stations.some(s=>s.role==='pad'),null,{timeout:20000});
  assert.deepEqual(await page.evaluate(()=>window.__gs26_pending_stations.find(s=>s.role==='pad')),{role:'pad',lat:31,lon:-102,live:false});
  await page.waitForFunction(()=>typeof stationMarkers!=='undefined'&&stationMarkers.some(s=>s.role==='pad'),null,{timeout:20000});
  assert.deepEqual(await page.evaluate(()=>stationMarkers.map(s=>[s.role,s.live])),[['gs',true],['pad',false]]);
  assert.equal(await page.evaluate(()=>STATION_LABELS.pad),'Pad');
  if(artifacts)await page.screenshot({path:artifacts+'/proximity-pad-map.png'});
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS proximity lock in Settings > Ground Station > Safety (status, this device, settings; admin, command operator, view-only), none on Actions, old proximity tab redirect, pad badge on the 2D map');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

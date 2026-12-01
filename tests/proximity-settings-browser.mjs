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
// proximityStatus: the station's status the tests swap (null: the contract fixture as is).
fixture=fixture.replace("let lists={","globalThis.proximityStatus=null;globalThis.positions={version:1,revision:0,ground_station:null,rrls:null,pad:null,rocket:null,rocket_mode:'auto',launch_site:null,launch_site_supported:true};globalThis.positionPosts=0;let lists={");
// Station locations: saving a pad makes it the proximity lock's centre, as the station does.
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/station_positions'){res.setHeader('Content-Type','application/json');
    if(req.method==='POST'){let raw='';for await(const c of req)raw+=c;const d=JSON.parse(raw);globalThis.positionPosts++;const p=globalThis.positions;globalThis.positions={...p,revision:p.revision+1,ground_station:d.ground_station,rrls:d.rrls,pad:d.pad,rocket:d.rocket,rocket_mode:d.rocket_mode,updated_at_ms:Date.now(),updated_by:'ui-test'};
     const status=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/proximity/status-active.json','utf8'));status.pad=d.pad?{lat_deg:d.pad.latitude,lon_deg:d.pad.longitude}:null;globalThis.proximityStatus=status;}
    res.end(JSON.stringify(globalThis.positions));return;}
  if(pathname==='/api/checklists'||`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname.startsWith('/api/proximity')){if(req.method==='POST')for await(const _ of req);res.setHeader('Content-Type','application/json');res.end(globalThis.proximityStatus?JSON.stringify(globalThis.proximityStatus):fs.readFileSync('tests/fixtures/backend-contract/proximity/status-active.json','utf8'));return;}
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
  await page.locator('.gs26-station-subhead').getByRole('heading',{name:'Safety',exact:true}).waitFor();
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
  assert.equal(await page.locator('[data-proximity-enabled]').count(),0,'the station settings are not shown, not even read only, to non-administrators');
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

 // A participating device the station has as unknown (no recent fix): one short line in the
 // Actions tab, for accounts that may send commands and for the device's own user; nothing
 // page-wide, nothing for a view-only account; it clears by itself with a fresh fix.
 {
  const stale=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/proximity/status-active.json','utf8'));
  stale.devices[1]={...stale.devices[1],state:'unknown',name:"rylan's iPhone",user:'rylan',unknown_reason:'cannot tell: no recent location fix on the device'};
  const fresh=structuredClone(stale);fresh.devices[1].state='out_of_range';delete fresh.devices[1].unknown_reason;
  const line="Proximity lock: rylan's iPhone location is stale and won't be used.";
  const accounts=[['admin',{roles:['admin'],permissions:{view_data:true,send_commands:true},username:'ui-test'},true],
   ['operator',{roles:[],permissions:{view_data:true,send_commands:true},username:'operator'},true],
   ['the device user',{roles:[],permissions:{view_data:true,send_commands:false},username:'rylan'},true],
   ['view-only',{roles:[],permissions:{view_data:true,send_commands:false},username:'viewer'},false]];
  const saved=structuredClone(session);
  for(const [who,account,sees] of accounts){
   Object.assign(session,saved,account);globalThis.proximityStatus=stale;
   const {context,page,errors}=await open();
   const actionsLink=page.getByRole('link',{name:'Actions',exact:true});
   await page.waitForTimeout(1500);
   // Never page-wide: not on the dashboard's other pages.
   await page.getByRole('link',{name:'Recovery Map',exact:true}).click();await page.waitForTimeout(1500);
   assert.equal(await page.getByText(line,{exact:true}).count(),0,who+': no banner outside the Actions tab');
   if(await actionsLink.count()){
    await actionsLink.click();
    await page.getByRole('heading',{name:'Actions',exact:true}).first().waitFor();
    const warning=page.locator('[data-proximity-stale]');
    if(sees){
     await warning.waitFor({timeout:20000});
     assert.equal((await warning.innerText()).trim().split('\\n')[0],line,who);
     assert.doesNotMatch(await warning.innerText(),/cannot tell|only warn/,'detail stays behind the (i) button');
     await warning.getByRole('button',{name:'About Stale location',exact:true}).click();
     await page.getByText(/cannot tell: no recent location fix on the device/).waitFor();
     await page.keyboard.press('Escape');
     if(artifacts&&who==='operator')await page.screenshot({path:artifacts+'/proximity-stale-actions.png'});
     if(who==='admin'){
      // A fresh fix: the line goes by itself at the next status (no dismissal).
      globalThis.proximityStatus=fresh;
      await warning.waitFor({state:'detached',timeout:40000});
     }
    }else{
     await page.waitForTimeout(2500);
     assert.equal(await warning.count(),0,who+' does not see it');
    }
   }else{
    // Without command permission there is no Actions tab; the device's own user still has
    // this device's one-shot warning (proximity_lock::problems).
    assert(!sees||who==='the device user',who+' needs the Actions tab');
    console.log('NOTE '+who+': no Actions tab for this account');
   }
   assert.deepEqual(errors,[]);await context.close();
  }
  Object.assign(session,saved);globalThis.proximityStatus=null;
 }

 // The pad's "Use this device’s location" in Station locations (beside the other saved
 // positions): denied saves nothing; granted fills the draft with its accuracy, Save stores it
 // at the station and the proximity lock measures from it.
 {
  const geolocation=mode=>{Object.defineProperty(navigator,'geolocation',{configurable:true,value:{
   getCurrentPosition:(ok,fail)=>mode==='denied'?setTimeout(()=>fail({code:1,message:'User denied Geolocation'}),10):setTimeout(()=>ok({coords:{latitude:42.5,longitude:-79.25,altitude:null,accuracy:7.6}}),10),
   watchPosition:()=>1,clearWatch:()=>{}}});};
  for(const mode of ['denied','granted']){
   const {context,page,errors}=await open();
   await context.addInitScript(geolocation,mode);await page.reload();
   const status=await safety(page);
   await status.locator('[data-proximity-set-pad]').click();
   await page.getByRole('heading',{name:'Station locations',exact:true}).waitFor();
   const pad=page.getByRole('group',{name:'Pad',exact:true});
   await pad.getByRole('button',{name:'Use this device’s location',exact:true}).click();
   if(mode==='denied'){
    await page.getByRole('status').filter({hasText:/permission/i}).first().waitFor();
    assert.equal(await pad.getByLabel('Latitude (°)').inputValue(),'');
    assert.equal(globalThis.positionPosts,0,'a denied location saves nothing');
   }else{
    await page.getByText('Pad location copied from this device. Save positions to share it.',{exact:true}).waitFor();
    assert.equal(await pad.locator('.station-location-source').textContent(),'From device location, ±8 m · not saved yet');
    assert.equal(globalThis.positionPosts,0,'the location is a draft until Save');
    if(artifacts)await page.screenshot({path:artifacts+'/station-locations-pad-device.png',fullPage:true});
    await page.getByRole('button',{name:'Save positions',exact:true}).click();
    await page.getByText('Station positions saved.',{exact:true}).waitFor();
    assert.equal(globalThis.positions.pad.source,'device_location');assert.equal(globalThis.positions.pad.accuracy_m,7.6);assert.equal(globalThis.positions.pad.latitude,42.5);
    // The proximity lock now measures from the saved pad.
    await page.reload();
    const back=await safety(page);
    await back.getByText(/Pad: 42\.50000, -79\.25000/).waitFor({timeout:40000});
   }
   assert.deepEqual(errors,[]);await context.close();
  }
  globalThis.proximityStatus=null;
 }

 // The station's pad: a saved-style station badge on the 2D map, a row in Positions.
 {
  const {context,page,errors}=await open();
  await page.getByRole('link',{name:'Recovery Map',exact:true}).click();
  await page.waitForFunction(()=>Array.isArray(window.__gs26_pending_stations)&&window.__gs26_pending_stations.some(s=>s.role==='pad'),null,{timeout:20000});
  assert.deepEqual(await page.evaluate(()=>window.__gs26_pending_stations.find(s=>s.role==='pad')),{role:'pad',lat:31,lon:-102,live:false,alt_m:null,alt_ref:'unknown'});
  await page.waitForFunction(()=>typeof stationMarkers!=='undefined'&&stationMarkers.some(s=>s.role==='pad'),null,{timeout:20000});
  assert.deepEqual(await page.evaluate(()=>stationMarkers.map(s=>[s.role,s.live])),[['gs',true],['pad',false]]);
  assert.equal(await page.evaluate(()=>STATION_LABELS.pad),'Pad');
  if(artifacts)await page.screenshot({path:artifacts+'/proximity-pad-map.png'});
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS proximity lock in Settings > Ground Station > Safety (status, this device, settings; admin, command operator, view-only), stale-device line in the Actions tab only (audience, wording, clears with a fresh fix), old proximity tab redirect, pad badge on the 2D map');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

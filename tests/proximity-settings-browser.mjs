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


 // This device's participation is a per-user, per-device setting: Client > Account.
 async function account(page){
  // The Client / Ground Station choice is the first page: go back up to it.
  for(let i=0;i<3&&await page.getByRole('navigation',{name:'Settings scope'}).count()===0;i++){
   // "Settings" in the path.
   await page.locator('[data-settings-header] nav button').first().click();
   await page.waitForTimeout(200);
  }
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Client',exact:true}).click();
  await page.locator('[data-settings-scope=client],'+'[data-settings-tab="account"]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab="account"]').click();
  const user=page.locator('[data-account-proximity] [data-proximity-user]');await user.waitFor();
  return user;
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
  assert.equal(await page.locator('[data-proximity-user]').count(),0,'this device is not a station setting');
  assert.equal(await page.locator('[data-proximity-enabled]').isDisabled(),false,'administrators edit the settings');
  if(artifacts)await page.screenshot({path:artifacts+'/proximity-settings-safety.png',fullPage:true});
  // The pad's button opens Administration at Station locations.
  await status.locator('[data-proximity-set-pad]').click();
  await page.getByRole('heading',{name:'Station locations',exact:true}).waitFor();
  assert.deepEqual(errors,[]);await context.close();
 }

 // An old saved "proximity" client tab is ignored: Settings opens at the root on
 // Client (it never remembers where it was), and the tab is gone.
 {
  const {context,page,errors}=await open('proximity');
  await page.getByRole('link',{name:'Settings',exact:true}).click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Client',exact:true}).waitFor();
  assert.equal(await page.locator('[data-proximity-status]').count(),0);
  assert.equal(await page.locator('[data-settings-tab="proximity"]').count(),0,'no separate proximity tab');
  assert.equal(await page.evaluate(()=>localStorage.getItem('settings-client-section')),null,'the old saved tab is removed');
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
  assert.equal(await page.locator('[data-proximity-enabled]').count(),0,'the station settings are not shown, not even read only, to non-administrators');
  const device=await account(page);await device.getByText('Take part on this device').waitFor();
  // Device name: no disabled Save; it appears only for a changed, usable name.
  const nameField=device.getByRole('textbox',{name:/Device name shown to the station/});
  const saveName=device.getByRole('button',{name:'Save name',exact:true});
  assert.equal(await saveName.count(),0,'Save name is hidden while the name is unchanged');
  assert.equal(await device.locator('button:disabled').count(),0,'no disabled control on This device');
  const savedName=await nameField.inputValue();
  await nameField.fill(savedName+' 2');await saveName.waitFor();
  assert(await saveName.isEnabled());
  await nameField.fill('   ');await saveName.waitFor({state:'detached'});
  await device.locator('[data-proximity-name-invalid]').getByText('Enter a name of 1 to 48 characters to save it.',{exact:true}).waitFor();
  await nameField.fill(savedName);await device.locator('[data-proximity-name-invalid]').waitFor({state:'detached'});
  assert.equal(await saveName.count(),0,'back to the saved name: nothing to save');
  assert.deepEqual(errors,[]);await context.close();
 }
 // A view-only session sees the status but no override or ignore controls.
 {
  session.roles=[];session.permissions.send_commands=false;
  const {context,page,errors}=await open();
  const status=await safety(page);
  assert.match(await status.innerText(),/In range: operator's iPhone/);
  assert.equal(await status.locator('[data-proximity-override],[data-proximity-ignore-start],[data-proximity-set-pad]').count(),0);
  await account(page);
  assert.deepEqual(errors,[]);await context.close();
  session.roles=['admin'];session.permissions.send_commands=true;
 }
 // With the station's lock off, Account > This device says so once.
 {
  const off=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/proximity/status-active.json','utf8'));
  off.settings.enabled=false;globalThis.proximityStatus=off;
  const {context,page,errors}=await open();
  await page.getByRole('link',{name:'Settings',exact:true}).click();
  const device=await account(page);
  await device.getByText('The station has the proximity lock off. Nothing is sent.').waitFor();
  assert.equal(await device.getByText('The station has the proximity lock off. Nothing is sent.').count(),1,'the lock-off line shows once');
  assert.equal(await device.locator('[data-proximity-own]').count(),0);
  globalThis.proximityStatus=null;
  assert.deepEqual(errors,[]);await context.close();
 }

 // Nothing about the lock is shown without an attempt: a stale/unknown device, someone near
 // the pad, the lock active — no toast, no banner, no line, on any page, for anyone.
 {
  const stale=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/proximity/status-active.json','utf8'));
  stale.devices[1]={...stale.devices[1],state:'unknown',name:"rylan's iPhone",user:'rylan',unknown_reason:'cannot tell: no recent location fix on the device'};
  const quiet=/location is stale|position unknown|within 150 m|entered the|Unknown devices only warn|proximity lock/i;
  const saved=structuredClone(session);
  for(const account of [{roles:['admin'],permissions:{view_data:true,send_commands:true},username:'ui-test'},{roles:[],permissions:{view_data:true,send_commands:false},username:'rylan'}]){
   Object.assign(session,saved,account);globalThis.proximityStatus=stale;
   const {context,page,errors}=await open();
   await page.waitForTimeout(3000);
   for(const tab of ['Recovery Map','Actions']){
    const link=page.getByRole('link',{name:tab,exact:true});
    if(!await link.count())continue;
    await link.click();await page.waitForTimeout(1500);
    assert.equal(await page.locator('.gs26-toast-dock,[data-actions-status],.gs26-actions-body').getByText(quiet).count(),0,account.username+' '+tab+': silent without an attempt');
    assert.equal(await page.locator('[data-proximity-toast],[data-proximity-stale]').count(),0);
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
    await page.getByRole('button',{name:'Save positions',exact:true}).click();await page.getByTestId('setting-confirm-button').click();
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
 console.log('PASS proximity lock in Settings > Ground Station > Safety (status, this device, settings; admin, command operator, view-only), silent until a refused command is tried (no toast, banner or line), old proximity tab ignored, pad badge on the 2D map');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

// Isolated fake API and synthetic browser location; never contacts a real station.
import assert from 'node:assert/strict';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
const bundle=path.resolve(process.env.GS_STATION_POSITIONS_BUNDLE||'target/station-positions-web');
let saved={version:1,revision:0,ground_station:null,rrls:null},posts=0,lastBody=null;
// The station GPS the map shows (GET /api/antenna/status); tests swap it.
let antenna={rocket:null,ground_station:null,rrls:null,rssi:null,gpsd_configured:true};
const server=http.createServer((req,res)=>{
 if(req.url==='/api/fc/launch-site'){res.setHeader('content-type','application/json');res.end(JSON.stringify({configured:saved.launch_site||null,compiled_default:{lat_deg:31.758,lon_deg:-102.046,alt_msl_m:890.016},fc_reported:null,confirmed:false,pending:!!saved.launch_site}));return;}
 if(req.url==='/api/antenna/status'){res.setHeader('content-type','application/json');res.end(JSON.stringify(antenna));return;}
 if(req.url==='/api/station_positions'){
  res.setHeader('content-type','application/json');
  if(req.method==='GET'){res.end(JSON.stringify(saved));return;}
  let body='';req.on('data',b=>{body+=b});req.on('end',()=>{
   const draft=JSON.parse(body);posts++;lastBody=draft;
   if(draft.expected_revision!==saved.revision){res.statusCode=409;res.end('Positions changed elsewhere; reload before saving');return;}
   saved={version:1,revision:saved.revision+1,ground_station:draft.ground_station,rrls:draft.rrls,pad:draft.pad,rocket:draft.rocket,rocket_mode:draft.rocket_mode,updated_at_ms:Date.now(),updated_by:'admin',launch_site:'launch_site' in draft?draft.launch_site:saved.launch_site,launch_site_supported:saved.launch_site_supported};res.end(JSON.stringify(saved));
  });return;
 }
 const name=req.url==='/'?'index.html':req.url.slice(1),file=path.resolve(bundle,name);
 if(!file.startsWith(bundle+path.sep)||!fs.existsSync(file)){res.statusCode=404;res.end();return;}
 res.setHeader('content-type',file.endsWith('.wasm')?'application/wasm':file.endsWith('.js')?'application/javascript':'text/html');fs.createReadStream(file).pipe(res);
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--js-flags=--expose-gc']});
const button=name=>({name,exact:true});
// Replaces navigator.geolocation with a recorder; `mode` decides how the one request ends.
const mockGeolocation=mode=>{
 window.__geoCalls=[];window.__watchCalls=0;
 Object.defineProperty(navigator,'geolocation',{configurable:true,value:{
  getCurrentPosition:(ok,fail,options)=>{window.__geoCalls.push(options);
   if(mode==='denied')setTimeout(()=>fail({code:1,message:'User denied Geolocation'}),10);
   else if(mode==='timeout')setTimeout(()=>fail({code:3,message:'Timeout expired'}),10);
   else if(mode==='unavailable')setTimeout(()=>fail({code:2,message:'Position unavailable'}),10);
   // A slow answer (prompt left open) arrives after garbage collection has run.
   else if(mode==='slow')setTimeout(()=>{if(typeof gc==='function')gc();setTimeout(()=>ok({coords:{latitude:42.25,longitude:-79.5,altitude:null,accuracy:20}}),50);},800);
   else if(mode==='success')setTimeout(()=>ok({coords:{latitude:42.5,longitude:-79.25,altitude:null,accuracy:7.6}}),10);
   /* 'silent': the permission prompt is never answered */},
  watchPosition:()=>{window.__watchCalls++;return 1;},clearWatch:()=>{}}});
};
async function oneShot(mode,expected,{insecure=false,clock=false}={}){
 const context=await browser.newContext();
 await context.addInitScript(mockGeolocation,mode);
 if(insecure)await context.addInitScript(()=>Object.defineProperty(window,'isSecureContext',{configurable:true,value:false}));
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 if(clock)await page.clock.install();
 await page.goto(origin);
 const rr=page.getByRole('group',{name:'RRLS',exact:true});
 await rr.getByLabel('Latitude (°)').fill('41.5');await rr.getByLabel('Longitude (°)').fill('-77.5');
 const postsBefore=posts;
 await rr.getByRole('button',button('Use this device’s location')).click();
 if(clock){
  await rr.getByRole('button',button('Locating this device…')).waitFor();
  assert(await rr.locator('input').first().isDisabled(),'inputs locked while the request is pending');
  await page.clock.fastForward(46_000);await page.clock.runFor(1_000);
 }
 await page.getByRole('status').filter({hasText:expected}).waitFor();
 // The busy state always clears; a failed request leaves the typed draft untouched.
 await rr.getByRole('button',button('Use this device’s location')).waitFor();
 assert(await rr.getByLabel('Latitude (°)').isEnabled());
 if(!['success','slow'].includes(mode)||insecure)assert.equal(await rr.getByLabel('Latitude (°)').inputValue(),'41.5');
 assert(await page.getByRole('button',button('Save positions')).isEnabled());
 const calls=await page.evaluate(()=>({geo:window.__geoCalls,watch:window.__watchCalls}));
 assert.equal(calls.watch,0,'never starts a watch');
 if(insecure)assert.equal(calls.geo.length,0,'no request outside a secure context');
 else{
  const precise={enableHighAccuracy:true,timeout:15000,maximumAge:120000},coarse={enableHighAccuracy:false,timeout:10000,maximumAge:300000};
  // Timeout and unavailable get one coarse retry; denial and answers do not.
  assert.deepEqual(calls.geo,['timeout','unavailable'].includes(mode)?[precise,coarse]:[precise],'bounded requests that accept a recent cached fix');
 }
 assert.equal(posts,postsBefore,'a location request never saves');
 assert.deepEqual(errors,[]);
 return {context,page,rr};
}
const copiedRrls=/RRLS location copied from this device( \(fix \d+ s old\))?\./;
try{
 const context=await browser.newContext({geolocation:{latitude:43.02,longitude:-78.82,accuracy:12},permissions:['geolocation']});
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.goto(origin);const gs=page.getByRole('group',{name:'GroundStation',exact:true}),rr=page.getByRole('group',{name:'RRLS',exact:true});
 await page.getByRole('button',button('Save positions')).waitFor();
 await gs.getByLabel('Latitude (°)').fill('91');await gs.getByLabel('Longitude (°)').fill('-78.8');
 await page.getByRole('button',button('Save positions')).click();await page.getByRole('status').filter({hasText:'latitude must be within'}).waitFor();assert.equal(posts,0);
 await gs.getByLabel('Latitude (°)').fill('43.0');await gs.getByLabel('Longitude (°)').fill('');
 await page.getByRole('button',button('Save positions')).click();await page.getByRole('status').filter({hasText:'GroundStation: enter both latitude and longitude'}).waitFor();assert.equal(posts,0);
 await gs.getByRole('button',button('Use this device’s location')).click();// A fix answered a second or more after it was taken (a loaded machine) also states its age.
 await page.getByText(/^GroundStation location copied from this device( \(fix \d+ s old\))?\. Save positions to share it\.$/).waitFor();
 assert.equal(await gs.getByLabel('Latitude (°)').inputValue(),'43.02');assert.equal(await gs.getByLabel('Longitude (°)').inputValue(),'-78.82');
 assert.equal(await gs.locator('.station-location-source').textContent(),'From device location, ±12 m · not saved yet');
 assert.equal(posts,0,'the device location stays a draft until Save');
 // Decimal commas are accepted for typed coordinates.
 await rr.getByLabel('Latitude (°)').fill('43,0');await rr.getByLabel('Longitude (°)').fill('-78,7');
 assert.equal(await rr.locator('.station-location-source').textContent(),'Entered manually · not saved yet');
 await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();
 assert.equal(saved.ground_station.source,'device_location');assert.equal(saved.ground_station.accuracy_m,12);
 assert.equal(saved.rrls.source,'manual');assert.equal(saved.rrls.accuracy_m,null);assert.equal(saved.rrls.latitude,43);assert.equal(saved.rrls.longitude,-78.7);assert.equal(saved.revision,1);
 await page.getByText('Last saved just now by admin.',{exact:true}).waitFor();
 await page.reload();await page.getByRole('button',button('Save positions')).waitFor();await gs.getByLabel('Latitude (°)').waitFor();
 assert.equal(await gs.getByLabel('Latitude (°)').inputValue(),'43.02');assert.equal(await rr.getByLabel('Longitude (°)').inputValue(),'-78.7');
 assert.equal(await gs.locator('.station-location-source').textContent(),'From device location, ±12 m');
 // Another station (or the paired RRLS) saved a new GroundStation position meanwhile.
 saved={...saved,revision:saved.revision+1,ground_station:{...saved.ground_station,latitude:43.5,source:'manual',accuracy_m:null}};
 await rr.getByLabel('Longitude (°)').fill('-78.6');await page.getByRole('button',button('Save positions')).click();
 await page.getByRole('status').filter({hasText:'Positions were changed elsewhere. Rows you did not edit now show the newly saved values'}).waitFor();
 assert.equal(saved.rrls.longitude,-78.7,'a stale draft never overwrites');assert.equal(await rr.getByLabel('Longitude (°)').inputValue(),'-78.6');
 assert.equal(await gs.getByLabel('Latitude (°)').inputValue(),'43.5','untouched row shows the newly saved value');
 await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();
 assert.equal(saved.ground_station.latitude,43.5,'saving RRLS kept the other GroundStation edit');assert.equal(saved.rrls.longitude,-78.6);
 // Both sides edited RRLS: the draft is kept and the contested row is named.
 saved={...saved,revision:saved.revision+1,rrls:{...saved.rrls,longitude:-78.4}};
 await rr.getByLabel('Longitude (°)').fill('-78.55');await page.getByRole('button',button('Save positions')).click();
 await page.getByRole('status').filter({hasText:'RRLS was also changed elsewhere. Your draft is kept'}).waitFor();
 assert.equal(saved.rrls.longitude,-78.4);
 await page.getByRole('button',button('Reload')).click();await page.getByText('Saved positions loaded.',{exact:true}).waitFor();assert.equal(await rr.getByLabel('Longitude (°)').inputValue(),'-78.4');
 for(const width of [320,390,844,1280]){
  await page.setViewportSize({width,height:844});
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no page overflow '+width);
  assert(await page.locator('.station-positions-admin').evaluate(e=>e.scrollWidth<=e.clientWidth),'no form overflow '+width);
  for(const b of await page.locator('button').all()){const box=await b.boundingBox();assert(box.height>=44,'touch height '+width);}
 }
 await rr.getByRole('button',button('Clear')).click();assert.equal(saved.rrls.longitude,-78.4);
 assert.equal(await rr.locator('.station-location-source').textContent(),'Not set · not saved yet');
 await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();assert.equal(saved.rrls,null);
 assert.deepEqual(errors,[]);await context.close();
 const s=await oneShot('success',copiedRrls);
 assert.equal(await s.rr.getByLabel('Latitude (°)').inputValue(),'42.5');assert.equal(await s.rr.getByLabel('Longitude (°)').inputValue(),'-79.25');
 assert.equal(await s.rr.locator('.station-location-source').textContent(),'From device location, ±8 m · not saved yet');
 assert.equal(saved.rrls,null);await s.context.close();
 const slow=await oneShot('slow',copiedRrls);
 assert.equal(await slow.rr.getByLabel('Latitude (°)').inputValue(),'42.25');await slow.context.close();
 // The remaining cases must leave the typed draft alone, so oneShot checks it.
 const fix=async (...args)=>{const r=await oneShot(...args);await r.context.close();};
 await fix('denied','Location permission for this device was denied.');
 await fix('timeout','This device has no location fix of its own (common on desktops and indoors).');
 await fix('unavailable','This device\'s location service is off or has no location source.');
 await fix('silent','No location arrived from this device in time.',{clock:true});
 await fix('success','This device\'s location needs a secure page.',{insecure:true});
 // Live station GPS: the same fix the map shows, offered only while fresh.
 {
  antenna={...antenna,ground_station:{latitude:43.0012,longitude:-78.7891,altitude_m:181.5,altitude_reference:'mean_sea_level',accuracy_m:2.6,geoid_separation_m:null,age_ms:1200,stale:false,source:'GroundStation GPS',manual:false},
   rrls:{latitude:43.1,longitude:-78.6,altitude_m:null,altitude_reference:'unknown',accuracy_m:null,geoid_separation_m:null,age_ms:0,stale:false,source:'Saved RRLS (manual)',manual:true}};
  const context=await browser.newContext();await context.addInitScript(mockGeolocation,'silent');
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin);
  const gs=page.getByRole('group',{name:'GroundStation',exact:true}),rr=page.getByRole('group',{name:'RRLS',exact:true});
  await gs.getByText('Live station GPS: ±3 m · 3-D, sea-level altitude · 1 s old',{exact:true}).waitFor();
  await rr.getByText('Live station GPS unavailable: RRLS has no fresh GPS fix; the map is showing its saved position.',{exact:true}).waitFor();
  assert(await rr.getByRole('button',button('Use live station GPS')).isDisabled(),'no fresh RRLS fix');
  const postsBefore=posts;
  await gs.getByRole('button',button('Use live station GPS')).click();
  await page.getByRole('status').filter({hasText:'GroundStation location copied from its live GPS'}).waitFor();
  assert.equal(await gs.getByLabel('Latitude (°)').inputValue(),'43.0012');assert.equal(await gs.getByLabel('Altitude (m, optional)').inputValue(),'181.5');
  assert.equal(await gs.locator('.station-location-source').textContent(),'From station GPS, ±3 m · not saved yet');
  assert.equal(posts,postsBefore,'station GPS stays a draft until Save');
  assert.deepEqual(await page.evaluate(()=>window.__geoCalls),[],'station GPS never asks this device');
  antenna={...antenna,ground_station:{...antenna.ground_station,stale:true,age_ms:60000}};
  await gs.getByText('Live station GPS unavailable: GroundStation\'s last GPS fix is 60 s old (stale).',{exact:true}).waitFor();
  assert(await gs.getByRole('button',button('Use live station GPS')).isDisabled(),'stale fix disables the button');
  assert.deepEqual(errors,[]);await context.close();
 }
 assert.equal(saved.rrls,null);
 // The pad (the proximity lock's centre) and the manual rocket position with its mode.
 {
  antenna={...antenna,rocket:{latitude:31.0,longitude:-102.0,altitude_m:null,altitude_reference:'unknown',accuracy_m:null,geoid_separation_m:null,age_ms:0,stale:false,source:'Saved rocket (manual)',manual:true}};
  const context=await browser.newContext();await context.addInitScript(mockGeolocation,'silent');
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin);
  const pad=page.getByRole('group',{name:'Pad',exact:true}),rocket=page.getByRole('group',{name:'Rocket',exact:true});
  await page.getByRole('button',button('Save positions')).waitFor();
  await pad.getByText(/proximity lock measures distance to this point/).waitFor();
  assert.equal(await pad.getByRole('button',button('Use live station GPS')).count(),0,'the pad has no live source');
  await rocket.getByText('Rocket position served now: the manual position (no rocket GPS fix).',{exact:true}).waitFor();
  assert(await rocket.getByRole('button',button('Use live rocket GPS')).isDisabled(),'a manual rocket position is not live GPS');
  await pad.getByLabel('Latitude (°)').fill('31.05');await pad.getByLabel('Longitude (°)').fill('-102.02');
  await rocket.getByLabel('Latitude (°)').fill('31.06');await rocket.getByLabel('Longitude (°)').fill('-102.02');
  await rocket.getByLabel('Rocket mode').selectOption('manual');
  await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();
  assert.equal(saved.pad.latitude,31.05);assert.equal(saved.pad.source,'manual');
  assert.equal(saved.rocket.latitude,31.06);assert.equal(saved.rocket_mode,'manual');
  await page.reload();await page.getByRole('button',button('Save positions')).waitFor();
  assert.equal(await pad.getByLabel('Latitude (°)').inputValue(),'31.05');
  assert.equal(await rocket.getByLabel('Rocket mode').inputValue(),'manual');
  for(const width of [320,1280]){
   await page.setViewportSize({width,height:844});
   assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no page overflow '+width);
  }
  assert.deepEqual(errors,[]);await context.close();
 }
 // The manual rocket position: select all, delete, retype; an emptied latitude
 // stays empty (no snap back) and is refused on Save with nothing sent.
 for(const width of [1280,390]){
  const context=await browser.newContext({viewport:{width,height:844}});await context.addInitScript(mockGeolocation,'silent');
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin);
  const rocket=page.getByRole('group',{name:'Rocket',exact:true}),lat=rocket.getByLabel('Latitude (°)'),lon=rocket.getByLabel('Longitude (°)');
  await page.getByRole('button',button('Save positions')).waitFor();
  const clear=async field=>{await field.click();await page.keyboard.press('ControlOrMeta+a');await page.keyboard.press('Backspace');await page.waitForTimeout(150);assert.equal(await field.inputValue(),'','emptied field stays empty');};
  await clear(lat);await lat.press('Tab');assert.equal(await lat.inputValue(),'');
  const postsBefore=posts;
  await page.getByRole('button',button('Save positions')).click();
  await page.getByText('Rocket: enter both latitude and longitude, or Clear the position.').waitFor();
  assert.equal(posts,postsBefore,'nothing sent for an empty latitude');
  const next=width<600?'31.07':'31.08';
  await clear(lat);await page.keyboard.type(next);
  await clear(lon);await page.keyboard.type('-102.03');
  await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();
  assert.equal(saved.rocket.latitude,Number(next));assert.equal(saved.rocket.longitude,-102.03);
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no page overflow '+width);
  assert.deepEqual(errors,[]);await context.close();
 }
 // The FC launch site: its own row beside the pad, with the same "Use this device’s location"
 // (permission, accuracy) and a confirmation before a change is saved to the station.
 {
  saved={...saved,launch_site:null,launch_site_supported:true};
  for(const mode of ['denied','success']){
   const context=await browser.newContext();await context.addInitScript(mockGeolocation,mode);
   const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin);
   const site=page.getByRole('group',{name:'Launch site',exact:true});
   await site.getByText('Not set: the FC uses its compiled default',{exact:true}).waitFor();
   await site.getByText(/No setting: the FC uses its compiled default\. Compiled default: 31\.758000°/).waitFor();
   // The row sits with the other saved positions, after the pad.
   assert.deepEqual(await page.locator('.station-location-grid > fieldset').evaluateAll(f=>f.map(x=>x.dataset.positionRow)),['GroundStation','RRLS','Pad','LaunchSite','Rocket']);
   const postsBefore=posts;
   await site.getByRole('button',button('Use this device’s location')).click();
   if(mode==='denied'){
    await page.getByRole('status').filter({hasText:'Location permission for this device was denied.'}).waitFor();
    assert.equal(await site.getByLabel('Latitude (°)').inputValue(),'');
    await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();
    assert(!('launch_site' in lastBody),'a denied location saves no launch site');assert.equal(saved.launch_site,null);
   }else{
    await page.getByText(/^Launch site location copied from this device( \(fix \d+ s old\))?\. Save positions to share it\.$/).waitFor();
    assert.equal(await site.getByLabel('Latitude (°)').inputValue(),'42.5');
    assert.equal(await site.locator('.station-location-source').textContent(),'From device location, ±8 m · not saved yet');
    // The device reported no altitude: the FC needs one.
    await page.getByRole('button',button('Save positions')).click();
    await page.getByRole('status').filter({hasText:'Launch site: enter the altitude in metres above sea level'}).waitFor();
    assert.equal(posts,postsBefore,'nothing sent without an altitude');
    await site.getByLabel('Altitude (m above sea level)').fill('190');
    await page.getByRole('button',button('Save positions')).click();
    const dialog=page.getByRole('dialog',{name:'Change the FC launch site?'});await dialog.waitFor();
    await dialog.getByText('From device location, ±8 m.',{exact:true}).waitFor();
    await dialog.getByText(/^Send the FC launch site 42\.500000°, -79\.250000°/).waitFor();
    if(process.env.GS_UI_ARTIFACTS)await page.screenshot({path:process.env.GS_UI_ARTIFACTS+'/station-locations-launch-site-confirm.png'});
    await dialog.getByRole('button',button('Cancel')).click();await dialog.waitFor({state:'detached'});
    assert.equal(posts,postsBefore,'cancel sends nothing');
    await page.getByRole('button',button('Save positions')).click();
    await page.getByRole('dialog').getByRole('button',button('Save and send to the FC')).click();
    await page.getByText('Station positions saved.',{exact:true}).waitFor();
    assert.deepEqual(lastBody.launch_site,{lat_deg:42.5,lon_deg:-79.25,alt_msl_m:190});
    assert.deepEqual(saved.launch_site,{lat_deg:42.5,lon_deg:-79.25,alt_msl_m:190});
    await site.getByText('Configured',{exact:true}).waitFor();
    // Saving again without touching it does not resend it.
    await page.getByRole('button',button('Save positions')).click();await page.getByText('Station positions saved.',{exact:true}).waitFor();
    assert(!('launch_site' in lastBody),'an unchanged launch site is not sent');
    // Clear resets to the compiled default, after its own confirmation.
    await site.getByRole('button',button('Clear')).click();
    await page.getByRole('button',button('Save positions')).click();
    const reset=page.getByRole('dialog',{name:'Reset the FC launch site?'});await reset.waitFor();
    await reset.getByRole('button',button('Save and reset the launch site')).click();
    await page.getByText('Station positions saved.',{exact:true}).waitFor();
    assert.equal(lastBody.launch_site,null);assert.equal(saved.launch_site,null);
   }
   assert.deepEqual(errors,[]);await context.close();
  }
  // A station without a launch site (the RRLS) has no row.
  saved={...saved,launch_site_supported:false};
  const context=await browser.newContext();const page=await context.newPage();await page.goto(origin);
  await page.getByRole('button',button('Save positions')).waitFor();await page.getByRole('group',{name:'Pad',exact:true}).waitFor();
  assert.equal(await page.getByRole('group',{name:'Launch site',exact:true}).count(),0);
  await context.close();
 }
 console.log('PASS: FC launch site row (beside the pad; device location denied/granted with accuracy; altitude required; confirmation; reset; not resent unchanged; none on the RRLS); bounds and partial pairs, decimal commas, one-shot device location (success, slow answer after GC, denied, timeout, unavailable, unanswered prompt, insecure page), live station GPS (fresh, saved-only, stale), draft-only until Save, source/accuracy/age labels, persistence, per-row conflict merge, explicit clear, the pad and manual rocket rows with the rocket mode, a manual rocket position emptied and retyped (desktop and phone), and four responsive widths');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}

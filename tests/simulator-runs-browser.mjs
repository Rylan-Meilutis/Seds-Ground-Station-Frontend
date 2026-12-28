// Actual app, synthetic station (the backend's sim/* contract fixtures). The
// Simulator page runs a simulation on a simulated station: the run form lists
// the station's engines and motor models, Run posts the request and the page
// follows the run to its result (stat tiles and charts equal to the run's
// series, the landing map from cached tiles only, its drift and bearing, the
// side profile), two runs compare, a run is renamed, pinned and deleted after
// a confirm, the retention is saved, and on a real-hardware station Run is
// off with the station's reason. Every run says SIMULATION. The predictor's
// inputs are one card per input with no number broken at a phone's width.
// GS_UI_ARTIFACTS saves screenshots.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace('let lists={',`const {savedRunDeletion}=await import(${JSON.stringify(new URL('fixtures/sim-saved-delete.mjs',import.meta.url).href)});`+String.raw`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const status=contract('live-prediction/status'),catalogOk=contract('sim/catalog'),catalogRefused=contract('sim/catalog-refused');
const flightRun=contract('sim/run-flight'),groundRun=contract('sim/run-ground-test'),listing=contract('sim/runs');
const sim={catalog:catalogOk,runs:JSON.parse(JSON.stringify(listing)),docs:{[flightRun.id]:flightRun,[groundRun.id]:groundRun},posts:[],patches:[],settings:[],tileFetches:0,polls:0};
const deletion=savedRunDeletion(()=>sim.runs.runs, ids=>{
  sim.runs.runs=sim.runs.runs.filter(row=>!ids.includes(row.id));
},flightRun.id);
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  if(pathname.startsWith('/tiles/'))sim.tileFetches++;
  const json=(v,code=200)=>{res.statusCode=code;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(v));};
  if(await deletion.handle(req,pathname,json,()=>settingsAccess(session)))return;
  const body=async()=>{let b='';for await(const d of req)b+=d;return b?JSON.parse(b):null;};
  if(pathname==='/api/live_prediction'){json(status);return;}
  if(pathname==='/api/sim/catalog'){json(sim.catalog);return;}
  if(pathname==='/api/sim/runs'&&req.method==='POST'){
    const r=await body();sim.posts.push(r);
    const id='sim-1767225700000-1a2b3c4d';
    const row={...flightRun,id,name:r.name||'Flight',status:'running',progress:0.3,stage:'Flying the model',result:undefined,headline:null};
    sim.docs[id]={...flightRun,id,name:r.name||'Flight 8.20 kg',status:'running',progress:0.3,stage:'Flying the model'};
    sim.runs.runs.unshift({...row});sim.runs.running=id;sim.pendingDone=id;
    json(row,202);return;
  }
  if(pathname==='/api/sim/runs'){
    // The run started here finishes after two polls.
    if(sim.pendingDone&&++sim.polls>2){const id=sim.pendingDone;sim.pendingDone=null;sim.runs.running=null;
      sim.docs[id]={...sim.docs[id],status:'done',progress:1,stage:'done'};
      const i=sim.runs.runs.findIndex(r=>r.id===id);sim.runs.runs[i]={...sim.runs.runs[i],status:'done',progress:1,headline:flightRun.headline};}
    json(sim.runs);return;
  }

  if(pathname==='/api/sim/settings'&&req.method==='PUT'){const r=await body();sim.settings.push(r);sim.runs.settings=r;json({settings:r,storage:sim.runs.storage,removed:[]});return;}
  if(pathname.startsWith('/api/sim/runs/')){
    const id=pathname.split('/')[4];
    if(req.method==='PATCH'){const r=await body();sim.patches.push([id,r]);const row=sim.runs.runs.find(x=>x.id===id);Object.assign(row,r);if(sim.docs[id])Object.assign(sim.docs[id],r);json(row);return;}
    if(sim.docs[id]){json(sim.docs[id]);return;}
    json({error:'No such run.'},404);return;
  }
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const errors=[];
 const out=process.env.GS_UI_ARTIFACTS;
 async function contextFor(viewport){
   const context=await browser.newContext({viewport});
   // A loopback-only browser reports the host as offline even while the fixture responds.
   await context.addInitScript(()=>Object.defineProperty(navigator,'onLine',{get:()=>true}));
   await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_map_distance_units','metric');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
   const commands=[];
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
     socket.onMessage(m=>commands.push(m));
     // Keep the dashboard connected while it waits for the next saved-list poll.
     const timer=setInterval(()=>{
       socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));
     },500);
     timer.unref();
     socket.onClose(()=>clearInterval(timer));
   });
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(20000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   return {context,page,commands};
 }
 async function openSimulator(page){
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name:'Simulator',exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();await page.locator('[data-simulator-page]').waitFor();
   await page.locator('[data-sim-run-form]').waitFor();
 }
 // The dashboard scrolls inside its own container: a tall viewport shows a whole section.
 async function shot(page,locator,name){if(!out)return;const size=page.viewportSize();await page.setViewportSize({width:size.width,height:4200});await page.waitForTimeout(600);await locator.screenshot({path:path.join(out,name)});await page.setViewportSize(size);await page.waitForTimeout(300);}
 async function fullShot(page,name){if(!out)return;await page.waitForTimeout(400);await page.screenshot({path:path.join(out,name)});const size=page.viewportSize();await page.setViewportSize({width:size.width,height:3200});await page.waitForTimeout(400);await page.screenshot({path:path.join(out,name.replace('.png','-full.png'))});await page.setViewportSize(size);await page.waitForTimeout(200);}
 // No label broken inside a word (a label is never narrower than its longest
 // word) and nothing past its container's right edge or scrolling sideways.
 async function fitsAndKeepsWords(scope,what){
   const bad=await scope.evaluate(root=>{
     const out=[],canvas=document.createElement('canvas').getContext('2d');
     for(const el of root.querySelectorAll('.gs-kv-label,figcaption,h3,legend,label')){
       const style=getComputedStyle(el);if(!el.offsetParent)continue;
       canvas.font=style.fontWeight+' '+style.fontSize+' '+style.fontFamily;
       const words=(el.innerText||'').split(/\s+/).filter(Boolean);
       const longest=Math.max(0,...words.map(w=>canvas.measureText(w).width));
       if(el.getBoundingClientRect().width+1<longest)out.push('word broken: '+el.innerText.slice(0,60));
     }
     const rr=root.getBoundingClientRect();
     for(const el of root.querySelectorAll('*')){
       if(!el.offsetParent||el.closest('svg')&&el.tagName!=='svg')continue;
       if(el.scrollWidth>el.clientWidth+1&&getComputedStyle(el).overflowX!=='visible'&&el.clientWidth>0)out.push('scrolls sideways: '+el.tagName+'.'+el.className+' '+el.scrollWidth+'>'+el.clientWidth);
       const r=el.getBoundingClientRect();if(r.width&&r.right>rr.right+1)out.push('past the edge: '+el.tagName+'.'+el.className+' '+(el.innerText||'').slice(0,40)+' '+r.right+'>'+rr.right);
     }
     return out.slice(0,12);
   });
   assert.deepEqual(bad,[],what);
 }
 const noScroll=async(page,w)=>assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+w);
 async function permissionOnly() {
   const roles=session.roles, permissions=session.permissions;
   try {
     // Deliberately independent grants test the station field as the UI authority.
     session.roles=[];session.permissions={view_data:true,send_commands:false};
     for(const allowed of [false,true]){
       deletion.allowed=allowed;
       const {context,page,commands}=await contextFor({width:1280,height:900});
       try {
         const access=page.waitForResponse(res=>new URL(res.url()).pathname==='/api/station/settings/access' && res.request().method()==='GET');
         await openSimulator(page);
         await (await access).finished();
         const row=page.locator('[data-sim-row="'+groundRun.id+'"]');
         await row.waitFor();
         assert(await page.locator('[data-sim-start]').isDisabled());
         assert.equal(await row.locator('[data-sim-rename],[data-sim-row-pin]').count(),0);
         const single=row.locator('[data-sim-delete]'), bulk=page.locator('[data-sim-delete-selected]');
         if(allowed){
           await single.waitFor();
           assert(await single.isEnabled());
           assert(await bulk.isDisabled());
           await page.locator('[data-sim-pick="'+groundRun.id+'"]').check();
           await page.locator('[data-sim-pick="'+flightRun.id+'"]').check();
           await bulk.click();
           const review=page.locator('[data-delete-review]');
           for (const id of [groundRun.id,flightRun.id]) {
             const pick=page.locator('[data-sim-pick="'+id+'"]');
             assert(await pick.isChecked() && await pick.isDisabled(),'Keep the previewed selection while reviewing');
           }
           await review.locator('[data-delete-continue]').waitFor();
           assert.deepEqual(deletion.previews.at(-1),{ids:[groundRun.id,flightRun.id],protected:false});
           await review.locator('[data-delete-cancel]').click();
           await review.waitFor({state:'hidden'});
         }else{
           assert.equal(await single.count(),0);
           assert.equal(await bulk.count(),0);
         }
         assert.deepEqual(commands,[]);
       } finally {await context.close();}
     }
     assert.deepEqual(deletion.commits,[]);
     assert.equal(sim.posts.length,0);
   } finally {session.roles=roles;session.permissions=permissions;deletion.allowed=true;}
 }
 async function vanishedSelection(){
   const rows=sim.runs.runs,first=deletion.previews.length;
   const {context,page,commands}=await contextFor({width:1280,height:900});
   try{
     sim.runs.runs=rows.map(row=>row.id===flightRun.id?{...row,pinned:true}:
       row.id===groundRun.id?{...row,pinned:false}:row);
     await openSimulator(page);
     const bulk=page.locator('[data-sim-delete-selected]');
     const select=id=>page.locator('[data-sim-pick="'+id+'"]');
     const survivor=select(groundRun.id);
     await select(flightRun.id).check();
     await survivor.check();
     await bulk.waitFor();
     assert(await bulk.isEnabled(),'Both saved IDs should be eligible initially');
     const row=id=>page.locator('[data-sim-row="'+id+'"]');
     const order=()=>page.locator('[data-sim-run-list] > li[data-sim-row]').evaluateAll(
       nodes=>nodes.map(node=>node.dataset.simRow));
     const priorOrder=await order();
     assert(priorOrder.indexOf(flightRun.id)>=0 && priorOrder.indexOf(flightRun.id)<priorOrder.indexOf(groundRun.id));
     await survivor.focus();
     const priorRow=await row(groundRun.id).elementHandle(),priorBox=await survivor.elementHandle();
     assert(await survivor.evaluate(box=>document.activeElement===box && box.checked));
     // The normal poll removes a preceding row while the keyboard is on the survivor.
     const refreshed=page.waitForResponse(async response=>{
       if(response.request().method()!=='GET'||new URL(response.url()).pathname!=='/api/sim/runs'||response.status()!==200)return false;
       const {runs}=await response.json();
       return runs.some(row=>row.id===groundRun.id)&&!runs.some(row=>row.id===flightRun.id);
     });
     sim.runs.runs=sim.runs.runs.filter(row=>row.id!==flightRun.id);
     await refreshed;
     await select(flightRun.id).waitFor({state:'detached'});
     assert.deepEqual(await order(),priorOrder.filter(id=>id!==flightRun.id));
     assert(await row(groundRun.id).evaluate((node,prior)=>node===prior,priorRow),'The surviving row remounted');
     assert(await survivor.evaluate((box,prior)=>box===prior && document.activeElement===box && box.checked,priorBox),
       'The surviving checkbox lost its identity, focus or selection');
     await priorRow.dispose();await priorBox.dispose();
     assert(await bulk.isDisabled(),'Bulk action accepted an ID missing from the full list');
     const clear=page.locator('[data-delete-clear-selection]');
     assert(await clear.isVisible(),'No way to clear the disappeared selection on the same page');
     await clear.click();
     assert(!await survivor.isChecked(),'Clear did not reset remaining checkboxes');
     assert(await bulk.isDisabled(),'Clearing must leave bulk deletion unavailable');
     assert.equal(deletion.previews.length,first,'Clearing a selection requested a preview');
     await survivor.check();
     await bulk.click();
     const review=page.locator('[data-delete-review]');
     await review.locator('[data-delete-confirm]').waitFor();
     assert.deepEqual(deletion.previews.slice(first),[{ids:[groundRun.id],protected:false}]);
     assert.equal(await review.locator('[data-delete-plan]').count(),1);
     assert(await review.locator('[data-delete-plan="'+groundRun.id+'"]').isVisible());
     await review.locator('[data-delete-cancel]').click();
     await review.waitFor({state:'detached'});
     assert.deepEqual(deletion.commits,[]);
     assert.deepEqual(commands,[]);
     assert.equal(sim.posts.length,0);
   }finally{
     try{await context.close();}finally{sim.runs.runs=rows;}
   }
 }
 const followupOnly=process.argv.includes('--delete-follow-up-only');
 if(!followupOnly)await permissionOnly();
 await vanishedSelection();
 if(followupOnly || process.argv.includes('--delete-access-only')){
   assert.deepEqual(errors,[]);
   console.log(followupOnly?'PASS vanished saved selection, fresh single-ID review, zero changes':'PASS saved-row grant, two IDs, vanished selection, Cancel, zero changes');
 }else{
 const stats=flightRun.result.stats;
 for(const viewport of [{width:390,height:844},{width:1440,height:900}]){
   const tag=viewport.width<600?'phone-390x844':'desktop-1440x900';
   sim.catalog=catalogOk;
   const {context,page,commands}=await contextFor(viewport);
   await openSimulator(page);
   const form=page.locator('[data-sim-run-form]');
   // The two setup headings are unmarked. Each saved result must identify its source.
   const headings = page.locator('[data-simulator-page] > header').first();
   assert.equal(await headings.getByRole('heading', {name:'Simulator',exact:true}).isVisible(), true);
   assert.equal(await form.getByRole('heading', {name:'Run a simulation',exact:true}).isVisible(), true);
   assert.equal(await headings.locator('[data-sim-label]').count(), 0);
   assert.equal(await form.locator('[data-sim-label]').count(), 0);
   const engines=await form.locator('[data-sim-engine]').evaluateAll(b=>b.map(x=>[x.dataset.simEngine,x.disabled]));
   assert.deepEqual(engines,catalogOk.engines.map(e=>[e.id,!e.available]));
   assert.match(await form.locator('[data-sim-engine-reason="firmware_e2e"]').innerText(),/firmware/i);
   const modelField = form.locator('[data-sim-field="motor_model"]');
   const choices = catalogOk.motor_models.length <= 3 ? 'button[aria-pressed]' : 'option';
   const models=await modelField.locator(choices).evaluateAll(o=>o.map(x=>x.value));
   assert.deepEqual(models,catalogOk.motor_models.map(m=>m.id));
   const losses=await form.locator('[data-sim-field="radio_loss_pct"] option').evaluateAll(o=>o.map(x=>Number(x.value)));
   assert.deepEqual(losses,[0,10,30,50]);
   const savedRows = page.locator('[data-sim-row]');
   await savedRows.first().waitFor();
   for (const row of await savedRows.all()) {
     const badge = row.locator('[data-sim-label]');
     assert.equal(await badge.isVisible(), true);
     assert.equal((await badge.innerText()).trim(), 'SIMULATION');
   }
   await fullShot(page,'after-simulator-'+tag+'.png');
   if(viewport.width>1000){
     // Run from the page: the request is the form's, the run is followed to its result.
     await form.locator('[data-sim-field="name"]').fill('From the page');
     const fillMass = form.getByRole('group', {name:'Fill by',exact:true}).getByRole('button', {name:'Fill mass',exact:true});
     await fillMass.click();
     assert.equal(await fillMass.getAttribute('aria-pressed'), 'true');
     await form.locator('[data-sim-field="fill_kg"]').fill('8.2');
     await form.locator('[data-sim-field="set_wind"]').check();
     await form.locator('[data-sim-field="wind_mps"]').fill('4');
     await form.locator('[data-sim-field="wind_from_deg"]').fill('300');
     await form.locator('[data-sim-field="radio_loss_pct"]').selectOption('10');
     await form.locator('[data-sim-field="cut"]').check();
     await form.locator('[data-sim-field="cut_s"]').fill('60');
     await form.locator('[data-sim-start]').click();
     await page.locator('[data-sim-progress]').waitFor();
     await page.locator('[data-floating-notice="simulation"]').waitFor();
     assert.equal(sim.posts.length,1);
     const posted=sim.posts[0];
     assert.equal(posted.name,'From the page');assert.equal(posted.kind,'flight');assert.equal(posted.fill_kg,8.2);
     assert.equal(posted.wind.speed_mps,4);assert.equal(posted.wind.from_deg,300);assert.equal(posted.radio_loss_pct,10);assert.equal(posted.radio_cut_s,60);
     assert.equal(posted.motor_model,catalogOk.motor_models.find(m=>m.default).id);
     await page.locator('[data-sim-result][data-sim-status="done"]').waitFor({timeout:30000});
     await page.locator('[data-floating-notice="simulation"]').waitFor({state:'detached'});
   } else {
     await page.locator('[data-sim-open="'+flightRun.id+'"]').click();
   }
   const result=page.locator('[data-sim-result][data-sim-status="done"]');await result.waitFor();
   const resultBadge = result.locator('header [data-sim-label]');
   assert.equal(await resultBadge.isVisible(), true);
   assert.equal((await resultBadge.innerText()).trim(), 'SIMULATION');
   // The figures are the run's.
   assert.equal(await result.locator('[data-sim-stat="apogee"] .gs-kv-value').innerText(),Math.round(stats.apogee_m).toLocaleString('en-US')+' m');
   assert.equal(await result.locator('[data-sim-stat="max-mach"] .gs-kv-value').innerText(),stats.max_mach.toFixed(2));
   assert.equal(await result.locator('[data-sim-stat="max-accel"] .gs-kv-value').innerText(),stats.max_accel_g.toFixed(1)+' g');
   assert.equal(await result.locator('[data-sim-check]').count(),flightRun.result.checks.length);
   // The charts: the run's series on one time axis, the events marked, the phases as bands.
   const altitude=result.locator('[data-sim-chart="Altitude (AGL)"]');
   const pts=(await altitude.locator('polyline').first().getAttribute('points')).split(' ');
   assert.ok(pts.length>50,'altitude points '+pts.length);
   const ys=pts.map(p=>Number(p.split(',')[1]));assert.ok(Math.min(...ys)<12,'apogee at the top of the chart: '+Math.min(...ys));
   for(const label of ['Apogee','Drogue','Main','Landing','Radio cut'])await altitude.locator('[data-sim-marker="'+label+'"]').first().waitFor();
   assert.ok(await altitude.locator('[data-sim-band="drogue"]').count()>0);
   await result.locator('[data-sim-chart="Velocity"] polyline').first().waitFor();
   await result.locator('[data-sim-chart="Thrust"] polyline').first().waitFor();
   // The landing area: drift and bearing as the run's, no tile fetched, the no-tiles grid.
   const map=result.locator('[data-sim-landing-map]');await map.waitFor();
   await page.waitForFunction(()=>document.querySelector('[data-sim-landing-map]')?.dataset.simTiles!=='loading');
   assert.equal(await map.getAttribute('data-sim-tiles'),'none');
   const drift=await map.locator('[data-sim-drift]').innerText();
   const bearing=stats.landing.drift_bearing_deg;
   assert.ok(drift.includes(Math.round(bearing)+'°'),drift);
   const d=stats.landing.drift_m;assert.ok(drift.includes(d<999.5?Math.round(d)+' m':(d/1000).toFixed(2)+' km'),drift);
   await map.locator('[data-sim-landing-circle]').waitFor();await map.locator('[data-sim-ellipse]').waitFor();
   await map.locator('[data-sim-map-point="landing"]').waitFor();await map.locator('[data-sim-wind]').waitFor();await map.locator('[data-sim-scale]').waitFor();
   await map.locator('[data-sim-los-landing]').waitFor();
   assert.equal(sim.tileFetches,0,'the picture never fetches a tile');
   // A cached tile is drawn from the cache (the app's own tile store), still with no fetch.
   const keys=(await map.getAttribute('data-sim-tile-keys')).split(',');assert.ok(keys.length>=4&&keys.length<=36,keys.join());
   await page.evaluate(async keys=>{
     window.__gs26_tiles_url=window.__gs26_tiles_url||'/tiles/{z}/{x}/{y}.jpg';
     const png=Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='),c=>c.charCodeAt(0)).buffer;
     const [z,x,y]=keys[0].split('/').map(Number);
     writeTileMemoryCache(tileCacheName(window.__gs26_tiles_url),resolvePrefetchTileUrl(window.__gs26_tiles_url,z,x,y),png);
   },keys);
   await result.locator('[data-sim-close-result]').click();
   await page.locator('[data-sim-open="'+(viewport.width>1000?'sim-1767225700000-1a2b3c4d':flightRun.id)+'"]').click();
   await page.waitForFunction(()=>document.querySelector('[data-sim-landing-map]')?.dataset.simTiles==='cached');
   assert.equal(await page.locator('[data-sim-landing-map] [data-sim-tile]').count(),1);
   assert.equal(sim.tileFetches,0,'still no tile fetched');
   // The side profile: the run, its events and the planned ascent with the target.
   const profile=page.locator('[data-sim-profile]');
   await profile.locator('[data-sim-line="Planned ascent (apogee planner, nominal)"]').waitFor();
   await profile.locator('[data-sim-level]').waitFor({state:'attached'});
   await profile.locator('[data-sim-point="apogee"]').waitFor();
   await noScroll(page,viewport.width);
   await fitsAndKeepsWords(page.locator('[data-sim-result]'),'result');
   await shot(page,page.locator('[data-sim-result]'),'after-result-'+tag+'.png');
   // Compare: two runs overlaid.
   await page.locator('[data-sim-pick="'+flightRun.id+'"]').check();
   await page.locator('[data-sim-pick="'+groundRun.id+'"]').check();
   // The page scrolls in its own container; a click by coordinates can land on a row that moved.
   await page.locator('[data-sim-compare]').dispatchEvent('click');
   const cmp=page.locator('[data-sim-compare-view="2"]');
   await cmp.waitFor();
   const compareBadge = cmp.locator('[data-sim-label]');
   assert.equal(await compareBadge.isVisible(), true);
   assert.equal((await compareBadge.innerText()).trim(), 'SIMULATION');
   assert.equal(await cmp.locator('[data-sim-chart="Thrust"] polyline').count(),2,'both thrust curves');
   assert.equal(await cmp.locator('[data-sim-compare-row]').first().locator('[data-sim-compare-run]').count(),2,'one line per run');
   await fitsAndKeepsWords(cmp,'compare');
   await cmp.locator('[data-sim-landing-map]').waitFor();
   await noScroll(page,viewport.width);
   await shot(page,cmp,'after-compare-'+tag+'.png');
   await cmp.locator('[data-sim-compare-close]').click();
   // The predictor's inputs: one tile per input, every short value on one line.
   const inputs=page.locator('[data-sim-predictor] ~ * [data-sim-inputs]').first();await inputs.waitFor();
   // A number never breaks from its unit; a plain figure ("3048 m") is one line.
   for(const v of await inputs.locator('[data-sim-input] .gs-kv-value').all()){
     const text=await v.innerText(),box=await v.boundingBox();if(!box)continue;
     assert.ok(!/\d \S/.test(text),'number and unit kept together: '+JSON.stringify(text));
     if(/^[-−]?[\d.,]+\s?\S*$/.test(text.replace(/\u00a0/g,' ')))assert.ok(box.height<28,'one line: '+text+' '+box.height);
   }
   const vehicle=inputs.locator('[data-sim-input="Vehicle"]');
   assert.match(await vehicle.locator('.gs-kv-value').innerText(),/SWEET V6/);
   await vehicle.locator('[data-sim-input-note] button').waitFor();
   const aloft=await inputs.locator('[data-sim-layers]').first().innerText();
   if(aloft.includes('Winds aloft:'))assert.equal(aloft.split('model assumption').length-1,1,'the winds-aloft assumption shows once: '+aloft);
   await fitsAndKeepsWords(inputs.locator('xpath=ancestor::section[1]'),'inputs');
   // The winds aloft: one tile per height, the source under it.
   const layers=inputs.locator('[data-sim-layers] [data-sim-layer-source]');
   if(await layers.count())await layers.first().locator('.gs26-sim-input-source .gs-badge').waitFor();
   await noScroll(page,viewport.width);
   await shot(page,page.locator('[data-sim-inputs]').first().locator('xpath=ancestor::section[1]'),'after-inputs-'+tag+'.png');
   assert.deepEqual(commands,[],'no commands');
   await context.close();
 }
 // Run management: rename and note, pin, delete after a confirm, retention.
 {
   const {context,page}=await contextFor({width:1280,height:900});
   await openSimulator(page);
   const row=page.locator('[data-sim-row="'+groundRun.id+'"]');await row.waitFor();
   await row.locator('[data-sim-rename]').click();
   await row.locator('[data-sim-edit-name]').fill('Renamed ground test');
   await row.locator('[data-sim-edit-note]').fill('kept for the review');
   await row.locator('[data-sim-edit-save]').click();
   await page.waitForFunction(()=>document.querySelector('[data-sim-message="ok"]'));
   await row.locator('[data-sim-row-pin]').click();
   await page.waitForFunction(id=>document.querySelector('[data-sim-row="'+id+'"] [data-sim-pinned]'),groundRun.id);
   assert.deepEqual(sim.patches.map(p=>p[1]),[{name:'Renamed ground test',note:'kept for the review'},{pinned:true}]);
   await page.locator('[data-sim-pick="'+groundRun.id+'"]').check();
   await page.locator('[data-sim-pick="'+flightRun.id+'"]').check();
   await page.locator('[data-sim-row="'+flightRun.id+'"] [data-sim-delete]').click();
   const review=page.locator('[data-delete-review]');
   await review.locator('[data-delete-continue]').waitFor();
   assert.equal(deletion.commits.length,0,'nothing deleted during preview');
   await review.locator('[data-delete-cancel]').click();
   await review.waitFor({state:'hidden'});
   await page.locator('[data-sim-row="'+flightRun.id+'"] [data-sim-delete]').click();
   await review.locator('[data-delete-continue]').click();
   await review.locator('[data-delete-protected]').waitFor();
   assert.equal(deletion.commits.length,0,'opening the protected review does not delete');
   await review.locator('[data-delete-protected]').click();
   await review.locator('[data-delete-close]').click();
   await page.locator('[data-sim-row="'+flightRun.id+'"]').waitFor({state:'detached'});
   assert.deepEqual(deletion.commits,[{ids:[flightRun.id],protected:true}]);
   assert(await page.locator('[data-sim-pick="'+groundRun.id+'"]').isChecked(),'the unremoved selection is retained');
   await page.locator('[data-section-id="simulator.retention"] summary').click();
   await page.locator('[data-sim-keep-days]').fill('7');
   await page.locator('[data-sim-save-retention]').click();
   await page.waitForFunction(()=>document.querySelector('[data-sim-message="ok"]')?.innerText.includes('Retention'));
   assert.deepEqual(sim.settings,[{keep_days:7,max_runs:100,landing_radius_m:2000}]);
   // Search and filter.
   await page.locator('[data-sim-search]').fill('renamed');
   assert.equal(await page.locator('[data-sim-row]').count(),1);
   await context.close();
 }
 // A real-hardware station: Run off with the station's reason; a viewer cannot run either.
 {
   sim.catalog=catalogRefused;
   const {context,page}=await contextFor({width:1280,height:900});
   await openSimulator(page);
   assert.equal(await page.locator('[data-sim-start]').isDisabled(),true);
   assert.equal(await page.locator('[data-sim-run-refusal]').innerText(),catalogRefused.run.reason);
   await context.close();
   sim.catalog=catalogOk;
   session.roles=[];session.permissions={view_data:true};
   deletion.allowed=false;
   const viewer=await contextFor({width:1280,height:900});
   await openSimulator(viewer.page);
   assert.equal(await viewer.page.locator('[data-sim-start]').isDisabled(),true);
   assert.match(await viewer.page.locator('[data-sim-run-refusal]').innerText(),/permission to send commands/);
   assert.equal(await viewer.page.locator('[data-sim-delete]').count(),0,'a viewer deletes nothing');
   await viewer.context.close();
 }
 assert.equal(sim.posts.length,1,'one run started');
 assert.deepEqual(errors,[]);
 console.log('PASS Simulator runs: run from the page (the form\'s request, progress, the floating notice, the result), figures and charts equal to the run\'s series with events and phases, the landing map from cached tiles only (no fetch; grid without tiles, the tile drawn from the cache), drift and bearing, side profile with the planned ascent, compare of two runs, inputs as one-line cards, rename/note/pin/delete with a confirm/retention/search, Run off with the reason on a real-hardware station and for a viewer');
 }
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

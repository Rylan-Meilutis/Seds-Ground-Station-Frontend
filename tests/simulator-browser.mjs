// Actual app, synthetic station (the backend's live-prediction contract
// fixtures). The Simulator page is view-only: listed in the navigation on a
// phone (drawer) and a desktop, it shows the fill targets, the estimate from
// the loaded fill, the landing area, the inputs each run used (value, source,
// age, "not available" for a missing source), the winds aloft and the run
// history; a history entry opens its own input snapshot. It has no inputs or
// run controls, sends no mode, command or settings request, and hands the
// map the station's layers (landing_area, predicted_path). An operator sees
// it the same way. Its one control is the run kind select (the station's
// simulator setting; motor-prediction-browser.mjs). GS_UI_ARTIFACTS saves
// screenshots.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace('let lists={',String.raw`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const status=contract('live-prediction/status'),stored=contract('live-prediction/record'),simSettings=contract('simulator/settings-operator');const writes=[],reads=[],simWrites=[];
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  if(req.method!=='GET'&&pathname.startsWith('/api/'))writes.push(pathname);
  if(pathname.startsWith('/api/live_prediction'))reads.push(pathname);
  if(pathname==='/api/simulator/settings'){if(req.method==='PUT'){let b='';req.on('data',c=>b+=c);req.on('end',()=>{simWrites.push(JSON.parse(b));res.setHeader('Content-Type','application/json');res.end(JSON.stringify(simSettings));});return;}res.setHeader('Content-Type','application/json');res.end(JSON.stringify(simSettings));return;}
  if(pathname==='/api/live_prediction'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(status));return;}
  if(pathname.startsWith('/api/live_prediction/history/')){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(stored));return;}
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const errors=[];
 async function contextFor(viewport){
   const context=await browser.newContext({viewport});
   await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
   const commands=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(m=>commands.push(m)));
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(15000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   return {context,page,commands};
 }
 async function openSimulator(page){
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name:'Simulator',exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();await page.locator('[data-simulator-page]').waitFor();
   await page.locator('[data-sim-figure="fill-target"]').waitFor();
 }
 async function shot(page,name){if(!process.env.GS_UI_ARTIFACTS)return;const size=page.viewportSize();await page.setViewportSize({width:size.width,height:2600});await page.waitForTimeout(300);await page.screenshot({path:path.join(process.env.GS_UI_ARTIFACTS,name)});await page.setViewportSize(size);}
 const t=status.targets.output.targets,e=status.estimate.output.current_fill;
 // Altitudes in the station's display unit; the band with its confidence.
 const ft=status.display_unit==='ft',alt=m=>(ft?m/0.3048:m).toFixed(0)+(ft?' ft':' m'),num=m=>(ft?m/0.3048:m).toFixed(0);
 const band=f=>' ('+num(f.apogee_band.low_m)+'–'+num(f.apogee_band.high_m)+(ft?' ft':' m')+', '+(f.apogee_band.confidence*100).toFixed(0)+' %)';
 for(const viewport of [{width:430,height:932},{width:1280,height:900}]){
   const {context,page,commands}=await contextFor(viewport);
   await openSimulator(page);
   const sim=page.locator('[data-simulator-page]');
   assert.match(await page.locator('[data-sim-figure="fill-target"]').innerText(),new RegExp(t.fill_mass_kg.toFixed(2)+' kg'));
   assert.match(await page.locator('[data-sim-figure="pressure-target"]').innerText(),new RegExp(t.pressure_psi.toFixed(0)+' psi'));
   assert.ok((await page.locator('[data-sim-figure="estimate-apogee"]').innerText()).includes(alt(e.apogee_m)+band(e)));
   const target=page.locator('[data-sim-figure="target-flight-apogee"]');
   assert.ok((await target.innerText()).includes(t.flight.apogee_label),'the station labels a solved apogee');
   assert.ok((await target.innerText()).includes(alt(t.flight.apogee_m)+band(t.flight)));
   // The band's inputs behind its (i): every contributor with its share and source.
   await page.locator('[data-sim-band-info="target-flight-apogee"] button').click();
   const dialog=page.getByRole('dialog');await dialog.waitFor();const about=await dialog.innerText();
   assert.match(about,/90 % interval/);
   for(const c of t.flight.apogee_band.contributors)assert.ok(about.includes(c.label+' '+c.spread),c.label);
   await dialog.getByRole('button',{name:'Close',exact:true}).click();await dialog.waitFor({state:'detached'});
   // The estimate is one figure, not repeated as a sentence under it.
   assert.equal(await sim.getByText('Est. apogee from current fill').count(),1,'the estimate shows once');
   // The inputs are cards: the value on one line (no number broken from its unit).
   for(const v of await sim.locator('.gs26-sim-input-value').all())assert.ok(!/\d \S/.test(await v.innerText()),'a number keeps its unit: '+await v.innerText());
   assert.equal(await page.locator('[data-sim-landing-source]').getAttribute('data-sim-landing-source'),status.landing.area.source);
   await page.getByText(status.landing.area.source_label,{exact:true}).waitFor();
   await page.locator('[data-predicted-label]').first().waitFor();
   // The weather in detail: every value and layer with its source and age.
   assert.match(await page.locator('[data-sim-surface="Surface wind"]').first().innerText(),/forecast.*10 min old/s);
   assert.match(await page.locator('[data-sim-surface="Humidity"]').first().innerText(),/assumption/i);
   await page.locator('[data-sim-surface="Humidity"] [data-sim-input-note="Humidity"]').first().waitFor();
   assert.match(await page.locator('[data-sim-surface="Pressure"]').first().innerText(),/density altitude/);
   await page.locator('[data-sim-layers] [data-sim-layer-source="forecast"]').first().waitFor();
   assert.match(await page.locator('[data-sim-source="manual"]').first().innerText(),/available, not used/);
   assert.match(await page.locator('[data-sim-collected-item="Loaded fill"]').innerText(),/8\.20 kg/);
   assert.match(await page.locator('[data-sim-collected-item="Model"]').innerText(),/version 2/);
   const entries=page.locator('[data-sim-history-entry]');assert.equal(await entries.count(),status.history.length);
   await page.locator('[data-sim-history-entry="'+stored.id+'"]').click();
   await page.locator('[data-sim-run="'+stored.id+'"] [data-sim-input="Target apogee"]').waitFor();
   // The vehicle by the station's name, its file behind the (i).
   assert.match(await page.locator('[data-sim-run="'+stored.id+'"] [data-sim-input="Vehicle"] .gs26-sim-input-value').innerText(),/SWEET V6/);
   // The one control: the station's run kind select (what is put first).
   // No station-predictor inputs: the run form is the station's simulation runs (simulator-runs-browser.mjs), absent here.
   assert.equal(await sim.locator('[data-sim-predictor] ~ * input, [data-sim-predictor] ~ * select:not([data-setting-select="run_kind"]), [data-sim-predictor] ~ * textarea').count(),0,'no inputs in the predictor');
   await sim.locator('[data-sim-runs="unavailable"]').waitFor();
   // An editor (here an administrator) reaches the weather settings in a sheet.
   if(viewport.width>1000){
     await page.locator('[data-sim-edit-weather]').click();
     const sheet=page.locator('[data-sim-weather-sheet]');await sheet.locator('[data-sim-settings-group]').first().waitFor();
     assert.match(await sheet.locator('[data-sim-manual-entered]').innerText(),/Entered by operator/);
     await sheet.locator('[data-sim-setting="source_manual"] input').click();
     await sheet.locator('[data-sim-settings-save]').click();await page.getByTestId('setting-confirm-button').click();
     await sheet.locator('[data-sim-settings-result="saved"]').waitFor();
     assert.equal(simWrites.length,1);assert.equal(simWrites[0].values.source_manual,false);
     await shot(page,'simulator-weather-sheet.png');
     await sheet.getByRole('button',{name:'Close',exact:true}).last().click();
     await sheet.waitFor({state:'detached'});
   }
   // The prediction is view-only; the flight simulation and simulation runs
   // beside it have their own permission-gated controls.
   const prediction=sim.locator(':scope > :not([data-flight-plans]):not([data-sim-runs])');
   for(const name of [/^run/i,/start/i,/stop/i,/apply/i,/override/i,/reset/i])assert.equal(await prediction.getByRole('button',{name}).count(),0,'no '+name+' control');
   const layers=await page.evaluate(()=>Object.keys(window.__gs26_pending_map_overlays||{}).concat(Object.keys(window.__gs26_map_overlays||{})));
   assert(layers.includes('landing_area')&&layers.includes('predicted_path'),'map layers: '+layers.join(','));
   assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+viewport.width);
   await shot(page,'simulator-'+viewport.width+'.png');
   assert.deepEqual(commands,[],'no commands');
   await context.close();
 }
 session.roles=[];session.permissions={view_data:true};
 const viewer=await contextFor({width:1280,height:900});
 await openSimulator(viewer.page);
 assert.equal(await viewer.page.locator('[data-sim-edit-weather]').count(),0,'a viewer has no weather sheet');
 await viewer.context.close();
 session.roles=['operator'];session.permissions={view_data:true,send_commands:true};
 status.stage_now='post_fill_estimate';
 const op=await contextFor({width:1280,height:900});
 await openSimulator(op.page);
 assert.equal(await op.page.locator('[data-sim-predictor] ~ * input,[data-sim-predictor] ~ * select:not([data-setting-select="run_kind"])').count(),0);
 await op.page.locator('[data-sim-edit-weather]').waitFor();
 // The pre-fire line in the Actions status area, from the station's estimate.
 const rail=op.page.getByRole('navigation',{name:'Mission navigation',includeHidden:true});
 await rail.getByRole('link',{name:'Actions',exact:true}).click();
 const line=op.page.locator('[data-pre-fire-estimate]');await line.waitFor();
 assert.match(await line.innerText(),new RegExp('Est\\. apogee from current fill: '+alt(e.apogee_m)+' \\(.*90 %\\) \\(target '+alt(3048)+'\\)'));
 // Its motor numbers: impulse needed with the margin, liquid and vapour burn.
 assert.match(await op.page.locator('[data-pre-fire-motor]').innerText(),/Impulse needed .* kN·s \(margin [+-].* %\) · liquid .* s · vapour .* s/);
 await shot(op.page,'actions-pre-fire.png');
 await op.context.close();
 assert.deepEqual(writes.filter(p=>!p.startsWith('/api/auth')&&p!=='/api/simulator/settings'&&p!=='/api/station/settings/confirmations'),[],'nothing written: '+writes.join(','));
 assert(reads.includes('/api/live_prediction'));
 assert.deepEqual(errors,[]);
 console.log('PASS Simulator: weather in detail (surface and layers with source and age, sources, density altitude), collected inputs, an editor\'s weather sheet saving a setting, none for a viewer, the Actions pre-fire line; view-only page on a phone and a desktop with targets, the estimate from the loaded fill, the landing area, inputs with source and age (not available shown), winds aloft, history snapshots, map layers landing_area and predicted_path, no inputs or controls, no writes or commands; an operator sees the same');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

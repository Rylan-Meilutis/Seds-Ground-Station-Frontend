// Actual optimized Wasm, inert localhost APIs; no commands or hardware access.
// The load-cell oscillation review of a recorded fire (GroundStation26
// docs/loadcell-oscillation.md) in a recording's Motor & flight summary:
// the station's spectrum, peaks and windows are shown as given; Apply sends
// the preview request and shows raw against filtered with the burn value
// changes; the save is shown only when the station says the account may save
// (hidden, not disabled, otherwise). Phone and desktop widths, large text,
// the text audit. All values are invented. With GS_SHOT_DIR set it also
// saves screenshots (light and dark, 1280 and 430 px, 200 % text).
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8');
const boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href));
fixture=fixture.replace('let lists={',`
const recordingId='launch.2027-01-15_09-00-00_fire';
const seeded=seed=>()=>{seed=(seed*1103515245+12345)%2147483648;return seed/2147483648-0.5;};
const thrustKg=t=>t<0.1?0:t<0.3?224*(t-0.1)/0.2:t<4?224-40*(t-0.3)/3.7:t<5?184*(5-t):0;
const lorentz=(f,f0,a,w)=>a/(1+((f-f0)/(w/2))**2);
function spectrum(peaks,floor,filtered){const out=[];const n=seeded(7);for(let k=0;k<=512;k++){const f=k*0.9766;let a=floor*(1+0.3*n())+6/(1+(f/1.5)**2);for(const [f0,amp,w] of peaks)a+=filtered&&Math.abs(f0-37.1)<1?lorentz(f,f0,amp,w)*0.004:lorentz(f,f0,amp,w);out.push([+f.toFixed(4),a]);}return out;}
function series(withSine){const out=[];const n=seeded(3);for(let i=0;i<=2470;i++){const t=i*0.002;out.push([+t.toFixed(4),+(thrustKg(t)+(withSine&&t>0.3&&t<5?2.9*Math.sin(2*Math.PI*37.1*t):0)+0.3*n()).toFixed(4)]);}return out;}
function thrust(scale){const out=[];for(let i=0;i<=240;i++){const t=i*0.05;out.push([+t.toFixed(3),+(thrustKg(t)*9.80665*scale).toFixed(1)]);}return out;}
const windows=[{id:'pre',label:'Before ignition (quiet)',from_s:-5,to_s:-0.2},{id:'burn',label:'Burn',from_s:0,to_s:4.94},{id:'tail',label:'Tail-off',from_s:3.94,to_s:6.94},{id:'custom',label:'Custom',from_s:0,to_s:4.94}];
const stand={freq_hz:37.08,amplitude:2.874,floor:0.021,prominence_db:42.7,width_hz:1.42,q:26.1,narrow:true,in_reference_window:false,likely_stand_resonance:true,suggested_notch:{freq_hz:37.08,q:13.1},reasons:['Narrow peak (Q 26): typical of a structural resonance']};
const broad={freq_hz:112.4,amplitude:0.142,floor:0.018,prominence_db:17.9,width_hz:8.8,q:12.8,narrow:false,in_reference_window:false,likely_stand_resonance:false,suggested_notch:{freq_hz:112.4,q:6.4},reasons:[]};
function analysis({canSave,filtered,origin}){
 const settings={window:'burn',custom_from_s:null,custom_to_s:null,resolution_hz:null,notches:filtered?[{freq_hz:37.08,q:13.1}]:[],lowpass_hz:null,thresholds:{min_hz:3,max_hz:null,prominence_db:10,floor_halfwidth_hz:5,max_peaks:8,resonance_q:8,narrow_bins:3,reference_prominence_db:6,match_tolerance_pct:3,impulse_change_limit_pct:1}};
 const channel=(key,label,peaks,floor,sine)=>({key,label,unit:'kg',sources:['daq_sd'],samples:4941,sample_rate_hz:1000,nyquist_hz:500,resampled:false,gaps:0,max_gap_s:0.001,over_range_samples:0,resolution_hz:0.9766,segment_samples:1024,segments:8,
  spectrum:spectrum(peaks.map(p=>[p.freq_hz,p.amplitude,p.width_hz]),floor,false),spectrum_filtered:filtered?spectrum(peaks.map(p=>[p.freq_hz,p.amplitude,p.width_hz]),floor,true):[],
  peaks,raw:series(sine),filtered:filtered?series(false):[],filters_applied:filtered?['Notch 37.1 Hz (Q 13.1)']:[],notes:[],error:null});
 return {format:'seds-gs-loadcell-oscillation',version:1,source_id:recordingId,label:'Test fire',simulated:false,ignition_ms:1800000000000,ignition_source:'main_valve_open',burn_end_s:4.94,
  settings,settings_origin:origin,saved:origin==='saved'?{saved_by:'ui-test',saved_ms:1800000100000}:null,can_save:canSave,windows,window:windows[1],reference_window:windows[0],
  channels:[channel('kg1000','Thrust load cell (KG1000)',[stand,broad],0.02,true),channel('kg50','Fill load cell (KG50)',[],0.006,false)],
  filter_label:filtered?'Notch 37.1 Hz (Q 13.1)':'',
  derived:filtered?[{key:'peak_thrust',label:'Peak thrust',unit:'N',raw:2231.4,filtered:2197.0,change:-34.4,change_pct:-1.542,flag:null},{key:'total_impulse',label:'Total impulse',unit:'N·s',raw:9476.2,filtered:9474.9,change:-1.3,change_pct:-0.014,flag:null},{key:'burn_time',label:'Burn time',unit:'s',raw:4.84,filtered:4.84,change:0,change_pct:0,flag:null},{key:'average_thrust',label:'Average thrust',unit:'N',raw:1957.9,filtered:1957.6,change:-0.3,change_pct:-0.015,flag:null}]:[],
  thrust_raw:filtered?thrust(1.004):[],thrust_filtered:filtered?thrust(1):[],suggested_notches:[{freq_hz:37.08,q:13.1}],notes:[]};
}
let canSave=false;const oscillationRequests=[];
const realMotor={report_origin:'saved',simulated:false,ignition_ms:1800000000000,window_from_ms:1799999995000,window_to_ms:1800000017000,report:{id:'launch.fire',capture_label:'Test fire',status:'final',simulated:false,mode:'test_fire',total_impulse_ns:9476,burn_time_s:4.84,peak_thrust_n:2231,average_thrust_n:1958,impulse_sigma_ns:300,curve:thrust(1),quality_flags:[],flags:[]},series:{kg1000_kg:series(true).filter((_,i)=>i%10===0),kg50_kg:[[0,6],[5,0]],chamber_psi:[],tank_psi:[],sources:{kg1000:'daq_sd',kg50:'daq_sd'}}};
const liveReview={mode:'test_fire',mode_label:'Test fire',igt_active:false,firmware_sim:false,simulated:false,motor_simulated:false,flight_simulated:false,simulated_notice:null,show_motor:true,show_flight:false,capture:null,motor:null,flight:null,latest_capture_id:recordingId,latest_capture_label:'Test fire'};
const recordingReview={id:recordingId,source_kind:'capture',label:'Test fire',mode:'test_fire',mode_label:'Test fire',integrated_ground_test:false,simulated:false,motor_simulated:false,flight_simulated:false,simulated_notice:null,motor:realMotor,flight:null};
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/flight_review/live'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(liveReview));return;}
  if(pathname==='/api/flight_review/recording/'+recordingId){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(recordingReview));return;}
  if(pathname.startsWith('/api/flight_review/recording/'+recordingId+'/oscillation')){
    let body='';for await(const chunk of req)body+=chunk;oscillationRequests.push({method:req.method,path:pathname,body});
    res.setHeader('Content-Type','application/json');
    if(pathname.endsWith('/oscillation')&&req.method==='GET'){res.end(JSON.stringify(analysis({canSave,filtered:false,origin:'default'})));return;}
    if(pathname.endsWith('/preview')&&req.method==='POST'){res.end(JSON.stringify(analysis({canSave,filtered:true,origin:'request'})));return;}
    if(pathname.endsWith('/settings')&&req.method==='PUT'){if(!canSave){res.statusCode=403;res.end(JSON.stringify({error:'Saving the oscillation filter needs settings permission (an administrator).'}));return;}res.end(JSON.stringify(analysis({canSave,filtered:true,origin:'saved'})));return;}
    res.statusCode=404;res.end('{}');return;
  }
  if(pathname==='/api/station_mode'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify((b=>b&&typeof b.effective_mode==='string'?{...b,mode_profile:JSON.parse(process.getBuiltinModule('node:fs').readFileSync('tests/fixtures/backend-contract/station-modes/snapshot.json','utf8')).modes.find(m=>m.id===b.effective_mode)?.profile??null}:{...b,mode_profile:null})({effective_mode:'test_fire',synchronized:true,local_build_mode:'test_fire',primary:true})));return;}
  if(pathname==='/api/checklists'||`);
fixture+=`
const {auditText}=await import(${JSON.stringify(pathToFileURL(path.resolve('tests/lib/text-audit.mjs')).href)});
const {measure,large}=await import(${JSON.stringify(pathToFileURL(path.resolve('tests/lib/phone-width.mjs')).href)});
const shots=process.env.GS_SHOT_DIR;if(shots)fs.mkdirSync(shots,{recursive:true});
async function open(theme){
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin,theme})=>{if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};localStorage.setItem('navigation-style','tabs');localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
 const commands=[],errors=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{socket.onMessage(data=>commands.push(data));});
 const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));await page.goto(origin+'/dashboard');await page.getByRole('button',{name:/Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button',{name:'Motor & flight',exact:true}).click();
 await page.getByRole('button',{name:'Review and export it',exact:true}).click();
 const section=page.locator('[data-oscillation]');await section.locator('[data-oscillation-spectrum="kg1000"]').waitFor({timeout:20000});
 return {context,page,section,commands,errors};
}
async function check(page,section,label){
 for(const [width,height] of [[1280,800],[430,932],[320,800]]){
  await page.setViewportSize({width,height});await page.waitForTimeout(250);
  for(const scale of [1,2]){
   if(scale===2)await large(page,'[data-oscillation]',true,2);
   const fit=await measure(page,'[data-oscillation]');
   assert.deepEqual(fit.out,[],label+' '+width+' px x'+scale+': '+fit.out.join('; '));
   assert(fit.doc<=1,label+' '+width+' px: the page scrolls sideways by '+fit.doc);
   const audit=await page.evaluate(auditText,{root:'[data-oscillation]'});
   assert.deepEqual(audit.overlaps,[],label+' '+width+' px x'+scale+' overlaps');
   if(scale===2)await large(page,'[data-oscillation]',false);
  }
 }
}
async function shoot(page,section,name,theme){
 if(!shots)return;
 for(const [width,height,scale] of [[1280,800,1],[430,932,1],[430,932,2]]){
  await page.setViewportSize({width,height});await page.waitForTimeout(300);
  if(scale===2)await large(page,'[data-oscillation]',true,2);
  // Tall enough that the whole section is on screen inside the scrolling pane.
  const tall=Math.min(12000,Math.ceil((await section.boundingBox()).height)+700);
  await page.setViewportSize({width,height:Math.max(height,tall)});await page.waitForTimeout(300);
  await section.screenshot({path:path.join(shots,name+'-'+theme+'-'+width+(scale===2?'-200pct':'')+'.png'),animations:'disabled'});
  if(scale===2)await large(page,'[data-oscillation]',false);
 }
}
try {
 for(const theme of shots?['light','dark']:['dark']){
  // A viewer: the spectrum, peaks and Apply; no save at all.
  canSave=false;oscillationRequests.length=0;
  let {context,page,section,commands,errors}=await open(theme);
  let text=await section.innerText();
  for(const want of ['Load-cell oscillation','Thrust load cell (KG1000)','Fill load cell (KG50)','37.08 Hz','Likely stand','Narrow peak (Q 26): typical of a structural resonance','Amplitude (kg, log scale)','No filter saved'])assert(text.toLowerCase().includes(want.toLowerCase()),want+' missing: '+text);
  assert.equal(await section.locator('[data-spectrum-peak]').count(),2,'both peaks are numbered on the chart');
  assert.equal(await section.locator('[data-oscillation-save]').count(),0,'the save is hidden for an account that may not save');
  assert.equal(await section.locator('[data-oscillation-apply]').count(),1);
  assert(await section.getByRole('checkbox',{name:'Notch 37.08 Hz'}).isChecked(),'the suggested notch is ticked');
  assert(!await section.getByRole('checkbox',{name:'Notch 112.40 Hz'}).isChecked(),'a broad peak is not');
  const options=await section.locator('select[data-oscillation-window] option').allInnerTexts();
  assert.deepEqual(options,['Before ignition (quiet) (-5.0 to -0.2 s)','Burn (0.0 to 4.9 s)','Tail-off (3.9 to 6.9 s)','Custom'],'the station\\'s windows');
  await check(page,section,'viewer');
  await shoot(page,section,'1-viewer-default',theme);
  await page.setViewportSize({width:1280,height:800});
  await section.locator('[data-oscillation-apply]').click();
  await section.locator('[data-review-chart="Thrust, raw and filtered"]').waitFor();
  const preview=oscillationRequests.find(r=>r.path.endsWith('/preview'));
  assert(preview,'Apply sends the preview');const sent=JSON.parse(preview.body);
  assert.deepEqual(sent.notches,[{freq_hz:37.08,q:13.1}]);assert.equal(sent.window,'burn');assert.equal(sent.thresholds.prominence_db,10,'thresholds pass through');
  text=await section.innerText();
  for(const want of ['Effect on the burn values','2231.4 N → 2197.0 N (−1.54 %)','9476.2 N·s → 9474.9 N·s (−0.01 %)','Preview, not saved · Notch 37.1 Hz (Q 13.1)','Thrust load cell (KG1000), raw and filtered'])assert(text.includes(want),want+' missing: '+text);
  assert.equal(await section.locator('[data-oscillation-save]').count(),0);
  await check(page,section,'viewer preview');
  await shoot(page,section,'2-viewer-filtered',theme);
  // A custom window shows its two inputs.
  await page.setViewportSize({width:430,height:932});
  await section.locator('select[data-oscillation-window]').selectOption('custom');
  await section.getByRole('spinbutton',{name:'Window start (s from ignition)'}).waitFor();
  await check(page,section,'custom window');
  await shoot(page,section,'3-custom-window',theme);
  assert(!oscillationRequests.some(r=>r.method==='PUT'),'a viewer never saves');
  assert.deepEqual(commands,[],'the review sends no command');assert.deepEqual(errors,[]);await context.close();
  // An account the station lets save: the save asks first, then saves.
  canSave=true;oscillationRequests.length=0;
  ({context,page,section,commands,errors}=await open(theme));
  assert.equal(await section.locator('[data-oscillation-save]').count(),1,'the save is shown');
  await shoot(page,section,'4-admin-default',theme);
  await page.setViewportSize({width:1280,height:800});
  await section.locator('[data-oscillation-save]').click();
  await page.locator('[data-setting-confirm="loadcell_oscillation"]').waitFor();
  assert(!oscillationRequests.some(r=>r.method==='PUT'),'nothing is saved before the confirmation');
  await shoot(page,page.locator('[data-setting-confirm="loadcell_oscillation"]'),'4b-save-confirmation',theme);
  await page.setViewportSize({width:1280,height:800});
  await page.getByTestId('setting-confirm-button').click();
  await section.getByText('Saved.',{exact:true}).waitFor();
  assert.equal(oscillationRequests.filter(r=>r.method==='PUT').length,1);
  assert((await section.innerText()).includes('Saved filter (by ui-test)'));
  await check(page,section,'admin saved');
  await shoot(page,section,'5-admin-saved',theme);
  assert.deepEqual(commands,[],'saving sends no command');assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS actual Wasm load-cell oscillation review: spectrum, peaks and windows as the station serves them; Apply previews raw against filtered with the burn value changes; save hidden without permission and confirmed with it; 1280/430/320 px with 200 % text fit and pass the text audit; no commands');
}finally{await browser.close();server.closeAllConnections();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

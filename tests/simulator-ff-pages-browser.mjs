// Actual app, synthetic station: the Simulator's pages beyond Runs (Motors,
// Flight, Flight setup, Targets, Compare, Refine) with the station's
// FlightForge worker. A flight card shows its newest FlightForge flight: with
// a worker that burns the motor in flight, the impulse in flight and at the
// pad and whether the passes converged; with an older worker, the note that
// the run's pad thrust curve is flown and why. Refine's Motor by hand posts
// only the typed factors. A read-only account sees results without Fly or
// Burn, and nothing sends a command. Invented values only (the sim/* contract
// fixtures and the numbers below). GS_UI_ARTIFACTS saves screenshots.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace('let lists={',String.raw`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const status=contract('live-prediction/status'),catalog=contract('sim/catalog'),listing=contract('sim/runs'),progress=contract('sim/progress');
const flightRun=contract('sim/run-flight'),groundRun=contract('sim/run-ground-test');
const feature=(id,label,api,ok,reason)=>({id,label,needs_api:api,needs_capabilities:['tasks'],available:ok,reason:ok?null:reason});
const workerDoc=api=>({format:'gs26.flightforge_worker',running:true,program:'flightforge',api,commit:'0000000',capabilities:['tasks'],reason:null,features:[
  feature('progress','Live progress of FlightForge tasks','1.6',true),
  feature('refine','Refine a simulated flight to a recording','1.8',true),
  feature('manual_refine','Fly chosen drag and mass values','1.8',true),
  feature('manual_motor_refine','Burn the motor with chosen factors','1.9',api!=='1.8',"Needs FlightForge's worker API 1.9 or newer; this FlightForge has "+api+'.'),
  feature('coupled_flight','Burn the motor in flight','1.10',api==='1.10',"Needs FlightForge's worker API 1.10 or newer; this FlightForge has "+api+'.'),
]});
const curve=n=>Array.from({length:n},(_,i)=>i*0.1);
const coupledFlight={format:'gs26.flightforge_flight',id:'ffflight-1767225800000',label:'Flight in FlightForge',simulated:true,created_ms:1767225800000,by:'ui-test',
  run_id:flightRun.id,run_name:flightRun.name,basis:'coupled',basis_reason:null,state:'finished',error:null,ended_ms:1767225830000,
  result:{basis:'coupled',basis_reason:null,apogee_m:1712.4,impulse_ns:5040,pad_impulse_ns:5000,impulse_gain_ns:40,impulse_gain_percent:0.8,peak_thrust_n:1210,pad_peak_thrust_n:1200,
    coupled:{passes:3,converged:true,model:'simple',last_change_m:0.2,tolerance_m:0.5,nozzle_flow:'attached',tries:[
      {pass:1,apogee_agl_m:1674.1,impulse_ns:5000,peak_thrust_n:1200,max_velocity_m_s:240},
      {pass:2,apogee_agl_m:1712.2,impulse_ns:5039,peak_thrust_n:1209,max_velocity_m_s:243},
      {pass:3,apogee_agl_m:1712.4,impulse_ns:5040,peak_thrust_n:1210,max_velocity_m_s:243}]},
    curves:{time_s:curve(50),flight_thrust_n:curve(50).map(t=>t<4.5?1150+t*12:0),pad_thrust_n:curve(50).map(t=>t<4.5?1140+t*10:0)},
    track:{time_s:[],altitude_m:[]},model:{name:'simple'},warnings:[]}};
const padFlight={...coupledFlight,id:'ffflight-1767225900000',basis:'pad_curve',
  basis_reason:"Flown with the run's pad thrust curve: Needs FlightForge's worker API 1.10 or newer; this FlightForge has 1.9.",
  result:{...coupledFlight.result,basis:'pad_curve',basis_reason:"Flown with the run's pad thrust curve: Needs FlightForge's worker API 1.10 or newer; this FlightForge has 1.9.",
    coupled:null,impulse_ns:null,pad_impulse_ns:null,impulse_gain_ns:null,impulse_gain_percent:null,curves:null}};
const motorRecord={format:'gs26.flightforge_motor_refine',id:'motorfit-1767225700000',simulated:true,created_ms:1767225700000,by:'ui-test',motor:'test-motor-a',
  values:{cstar_efficiency:0.9},fire:null,state:'finished',error:null,ended_ms:1767225705000,
  result:{by_hand:true,comparison:{measured:{impulse_ns:5000},before:{impulse_ns:5300},after:{impulse_ns:5050}},factors:{},run_inputs:{cstar_efficiency:0.9},warnings:[]}};
const ff={api:'1.10',flights:[coupledFlight],posts:[],motorPosts:[]};
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  const json=(v,code=200)=>{res.statusCode=code;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(v));};
  const body=async()=>{let b='';for await(const d of req)b+=d;return b?JSON.parse(b):null;};
  if(pathname==='/api/live_prediction'){json(status);return;}
  if(pathname==='/api/sim/catalog'){json(catalog);return;}
  if(pathname==='/api/sim/runs'){json(listing);return;}
  if(pathname.startsWith('/api/sim/runs/')){const id=pathname.split('/')[4];json(id===flightRun.id?flightRun:id===groundRun.id?groundRun:{error:'No such run.'},id===flightRun.id||id===groundRun.id?200:404);return;}
  if(pathname==='/api/sim/progress'){json(progress);return;}
  if(pathname==='/api/sim/targets'){json({format:'gs26.sim_targets',label:'Planning targets',planning:{fill_mass_kg:7.5,pressure_psi:700,source:'manual',set_ms:1767225000000,by:'ui-test'},
    operational:{fill_mass_kg:8.0,pressure_psi:750},note:"Planning values for the Simulator only. The station's operational fill targets are separate and are not changed here.",
    limits:{fill_mass_kg:[0.1,50],pressure_psi:[0,2000]}});return;}
  if(pathname==='/api/sim/flight_setup'){json({format:'gs26.sim_flight_setup',label:'Flight setup',running:false,limits:{target_apogee_m:[30,30000]},
    note:"A planning solve: the planner's own plan and the station's fill targets are not changed.",
    result:{id:'planner:1767225000000',computed_ms:1767225000000,by:'ui-test',vehicle:'planner',solution:{status:'solved',target_apogee_m:1700,fill_mass_kg:7.4,supercharge_psi:700,
      apogee_m:1701,apogee_band_m:[1650,1750],apogee_band_confidence:0.95,max_achievable_apogee_m:2100,min_achievable_apogee_m:900,rail_exit_mps:24.1,max_mach:0.62,
      time_to_apogee_s:21.5,burnout_s:4.6,drift_m:310,drift_bearing_deg:70,impulse_ns:5000,warnings:[]}}});return;}
  if(pathname==='/api/sim/compare'){json({format:'gs26.sim_compare',kind:'flight',reference:null,series:[],figures:[]});return;}
  if(pathname==='/api/fire_archive'){json({fires:[]});return;}
  if(pathname==='/api/recordings'){json([]);return;}
  if(pathname==='/api/flightforge/worker'){json(workerDoc(ff.api));return;}
  if(pathname==='/api/flightforge/refines'){json({format:'gs26.flightforge_refines',label:'SIMULATION',refines:[],refined:null,limits:{}});return;}
  if(pathname==='/api/flightforge/refined'){json({format:'gs26.flightforge_refined',refined:null});return;}
  if(pathname==='/api/flightforge/flight_form'){json(contract('sim/flightforge-flight-form'));return;}
  if(pathname==='/api/flightforge/flights'&&req.method==='POST'){const r=await body();ff.posts.push(r);json({...coupledFlight,state:'running',result:null},202);return;}
  if(pathname==='/api/flightforge/flights'){json({format:'gs26.flightforge_flights',label:'SIMULATION',flights:ff.flights.map(f=>({...f,result:f.result&&{...f.result,curves:undefined,track:undefined}}))});return;}
  if(pathname.startsWith('/api/flightforge/flights/')){const f=ff.flights.find(x=>x.id===pathname.split('/')[4]);json(f||{error:'No such FlightForge flight.'},f?200:404);return;}
  if(pathname==='/api/flightforge/motor_refines'&&req.method==='POST'){const r=await body();ff.motorPosts.push(r);json({...motorRecord,state:'running',result:null},202);return;}
  if(pathname==='/api/flightforge/motor_refines'){json({format:'gs26.flightforge_motor_refines',label:'SIMULATION',
    factors:[{id:'injector_cd',label:'Injector discharge coefficient'},{id:'cstar_efficiency',label:'C* efficiency'},{id:'regression_scale',label:'Fuel regression scale'},{id:'vapor_cd_area_mm2',label:'Vapour flow area (Cd·A, mm²)'}],
    motors:['test-motor-a','test-motor-b'],records:[motorRecord]});return;}
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const errors=[];
 const out=process.env.GS_UI_ARTIFACTS;
 if(out)fs.mkdirSync(out,{recursive:true});
 async function contextFor(viewport){
   const context=await browser.newContext({viewport});
   await context.addInitScript(()=>Object.defineProperty(navigator,'onLine',{get:()=>true}));
   await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_map_distance_units','metric');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
   const commands=[];
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
     socket.onMessage(m=>commands.push(m));
     const timer=setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);
     timer.unref();socket.onClose(()=>clearInterval(timer));
   });
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(20000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   return {context,page,commands};
 }
 async function openPage(page,key){
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name:'Simulator',exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();await page.locator('[data-simulator-page]').waitFor();
   await page.locator('[data-sim-page="'+key+'"]').click();
   await page.locator('[data-sim-panel="'+key+'"]').waitFor();
 }
 async function shot(page,name){if(!out)return;const size=page.viewportSize();await page.setViewportSize({width:size.width,height:3200});await page.waitForTimeout(500);
   await page.locator('[data-simulator-page]').screenshot({path:path.join(out,name)});await page.setViewportSize(size);await page.waitForTimeout(200);}
 const noScroll=async(page,w)=>assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+w);

 // A coupled worker: both impulses and Converged on the card, the result, Fly for an editor.
 {
   const {context,page,commands}=await contextFor({width:1280,height:900});
   await openPage(page,'flight');
   const part=page.locator('[data-ff-flight-part="'+flightRun.id+'"]');
   await part.locator('[data-ff-basis="coupled"]').waitFor();
   const text=await part.innerText();
   for(const want of ['Impulse in flight','5040 N·s','Impulse at the pad','5000 N·s','+40 N·s (+0.8 %)','Converged','Yes, 3 passes'])assert(text.includes(want),'card shows '+want+': '+text);
   assert.equal(await part.locator('[data-ff-fallback]').count(),0,'no fallback note with a coupled worker');
   assert(await part.locator('[data-ff-fly]').isVisible(),'an editor may fly the run');
   await shot(page,'ff-flight-cards-coupled.png');
   await part.locator('[data-ff-flight-open]').click();
   const detail=page.locator('[data-ff-flight-detail]');
   await detail.locator('[data-ff-tries]').waitFor();
   assert.equal(await detail.locator('[data-ff-tries] tbody tr').count(),3);
   await shot(page,'ff-flight-result.png');
   // Fly opens FlightForge's New flight; its primary button posts the chosen options only.
   await part.locator('[data-ff-fly]').click();
   const form=page.locator('[data-ff-new-flight]');
   await form.locator('[data-ff-card="launch"]').waitFor();
   await shot(page,'ff-new-flight.png');
   await form.locator('[data-ff-submit]').click();
   for(let i=0;i<50&&!ff.posts.length;i++)await page.waitForTimeout(100);
   assert.equal(ff.posts.length,1);
   assert.equal(ff.posts[0].run_id,flightRun.id);
   assert.deepEqual([ff.posts[0].rail,ff.posts[0].typed],[{},{}],'nothing typed: no values sent');
   assert.equal(ff.posts[0].vehicle,undefined,'the rocket vehicle unless edited');
   for(const key of ['motors','flight-setup','targets','compare']){await openPage(page,key);await page.waitForTimeout(400);await shot(page,'ff-page-'+key+'.png');}
   await openPage(page,'refine');
   const hand=page.locator('[data-sim-motor-by-hand]');
   await hand.locator('[data-sim-motor-chip="test-motor-a"]').waitFor();
   assert.equal(await hand.locator('select').count(),0,'two motors are chips');
   assert(await hand.locator('[data-sim-motor-record]').first().innerText().then(t=>t.includes('5300 N·s → 5050 N·s')));
   await hand.locator('[data-sim-motor-chip="test-motor-b"]').click();
   await hand.locator('[data-sim-motor-factor="cstar_efficiency"]').fill('0.92');
   await shot(page,'ff-refine-motor-by-hand.png');
   await hand.locator('[data-sim-motor-burn]').click();
   for(let i=0;i<50&&!ff.motorPosts.length;i++)await page.waitForTimeout(100);
   assert.deepEqual(ff.motorPosts,[{motor:'test-motor-b',values:{cstar_efficiency:0.92}}]);
   assert.deepEqual(commands,[],'no command from any page');
   await context.close();
 }
 // An older worker: the pad curve is flown and the card says so.
 {
   ff.api='1.9';ff.flights=[padFlight];
   const {context,page}=await contextFor({width:1280,height:900});
   await openPage(page,'flight');
   const part=page.locator('[data-ff-flight-part="'+flightRun.id+'"]');
   await part.locator('[data-ff-basis="pad_curve"]').waitFor();
   assert.match(await part.locator('[data-ff-note]').innerText(),/pad thrust curve.*1\.10/);
   assert.equal(await part.locator('[data-ff-fallback]').count(),0,'the reason is said once');
   assert.equal(await part.getByText('Impulse in flight').count(),0);
   await shot(page,'ff-flight-cards-older-worker.png');
   await context.close();
   // No FlightForge flight yet: Fly says what an older worker will fly.
   ff.flights=[];
   const fresh=await contextFor({width:1280,height:900});
   await openPage(fresh.page,'flight');
   const empty=fresh.page.locator('[data-ff-flight-part="'+flightRun.id+'"]');
   assert.match(await empty.locator('[data-ff-fallback]').innerText(),/flies the run's pad thrust curve, not the motor burnt in flight.*1\.10/);
   await fresh.context.close();
   ff.api='1.10';ff.flights=[coupledFlight];
 }
 // Phone width: the cards fit.
 {
   const {context,page}=await contextFor({width:390,height:844});
   await openPage(page,'flight');
   await page.locator('[data-ff-basis="coupled"]').waitFor();
   await noScroll(page,390);
   await shot(page,'ff-flight-cards-phone.png');
   await context.close();
 }
 // Read-only: results without Fly or Burn.
 {
   const roles=session.roles,permissions=session.permissions;
   session.roles=[];session.permissions={view_data:true,send_commands:false};
   const {context,page,commands}=await contextFor({width:1280,height:900});
   await openPage(page,'flight');
   const part=page.locator('[data-ff-flight-part="'+flightRun.id+'"]');
   await part.locator('[data-ff-basis="coupled"]').waitFor();
   assert.equal(await part.locator('[data-ff-fly]').count(),0,'no Fly for a viewer');
   await shot(page,'ff-flight-cards-read-only.png');
   await openPage(page,'refine');
   await page.locator('[data-sim-motor-record]').first().waitFor();
   assert.equal(await page.locator('[data-sim-motor-burn],[data-sim-motor-factor]').count(),0,'no Burn for a viewer');
   assert.deepEqual(commands,[]);
   await context.close();
   session.roles=roles;session.permissions=permissions;
 }
 assert.equal(ff.posts.length,1);assert.equal(ff.motorPosts.length,1);
 assert.deepEqual(errors,[]);
 console.log('PASS Simulator FlightForge pages: coupled card (impulse in flight and at the pad, gain, Converged), result with passes, Fly opens New flight and posts only the chosen options, older worker states the pad curve and why, Motor by hand posts only typed factors, phone width fits, read-only sees no Fly or Burn, no command sent');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

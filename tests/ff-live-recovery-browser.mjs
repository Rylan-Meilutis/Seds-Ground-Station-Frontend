// Actual app, synthetic station: the FlightForge integration's live parts at
// phone and desktop width, light and dark, 100 % and 200 % text. The
// Simulator page's "Live FlightForge flight" card (on the pad, and in flight
// beside the built-in predictor) and the Recovery card with its landing trace
// (the station's flightforge_live and recovery blocks), the Recovery card on
// the Map tab, the live apogee's "Moved" line in flight, and
// FlightForge's New flight form. Nothing scrolls sideways and nothing sends
// a command. Invented values only (the contract fixtures and the numbers in
// simulator-ff-pages-browser.mjs). GS_UI_ARTIFACTS saves screenshots.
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
const measuredFlight={format:'gs26.flightforge_live_flight',mode:'measured',id:'fflive-1767226000000',label:'Live FlightForge flight (measured)',state:'finished',error:null,
  inputs:{motor_label:'test motor',thrust_factor:1.024,burnout_s:6.2,wind_layers:3,weather_rev:2},result:{apogee_m:3100,landing:{lat_deg:31.79,lon_deg:-102.02,distance_m:4300,bearing_deg:35}},
  comparison:{builtin:{apogee_m:3000},apogee_difference_m:100,landing_apart:{distance_m:140,bearing_deg:75}}};
const ff={api:'1.10',flights:[coupledFlight],posts:[],motorPosts:[],inFlight:false};
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  const json=(v,code=200)=>{res.statusCode=code;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(v));};
  const body=async()=>{let b='';for await(const d of req)b+=d;return b?JSON.parse(b):null;};
  if(pathname==='/api/live_prediction'){json(ff.inFlight?{...status,stage_now:'in_flight',flight_state:'InFlight',recovery:null,in_flight:{...status.in_flight,created_ms:Date.now()},flightforge_live:{...status.flightforge_live,mode:'in_flight',latest:measuredFlight}}:status);return;}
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
  if(pathname==='/api/flightforge/flight_form'){json(contract('sim/ff-new-flight-form'));return;}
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
 async function contextFor(viewport,theme,scale){
   const context=await browser.newContext({viewport,colorScheme:theme==='dark'?'dark':'light'});
   await context.addInitScript(()=>Object.defineProperty(navigator,'onLine',{get:()=>true}));
   await context.addInitScript(({session,origin,theme})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme==='dark'?'default':'light');localStorage.setItem('gs_map_distance_units','metric');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
   const commands=[];
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
     socket.onMessage(m=>commands.push(m));
     const timer=setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);
     timer.unref();socket.onClose(()=>clearInterval(timer));
   });
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(20000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   if(scale===2){await page.addStyleTag({content:'html{font-size:200% !important}'});await page.waitForTimeout(300);}
   return {context,page,commands};
 }
 async function nav(page,name){
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name,exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();
 }
 async function openPage(page,key){
   await nav(page,'Simulator');await page.locator('[data-simulator-page]').waitFor();
   await page.locator('[data-sim-page="'+key+'"]').click();
   await page.locator('[data-sim-panel="'+key+'"]').waitFor();
 }
 async function shot(locator,name){if(!out)return;const page=locator.page(),size=page.viewportSize();await page.setViewportSize({width:size.width,height:4000});await page.waitForTimeout(400);await locator.scrollIntoViewIfNeeded();await locator.screenshot({path:path.join(out,name)});await page.setViewportSize(size);await page.waitForTimeout(200);}
 const narrowest=async(locator,what)=>{const w=await locator.evaluate(e=>Math.min(...[...e.querySelectorAll('dd,strong,p')].map(c=>c.getBoundingClientRect().width).filter(x=>x>0)));assert(w>=60,what+': no column squeezed to '+w+' px');};
 const noScroll=async(page,w)=>assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+w);
 const fits=async(locator,what)=>assert(await locator.evaluate(e=>[...e.querySelectorAll('*')].every(c=>c.getBoundingClientRect().right<=e.getBoundingClientRect().right+1)),what+' stays inside its card');
 for(const width of [430,1280])for(const theme of ['light','dark'])for(const scale of [1,2]){
   const tag=width+'-'+theme+'-'+(scale*100);
   ff.inFlight=false;
   const {context,page,commands}=await contextFor({width,height:900},theme,scale);
   // The Simulator page: the live FlightForge flight and the recovery.
   await openPage(page,'runs');
   const live=page.locator('[data-ff-live]');await live.waitFor();
   const liveText=await live.innerText();
   for(const want of ['Live FlightForge flight','On the pad','nice 19','up to date','7.50 kg, 700 psig, 15.0 °C','Its burn is the in-flight prediction','Advisory'])assert(liveText.toLowerCase().includes(want.toLowerCase()),tag+' live card shows '+want+': '+liveText);
   const rec=page.locator('[data-recovery="simulator"]');await rec.waitFor();
   const recText=await rec.innerText();
   for(const want of ['Recovery','From launch site (no ground station position)','Drift from the pad','Off the pre-flight prediction','Off the last in-flight estimate'])assert(recText.toLowerCase().includes(want.toLowerCase()),tag+' recovery shows '+want+': '+recText);
   const trace=rec.locator('[data-landing-trace]');await trace.locator('summary').click();
   assert.equal(await trace.locator('[data-landing-trace-row]').count(),4,'four landing estimates '+tag);
   assert.match(await trace.innerText(),/After landing \(last fix, latest winds\)/);
   // The table and its note scale with the text size, like the rows above them.
   const sizes=await rec.evaluate(e=>({row:parseFloat(getComputedStyle(e.querySelector('dd')).fontSize),cell:parseFloat(getComputedStyle(e.querySelector('[data-landing-trace-row] span')).fontSize)}));
   assert(sizes.cell>=0.75*sizes.row,tag+' trace table scales with the text: '+JSON.stringify(sizes));
   await noScroll(page,tag);await fits(live,'live card '+tag);await fits(rec,'recovery '+tag);await narrowest(rec,'recovery '+tag);await narrowest(live,'live card '+tag);
   await shot(live,'ff-live-card-'+tag+'.png');await shot(rec,'recovery-simulator-'+tag+'.png');
   // New flight form.
   await openPage(page,'flight');
   const part=page.locator('[data-ff-flight-part="'+flightRun.id+'"]');
   await part.locator('[data-ff-fly]').click();
   const form=page.locator('[data-ff-new-flight]');await form.locator('[data-ff-card="launch"]').waitFor();
   await noScroll(page,'new flight '+tag);
   const off=form.locator('[data-ff-option][disabled]');
   assert((await off.count())>0,'an off choice is shown disabled');
   // UI-STYLE §9: buttons are as wide as their words, never stretched across a column.
   const widths=await form.evaluate(f=>{const card=f.getBoundingClientRect().width;
     const btn=[...f.querySelectorAll('[data-ff-submit],[data-ff-new-close],[data-ff-option]')].map(b=>{const r=b.getBoundingClientRect(),col=b.closest('[data-ff-card]')||f;
       const s=getComputedStyle(b),range=document.createRange();range.selectNodeContents(b);
       const words=range.getBoundingClientRect().width,edge=parseFloat(s.paddingLeft)+parseFloat(s.paddingRight)+parseFloat(s.borderLeftWidth)+parseFloat(s.borderRightWidth);
       return {id:b.dataset.ffOption||(b.hasAttribute('data-ff-submit')?'fly':'close'),w:r.width,col:col.getBoundingClientRect().width,words,edge};});
     // The Motor card holds its few lines at the top: no row stretched to the card's height.
     const motor=f.querySelector('[data-ff-card="motor"]'),kids=[...motor.children].map(k=>k.getBoundingClientRect());
     const gaps=kids.slice(1).map((k,i)=>k.top-kids[i].bottom);
     return {card,btn,gaps};});
   // As wide as its words and padding (a 44 px touch minimum aside), never the column.
   for(const b of widths.btn)assert(b.w<=Math.max(b.words+b.edge+4,48),tag+' '+b.id+' button is content width: '+JSON.stringify(b));
   assert(Math.max(...widths.gaps)<40,tag+' no empty gap in the Motor card: '+JSON.stringify(widths.gaps));
   await shot(form,'ff-new-flight-'+tag+'.png');
   await form.locator('[data-ff-new-close]').click();
   // The Map tab's recovery card.
   await nav(page,'Recovery Map');
   const map=page.locator('[data-recovery="map"]');await map.waitFor();
   await noScroll(page,'map '+tag);
   // Compact on the Map tab: one line in view, the rest in a closed disclosure, the map not pushed away.
   assert.match(await map.locator('[data-recovery-headline]').innerText(),/^From launch site/);
   assert.equal(await map.locator('[data-recovery-row]').first().isVisible(),false,tag+' rows start closed on the map');
   const box=await map.boundingBox(),vh=page.viewportSize().height;
   assert(box.y+box.height<=0.6*vh,tag+' recovery card leaves the map in view: '+JSON.stringify({box,vh}));
   if(scale===1)await shot(map,'recovery-map-'+tag+'.png');
   // In flight: the live apogee says how much it moved and why.
   ff.inFlight=true;
   const moved=page.locator('[data-live-apogee="map"] [data-live-apogee-moved]');
   await moved.waitFor({timeout:30000});
   assert.match(await moved.innerText(),/Moved .* since the last update \(Thrust factor 1\.018 → 1\.024\)/);
   const why=page.locator('[data-live-apogee="map"] [data-live-apogee-causes]');
   await why.locator('summary').click();
   assert.match(await why.innerText(),/The measured thrust \(accelerometer\): \+/);
   // The predicted apogee is the largest text on its card.
   const heads=await page.locator('[data-live-apogee="map"]').evaluate(e=>{const v=e.querySelector('[data-live-apogee-value]');const big=parseFloat(getComputedStyle(v.querySelector('strong')).fontSize);
     return {big,others:[...e.querySelectorAll('span,p,strong,summary')].filter(x=>!x.closest('[data-live-apogee-value] strong')&&x!==v.querySelector('strong')).map(x=>parseFloat(getComputedStyle(x).fontSize))};});
   assert(heads.others.every(x=>x<heads.big),tag+' headline is the largest: '+JSON.stringify(heads));
   assert.equal(await page.locator('[data-recovery="map"]').count(),0,'no recovery card before landing');
   await noScroll(page,'in flight '+tag);
   if(scale===1)await shot(page.locator('[data-live-apogee="map"]'),'live-apogee-moved-'+tag+'.png');
   // In flight, FlightForge beside the built-in predictor on the Simulator page.
   await openPage(page,'runs');
   const flying=page.locator('[data-ff-live]');
   await page.waitForFunction(()=>document.querySelector('[data-ff-live-mode]')?.textContent.includes('In flight'),null,{timeout:30000});
   const flyingText=await flying.innerText();
   for(const want of ["Built-in predictor's apogee",'FlightForge minus built-in','Landings apart','thrust ×1.024'])assert(flyingText.includes(want),tag+' in flight shows '+want+': '+flyingText);
   await noScroll(page,'in flight sim '+tag);await narrowest(flying,'live card in flight '+tag);
   await shot(flying,'ff-live-in-flight-'+tag+'.png');
   // Headline, then the figures, then the notes, at either text size; the In flight card's altitudes use the station's unit.
   const order=async(card,what,headline)=>{const f=await card.evaluate((e,h)=>{const px=x=>x?parseFloat(getComputedStyle(x).fontSize):0;
     const all=s=>[...e.querySelectorAll(s)].map(px);return {head:h?px(e.querySelector(h)):0,value:Math.min(...all('.gs26-sim-figure strong')),label:Math.max(...all('.gs26-sim-figure span')),note:Math.max(...all('.gs26-card-note')),other:Math.max(...all('p:not(.gs26-card-note),summary,li'))};},headline);
     if(headline){assert(f.head>f.value,what+' headline '+f.head+' above the figures '+f.value);assert(f.head>=f.other,what+' headline is the largest text');}
     assert(f.note<f.value&&f.label<f.value,what+' notes '+f.note+' and labels '+f.label+' below the figures '+f.value);};
   await order(flying,'live card '+tag,'[data-ff-live-headline]');
   const inFlight=page.locator('[data-sim-in-flight]');
   await order(inFlight,'In flight card '+tag,null);
   const inFlightText=await inFlight.innerText();
   assert(/Predicted apogee[^\n]*\n[\d,]+ ft/.test(inFlightText)&&inFlightText.includes(' ft MSL)')&&!/\d m\b/.test(inFlightText),tag+' In flight card in the station unit (ft): '+inFlightText);
   assert.deepEqual(commands,[],'no command '+tag);
   await context.close();
 }
 assert.deepEqual(errors,[]);
 console.log('PASS FlightForge live parts: live FlightForge flight card, recovery card (Simulator and Map), moved-and-why in flight, New flight form; 430 and 1280 px, light and dark, 100 and 200 % text; no sideways scroll; no command sent');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

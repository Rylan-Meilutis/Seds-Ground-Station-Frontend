// Actual optimized Wasm, inert localhost APIs; no commands or hardware access.
// The Motor & flight tab in HITL with no simulator on shows real data: no
// SIMULATED badge or notice. The station decides (GroundStation26
// flight_review/labels.rs); when it marks a simulated source the tab shows
// the station's notice and badges as given.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8');
const boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href));
fixture=fixture.replace('let lists={',`const realMotor={report_origin:'live',simulated:false,ignition_ms:1000,window_from_ms:-4000,window_to_ms:18000,report:{id:'live-1',capture_label:'HITL run',status:'provisional',simulated:false,mode:'hitl',total_impulse_ns:9192,burn_time_s:5.6,peak_thrust_n:3295,average_thrust_n:1627,impulse_sigma_ns:900,curve:[[0,0],[0.8,3295],[5,400],[7.5,0]],quality_flags:[],flags:[]}};
const realFlight={simulated:false,data_label:'FC telemetry',events:[],altitude_curve:[[0,0],[10,800]],altitude_source:'FC Kalman altitude',velocity_curve:[],velocity_source:''};
const hitlLive={mode:'hitl',mode_label:'HITL',igt_active:false,firmware_sim:false,simulated:false,motor_simulated:false,flight_simulated:false,simulated_notice:null,show_motor:true,show_flight:true,capture:{label:'HITL run',kind:'hitl',open:true,window_start_ms:0},motor:realMotor,flight:realFlight,latest_capture_id:null,latest_capture_label:null};
let liveReview=hitlLive;
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/flight_review/live'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(liveReview));return;}
  if(pathname==='/api/station_mode'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify((b=>b&&typeof b.effective_mode==='string'?{...b,mode_profile:JSON.parse(process.getBuiltinModule('node:fs').readFileSync('tests/fixtures/backend-contract/station-modes/snapshot.json','utf8')).modes.find(m=>m.id===b.effective_mode)?.profile??null}:{...b,mode_profile:null})({effective_mode:'hitl',synchronized:true,local_build_mode:'hitl',primary:true})));return;}
  if(pathname==='/api/checklists'||`);
fixture+=`try {
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const commands=[],errors=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{socket.onMessage(data=>commands.push(data));});
 const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));await page.goto(origin+'/dashboard');await page.getByRole('button',{name:/Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button',{name:'Motor & flight',exact:true}).click();
 const review=page.locator('[data-flight-review]');
 await review.locator('[data-review-section="motor"]').waitFor();await review.locator('[data-review-section="flight"]').waitFor();
 for(const width of [1280,390]){
  await page.setViewportSize({width,height:900});await page.waitForTimeout(300);
  const text=await review.innerText();
  assert(text.includes('HITL'),'the station mode label is shown: '+text);
  assert.equal(await review.locator('[data-review-simulated]').count(),0,'no SIMULATED badge in HITL without a simulator');
  assert.equal(await review.locator('[data-review-notice]').count(),0,'no simulated notice in HITL without a simulator');
  assert(!/SIMULATED/i.test(text)&&!/simulated data/i.test(text),'nothing says simulated: '+text);
  assert(text.includes('Total impulse'),'the real motor values show');
 }
 // The station marks a simulated source: its notice and badges, as given.
 liveReview={...hitlLive,firmware_sim:true,simulated:true,motor_simulated:true,flight_simulated:true,simulated_notice:'Simulated data source (firmware sim): every value here is SIMULATED.',motor:{...realMotor,simulated:true},flight:{...realFlight,simulated:true}};
 await review.locator('[data-review-notice]').waitFor({timeout:8000});
 assert((await review.locator('[data-review-notice]').innerText()).includes('Simulated data source (firmware sim)'));
 assert.equal(await review.locator('[data-review-simulated]').count(),3,'header, motor and flight badges');
 assert.deepEqual(commands,[],'viewing the review sends no command');assert.deepEqual(errors,[]);await context.close();
 console.log('PASS actual Wasm Motor & flight tab: HITL without a simulator shows no SIMULATED badge or notice (desktop/mobile); a station-marked simulated source shows the station notice and badges');
}finally{await browser.close();server.closeAllConnections();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

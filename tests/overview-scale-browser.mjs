// System overview readability: the actual web bundle against a synthetic
// station (loopback only, no commands). At desktop sizes the diagram is scaled
// to its panel (fit the width, never below the readable scale, cropped to what
// the view draws), so node labels and values render at 11 px or more in the
// System overview tab and in Mission Live's no-camera view. On a phone a
// summary above the diagram gives the station's link health and the view's
// key values, readable, with the diagram below.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/overview-scale-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves desktop and phone screenshots)
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const shots=process.env.GS_UI_ARTIFACTS;if(shots)fs.mkdirSync(shots,{recursive:true});
// Report only (before/after comparisons): print the sizes, assert nothing.
const measureOnly=process.env.GS_OVERVIEW_MEASURE_ONLY==='1';
const MIN_LABEL_PX=11;
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['admin'],permissions:{view_data:true,send_commands:true}};
const station=JSON.parse(fs.readFileSync('src/telemetry_dashboard/live_diagrams/topologies/flight.json','utf8'));
const programState=()=>({server_now_ms:Date.now(),
 broadcast:{...example('live-streams').broadcast,label:'Mission fixture',layout:'hero',featured_stream_id:'pad',hidden_stream_ids:[],delay_seconds:1,replay:null,recorded_replay:null,comms_audio_enabled:false,commentary_audio_enabled:false},
 streams:[],
 telemetry:{phase:'Idle',test_fire_mode:false,profile:'ground',stats:[{label:'Tank pressure',value:412,unit:'psi',precision:0}],cycle_seconds:5,stats_per_page:3,t_clock:'T− 10:00',
  sequence_visuals:{version:1,valves:{}}},
 diagram_topology:null,studio:null,vehicle_geometry_hash:null});
const pageFiles={'/program':'station_ui/pages/program.html','/assets/program-art.js':'station_ui/scripts/program-art.js','/assets/stream-sequence-visuals.js':'station_ui/scripts/stream-sequence-visuals.js',
 '/assets/program-diagram.js':'station_ui/scripts/program-diagram.js','/assets/program-studio.js':'station_ui/scripts/program-studio.js','/assets/stay-awake.js':'station_ui/scripts/stay-awake.js'};
const emptyScripts=new Set(['/assets/hls.min.js','/assets/program-audio.js']);
const server=http.createServer((req,res)=>{
 const url=new URL(req.url,'http://localhost'),pathname=url.pathname;
 if(req.method!=='GET'){res.statusCode=405;res.end();return;}
 if(pageFiles[pathname]){const file=pageFiles[pathname];res.setHeader('Content-Type',file.endsWith('.html')?'text/html':'text/javascript');res.end(fs.readFileSync(file));return;}
 if(emptyScripts.has(pathname)){res.setHeader('Content-Type','text/javascript');res.end('');return;}
 if(pathname==='/api/media-assets/program/state'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(programState()));return;}
 if(pathname==='/api/diagrams'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({diagrams:[station],errors:[]}));return;}
 if(pathname.startsWith('/api/')){
  res.setHeader('Content-Type','application/json');
  const data=pathname==='/api/auth/session'?session:pathname==='/api/layout'?example('layout.full'):pathname==='/api/action_policy'?example('action-policy')
   :pathname==='/api/live_streams'?{...example('live-streams'),program_url:'/program?ticket=fixture',can_manage_stream:false,can_preview_live:false,streams:[],broadcast:programState().broadcast}
   :pathname==='/api/vehicle'?{}:[];
  res.end(JSON.stringify(data));return;
 }
 const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1),file=path.resolve(root,relative);
 if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
 const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
 res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const browser=await chromium.launch({headless:true,...(process.env.CHROME_BINARY?{executablePath:process.env.CHROME_BINARY}:{})});
const sockets=new Set();let pressure=400;
const link=(id,label,state,summary,age_ms,stale_after_ms,lost_after_ms)=>({id,label,state,summary,age_ms,stale_after_ms,lost_after_ms,detail:null});
const linkHealth=()=>[link('fill','Fill system','fresh','4/4 boards',200,3000,12000),link('av_bay','AV bay','fresh','3/3 boards · direct',300,3000,12000),
 link('rrls','RRLS','fresh','standby (direct radio)',1500,7500,14999),link('rrls_relay','RRLS relay','idle','standby',null,null,null)];
const pump=setInterval(()=>{pressure+=1;const now=Date.now();
 const data=[{timestamp_ms:now,data_type:'PRESSURE_TRANSDUCER_CALIBRATED',sender_id:'VB',values:[pressure]},{timestamp_ms:now,data_type:'LOADCELL_50_WEIGHT_KG',sender_id:'DAQ',values:[8.25]},
  {timestamp_ms:now,data_type:'BATTERY_VOLTAGE',sender_id:'VB',values:[16.1]},{timestamp_ms:now,data_type:'VALVE_STATE',sender_id:'GB',values:[0,1,0,0,1,0,1]}];
 for(const s of sockets){s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:now}}));s.send(JSON.stringify({ty:'TelemetryBatch',data}));
  s.send(JSON.stringify({ty:'NetworkTopology',data:{generated_ms:now,simulated:false,nodes:[],links:[],health:[],link_health:linkHealth()}}));}},300);

// Smallest rendered size (CSS px on screen) of each kind of diagram text in `scope`.
const fontSizes=(page,scope)=>page.evaluate(scope=>{
 const out={};
 for(const [kind,sel] of Object.entries({node:'.pid-node-label',value:'.pid-reading-value',valve:'.pid-valve-label',label:'.pid-reading-label'})){
  let min=Infinity;
  for(const t of document.querySelectorAll(`${scope} svg.gs26-pid ${sel}`)){
   if(!t.textContent.trim()||!t.getClientRects().length)continue;
   const m=t.getScreenCTM();min=Math.min(min,parseFloat(getComputedStyle(t).fontSize)*Math.hypot(m.a,m.b));
  }
  out[kind]=Math.round(min*100)/100;
 }
 const r=document.querySelector(`${scope} svg.gs26-pid`).getBoundingClientRect();out.svg=[Math.round(r.width),Math.round(r.height)];
 return out;},scope);
const results=[];
function checkDesktop(where,size,sizes){
 results.push({where,size,...sizes});
 if(measureOnly)return;
 assert(sizes.node>=MIN_LABEL_PX,`${where} ${size}: node labels ${sizes.node} px >= ${MIN_LABEL_PX} `+JSON.stringify(sizes));
 assert(sizes.value>=MIN_LABEL_PX,`${where} ${size}: values ${sizes.value} px >= ${MIN_LABEL_PX} `+JSON.stringify(sizes));
}
const shot=async(page,name)=>{if(shots)await page.screenshot({path:path.join(shots,name+'.png')});};

try{
 const context=await browser.newContext({viewport:{width:1280,height:800}});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  // Every page enabled (System overview is not in the station's default set).
  if(location.pathname!=='/program')localStorage.setItem('gs26_dashboard_customization_v1_'+origin.replace(/[^a-zA-Z0-9]/g,'_'),'{}');
  if(location.pathname!=='/program')localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{sockets.add(s);s.onClose(()=>sockets.delete(s));s.onMessage(()=>{});});
 const page=await context.newPage();page.setDefaultTimeout(30000);const errors=[];page.on('pageerror',e=>errors.push(e.message));
 const nav=page.locator('nav[aria-label="Mission navigation"]');
 async function openTab(label){
  // Mission Live opens in stream mode, which hides the navigation.
  const exit=page.getByRole('button',{name:'Exit stream mode'});
  if(await exit.count()&&await exit.first().isVisible())await exit.first().click();
  const link=nav.locator(`a[aria-label="${label}"], a[title="${label}"]`).or(nav.locator('a').filter({hasText:new RegExp(`^\\s*${label}\\s*$`)})).first();
  await link.waitFor({state:'attached'});
  if(!(await link.isVisible())){
   const more=nav.getByRole('button',{name:/^More/}).first();
   if(await more.count()&&await more.isVisible())await more.click();
   else{const menu=page.locator('.gs26-mobile-sidebar-toggle').first();if(await menu.count())await menu.click();}
  }
  await link.click();
 }
 const tabScope='.gs26-pid-page:not([data-embedded=true])',liveScope='[data-testid=mission-live-overview]';
 const waitLinks=scope=>page.waitForFunction(scope=>document.querySelector(`${scope} [data-reading="fill_link"] .pid-reading-value`)?.textContent==='Fresh · 4/4 boards',scope);
 await page.goto(origin+'/dashboard');

 // 1. Desktop: the System overview tab and Mission Live at 1280×800 and 1440×900.
 for(const [w,h] of [[1280,800],[1440,900]]){
  await page.setViewportSize({width:w,height:h});
  await openTab('System overview');
  await page.locator(`${tabScope} #gs26-pid-panel[data-diagram-panel=flight]`).waitFor();
  await waitLinks(tabScope);await page.waitForTimeout(400);
  checkDesktop('System overview tab',`${w}x${h}`,await fontSizes(page,tabScope));
  if(!measureOnly)assert.equal(await page.locator('[data-pid-summary]').count(),0,'no phone summary on a desktop');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no horizontal page overflow');
  await shot(page,`tab-desktop-${w}x${h}`);
  await openTab('Mission Live');
  await page.locator(`${liveScope} #gs26-pid-panel`).waitFor();
  await waitLinks(liveScope);await page.waitForTimeout(400);
  checkDesktop('Mission Live',`${w}x${h}`,await fontSizes(page,liveScope));
  if(!measureOnly){
   // The diagram scrolls inside the programme's video area; the programme bar stays below it.
   const g=await page.evaluate(scope=>{const o=document.querySelector(scope).getBoundingClientRect(),s=document.querySelector(`${scope} .gs26-pid-svg`).getBoundingClientRect(),svg=document.querySelector(`${scope} svg.gs26-pid`).getBoundingClientRect();
    return {overlay:[o.left,o.top,o.right,o.bottom],area:[s.left,s.top,s.right,s.bottom],svg:[svg.left,svg.right]};},liveScope);
   assert(g.area[0]>=g.overlay[0]-1&&g.area[2]<=g.overlay[2]+1&&g.area[3]<=g.overlay[3]+1&&g.area[3]-g.area[1]>120,'Mission Live: the diagram area fits the video area '+JSON.stringify(g));
   assert(g.svg[0]>=g.area[0]-1&&g.svg[1]<=g.area[2]+1,'Mission Live: the diagram fits the width '+JSON.stringify(g));
  }
  await shot(page,`mission-live-desktop-${w}x${h}`);
 }

 // 2. Phones: the summary above the diagram, in the tab and in Mission Live.
 const summary=scope=>page.locator(`${scope} [data-pid-summary]`);
 async function checkPhone(where,scope,size){
  const s=summary(scope);
  await s.waitFor();
  const item=id=>s.locator(`[data-summary-reading="${id}"] .gs26-pid-sum-value`);
  await page.waitForFunction(scope=>document.querySelector(`${scope} [data-pid-summary] [data-summary-reading="fill_link"] .gs26-pid-sum-value`)?.textContent==='Fresh · 4/4 boards',scope);
  const links=s.locator('[data-summary-group=links]');
  for(const [id,text] of [['av_bay_link','Fresh · 3/3 boards · direct'],['rrls_link','Fresh · standby (direct radio)'],['rrls_relay','standby']])
   assert.equal(await links.locator(`[data-summary-reading="${id}"] .gs26-pid-sum-value`).textContent(),text,`${where} ${size}: ${id}`);
  const values=s.locator('[data-summary-group=values]');
  await page.waitForFunction(scope=>/\d+ psi/.test(document.querySelector(`${scope} [data-pid-summary] [data-summary-reading="tank_pt"] .gs26-pid-sum-value`)?.textContent||''),scope);
  assert.match(await values.locator('[data-summary-reading="fill_mass"] .gs26-pid-sum-value').textContent(),/8\.25 kg/,`${where} ${size}: fill mass`);
  assert.match(await values.locator('[data-summary-reading="vb_battery"] .gs26-pid-sum-value').textContent(),/16\.10 V/,`${where} ${size}: battery`);
  assert.equal(await values.locator('[data-summary-reading="flight_state"]').count(),1,`${where} ${size}: flight state`);
  // Readable: every summary text at 12 px or more, inside the viewport's width,
  // and the diagram follows below it.
  const g=await s.evaluate(el=>{let min=Infinity,right=0;for(const t of el.querySelectorAll('.gs26-pid-sum-label,.gs26-pid-sum-value')){min=Math.min(min,parseFloat(getComputedStyle(t).fontSize));right=Math.max(right,t.getBoundingClientRect().right);}
   const svg=el.closest('#gs26-pid-panel').querySelector('svg.gs26-pid').getBoundingClientRect();return {min,right,vw:innerWidth,bottom:el.getBoundingClientRect().bottom,svgTop:svg.top,svgW:svg.width};});
  assert(g.min>=12&&g.right<=g.vw+0.5,`${where} ${size}: summary text readable and inside the screen `+JSON.stringify(g));
  assert(g.svgTop>=g.bottom-1&&g.svgW>200,`${where} ${size}: the diagram below the summary `+JSON.stringify(g));
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),`${where} ${size}: no horizontal overflow`);
  await item('tank_pt').textContent();
 }
 for(const [w,h] of [[390,844],[375,667]]){
  await page.setViewportSize({width:w,height:h});
  await openTab('System overview');
  await page.locator(`${tabScope} #gs26-pid-panel`).waitFor();
  if(!measureOnly)await checkPhone('System overview tab',tabScope,`${w}x${h}`);
  else await page.waitForTimeout(1500);
  await shot(page,`tab-phone-${w}x${h}`);
  await openTab('Mission Live');
  await page.locator(`${liveScope} #gs26-pid-panel`).waitFor();
  if(!measureOnly)await checkPhone('Mission Live',liveScope,`${w}x${h}`);
  else await page.waitForTimeout(1500);
  await shot(page,`mission-live-phone-${w}x${h}`);
 }
 // Full screen on a phone: the diagram alone, no summary.
 if(!measureOnly){
  await page.locator(`${liveScope} [data-fullscreen=enter]`).click();
  await page.locator(`${liveScope} #gs26-pid-panel[data-full=true]`).waitFor();
  assert.equal(await summary(liveScope).count(),0,'no summary in full screen');
  await page.locator(`${liveScope} [data-fullscreen=exit]`).click();
  await summary(liveScope).waitFor();
 }
 assert.deepEqual(errors,[]);
 await context.close();
 console.log(JSON.stringify(results));
 console.log('PASS System overview readability: labels and values at '+MIN_LABEL_PX+' px or more at 1280×800 and 1440×900 (tab and Mission Live), phone summary with link health and key values at 390×844 and 375×667');
}finally{clearInterval(pump);await browser.close();await new Promise(r=>server.close(r));}

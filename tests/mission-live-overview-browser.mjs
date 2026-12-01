// Mission Live with no camera on the programme: the actual web bundle and the
// actual programme page against a synthetic station (loopback only, no
// commands). The station mode's System overview covers the programme's video
// area, sized to it, with the programme bar kept below; its values update in
// place and stop while the page is hidden. A camera that plays takes the area
// back; a station without a diagram of its own keeps the programme's artwork
// and valve panel. The station's link health (NetworkTopology link_health)
// shows how it hears the fill system, the AV bay and the RRLS, and a link it
// loses turns lost in place.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/mission-live-overview-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves desktop and phone screenshots)
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const shots=process.env.GS_UI_ARTIFACTS;if(shots)fs.mkdirSync(shots,{recursive:true});
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['admin'],permissions:{view_data:true,send_commands:true}};
const station=JSON.parse(fs.readFileSync('src/telemetry_dashboard/live_diagrams/topologies/flight.json','utf8'));station.title='Flight (station copy)';
let camera=false,diagrams=true;
const streams=()=>camera?[{id:'pad',label:'Pad camera',url:'/camera.webm',online:true,running:true}]:[];
const programState=()=>({server_now_ms:Date.now(),
 broadcast:{...example('live-streams').broadcast,label:'Mission fixture',layout:'hero',featured_stream_id:'pad',hidden_stream_ids:[],delay_seconds:1,replay:null,recorded_replay:null,comms_audio_enabled:false,commentary_audio_enabled:false},
 streams:streams().map(({id,label,url})=>({id,label,url})),
 telemetry:{phase:'Idle',test_fire_mode:false,profile:'ground',stats:[{label:'Tank pressure',value:412,unit:'psi',precision:0}],cycle_seconds:5,stats_per_page:3,t_clock:'T− 10:00',
  sequence_visuals:{version:1,valves:{pilot:{output:{value:true,evidence:'board_reported',age_ms:0,valid_for_ms:2000}}}}},
 diagram_topology:null,studio:null,vehicle_geometry_hash:null});
const pageFiles={'/program':'station_ui/pages/program.html','/assets/program-art.js':'station_ui/scripts/program-art.js','/assets/stream-sequence-visuals.js':'station_ui/scripts/stream-sequence-visuals.js',
 '/assets/program-diagram.js':'station_ui/scripts/program-diagram.js','/assets/program-studio.js':'station_ui/scripts/program-studio.js','/assets/stay-awake.js':'station_ui/scripts/stay-awake.js','/camera.webm':'tests/fixtures/mission-live-camera.webm'};
// No hls.js and no program audio: the camera plays as a plain file in a <video>.
const emptyScripts=new Set(['/assets/hls.min.js','/assets/program-audio.js']);
const server=http.createServer((req,res)=>{
 const url=new URL(req.url,'http://localhost'),pathname=url.pathname;
 if(req.method!=='GET'){res.statusCode=405;res.end();return;}
 if(pageFiles[pathname]){const file=pageFiles[pathname];res.setHeader('Content-Type',file.endsWith('.html')?'text/html':file.endsWith('.webm')?'video/webm':'text/javascript');res.end(fs.readFileSync(file));return;}
 if(emptyScripts.has(pathname)){res.setHeader('Content-Type','text/javascript');res.end('');return;}
 if(pathname==='/api/media-assets/program/state'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(programState()));return;}
 if(pathname==='/api/diagrams'){if(!diagrams){res.statusCode=404;res.end('not found');return;}res.setHeader('Content-Type','application/json');res.end(JSON.stringify({diagrams:[station],errors:[]}));return;}
 if(pathname.startsWith('/api/')){
  res.setHeader('Content-Type','application/json');
  const data=pathname==='/api/auth/session'?session:pathname==='/api/layout'?example('layout.full'):pathname==='/api/action_policy'?example('action-policy')
   :pathname==='/api/live_streams'?{...example('live-streams'),program_url:'/program?ticket=fixture',can_manage_stream:false,can_preview_live:false,streams:streams(),broadcast:programState().broadcast}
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
let pump;
try{
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  // The programme page takes its native-HLS path; the fixture camera is a plain file.
  const canPlay=HTMLMediaElement.prototype.canPlayType;HTMLMediaElement.prototype.canPlayType=function(type){return type==='application/vnd.apple.mpegurl'?'maybe':canPlay.call(this,type);};
  if(location.pathname!=='/program')localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 const sockets=new Set();let pressure=400,avBay='fresh';
 const link=(id,label,state,summary,age_ms,stale_after_ms,lost_after_ms)=>({id,label,state,summary,age_ms,stale_after_ms,lost_after_ms,detail:null});
 const linkHealth=()=>[link('fill','Fill system','fresh','4/4 boards',200,3000,12000),
  avBay==='fresh'?link('av_bay','AV bay','fresh','3/3 boards · direct',300,3000,12000):link('av_bay','AV bay','lost','0/3 boards',20000,3000,12000),
  link('rrls','RRLS','fresh','standby (direct radio)',1500,7500,14999),link('rrls_relay','RRLS relay','idle','standby',null,null,null)];
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{sockets.add(s);s.onClose(()=>sockets.delete(s));s.onMessage(()=>{});});
 pump=setInterval(()=>{pressure+=1;const now=Date.now();const data=[{timestamp_ms:now,data_type:'PRESSURE_TRANSDUCER_CALIBRATED',sender_id:'VB',values:[pressure]},{timestamp_ms:now,data_type:'VALVE_STATE',sender_id:'GB',values:[0,1,0,0,1,0,1]}];
  for(const s of sockets){s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:now}}));s.send(JSON.stringify({ty:'TelemetryBatch',data}));
   s.send(JSON.stringify({ty:'NetworkTopology',data:{generated_ms:now,simulated:false,nodes:[],links:[],health:[],link_health:linkHealth()}}));}},300);
 const page=await context.newPage();page.setDefaultTimeout(30000);const errors=[];page.on('pageerror',e=>errors.push(e.message));
 const overlay=page.getByTestId('mission-live-overview');
 const programFrame=async()=>(await page.locator('#gs26-program-frame').elementHandle()).contentFrame();
 async function openMission(){
  await page.goto(origin+'/dashboard');
  // The dashboard reopens on the last tab: Mission Live after the first visit.
  const nav=page.locator('nav[aria-label="Mission navigation"]'),link=nav.locator('a[aria-label="Mission Live"]').first(),frame=page.locator('#gs26-program-frame');
  await link.or(frame).first().waitFor({state:'attached'});
  if(!(await frame.count())){
   if(!(await link.isVisible()))await nav.getByRole('button',{name:/^More/}).first().click();
   await link.click();
  }
  await page.locator('#gs26-program-frame').waitFor();
 }
 const geometry=()=>page.evaluate(()=>{const o=document.querySelector('[data-testid=mission-live-overview]').getBoundingClientRect(),f=document.querySelector('#gs26-program-frame'),r=f.getBoundingClientRect(),d=f.contentDocument;
  const v=d.querySelector('#viewport').getBoundingClientRect(),b=d.querySelector('#program-bar').getBoundingClientRect(),svg=document.querySelector('[data-testid=mission-live-overview] svg.gs26-pid').getBoundingClientRect();
  // The diagram may be taller than the area (it keeps a readable scale and
  // scrolls; on a phone it follows the summary): what shows is clipped to the area.
  const page=document.querySelector('[data-testid=mission-live-overview] .gs26-pid-page').getBoundingClientRect();
  return {overlay:[o.left,o.top,o.width,o.height],frame:[r.left,r.top,r.width,r.height],viewport:v.height,barTop:r.top+b.top,svg:[svg.left,Math.min(svg.top,page.bottom),svg.right,Math.min(svg.bottom,page.bottom)],svgH:svg.height,scroll:document.documentElement.scrollWidth<=innerWidth};});
 async function checkFits(label){
  await page.waitForFunction(()=>{const o=document.querySelector('[data-testid=mission-live-overview]'),d=document.querySelector('#gs26-program-frame')?.contentDocument;return o&&d&&Math.abs(o.getBoundingClientRect().height-d.querySelector('#viewport').getBoundingClientRect().height)<=1;});
  const g=await geometry();
  assert(Math.abs(g.overlay[0]-g.frame[0])<=1&&Math.abs(g.overlay[1]-g.frame[1])<=1&&Math.abs(g.overlay[2]-g.frame[2])<=1,label+': overview starts where the programme does '+JSON.stringify(g));
  assert(g.overlay[1]+g.overlay[3]<=g.barTop+1,label+': the programme bar stays visible below '+JSON.stringify(g));
  assert(g.svg[0]>=g.overlay[0]-1&&g.svg[1]>=g.overlay[1]-1&&g.svg[2]<=g.overlay[0]+g.overlay[2]+1&&g.svg[3]<=g.overlay[1]+g.overlay[3]+1&&g.svgH>80,label+': the diagram fits its area '+JSON.stringify(g));
  assert(g.scroll,label+': no horizontal overflow');
 }

 // 1. No camera, the station serves a diagram: System overview over the video area.
 await openMission();
 await overlay.locator('#gs26-pid-panel').waitFor();
 assert.equal(await overlay.locator('#gs26-pid-panel strong').first().innerText(),'Flight (station copy)','the station mode view from the station');
 assert.equal(await overlay.locator('[role=toolbar]').count(),0,'no view picker in Mission Live');
 let frame=await programFrame();
 await frame.waitForFunction(()=>getComputedStyle(document.querySelector('#graphic-stage')).display==='none','covered: no fallback artwork drawn');
 assert(await frame.locator('#program-bar').isVisible(),'programme bar kept');
 assert.match(await frame.locator('#banner').innerText(),/T CLOCK|T clock/i);
 assert.equal(await frame.locator('.gs26-valve-lane:visible').count(),0,'no valve panel drawn behind the overview');
 await checkFits('desktop');
 const reading=id=>overlay.locator(`[data-reading="${id}"] .pid-reading-value`);
 const waitText=(id,text)=>page.waitForFunction(([id,text])=>document.querySelector(`[data-testid=mission-live-overview] [data-reading="${id}"] .pid-reading-value`)?.textContent===text,[id,text]);
 await waitText('fill_link','Fresh · 4/4 boards');
 assert.equal(await reading('av_bay_link').textContent(),'Fresh · 3/3 boards · direct');
 assert.equal(await reading('rrls_link').textContent(),'Fresh · standby (direct radio)');
 assert.equal(await reading('rrls_relay').textContent(),'standby');
 assert.match(await overlay.locator('[data-edge="gs_fill"] polyline').first().getAttribute('class'),/link-up/,'the umbilical link is up');
 assert.match(await overlay.locator('[data-edge="rf_rrls"] polyline').first().getAttribute('class'),/link-unknown/,'an idle relay is neither up nor down');
 assert.equal(await overlay.locator('[data-node="mag"]').count(),0,'no magnetometer: the FC has none');
 if(shots)await page.screenshot({path:path.join(shots,'mission-live-desktop-links.png')});
 avBay='lost';
 await waitText('av_bay_link','Lost · 0/3 boards · 20 s ago');
 assert.match(await overlay.locator('[data-reading="av_bay_link"]').getAttribute('class'),/\blost\b/);
 avBay='fresh';
 await waitText('av_bay_link','Fresh · 3/3 boards · direct');
 const tank=overlay.locator('[data-reading="tank_pt"]');
 await page.waitForFunction(()=>/\d/.test(document.querySelector('[data-testid=mission-live-overview] [data-reading="tank_pt"]')?.textContent||''));
 await overlay.evaluate(el=>{el.querySelector('svg.gs26-pid').__kept=1;el.querySelector('[data-reading="tank_pt"]').__kept=1;});
 const edits=await overlay.evaluate(el=>new Promise(done=>{const n={childList:0,characterData:0,attributes:0};const o=new MutationObserver(list=>{for(const m of list)n[m.type]++;});
  o.observe(el,{subtree:true,childList:true,characterData:true,attributes:true});setTimeout(()=>{o.disconnect();done(n);},2000);}));
 assert(edits.characterData>0,'values update as text edits '+JSON.stringify(edits));
 assert(edits.childList<=edits.characterData,'no rebuilt subtrees '+JSON.stringify(edits));
 assert(await overlay.evaluate(el=>el.querySelector('svg.gs26-pid').__kept===1&&el.querySelector('[data-reading="tank_pt"]').__kept===1),'the same SVG elements, not re-created');
 // Hidden page: the overview does nothing.
 const hide=hidden=>page.evaluate(hidden=>{if(hidden)Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});else delete document.visibilityState;document.dispatchEvent(new Event('visibilitychange'));},hidden);
 await hide(true);
 await overlay.locator('svg.gs26-pid[data-paused=true]').waitFor({state:'attached',timeout:5000});
 const quiet=await overlay.evaluate(el=>new Promise(done=>{let n=0;const o=new MutationObserver(list=>{n+=list.length;});o.observe(el,{subtree:true,childList:true,characterData:true,attributes:true});setTimeout(()=>{o.disconnect();done(n);},2500);}));
 assert.equal(quiet,0,'nothing in the overview changes while the page is hidden');
 const held=await tank.textContent();await hide(false);
 await page.waitForFunction(t=>document.querySelector('[data-testid=mission-live-overview] [data-reading="tank_pt"]')?.textContent!==t,held);
 if(shots)await page.screenshot({path:path.join(shots,'mission-live-desktop-overview.png')});
 await page.setViewportSize({width:390,height:844});
 await checkFits('phone');
 if(shots)await page.screenshot({path:path.join(shots,'mission-live-phone-overview.png')});
 await page.setViewportSize({width:1280,height:900});

 // 2. A camera plays: the programme's video takes the area back; it ends: the overview returns.
 camera=true;
 await overlay.waitFor({state:'detached'});
 await frame.waitForFunction(()=>{const v=document.querySelector('video[data-stream-id=pad]');return v&&v.readyState>=2&&v.style.opacity==='1';});
 assert.equal(await page.locator('#gs26-program-frame').isVisible(),true);
 if(shots){await page.screenshot({path:path.join(shots,'mission-live-desktop-camera.png')});await page.setViewportSize({width:390,height:844});await page.waitForTimeout(500);await page.screenshot({path:path.join(shots,'mission-live-phone-camera.png')});await page.setViewportSize({width:1280,height:900});}
 camera=false;
 await overlay.locator('#gs26-pid-panel').waitFor();
 await checkFits('after the camera');

 // 3. A station without a diagram: the programme's artwork and valve panel.
 diagrams=false;
 await openMission();
 frame=await programFrame();
 await frame.waitForFunction(()=>getComputedStyle(document.querySelector('#graphic-stage')).display==='flex'&&document.querySelectorAll('.gs26-valve-lane').length>0);
 await page.waitForTimeout(2500);
 assert.equal(await overlay.count(),0,'no overview without a station diagram');
 if(shots)await page.screenshot({path:path.join(shots,'mission-live-desktop-no-diagram.png')});
 assert.deepEqual(errors,[]);
 await context.close();
 console.log('PASS Mission Live: System overview over the programme video area with no camera (fits desktop and phone, updates in place, idle while hidden), camera takes it back, no-diagram station keeps the valve panel');
}finally{clearInterval(pump);await browser.close();await new Promise(r=>server.close(r));}

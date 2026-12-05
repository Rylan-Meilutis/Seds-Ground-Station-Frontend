// Leaving Mission Live or the Stream Manager stops all of their work. The
// real web bundle and the real programme page (camera <video>, programme
// audio, the Stream Manager's Preview/Program monitors and live thumbnails)
// against a synthetic station at 430x932, loopback only, no commands.
//
// Every frame is instrumented before it loads: requestAnimationFrame,
// requestVideoFrameCallback, setTimeout/setInterval callbacks, observers,
// fetch/XHR, WebSocket/EventSource, HTMLMediaElement.play and AudioContext.
// After Back, a 5 s window must show no activity from a programme frame (even
// a removed one), no polling of the broadcast/studio/programme endpoints, no
// media still playing, every audio context closed, no listener the visit
// added left on window/document, and no more timers or animation frames than
// the same page before the visit. The main thread stays responsive. A WebKit
// WebView pegged by leftover programme work was the cause of the iPhone
// audit's minutes-long page loads after Mission Live; zero leftover activity
// is the cause in any engine (docs/media-and-dashboard.md).
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/stream-surface-teardown-browser.mjs
//   STREAM_TEARDOWN_BROWSER=webkit runs it in Playwright's WebKit instead (WEBKIT_BINARY: its executable).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
const pw=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const webkit=process.env.STREAM_TEARDOWN_BROWSER==='webkit';
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['admin'],permissions:{view_data:true,send_commands:true}};
const station=JSON.parse(fs.readFileSync('src/telemetry_dashboard/live_diagrams/topologies/flight.json','utf8'));
const programUrl='/program?ticket=fixture';
// A live HLS camera played through hls.js (Media Source Extensions), as on an
// iPhone: a sliding playlist over a looped 40 s H.264 fMP4 clip (20 segments of
// 2 s, concatenated in segments.m4s, split at each 'styp'), with program date times.
const camera={id:'pad',label:'Pad camera',url:'/hls/pad.m3u8',online:true,running:true};
const hlsDir='tests/fixtures/stream-teardown-hls',segmentFile=fs.readFileSync(hlsDir+'/segments.m4s'),segments=[];
for(let at=0,start=0;at<segmentFile.length;){const size=segmentFile.readUInt32BE(at),type=segmentFile.toString('latin1',at+4,at+8);
 if(type==='styp'&&at>start){segments.push(segmentFile.subarray(start,at));start=at;}at+=size;if(at>=segmentFile.length)segments.push(segmentFile.subarray(start));}
function playlist(){
 const n=Math.floor(Date.now()/2000),first=n-5,lines=['#EXTM3U','#EXT-X-VERSION:7','#EXT-X-TARGETDURATION:2','#EXT-X-MEDIA-SEQUENCE:'+first,
  '#EXT-X-DISCONTINUITY-SEQUENCE:'+Math.floor(first/segments.length),'#EXT-X-MAP:URI="/hls/init.mp4"'];
 for(let k=first;k<n;k++){if(k>first&&k%segments.length===0)lines.push('#EXT-X-DISCONTINUITY');lines.push('#EXT-X-PROGRAM-DATE-TIME:'+new Date(k*2000).toISOString(),'#EXTINF:2.000,','/hls/seg.m4s?k='+k);}
 return lines.join('\n')+'\n';
}
const broadcast={...example('live-streams').broadcast,label:'Teardown fixture',layout:'hero',featured_stream_id:'pad',hidden_stream_ids:[],delay_seconds:1,
 replay:null,recorded_replay:null,comms_audio_enabled:true,commentary_audio_enabled:false};
// Mission Live (the one frame that asks for `trajectory_after`) sees a flight climbing, so its
// trajectory view (WebGL, tiles, its redraws) runs beside the camera and must stop with the rest.
const flightStart=Date.now(),png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=','base64');
function trajectoryReply(after){
 const n=Math.min(400,Math.floor((Date.now()-flightStart)/250)),[cycle,seq]=String(after).split('.').map(Number),from=cycle===1?seq:0,points=[];
 for(let i=from;i<n;i++){const s=i*0.25;points.push({t_ms:flightStart+i*250,lat:43+s*1e-5,lon:-78.8+s*2e-5,alt_m:180+Math.max(0,200*s-4.9*s*s),track:'stage-1'});}
 return {schema:'gs26.program_trajectory',version:1,cycle:1,reset:cycle!==1,cursor:'1.'+n,pad:{lat:43,lon:-78.8,alt_m:180},points,events:[],predicted:null,
  config:{liftoff_altitude_m:30,stages:[{id:'stage-1',label:'Single stage',separates:false,tracked:false}],events:[]}};
}
const programState=url=>({server_now_ms:Date.now(),broadcast,streams:[{id:camera.id,label:camera.label,url:camera.url}],
 trajectory:url.searchParams.has('trajectory_after')?trajectoryReply(url.searchParams.get('trajectory_after')):null,
 telemetry:{phase:'InFlight',test_fire_mode:false,profile:'ground',stats:[{label:'Tank pressure',value:412,unit:'psi',precision:0}],cycle_seconds:5,stats_per_page:3,t_clock:'T− 10:00'},
 diagram_topology:null,studio:null,vehicle_geometry_hash:null});
// The station's studio view, with a live camera source whose thumbnail is a programme frame.
const studio=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/studio/view.json','utf8'));
studio.program_url=programUrl;
studio.sources.unshift({id:'camera:pad',kind:'camera',view:'camera',label:'Pad camera',state:'live',transparent:false,stream_id:'pad',preview_url:programUrl+'&source=camera%3Apad'});
let audioCursor=0;
const pageFiles={'/program':'station_ui/pages/program.html','/assets/program-art.js':'station_ui/scripts/program-art.js','/assets/stream-sequence-visuals.js':'station_ui/scripts/stream-sequence-visuals.js',
 '/assets/program-diagram.js':'station_ui/scripts/program-diagram.js','/assets/program-studio.js':'station_ui/scripts/program-studio.js','/assets/stay-awake.js':'station_ui/scripts/stay-awake.js',
 '/assets/program-audio.js':'station_ui/scripts/program-audio.js','/assets/hls.min.js':'station_ui/vendor/hls.min.js'};
for(const name of ['three.module.js','three.core.js','terrain.js','replay-scene.js','trajectory-view.js','trajectory-path.js'])pageFiles['/assets/three/'+name]='station_ui/rendering/three/'+name;

const server=http.createServer((req,res)=>{
 const url=new URL(req.url,'http://localhost'),pathname=url.pathname,json=data=>{res.setHeader('Content-Type','application/json');res.end(JSON.stringify(data));};
 if(req.method!=='GET'){res.statusCode=405;res.end();return;}
 if(pageFiles[pathname]){const file=pageFiles[pathname];res.setHeader('Content-Type',file.endsWith('.html')?'text/html':'text/javascript');res.end(fs.readFileSync(file));return;}
 if(pathname==='/hls/pad.m3u8'){res.setHeader('Content-Type','application/vnd.apple.mpegurl');res.setHeader('Cache-Control','no-store');res.end(playlist());return;}
 if(pathname==='/hls/init.mp4'||pathname==='/hls/seg.m4s'){res.setHeader('Content-Type','video/mp4');
  res.end(pathname==='/hls/init.mp4'?fs.readFileSync(hlsDir+'/init.mp4'):segments[((Number(url.searchParams.get('k'))%segments.length)+segments.length)%segments.length]);return;}
 if(pathname.startsWith('/assets/program-')){res.setHeader('Content-Type','text/javascript');res.end('');return;}
 if(pathname.startsWith('/tiles/')){res.setHeader('Content-Type','image/png');res.end(png);return;}
 if(pathname==='/api/media-assets/program/state')return json(programState(url));
 if(pathname==='/api/media-assets/program/audio'){audioCursor++;return json({enabled:true,generation:1,cursor:audioCursor,frames:[]});}
 if(pathname==='/api/diagrams')return json({diagrams:[station],errors:[]});
 if(pathname==='/api/studio')return json(studio);
 if(pathname==='/api/live_streams')return json({...example('live-streams'),program_url:programUrl,can_manage_stream:true,can_preview_live:false,streams:[camera],broadcast});
 if(pathname.startsWith('/api/')){
  return json(pathname==='/api/auth/session'?session:pathname==='/api/layout'?example('layout.full'):pathname==='/api/action_policy'?example('action-policy')
   :pathname==='/api/vehicle'||pathname==='/api/dashboard_status'?{}:[]);
 }
 const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1),file=path.resolve(root,relative);
 if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
 const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
 res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const browser=webkit?await pw.webkit.launch(process.env.WEBKIT_BINARY?{executablePath:process.env.WEBKIT_BINARY}:{}):await pw.chromium.launch({headless:true,args:['--autoplay-policy=no-user-gesture-required','--use-angle=swiftshader','--enable-unsafe-swiftshader'],...(process.env.CHROME_BINARY?{executablePath:process.env.CHROME_BINARY}:{})});

// Runs in every frame before its scripts. Activity goes to the top window's
// log through a reference taken now, so a removed frame's work still counts.
function instrument({session,origin}){
 if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
 const isTop=window===window.top;
 // Playwright's WebKit can run an init script twice in one document.
 if(window.__gsInstrumented)return;window.__gsInstrumented=true;
 if(isTop){
  if(location.pathname!=='/program')localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
  window.__gsAct={phase:'base',events:[],media:new Set(),audio:[],listeners:new Map()};
 }
 const act=window.top.__gsAct;if(!act)return;
 // A frame's init script can run while it still shows about:blank: name it when it logs.
 let frame=isTop?'top':'';
 const doc=Math.random().toString(36).slice(2,8);
 const frameName=()=>{if(!isTop)try{if(location.pathname!=='blank')frame=location.pathname+'#'+doc;}catch{}return frame||'about:blank';};
 const record=(kind,detail='')=>{if(act.events.length<500000)act.events.push({t:Date.now(),kind,frame:frameName(),phase:act.phase,detail});};
 if(!isTop){addEventListener('pagehide',()=>record('pagehide'));addEventListener('message',e=>{if(e.source===window.parent&&e.data?.type==='gs26-program-stop')record('stop-message');});addEventListener('error',e=>record('error',String(e.message)));
  addEventListener('load',()=>addEventListener('pagehide',()=>record('after-pagehide',JSON.stringify([...document.querySelectorAll('video')].map(v=>v.getAttribute('src'))))));}
 const wrap=(kind,fn)=>typeof fn!=='function'?fn:function(...args){record(kind);return fn.apply(this,args);};
 for(const name of ['setTimeout','setInterval']){const real=window[name];window[name]=function(fn,...rest){return real.call(this,wrap(name==='setTimeout'?'timeout':'interval',fn),...rest);};}
 const raf=window.requestAnimationFrame;window.requestAnimationFrame=function(fn){return raf.call(this,wrap('raf',fn));};
 const vfc=HTMLVideoElement.prototype.requestVideoFrameCallback;if(vfc)HTMLVideoElement.prototype.requestVideoFrameCallback=function(fn){return vfc.call(this,wrap('vfc',fn));};
 for(const name of ['ResizeObserver','MutationObserver','IntersectionObserver']){const Real=window[name];if(!Real)continue;window[name]=class extends Real{constructor(fn,...rest){super(wrap('observer',fn),...rest);}};}
 const realFetch=window.fetch;window.fetch=function(input,...rest){record('fetch',String(input?.url||input));return realFetch.call(this,input,...rest);};
 const open=XMLHttpRequest.prototype.open;XMLHttpRequest.prototype.open=function(method,url,...rest){record('fetch',String(url));return open.call(this,method,url,...rest);};
 const RealSocket=window.WebSocket;window.WebSocket=class extends RealSocket{constructor(...a){super(...a);record('socket',String(a[0]));}send(data){record('socket-send');return super.send(data);}};
 if(window.EventSource){const Real=window.EventSource;window.EventSource=class extends Real{constructor(...a){super(...a);record('socket',String(a[0]));}};}
 const play=HTMLMediaElement.prototype.play;HTMLMediaElement.prototype.play=function(){record('play');act.media.add(this);return play.call(this);};
 for(const name of ['AudioContext','webkitAudioContext']){const Real=window[name];if(!Real)continue;window[name]=class extends Real{constructor(...a){super(...a);record('audio-context');act.audio.push(this);}};}
 // Listeners on the top window/document: which phase added them, until removed.
 if(isTop)for(const target of [window,document]){
  const add=target.addEventListener,remove=target.removeEventListener,key=(type,fn,options)=>[target===window?'window':'document',type,!!(typeof options==='boolean'?options:options?.capture)];
  target.addEventListener=function(type,fn,options){if(fn){const k=JSON.stringify(key(type,fn,options));let byFn=act.listeners.get(k);if(!byFn)act.listeners.set(k,byFn=new Map());if(!byFn.has(fn))byFn.set(fn,act.phase);}return add.call(this,type,fn,options);};
  target.removeEventListener=function(type,fn,options){act.listeners.get(JSON.stringify(key(type,fn,options)))?.delete(fn);return remove.call(this,type,fn,options);};
 }
}

let pump;
try{
 const context=await browser.newContext({viewport:{width:430,height:932},isMobile:!webkit,hasTouch:true});
 await context.addInitScript(instrument,{session,origin});
 const sockets=new Set();
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{sockets.add(s);s.onClose(()=>sockets.delete(s));s.onMessage(()=>{});});
 let pressure=400;
 pump=setInterval(()=>{pressure+=1;const now=Date.now();for(const s of sockets){s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:now}}));
  s.send(JSON.stringify({ty:'TelemetryBatch',data:[{timestamp_ms:now,data_type:'PRESSURE_TRANSDUCER_CALIBRATED',sender_id:'VB',values:[pressure]}]}));}},300);
 const page=await context.newPage();page.setDefaultTimeout(30000);const errors=[];page.on('pageerror',e=>errors.push(e.message));
 const phase=name=>page.evaluate(name=>{window.__gsAct.phase=name;},name);
 const mark=()=>page.evaluate(()=>window.__gsAct.events.length);
 // Activity logged since `from`: counts by kind, split into programme frames and the top page.
 const activity=from=>page.evaluate(from=>{
  const act=window.__gsAct,events=act.events.slice(from),out={top:{},program:{},fetches:[],programFrames:[]};
  for(const e of events){const side=e.frame==='top'?out.top:out.program;side[e.kind]=(side[e.kind]||0)+1;
   if(e.kind==='fetch')out.fetches.push(new URL(e.detail,location.href).pathname);if(e.frame!=='top')out.programFrames.push(e.frame);}
  out.fetches=[...new Set(out.fetches)].sort();out.programFrames=[...new Set(out.programFrames)];
  out.playing=[...act.media].filter(m=>!m.paused).length;out.mediaWithSource=[...act.media].filter(m=>m.getAttribute('src')||m.srcObject).map(m=>({src:m.currentSrc||m.getAttribute('src'),connected:m.isConnected,paused:m.paused,network:m.networkState}));
  out.audioOpen=act.audio.filter(c=>c.state!=='closed').map(c=>c.state);
  out.listeners=[];for(const [k,byFn] of act.listeners)for(const [,p] of byFn)if(p!=='base'&&!p.startsWith('after'))out.listeners.push(k+' '+p);
  // Every programme document that ran tore itself down (its pagehide), not only lost its frame.
  const ran=new Set(),hid=new Set();for(const e of act.events)if(e.frame.startsWith('/program')){ran.add(e.frame);if(e.kind==='pagehide')hid.add(e.frame);}
  out.notTornDown=[...ran].filter(f=>!hid.has(f));
  // A programme still shown when Back was pressed was told to stop while attached, before its pagehide.
  const stopAt={},hideAt={};act.events.forEach((e,i)=>{if(e.kind==='stop-message')stopAt[e.frame]??=i;if(e.kind==='pagehide'&&e.phase.startsWith('after'))hideAt[e.frame]??=i;});
  const leftOnBack=Object.keys(hideAt).filter(f=>f.startsWith('/program'));out.closedOnBack=leftOnBack.length;
  out.notStoppedFirst=leftOnBack.filter(f=>!(stopAt[f]<hideAt[f]));
  out.frameErrors=act.events.filter(e=>e.kind==='error').map(e=>e.frame+': '+e.detail);
  out.afterHide=act.events.filter(e=>e.kind==='after-pagehide').map(e=>e.frame+': '+e.detail);
  out.docs={};const t0=events[0]?.t||0;for(const e of events)if(e.frame!=='top'){const d=out.docs[e.frame]||=[e.t-t0,0,0,''];d[1]=e.t-t0;d[2]++;if(e.kind==='pagehide')d[3]='hidden@'+(e.t-t0);}
  out.frames=[...document.querySelectorAll('iframe')].map(f=>new URL(f.src||'about:blank',location.href).pathname);
  return out;},from);
 const responsive=async label=>{const times=[];for(let i=0;i<20;i++){const start=performance.now();await page.evaluate(()=>1);times.push(performance.now()-start);await page.waitForTimeout(50);}
  times.sort((a,b)=>a-b);assert(times[17]<50&&times[19]<250,label+': the main thread answers within 50 ms '+JSON.stringify(times.map(t=>Math.round(t))));};
 const total=side=>Object.entries(side).filter(([k])=>!['fetch','socket','socket-send','play','audio-context'].includes(k)).reduce((n,[,v])=>n+v,0);

 // Baseline: the page Back returns to, before any visit.
 await page.goto(origin+'/dashboard');
 const toggle=page.locator('.gs26-mobile-sidebar-toggle'),rail=page.locator('#gs26-sidebar-navigation');
 await toggle.waitFor();
 // Playwright's own hit-target listeners arrive with its first click: before the baseline.
 await toggle.click();await rail.waitFor();await toggle.dispatchEvent('click');await rail.waitFor({state:'hidden'});await page.waitForTimeout(3000);
 let from=await mark();await page.waitForTimeout(5000);const baseline=await activity(from);
 assert.equal(baseline.programFrames.length,0,'no programme before the visit');
 const openPage=async name=>{await toggle.click();await rail.waitFor();const link=rail.locator('a').filter({hasText:new RegExp('^\\s*'+name+'\\s*$')}).first();await link.scrollIntoViewIfNeeded();await link.click();};
 const leave=async(name,started,minimumFrames)=>{
  await phase('after-'+name);await page.getByTestId('stream-surface-leave').click();
  await toggle.waitFor();await page.waitForTimeout(1500);
  const from=await mark();await page.waitForTimeout(5000);const after=await activity(from);
  const report=JSON.stringify({baseline,started,after});
  assert.deepEqual(after.frames.filter(p=>p==='/program'),[],name+': no programme frame left '+report);
  assert.deepEqual(after.programFrames,[],name+': no programme frame still runs (timers, frames, fetches) '+report);
  assert.deepEqual(after.fetches.filter(p=>/live_streams|studio|dashboard_status|media-assets|diagrams/.test(p)),[],name+': nothing polls the broadcast '+report);
  assert.deepEqual(after.notTornDown,[],name+': every programme document ran its teardown '+report);
  assert(after.closedOnBack>=minimumFrames,name+': its programme frames closed on Back '+report);
  assert.deepEqual(after.notStoppedFirst,[],name+': Back stopped each programme while it was attached '+report);
  assert.equal(after.playing,0,name+': no media plays '+report);
  assert.deepEqual(after.mediaWithSource,[],name+': no media element keeps its source (decoder released) '+report);
  assert.deepEqual(after.audioOpen,[],name+': every audio context is closed '+report);
  assert.deepEqual(after.listeners,[],name+': no window/document listener left by the visit '+report);
  for(const kind of ['raf','observer','vfc'])assert((after.top[kind]||0)<=(baseline.top[kind]||0)+5,name+': no more '+kind+' than before the visit '+report);
  assert(total(after.top)<=total(baseline.top)*1.3+15,name+': no more timers than before the visit '+report);
  assert((after.top.fetch||0)<=(baseline.top.fetch||0)+3,name+': no extra requests '+report);
  assert.equal(after.top.socket||0,0,name+': no new socket '+report);
  await responsive(name+' left');
  return after;
 };

 // The camera decodes and plays (H.264; an engine without the codec still runs hls.js).
 const cameraPlays=async frame=>{
  const playing=await frame.waitForFunction(()=>{const v=document.querySelector('video[data-stream-id=pad]');return v&&v.readyState>=2&&!v.paused;},null,{timeout:webkit?10000:20000}).then(()=>true,()=>false);
  if(!webkit)assert(playing,'the camera plays in Chromium '+JSON.stringify(await frame.evaluate(()=>{const v=document.querySelector('video[data-stream-id=pad]');
   return {status:document.querySelector('#status')?.textContent,video:v&&{ready:v.readyState,paused:v.paused,time:v.currentTime,error:v.error?.message,buffered:v.buffered.length?[v.buffered.start(0),v.buffered.end(v.buffered.length-1)]:null,opacity:v.style.opacity}};})));
  await page.waitForTimeout(1500);return playing;
 };

 // Mission Live: the programme plays the camera and opens its audio.
 await phase('mission');from=await mark();
 await openPage('Mission Live');
 const programFrame=async selector=>(await page.locator(selector).elementHandle()).contentFrame();
 let frame=await programFrame('#gs26-program-frame');
 const decoded=await cameraPlays(frame);
 // In flight: the trajectory view runs beside the camera (stacked on this phone) and redraws as the path grows.
 await frame.locator('#trajectory-scene canvas').waitFor();
 assert.equal(await frame.evaluate(()=>window.gsProgramTrajectory.mode()),'stack','the trajectory beside the camera');
 await frame.waitForFunction(()=>window.gsProgramTrajectory.stats()?.renders>2);
 const mission=await activity(from);
 assert(mission.program.interval>0&&mission.program.play>0&&mission.fetches.includes('/hls/seg.m4s'),'the programme ran and hls.js loaded the camera: '+JSON.stringify(mission));
 assert(mission.program.raf>0,'the trajectory view drew (its animation frames): '+JSON.stringify(mission));
 assert(mission.program['audio-context']>0,'the programme opened its audio '+JSON.stringify(mission));
 const missionAfter=await leave('mission',mission,1);

 // Stream Manager: Preview and Program monitors and a live camera thumbnail.
 await phase('manager');from=await mark();
 await openPage('Stream Manager');
 const manager=page.getByRole('region',{name:'Stream manager'});await manager.waitFor();
 await manager.getByRole('group',{name:'Scenes'}).getByRole('button',{name:/^Scene 1:/}).click();
 await manager.locator('iframe[title="Preview monitor"]').waitFor();
 const thumbs=manager.getByLabel('Live camera thumbnails');await thumbs.scrollIntoViewIfNeeded();await thumbs.check();
 await manager.locator('iframe[title$="live thumbnail"]').first().waitFor();
 frame=await programFrame('iframe[title="Program monitor — what viewers see"]');
 await cameraPlays(frame);
 const managed=await activity(from);
 assert(managed.programFrames.length>=3,'monitors and a thumbnail ran: '+JSON.stringify(managed));
 assert(managed.fetches.includes('/api/studio'),'the manager polled the studio '+JSON.stringify(managed));
 // Hidden (the app in the background): the muted monitors and thumbnail stop, and start again when shown.
 const setHidden=hidden=>Promise.all(page.frames().filter(f=>f.url().includes('/program?')).map(f=>f.evaluate(hidden=>{
  if(hidden)Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});else delete document.visibilityState;document.dispatchEvent(new Event('visibilitychange'));},hidden)));
 await setHidden(true);await page.waitForTimeout(1000);from=await mark();await page.waitForTimeout(2500);
 const hidden=await activity(from);
 assert.deepEqual(hidden.programFrames,[],'muted monitors do nothing while hidden '+JSON.stringify(hidden));
 assert.equal(hidden.playing,0,'no monitor plays while hidden '+JSON.stringify(hidden));
 await setHidden(false);from=await mark();
 if(decoded)await cameraPlays(frame);else await page.waitForTimeout(1500);
 const shown=await activity(from);
 assert(shown.fetches.includes('/api/media-assets/program/state')&&shown.fetches.includes('/hls/pad.m3u8'),'the monitors start again when shown '+JSON.stringify(shown));
 const managerAfter=await leave('manager',managed,3);
 assert.deepEqual(errors,[]);
 await context.close();
 console.log(`PASS ${webkit?'WebKit':'Chromium'} 430x932 (camera ${decoded?'decoded':'loaded, not decodable here'}): after Mission Live and the Stream Manager nothing of theirs runs (programme frames, polling, media, audio, listeners), muted monitors idle while hidden; timers ${total(baseline.top)} before vs ${total(missionAfter.top)}/${total(managerAfter.top)} after, main thread answers within 50 ms`);
}finally{clearInterval(pump);await browser.close();await new Promise(r=>server.close(r));}

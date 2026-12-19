// Leaving the Map (2D or 3D) or Replay stops all of their work. The real
// web bundle, the real 3D modules (station_ui/rendering/three) and the real 2D
// map runtime (MapLibre + static/ground_map/) against a synthetic station at
// 430x932: synthetic imagery tiles, heightmaps and buildings, the nominal 10k
// flight, loopback only, no commands.
//
// Every frame is instrumented before it loads: requestAnimationFrame, timers
// (with the stack that scheduled them), observers, fetch/XHR, sockets, every
// WebGL call, Worker messages, image decodes and canvas read-backs. The Map
// opens in 3D (terrain, imagery, buildings, the flight track); Replay
// plays a saved recording on its own terrain pane. After
// each, navigating to Actions, a 5 s window must show no animation frames or
// timers from map/3D code, no WebGL call, no tile/terrain/buildings request, no
// worker message, no window/document listener left by the visit, and page
// evaluate round trips under 50 ms. A hidden page (the app in the background)
// on the Map does no work either and draws again when shown, and going back to
// the Map builds the 3D view again from the app's caches. A WebKit WebView
// pegged by leftover 3D work was the iPhone audit's hours-long backlog after
// Replay step (docs/hidden-page.md, "Leaving the map").
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/map-teardown-browser.mjs
//   MAP_TEARDOWN_BROWSER=webkit runs it in Playwright's WebKit instead (WEBKIT_BINARY: its executable).
import {archiveReply,first} from './fixtures/replay-workspace/archive.mjs';
import strict from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {startMapStation,session,trajectory} from './lib/map-station.mjs';
const pw=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const webkit=process.env.MAP_TEARDOWN_BROWSER==='webkit';
// MAP_TEARDOWN_REPORT=1 prints every failed check and goes on (a before/after measurement).
const failed=[],soft=process.env.MAP_TEARDOWN_REPORT==='1';
const softly=fn=>(...a)=>{try{fn(...a);}catch(e){if(!soft)throw e;failed.push(e.message.split('\n')[0]);console.log('FAIL',e.message.slice(0,4000));}};
const assert=Object.assign(softly(strict),{equal:softly(strict.equal),deepEqual:softly(strict.deepEqual)});
const station=await startMapStation(root),{counts,origin}=station;
const browser=webkit?await pw.webkit.launch(process.env.WEBKIT_BINARY?{executablePath:process.env.WEBKIT_BINARY}:{})
 :await pw.chromium.launch({headless:true,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--ignore-gpu-blocklist','--enable-webgl'],...(process.env.CHROME_BINARY?{executablePath:process.env.CHROME_BINARY}:{})});

// Runs in every frame before its scripts. Activity goes to the top window's log.
function instrument({session,origin}){
 if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
 const isTop=window===window.top;
 // Playwright's WebKit can run an init script twice in one document.
 if(window.__gsInstrumented)return;window.__gsInstrumented=true;
 if(isTop){
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
  window.__gsAct={phase:'base',events:[],gl:0,glDraw:0,listeners:new Map()};
 }
 const act=window.top.__gsAct;if(!act)return;
 // Map and 3D code, by the stack that scheduled the work: the modules by file, the inline 2D
 // map runtime by its functions (it has no file of its own), MapLibre by its bundle.
 const MAP=/map-3d\.js|terrain\.js|buildings\.js|replay-scene\.js|vehicle-renderer\.js|three\.(module|core)\.js|maplibre|offline-replay|GSOfflineReplay|GS26RecordedTerrain|GS26RecordedRaster|r1Terrain|drawWire|paintGround|scenery|[Gg]roundMap|MapRuntime|TilePrefetch|tilePrefetch|mapTile|MapTile/;
 const source=()=>{const s=new Error().stack||'';return MAP.test(s.split('\n').slice(3).join('\n'))?'map':'other';};
 // After leaving, each event keeps the stack that caused it (for the report).
 const stackNow=()=>act.phase.startsWith('after')?(new Error().stack||'').split('\n').slice(2,10).join(' | ').slice(0,700):'';
 const record=(kind,detail='',from='',stack=stackNow())=>{if(act.events.length<400000)act.events.push({t:Date.now(),kind,phase:act.phase,detail,from,stack});};
 const wrap=(kind,fn,from)=>{if(typeof fn!=='function')return fn;const at=stackNow();return function(...args){record(kind,'',from,at);return fn.apply(this,args);};};
 for(const name of ['setTimeout','setInterval']){const real=window[name];window[name]=function(fn,...rest){return real.call(this,wrap(name==='setTimeout'?'timeout':'interval',fn,source()),...rest);};}
 const raf=window.requestAnimationFrame;window.requestAnimationFrame=function(fn){return raf.call(this,wrap('raf',fn,source()));};
 for(const name of ['ResizeObserver','MutationObserver','IntersectionObserver']){const Real=window[name];if(!Real)continue;window[name]=class extends Real{constructor(fn,...rest){super(wrap('observer',fn,source()),...rest);}};}
 const realFetch=window.fetch;window.fetch=function(input,...rest){record('fetch',String(input?.url||input));return realFetch.call(this,input,...rest);};
 const open=XMLHttpRequest.prototype.open;XMLHttpRequest.prototype.open=function(method,url,...rest){record('fetch',String(url));return open.call(this,method,url,...rest);};
 // Images the 2D map loads through <img> (raster fallback) count as requests too.
 const srcSet=Object.getOwnPropertyDescriptor(HTMLImageElement.prototype,'src');
 Object.defineProperty(HTMLImageElement.prototype,'src',{configurable:true,get(){return srcSet.get.call(this);},set(v){record('fetch',String(v));srcSet.set.call(this,v);}});
 if(window.createImageBitmap){const real=window.createImageBitmap;window.createImageBitmap=function(...a){record('decode');return real.apply(this,a);};}
 const getImageData=CanvasRenderingContext2D.prototype.getImageData;CanvasRenderingContext2D.prototype.getImageData=function(...a){record('readback');return getImageData.apply(this,a);};
 // A texture-sized canvas drawn into a small one is a read-back of the whole texture (a GPU stall
 // with software GL; terrain.js's old tone reading): counted apart.
 for(const C of [window.CanvasRenderingContext2D,window.OffscreenCanvasRenderingContext2D].filter(Boolean)){const real=C.prototype.drawImage;C.prototype.drawImage=function(src,...a){
  if(src&&(src instanceof HTMLCanvasElement||window.OffscreenCanvas&&src instanceof OffscreenCanvas)&&src.width*src.height>=512*512&&this.canvas.width<=64)record('bigread',src.width+'x'+src.height);return real.call(this,src,...a);};}
 if(isTop&&window.PerformanceObserver?.supportedEntryTypes?.includes('longtask'))new PerformanceObserver(list=>{for(const e of list.getEntries())act.longMs=(act.longMs||0)+e.duration;}).observe({type:'longtask',buffered:false});
 if(window.OffscreenCanvasRenderingContext2D){const real=OffscreenCanvasRenderingContext2D.prototype.getImageData;OffscreenCanvasRenderingContext2D.prototype.getImageData=function(...a){record('readback');return real.apply(this,a);};}
 // Every WebGL call, counted (not logged: there are thousands a frame).
 for(const proto of [window.WebGLRenderingContext?.prototype,window.WebGL2RenderingContext?.prototype].filter(Boolean))
  for(const name of Object.getOwnPropertyNames(proto)){const d=Object.getOwnPropertyDescriptor(proto,name);if(typeof d.value!=='function'||name==='constructor')continue;
   const real=d.value,draws=/^(draw|clear$|tex|copyTex|compressedTex|readPixels|bufferData|bufferSubData)/.test(name);proto[name]=function(...a){act.gl++;if(draws)act.glDraw++;if(act.glTrace>0){act.glTrace--;(act.glStacks||=[]).push(name+' '+(new Error().stack||'').split('\n').slice(2,8).join(' | '));}return real.apply(this,a);};}
 if(window.Worker){const Real=window.Worker;window.Worker=class extends Real{constructor(...a){super(...a);record('worker','new');this.addEventListener('message',()=>record('worker','message'));}postMessage(...a){record('worker','post');return super.postMessage(...a);}};}
 const RealSocket=window.WebSocket;window.WebSocket=class extends RealSocket{constructor(...a){super(...a);record('socket',String(a[0]));}};
 // Listeners on the top window/document: which phase added them, until removed.
 if(isTop)for(const target of [window,document]){
  const add=target.addEventListener,remove=target.removeEventListener,key=(type,options)=>[target===window?'window':'document',type,!!(typeof options==='boolean'?options:options?.capture)];
  target.addEventListener=function(type,fn,options){if(fn){const k=JSON.stringify(key(type,options));let byFn=act.listeners.get(k);if(!byFn)act.listeners.set(k,byFn=new Map());if(!byFn.has(fn))byFn.set(fn,{phase:act.phase,from:source()});
   options?.signal?.addEventListener?.('abort',()=>act.listeners.get(k)?.delete(fn));}return add.call(this,type,fn,options);};
  target.removeEventListener=function(type,fn,options){act.listeners.get(JSON.stringify(key(type,options)))?.delete(fn);return remove.call(this,type,fn,options);};
 }
}

let pump;
try{
 const context=await browser.newContext({viewport:{width:430,height:932},isMobile:!webkit,hasTouch:true});
 await context.addInitScript(instrument,{session,origin});
 const sockets=new Set();
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{sockets.add(s);s.onClose(()=>sockets.delete(s));s.onMessage(()=>{});});
 // The live feed: time and the rocket's GPS, as a station sends them.
 const pad=trajectory.points[0];let tick=0;
 pump=setInterval(()=>{tick++;const now=Date.now();for(const s of sockets){s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:now}}));
  s.send(JSON.stringify({ty:'TelemetryBatch',data:[{timestamp_ms:now,data_type:'GPS_DATA',sender_id:'FC',values:[pad.latitude+tick*1e-6,pad.longitude,pad.altitude_m]}]}));}},500);
 const page=await context.newPage();page.setDefaultTimeout(60000);const errors=[];page.on('pageerror',e=>errors.push(e.message));
 // Retain the synthetic map replies the fixture served during the live-map legs.
 const grounds=[],footprints=[],pending=[];
 page.on('response',response=>{
  const u=new URL(response.url());
  if(u.origin!==origin || !response.ok())return;
  const target=u.pathname==='/api/buildings'?footprints:
   u.pathname==='/api/terrain/heightmap'&&u.searchParams.get('extent_m')==='12000'?grounds:null;
  if(target)pending.push(response.json().then(doc=>{if(doc.available)target.push(doc)},()=>{}));
 });
 const phase=name=>page.evaluate(name=>{window.__gsAct.phase=name;},name);
 const mark=()=>page.evaluate(()=>({at:window.__gsAct.events.length,gl:window.__gsAct.gl,glDraw:window.__gsAct.glDraw,longMs:window.__gsAct.longMs||0}));
 // Activity since `from`: counts by kind, map/3D work apart, the requests and listeners left.
 const activity=from=>page.evaluate(from=>{
  const act=window.__gsAct,events=act.events.slice(from.at),out={all:{},map:{},fetches:[],gl:act.gl-from.gl,glDraw:act.glDraw-from.glDraw,longMs:Math.round((act.longMs||0)-from.longMs),bigReads:0,precache:0,workers:0,decodes:0,readbacks:0,listeners:[]};
  for(const e of events){out.all[e.kind]=(out.all[e.kind]||0)+1;if(e.from==='map')out.map[e.kind]=(out.map[e.kind]||0)+1;
   if(e.kind==='fetch'){const p=new URL(e.detail,location.href).pathname;if(act.precacheUrls?.has(p)){out.precache++;continue;}out.fetches.push(p.replace(/\/\d+\/\d+\/\d+\.\w+$/,'/{z}/{x}/{y}'));}
   if(e.kind==='worker')out.workers++;if(e.kind==='bigread')out.bigReads++;if(e.kind==='decode')out.decodes++;if(e.kind==='readback')out.readbacks++;}
  out.fetches=[...new Set(out.fetches)].sort();
  out.stacks=[...new Set(events.filter(e=>e.stack&&(e.from==='map'||e.kind==='fetch'&&/tiles|terrain|buildings/.test(e.detail))).map(e=>e.kind+' '+e.detail+' '+e.stack))].slice(0,8);
  // Installed once per page, not per visit, and idle without a map: the map runtime's error guard
  // and no-select guard, the map tab's size guard (resize/orientationchange), the compass, the
  // standalone replay loader's object-URL cleanup (pagehide).
  const once=/^\["window","(unhandledrejection|resize|orientationchange|deviceorientation|deviceorientationabsolute|pagehide)",false\]$|^\["document","(selectstart|dragstart)",true\]$/;
  out.once=[];for(const [k,byFn] of act.listeners)for(const [,v] of byFn)if(v.phase!=='base'&&!v.phase.startsWith('after'))(once.test(k)?out.once:out.listeners).push(k+' '+v.phase+' '+v.from);
  return out;},from);
 const responsive=async label=>{const times=[];for(let i=0;i<20;i++){const start=performance.now();await page.evaluate(()=>1);times.push(performance.now()-start);await page.waitForTimeout(50);}
  times.sort((a,b)=>a-b);assert(times[17]<50&&times[19]<250,label+': the main thread answers within 50 ms '+JSON.stringify(times.map(t=>Math.round(t))));return times;};
 const toggle=page.locator('.gs26-mobile-sidebar-toggle'),rail=page.locator('#gs26-sidebar-navigation');
 const openPage=async name=>{await toggle.click();await rail.waitFor();const link=rail.locator(`a[aria-label="${name}"]`).first();await link.scrollIntoViewIfNeeded({timeout:10000}).catch(async e=>{throw new Error(name+' not in the rail: '+JSON.stringify(await rail.locator('a').evaluateAll(a=>a.map(x=>x.getAttribute('aria-label')+'|'+x.textContent.trim()))));});await link.click();await rail.waitFor({state:'hidden'}).catch(()=>{});};
 const MAPWORK=/\/tiles\/|terrain|buildings|flight_phases|\/assets\/three\/|\/api\/recordings\/[^/]+\/replay(?:\/|$)/;
 const window5=async()=>{const from=await mark();await page.waitForTimeout(5000);return activity(from);};

 await page.goto(origin+'/dashboard');
 await toggle.waitFor();
 // Playwright's own hit-target listeners arrive with its first click: before the baseline.
 await toggle.click();await rail.waitFor();await toggle.dispatchEvent('click');await rail.waitFor({state:'hidden'});
 // Baseline: Actions, the page the visits return to, before any visit.
 await openPage('Actions');await page.waitForTimeout(3000);
 const baseline=await window5();
 const host3d='#gs26-map-3d .gs26-map3d';
 const view3d=()=>page.evaluate(sel=>{const h=document.querySelector(sel);return h&&{webgl:h.dataset.webgl,rendered:h.dataset.rendered,terrain:h.dataset.terrainSource,imagery:h.dataset.imageryReady,buildings:h.dataset.buildings,phases:h.dataset.trackPhases};},host3d);

 const onceListeners={};
 // Leaving: a 5 s window on Actions after the visit, against the baseline.
 const leave=async(name,started,afterNavigation)=>{
  await phase('after-'+name);await openPage('Actions');await afterNavigation?.();await page.waitForTimeout(1500);
  const after=await window5();
  const report=JSON.stringify({baseline,started,after});
  assert.equal(await page.locator('canvas').count(),0,name+': no canvas left in the page '+report);
  assert.deepEqual(after.map,{},name+': no animation frame, timer or observer from map or 3D code '+report);
  assert.equal(after.gl,0,name+': no WebGL call '+report);
  assert.deepEqual(after.fetches.filter(p=>MAPWORK.test(p)),[],name+': no tile (but the pre-cache\'s), terrain or buildings request '+report);
  assert(after.precache<=45,name+': the pre-cache keeps its pace '+report);
  assert.equal(after.workers,0,name+': no worker message '+report);
  assert.equal(after.decodes+after.readbacks,0,name+': no image decode or canvas read-back '+report);
  assert.deepEqual(after.listeners,[],name+': no window/document listener left by the visit '+report);
  const perKey={};for(const l of after.once){const k=l.split(' ')[0];perKey[k]=(perKey[k]||0)+1;}
  for(const [k,n] of Object.entries(perKey)){onceListeners[k]??=n;assert(n<=onceListeners[k],name+': the once-per-page listeners do not pile up per visit ('+k+') '+report);}
  assert((after.all.raf||0)<=(baseline.all.raf||0)+2,name+': no more animation frames than before the visit '+report);
  const timers=a=>(a.all.timeout||0)+(a.all.interval||0)+(a.all.observer||0);
  assert(timers(after)<=timers(baseline)*1.3+15,name+': no more timers than before the visit '+report);
  const times=await responsive(name+' left');
  return {after,times,precache:after.precache};
 };

 // The 2D map's background tile pre-cache (docs/map-tile-precache.md) continues when the
 // operator leaves the map, by design and paced (at most about 8 tiles a second): its requests
 // are told apart (by URL) and bounded, everything else of the map's must stop.
 const markPrecache=()=>page.evaluate(()=>{if(typeof prefetchTileToPersistentCache!=='function'||window.__gsPrecacheMarked)return;window.__gsPrecacheMarked=true;
  const real=prefetchTileToPersistentCache,urls=window.__gsAct.precacheUrls=new Set();
  window.prefetchTileToPersistentCache=function(cacheName,url,...rest){urls.add(new URL(url,location.href).pathname);return real.call(this,cacheName,url,...rest);};});

 // 1. The Map in 3D, left while its ground is still loading (as on a phone, where it takes minutes).
 await phase('map-loading');let from=await mark();
 station.tileDelayMs=600;
 await openPage('Recovery Map');await markPrecache();
 const to3d=page.locator('[data-map-view="3d"]');await to3d.waitFor();await to3d.click();
 await page.waitForFunction(sel=>{const h=document.querySelector(sel);return h&&h.dataset.terrainSource==='dem'&&Number(h.dataset.rendered)>0;},host3d,{timeout:120000});
 await page.waitForTimeout(500);
 const loadingRun=await activity(from),loadingView=await view3d();
 assert(loadingRun.gl>0&&loadingView.imagery!=='true','the 3D map drew and its imagery is still loading: '+JSON.stringify({loadingRun,loadingView}));
 const loadingLeft=await leave('map-loading',loadingRun);
 station.tileDelayMs=40;

 // 2. The Map in 3D fully loaded: terrain, imagery, buildings, the flight track and the live rocket.
 await phase('map');from=await mark();
 await openPage('Recovery Map');
 await page.waitForFunction(sel=>{const h=document.querySelector(sel);return h&&h.dataset.terrainSource==='dem'&&h.dataset.imageryReady==='true'&&Number(h.dataset.buildings)>0;},host3d,{timeout:120000});
 await page.waitForTimeout(3000);
 const mapRun=await activity(from),mapView=await view3d();
 // The ground's colour comes from its tiles: no texture-sized canvas is read back.
 assert.equal(loadingRun.bigReads+mapRun.bigReads,0,'no texture canvas read back while the 3D map loads '+JSON.stringify({loadingRun,mapRun}));
 assert(mapRun.gl>0&&mapRun.fetches.includes('/api/terrain/heightmap'),'the 3D map came back with terrain and imagery: '+JSON.stringify({mapRun,mapView}));
 // Hidden (the app in the background): nothing draws, loads or ticks; shown again, it draws.
 const setHidden=hidden=>page.evaluate(hidden=>{if(hidden){Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});Object.defineProperty(document,'hidden',{configurable:true,get:()=>true});}
  else{delete document.visibilityState;delete document.hidden;}document.dispatchEvent(new Event('visibilitychange'));},hidden);
 await setHidden(true);await page.waitForTimeout(1000);
 // A track update and a marker move while hidden must not draw either.
 from=await mark();await page.evaluate(()=>{window.__gsAct.glTrace=3;window.dispatchEvent(new CustomEvent('gs26-flight-track'));window.dispatchEvent(new CustomEvent('gs26-map-markers'));});await page.waitForTimeout(3000);
 const hidden=await activity(from);hidden.glStacks=await page.evaluate(()=>window.__gsAct.glStacks);hidden.pacer=await page.evaluate(()=>{const v=document.getElementById('gs26-map-3d')?.__gs26Map3d;return v&&{draws:v.pacer?.draws,pending:v.pacer?.pending,renders:v.renderCount,vis:document.visibilityState};});
 // A track update while hidden frees the old track's buffers; nothing is drawn or uploaded.
 assert.equal(hidden.glDraw,0,'the hidden map draws and uploads nothing '+JSON.stringify(hidden));
 assert.deepEqual(hidden.map,{},'the hidden map asks for no animation frame or timer '+JSON.stringify(hidden));
 assert.deepEqual(hidden.fetches.filter(p=>MAPWORK.test(p)),[],'the hidden map loads nothing '+JSON.stringify(hidden));
 from=await mark();await setHidden(false);await page.waitForTimeout(1500);
 const shown=await activity(from),pacer=await page.evaluate(()=>{const v=document.getElementById('gs26-map-3d')?.__gs26Map3d;return v&&{draws:v.pacer?.draws,pending:v.pacer?.pending,disposed:v.disposed,renders:v.renderCount,vis:document.visibilityState};});
 assert(shown.gl>0,'shown again, the map draws '+JSON.stringify({pacer,shown}));
 const mapLeft=await leave('map',mapRun);

 // 3. Play on R1's archive-only clock. Reuse the actual fixture DEM and
 // footprints through C13, with a synthetic checkerboard tile at each zoom.
 await Promise.all(pending);
 const ground=grounds.find(g=>footprints.some(f=>Math.abs(f.lat_deg-g.lat_deg)<.001&&Math.abs(f.lon_deg-g.lon_deg)<.001));
 strict.ok(ground,'The map fixture returned matching DEM coverage and footprints');
 const {lat_deg:lat,lon_deg:lon}=ground;
 const ready=await page.evaluate(async({lat,lon})=>{
  const index=JSON.parse(await window.gs26TerrainReplyCache.get(location.origin+'||replay-ground-coverage-v1'));
  if(!Array.isArray(index) || !index.some(area=>Math.abs(area.lat-lat)<.001&&Math.abs(area.lon-lon)<.001))return false;
  const canvas=document.createElement('canvas');canvas.width=canvas.height=32;
  const g=canvas.getContext('2d');g.fillStyle='#82a958';g.fillRect(0,0,32,32);
  g.fillStyle='#416435';g.fillRect(0,0,16,16);
  const bytes=Uint8Array.from(atob(canvas.toDataURL('image/png').split(',')[1]),c=>c.charCodeAt(0));
  const provider=location.origin+'/tiles/{z}/{x}/{y}.jpg';
  for(let z=0;z<=19;z++){
   const n=2**z,rad=lat*Math.PI/180;
   const target=cachedTileTarget(z,Math.floor((lon+180)/360*n),Math.floor((1-Math.asinh(Math.tan(rad))/Math.PI)*n/2),provider);
   writeTileMemoryCache(target.cacheName,target.url,bytes.buffer);
  }
  return true;
 },{lat,lon});
 strict.ok(ready,'C13 kept the area shown by the live map');
 const savedTrack=Array.from({length:13},(_,i)=>({timestamp_ms:first.start_ms+i*1000,
  latitude:lat+i/200000,longitude:lon,altitude_m:ground.base_m+i}));
 await page.route(u=>u.origin===origin &&
  (u.pathname==='/api/recordings' || u.pathname==='/api/recordings/store' ||
   u.pathname.startsWith('/api/recordings/'+first.id+'/replay')),async route=>{
  strict.equal(route.request().method(),'GET');
  const u=new URL(route.request().url());
  const reply=u.pathname.endsWith('/trajectory')?{json:{points:savedTrack,events:[]}}:archiveReply(u,{viewData:true});
  strict.ok(reply,'Only the expected saved notebook routes are served');
  await route.fulfill(reply);
 });
 const selectReplay=async()=>{
  await openPage('Replay');
  const row=page.locator('[data-replay-pick="'+first.id+'"]');
  const scrub=page.locator('[data-r1-scrubber]');
  await row.or(scrub).first().waitFor();
  if(await row.isVisible())await row.click();
  await scrub.waitFor();
  return page.locator('[data-r1-terrain]:visible').first();
 };
 await phase('replay');from=await mark();
 const map=await selectReplay();
 await page.waitForFunction(()=>document.querySelector('[data-r1-terrain][data-terrain-mode="cached"]'),null,{timeout:120000});
 strict.equal(await map.getAttribute('data-map-recording'),first.id);
 const original=await map.elementHandle();
 await page.locator('[data-r1-play]').click();
 await page.waitForFunction(at=>Number(document.querySelector('[data-r1-terrain]')?.dataset.recordedFix)>=at,first.start_ms+2000);
 const replayRun=await activity(from);
 assert(replayRun.glDraw>0,'Replay drew the recorded map: '+JSON.stringify(replayRun));
 assert.equal(replayRun.bigReads,0,'no texture canvas read back while the flight replay loads '+JSON.stringify(replayRun));
 assert.deepEqual(replayRun.fetches.filter(p=>/^\/api\/(?:terrain|buildings|flight_phases)/.test(p)),[],'Replay uses saved map data');
 const replayLeft=await leave('replay',replayRun);
 assert(await original.evaluate(e=>!e.isConnected&&!e.r1Terrain),'The old recorded pane and renderer were released');

 // Hold the next real lookup, then return its data after leaving. Nothing may
 // decode or draw from that late result.
 await page.evaluate(()=>{
  const api=window.GS26,read=api.cachedTileDataUrls;
  let release;
  const held=new Promise(ok=>{release=ok;});
  window.__r1DeferredTile={started:false,release};
  api.cachedTileDataUrls=async function(...args){
   api.cachedTileDataUrls=read;
   window.__r1DeferredTile.started=true;
   await held;
   return read.apply(this,args);
  };
 });
 await phase('replay-loading');from=await mark();const pendingPane=await selectReplay();
 await page.waitForFunction(()=>window.__r1DeferredTile.started);
 const waiting=await pendingPane.elementHandle(),pendingRun=await activity(from);
 const pendingLeft=await leave('replay-loading',pendingRun,async()=>{
  await page.locator('[data-r1-terrain]').waitFor({state:'detached'});
  const at=await mark();
  await page.evaluate(()=>window.__r1DeferredTile.release());
  await page.waitForTimeout(250);
  const late=await activity(at);
  assert.equal(late.glDraw+late.decodes,0,'A cache reply after leaving cannot decode or draw an archive scene');
 });
 assert(await waiting.evaluate(e=>!e.isConnected&&!e.r1Terrain),'The retired pending reader released its pane');

 // 4. Back to the Map: the 3D view is built again, from the app's caches.
 await phase('return');from=await mark();const tilesBefore=counts.tiles;
 await openPage('Recovery Map');
 await page.waitForFunction(sel=>{const h=document.querySelector(sel);return h&&h.dataset.terrainSource==='dem'&&h.dataset.imageryReady==='true'&&Number(h.dataset.rendered)>0;},host3d,{timeout:120000});
 const back=await activity(from),backView=await view3d();
 assert.equal(backView.webgl,'true','the 3D view is back '+JSON.stringify(backView));
 assert(back.gl>0,'it draws again '+JSON.stringify(back));
 const refetched=counts.tiles-tilesBefore;
 const mapAgain=await leave('map-again',back);
 assert.deepEqual(errors,[]);
 await context.close();
 const legs=[loadingLeft,mapLeft,replayLeft,pendingLeft,mapAgain],ms=t=>Math.round(t[17]),timers=a=>(a.all.timeout||0)+(a.all.interval||0);
 if(failed.length){console.log(failed.length+' checks failed');process.exitCode=1;}
 console.log(`${failed.length?'DONE':'PASS'} ${webkit?'WebKit':'Chromium'} 430x932: after the 3D map (loading and loaded) and Replay nothing of theirs runs (frames, timers, WebGL, tiles, workers, listeners); hidden map idle and draws when shown; `
  +`back on the Map the 3D view returns (${refetched} tiles fetched again). In the 5 s after each leave: WebGL calls ${legs.map(l=>l.after.gl).join('/')}, `
  +`pre-cache tiles ${legs.map(l=>l.precache).join('/')}; while on the map/replay: long tasks ${mapRun.longMs}/${replayRun.longMs} ms, texture read-backs ${mapRun.bigReads}/${replayRun.bigReads}; timers ${timers(baseline)} before vs ${legs.map(l=>timers(l.after)).join('/')}, evaluate p90 ${legs.map(l=>ms(l.times)).join('/')} ms`);
}finally{clearInterval(pump);await browser.close();await station.close();}

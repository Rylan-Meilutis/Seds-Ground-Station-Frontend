// Leaving the Map (2D or 3D) or the 3D replay stops all of their work. The real
// web bundle, the real 3D modules (station_ui/rendering/three) and the real 2D
// map runtime (MapLibre + static/ground_map/) against a synthetic station at
// 430x932: synthetic imagery tiles, heightmaps and buildings, the nominal 10k
// flight, loopback only, no commands.
//
// Every frame is instrumented before it loads: requestAnimationFrame, timers
// (with the stack that scheduled them), observers, fetch/XHR, sockets, every
// WebGL call, Worker messages, image decodes and canvas read-backs. The Map
// opens in 3D (terrain, imagery, buildings, the flight track); the 3D replay
// page plays a recording and mounts the flight replay (terrain scene). After
// each, navigating to Actions, a 5 s window must show no animation frames or
// timers from map/3D code, no WebGL call, no tile/terrain/buildings request, no
// worker message, no window/document listener left by the visit, and page
// evaluate round trips under 50 ms. A hidden page (the app in the background)
// on the Map does no work either and draws again when shown, and going back to
// the Map builds the 3D view again from the app's caches. A WebKit WebView
// pegged by leftover 3D work was the iPhone audit's hours-long backlog after
// the 3D replay step (docs/hidden-page.md, "Leaving the map").
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/map-teardown-browser.mjs
//   MAP_TEARDOWN_BROWSER=webkit runs it in Playwright's WebKit instead (WEBKIT_BINARY: its executable).
import strict from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import zlib from 'node:zlib';
const pw=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const webkit=process.env.MAP_TEARDOWN_BROWSER==='webkit';
// MAP_TEARDOWN_REPORT=1 prints every failed check and goes on (a before/after measurement).
const failed=[],soft=process.env.MAP_TEARDOWN_REPORT==='1';
const softly=fn=>(...a)=>{try{fn(...a);}catch(e){if(!soft)throw e;failed.push(e.message.split('\n')[0]);console.log('FAIL',e.message.slice(0,4000));}};
const assert=Object.assign(softly(strict),{equal:softly(strict.equal),deepEqual:softly(strict.deepEqual)});
const rendering=path.resolve('station_ui/rendering');
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const fixture=name=>JSON.parse(fs.readFileSync(`tests/fixtures/backend-contract/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['admin'],permissions:{view_data:true,send_commands:true}};
const layout=example('layout.full');layout.main_tabs=[...new Set([...layout.main_tabs,'vehicle'])];
const trajectory=fixture('replay-trajectory/flight'),exported=fixture('replay-export/flight'),phases=fixture('flight-phases/live');
const terrainStatus=fixture('terrain/status-empty');
const samples=exported.samples,firstMs=samples[0].timestamp_ms,lastMs=samples.at(-1).timestamp_ms,upperId=samples.length;

// A 256 px PNG per tile (zlib-compressed scanlines), a pattern that varies with z/x/y.
const crcTable=Array.from({length:256},(_,n)=>{let c=n;for(let k=0;k<8;k++)c=c&1?0xedb88320^(c>>>1):c>>>1;return c>>>0;});
const crc=buf=>{let c=0xffffffff;for(const b of buf)c=crcTable[(c^b)&255]^(c>>>8);return (c^0xffffffff)>>>0;};
const chunk=(type,data)=>{const len=Buffer.alloc(4);len.writeUInt32BE(data.length);const td=Buffer.concat([Buffer.from(type),data]);const c=Buffer.alloc(4);c.writeUInt32BE(crc(td));return Buffer.concat([len,td,c]);};
const pngCache=new Map();
function tilePng(z,x,y){
 const key=(x*7+y*13+z)%6;if(pngCache.has(key))return pngCache.get(key);
 const base=[[125,138,90],[140,124,88],[95,122,78],[154,144,112],[110,130,96],[132,118,84]][key],raw=Buffer.alloc(256*(1+256*3));
 for(let r=0;r<256;r++){raw[r*(1+768)]=0;for(let c=0;c<256;c++){const o=r*(1+768)+1+c*3,road=Math.abs(r-c-key*20)<4,v=((r>>4)+(c>>4))%2?12:0;
  raw[o]=road?214:base[0]+v;raw[o+1]=road?211:base[1]+v;raw[o+2]=road?200:base[2]+v;}}
 const ihdr=Buffer.alloc(13);ihdr.writeUInt32BE(256,0);ihdr.writeUInt32BE(256,4);ihdr[8]=8;ihdr[9]=2;
 const png=Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',ihdr),chunk('IDAT',zlib.deflateSync(raw)),chunk('IEND',Buffer.alloc(0))]);
 pngCache.set(key,png);return png;
}
/** A synthetic heightmap around a point (hills, 100 m of relief) in the station's encoding. */
function heightmap(lat,lon,extent,size){
 const bytes=Buffer.alloc(size*size*2),base=850;
 for(let r=0;r<size;r++)for(let c=0;c<size;c++){const e=-extent/2+c*extent/(size-1),n=extent/2-r*extent/(size-1);
  bytes.writeUInt16LE(Math.round((40+35*Math.sin(e/900)*Math.cos(n/1100)+25*Math.exp(-(((e-1500)/1400)**2+((n+800)/1000)**2)))/0.1),(r*size+c)*2);}
 return {available:true,format:'gs26.heightmap',version:1,lat_deg:lat,lon_deg:lon,extent_m:extent,size,spacing_m:extent/(size-1),zoom:12,min_m:base,max_m:base+110,
  encoding:'u16le-base64',base_m:base,scale_m:0.1,values:bytes.toString('base64'),exact_fraction:1,coverage:1,source:'synthetic',attribution:'Terrain: synthetic'};
}
/** Synthetic buildings around a point (z15 tiles of blocks, gs26-bldg-v1). */
function buildings(lat,lon){
 const z=15,n=2**z,r=lat*Math.PI/180,fx=(lon+180)/360*n,fy=(1-Math.log(Math.tan(r)+1/Math.cos(r))/Math.PI)/2*n,tiles=[];let total=0;
 for(let dx=-1;dx<=1;dx++)for(let dy=-1;dy<=1;dy++){
  const out=[0x47,0x53,0x42,0x31],varint=v=>{while(v>=0x80){out.push((v&0x7f)|0x80);v=Math.floor(v/128);}out.push(v);},zig=v=>(v<0?-2*v-1:2*v),list=[];
  for(let i=0;i<6;i++)for(let j=0;j<6;j++){const x=300+i*600,y=300+j*600;list.push({top:8+((i+j)%4)*6,ring:[[x,y],[x+300,y],[x+300,y+220],[x,y+220]]});}
  varint(list.length);for(const b of list){varint(b.top*10);varint(0);varint(b.ring.length);let px=0,py=0;for(const [x,y] of b.ring){varint(zig(x-px));varint(zig(y-py));px=x;py=y;}}
  tiles.push({x:Math.floor(fx)+dx,y:Math.floor(fy)+dy,count:list.length,data:Buffer.from(out).toString('base64')});total+=list.length;
 }
 return {available:true,format:'gs26.buildings',version:1,encoding:'gs26-bldg-v1-base64',tile_zoom:z,extent:4096,lat_deg:lat,lon_deg:lon,radius_m:6000,buildings:total,truncated:false,tiles,source:'synthetic'};
}
const status={...terrainStatus,dem:{...terrainStatus.dem,available:true}};
const counts={tiles:0,terrain:0,buildings:0};
// Each imagery tile answers after tileDelayMs: slow enough that a ground can be left mid-load.
let tileDelayMs=40;
const replayWindow=url=>{const start=Number(url.searchParams.get('start_ms')),end=Number(url.searchParams.get('end_ms')),types=(url.searchParams.get('types')||'').split(',').filter(Boolean);
 const keep=r=>!types.length||types.includes(r.data_type),rows=samples.filter(r=>keep(r)&&r.timestamp_ms>=start&&r.timestamp_ms<=end),seeds=[];
 for(const type of new Set(samples.map(r=>r.data_type)))if(keep({data_type:type})){const row=samples.filter(r=>r.data_type===type&&r.timestamp_ms<start).at(-1);if(row)seeds.push(row);}
 return {upper_id:upperId,next_id:upperId,has_more:false,rows,seeds};};

const server=http.createServer((req,res)=>{
 const url=new URL(req.url,'http://localhost'),pathname=url.pathname,json=data=>{res.setHeader('Content-Type','application/json');res.end(JSON.stringify(data));};
 if(req.method!=='GET'){res.statusCode=405;res.end();return;}
 if(pathname.startsWith('/tiles/')){counts.tiles++;const [z,x,y]=pathname.replace(/\.\w+$/,'').split('/').slice(2).map(Number);setTimeout(()=>{res.setHeader('Content-Type','image/png');res.end(tilePng(z,x,y));},tileDelayMs);return;}
 if(pathname.startsWith('/assets/three/')||pathname.startsWith('/assets/models/')){const file=path.resolve(rendering,pathname.slice('/assets/'.length));
  if(file.startsWith(rendering+path.sep)&&fs.existsSync(file)){res.setHeader('Content-Type',file.endsWith('.js')?'text/javascript':'model/gltf-binary');res.end(fs.readFileSync(file));return;}}
 if(pathname==='/api/terrain/heightmap'){counts.terrain++;return json(heightmap(Number(url.searchParams.get('lat')),Number(url.searchParams.get('lon')),Number(url.searchParams.get('extent_m'))||12000,Number(url.searchParams.get('size'))||129));}
 if(pathname==='/api/terrain/status')return json(status);
 if(pathname==='/api/buildings'){counts.buildings++;return json(buildings(Number(url.searchParams.get('lat')),Number(url.searchParams.get('lon'))));}
 if(pathname==='/api/flight_phases')return json(phases);
 if(pathname==='/api/map_config')return json({...example('map-config'),default_center_lat:trajectory.points[0].latitude,default_center_lon:trajectory.points[0].longitude,default_zoom:14,max_native_zoom:17});
 if(pathname==='/api/vehicle_visualization')return json(example('vehicle-visualization'));
 if(pathname==='/api/recordings')return json([{id:'flight.db',bytes:1000,active:false}]);
 if(/^\/api\/recordings\/[^/]+\/replay$/.test(pathname))return json({upper_id:upperId,start_ms:firstMs,end_ms:lastMs});
 if(pathname.endsWith('/replay/trajectory'))return json(trajectory);
 if(pathname.endsWith('/replay/window'))return json(replayWindow(url));
 if(pathname.endsWith('/replay/export'))return json(exported);
 if(pathname.startsWith('/api/')){
  return json(pathname==='/api/auth/session'?session:pathname==='/api/layout'?layout:pathname==='/api/action_policy'?example('action-policy')
   :pathname==='/api/vehicle'||pathname==='/api/dashboard_status'?{}:[]);
 }
 const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1),file=path.resolve(root,relative);
 if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
 const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png','.json':'application/json'};
 res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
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
 const MAP=/map-3d\.js|terrain\.js|buildings\.js|replay-scene\.js|vehicle-renderer\.js|three\.(module|core)\.js|maplibre|offline-replay|GSOfflineReplay|[Gg]roundMap|MapRuntime|TilePrefetch|tilePrefetch|mapTile|MapTile/;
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
 const MAPWORK=/\/tiles\/|terrain|buildings|flight_phases|\/assets\/three\//;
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
 const leave=async(name,started)=>{
  await phase('after-'+name);await openPage('Actions');await page.waitForTimeout(1500);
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
 tileDelayMs=600;
 await openPage('Recovery Map');await markPrecache();
 const to3d=page.locator('[data-map-view="3d"]');await to3d.waitFor();await to3d.click();
 await page.waitForFunction(sel=>{const h=document.querySelector(sel);return h&&h.dataset.terrainSource==='dem'&&Number(h.dataset.rendered)>0;},host3d,{timeout:120000});
 await page.waitForTimeout(500);
 const loadingRun=await activity(from),loadingView=await view3d();
 assert(loadingRun.gl>0&&loadingView.imagery!=='true','the 3D map drew and its imagery is still loading: '+JSON.stringify({loadingRun,loadingView}));
 const loadingLeft=await leave('map-loading',loadingRun);
 tileDelayMs=40;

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

 // 3. The 3D replay: the saved recording plays, the flight replay (terrain scene) is mounted and
 // left while its ground is still loading.
 await phase('replay');from=await mark();tileDelayMs=600;
 await openPage('3D replay');
 const select=page.locator('#replay-recording');await select.waitFor();await select.selectOption('flight.db');
 await page.waitForFunction(()=>document.querySelector('gs-vehicle-viewer')?.dataset.loaded==='true',null,{timeout:60000});
 await page.getByRole('button',{name:'Play',exact:true}).click();
 const flight=page.getByRole('button',{name:'Replay selected recording'});await flight.scrollIntoViewIfNeeded();await flight.click();
 await page.getByText('Flight replay loaded.').waitFor({timeout:60000});
 await page.waitForTimeout(4000);
 const replayRun=await activity(from);
 assert(replayRun.gl>0,'the 3D replay drew: '+JSON.stringify(replayRun));
 assert.equal(replayRun.bigReads,0,'no texture canvas read back while the flight replay loads '+JSON.stringify(replayRun));
 const replayLeft=await leave('replay',replayRun);
 tileDelayMs=40;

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
 const legs=[loadingLeft,mapLeft,replayLeft,mapAgain],ms=t=>Math.round(t[17]),timers=a=>(a.all.timeout||0)+(a.all.interval||0);
 if(failed.length){console.log(failed.length+' checks failed');process.exitCode=1;}
 console.log(`${failed.length?'DONE':'PASS'} ${webkit?'WebKit':'Chromium'} 430x932: after the 3D map (loading and loaded) and the 3D replay nothing of theirs runs (frames, timers, WebGL, tiles, workers, listeners); hidden map idle and draws when shown; `
  +`back on the Map the 3D view returns (${refetched} tiles fetched again). In the 5 s after each leave: WebGL calls ${legs.map(l=>l.after.gl).join('/')}, `
  +`pre-cache tiles ${legs.map(l=>l.precache).join('/')}; while on the map/replay: long tasks ${mapRun.longMs}/${replayRun.longMs} ms, texture read-backs ${mapRun.bigReads}/${replayRun.bigReads}; timers ${timers(baseline)} before vs ${legs.map(l=>timers(l.after)).join('/')}, evaluate p90 ${legs.map(l=>ms(l.times)).join('/')} ms`);
}finally{clearInterval(pump);await browser.close();await new Promise(r=>server.close(r));}

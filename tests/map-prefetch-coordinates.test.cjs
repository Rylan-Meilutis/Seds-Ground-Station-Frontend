const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const source=(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map'));
const rust=fs.readFileSync(path.join(__dirname,'../src/telemetry_dashboard/dashboard_component.rs'),'utf8');
const start=rust.indexOf('let (rocket_lat, rocket_lon) = coord_js(*rocket_gps.read());');
assert(start>=0,'actual Dashboard caller seam');
const raw=rust.slice(start).split('r#"')[1].split('"#')[0];
assert(raw.includes('window.setGroundMapPrefetchContext('));
const enabledStart=rust.indexOf('let map_prefetch_enabled = map_prefetch_enabled;');
assert(enabledStart>=0,'actual Dashboard enabled caller seam');
const enabledRaw=rust.slice(enabledStart).split('r#"')[1].split('"#')[0];
function runtime(opts={}){
 const requests=[],timers=[],delays=[],cache=opts.cache||new Map(),store=new Map(),docListeners={};
 const document={visibilityState:'visible',getElementById(){return null},addEventListener(type,fn){(docListeners[type]||=[]).push(fn)},removeEventListener(type,fn){docListeners[type]=(docListeners[type]||[]).filter(f=>f!==fn)}};
 const localStorage={getItem:key=>store.has(key)?store.get(key):null,setItem:(key,value)=>store.set(key,String(value)),removeItem:key=>store.delete(key),key:i=>[...store.keys()][i]??null,get length(){return store.size}};
 const context=vm.createContext({window:{location:{protocol:opts.protocol||'http:'},innerWidth:1280,innerHeight:900,addEventListener(){},localStorage,requestIdleCallback:fn=>{timers.push(fn);return timers.length},cancelIdleCallback(){}},document,navigator:{},console,URL,Headers,Response,Uint8Array,ArrayBuffer,performance,
  caches:{open:async()=>({match:async key=>{const hit=cache.get(key);return hit?new Response(hit.body,{headers:hit.headers}):undefined},put:async(key,value)=>cache.set(key,{body:await value.arrayBuffer(),headers:[...value.headers]}),keys:async()=>[]}),keys:async()=>[]},
  setTimeout:(fn,ms)=>{delays.push(Number(ms)||0);timers.push(fn);return timers.length},clearTimeout(){},setInterval(){return 1},clearInterval(){},requestAnimationFrame:fn=>{timers.push(fn);return timers.length},
  fetch:async(url,options)=>{requests.push({url,method:options?.method||'GET'});if(opts.fetch){const answer=await opts.fetch(url);if(answer)return answer;}return new Response(context.png,{headers:{'Content-Type':'image/png','Content-Length':String(context.png.byteLength)}})},
 });
 context.window.fetch=context.fetch;context.window.caches=context.caches;
 if(opts.noCaches){delete context.caches;delete context.window.caches;}
 vm.runInContext(source,context);context.png=vm.runInContext('transparentTileFallbackArrayBuffer()',context);
 const read=code=>JSON.parse(vm.runInContext('JSON.stringify('+code+')',context));
 const setHidden=hidden=>{document.visibilityState=hidden?'hidden':'visible';for(const fn of [...(docListeners.visibilitychange||[])])fn({type:'visibilitychange'});};
 return{context,requests,timers,delays,store,read,setHidden};
}
function call(r,rocket,ground,radius='1609.344',tiles='http://station.test/tiles/{z}/{x}/{y}.jpg'){
 const coord=values=>values===null?['null','null']:values.map(v=>JSON.stringify(v));
 const [rocket_lat,rocket_lon]=coord(rocket),[user_lat,user_lon]=coord(ground);
 const replacements={user_radius:radius,rocket_radius:radius,tiles_js:JSON.stringify(tiles),rocket_lat,rocket_lon,user_lat,user_lon};
 let js=raw;for(const[key,value]of Object.entries(replacements))js=js.replaceAll('{'+key+'}',value);
 js=js.replaceAll('{{','{').replaceAll('}}','}');
 vm.runInContext(js,r.context);
}
// About a metre from (0, 0): the same tiles as (0, 0) at every zoom the tests use, but a real fix.
const NEAR=[-0.00001,0.00001];
const settle=async()=>{for(let i=0;i<20;i++)await new Promise(resolve=>setImmediate(resolve));};
test('literal Dashboard absent caller starts no prefetch or size-sample request',async()=>{
 const r=runtime();call(r,null,null);await settle();
 assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[null,null]);
 assert.equal(r.read('buildHighResPrefetchPlan().coords.length'),0);
 assert.equal(r.read('tilePrefetchTimer'),null);
 assert.equal(r.requests.length,0,'no physical request even from size sampler');
});
test('empty and non-number fixes never become real locations',async()=>{
 for(const value of ['', ' ', '0',false,[],{}]){
  const r=runtime();call(r,[value,value],[value,value]);await settle();
  assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[null,null]);
  assert.equal(r.read('buildHighResPrefetchPlan().coords.length'),0);
  assert.equal(r.requests.length,0);
 }
 const r=runtime();vm.runInContext("setGroundMapPrefetchContext('http://station.test/tiles/{z}/{x}/{y}.jpg',null,NaN,Infinity,-Infinity,NaN)",r.context);await settle();
 assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[null,null]);assert.equal(r.requests.length,0);
 for(const pair of [[null,0],[0,null],[86,0],[0,181]]){
  const checked=runtime();call(checked,pair,pair);await settle();
  assert.deepEqual(checked.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[null,null]);assert.equal(checked.requests.length,0);
 }
});
test('numeric (0, 0) is no fix for either source',async()=>{
 const zero=runtime();call(zero,[0,0],[0,0]);await settle();
 assert.deepEqual(zero.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[null,null]);
 assert.equal(zero.read('buildHighResPrefetchPlan().coords.length'),0);assert.equal(zero.requests.length,0);
});
test('a real position next to (0, 0) remains a valid rocket and ground location',()=>{
 const r=runtime();call(r,NEAR,NEAR);
 assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[NEAR,NEAR]);
 const plan=r.read('buildHighResPrefetchPlan()');assert.equal(plan.coords.length,1152);
 const expected=[];for(let z=12;z>=5;z--){const middle=2**(z-1);for(let x=middle-6;x<=middle+5;x++)for(let y=middle-6;y<=middle+5;y++)expected.push({x,y,z});}
 assert.deepEqual(plan.coords,expected,'exact original1152tile order and5tilebuffer');
 assert.equal(r.read('HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES'),5);
 assert.notEqual(r.read('precacheStartTimer'),null,'the automatic pre-cache is queued');
});
test('later real rocket-only or ground-only fix starts normal prefetch',async()=>{
 for(const which of ['rocket','ground']){
  const r=runtime();call(r,null,null);await settle();assert.equal(r.requests.length,0);
  call(r,which==='rocket'?NEAR:null,which==='ground'?NEAR:null);
  assert.equal(r.read('buildHighResPrefetchPlan().coords.length'),1152);
  assert.notEqual(r.read('precacheStartTimer'),null,'valid later source queues the pre-cache');
  assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),which==='rocket'?[NEAR,null]:[null,NEAR]);
 }
});
test('invalid later input does not create a replacement coordinate or mutate telemetry/markers',()=>{
 const r=runtime();call(r,[45,-75],[46,-76]);
 const before=r.read('[lastRocketLatLng,lastUserLatLng]');
 call(r,null,null);
 assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[null,null]);
 assert.deepEqual(r.read('[lastRocketLatLng,lastUserLatLng]'),before,'last-known marker facts not fabricated or erased');
});
test('common location validators and persisted absent ground values reject coercion',()=>{
 const r=runtime();
 for(const expression of ['null','undefined','""','"0"','false','NaN','Infinity']){
  assert.equal(r.read('isUsableLatLng('+expression+','+expression+')'),false);
  assert.equal(r.read('isUsableUserLatLng('+expression+','+expression+')'),false);
 }
 assert.equal(r.read('isUsableLatLng(0,0)'),false);assert.equal(r.read('isUsableUserLatLng(0,0)'),false);
 assert.equal(r.read('isUsableLatLng(-0.00001,0.00001)'),true);assert.equal(r.read('isUsableLatLng(0,32.5)'),true);
 const storageKey=r.read('MAP_STATE_STORAGE_KEY');let reads=0,stored={userLat:null,userLon:null};
 r.context.window.localStorage.getItem=key=>{if(key!==storageKey)return null;reads++;return JSON.stringify(stored)};
 vm.runInContext('loadPersistedMapState()',r.context);
 assert.equal(reads,1,'actual current persisted-state key was read');
 assert.equal(r.read('lastUserLatLng'),null);
 stored={userLat:0,userLon:0};vm.runInContext('loadPersistedMapState()',r.context);
 assert.equal(reads,2);assert.equal(r.read('lastUserLatLng'),null,'a persisted (0, 0) is no fix');
 stored={userLat:43.0,userLon:-78.79};vm.runInContext('loadPersistedMapState()',r.context);
 assert.equal(reads,3);assert.equal(r.read('lastUserLatLng'),null,'nor is a previous session\'s position');
});
// Runs every queued timer/idle callback until the job settles.
async function drive(r,until,steps=20000,any=false){
 const pending=new Set();let error;
 for(let step=0;step<steps;step++){
  for(const callback of r.timers.splice(0)){
   const returned=callback();if(returned?.then){const tracked=returned.catch(e=>{error=e}).finally(()=>pending.delete(tracked));pending.add(tracked);}
  }
  await new Promise(resolve=>setImmediate(resolve));
  if(error)throw error;
  if(until() && (any || (pending.size===0 && r.timers.length===0)))break;
 }
 return pending;
}
const enable=r=>vm.runInContext(enabledRaw.replaceAll('{enabled}','true').replaceAll('{{','{').replaceAll('}}','}'),r.context);
const gets=r=>r.requests.filter(x=>x.method==='GET').map(x=>x.url);
const tileUrl=c=>`http://station.test/tiles/${c.z}/${c.x}/${c.y}.jpg`;
const state=r=>r.read('tilePrefetchState');
const ready=r=>()=>state(r).state==='ready';
const copyStore=(from,to)=>{for(const [k,v] of from.store)to.store.set(k,v);};
// A page load that already cached everything for NEAR with the default radius.
async function warmed(at=NEAR){
 const r=runtime();call(r,at,null);enable(r);
 await drive(r,ready(r));
 assert.equal(state(r).state,'ready',JSON.stringify(state(r)));
 return r;
}
test('initial load caches the opening view, then the whole radius, paced',async()=>{
 const r=runtime();call(r,NEAR,null);enable(r);
 const opening=r.read('buildPrecachePlan()'),area=r.read('buildPrecacheAreaPlan()');
 assert(opening.coords.length>0&&opening.coords.length<=r.read('PRECACHE_MAX_TILES'),String(opening.coords.length));
 assert.equal(area.coords.length,1152,'the whole configured radius at every zoom, as Prefetch Map Tiles');
 const highRes=new Set(r.read('buildHighResPrefetchPlan()').coords.map(tileUrl));
 assert.deepEqual(new Set(area.coords.map(tileUrl)),highRes,'the same tiles as the Prefetch Map Tiles download');
 const zooms=area.coords.map(c=>c.z);assert.deepEqual(zooms,[...zooms].sort((a,b)=>a-b),'coarse zooms first');
 const pending=await drive(r,ready(r));
 assert.equal(pending.size,0);
 assert.equal(state(r).state,'ready',JSON.stringify(state(r)));
 assert.equal(state(r).phase,'area');
 const fetched=gets(r);
 assert.deepEqual(new Set(fetched.slice(0,opening.coords.length)),new Set(opening.coords.map(tileUrl)),'the opening view first');
 const all=new Set([...opening.coords.map(tileUrl),...highRes]);
 assert.equal(new Set(fetched).size,all.size,'every tile of both phases fetched');
 assert.equal(fetched.length,all.size,'each tile fetched once (cached tiles are skipped)');
 const batches=Math.ceil(all.size/r.read('PRECACHE_CONCURRENCY'));
 assert(r.delays.filter(ms=>ms===r.read('PRECACHE_BATCH_GAP_MS')).length>=batches-1,'a real gap between batches');
 assert(!r.delays.includes(0),'no zero-delay timer loop: '+JSON.stringify(r.delays.slice(0,20)));
 assert.equal(r.read('autoHighResPrefetchCompleted'),true);
 assert([...r.store.keys()].some(k=>k.startsWith('gs26_map_precache_v1:')),'opening view remembered per tile source');
 assert([...r.store.keys()].some(k=>k.startsWith('gs26_map_area_v1:')),'area remembered per tile source');
});
test('a later load with the same station and plan does nothing',async()=>{
 const r=await warmed([0.03,0.03]);
 const again=runtime();copyStore(r,again);call(again,[0.03,0.03],null);enable(again);
 await drive(again,()=>true,50);
 assert.equal(state(again).detail,'already cached');
 assert.equal(again.requests.length,0,'a warm cache is not re-scanned');
 assert.equal(again.read('precacheStartTimer'),null);
 // A small move (GPS jitter) keeps the plan.
 call(again,[0.0303,0.0303],null);await drive(again,()=>true,50);
 assert.equal(again.read('precacheStartTimer'),null);assert.equal(again.requests.length,0);
});
test('a changed radius, moved pad, new station or cleared cache plans the area again',async()=>{
 const r=await warmed();
 const cases={
  radius:x=>call(x,NEAR,null,'3000'),
  pad:x=>call(x,[0.2,0.2],null),
  station:x=>{vm.runInContext("setGroundMapStationLink(true,'http://other.test')",x.context);call(x,NEAR,null);},
  cleared:x=>{vm.runInContext('forgetPrecacheDone()',x.context);call(x,NEAR,null);},
 };
 for(const [name,change] of Object.entries(cases)){
  const x=runtime();copyStore(r,x);change(x);enable(x);
  const timer=x.read('precacheStartTimer');
  assert(timer&&timer.areaKey,name+': area planned again');
  await drive(x,ready(x));
  assert.equal(state(x).state,'ready',name);
  assert.equal(state(x).phase,'area',name);
  assert(gets(x).length>0,name+': tiles fetched');
 }
});
test('an interrupted area run resumes where it stopped on the next load',async()=>{
 const cache=new Map();
 const r=runtime({cache});call(r,NEAR,null);enable(r);
 await drive(r,()=>state(r).phase==='area'&&state(r).completed>=200,20000,true);
 // The app goes to the background and is closed there.
 r.setHidden(true);
 await drive(r,()=>state(r).state==='paused',200);
 assert(r.read('precacheRun.index')>=200,JSON.stringify(state(r)));
 const area=r.read('buildPrecacheAreaPlan()');
 const stored=JSON.parse([...r.store].find(([k])=>k.startsWith('gs26_map_area_v1:'))[1]);
 assert.equal(stored.progress.key,area.key);
 assert.equal(stored.progress.index,r.read('precacheRun.index'));
 const next=runtime({cache:new Map()});copyStore(r,next);call(next,NEAR,null);enable(next);
 await drive(next,ready(next));
 assert.equal(state(next).state,'ready');
 const fetched=gets(next);
 assert.equal(fetched[0],tileUrl(area.coords[stored.progress.index]),'continues at the saved tile, not from the start');
 assert.equal(fetched.length,area.coords.length-stored.progress.index);
 assert(next.read('precacheAreaDone(precacheAreaAnchors().key)'));
});
test('the pre-cache waits while the page is hidden, with no timers',async()=>{
 const r=runtime();call(r,NEAR,null);enable(r);
 r.setHidden(true);
 await drive(r,()=>state(r).state==='paused',200);
 assert.equal(state(r).state,'paused');
 assert.equal(r.timers.length,0,'nothing scheduled while hidden');
 const fetched=r.requests.length;
 for(let i=0;i<20;i++)await new Promise(resolve=>setImmediate(resolve));
 assert.equal(r.requests.length,fetched);
 r.setHidden(false);
 await drive(r,ready(r));
 assert.equal(state(r).state,'ready');
 // Hidden again in the middle of the area phase.
 const s=runtime();call(s,NEAR,null);enable(s);
 await drive(s,()=>state(s).phase==='area'&&state(s).completed>=100,20000,true);
 s.setHidden(true);await drive(s,()=>state(s).state==='paused',200);
 assert.equal(state(s).state,'paused');assert.equal(state(s).phase,'area');
 assert.equal(s.timers.length,0);const before=s.requests.length;
 for(let i=0;i<20;i++)await new Promise(resolve=>setImmediate(resolve));
 assert.equal(s.requests.length,before);
 s.setHidden(false);await drive(s,ready(s));assert.equal(state(s).state,'ready');
});
test('the pre-cache waits while the station is disconnected and resumes on reconnect',async()=>{
 const r=runtime();call(r,NEAR,null);enable(r);
 vm.runInContext("setGroundMapStationLink(false,'http://station.test')",r.context);
 await drive(r,()=>state(r).state==='paused',200);
 assert.equal(state(r).detail,'waiting for the station');
 assert.equal(r.timers.length,0,'nothing scheduled while disconnected');
 assert.equal(gets(r).length,0);
 vm.runInContext("setGroundMapStationLink(true,'http://station.test')",r.context);
 await drive(r,()=>state(r).phase==='area'&&state(r).completed>=50,20000,true);
 // Disconnected in the middle of the area phase: it stops fetching.
 vm.runInContext("setGroundMapStationLink(false,'http://station.test')",r.context);
 await drive(r,()=>state(r).state==='paused',200);
 assert.equal(state(r).detail,'waiting for the station');assert.equal(state(r).phase,'area');
 const before=gets(r).length;
 for(let i=0;i<20;i++)await new Promise(resolve=>setImmediate(resolve));
 assert.equal(gets(r).length,before);assert.equal(r.timers.length,0);
 vm.runInContext("setGroundMapStationLink(true,'http://station.test')",r.context);
 await drive(r,ready(r));
 assert.equal(state(r).state,'ready');assert.equal(state(r).failed,0);
 assert(r.read('precacheAreaDone(precacheAreaAnchors().key)'));
});
test('an unreachable station is retried, not counted, and most-failed runs are not remembered',async()=>{
 let down=true;
 const r=runtime({fetch:async()=>{if(down)throw new TypeError('Failed to fetch');}});call(r,NEAR,null);enable(r);
 await drive(r,()=>state(r).detail==='the station is not answering',500,true);
 assert.equal(state(r).completed,0,'failed batches are retried, not counted');
 down=false;
 await drive(r,ready(r));
 assert.equal(state(r).state,'ready');assert.equal(state(r).failed,0);
 // A station answering only a third of the requests.
 const bad=runtime({fetch:async url=>{const x=Number(url.split('/').at(-2));if(x%3!==0)return new Response('',{status:500});}});
 call(bad,NEAR,null);enable(bad);
 await drive(bad,ready(bad));
 assert.equal(state(bad).state,'ready');
 assert(state(bad).failed*2>state(bad).completed);
 assert.equal(bad.read('precacheAreaDone(precacheAreaAnchors().key)'),false,'not remembered as cached');
 const stored=JSON.parse([...bad.store].find(([k])=>k.startsWith('gs26_map_area_v1:'))?.[1]||'{}');
 assert(!stored.progress,'starts over next time');
 // Tiles the station does not have are not failures.
 const sparse=runtime({fetch:async url=>{const z=Number(url.split('/').at(-3));if(z>=10)return new Response(null,{status:204});}});
 call(sparse,NEAR,null);enable(sparse);await drive(sparse,ready(sparse));
 assert.equal(state(sparse).failed,0);
 assert(sparse.read('precacheAreaDone(precacheAreaAnchors().key)'));
});
test('the pre-cache skips on data saver, and waits while the map is open',async()=>{
 const r=runtime();r.context.navigator.connection={saveData:true};call(r,NEAR,null);enable(r);
 await drive(r,()=>state(r).state==='skipped',200);
 assert.equal(state(r).state,'skipped');
 assert.equal(gets(r).length,0);
 assert(![...r.store.keys()].some(k=>k.startsWith('gs26_map_precache_v1:')||k.startsWith('gs26_map_area_v1:')),'tried again next time');
 // The map tab is on screen: the opening view is left to the map and the
 // area waits, with no requests, timers or layout reads, until it is left.
 const visible=runtime();call(visible,NEAR,null);enable(visible);
 let layoutReads=0;vm.runInContext('isGroundMapVisibleForPrefetch',visible.context);
 visible.context.__countRead=()=>{layoutReads++;return true};
 vm.runInContext('isGroundMapVisibleForPrefetch=()=>__countRead();setGroundMapRuntimeActive(true)',visible.context);
 await drive(visible,()=>state(visible).state==='paused',400);
 assert.equal(state(visible).detail,'the map is open');
 assert.equal(state(visible).phase,'area');
 assert.equal(gets(visible).length,0,'nothing fetched while the map is open');
 assert.equal(visible.timers.length,0,'nothing scheduled while the map is open');
 call(visible,NEAR,null);call(visible,NEAR,null);
 assert.equal(visible.timers.length,0,'new fixes do not restart it');
 assert.equal(layoutReads,0,'the map tab state needs no layout read');
 vm.runInContext('setGroundMapRuntimeActive(false)',visible.context);
 await drive(visible,ready(visible));
 assert.equal(state(visible).phase,'area');
 assert.equal(new Set(gets(visible)).size,1152,'the area is cached once the map is left');
 assert(![...visible.store.keys()].some(k=>k.startsWith('gs26_map_precache_v1:')),'the opening view was left to the map');
});
test('opening the map in the middle of the area pauses it; leaving resumes where it was',async()=>{
 const r=runtime();call(r,NEAR,null);enable(r);
 await drive(r,()=>state(r).phase==='area'&&state(r).completed>=100,20000,true);
 vm.runInContext('setGroundMapRuntimeActive(true)',r.context);
 await drive(r,()=>state(r).state==='paused',200);
 assert.equal(state(r).detail,'the map is open');
 const index=r.read('precacheRun.index'),before=gets(r).length;
 for(let i=0;i<20;i++)await new Promise(resolve=>setImmediate(resolve));
 assert.equal(gets(r).length,before);assert.equal(r.timers.length,0);
 vm.runInContext('setGroundMapRuntimeActive(false)',r.context);
 await drive(r,ready(r));
 assert.equal(state(r).state,'ready');
 assert.equal(r.read('precacheAreaDone(precacheAreaAnchors().key)'),true);
 assert(index>=100);
});
test('low battery pauses until charging; the switch off runs nothing',async()=>{
 const listeners={};
 const battery={charging:false,level:0.1,addEventListener:(t,f)=>{(listeners[t]||=[]).push(f)},removeEventListener:(t,f)=>{listeners[t]=(listeners[t]||[]).filter(x=>x!==f)}};
 const r=runtime();r.context.navigator.getBattery=async()=>battery;call(r,NEAR,null);enable(r);await settle();
 await drive(r,()=>state(r).state==='paused',200);
 assert.equal(state(r).detail,'the battery is low');
 assert.equal(r.timers.length,0);assert.equal(gets(r).length,0);
 battery.charging=true;for(const f of [...(listeners.chargingchange||[])])f();
 await drive(r,ready(r));assert.equal(state(r).state,'ready');
 const off=runtime();call(off,NEAR,null);
 vm.runInContext(enabledRaw.replaceAll('{enabled}','false').replaceAll('{{','{').replaceAll('}}','}'),off.context);
 vm.runInContext('window.localStorage.setItem("gs_map_prefetch_enabled","off");scheduleHighResTilePrefetch()',off.context);
 await drive(off,()=>true,200);
 assert.equal(gets(off).length,0);assert.equal(off.read('precacheStartTimer'),null);
});
test('the Dashboard caller keeps the station highest zoom',()=>{
 const r=runtime();r.context.window.__gs26_max_native_zoom=16;call(r,NEAR,null);
 assert.equal(r.read('window.__gs26_max_native_zoom'),16,'null is not zoom 0');
 assert.equal(r.read('effectivePrefetchMaxNativeZoom(effectivePrefetchTilesUrl())'),16);
 assert.equal(r.read('buildPrecacheAreaPlan().coords.at(-1).z'),16,'the area reaches the highest zoom');
});
test('an area larger than the cache budget is not downloaded and shows budget low',async()=>{
 const r=runtime();r.context.window.__gs26_cache_budget_bytes=1024*1024;call(r,NEAR,null,'20000');enable(r);
 const opening=r.read('buildPrecachePlan()');
 assert.equal(r.read('buildPrecacheAreaPlan().tooLarge===true'),true);
 await drive(r,()=>state(r).state==='budget-low');
 assert.equal(state(r).state,'budget-low');
 assert.equal(new Set(gets(r)).size,opening.coords.length,'only the opening view');
 call(r,NEAR,null,'20000');await drive(r,()=>true,50);
 assert.equal(state(r).state,'budget-low','stays until the next start');
});
test('native apps without the Cache API cache through the app tile handler',async()=>{
 const r=runtime({noCaches:true,protocol:'dioxus:'});
 vm.runInContext("setGroundMapStationLink(true,'https://pad.test')",r.context);
 call(r,NEAR,null,'1609.344','gs26://local/tiles/{z}/{x}/{y}.jpg');enable(r);
 assert(r.read('precacheAreaAnchors().key').includes('https://pad.test'),'the station keys the plan (the tile URL is the same for every station)');
 await drive(r,ready(r));
 assert.equal(state(r).state,'ready');
 assert(gets(r).length>=1152,'every tile requested from the native handler, which stores it on disk');
 assert(gets(r).every(url=>url.startsWith('gs26://local/tiles/')));
});
test('with the station away the map reads cached tiles even right after startup',async()=>{
 const cache=new Map();
 const r=runtime({cache,fetch:async()=>{throw new TypeError('Failed to fetch')}});
 let handler=null;
 r.context.window.maplibregl={Map:function(){},addProtocol:(name,fn)=>{handler=fn}};
 vm.runInContext("currentTilesUrl='http://station.test/tiles/{z}/{x}/{y}.jpg';ensureMapProtocolOnce();mapInitStartedAtMs=Date.now()",r.context);
 const cacheName=r.read("tileCacheName(currentTilesUrl)");
 const tile=new Uint8Array([0xff,0xd8,0xff,1,2,3]);
 cache.set('http://station.test/tiles/12/2048/2048.jpg',{body:tile.buffer,headers:[['content-type','image/jpeg']]});
 assert(r.read('shouldBypassPersistentTileCacheRead()'),'inside the startup window');
 const bytes=x=>[...new Uint8Array(x.data)];
 // The station dropped while the page was open: a failed fetch falls back to the cache.
 let answer=await handler({url:'gs26map://tiles/12/2048/2048.jpg'});
 assert.deepEqual(bytes(answer),[...tile]);
 // Known disconnected: the cache is read first.
 vm.runInContext("tileMemoryCache.clear();tileMissingCache.clear();setGroundMapStationLink(false,'http://station.test')",r.context);
 const before=r.requests.length;
 answer=await handler({url:'gs26map://tiles/12/2048/2048.jpg'});
 assert.deepEqual(bytes(answer),[...tile]);
 assert.equal(r.requests.length,before,'no request to the absent station');
 void cacheName;
});
test('the map serves cached tiles first while the station is up; only a miss is fetched',async()=>{
 const cache=new Map();
 const r=runtime({cache});
 let handler=null;
 r.context.window.maplibregl={Map:function(){},addProtocol:(name,fn)=>{handler=fn}};
 vm.runInContext("setGroundMapStationLink(true,'http://station.test');currentTilesUrl='http://station.test/tiles/{z}/{x}/{y}.jpg';ensureMapProtocolOnce();mapInitStartedAtMs=Date.now()",r.context);
 const tile=new Uint8Array([0xff,0xd8,0xff,7,7,7]);
 cache.set('http://station.test/tiles/12/2048/2048.jpg',{body:tile.buffer,headers:[['content-type','image/jpeg']]});
 assert(r.read('shouldBypassPersistentTileCacheRead()'),'even in the first seconds after start-up');
 const answer=await handler({url:'gs26map://tiles/12/2048/2048.jpg'});
 assert.deepEqual([...new Uint8Array(answer.data)],[...tile]);
 assert.equal(r.requests.length,0,'a cached tile costs the station nothing');
 const miss=await handler({url:'gs26map://tiles/12/2049/2048.jpg'});
 assert.deepEqual(gets(r),['http://station.test/tiles/12/2049/2048.jpg'],'a miss is fetched from the station');
 assert.equal(new Uint8Array(miss.data)[0],137,'and shown');
 await settle();
 const stored=cache.get('http://station.test/tiles/12/2049/2048.jpg');
 assert(stored,'and cached');
 assert(Number(new Map(stored.headers.map(([k,v])=>[k.toLowerCase(),v])).get('x-gs26-cached-at'))>0,'stamped with its fetch time');
});
test('the pre-cache refreshes old cached tiles while the station is up and keeps fresh ones',async()=>{
 const cache=new Map();
 const r=runtime({cache});
 vm.runInContext("setGroundMapStationLink(true,'http://station.test')",r.context);
 const png=r.context.png;
 const old=String(Date.now()-8*24*3600*1000),fresh=String(Date.now()-3600*1000);
 const urlFresh='http://station.test/tiles/12/2048/2048.jpg',urlOld='http://station.test/tiles/12/2047/2048.jpg';
 cache.set(urlFresh,{body:png,headers:[['content-type','image/png'],['x-gs26-cached-at',fresh]]});
 cache.set(urlOld,{body:png,headers:[['content-type','image/png'],['x-gs26-cached-at',old]]});
 const cacheName=r.read("tileCacheName('http://station.test/tiles/{z}/{x}/{y}.jpg')");
 r.context.__name=cacheName;
 await vm.runInContext(`Promise.all([prefetchTileToPersistentCache(__name,'${urlFresh}'),prefetchTileToPersistentCache(__name,'${urlOld}')])`,r.context);
 assert.deepEqual(gets(r),[urlOld],'only the old tile is fetched again');
 const restamped=Number(new Map(cache.get(urlOld).headers.map(([k,v])=>[k.toLowerCase(),v])).get('x-gs26-cached-at'));
 assert(Date.now()-restamped<60000,'and stored fresh');
 // With the station away an old tile is kept, not fetched.
 cache.set(urlOld,{body:png,headers:[['content-type','image/png'],['x-gs26-cached-at',old]]});
 vm.runInContext("setGroundMapStationLink(false,'http://station.test')",r.context);
 await vm.runInContext(`prefetchTileToPersistentCache(__name,'${urlOld}')`,r.context);
 assert.equal(gets(r).length,1);
});
test('a tile the station made up from a coarser one is shown but never kept',async()=>{
 // The station cuts and scales an ancestor where it has no tile yet (a download running):
 // kept, it stood in for the real tile after the download (an olive 3D ground, roofs lost in it).
 const cache=new Map();let made=true;
 const r=runtime({cache,fetch:async()=>new Response(r.context.png,{headers:{'Content-Type':'image/png','x-gs26-tile-source':made?'fallback:12':'exact'}})});
 vm.runInContext("setGroundMapStationLink(true,'http://station.test');currentTilesUrl='http://station.test/tiles/{z}/{x}/{y}.jpg'",r.context);
 const url='http://station.test/tiles/17/1/1.jpg',name=r.read("tileCacheName('http://station.test/tiles/{z}/{x}/{y}.jpg')");
 r.context.__name=name;
 assert(name.startsWith('gs26-tiles-v3:'),'a new store: older ones may hold made-up tiles and are swept');
 const shown=await vm.runInContext(`fetchAndCacheTileArrayBuffer(__name,'${url}',{skipCacheLookup:true})`,r.context);
 assert(shown&&shown.byteLength>0,'shown');
 await vm.runInContext(`prefetchTileToPersistentCache(__name,'${url}')`,r.context);
 await vm.runInContext(`fetchAndCacheTileArrayBuffer(__name,'${url}')`,r.context);
 await settle();
 assert.equal(cache.size,0,'not stored');
 assert.equal(r.read(`!!readTileMemoryCache(__name,'${url}')`),false,'not kept in memory either');
 const asked=gets(r).length;
 made=false;
 await vm.runInContext(`fetchAndCacheTileArrayBuffer(__name,'${url}',{skipCacheLookup:true})`,r.context);
 await settle();
 assert.equal(gets(r).length,asked+1,'asked again');
 assert(cache.has(url),'the real tile is kept');
 // An iOS WebView (no Cache API): the memory cache keeps no made-up tile either.
 const n=runtime({noCaches:true,protocol:'dioxus:',fetch:async()=>new Response(n.context.png,{headers:{'Content-Type':'image/png','x-gs26-tile-source':'fallback:9'}})});
 await vm.runInContext("fetchAndCacheTileArrayBuffer('n','gs26://local/tiles/17/1/1.jpg')",n.context);
 await vm.runInContext("fetchAndCacheTileArrayBuffer('n','gs26://local/tiles/17/1/1.jpg')",n.context);
 assert.equal(gets(n).length,2);
});
test('native apps refresh an old disk copy through the tile handler',async()=>{
 const old=String(Date.now()-8*24*3600*1000);
 const r=runtime({noCaches:true,protocol:'dioxus:',fetch:async url=>url.includes('refresh=1')?null:new Response(r.context.png,{headers:{'Content-Type':'image/png','x-gs26-cached-at':old}})});
 vm.runInContext("setGroundMapStationLink(true,'https://pad.test')",r.context);
 await vm.runInContext("prefetchTileToPersistentCache('n','gs26://local/tiles/12/1/1.jpg')",r.context);
 assert.deepEqual(gets(r),['gs26://local/tiles/12/1/1.jpg','gs26://local/tiles/12/1/1.jpg?refresh=1']);
 const fresh=runtime({noCaches:true,protocol:'dioxus:',fetch:async()=>new Response(fresh.context.png,{headers:{'Content-Type':'image/png','x-gs26-cached-at':String(Date.now())}})});
 await vm.runInContext("prefetchTileToPersistentCache('n','gs26://local/tiles/12/1/1.jpg')",fresh.context);
 assert.equal(gets(fresh).length,1,'a fresh disk copy is not fetched again');
});
test('Prefetch Map Tiles still caches the whole configured radius (1152 tiles)',async()=>{
 const r=runtime();call(r,NEAR,null);enable(r);
 vm.runInContext('prefetchGroundMapTilesNow()',r.context);
 // The pre-cache started by the fix is replaced by the explicit download.
 assert.equal(r.read('precacheStartTimer'),null);
 const pending=await drive(r,()=>r.read('tilePrefetchState.state')==='ready'&&r.read('tilePrefetchState.completed')===1152);
 assert.equal(pending.size,0);
 assert.equal(r.read('tilePrefetchState.completed'),1152);
 assert.equal(r.read('tilePrefetchState.failed'),0);
 const unique=new Set(r.requests.filter(x=>x.method==='GET').map(x=>x.url));
 assert.equal(unique.size,1152,'all original plan URLs actually reach the local fetch boundary');
 assert(r.delays.filter(ms=>ms===0).length<=1,'only the start is immediate; no zero-delay yield per tile with the map off screen');
 assert(r.read('precacheAreaDone(precacheAreaAnchors().key)'),'the automatic pre-cache need not download this area again');
});
test('tile work asks whether the map shows without a layout read per tile',()=>{
 // Each tile yields through isGroundMapVisibleForPrefetch several times; reading the map's
 // clientWidth there forced a style pass each time the page had changed (with the 3D view
 // over the map, every frame). The size comes from a ResizeObserver instead.
 const r=runtime();let reads=0,observed=null;
 r.context.ResizeObserver=class{constructor(cb){this.cb=cb}observe(el){observed=this}disconnect(){}};
 r.context.__container={get clientWidth(){reads++;return 800},get clientHeight(){reads++;return 600}};
 vm.runInContext('groundMap={getContainer:()=>__container}',r.context);
 for(let i=0;i<50;i++)assert.equal(vm.runInContext('isGroundMapVisibleForPrefetch()',r.context),true);
 assert.equal(reads,2,'one read when the container is first seen');
 observed.cb([{contentRect:{width:0,height:0}}]);
 assert.equal(vm.runInContext('isGroundMapVisibleForPrefetch()',r.context),false,'a hidden map (0 x 0) is not showing');
 observed.cb([{contentRect:{width:390,height:700}}]);
 assert.equal(vm.runInContext('isGroundMapVisibleForPrefetch()',r.context),true);
 assert.equal(reads,2,'no further layout reads');
});

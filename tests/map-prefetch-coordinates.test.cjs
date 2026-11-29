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
function runtime(){
 const requests=[],timers=[],delays=[],cache=new Map(),store=new Map(),docListeners={};
 const document={visibilityState:'visible',getElementById(){return null},addEventListener(type,fn){(docListeners[type]||=[]).push(fn)},removeEventListener(type,fn){docListeners[type]=(docListeners[type]||[]).filter(f=>f!==fn)}};
 const localStorage={getItem:key=>store.has(key)?store.get(key):null,setItem:(key,value)=>store.set(key,String(value)),removeItem:key=>store.delete(key),key:i=>[...store.keys()][i]??null,get length(){return store.size}};
 const context=vm.createContext({window:{location:{protocol:'http:'},innerWidth:1280,innerHeight:900,addEventListener(){},localStorage,requestIdleCallback:fn=>{timers.push(fn);return timers.length},cancelIdleCallback(){}},document,navigator:{},console,URL,Headers,Response,Uint8Array,ArrayBuffer,performance,
  caches:{open:async()=>({match:async key=>{const hit=cache.get(key);return hit?new Response(hit.body,{headers:hit.headers}):undefined},put:async(key,value)=>cache.set(key,{body:await value.arrayBuffer(),headers:[...value.headers]}),keys:async()=>[]}),keys:async()=>[]},
  setTimeout:(fn,ms)=>{delays.push(Number(ms)||0);timers.push(fn);return timers.length},clearTimeout(){},setInterval(){return 1},clearInterval(){},requestAnimationFrame:fn=>{timers.push(fn);return timers.length},
  fetch:async(url,options)=>{requests.push({url,method:options?.method||'GET'});return new Response(context.png,{headers:{'Content-Type':'image/png','Content-Length':String(context.png.byteLength)}})},
 });
 context.window.fetch=context.fetch;context.window.caches=context.caches;
 vm.runInContext(source,context);context.png=vm.runInContext('transparentTileFallbackArrayBuffer()',context);
 const read=code=>JSON.parse(vm.runInContext('JSON.stringify('+code+')',context));
 const setHidden=hidden=>{document.visibilityState=hidden?'hidden':'visible';for(const fn of [...(docListeners.visibilitychange||[])])fn({type:'visibilitychange'});};
 return{context,requests,timers,delays,store,read,setHidden};
}
function call(r,rocket,ground){
 const coord=values=>values===null?['null','null']:values.map(v=>JSON.stringify(v));
 const [rocket_lat,rocket_lon]=coord(rocket),[user_lat,user_lon]=coord(ground);
 const replacements={user_radius:'1609.344',rocket_radius:'1609.344',tiles_js:JSON.stringify('http://station.test/tiles/{z}/{x}/{y}.jpg'),rocket_lat,rocket_lon,user_lat,user_lon};
 let js=raw;for(const[key,value]of Object.entries(replacements))js=js.replaceAll('{'+key+'}',value);
 js=js.replaceAll('{{','{').replaceAll('}}','}');
 vm.runInContext(js,r.context);
}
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
test('real numeric Null Island remains a valid rocket and ground location',()=>{
 const r=runtime();call(r,[0,0],[0,0]);
 assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),[[0,0],[0,0]]);
 const plan=r.read('buildHighResPrefetchPlan()');assert.equal(plan.coords.length,1152);
 const expected=[];for(let z=12;z>=5;z--){const middle=2**(z-1);for(let x=middle-6;x<=middle+5;x++)for(let y=middle-6;y<=middle+5;y++)expected.push({x,y,z});}
 assert.deepEqual(plan.coords,expected,'exact original1152tile order and5tilebuffer');
 assert.equal(r.read('HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES'),5);
 assert.notEqual(r.read('precacheStartTimer'),null,'the automatic pre-cache is queued');
});
test('later real rocket-only or ground-only fix starts normal prefetch',async()=>{
 for(const which of ['rocket','ground']){
  const r=runtime();call(r,null,null);await settle();assert.equal(r.requests.length,0);
  call(r,which==='rocket'?[0,0]:null,which==='ground'?[0,0]:null);
  assert.equal(r.read('buildHighResPrefetchPlan().coords.length'),1152);
  assert.notEqual(r.read('precacheStartTimer'),null,'valid later source queues the pre-cache');
  assert.deepEqual(r.read('[prefetchRocketLatLng,prefetchUserLatLng]'),which==='rocket'?[[0,0],null]:[null,[0,0]]);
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
 assert.equal(r.read('isUsableLatLng(0,0)'),true);assert.equal(r.read('isUsableUserLatLng(0,0)'),true);
 const storageKey=r.read('MAP_STATE_STORAGE_KEY');let reads=0,stored={userLat:null,userLon:null};
 r.context.window.localStorage.getItem=key=>{if(key!==storageKey)return null;reads++;return JSON.stringify(stored)};
 vm.runInContext('loadPersistedMapState()',r.context);
 assert.equal(reads,1,'actual current persisted-state key was read');
 assert.equal(r.read('lastUserLatLng'),null);
 stored={userLat:0,userLon:0};vm.runInContext('loadPersistedMapState()',r.context);
 assert.equal(reads,2);assert.deepEqual(r.read('lastUserLatLng'),[0,0],'real persisted numeric zero remains usable');
});
// Runs every queued timer/idle callback until the job settles.
async function drive(r,until,steps=20000){
 const pending=new Set();let error;
 for(let step=0;step<steps;step++){
  for(const callback of r.timers.splice(0)){
   const returned=callback();if(returned?.then){const tracked=returned.catch(e=>{error=e}).finally(()=>pending.delete(tracked));pending.add(tracked);}
  }
  await new Promise(resolve=>setImmediate(resolve));
  if(error)throw error;
  if(until() && pending.size===0 && r.timers.length===0)break;
 }
 return pending;
}
const enable=r=>vm.runInContext(enabledRaw.replaceAll('{enabled}','true').replaceAll('{{','{').replaceAll('}}','}'),r.context);
test('the automatic pre-cache is bounded, paced and remembered',async()=>{
 const r=runtime();call(r,[0,0],null);enable(r);
 const plan=r.read('buildPrecachePlan()');
 assert(plan.coords.length>0&&plan.coords.length<=r.read('PRECACHE_MAX_TILES'),String(plan.coords.length));
 assert(plan.coords.length<1152,'far less than the whole download radius');
 const pending=await drive(r,()=>r.read('tilePrefetchState.state')==='ready');
 assert.equal(r.read('tilePrefetchState.state'),'ready',JSON.stringify(r.read('tilePrefetchState')));
 assert.equal(pending.size,0);
 assert.equal(r.read('tilePrefetchState.completed'),plan.coords.length);
 const unique=new Set(r.requests.filter(x=>x.method==='GET').map(x=>x.url));
 assert.equal(unique.size,plan.coords.length,'each planned tile fetched once');
 const batches=Math.ceil(plan.coords.length/r.read('PRECACHE_CONCURRENCY'));
 assert(r.delays.filter(ms=>ms===r.read('PRECACHE_BATCH_GAP_MS')).length>=batches-1,'a real gap between batches');
 assert(!r.delays.includes(0),'no zero-delay timer loop: '+JSON.stringify(r.delays.slice(0,20)));
 assert.equal(r.read('autoHighResPrefetchCompleted'),true);
 assert([...r.store.keys()].some(k=>k.startsWith('gs26_map_precache_v1:')),'completion remembered per tile source');
 // A later page load with the same station and view does nothing.
 const again=runtime();for(const [k,v] of r.store)again.store.set(k,v);call(again,[0,0],null);enable(again);
 await drive(again,()=>true,50);
 assert.equal(again.read('tilePrefetchState.detail'),'already cached');
 assert.equal(again.requests.length,0,'a warm cache is not re-scanned');
 assert.equal(again.read('precacheStartTimer'),null);
});
test('the pre-cache waits while the page is hidden, with no timers',async()=>{
 const r=runtime();call(r,[0,0],null);enable(r);
 r.setHidden(true);
 await drive(r,()=>r.read('tilePrefetchState.state')==='paused',200);
 assert.equal(r.read('tilePrefetchState.state'),'paused');
 assert.equal(r.timers.length,0,'nothing scheduled while hidden');
 const fetched=r.requests.length;
 for(let i=0;i<20;i++)await new Promise(resolve=>setImmediate(resolve));
 assert.equal(r.requests.length,fetched);
 r.setHidden(false);
 await drive(r,()=>r.read('tilePrefetchState.state')==='ready');
 assert.equal(r.read('tilePrefetchState.state'),'ready');
});
test('the pre-cache skips on data saver and stays off for the map itself',async()=>{
 const r=runtime();r.context.navigator.connection={saveData:true};call(r,[0,0],null);enable(r);
 await drive(r,()=>r.read('tilePrefetchState.state')==='skipped',200);
 assert.equal(r.read('tilePrefetchState.state'),'skipped');
 assert.equal(r.requests.filter(x=>x.method==='GET').length,0);
 assert(![...r.store.keys()].some(k=>k.startsWith('gs26_map_precache_v1:')),'tried again next time');
 const visible=runtime();call(visible,[0,0],null);enable(visible);
 vm.runInContext('isGroundMapVisibleForPrefetch=()=>true',visible.context);
 await drive(visible,()=>visible.read('tilePrefetchState.detail')==='the map is open',200);
 assert.equal(visible.read('tilePrefetchState.detail'),'the map is open');
 assert.equal(visible.requests.filter(x=>x.method==='GET').length,0,'MapLibre loads what it shows');
});
test('Prefetch Map Tiles still caches the whole configured radius (1152 tiles)',async()=>{
 const r=runtime();call(r,[0,0],null);enable(r);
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
});

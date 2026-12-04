// The map tile pre-cache caches the whole area on the first start, and the map
// shows those tiles from the cache after the station stops answering, in a
// fresh page (an app restart) and inside the startup window that otherwise
// asks the network first. Synthetic tiles only; no station is contacted.
// (The web build keeps tiles in IndexedDB: tileStorage(), static/ground_map/01_tile_cache.js.)
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui=process.env.FRONTEND_ROOT || new URL('..',import.meta.url).pathname;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY || (process.platform==='darwin'?'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome':undefined),args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const runtime=(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(d+'/'+f,'utf8')).join(''))(ui+'/static/ground_map');
const TILES='http://warm.localhost/tiles/{z}/{x}/{y}.jpg';
const [LAT,LON]=[43,-80];
try {
 const context=await browser.newContext();
 let stationUp=true;const served=new Set();let refused=0,tileRequests=0;
 let png=null;
 await context.route('http://warm.localhost/**',async route=>{
  const url=route.request().url();
  if(url.includes('/tiles/')){
   tileRequests++;
   if(!stationUp){refused++;await route.abort('connectionrefused');return;}
   served.add(url);await route.fulfill({contentType:'image/png',body:png});
  } else await route.fulfill({contentType:'text/html',body:'<!doctype html><div id="ground-map" style="width:800px;height:600px"></div>'});
 });
 const open=async()=>{
  const page=await context.newPage();
  await page.goto('http://warm.localhost/');
  if(!png)png=Buffer.from(await page.evaluate(()=>{const c=document.createElement('canvas');c.width=c.height=256;const ctx=c.getContext('2d');ctx.fillStyle='rgb(23,118,73)';ctx.fillRect(0,0,256,256);return c.toDataURL().split(',')[1];}),'base64');
  await page.addScriptTag({path:ui+'/static/vendor/maplibre-gl/maplibre-gl.js'});
  // The pre-cache's real gaps (250 ms per 2 tiles, 12 s startup delay on the
  // web) shortened so the test takes seconds; the pacing itself is covered
  // by tests/map-prefetch-coordinates.test.cjs.
  await page.evaluate(()=>{const real=window.setTimeout.bind(window);window.setTimeout=(fn,ms,...rest)=>real(fn,ms===250||ms===12000?2:ms,...rest);});
  await page.addScriptTag({content:runtime});
  return page;
 };

 // First start: the station answers and the whole area is cached.
 const first=await open();
 await first.evaluate(({TILES,LAT,LON})=>{
  currentMinZoom=11;
  window.__gs26_prefetch_user_radius_m=100;window.__gs26_prefetch_rocket_radius_m=100;
  setGroundMapStationLink(true,'http://warm.localhost');
  setGroundMapPrefetchContext(TILES,null,LAT,LON,null,null);
 },{TILES,LAT,LON});
 await first.waitForFunction(()=>{const s=window.__gs26_ground_map_cache_state||{};return s.state==='ready'&&s.phase==='area';},null,{timeout:120000,polling:250});
 const area=await first.evaluate(()=>({key:precacheAreaAnchors().key,tiles:buildPrecacheAreaPlan().coords.length,done:precacheAreaDone(precacheAreaAnchors().key)}));
 assert(area.done,'the area is remembered as cached');
 assert(area.tiles>=200,`area tiles ${area.tiles}`);
 const cached=await first.evaluate(async TILES=>(await (await tileStorage().open(tileCacheName(TILES))).keys()).length,TILES);
 assert(cached>=area.tiles,`cached ${cached} of ${area.tiles}`);
 console.log(`first start: ${served.size} tiles fetched, ${cached} cached`);
 await first.close();

 // A fresh page (an app restart) opens the map at the pad: every tile comes
 // from the cache, with the station up (cache first: no request, an instant
 // paint) and after it stops answering, reported or not yet noticed.
 for(const mode of ['station up','station down, link reported','station down, not yet noticed']){
  stationUp=mode==='station up';
  const linkReported=mode!=='station down, not yet noticed';
  const requestsBefore=tileRequests;
  const page=await open();
  const remembered=await page.evaluate(({TILES,LAT,LON,linkReported,stationUp})=>{
   currentMinZoom=11;
   window.__gs26_prefetch_user_radius_m=100;window.__gs26_prefetch_rocket_radius_m=100;
   if(linkReported)setGroundMapStationLink(stationUp,'http://warm.localhost');else window.__gs26_station_key='http://warm.localhost';
   currentTilesUrl=TILES;ensureMapProtocolOnce();mapInitStartedAtMs=Date.now();
   // MapLibre draws 256 px raster tiles one zoom level up: z12 tiles at zoom 11.
   groundMap=new maplibregl.Map({container:'ground-map',center:[LON,LAT],zoom:11,minZoom:10,canvasContextAttributes:{preserveDrawingBuffer:true},style:makeMapStyle(currentTilesUrl,12)});
   window.errors=[];groundMap.on('error',e=>errors.push(e.error.message));
   setGroundMapPrefetchContext(TILES,null,LAT,LON,null,null);
   return precacheAreaDone(precacheAreaAnchors().key);
  },{TILES,LAT,LON,linkReported,stationUp});
  assert(remembered,'a later start remembers the area');
  await page.waitForFunction(()=>groundMap.loaded()&&groundMap.areTilesLoaded(),null,{timeout:20000,polling:200});
  const startup=await page.evaluate(()=>shouldBypassPersistentTileCacheRead());
  const pixel=await page.evaluate(()=>{const c=document.createElement('canvas');c.width=c.height=1;const ctx=c.getContext('2d');const gl=groundMap.getCanvas();ctx.drawImage(gl,gl.width/2,gl.height/2,1,1,0,0,1,1);return [...ctx.getImageData(0,0,1,1).data];});
  for(let i=0;i<4;i++)assert(Math.abs(pixel[i]-[23,118,73,255][i])<3,`cached tile pixel ${pixel} (${mode})`);
  assert.deepEqual(await page.evaluate(()=>errors),[]);
  const state=await page.evaluate(()=>({...window.__gs26_ground_map_cache_state}));
  assert.notEqual(state.state,'warming','nothing to download again');
  assert.equal(tileRequests-requestsBefore,0,`${mode}: cached tiles are not requested from the station`);
  console.log(`${mode}: map painted from the cache${startup?' within the startup window':''} with no tile request`);
  await page.close();
 }
 console.log('PASS: the pre-cache keeps the area warm and the map uses it without the station');
} finally {await browser.close();}

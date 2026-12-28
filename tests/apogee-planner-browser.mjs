// The apogee planner in a real browser at desktop and phone widths: the
// "Set as fill targets" button as the station gates it (permitted, no command
// permission, Actions disabled, refused above the N2 regulator and outside the
// Launch mass window, permitted with a warning), its confirmation (old → new,
// the warnings, the plan it came from), the band factor by factor, the
// landing zone and the OpenRocket check; then the plan's trajectory and 95 %
// landing zone drawn by the real static/ground_map/ and MapLibre. Data: the
// panel fragments rendered from fixtures by the Rust test below and the
// backend contract fixture of a stored flight plan (the planner flies every
// plan as one). Synthetic tiles; no station is contacted.
//
//   GS_APOGEE_PLANNER_PREVIEW_DIR=/tmp/ap cargo test --bin groundstation_frontend -- \
//     apogee_planner::tests::write_browser_preview_fragments
//   GS_APOGEE_PLANNER_PREVIEW_DIR=/tmp/ap GS_UI_ARTIFACTS=out/ PLAYWRIGHT_MODULE=… CHROME_BINARY=… \
//     node tests/apogee-planner-browser.mjs
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import zlib from 'node:zlib';
const dir=process.env.GS_APOGEE_PLANNER_PREVIEW_DIR;
if(!dir||!fs.existsSync(path.join(dir,'permitted.html'))){console.log('SKIP apogee-planner-browser: set GS_APOGEE_PLANNER_PREVIEW_DIR (see the header)');process.exit(77);}
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui=process.env.FRONTEND_ROOT || new URL('..',import.meta.url).pathname;
const artifacts=process.env.GS_UI_ARTIFACTS;
const fragment=name=>fs.readFileSync(path.join(dir,name),'utf8');
const plan=JSON.parse(fs.readFileSync(path.join(ui,'tests/fixtures/backend-contract/flight-plans/plan.json'),'utf8'));
const css=fs.readFileSync(path.join(ui,'src/design_system.css'),'utf8');
const page_html=body=>`<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><link rel="stylesheet" href="/maplibre-gl.css"><style>${css}
body{margin:0;background:#0b1220;color:#e2e8f0;font:14px system-ui,sans-serif}
.panel{max-width:1100px;margin:0 auto;padding:16px;box-sizing:border-box}
#ground-map{width:100%;height:100vh}</style></head><body>${body}</body></html>`;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
let failures=0;
const shot=async(page,name)=>{if(artifacts){fs.mkdirSync(artifacts,{recursive:true});await page.screenshot({path:path.join(artifacts,name+'.png'),fullPage:true});}};

// ------------------------------------------------------------ the button and its gate
const cases=[
 ['permitted',true,null],
 ['no-permission',false,/Command permission is required to set the fill targets/],
 ['actions-disabled',false,/enable Actions to change the fill targets/],
 ['above-regulator',false,/above the N2 regulator set pressure \(700 psi\)/],
 ['outside-window',false,/outside the 4\.00\.\.9\.00 kg Launch mass window/],
 ['warning',true,null],
];
for(const width of [1280,390]){
 for(const [name,enabled,reason] of cases){
  const page=await browser.newPage({viewport:{width,height:900}});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.setContent(page_html(`<div class="panel">${fragment(name+'.html')}</div>`));
  try{
   assert.deepEqual(errors,[]);
   const button=page.locator('button[data-apply]');
   assert.equal(await button.textContent(),'Set as fill targets…');
   assert.ok(await button.isVisible(),'the button is shown');
   assert.equal(await button.isEnabled(),enabled,`${name}: enabled=${enabled}`);
   const why=page.locator('[data-apply-disabled-reason]');
   if(reason){assert.match(await why.textContent(),reason);assert.ok(await why.isVisible());}
   else assert.equal(await why.count(),0,'no refusal shown');
   // What the operator decides with is on the page.
   assert.ok(await page.locator('[data-plan-sensitivity]').isVisible(),'band factor by factor');
   assert.equal(await page.locator('[data-plan-sensitivity] tbody tr').count(),4);
   assert.ok(await page.locator('button[data-show-landing-zone]').isVisible(),'landing zone on the map');
   assert.match(await page.locator('[data-plan="ok"]').textContent(),/Predicted landing.*95% zone 1280 × 420 m/);
   assert.match(await page.locator('[data-plan="ok"]').textContent(),/N2 1000 psi, N2O 750 psi/);
   // The plan's figures are key-value tiles: each value under its own label.
   const astray=await page.evaluate(()=>[...document.querySelectorAll('[data-plan] .gs-kv-tile')].flatMap(t=>{
     const l=t.querySelector(':scope>dt').getBoundingClientRect();
     return [...t.querySelectorAll(':scope>dd')].map(d=>d.getBoundingClientRect()).filter(v=>v.top+0.5<l.bottom||Math.abs(v.left-l.left)>1).map(()=>t.textContent);}));
   assert.deepEqual(astray,[],'every plan value under its label');
   assert.ok(await page.locator('[data-plan] .gs-kv-tile').count()>3,'the plan as key-value tiles');
   // Phone width: nothing wider than the screen.
   const overflow=await page.evaluate(()=>document.documentElement.scrollWidth-window.innerWidth);
   assert.ok(overflow<=1,`${name} at ${width}px overflows by ${overflow}px`);
   await shot(page,`apogee-planner-${name}-${width}`);
   console.log('PASS',name,width);
  }catch(e){failures++;console.error('FAIL',name,width,e.message);await shot(page,`apogee-planner-${name}-${width}-fail`);}
  await page.close();
 }
 // The confirmation: old → new, each warning, the plan it came from.
 const page=await browser.newPage({viewport:{width,height:900}});
 await page.setContent(page_html(fragment('confirm.html')));
 try{
  const text=await page.locator('body').textContent();
  assert.match(text,/Set this plan as the fill targets\?/);
  assert.match(text,/Nitrous fill mass target: 8\.00 kg → 6\.40 kg\./);
  assert.match(text,/Supercharge pressure target: 750 psi → 700 psi\./);
  assert.match(text,/Warning: The N2O regulator set pressure \(600 psi\)/);
  assert.match(text,/From: Plan plan-1/);
  assert.match(text,/The fill is not started/);
  for(const label of ['Set as fill targets','Cancel'])assert.ok(await page.getByRole('button',{name:label}).isVisible(),label);
  const overflow=await page.evaluate(()=>document.documentElement.scrollWidth-window.innerWidth);
  assert.ok(overflow<=1,`confirmation at ${width}px overflows by ${overflow}px`);
  await shot(page,`apogee-planner-confirm-${width}`);
  console.log('PASS confirm',width);
 }catch(e){failures++;console.error('FAIL confirm',width,e.message);}
 await page.close();
}

// ------------------------------------------------------------ the plan's trajectory and landing zone on the map
function crc32(buf){let c=~0;for(const b of buf){c^=b;for(let k=0;k<8;k++)c=(c>>>1)^(0xedb88320&-(c&1));}return ~c>>>0;}
function chunk(type,data){const len=Buffer.alloc(4);len.writeUInt32BE(data.length);const td=Buffer.concat([Buffer.from(type),data]);const crc=Buffer.alloc(4);crc.writeUInt32BE(crc32(td));return Buffer.concat([len,td,crc]);}
function tilePng(x,y){
 const raw=Buffer.alloc(256*(1+256*3));
 for(let r=0;r<256;r++){raw[r*769]=0;for(let c=0;c<256;c++){const o=r*769+1+c*3;const base=[118+(x%3)*8,112+(y%3)*8,86];for(let k=0;k<3;k++)raw[o+k]=base[k]+((r*7+c*13)%11);}}
 const ihdr=Buffer.alloc(13);ihdr.writeUInt32BE(256,0);ihdr.writeUInt32BE(256,4);ihdr[8]=8;ihdr[9]=2;
 return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',ihdr),chunk('IDAT',zlib.deflateSync(raw)),chunk('IEND',Buffer.alloc(0))]);
}
for(const [width,height] of [[1280,860],[390,844]]){
 const page=await browser.newPage({viewport:{width,height}});
 const errors=[];page.on('pageerror',e=>errors.push(String(e)));
 await page.route('http://station.test/**',route=>{
  const url=new URL(route.request().url());
  if(url.pathname.startsWith('/tiles/')){const [,x,y]=url.pathname.split('/').slice(2).map(v=>parseInt(v,10));
   return route.fulfill({status:200,contentType:'image/png',body:tilePng(x,y),headers:{'access-control-allow-origin':'*'}});}
  if(url.pathname==='/maplibre-gl.css')return route.fulfill({contentType:'text/css',body:fs.readFileSync(path.join(ui,'static/vendor/maplibre-gl/maplibre-gl.css'))});
  return route.fulfill({contentType:'text/html',body:page_html('<div id="ground-map"></div>')});
 });
 await page.goto('http://station.test/map');
 await page.addScriptTag({path:path.join(ui,'static/vendor/maplibre-gl/maplibre-gl.js')});
 await page.addScriptTag({content:(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(ui,'static/ground_map'))});
 await page.evaluate(({plan,width})=>{
  window.__gs26_tile_cache_enabled=false;window.__gs26_tile_cache_disabled=true;
  window.initGroundMap('http://station.test/tiles/{z}/{x}/{y}.png',plan.landing.lat_deg,plan.landing.lon_deg,width<600?12.6:13.4,18,'Rocket');
  window.setGroundMapOverlays('flight_plan',[plan.overlay]);
 },{plan,width});
 await page.waitForFunction(()=>{const m=window.__gs26_ground_map;const s=m?.getSource?.('gs26-map-overlays-source');return !!(s&&m.loaded&&m.isStyleLoaded());},null,{timeout:20000}).catch(()=>{});
 await page.waitForTimeout(2000);
 const result=await page.evaluate(()=>{
  const m=window.__gs26_ground_map;
  if(!m)return {error:window.__gs26_map_runtime_error||'no map'};
  const features=m.querySourceFeatures('gs26-map-overlays-source');
  return {overlays:(window.__gs26_map_overlays||[]).map(o=>o.kind),features:features.length,
   kinds:[...new Set(features.map(f=>f.geometry.type))],
   labels:[...document.querySelectorAll('.gs26-map-overlay-label')].map(e=>e.textContent)};
 });
 try{
  assert.deepEqual(errors,[]);
  assert.deepEqual(result.overlays,['flight_plan'],JSON.stringify(result));
  assert.ok(result.features>0,'the track and the zone are drawn');
  assert.ok(result.kinds.includes('LineString'),'the trajectory');
  assert.ok(result.kinds.includes('Polygon'),'the 95 % landing zone');
  assert.ok(result.labels.some(l=>/landing/i.test(l)),'the landing is labelled');
  const overflow=await page.evaluate(()=>document.documentElement.scrollWidth-window.innerWidth);
  assert.ok(overflow<=1,`map at ${width}px overflows by ${overflow}px`);
  await shot(page,`apogee-planner-map-${width}`);
  console.log('PASS map',width,JSON.stringify({features:result.features,labels:result.labels.length}));
 }catch(e){failures++;console.error('FAIL map',width,e.message,JSON.stringify(result));await shot(page,`apogee-planner-map-${width}-fail`);}
 await page.close();
}
await browser.close();
if(failures){console.error(`${failures} failure(s)`);process.exit(1);}
console.log('apogee-planner-browser: all passed');

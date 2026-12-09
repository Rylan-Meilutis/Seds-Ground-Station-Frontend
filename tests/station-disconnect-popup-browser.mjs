// The station-disconnected pop-up in the real web bundle, against the
// isolated navigation fixture (loopback only; no station, radio or command).
// The test drops the station socket and keeps it down, then lets it back.
// At 390x844 (phone) and 1280x800 (desktop):
// - the pop-up floats: the header and the page keep their place and height;
// - it minimizes to a chip ("Disconnected · retry N s") that stays visible and
//   expands again on a tap;
// - the minimize holds only for that disconnect: after reconnecting, a new
//   disconnect shows it expanded;
// - ABORT in the header is never covered (its centre hits ABORT itself), and
//   on the map the pop-up keeps the map's height and stays clear of the map
//   controls (view buttons, zoom, recenter, north).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=String.raw`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const overlap=(a,b)=>a&&b&&a.x<b.x+b.width-0.5&&b.x<a.x+a.width-0.5&&a.y<b.y+b.height-0.5&&b.y<a.y+a.height-0.5;
 const same=(a,b,what)=>{for(const k of ['x','y','width','height'])assert.ok(Math.abs(a[k]-b[k])<=1,what+' '+k+': '+a[k]+' vs '+b[k]);};
 for(const [width,height,phone] of [[390,844,true],[1280,800,false]]){
  const context=await browser.newContext({viewport:{width,height},isMobile:phone,hasTouch:phone});
  await context.addInitScript(({session,origin})=>{
   if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
   localStorage.setItem('navigation-style','sidebar');
   localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
  },{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  const sockets=new Set();let socketsDown=false;
  await context.routeWebSocket(url=>url.pathname==='/ws',s=>{if(socketsDown){s.close();return;}sockets.add(s);const beat=setInterval(()=>s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);s.onClose(()=>{clearInterval(beat);sockets.delete(s);});s.onMessage(()=>{});});
  const disconnect=()=>{socketsDown=true;for(const s of [...sockets]){sockets.delete(s);s.close();}};
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  const station=page.locator('[data-floating-notice="station"]');
  const expanded=page.locator('[data-floating-notice="station"][data-floating-state="expanded"]');
  const chip=page.locator('[data-floating-notice="station"][data-floating-state="minimized"]');
  const abort=page.locator('.gs26-header-row button:visible').filter({hasText:/ABORT/}).first();
  await abort.waitFor({timeout:30000});
  await station.waitFor({state:'detached',timeout:30000});
  const boxes=async()=>({header:await page.locator('.gs26-header-row').boundingBox(),content:await page.locator('.gs26-page-content').boundingBox()});
  const connected=await boxes();
  const abortClear=async(what)=>{
   const a=await abort.boundingBox(),n=await station.boundingBox();
   assert.ok(!overlap(a,n),what+': the pop-up covers ABORT');
   assert.ok(await abort.evaluate(e=>{const r=e.getBoundingClientRect(),hit=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return !!hit&&e.contains(hit);}),what+': ABORT is hit at its centre');
  };

  // 1. Disconnect: the pop-up floats; nothing moves.
  disconnect();
  await expanded.waitFor({timeout:30000});
  await expanded.getByText(/disconnected\. Reconnecting automatically; displayed data may be stale\./).waitFor();
  for(const name of ['Reconnect now'])assert.ok(await expanded.getByRole('button',{name,exact:true}).isVisible(),name);
  await expanded.locator('.gs26-floating-retry').waitFor();
  assert.equal(await expanded.getAttribute('role'),'alert');
  same((await boxes()).header,connected.header,'header');
  same((await boxes()).content,connected.content,'page content');
  assert.equal(await expanded.evaluate(e=>getComputedStyle(e.closest('.gs26-toast-dock')).position),'fixed');
  const popup=await expanded.boundingBox();
  assert.ok(popup.height<=height*0.5+1,'at most half the screen: '+popup.height);
  assert.ok(popup.x>=0&&popup.x+popup.width<=width+1,'inside the screen');
  await abortClear('expanded');
  if(artifacts)await page.screenshot({path:artifacts+'/station-disconnect-popup-'+width+'.png'});

  // 2. Minimize: a chip that stays visible; a tap expands it.
  await expanded.getByRole('button',{name:'Minimize Station connection'}).click();
  await chip.waitFor();
  assert.equal(await expanded.count(),0);
  await chip.getByText(/^Disconnected · (retry \d+ s|retrying)$/).waitFor();
  const small=await chip.boundingBox();
  assert.ok(small.height<=56&&small.width<=Math.min(width-24,320),'a small chip: '+JSON.stringify(small));
  assert.ok(small.y+small.height<=height&&small.x+small.width<=width,'the chip is on screen');
  same((await boxes()).content,connected.content,'page content (chip)');
  await abortClear('minimized');
  if(artifacts)await page.screenshot({path:artifacts+'/station-disconnect-chip-'+width+'.png'});
  await chip.click();
  await expanded.waitFor();
  await expanded.getByRole('button',{name:'Minimize Station connection'}).click();
  await chip.waitFor();
  // Still minimized a while later (the countdown redraws it).
  await page.waitForTimeout(1500);
  assert.equal(await chip.count(),1,'the minimize holds while the same disconnect lasts');

  // 3. Reconnect, then a new disconnect: expanded again.
  socketsDown=false;
  await station.waitFor({state:'detached',timeout:60000});
  disconnect();
  await expanded.waitFor({timeout:30000});
  assert.equal(await chip.count(),0,'a new disconnect shows expanded');

  // 4. On the map: the map keeps its height; no map control is covered.
  socketsDown=false;
  await station.waitFor({state:'detached',timeout:60000});
  if(phone){await page.locator('.gs26-mobile-sidebar-toggle').click();}
  const rail=page.locator('#gs26-sidebar-navigation');await rail.waitFor();
  await rail.locator('a').filter({hasText:/^\s*(Recovery )?Map\s*$/}).first().click();
  const stage=page.locator('.gs26-map-stage');await stage.waitFor({timeout:30000});
  await page.locator('.gs26-map-view-buttons').waitFor();
  await page.waitForTimeout(1500);
  const mapBefore=await stage.boundingBox();
  disconnect();
  await expanded.waitFor({timeout:30000});
  same(await stage.boundingBox(),mapBefore,'map area');
  const controls=page.locator('.gs26-map-view-buttons, .gs26-map-stage .maplibregl-ctrl-top-right .maplibregl-ctrl-group');
  assert.ok(await controls.count()>=1);
  const note=await expanded.boundingBox();
  for(const c of await controls.all()){const b=await c.boundingBox();assert.ok(!overlap(note,b),'the pop-up covers a map control at '+width);}
  await abortClear('map');
  if(artifacts)await page.screenshot({path:artifacts+'/station-disconnect-map-'+width+'.png'});
  await expanded.getByRole('button',{name:'Minimize Station connection'}).click();
  const chipBox=await chip.boundingBox();
  for(const c of await controls.all()){const b=await c.boundingBox();assert.ok(!overlap(chipBox,b),'the chip covers a map control at '+width);}
  assert.deepEqual(errors,[]);
  await context.close();
 }
 console.log('PASS station disconnected pop-up at 390x844 and 1280x800: floats with no layout height (header, page and map keep their boxes), minimizes to a "Disconnected · retry" chip and expands on a tap, re-expands on a new disconnect, never covers ABORT or the map controls');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

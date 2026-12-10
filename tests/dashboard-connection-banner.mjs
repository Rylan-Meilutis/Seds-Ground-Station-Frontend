// Floating notices (floating_notice.rs) with the production CSS, no backend
// or hardware: the station pop-up and the map's location pop-up float over
// the page in one stack, so the header, the page and the map keep their
// height; expanded or minimized they never cover each other, the toasts
// (same dock, above them), ABORT or the map controls (view buttons, zoom, recenter, north), at 320/390/844/1280.
// The real app's disconnect, minimize, expand and re-expand are in
// station-disconnect-popup-browser.mjs.
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const shell=fs.readFileSync('src/app_shell.rs','utf8');
const global=shell.match(/const GLOBAL_CSS: &str = r#"([\s\S]*?)"#;/)[1];
const mapChrome=fs.readFileSync('src/telemetry_dashboard/map/map_tab/header.rs','utf8').match(/const MAP_CHROME_CSS: &str = r#"([\s\S]*?)"#;/)[1];
const css=['page_layout/navigation_rail.css','controls.css','floating_notice.css'].map(name=>fs.readFileSync('src/telemetry_dashboard/'+name,'utf8')).join('\n');
const source=fs.readFileSync('src/telemetry_dashboard/dashboard_component.rs','utf8');
assert(source.includes('floating_notice::FloatingStack {'),'the station notice floats');
assert(source.includes('floating_notice::StationNotice {')&&source.includes('floating_notice::LocationNotice {'),'both notices share the stack');
assert(!source.includes('role:"alert", class:"gs26-connection-notice gs26-layout-notice"'),'no in-flow station banner');
const map=fs.readFileSync('src/telemetry_dashboard/map/map_tab.rs','utf8');
assert(!map.includes('"{warning_text}"'),'no location strip above the map');
assert(map.includes('warning: diagnostics_warning,'),'the location warning goes to the floating stack');
assert(!source.includes('recovery_marker::RecoveryMarker {}'),'recovery controls must not be global');
assert(!source.includes('recovery_status::RecoveryStatus {}'),'nominal recovery status must not occupy global header');
assert(source.includes('recovery_marker::RecoveryRuntime {}'),'background capability synchronization remains mounted');
assert(source.includes('"Change station"'),'native connection recovery retains a change-station action');
const actions=fs.readFileSync('src/telemetry_dashboard/actions/actions_tab.rs','utf8');
assert(actions.includes('super::recovery_marker::RecoveryMarker {}'),'recovery marker belongs in Actions');

const icon='<svg class="gs26-floating-chip-icon" viewBox="0 0 24 24"><path d="M3 3l18 18"></path></svg>';
const head=title=>`<div class="gs26-floating-notice-head">${icon}<strong>${title}</strong><button type="button" class="gs26-floating-minimize" aria-label="Minimize ${title}"><svg viewBox="0 0 16 16"><path d="M3 8h10" stroke="currentColor"></path></svg></button></div>`;
const station=min=>min?`<button type="button" class="gs26-floating-chip gs26-connection-notice" data-floating-notice="station" data-floating-state="minimized" style="border-color:#994949;background:#301818;color:#fee2e2">${icon}<span class="gs26-floating-chip-text">Disconnected · retry 10 s</span></button>`
 :`<aside role="alert" class="gs26-floating-notice gs26-layout-notice gs26-connection-notice" data-floating-notice="station" data-floating-state="expanded" style="border-color:#994949;background:#301818;color:#fee2e2">${head('Station connection')}<div class="gs26-layout-notice-body"><p>Ground Station disconnected. Reconnecting automatically; displayed data may be stale.</p><p class="gs26-floating-retry">Next attempt in 10 s.</p><details><summary>Connection details</summary><pre></pre></details></div><div class="gs26-layout-notice-actions"><button>Reconnect now</button><button>Change station</button></div></aside>`;
const location=min=>min?`<button type="button" class="gs26-floating-chip gs26-location-notice" data-floating-notice="location" data-floating-state="minimized" style="border-color:#a16207;background:#3a2a05;color:#fde68a">${icon}<span class="gs26-floating-chip-text">No location</span></button>`
 :`<aside role="status" class="gs26-floating-notice gs26-layout-notice gs26-location-notice" data-floating-notice="location" data-floating-state="expanded" style="border-color:#a16207;background:#3a2a05;color:#fde68a">${head('Your location')}<div class="gs26-layout-notice-body"><p>User location unavailable. Native GPS has not provided coordinates yet.</p></div></aside>`;
// The map stage with its control column as production lays it out: the view
// buttons (4 x 44 px) and MapLibre's top-right groups below them (zoom +
// compass, recenter, north).
const mapStage=`<div class="gs26-map-card"><div class="gs26-map-stage" style="flex:1 1 auto;min-height:0;width:100%;overflow:hidden;position:relative;--gs26-map-ctrl-top:191px"><div id="ground-map" style="position:absolute;inset:0"><div class="maplibregl-ctrl-top-right" style="position:absolute;right:0;top:var(--gs26-map-ctrl-top)"><div class="maplibregl-ctrl-group" style="margin:10px 10px 0 0;width:29px;height:87px"></div><div class="maplibregl-ctrl-group" style="margin:10px 10px 0 0;width:29px;height:29px"></div><div class="maplibregl-ctrl-group" style="margin:10px 10px 0 0;width:29px;height:29px"></div></div></div><div class="gs26-map-view-buttons"><button></button><button></button><button></button><button></button></div></div></div>`;
const page_=(width,{stack,minimized,onMap})=>`<style>${global}${css}${mapChrome}</style><main id="main"><div class="gs26-dashboard-shell" data-streamer="false" data-navigation="sidebar" data-rail-collapsed="true" style="height:100dvh;color:white;background:#0b1220"><aside class="gs26-navigation-rail" data-collapsed="true" data-popout="closed"><nav>Pages</nav></aside><header class="gs26-header-row" style="display:flex;justify-content:space-between"><span>Map</span><button class="gs26-header-abort-mobile" style="min-height:44px;padding:0 16px">ABORT</button></header><section class="gs26-header-secondary">Pinned data and clocks</section><div class="gs26-page-content" style="display:flex">${onMap?mapStage:'Page content'}</div></div>${stack?`<div class="gs26-toast-dock" data-floating-map="${onMap}" data-floating-over="page" style="position:fixed; bottom:16px; right:16px; z-index:2200; width:min(420px, calc(100vw - 32px)); display:flex; flex-direction:column-reverse; gap:8px; pointer-events:none;"><div class="gs26-floating-stack">${station(minimized)}${onMap?location(minimized):''}</div><div class="gs26-notification-stack" style="width:100%;display:flex;flex-direction:column;gap:8px;pointer-events:none"><div class="gs26-message-card" style="pointer-events:auto;padding:10px 12px;background:#123;border:1px solid #345">Recording started</div></div></div>`:''}</main>`;
const overlap=(a,b)=>a.x<b.x+b.width-0.5&&b.x<a.x+a.width-0.5&&a.y<b.y+b.height-0.5&&b.y<a.y+a.height-0.5;
const same=(a,b,what)=>{for(const k of ['x','y','width','height'])assert(Math.abs(a[k]-b[k])<=1,`${what} ${k}: ${a[k]} vs ${b[k]}`);};
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'});
try{
 const page=await browser.newPage();
 for(const width of [320,390,844,1280])for(const onMap of [false,true]){
  await page.setViewportSize({width,height:844});
  await page.setContent(page_(width,{stack:false,onMap}));
  const plain={header:await page.locator('.gs26-header-row').boundingBox(),content:await page.locator('.gs26-page-content').boundingBox(),map:onMap?await page.locator('.gs26-map-stage').boundingBox():null};
  for(const minimized of [false,true]){
   await page.setContent(page_(width,{stack:true,minimized,onMap}));
   const what=`${width}${onMap?' map':''}${minimized?' minimized':''}`;
   same(await page.locator('.gs26-header-row').boundingBox(),plain.header,what+' header');
   same(await page.locator('.gs26-page-content').boundingBox(),plain.content,what+' page');
   if(onMap)same(await page.locator('.gs26-map-stage').boundingBox(),plain.map,what+' map area');
   const notes=[];for(const n of await page.locator('[data-floating-notice]').all())notes.push(await n.boundingBox());
   assert.equal(notes.length,onMap?2:1);
   const toast=await page.locator('.gs26-message-card').boundingBox();
   for(const b of notes)assert(!overlap(b,toast),what+': a notice and a toast overlap');
   assert(toast.y+toast.height<=Math.min(...notes.map(b=>b.y))+1,what+': toasts sit above the notices');
   for(const b of notes){
    assert(b.x>=0&&b.x+b.width<=width+1&&b.y>=0&&b.y+b.height<=844+1,what+' on screen');
    if(minimized)assert(b.height<=56,what+' chip is small: '+b.height);
   }
   if(onMap)assert(!overlap(notes[0],notes[1]),what+': the two notices overlap');
   const abort=await page.locator('.gs26-header-abort-mobile').boundingBox();
   for(const b of notes)assert(!overlap(b,abort),what+': a notice covers ABORT');
   assert(await page.locator('.gs26-header-abort-mobile').evaluate(e=>{const r=e.getBoundingClientRect();return e.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));}),what+': ABORT is hit at its centre');
   if(onMap)for(const c of await page.locator('.gs26-map-view-buttons, .maplibregl-ctrl-group').all()){const b=await c.boundingBox();for(const n of notes)assert(!overlap(n,b),what+': a notice covers a map control');}
   if(!minimized){
    const note=page.locator('[data-floating-notice=station]');
    assert(await note.evaluate(e=>e.scrollWidth<=e.clientWidth+1),what+' no horizontal overflow');
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1),what+' workspace has no overflow');
    for(const button of await note.getByRole('button').all()){const box=await button.boundingBox();assert(box.height>=44,'touch height');}
    await note.locator('pre').evaluate(e=>e.textContent='Backend unreachable '+('verylongunbrokenconnectiondiagnostic'.repeat(200)));
    await note.getByText('Connection details',{exact:true}).click();
    assert(await note.locator('pre').evaluate(e=>e.scrollWidth<=e.clientWidth+1&&e.clientHeight<=128),'technical diagnostics wrap and stay bounded');
    const stack=await page.locator('.gs26-floating-stack').boundingBox();
    assert(stack.height<=844*0.5+1,what+' the stack stays within half the screen: '+stack.height);
   }
   if(width===390&&process.env.GS_UI_ARTIFACTS)await page.screenshot({path:`${process.env.GS_UI_ARTIFACTS}/floating-notices-${what.replace(/ /g,'-')}.png`});
  }
 }
 console.log('PASS production CSS: floating station and location notices at 320/390/844/1280 take no layout height (header, page, map area unchanged), expanded or minimized stay apart and clear of ABORT and the map controls; touch actions and bounded diagnostics; recovery controls scoped to Actions');
}finally{await browser.close();}

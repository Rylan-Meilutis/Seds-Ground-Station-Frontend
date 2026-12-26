// The phone navigation pop-out (sidebar navigation, ≤900 px) in the real web
// bundle, demo mode at /preview; no station. A tap outside the panel (page or
// header) closes it and activates nothing under it, pointerdown through click,
// on touch and mouse; a tap inside the panel keeps it open; choosing a page
// navigates and closes; Escape and back (history.back, which is what the
// Android shell's back button and gesture do) close it without leaving the
// page; focus moves into the panel and back to the toggle; ABORT (and any
// [data-safety-control]) stays above the veil and fires on one tap. Desktop: the
// sidebar column is unchanged. GS_UI_ARTIFACTS gets light/dark screenshots.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const base=(process.env.GS_PREVIEW_URL||'http://127.0.0.1:19096').replace(/\/$/,'');
const shots=process.env.GS_NAV_POPOUT_SCREENSHOTS||process.env.GS_UI_ARTIFACTS||'';
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const errors=[];
// Every pointer/click event that reaches an element other than the backdrop.
const probe=()=>{
 window.__leaks=[];
 for(const type of ['pointerdown','pointerup','mousedown','mouseup','touchstart','touchend','click'])
  document.addEventListener(type,e=>{if(!e.target.closest?.('.gs26-navigation-backdrop'))window.__leaks.push(type+':'+(e.target.className||e.target.tagName));},true);
 const b=document.createElement('button');
 b.id='nav-test-target';b.textContent='Under the pop-out';b.onclick=()=>{window.__activated=(window.__activated||0)+1;};
 b.style.cssText='position:fixed;left:20px;right:20px;bottom:40px;height:60px;z-index:10';
 document.body.appendChild(b);
};
const open=async(page,how='tap')=>{
 const toggle=page.locator('.gs26-mobile-sidebar-toggle');
 await toggle[how]();
 await page.locator('#gs26-sidebar-navigation[data-popout="open"]').waitFor();
 await page.locator('.gs26-navigation-backdrop').waitFor();
 await page.waitForFunction(()=>history.state?.gs26NavPopout===true&&document.getElementById('gs26-sidebar-navigation').contains(document.activeElement));
 await page.evaluate(()=>{window.__leaks=[];window.__activated=0;});
};
const closed=async(page,refocus=true)=>{
 await page.locator('#gs26-sidebar-navigation[data-popout="closed"]').waitFor({state:'attached'});
 assert.equal(await page.locator('#gs26-sidebar-navigation').isVisible(),false,'panel hidden');
 assert.equal(await page.locator('.gs26-navigation-backdrop').count(),0,'backdrop gone');
 await page.waitForFunction(()=>history.state?.gs26NavPopout!==true,null,{timeout:5000});
 if(refocus)await page.waitForFunction(()=>document.activeElement?.classList.contains('gs26-mobile-sidebar-toggle'),null,{timeout:5000});
};
const nothingActivated=async(page,what)=>{
 // Let any late synthesized click land before checking.
 await page.waitForTimeout(400);
 const {leaks,activated}=await page.evaluate(()=>({leaks:window.__leaks,activated:window.__activated||0}));
 assert.deepEqual(leaks,[],what+': no pointer event reached the page under the tap');
 assert.equal(activated,0,what+': the element under the tap was not activated');
};
try {
 for(const [width,height,scheme] of [[390,844,'dark'],[375,667,'light']]) {
  const context=await browser.newContext({viewport:{width,height},isMobile:true,hasTouch:true});
  await context.addInitScript(theme=>{try{if(!sessionStorage.getItem('nav-test-init')){sessionStorage.setItem('nav-test-init','1');localStorage.setItem('gs_theme_preset',theme);localStorage.removeItem('navigation-style');localStorage.setItem('navigation-rail-collapsed','true');}}catch{}},scheme==='light'?'light':'default');
  const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
  await page.goto(base+'/preview');
  await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
  await page.locator('.gs26-mobile-sidebar-toggle').waitFor();
  await page.evaluate(probe);
  const url=page.url();
  const historyLength=await page.evaluate(()=>history.length);
  const rail=page.locator('#gs26-sidebar-navigation');
  const content=page.locator('.gs26-page-content');
  const before=await content.boundingBox();

  // Tap on page content: closes, nothing under it activated.
  await open(page);
  assert.deepEqual(await content.boundingBox(),before,'opening does not move the page');
  const veil=await page.locator('.gs26-navigation-backdrop').evaluate(e=>{const s=getComputedStyle(e);return {bg:s.backgroundColor,position:s.position};});
  assert.equal(veil.position,'fixed');assert.notEqual(veil.bg,'rgba(0, 0, 0, 0)','backdrop is visible');
  if(shots){fs.mkdirSync(shots,{recursive:true});await page.screenshot({path:path.join(shots,`nav-popout-${width}x${height}-${scheme}.png`)});}
  // Manual ABORT is never delayed: above the veil and the panel at every
  // phone width, and one tap sends it (demo station acknowledges) at once.
  const abort=page.locator('.gs26-header-abort-mobile');
  for(const w of [320,360,375,390,414,600,768,900]){
   await page.setViewportSize({width:w,height});
   assert(await abort.evaluate(b=>{const r=b.getBoundingClientRect();const hit=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return r.width>0&&b.contains(hit);}),'ABORT is on top while the pop-out is open at '+w+' px');
  }
  await page.setViewportSize({width,height});
  const ack=page.getByText(/Demo: “Abort” acknowledged/);
  const acksBefore=await ack.count();
  const ab=await abort.boundingBox();
  await page.touchscreen.tap(ab.x+ab.width/2,ab.y+ab.height/2);
  await ack.first().waitFor({timeout:5000});
  await page.waitForTimeout(1000);
  assert.equal(await ack.count()-acksBefore,1,'one tap on ABORT sends Abort once while the pop-out is open');
  if(shots)await page.screenshot({path:path.join(shots,`nav-popout-abort-${width}x${height}-${scheme}.png`)});
  // Any shell row holding a safety control rises the same way; only the
  // control itself takes the tap, the rest of the row still reaches the veil.
  const lifted=await page.evaluate(()=>{
   const row=document.createElement('div');row.id='nav-test-safety-row';row.style.cssText='position:fixed;left:0;right:0;bottom:120px;height:50px;display:flex;gap:10px';
   row.innerHTML='<button data-safety-control="true" style="width:120px">Cancel Launch</button><button id="nav-test-plain" style="width:120px">Plain</button>';
   document.querySelector('.gs26-dashboard-shell').appendChild(row);
   const at=e=>{const r=e.getBoundingClientRect();return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);};
   // The drawer now reaches the bottom of the screen: a plain control there is under the veil or the drawer.
   const plain=at(row.lastChild);const out={safety:at(row.firstChild)===row.firstChild,plain:plain?.closest('#gs26-sidebar-navigation')?'drawer':plain?.className};row.remove();return out;
  });
  assert(lifted.safety,'a safety control in another row is tappable over the veil');
  assert(['gs26-navigation-backdrop','drawer'].includes(lifted.plain),'other controls in that row stay under the veil or the drawer: '+lifted.plain);
  await page.keyboard.press('Escape');
  // Focus stays on ABORT, where the operator left it.
  await closed(page,false);
  assert(await abort.evaluate(b=>b===document.activeElement||!document.getElementById('gs26-sidebar-navigation').contains(document.activeElement)));
  await open(page);
  // The drawer reaches the bottom of the screen when its pages need it: then
  // the page content left uncovered is the strip above it, under the veil.
  await page.evaluate(()=>{const rail=document.getElementById('gs26-sidebar-navigation').getBoundingClientRect(),b=document.getElementById('nav-test-target');
   if(b.getBoundingClientRect().top<rail.bottom){const top=Math.max(0,rail.top-36);b.style.cssText=`position:fixed;left:45%;width:40px;top:${top}px;height:28px;z-index:10`;}});
  const target=await page.locator('#nav-test-target').boundingBox();
  assert(await page.evaluate(([x,y])=>!document.getElementById('gs26-sidebar-navigation').contains(document.elementFromPoint(x,y)),[target.x+target.width/2,target.y+target.height/2]),'the target is outside the open pop-out');
  await page.touchscreen.tap(target.x+target.width/2,target.y+target.height/2);
  await closed(page);
  await nothingActivated(page,'touch on page content');
  assert.equal(page.url(),url);

  // Same with a mouse click.
  await open(page,'click');
  await page.mouse.click(target.x+target.width/2,target.y+target.height/2);
  await closed(page);
  await nothingActivated(page,'mouse click on page content');

  // Tap on the header (outside the panel): the Tools menu does not open.
  const menu=page.locator('.gs26-header-menu-toggle');
  const menuVisible=await menu.isVisible();
  await open(page);
  const hb=menuVisible?await menu.boundingBox():await page.locator('.gs26-header-row').boundingBox();
  await page.touchscreen.tap(hb.x+hb.width/2,hb.y+hb.height/2);
  await closed(page);
  await nothingActivated(page,'tap on the header');
  if(menuVisible)assert.equal(await menu.getAttribute('aria-expanded'),'false','header menu not opened');

  // Tap inside the panel on a non-link area: stays open.
  await open(page);
  const heading=rail.locator('.gs26-navigation-group>p').first();
  await heading.tap();
  await page.waitForTimeout(400);
  assert.equal(await rail.getAttribute('data-popout'),'open','tap inside the panel keeps it open');
  assert(await rail.isVisible());

  // Toasts (the demo's warning, bottom right) stay under the open pop-out and its veil:
  // nothing in the dock can cover a sidebar link.
  const toast=page.locator('.gs26-toast-dock .gs26-warning-toast');
  await toast.waitFor({timeout:30000});
  const covered=await toast.evaluate(t=>{const b=t.getBoundingClientRect();const top=document.elementFromPoint(b.left+b.width/2,b.top+b.height/2);return top?(top.closest('.gs26-toast-dock')?'toast':top.closest('#gs26-sidebar-navigation')?'sidebar':top.closest('.gs26-navigation-backdrop')?'veil':top.className):'none';});
  assert(['sidebar','veil'].includes(covered),'the open pop-out is above the toasts, got '+covered);

  // The toggle itself still toggles (the tap lands on the veil over it).
  const tb=await page.locator('.gs26-mobile-sidebar-toggle').boundingBox();
  await page.evaluate(()=>{window.__leaks=[];});
  await page.touchscreen.tap(tb.x+tb.width/2,tb.y+tb.height/2);
  await closed(page);
  await nothingActivated(page,'toggle tap while open');

  // A page entry navigates and closes.
  await open(page);
  await rail.locator('a[aria-label="Map"]').tap();
  await page.locator('[data-workspace-pane="primary"][data-workspace-tab="map"]').waitFor({timeout:30000});
  await closed(page);
  assert.equal(await rail.locator('a[aria-label="Map"]').getAttribute('aria-current'),'page');

  // Escape closes; focus returns to the toggle.
  await open(page);
  await page.keyboard.press('Escape');
  await closed(page);
  // Tab stays inside the open panel, its toggle and the safety controls (ABORT reachable).
  await open(page);
  const tabbed=new Set();
  for(let i=0;i<40;i++){
   await page.keyboard.press('Tab');
   const where=await page.evaluate(()=>{const a=document.activeElement;return document.getElementById('gs26-sidebar-navigation').contains(a)||a.classList.contains('gs26-mobile-sidebar-toggle')||a.matches('[data-safety-control]')?'in':a.outerHTML.slice(0,160);});
   assert.equal(where,'in','focus stays in the pop-out (tab '+i+')');
   if(await page.evaluate(()=>document.activeElement.classList.contains('gs26-header-abort-mobile')))tabbed.add('abort');
  }
  assert(tabbed.has('abort'),'Tab reaches ABORT while the pop-out is open');
  await page.keyboard.press('Escape');
  await closed(page,false);

  // Back (history.back: the Android shell's back button/gesture) closes it and stays on the page.
  await open(page);
  await page.evaluate(()=>history.back());
  await closed(page);
  assert.equal(page.url(),url,'back did not leave the page');
  await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
  assert.equal(await page.evaluate(()=>history.length),historyLength+1,'one entry pushed (then popped) per open');
  // A second back after closing is the app's own back again: nothing reopens.
  assert.equal(await rail.getAttribute('data-popout'),'closed');

  // Reopen right after closing (pending history.back race) stays open.
  await open(page);
  await page.keyboard.press('Escape');
  await page.locator('.gs26-mobile-sidebar-toggle').tap();
  await page.locator('#gs26-sidebar-navigation[data-popout="open"]').waitFor();
  await page.waitForTimeout(1000);
  assert.equal(await rail.getAttribute('data-popout'),'open','reopened pop-out survives the earlier back');
  assert.equal(await page.evaluate(()=>history.state?.gs26NavPopout),true);
  await page.keyboard.press('Escape');
  await closed(page);
  assert.equal(page.url(),url);
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));
  console.log(JSON.stringify({width,height,scheme,backdrop:veil.bg}));
  await context.close();
 }

 // Desktop: the sidebar column, no backdrop, Escape and back leave it alone.
 const context=await browser.newContext({viewport:{width:1280,height:800}});
 await context.addInitScript(()=>{try{if(!sessionStorage.getItem('nav-test-init')){sessionStorage.setItem('nav-test-init','1');localStorage.removeItem('navigation-style');localStorage.setItem('navigation-rail-collapsed','true');}}catch{}});
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
 await page.goto(base+'/preview');
 await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 const rail=page.locator('#gs26-sidebar-navigation');
 assert.equal(Math.round((await rail.boundingBox()).width),64,'desktop compact rail');
 await page.locator('.gs26-rail-toggle').click();
 await page.waitForFunction(()=>document.getElementById('gs26-sidebar-navigation').getBoundingClientRect().width>190);
 assert.equal(await page.locator('.gs26-navigation-backdrop').isVisible(),false,'no backdrop on desktop');
 assert.notEqual(await page.evaluate(()=>history.state?.gs26NavPopout),true,'no history entry on desktop');
 await page.keyboard.press('Escape');
 await rail.locator('a[aria-label="Map"]').click();
 await page.locator('[data-workspace-pane="primary"][data-workspace-tab="map"]').waitFor({timeout:30000});
 await page.waitForTimeout(400);
 assert(await rail.locator('a[aria-label="Dashboard"] span').isVisible(),'desktop sidebar stays expanded');
 await context.close();
 assert.deepEqual(errors,[]);
 console.log('PASS phone navigation pop-out: outside taps swallowed, Escape/back close, focus; desktop unchanged');
} finally {await browser.close();}

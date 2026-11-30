// The phone navigation pop-out (sidebar navigation, ≤900 px) in the real web
// bundle, demo mode at /preview; no station. A tap outside the panel (page or
// header) closes it and activates nothing under it, pointerdown through click,
// on touch and mouse; a tap inside the panel keeps it open; choosing a page
// navigates and closes; Escape and back (history.back, which is what the
// Android shell's back button and gesture do) close it without leaving the
// page; focus moves into the panel and back to the toggle. Desktop: the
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
 await page.locator('#gs26-sidebar-navigation[data-collapsed="false"]').waitFor();
 await page.locator('.gs26-navigation-backdrop').waitFor();
 await page.waitForFunction(()=>history.state?.gs26NavPopout===true&&document.getElementById('gs26-sidebar-navigation').contains(document.activeElement));
 await page.evaluate(()=>{window.__leaks=[];window.__activated=0;});
};
const closed=async page=>{
 await page.locator('#gs26-sidebar-navigation[data-collapsed="true"]').waitFor({state:'attached'});
 assert.equal(await page.locator('#gs26-sidebar-navigation').isVisible(),false,'panel hidden');
 assert.equal(await page.locator('.gs26-navigation-backdrop').count(),0,'backdrop gone');
 await page.waitForFunction(()=>history.state?.gs26NavPopout!==true,null,{timeout:5000});
 await page.waitForFunction(()=>document.activeElement?.classList.contains('gs26-mobile-sidebar-toggle'),null,{timeout:5000});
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
  const target=await page.locator('#nav-test-target').boundingBox();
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
  assert.equal(await rail.getAttribute('data-collapsed'),'false','tap inside the panel keeps it open');
  assert(await rail.isVisible());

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
  // Tab stays inside the open panel (and its toggle).
  await open(page);
  for(let i=0;i<40;i++){
   await page.keyboard.press('Tab');
   const where=await page.evaluate(()=>{const a=document.activeElement;return document.getElementById('gs26-sidebar-navigation').contains(a)||a.classList.contains('gs26-mobile-sidebar-toggle')?'in':a.outerHTML.slice(0,160);});
   assert.equal(where,'in','focus stays in the pop-out (tab '+i+')');
  }
  await page.keyboard.press('Escape');
  await closed(page);

  // Back (history.back: the Android shell's back button/gesture) closes it and stays on the page.
  await open(page);
  await page.evaluate(()=>history.back());
  await closed(page);
  assert.equal(page.url(),url,'back did not leave the page');
  await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
  assert.equal(await page.evaluate(()=>history.length),historyLength+1,'one entry pushed (then popped) per open');
  // A second back after closing is the app's own back again: nothing reopens.
  assert.equal(await rail.getAttribute('data-collapsed'),'true');

  // Reopen right after closing (pending history.back race) stays open.
  await open(page);
  await page.keyboard.press('Escape');
  await page.locator('.gs26-mobile-sidebar-toggle').tap();
  await page.locator('#gs26-sidebar-navigation[data-collapsed="false"]').waitFor();
  await page.waitForTimeout(1000);
  assert.equal(await rail.getAttribute('data-collapsed'),'false','reopened pop-out survives the earlier back');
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

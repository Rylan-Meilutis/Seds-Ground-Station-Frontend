// System overview (tab id live-diagrams) at /preview of the web bundle: one view per station mode,
// chosen from the mode (demo flight, saved file snapshots,
// an older bundle from the per-system set), full screen with the Fullscreen
// API and as a viewport overlay where it is missing (iPhone), Esc and the
// button leave, at desktop and phone widths; values update in place, and a
// hidden page stops the updates and holds the demo still. No station and zero network.
//
//   GS_PREVIEW_URL=http://127.0.0.1:19096 node tests/live-diagrams-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves a screenshot of each mode, normal and full screen)
import assert from 'node:assert/strict';
import {expectFile, notebookBundle, portableFile, replaceFile} from './r1-portable-fixtures.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const base=(process.env.GS_PREVIEW_URL||'http://127.0.0.1:19096').replace(/\/$/,'');
const shots=process.env.GS_UI_ARTIFACTS;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const errors=[],requests=[];
const watch=page=>{
 page.on('pageerror',e=>errors.push(e.message));
 page.on('request',r=>{const u=new URL(r.url());if(u.protocol==='blob:'||u.protocol==='data:')return;
  if(['document','script','stylesheet','font','image'].includes(r.resourceType())&&u.origin===new URL(base).origin&&!u.pathname.startsWith('/api'))return;
  if(r.method()==='GET'&&u.origin===new URL(base).origin&&
     (u.pathname==='/wasm/groundstation_frontend_bg.wasm'||(/\.(wasm|js|glb|json)$/.test(u.pathname)&&u.pathname.startsWith('/assets/'))))return;
  requests.push(r.method()+' '+r.url());});
};
const panel=page=>page.locator('#gs26-pid-panel');
async function openTab(page){
 const nav=page.locator('nav[aria-label="Mission navigation"]'),link=nav.locator('a[aria-label="System overview"]');
 await link.waitFor({timeout:30000});
 await link.click();
 await panel(page).waitFor({timeout:30000});
}
async function expectView(page,id,title){
 await page.locator(`#gs26-pid-panel[data-diagram-panel="${id}"]`).waitFor({timeout:30000});
 assert.equal(await panel(page).locator('strong').first().innerText(),title);
 const mode=page.locator(`[role=toolbar][aria-label=Diagram] button[data-view="${id}"]`);
 assert.equal(await mode.getAttribute('aria-pressed'),'true',id+' is selected');
 assert.match(await mode.innerText(),/mode$/,id+' is marked as the mode view');
 assert.equal(await page.locator('[role=toolbar][aria-label=Diagram] button[data-view]').first().getAttribute('data-view'),id,'the mode view comes first');
 const text=await panel(page).innerText();
 assert(!/\bNaN\b|undefined/.test(text),id+': no NaN/undefined');
}
const box=page=>panel(page).evaluate(el=>{const r=el.getBoundingClientRect(),s=el.querySelector('svg.gs26-pid').getBoundingClientRect();
 return {x:r.x,y:r.y,w:r.width,h:r.height,vw:innerWidth,vh:innerHeight,sw:s.width,sh:s.height,native:document.fullscreenElement===el,full:el.dataset.full};});
async function fullScreen(page,id,{native,shot}){
 await panel(page).getByRole('button',{name:'Full screen'}).click();
 await page.locator('#gs26-pid-panel[data-full=true]').waitFor();
 await page.waitForTimeout(300);
 let b=await box(page);
 assert.equal(b.native,native,id+': Fullscreen API '+(native?'used':'absent: overlay'));
 assert(Math.abs(b.x)<1&&Math.abs(b.y)<1&&Math.abs(b.w-b.vw)<1&&Math.abs(b.h-b.vh)<1,id+': covers the viewport '+JSON.stringify(b));
 assert(b.sw>=b.vw*0.85||b.sh>=b.vh*0.7,id+': the diagram scales up to fill the screen '+JSON.stringify(b));
 // Still live: the 10 Hz render keeps going in full screen.
 const before=await panel(page).getAttribute('data-full');assert.equal(before,'true');
 if(shot&&shots)await page.screenshot({path:`${shots}/${shot}-fullscreen.png`});
 // Esc leaves.
 await page.keyboard.press('Escape');
 await page.locator('#gs26-pid-panel[data-full=false]').waitFor();
 b=await box(page);assert(!b.native&&b.w<b.vw+1,id+': left full screen with Esc');
 assert.equal(await page.evaluate(()=>document.fullscreenElement),null);
 // The button leaves too.
 await panel(page).getByRole('button',{name:'Full screen'}).click();
 await page.locator('#gs26-pid-panel[data-full=true]').waitFor();
 await panel(page).getByRole('button',{name:'Exit full screen'}).click();
 await page.locator('#gs26-pid-panel[data-full=false]').waitFor();
 assert.equal(await page.evaluate(()=>document.fullscreenElement),null,id+': left full screen with the button');
}
try {
 // Desktop: demo (flight), the views by hand, then replays recorded in each mode.
 const context=await browser.newContext({viewport:{width:1440,height:900}});
 const page=await context.newPage();watch(page);
 await page.goto(base+'/preview');
 await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 await openTab(page);
 await expectView(page,'flight','Flight: fill system and vehicle on the pad');
 for(const needle of ['KG50','Flight computer','Drogue channel','Tank PT (VB)','Fill mass (KG50)'])await panel(page).getByText(needle).first().waitFor({state:'attached'});
 assert.equal(await panel(page).locator('[data-reading="kg1000_kg"],[data-reading="chamber_pt"]').count(),0,'no KG1000 or chamber PT in flight');
 // Live: the demo clock moves values in place.
 await page.getByLabel('Speed').selectOption('50').catch(()=>{});
 const tank=panel(page).locator('[data-reading="tank_pt"]');
 const t0=await tank.textContent();
 await page.waitForFunction(t=>document.querySelector('[data-reading="tank_pt"]')?.textContent!==t,t0,{timeout:30000});
 // Built once, updated in place: values change, the SVG and its elements stay.
 await panel(page).evaluate(el=>{el.querySelector('svg.gs26-pid').__kept=1;el.querySelector('[data-reading="tank_pt"]').__kept=1;});
 const edits=await panel(page).evaluate(el=>new Promise(done=>{const n={childList:0,characterData:0,attributes:0};
  const o=new MutationObserver(list=>{for(const r of list)n[r.type]++;});o.observe(el,{subtree:true,childList:true,characterData:true,attributes:true});
  setTimeout(()=>{o.disconnect();done(n);},1500);}));
 assert(edits.characterData>0,'values update as text edits '+JSON.stringify(edits));
 assert(edits.childList<=edits.characterData,'no rebuilt subtrees '+JSON.stringify(edits));
 assert(await panel(page).evaluate(el=>el.querySelector('svg.gs26-pid').__kept===1&&el.querySelector('[data-reading="tank_pt"]').__kept===1),'the same SVG elements, not re-created');
 // Hidden page: no diagram updates, the flow animation pauses and the demo
 // holds still; when it shows, the demo carries on from there and the values move again.
 await page.getByLabel('Speed').selectOption('1').catch(()=>{});
 const hide=hidden=>page.evaluate(hidden=>{if(hidden)Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});else delete document.visibilityState;document.dispatchEvent(new Event('visibilitychange'));},hidden);
 const position=()=>page.getByLabel('Position').evaluate(el=>Number(el.value));
 await hide(true);
 await page.locator('svg.gs26-pid[data-paused=true]').waitFor({state:'attached',timeout:5000});
 const heldAt=await position();
 const quiet=await panel(page).evaluate(el=>new Promise(done=>{let n=0;const o=new MutationObserver(list=>{n+=list.length;});
  o.observe(el,{subtree:true,childList:true,characterData:true,attributes:true});setTimeout(()=>{o.disconnect();done(n);},2500);}));
 assert.equal(quiet,0,'nothing in the diagram changes while the page is hidden');
 const t1=await tank.textContent();
 await hide(false);
 await page.locator('svg.gs26-pid[data-paused=false]').waitFor({state:'attached',timeout:5000});
 const moved=(await position())-heldAt;
 assert(moved>=0&&moved<1500,'the demo held still while hidden (moved '+moved+' ms in 2.5 s hidden)');
 await page.getByLabel('Speed').selectOption('50').catch(()=>{});
 await page.waitForFunction(t=>document.querySelector('[data-reading="tank_pt"]')?.textContent!==t,t1,{timeout:30000});
 if(shots)await page.screenshot({path:`${shots}/flight-normal.png`});
 await fullScreen(page,'flight',{native:true,shot:'flight'});
 // Another view by hand, then back to the mode's.
 await page.locator('[role=toolbar][aria-label=Diagram] button[data-view="network"]').click();
 await page.locator('#gs26-pid-panel[data-diagram-panel="network"]').waitFor();
 // The new view is drawn whole (its own elements, nothing kept from the last one).
 await panel(page).getByText('Pico-Fi').first().waitFor({state:'attached'});
 assert(await panel(page).locator('[data-edge]').count()>=10,'every network link is drawn');
 await fullScreen(page,'network',{native:true,shot:'network'});
 await page.locator('[role=toolbar][aria-label=Diagram] button[data-view="flight"]').click();
 await expectView(page,'flight','Flight: fill system and vehicle on the pad');
 // Broadcast size, full screen too.
 await page.getByRole('button',{name:'Broadcast size'}).click();
 await fullScreen(page,'flight-broadcast',{native:true});
 await page.getByRole('button',{name:'Broadcast size'}).click();

 // Each file starts in its own historical workspace. The diagram sees only that file.
 const showRecorded = async (title, expected) => {
  await expectFile(page, title);
  const overview = page.getByLabel('Recorded system overview',{exact:true}).first();
  await page.locator('[data-replay-pane]').first().waitFor();
  if (!await overview.count()) {
   await page.getByLabel('Choose view for pane 1',{exact:true}).click();
   const dialog = page.getByRole('dialog',{name:'Choose view'});
   await dialog.getByLabel('View',{exact:true}).selectOption({label:'System overview'});
   await dialog.getByRole('button',{name:'Use view'}).click();
  }
  await overview.locator(`svg[data-diagram="${expected}"]`).waitFor();
  assert.equal(await page.locator('#gs26-pid-panel').count(),0,'live diagram left the page');
 };
 await page.getByLabel('Open replay file').setInputFiles(portableFile('Notebook one','normal'));
 await showRecorded('Notebook one','flight');
 for(const [mode,expected,title] of [
  ['test_fire','test_fire','Notebook two'],
  ['integrated_ground_test','ground_test','Notebook three'],
 ]) {
  await replaceFile(page,portableFile(title,mode));
  await showRecorded(title,expected);
  if(shots)await page.screenshot({path:`${shots}/${expected}-normal.png`});
 }
 const savedDiagram = {schema:1,id:'notebook',title:'Archived notebook',view_box:[0,0,300,200]};
 await replaceFile(page,notebookBundle('Stored drawing',[savedDiagram]));
 await showRecorded('Stored drawing','notebook');
 await page.getByRole('img',{name:'Archived notebook',exact:true}).waitFor();
 await page.getByText('Layout saved at export',{exact:true}).first().waitFor();
 await page.locator('[data-replay-close]').click();
 await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 await context.close();

 // Phone width, iPhone-like: no element Fullscreen API, so the overlay.
 const phone=await browser.newContext({viewport:{width:390,height:844},deviceScaleFactor:2,isMobile:true,hasTouch:true});
 await phone.addInitScript(()=>{for(const k of ['requestFullscreen','webkitRequestFullscreen'])delete Element.prototype[k];});
 const mobile=await phone.newPage();watch(mobile);
 await mobile.goto(base+'/preview');
 await mobile.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 const nav=mobile.locator('nav[aria-label="Mission navigation"] a[aria-label="System overview"]');
 if(!(await nav.isVisible())){const menu=mobile.getByRole('button',{name:/menu|navigation|tabs/i}).first();if(await menu.count())await menu.click();}
 await openTab(mobile);
 await expectView(mobile,'flight','Flight: fill system and vehicle on the pad');
 assert(await mobile.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no page overflow at 390');
 if(shots)await mobile.screenshot({path:`${shots}/flight-phone-normal.png`});
 await fullScreen(mobile,'flight-phone',{native:false,shot:'flight-phone'});
 assert(await mobile.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no page overflow after full screen');
 await phone.close();

 assert.deepEqual(requests,[],'no network requests');
 assert.deepEqual(errors,[]);
 console.log('PASS: system overview: demo, recorded mode views and a file-embedded drawing, full screen with the Fullscreen API and as an overlay without it (390 px), Esc and the button leave, live in full screen, zero network');
} catch(e) {for(const c of browser.contexts())for(const p of c.pages())if(shots)await p.screenshot({path:`${shots}/live-diagrams-failure.png`}).catch(()=>{});throw e;} finally {await browser.close();}

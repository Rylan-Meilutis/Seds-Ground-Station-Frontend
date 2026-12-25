// Settings > Client > Tools against the isolated navigation fixture; never
// contacts a station. Turning a tool off removes it from the Tools menu, an
// order change shows in the menu, both survive a reload, Reload is always on
// (its row says so instead of a switch), Reset to defaults shows only once
// something differs and brings the default menu back, and Antenna aim exists
// only on a device with a working compass. Phone and desktop.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 const failures=[],errors=[],sent=[];
 for(const [width,height] of [[1280,900],[430,932]]){
  const context=await browser.newContext({viewport:{width,height}});
  await context.addInitScript(({session,origin})=>{if(sessionStorage.getItem('tools-test'))return;sessionStorage.setItem('tools-test','1');localStorage.removeItem('gs26-tools');localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  // A device with a working compass: Antenna aim is offered only there.
  await context.addInitScript(()=>setInterval(()=>dispatchEvent(new DeviceOrientationEvent('deviceorientationabsolute',{alpha:10,beta:80,gamma:0,absolute:true})),200));
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(data=>sent.push(String(data))));
  const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  // The compass probe answers within a moment of the first reading.
  await page.locator('.gs26-utility-menu button').filter({hasText:/^Antenna aim$/}).waitFor({state:'attached'});
  const tools=page.locator('.gs26-utility-menu');
  await tools.locator('button').first().waitFor({state:'attached'});
  // The Tools menu's entries, in order, as shown.
  const menuItems=async()=>{
   const toggle=page.locator('.gs26-header-menu-toggle');if(await toggle.isVisible())await toggle.click();
   if(!await tools.evaluate(e=>e.open))await tools.locator(':scope>summary').click();
   const items=await tools.locator(':scope>div>button').evaluateAll(list=>list.map(b=>(b.childNodes.length?[...b.childNodes].filter(n=>n.nodeType===3||!n.getAttribute('aria-hidden')).map(n=>n.textContent).join(''):b.textContent).trim()));
   await page.keyboard.press('Escape');await tools.evaluate(e=>{e.open=false;});
   if(await toggle.isVisible()&&await toggle.getAttribute('aria-expanded')==='true')await toggle.click();
   return items;
  };
  const openTools=async()=>{
   const size=page.viewportSize();if(size.width<900)await page.setViewportSize({width:1280,height:size.height});
   await page.getByRole('link',{name:'Settings',exact:true}).click();await page.locator('[data-settings-header]').waitFor();
   if(size.width<900){await page.setViewportSize(size);await page.waitForTimeout(300);}
   const client=page.locator('[data-settings-scope=client]');if(await client.count())await client.click();
   await page.locator('[data-settings-tab=tools]').click();await page.locator('[data-tools-settings]').waitFor();
  };
  const closeSettings=async()=>{await page.locator('[data-settings-close]').click();await page.locator('[data-settings-header]').waitFor({state:'detached'});};
  const row=id=>page.locator('[data-tools-settings] li[data-tool="'+id+'"]');
  const tag=width>=900?'desktop':'phone';
  const before=await menuItems();
  assert.equal(before[0],'Clear all graphs','default order '+tag);assert.equal(before.includes('Split view'),width>=1024,'Split view only where two panes fit '+tag);
  assert.ok(before.includes('Antenna aim')&&before.includes('Reload'),'defaults show Antenna aim and Reload '+tag);
  await openTools();
  // Reload: always on; the row says so and has no switch at all.
  const reload=row('reload');
  assert.equal(await reload.locator('input').count(),0,'Reload has no switch '+tag);
  assert.match(await reload.locator('[data-tool-always]').textContent(),/Always on/);
  assert.equal(await page.locator('[data-tools-settings] input:disabled, [data-tools-settings] .gs-disabled-reason').count(),0,'no disabled switches '+tag);
  assert.equal(await row('change-station').count(),0,'Change station stays in Settings > Client > Station');
  // No up button at the top, no down button at the bottom.
  assert.equal(await page.locator('[data-tool-move="clear-graphs:up"]').isVisible(),false);
  assert.equal(await page.locator('[data-tool-move="reload:down"]').isVisible(),false);
  // Every row fits; buttons are 44 px; no horizontal page scroll.
  for(const box of await page.locator('[data-tools-settings] .gs26-tools-move button').evaluateAll(b=>b.map(e=>e.getBoundingClientRect().height)))if(box<44)failures.push('move button under 44 px '+tag);
  if(!await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1))failures.push('page scrolls sideways '+tag);
  assert.equal(await page.locator('[data-tools-reset]').count(),0,'Reset is hidden at the defaults '+tag);
  // Off and back on again is the default: still nothing to reset.
  await row('split-view').locator('input[type=checkbox]').click();await row('split-view').locator('input[type=checkbox]').click();
  assert.equal(await page.locator('[data-tools-reset]').count(),0,'Reset stays hidden when the choice equals the default '+tag);
  // Off: Antenna aim. Order: Mic controls moves to the top (three steps up, keyboard).
  await row('antenna-aim').locator('input[type=checkbox]').uncheck();
  const up=row('mic-controls').locator('[data-tool-move="mic-controls:up"]');
  await up.focus();
  for(let i=0;i<3;i++){await page.keyboard.press('Enter');await page.waitForTimeout(80);}
  const order=await page.locator('[data-tools-settings] li[data-tool]').evaluateAll(l=>l.map(e=>e.dataset.tool));
  assert.equal(order[0],'mic-controls','Mic controls moved to the top '+tag);
  assert.equal(await page.evaluate(()=>document.activeElement?.dataset.toolMove),'mic-controls:down','focus stays on the moved row at the top '+tag);
  assert.equal(await page.locator('[data-tools-reset]').isVisible(),true,'Reset shows once something differs '+tag);
  await closeSettings();
  const expect=items=>{assert.ok(!items.includes('Antenna aim'),'Antenna aim is gone '+tag+': '+items);assert.equal(items[0],'Mic controls','order shows in the menu '+tag+': '+items);assert.ok(items.includes('Reload'));};
  expect(await menuItems());
  assert.ok(!(await menuItems()).includes('Change station'),'Change station is not in Tools '+tag);
  // Both survive a reload.
  await page.reload();await tools.locator('button').first().waitFor({state:'attached'});
  expect(await menuItems());
  await openTools();
  assert.equal(await row('antenna-aim').locator('input[type=checkbox]').isChecked(),false,'off survives reload '+tag);
  // Reset to defaults.
  await page.locator('[data-tools-reset]').click();
  assert.equal(await row('antenna-aim').locator('input[type=checkbox]').isChecked(),true);
  assert.equal(await page.locator('[data-tools-settings] li[data-tool]').first().getAttribute('data-tool'),'clear-graphs');
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs26-tools')),null,'reset forgets the stored choice');
  assert.equal(await page.locator('[data-tools-reset]').count(),0,'Reset hides again after resetting '+tag);
  await closeSettings();
  assert.deepEqual(await menuItems(),before,'default menu again '+tag);
  await context.close();
 }
 // A device without a compass: Antenna aim has neither a switch nor a menu
 // entry, even after the probe's time is up; the rest is unchanged.
 {
  const context=await browser.newContext({viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  const tools=page.locator('.gs26-utility-menu');await tools.locator('button').first().waitFor({state:'attached'});
  await page.waitForTimeout(3500);
  await tools.locator(':scope>summary').click();
  const items=await tools.locator(':scope>div>button').allTextContents();
  assert.ok(!items.some(t=>t.trim()==='Antenna aim'),'no Antenna aim without a compass: '+items);
  assert.ok(items.some(t=>t.trim()==='Mic controls')&&items.some(t=>t.trim()==='Reload'),'other tools stay: '+items);
  await page.keyboard.press('Escape');
  await page.getByRole('link',{name:'Settings',exact:true}).click();await page.locator('[data-settings-header]').waitFor();
  const client=page.locator('[data-settings-scope=client]');if(await client.count())await client.click();
  await page.locator('[data-settings-tab=tools]').click();await page.locator('[data-tools-settings]').waitFor();
  assert.equal(await page.locator('[data-tools-settings] li[data-tool="antenna-aim"]').count(),0,'no Antenna aim switch without a compass');
  assert.equal(await page.locator('[data-tools-settings] li[data-tool="mic-controls"] input').isChecked(),true,'Mic controls defaults on');
  await context.close();
 }
 // Switching tools sends nothing to the station.
 assert.deepEqual(sent.filter(m=>/cmd|command|abort|launch/i.test(m)),[]);
 assert.deepEqual(errors,[]);assert.deepEqual(failures,[]);
 console.log('PASS tool switches: off leaves the menu, order shows in it, both survive reload, Reload always on without a switch, reset only when changed, Antenna aim only with a compass');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

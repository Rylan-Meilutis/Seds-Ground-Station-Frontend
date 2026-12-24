// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Client settings choices with more than three options are drop-downs:
// * Data > Data Display Filters: one select per data group, exactly one choice
//   (the station default or one filter), the chosen filter's parameters under it,
//   the station default on one line in the same place for every group.
// * History: Keep recent data / Show charts for are selects with Custom…, which
//   reveals a minutes field with its unit beside it; longer chart windows than the
//   kept data are disabled and shrinking the kept data shortens the chart window.
// * General: the theme preset is a select.
// Phone (440x956, 375x667) and desktop widths.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 const shots=process.env.GS_SETTINGS_SELECT_SHOTS||process.env.GS_UI_ARTIFACTS;
 const groups=dashboardLayout.data_tab.tabs.map(tab=>tab.id);
 const viewports=[{width:1280,height:1000,name:'desktop'},{width:440,height:956,name:'phone-440'},{width:375,height:667,name:'phone-375'}];
 async function open(section,storage={}){
  // Settings opens from the sidebar at desktop width, then the viewport changes.
  const context=await browser.newContext({viewport:{width:1280,height:1000}});
  await context.addInitScript(({session,origin,section,storage})=>{if(sessionStorage.getItem('gs-test-seeded'))return;sessionStorage.setItem('gs-test-seeded','1');localStorage.setItem('navigation-style','sidebar');for(const [k,v] of Object.entries(storage))localStorage.setItem(k,v);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,section,storage});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.getByRole('link',{name:'Settings',exact:true}).click();
  // Settings opens at its root: open the section under test.
  if(section)await page.locator('[data-settings-scope=client],'+'[data-settings-tab='+section+']').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab='+section+']').click();
  return {context,page,errors};
 }
 const fits=page=>page.evaluate(()=>{const s=document.querySelector('.gs26-settings');return document.documentElement.scrollWidth<=innerWidth&&(!s||s.scrollWidth<=s.clientWidth+1);});

 // Data Display Filters. ACCEL is saved as Low-pass, which is also the station's
 // default: before, "Groundstation default" and "Low-pass" both looked selected.
 {
  const {context,page,errors}=await open('data',{'gs26_data_filter::ACCEL':'low_pass'});
  await page.locator('[data-filter-group]').first().waitFor();
  assert.deepEqual(await page.locator('[data-filter-group]').evaluateAll(els=>els.map(e=>e.dataset.filterGroup)),groups,'one group per station data tab');
  for(const viewport of viewports){
   await page.setViewportSize(viewport);await page.waitForTimeout(150);
   const report=await page.locator('[data-filter-group]').evaluateAll(els=>els.map(g=>{
    const title=g.firstElementChild,info=g.querySelector('[data-filter-default]'),select=g.querySelector('select');
    const box=e=>e.getBoundingClientRect(),gb=box(g),tb=box(title),ib=box(info),sb=box(select);
    const lh=parseFloat(getComputedStyle(info).lineHeight)||16;
    return {id:g.dataset.filterGroup,selects:g.querySelectorAll('select').length,buttons:g.querySelectorAll('button').length,
     pressed:g.querySelectorAll('[aria-pressed=true]').length,selected:select.selectedOptions.length,value:select.value,
     name:select.getAttribute('aria-label'),first:select.options[0].textContent,options:select.options.length,
     infoText:info.textContent,infoLines:Math.round(ib.height/lh),infoBelowTitle:ib.top>=tb.bottom-1&&ib.top-tb.bottom<16,
     infoLeft:Math.round(ib.left-gb.left),infoInside:ib.right<=gb.right+1,selectInside:sb.left>=gb.left&&sb.right<=gb.right+1,
     selectAfterInfo:sb.top>=ib.bottom-1};
   }));
   const lefts=new Set();
   for(const g of report){
    assert.equal(g.selects,1,g.id+': one select per group ('+viewport.name+')');
    assert.equal(g.buttons,0,g.id+': no filter buttons');assert.equal(g.pressed,0,g.id+': nothing pressed');
    assert.equal(g.selected,1,g.id+': exactly one selection');
    assert.match(g.first,/^Groundstation default \\((Raw|Average|Low-pass|High-pass|EMA|Median|Min\\/max|Deadband|Rate limit)\\)$/,g.id+': first option names the resolved default');
    assert.equal(g.options,10,g.id+': station default + 9 filters');
    assert.match(g.name,/ filter$/,g.id+': accessible name');
    assert.match(g.infoText,/^Groundstation default: /);assert.equal(g.infoLines,1,g.id+': default info on one line ('+viewport.name+')');
    assert(g.infoBelowTitle&&g.selectAfterInfo,g.id+': title, default line, then select ('+viewport.name+')');
    assert(g.infoInside&&g.selectInside,g.id+': fits its card ('+viewport.name+')');lefts.add(g.infoLeft);
   }
   assert.equal(lefts.size,1,'default info in the same place for every group ('+viewport.name+')');
   assert(await fits(page),'no horizontal scroll at '+viewport.name);
   if(shots)await page.screenshot({path:shots+'/after-data-'+viewport.width+'.png',fullPage:true});
  }
  await page.setViewportSize({width:1280,height:1000});
  const group=id=>page.locator('[data-filter-group="'+id+'"]');
  const select=id=>group(id).locator('select');
  // The saved Low-pass is the one selection, with its parameter.
  assert.equal(await select('ACCEL').inputValue(),'low_pass');
  const cutoff=group('ACCEL').getByLabel('Cutoff (Hz)',{exact:true});
  assert.equal(await cutoff.inputValue(),'8');
  const unit=await group('ACCEL').locator('.gs26-number-unit').evaluate(e=>{const i=e.querySelector('input').getBoundingClientRect(),u=e.querySelector('.gs26-number-unit-suffix').getBoundingClientRect();return {text:e.querySelector('.gs26-number-unit-suffix').textContent,beside:u.left>=i.right&&u.top<i.bottom&&u.bottom>i.top};});
  assert.deepEqual(unit,{text:'Hz',beside:true},'unit beside the field');
  // Nothing saved: the station default, its parameters read-only.
  assert.equal(await select('GPS').inputValue(),'station');
  assert.equal(await group('GPS').locator('[data-filter-station-params]').innerText(),'No filtering. Set by the station.');
  assert.equal(await group('GPS').locator('input').count(),0,'station default has no editable parameters');
  assert.equal(await group('LOADCELL_WEIGHT_KG').locator('[data-filter-station-params]').innerText(),'Window 500 ms. Set by the station.');
  // Back to the station default: the saved filter is removed (as before).
  await select('ACCEL').selectOption('station');
  await group('ACCEL').locator('[data-filter-station-params]').waitFor();
  assert.equal(await group('ACCEL').locator('[data-filter-station-params]').innerText(),'Cutoff 8 Hz. Set by the station.');
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs26_data_filter::ACCEL')),null);
  // A filter: saved as before, its parameter editable and saved.
  await select('ACCEL').selectOption('median');
  const window=group('ACCEL').getByLabel('Window (ms)',{exact:true});await window.waitFor();
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs26_data_filter::ACCEL')),'median');
  // Applied on Enter (or leaving the field), never while typing.
  await window.fill('240');await window.press('Enter');
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs26_data_filter_param::ACCEL::window_ms')),'240');
  // Keyboard: the native select moves with the arrow keys.
  await select('GPS').focus();await page.keyboard.press('ArrowDown');
  await page.waitForFunction(()=>document.querySelector('[data-filter-group="GPS"] select').value==='raw');
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs26_data_filter::GPS')),'raw','explicit Raw is not the station default');
  // Survives a reload.
  await page.reload();await page.getByRole('link',{name:'Settings',exact:true}).click();await page.locator('[data-settings-scope=client],'+'[data-settings-tab=data]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab=data]').click();await group('ACCEL').waitFor();
  assert.equal(await select('ACCEL').inputValue(),'median');assert.equal(await group('ACCEL').getByLabel('Window (ms)',{exact:true}).inputValue(),'240');
  assert.equal(await select('GPS').inputValue(),'raw');assert.equal(await select('VALVE_STATE').inputValue(),'station');
  assert.deepEqual(errors,[]);await context.close();
 }

 // History.
 {
  const {context,page,errors}=await open('history');
  const keep=page.getByLabel('Keep recent data',{exact:true}),show=page.getByLabel('Show charts for',{exact:true});
  await keep.waitFor();
  assert.equal(await keep.evaluate(e=>e.tagName),'SELECT');assert.equal(await show.evaluate(e=>e.tagName),'SELECT');
  assert.deepEqual(await keep.locator('option').allTextContents(),['5 min','10 min','20 min','30 min','60 min','Custom…']);
  assert.equal(await keep.inputValue(),'20');assert.equal(await show.inputValue(),'20');
  assert.equal(await page.getByLabel('Custom duration (min)',{exact:true}).count(),0,'no field until Custom…');
  assert.deepEqual(await show.locator('option').evaluateAll(o=>o.filter(x=>x.disabled).map(x=>x.textContent)),['30 min (longer than kept data)','60 min (longer than kept data)']);
  await page.locator('[data-history-settings] button').count().then(n=>assert.equal(n,2,'only the two info buttons'));
  await keep.selectOption('custom');
  const field=page.locator('[data-history-settings] .gs26-number-unit').first();await field.waitFor();
  assert.equal(await field.locator('input').inputValue(),'20');
  for(const viewport of viewports){
   await page.setViewportSize(viewport);await page.waitForTimeout(150);
   const layout=await field.evaluate(e=>{const label=e.closest('label').firstElementChild.getBoundingClientRect(),i=e.querySelector('input').getBoundingClientRect(),u=e.querySelector('.gs26-number-unit-suffix').getBoundingClientRect();return {beside:u.left>=i.right&&Math.abs((u.top+u.bottom)/2-(i.top+i.bottom)/2)<4,labelAbove:label.bottom<=i.top+1&&Math.abs(label.left-i.left)<2};});
   assert.deepEqual(layout,{beside:true,labelAbove:true},'min beside the field, label aligned above ('+viewport.name+')');
   assert(await fits(page),'no horizontal scroll at '+viewport.name);
  }
  await page.setViewportSize({width:1280,height:1000});
  await field.locator('input').fill('15');await field.locator('input').press('Enter');
  await page.locator('[data-history-shortened]').waitFor();
  assert.equal(await page.locator('[data-history-shortened]').innerText(),'Show charts for was shortened to 15 min to fit Keep recent data.');
  assert.equal(await show.inputValue(),'custom','15 min is not a preset');
  assert.equal(await page.locator('[data-history-settings] .gs26-number-unit').nth(1).locator('input').inputValue(),'15');
  assert.deepEqual(await show.locator('option').evaluateAll(o=>o.filter(x=>x.disabled).map(x=>x.value)),['20','30','60']);
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs_telemetry_retention_ms')),'900000');
  assert.equal(await page.evaluate(()=>localStorage.getItem('gs_telemetry_view_window_ms')),'900000');
  await show.selectOption('10');
  assert.equal(await page.locator('[data-history-shortened]').count(),0,'the note goes once the user picks');
  await keep.selectOption('60');
  assert.equal(await page.locator('[data-history-settings] .gs26-number-unit').count(),0,'presets hide the fields');
  assert.equal(await show.inputValue(),'10');
  if(shots)for(const viewport of viewports.slice(1)){await page.setViewportSize(viewport);await keep.selectOption('custom');await page.waitForTimeout(150);await page.screenshot({path:shots+'/after-history-'+viewport.width+'.png',fullPage:true});await keep.selectOption('60');}
  assert.deepEqual(errors,[]);await context.close();
 }

 // General: the theme preset.
 {
  const {context,page,errors}=await open('general');
  // A named visual picker (the exception to the select rule): one radio card per theme.
  const theme=page.getByRole('radiogroup',{name:'Theme',exact:true});await theme.waitFor();
  const options=await theme.getByRole('radio').evaluateAll(rs=>rs.map(r=>r.querySelector(':scope > span:not([aria-hidden])').textContent));
  assert(options.length>3&&options[0].startsWith('Ground Station theme'),'station theme first: '+options);
  await theme.getByRole('radio',{name:/^Light/}).click();
  await page.waitForFunction(()=>localStorage.getItem('gs_theme_preset')==='light');
  assert.equal(await theme.getByRole('radio',{name:/^Light/}).getAttribute('aria-checked'),'true');
  // Keyboard: one tab stop on the checked card; arrows move and choose.
  await theme.getByRole('radio',{name:/^Light/}).focus();await page.keyboard.press('ArrowRight');
  await page.waitForFunction(()=>localStorage.getItem('gs_theme_preset')==='sunset');
  assert.equal(await page.evaluate(()=>document.activeElement?.dataset.themeChoice),'sunset');
  assert.equal(await theme.locator('[tabindex="0"]').count(),1);
  if(shots)await page.screenshot({path:shots+'/after-general-1280.png',fullPage:true});
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS settings selects: one filter select per data group with one unambiguous choice and its parameters, history selects with Custom… and a clamped chart window, theme picker (radio cards, arrow keys), phone and desktop widths');
}finally{await browser.close();server.close();}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

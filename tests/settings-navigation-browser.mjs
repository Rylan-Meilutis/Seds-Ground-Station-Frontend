// Actual production Wasm against a synthetic station. No hardware or commands.
// Settings navigation (msg122, msg167, msg427, msg432): on a station's
// dashboard the first page is the Client / Ground Station choice; each side is
// a grouped list of single-line rows whose carets list a page's parts. One thin
// header row holds Back, the path and Close (at most 8 % of a 430x932 screen).
// Back, Escape and the system Back go up one level; at the first page they
// close. A wide window keeps the list beside the page. A close forgets the
// place unless "Reopen Settings where I left off" is on; typed changes that
// are not saved are never dropped silently. Desktop and phone.
import fs from 'node:fs';
const original=fs.readFileSync('tests/calibration-page-lifetime.mjs','utf8');
const boundary=original.indexOf('fixture+=`try {');
if(boundary<0)throw Error('Lifetime fixture boundary changed');
let script=original.slice(0,boundary);
script+=String.raw`fixture=fixture.replace('let failNextInput=false;', 'let failNextInput=false;const savePosts=[];');
const calibrationGet="  if(pathname==='/api/calibration'&&req.method==='GET'&&holdNextCalibrationGet)";
if(!fixture.includes(calibrationGet))throw Error('Calibration GET fixture changed');
// Calibration saves: recorded and accepted at the loaded revision.
fixture=fixture.replace(calibrationGet, "  if(pathname==='/api/calibration'&&req.method==='POST'){let raw='';for await(const c of req)raw+=c;const sent=JSON.parse(raw);savePosts.push(sent);if(sent.revision!==calibration.revision){res.statusCode=409;res.end('stale');return;}calibration.extra_channels[sent.channel]=sent.calibration.extra_channels[sent.channel]||{};calibration.revision+=1;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(calibration));return;}\n"+calibrationGet);
// Station parameters (backend contract fixture), with the PUTs received.
fixture=fixture.replace("  if(pathname==='/api/checklists'||",\`  if(pathname==='/api/station/parameters'){
    res.setHeader('Content-Type','application/json');
    if(req.method==='PUT'){let raw='';for await(const part of req)raw+=part;const body=JSON.parse(raw);globalThis.parameterPuts.push(body);
      if(body.expected_revision!==globalThis.parameters.revision){res.statusCode=409;res.end(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/put-conflict.json','utf8'));return;}
      for(const [id,value] of Object.entries(body.values)){const p=globalThis.parameters.parameters.find(p=>p.id===id);p.value=value===null?p.default:value;p.configured=value!==null;}
      globalThis.parameters.revision++;}
    const list=structuredClone(globalThis.parameters);for(const p of list.parameters)p.editable=true;list.warnings=[];
    res.end(JSON.stringify(list));return;
  }
  if(pathname==='/api/checklists'||\`);
fixture+=\`try {
 const errors=[],commands=[],artifacts=process.env.GS_UI_ARTIFACTS;
 calibration.version=2;calibration.revision=5;
 globalThis.parameters=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/list-operator.json','utf8'));globalThis.parameterPuts=[];
 // Navigation happens at desktop width; the edits run at each width.
 async function open(storage={}){
  const context=await browser.newContext({viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin,storage})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};if(sessionStorage.getItem('gs-test-seeded'))return;sessionStorage.setItem('gs-test-seeded','1');localStorage.setItem('navigation-style','sidebar');localStorage.setItem('navigation-more-open','true');for(const [k,v] of Object.entries(storage))localStorage.setItem(k,v);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,storage});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>socket.onMessage(data=>commands.push(data)));
  const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>{errors.push('Unexpected native dialog');d.dismiss();});
  await page.goto(origin+'/dashboard');
  return {context,page};
 }
 const fits=page=>page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1);
 // Select everything in the field and delete it: the field stays empty.
 async function clear(page,field){
  await field.click();await page.keyboard.press('ControlOrMeta+a');await page.keyboard.press('Backspace');
  await page.waitForTimeout(150);
  assert.equal(await field.inputValue(),'','the field stays empty while editing (no snap back)');
 }
 async function retype(page,field,text){await clear(page,field);await page.keyboard.type(text);assert.equal(await field.inputValue(),text);}
 const header=page=>page.locator('[data-settings-header]');
 const scope=page=>page.getByRole('navigation',{name:'Settings scope'});
 // The Settings link is in the desktop navigation; on a phone open it from there and narrow again.
 const openSettings=async page=>{const size=page.viewportSize();if(size.width<900)await page.setViewportSize({width:1280,height:size.height});await page.getByRole('link',{name:'Settings',exact:true}).click();await header(page).waitFor();if(size.width<900){await page.setViewportSize(size);await page.waitForTimeout(300);}};
 const oneLine=page=>header(page).evaluate(h=>{const rows=new Set([...h.querySelectorAll(':scope > button, nav li')].filter(e=>e.getClientRects().length).map(e=>Math.round((e.getBoundingClientRect().top+e.getBoundingClientRect().height/2)/12)));return rows.size;});
 const contentTop=page=>page.evaluate(()=>{const h=document.querySelector('[data-settings-header]');return Math.round(h.getBoundingClientRect().bottom);});
 const current=page=>header(page).locator('[aria-current=page]');
 for(const [width,height] of [[1280,1000],[430,932],[320,568]]){
  const wide=width>=900, tag=wide?'desktop':'phone-'+width;
  const {context,page}=await open();
  await page.setViewportSize({width,height});
  await openSettings(page);
  // The first page: the Client / Ground Station choice, "Settings" and Close, no Back.
  await scope(page).getByRole('button',{name:'Client',exact:true}).waitFor();
  await scope(page).getByRole('button',{name:'Ground Station',exact:true}).waitFor();
  await header(page).getByRole('heading',{name:'Settings',exact:true}).waitFor();
  assert.equal(await header(page).locator('[data-settings-back]').count(),0,'the first page has no Back');
  assert.equal(await page.locator('[data-settings-tab]').count(),0,'the sides list is not shown before a side is chosen');
  // One thin header row: at most 8 % of a phone screen.
  if(width===430)assert(await contentTop(page)<=0.08*height,'header bottom '+await contentTop(page)+' px on a 932 px screen');
  if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-choice-'+tag+'.png'});
  // Client: its grouped list. On a phone it is a page; on a wide window the list
  // stays on the left and nothing opens by itself ("Pick a page").
  await scope(page).getByRole('button',{name:'Client',exact:true}).click();
  await page.locator('[data-settings-tab=general]').waitFor();
  for(const heading of ['Device','Data and telemetry','App'])await page.locator('.gs26-settings-group-title').filter({hasText:heading}).first().waitFor();
  const rowHeights=await page.locator('[data-settings-tab]').evaluateAll(rows=>rows.map(r=>r.getBoundingClientRect().height));
  assert(rowHeights.every(h=>h<=56),'single-line rows: '+rowHeights);
  if(wide){
   await current(page).filter({hasText:'Client'}).waitFor();
   assert.equal(await header(page).locator('[data-settings-back]').isVisible(),false,'wide: Back is not shown, the list is beside the page');
   assert.equal(await page.locator('[data-settings-tab][aria-current=page]').count(),0,'wide: no page opens by itself');
   await page.locator('[data-settings-empty]').filter({hasText:'Pick a page'}).waitFor();
   if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-wide-client-nothing-selected.png'});
  }
  else{await current(page).filter({hasText:'Client'}).waitFor();assert.equal(await header(page).locator('[data-settings-back]').count(),1);}
  // A caret lists a row's parts in place; a part opens its page.
  await page.locator('[data-settings-tab=general] + .gs26-settings-row-caret').click();
  await page.locator('[data-settings-subitem="Theme"]').click();
  await current(page).filter({hasText:'General'}).waitFor();
  await page.getByRole('radiogroup',{name:'Theme',exact:true}).waitFor();
  assert.equal(await oneLine(page),1,'Back, path and Close share one row at '+width);
  if(width===430)assert(await contentTop(page)<=0.08*height,'section header bottom '+await contentTop(page)+' px');
  assert(await fits(page),'no horizontal page scroll at '+width);
  if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-general-'+tag+'.png'});
  // Back: one level up (phone): the Client list, then the choice. Escape the same; at the first page Escape closes.
  if(!wide){
   await header(page).locator('[data-settings-back]').click();
   await current(page).filter({hasText:'Client'}).waitFor();
   await page.keyboard.press('Escape');
   await scope(page).waitFor();
  }else{
   // Wide: no "‹ Settings" link beside the list (the path's "Settings" does
   // that); Escape still goes up one level, to the choice.
   assert.equal(await page.locator('[data-settings-to-choice],.gs26-settings-sidebar-up').count(),0,'no second way to the choice');
   await page.keyboard.press('Escape');
   await scope(page).waitFor();
  }
  await page.keyboard.press('Escape');
  await header(page).waitFor({state:'detached'});
  // The system Back (browser Back, Android's back gesture) goes up one level too.
  await openSettings(page);
  await scope(page).getByRole('button',{name:'Client',exact:true}).click();
  await page.locator('[data-settings-tab=general]').waitFor();
  await page.goBack();
  await scope(page).waitFor();
  // A close from a deep Ground Station page forgets it: the next open is the choice again.
  await scope(page).getByRole('button',{name:'Ground Station',exact:true}).click();
  await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Fill & launch',exact:true}).click();
  const card=page.locator('[data-station-parameters-group="Fill system supply"]');await card.waitFor({timeout:30000});
  await current(page).filter({hasText:'Fill & launch'}).waitFor();
  assert.equal(await oneLine(page),1,'one header row on a station page at '+width);
  if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-station-'+tag+'.png'});
  // Typed and not saved: Close asks; Keep editing (the default) keeps the value.
  const param=card.locator('#gs26-station-parameter-n2o_regulator_set_psi');
  await param.fill('612');
  await header(page).locator('[data-settings-close]').click();
  const ask=page.locator('[data-settings-unsaved]');await ask.waitFor();
  assert.match(await ask.innerText(),/Fill system supply/);
  assert.equal(await page.evaluate(()=>document.activeElement?.dataset.settingsKeep!==undefined),true,'Keep editing has the focus');
  if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-unsaved-'+tag+'.png'});
  await page.keyboard.press('Enter');
  await ask.waitFor({state:'detached'});
  assert.equal(await param.inputValue(),'612','the typed value is kept');
  // Close again; only a pointer discards.
  await header(page).locator('[data-settings-close]').click();
  await ask.waitFor();
  await page.getByTestId('settings-discard').click();
  await header(page).waitFor({state:'detached'});
  await openSettings(page);
  await scope(page).waitFor();
  assert.equal(await page.locator('[data-station-section]').count(),0,'reopens on the choice, not the last page');
  assert.equal(globalThis.parameterPuts.length,0,'nothing was saved');
  // "Reopen Settings where I left off" (Client > General), on: a close keeps the page.
  await scope(page).getByRole('button',{name:'Client',exact:true}).click();
  await page.locator('[data-settings-tab=general]').click();
  await page.locator('[data-settings-reopen] input').check();
  if(!wide)await header(page).locator('[data-settings-back]').click();
  await page.locator('[data-settings-tab=map]').click();
  await current(page).filter({hasText:'Map'}).waitFor();
  await header(page).locator('[data-settings-close]').click();
  await header(page).waitFor({state:'detached'});
  await openSettings(page);
  await current(page).filter({hasText:'Map'}).waitFor();
  if(!wide)await header(page).locator('[data-settings-back]').click();
  await page.locator('[data-settings-tab=general]').click();
  await page.locator('[data-settings-reopen] input').uncheck();
  await context.close();
 }
 // Wide window with a typed value not saved: every way off the page asks
 // first (a row in the list beside it, a part of another row, the path,
 // Escape and the browser's or Android's Back). Keep editing keeps the value.
 {
  const {context,page}=await open();
  await page.setViewportSize({width:1280,height:900});
  await openSettings(page);
  await scope(page).getByRole('button',{name:'Ground Station',exact:true}).click();
  const list=page.getByRole('navigation',{name:'Ground Station settings sections'});
  // Nothing opens by itself on this side either.
  await page.locator('[data-settings-empty]').filter({hasText:'Pick a page'}).waitFor();
  assert.equal(await list.locator('[data-station-section][aria-current=page]').count(),0,'wide: no Ground Station page opens by itself');
  if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-wide-station-nothing-selected.png'});
  await list.getByRole('button',{name:'Fill & launch',exact:true}).click();
  const card=page.locator('[data-station-parameters-group="Fill system supply"]');await card.waitFor({timeout:30000});
  const param=card.locator('#gs26-station-parameter-n2o_regulator_set_psi');
  await param.fill('613');
  const ask=page.locator('[data-settings-unsaved]');
  const keep=async how=>{
   await ask.waitFor({timeout:5000}).catch(()=>{throw new Error('no unsaved-changes prompt for '+how);});
   if(artifacts&&how==='a row in the list')await page.screenshot({path:artifacts+'/settings-navigation-wide-unsaved-row.png'});
   await page.keyboard.press('Enter');
   await ask.waitFor({state:'detached'});
   await current(page).filter({hasText:'Fill & launch'}).waitFor();
   assert.equal(await param.inputValue(),'613',how+': the typed value is kept');
  };
  await list.getByRole('button',{name:'Safety',exact:true}).click();
  await keep('a row in the list');
  const caret=list.locator('[data-station-section=loadcells] + .gs26-settings-row-caret');
  if(await caret.getAttribute('aria-expanded')!=='true')await caret.click();
  await list.locator('[data-settings-subitem]').first().click();
  await keep('a part of another row');
  await header(page).locator('nav button').first().click();
  await keep('the path');
  await page.keyboard.press('Escape');
  await keep('Escape');
  await page.goBack();
  await keep('the system Back');
  assert.equal(await page.locator('[data-settings-to-choice],.gs26-settings-sidebar-up').count(),0,'no "‹ Settings" beside the list');
  if(artifacts)await page.screenshot({path:artifacts+'/settings-navigation-wide-side-list.png'});
  // Discard: the row goes ahead.
  await list.getByRole('button',{name:'Safety',exact:true}).click();
  await ask.waitFor();
  await page.getByTestId('settings-discard').click();
  await current(page).filter({hasText:'Safety'}).waitFor();
  assert.equal(globalThis.parameterPuts.length,0,'nothing was saved');
  await context.close();
 }
 // Every part a caret lists is on that page: the list never names what is not there.
 {
  const {context,page}=await open();
  await openSettings(page);
  const missing=[];
  for(const side of ['Client','Ground Station']){
   await scope(page).getByRole('button',{name:side,exact:true}).click();
   const rows=page.locator('.gs26-settings-nav .gs26-settings-row');
   await rows.first().waitFor();
   for(let i=0;i<await rows.count();i++){
    const row=rows.nth(i), caret=row.locator('.gs26-settings-row-caret');
    if(!await caret.count())continue;
    const name=(await row.locator('.gs26-settings-row-open').innerText()).trim();
    if(await caret.getAttribute('aria-expanded')!=='true')await caret.click();
    const parts=await row.locator('xpath=following-sibling::ul[1]//button').allInnerTexts();
    await row.locator('.gs26-settings-row-open').click();
    await current(page).filter({hasText:name}).waitFor();
    await page.waitForTimeout(400);
    // The open page's text, without the list beside it.
    // A part whose station read failed in this fixture (shown as unreadable) is not checked.
    const text=await page.locator('.gs26-settings').evaluate(root=>{const copy=root.cloneNode(true);copy.querySelectorAll('nav,.gs26-settings-sidebar,[data-settings-header]').forEach(n=>n.remove());document.body.append(copy);const t=copy.innerText.toLowerCase();copy.remove();return t;});
    if(process.env.GS_UI_ARTIFACTS)fs.writeFileSync(process.env.GS_UI_ARTIFACTS+'/parts-'+side.replace(' ','-')+'-'+name.replace(/\\W+/g,'-')+'.txt',text);
    if(/unreadable/.test(text))continue;
    for(const part of parts){
     const words=part.toLowerCase().split(/\\s+/).filter(w=>w.length>3).map(w=>w.replace(/(ing|s)$/,''));
     if(!text.includes(part.toLowerCase())&&!words.some(w=>text.includes(w)))missing.push(side+' > '+name+' > '+part);
    }
   }
   await header(page).locator('nav button').first().click();
   await scope(page).waitFor();
  }
  assert.deepEqual(missing,[],'parts named in the list that are not on their page');
  await context.close();
 }
 // Away from a station Settings opens on the Client list (no choice page): covered
 // by src/telemetry_dashboard/settings/settings_navigation.rs and the native mount tests.
 console.log('PASS settings navigation: first page is the Client / Ground Station choice, grouped single-line lists, carets open parts, one thin header row (<= 8 % at 430x932), Back/Escape/system Back one level up, wide list beside the page, close forgets the place unless Reopen is on, unsaved changes ask first; desktop and phone. Was: numeric fields: emptied and retyped without snapping back, checked on blur/Enter/Save, Required with Save disabled, nothing partial saved; station parameter, fill target, calibration known value, history minutes and data filter parameter at desktop and phone widths');
}catch(error){console.error('SETTINGS_NAVIGATION_FAILURE '+String(error));throw error;}finally{if(heldGetRelease)heldGetRelease();for(const release of postReleases.splice(0))release();await browser.close();for(const socket of serverSockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}\`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
`;
script=script.replaceAll('\\`','`');
try{await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings are not behind Actions: with Actions Disabled (the layout's default here) every
// setting stays editable for an account allowed to change it, while Save fill targets
// (a command) stays locked with the reason. A setting that
// matters asks first: the dialog names the setting, the old and new value and what it
// affects; Cancel is focused; Enter, Space and Tab+Enter never confirm; a pointer press on
// "Change setting" saves and the station gets the audit row. An account without the
// permission does not see the setting at all. Screenshots: settings pages with Actions
// Disabled at 430 and 1280, the dialog at 320, 430 and 1280, light and dark.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("const dashboardLayout=example('layout.full');","const dashboardLayout=example('layout.full');dashboardLayout.actions_tab.disable_actions_by_default=true;globalThis.posts=[];globalThis.autoZero={enabled:false,before_launch:false};");
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/station/parameters'){res.setHeader('Content-Type','application/json');res.end(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/list-'+(session.permissions.send_commands?'operator':'viewer')+'.json','utf8'));return;}
  if(pathname==='/api/calibration'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({version:2,kg50_input:'amp2',kg1000_input:'amp1',mcp_vref_v:2.2}));return;}
  if(pathname==='/api/auto_zero'){let raw='';for await(const part of req)raw+=part;if(req.method==='POST'){const body=JSON.parse(raw);globalThis.posts.push({path:pathname,body});Object.assign(globalThis.autoZero,body);}res.setHeader('Content-Type','application/json');res.end(JSON.stringify(globalThis.autoZero));return;}
  if(pathname==='/api/station/settings/confirmations'){let raw='';for await(const part of req)raw+=part;globalThis.posts.push({path:pathname,body:JSON.parse(raw)});res.statusCode=204;res.end();return;}
  if(pathname==='/api/checklists'||`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 async function open(width,height,theme){
  const context=await browser.newContext({viewport:{width,height}});
  await context.addInitScript(({session,origin,theme})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  return {context,page,errors};
 }
 async function section(page,name){
  const link=page.locator('a[aria-label="Settings"]').first();
  await link.waitFor({state:'attached',timeout:60000});
  for(const label of ['Expand sidebar','Show navigation sidebar']){if(await link.isVisible())break;const toggle=page.getByRole('button',{name:label,exact:true});if(await toggle.isVisible())await toggle.click();}
  await link.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
  await list.getByRole('button',{name,exact:true}).click();
 }
 const posts=path=>globalThis.posts.filter(p=>p.path===path);
 const shots=process.env.GS_SETTINGS_SHOTS||artifacts;

 for(const theme of ['default','light']){
  const mode=theme==='light'?'light':'dark';
  for(const [width,height] of [[1280,1000],[430,932],[320,640]]){
   session.roles=['admin'];session.permissions.send_commands=true;session.can_edit_calibration=true;session.can_view_calibration=true;
   globalThis.posts.length=0;Object.assign(globalThis.autoZero,{enabled:false,before_launch:false});
   const {context,page,errors}=await open(width,height,theme);
   const tag=width+'-'+mode;
   if(width!==320){
    // Fill & launch with Actions Disabled: Save fill targets is a command and stays locked
    // with the reason.
    await section(page,'Fill & launch');
    const station=page.locator('.gs26-ground-station-settings');
    await station.locator('.gs-disabled-reason[data-control="save-fill-targets"]').waitFor();
    assert.equal(await station.locator('.gs-disabled-reason[data-control="save-fill-targets"]').innerText(),"Saving unavailable: The station's phase is not known yet: unlock Actions (header toggle) to save.");
    await page.waitForTimeout(300);
    if(shots)await page.screenshot({path:shots+'/fill-launch-actions-disabled-'+tag+'.png',fullPage:true});
    await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(page.getByRole('button',{name:'Back to all Ground Station settings',exact:true}));
   }
   await (width===320?section(page,'Loadcells'):page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Loadcells',exact:true}).click());
   const zero=page.locator('[data-loadcell-zero]');await zero.waitFor();
   const box=zero.locator('input[type=checkbox]').first();
   await page.waitForFunction(()=>{const b=document.querySelector('[data-loadcell-zero] input[type=checkbox]');return b&&!b.disabled;});
   assert.equal(await zero.locator('.gs-disabled-reason').count(),0,'no Actions Disabled reason on a setting');
   await page.locator('[data-setting-select="fill-cutoff-loadcell"]').waitFor();
   assert.equal(await page.locator('[data-setting-select="fill-cutoff-loadcell"]').isDisabled(),false);
   await page.locator('[data-mcp-vref] input').waitFor();
   await page.waitForFunction(()=>!document.querySelector('[data-mcp-vref] input').disabled);
   if(shots&&width!==320)await page.screenshot({path:shots+'/loadcells-actions-disabled-'+tag+'.png',fullPage:true});

   // The dialog: setting, old and new value, what it affects; Cancel focused.
   const dialog=page.locator('[data-setting-confirm="auto_zero"]');
   await box.click();await dialog.waitFor();
   assert.equal(await dialog.locator('[data-setting-from]').innerText(),'Auto-zero before fill and launch: off');
   assert.equal(await dialog.locator('[data-setting-to]').innerText(),'Auto-zero before fill and launch: on');
   assert((await dialog.locator('[data-setting-affects]').innerText()).length>10,'says what it affects');
   await page.waitForFunction(()=>document.activeElement&&document.activeElement.hasAttribute('data-setting-cancel'));
   await page.waitForTimeout(250);
   if(shots)await page.screenshot({path:shots+'/confirm-dialog-'+tag+'.png'});
   const fits=await page.evaluate(()=>{const r=document.querySelector('.gs26-setting-confirm').getBoundingClientRect();return r.left>=0&&r.right<=window.innerWidth+1;});
   assert(fits,tag+': the dialog fits the screen');
   // Enter cancels (never confirms); the box shows the saved state again.
   await page.keyboard.press('Enter');await dialog.waitFor({state:'detached'});
   assert.equal(posts('/api/auto_zero').length,0,'Enter did not save');
   await page.waitForFunction(()=>!document.querySelector('[data-loadcell-zero] input[type=checkbox]').checked);
   // Space cancels too.
   await box.click();await dialog.waitFor();
   await page.waitForFunction(()=>document.activeElement&&document.activeElement.hasAttribute('data-setting-cancel'));
   await page.keyboard.press(' ');await dialog.waitFor({state:'detached'});
   assert.equal(posts('/api/auto_zero').length,0,'Space did not save');
   // Tab never reaches the confirm button nor a control behind the dialog: focus stays on
   // Cancel, so Tab then Enter cancels too.
   await box.click();await dialog.waitFor();
   await page.waitForFunction(()=>document.activeElement&&document.activeElement.hasAttribute('data-setting-cancel'));
   await page.keyboard.press('Tab');
   assert(await page.evaluate(()=>document.activeElement?.hasAttribute('data-setting-cancel')),'Tab keeps focus on Cancel');
   await page.keyboard.press('Enter');await dialog.waitFor({state:'detached'});
   assert.equal(posts('/api/auto_zero').length,0,'Tab+Enter did not save');
   // Escape cancels.
   await box.click();await dialog.waitFor();
   await page.keyboard.press('Escape');await dialog.waitFor({state:'detached'});
   assert.equal(posts('/api/auto_zero').length,0);
   // A pointer press confirms: saved, and the station gets the audit row.
   await box.click();await dialog.waitFor();
   await dialog.getByTestId('setting-confirm-button').click();await dialog.waitFor({state:'detached'});
   await page.waitForFunction(()=>true);
   for(let i=0;i<50&&posts('/api/station/settings/confirmations').length===0;i++)await page.waitForTimeout(100);
   assert.deepEqual(posts('/api/auto_zero').map(p=>p.body),[{enabled:true}]);
   const audit=posts('/api/station/settings/confirmations')[0]?.body;
   assert.equal(audit?.setting,'auto_zero');
   assert.equal(audit?.from,'Auto-zero before fill and launch: off');
   assert.equal(audit?.to,'Auto-zero before fill and launch: on');
   assert(audit?.device,'names the device');
   assert.deepEqual(errors,[]);await context.close();
  }
 }

 // Without the permission the station marks the setting not editable and it is not shown.
 session.roles=[];session.permissions.send_commands=false;session.can_edit_calibration=false;session.can_view_calibration=false;
 {
  const {context,page,errors}=await open(1280,1000,'default');
  const link=page.locator('a[aria-label="Settings"]').first();await link.waitFor({state:'attached',timeout:60000});
  for(const label of ['Expand sidebar','Show navigation sidebar']){if(await link.isVisible())break;const toggle=page.getByRole('button',{name:label,exact:true});if(await toggle.isVisible())await toggle.click();}
  await link.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  await page.waitForTimeout(1500);
  assert.equal(await page.locator('[data-loadcell-zero],[data-mcp-vref],[data-setting-select="fill-cutoff-loadcell"]').count(),0,'no setting without its permission');
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS settings without Actions: with Actions Disabled a permitted account changes settings (Save fill targets stays locked), the confirmation names old and new value and what it affects, Cancel is focused, Enter/Space/Tab+Enter/Escape never confirm, a pointer press saves and logs the audit row, no permission shows no setting; 320/430/1280 light and dark');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

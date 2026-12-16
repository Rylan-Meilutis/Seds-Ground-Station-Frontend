// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Save fill targets needs only command permission while no sequence runs: with the
// station's mission phase Idle and Actions Disabled on (the layout's default here) the
// targets are editable, saving asks first (old and new value, Cancel focused, Enter
// never confirms) and posts only /api/fill_targets and the audit row. While a sequence
// runs (phase Fill) the Actions unlock is still needed and the reason says so.
// Screenshots: Fill & launch with no sequence running and with a fill running, 430 and
// 1280, light and dark.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("const dashboardLayout=example('layout.full');","const dashboardLayout=example('layout.full');dashboardLayout.actions_tab.disable_actions_by_default=true;globalThis.posts=[];");
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/fill_targets'&&req.method==='POST'){let raw='';for await(const part of req)raw+=part;const body=JSON.parse(raw);globalThis.posts.push({path:pathname,body});res.setHeader('Content-Type','application/json');res.end(JSON.stringify(body));return;}
  if(pathname==='/api/station/settings/confirmations'){let raw='';for await(const part of req)raw+=part;globalThis.posts.push({path:pathname,body:JSON.parse(raw)});res.statusCode=204;res.end();return;}
  if(pathname==='/api/checklists'||`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const phase=(name,label)=>({phase:name,label,detailed:name==='fill'?'Fill':'Idle',mode:'flight',fill_activity:name==='fill',since_ms:1});
 async function open(width,height,theme,phaseMessage){
  const context=await browser.newContext({viewport:{width,height}});
  await context.addInitScript(({session,origin,theme})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
  const commands=[];
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(url=>url.pathname==='/ws',s=>{s.onMessage(data=>commands.push(String(data)));queueMicrotask(()=>s.send(JSON.stringify({ty:'MissionPhase',data:phaseMessage})));});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  const link=page.locator('a[aria-label="Settings"]').first();await link.waitFor({state:'attached',timeout:60000});
  for(const label of ['Expand sidebar','Show navigation sidebar']){if(await link.isVisible())break;const toggle=page.getByRole('button',{name:label,exact:true});if(await toggle.isVisible())await toggle.click();}
  await link.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
  await list.getByRole('button',{name:'Fill & launch',exact:true}).click();
  const mission=page.locator('.gs26-station-mission-settings');await mission.waitFor();
  await mission.locator('input[aria-label$="target mass (kg)"]').first().waitFor();
  return {context,page,errors,commands,mission};
 }
 const posts=p=>globalThis.posts.filter(x=>x.path===p);
 session.roles=[];session.permissions.send_commands=true;
 for(const theme of ['default','light']){
  const mode=theme==='light'?'light':'dark';
  for(const [width,height] of [[1280,1000],[430,932]]){
   const tag=width+'-'+mode;
   // No sequence running: editable with Actions Disabled on.
   {
    globalThis.posts.length=0;
    const {context,page,errors,commands,mission}=await open(width,height,theme,phase('idle','Idle'));
    const save=mission.getByRole('button',{name:'Save fill targets',exact:true});
    await page.waitForFunction(()=>{const b=[...document.querySelectorAll('.gs26-station-mission-settings button')].find(e=>e.textContent.trim()==='Save fill targets');return b&&!b.disabled;},null,{timeout:15000});
    assert.equal(await mission.locator('.gs-disabled-reason[data-control="save-fill-targets"]').count(),0,'no lock reason with no sequence running');
    const mass=mission.locator('input[aria-label$="target mass (kg)"]').last();
    assert.equal(await mass.isDisabled(),false);
    if(artifacts)await page.screenshot({path:artifacts+'/fill-targets-no-sequence-'+tag+'.png',fullPage:true});
    await mass.fill('7.5');await mass.press('Tab');
    await save.click();
    const dialog=page.locator('[data-setting-confirm="fill_targets"]');await dialog.waitFor();
    assert.match(await dialog.locator('[data-setting-from]').innerText(),/20/,'names the old value');
    assert.match(await dialog.locator('[data-setting-to]').innerText(),/7\\.5/,'names the new value');
    assert((await dialog.locator('[data-setting-affects]').innerText()).length>10,'says what it affects');
    await page.waitForFunction(()=>document.activeElement&&document.activeElement.hasAttribute('data-setting-cancel'));
    if(artifacts)await page.screenshot({path:artifacts+'/fill-targets-no-sequence-confirm-'+tag+'.png'});
    await page.keyboard.press('Enter');await dialog.waitFor({state:'detached'});
    assert.equal(posts('/api/fill_targets').length,0,'Enter never confirms');
    await save.click();await dialog.waitFor();
    await dialog.getByTestId('setting-confirm-button').click();await dialog.waitFor({state:'detached'});
    for(let i=0;i<50&&posts('/api/station/settings/confirmations').length===0;i++)await page.waitForTimeout(100);
    assert.equal(posts('/api/fill_targets').length,1,'one save');
    assert.equal(posts('/api/fill_targets')[0].body.nitrous.target_mass_kg,7.5);
    assert.equal(posts('/api/station/settings/confirmations')[0]?.body?.setting,'fill_targets','the change is logged');
    assert.deepEqual(globalThis.posts.map(p=>p.path).filter(p=>p!=='/api/fill_targets'&&p!=='/api/station/settings/confirmations'),[],'nothing else is written');
    assert.deepEqual(commands.filter(c=>/"cmd"/.test(c)),[],'no command is sent');
    assert.deepEqual(errors,[]);await context.close();
   }
   // A fill running: the Actions unlock is still needed, with the reason.
   {
    globalThis.posts.length=0;
    const {context,page,errors,mission}=await open(width,height,theme,phase('fill','Fill'));
    const reason=mission.locator('.gs-disabled-reason[data-control="save-fill-targets"]');
    await reason.waitFor();
    assert.equal(await reason.innerText(),'Saving unavailable: A sequence is running and Actions Disabled is on (header toggle).');
    assert.equal(await mission.getByRole('button',{name:'Save fill targets',exact:true}).isDisabled(),true);
    if(artifacts)await page.screenshot({path:artifacts+'/fill-targets-sequence-running-'+tag+'.png',fullPage:true});
    assert.equal(globalThis.posts.length,0);
    assert.deepEqual(errors,[]);await context.close();
   }
  }
 }
 console.log('PASS fill targets with no sequence running: editable with Actions Disabled, confirm first (Enter never confirms), one save plus the audit row and no command; while a fill runs the Actions unlock stays with its reason; 430/1280 light and dark');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

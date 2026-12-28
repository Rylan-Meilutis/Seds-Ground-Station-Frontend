// The station's fill source choices (GET /api/fill_targets `fill_source_choices`): its
// labels win, a disabled source stays listed but not choosable with the reason in its
// label, the selected source's note shows under the field, and a station without the
// list keeps the app's own options. Actual Wasm against the isolated navigation fixture.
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

 let choices=null;
 const label1000='1000 kg loadcell (absolute calibrated value)';
 for(const withChoices of [false,true]){
  session.roles=['admin'];session.permissions.send_commands=true;session.can_edit_calibration=true;session.can_view_calibration=true;
  choices=withChoices?[{value:'kg50',label:'50 kg loadcell (signed calibrated value)',disabled:false,reason:null},
   {value:'kg1000_absolute',label:label1000,disabled:true,reason:'The tank may hold nitrous.',note:'Start fill is refused with this source; the 8.9 kg limit always reads the 50 kg cell.'}]:null;
  const {context,page,errors}=await open(1280,1000,'default');
  await context.route(url=>new URL(url).pathname==='/api/fill_targets',async route=>{
   if(route.request().method()!=='GET'){await route.continue();return;}
   const body={version:1,fill_source:withChoices?'kg1000_absolute':'kg50',nitrogen:{target_mass_kg:10,target_pressure_psi:100},nitrous:{target_mass_kg:20,target_pressure_psi:200}};
   if(choices)body.fill_source_choices=choices;
   await route.fulfill({status:200,contentType:'application/json',body:JSON.stringify(body)});
  });
  await section(page,'Loadcells');
  const select=page.locator('[data-setting-select="fill-cutoff-loadcell"]');await select.waitFor();
  await page.waitForFunction(()=>!document.querySelector('[data-setting-select="fill-cutoff-loadcell"]').disabled);
  const options=await select.locator('option').evaluateAll(list=>list.map(o=>({value:o.value,label:o.textContent,disabled:o.disabled})));
  if(!withChoices){
   assert.deepEqual(options.map(o=>o.disabled),[false,false],'without the list both are choosable');
   assert.equal(await page.locator('[data-fill-source-note]').count(),0,'no note without the list');
  }else{
   assert.deepEqual(options,[{value:'kg50',label:'50 kg loadcell (signed calibrated value)',disabled:false},{value:'kg1000_absolute',label:label1000+' — The tank may hold nitrous.',disabled:true}]);
   assert.equal(await page.locator('[data-fill-source-note]').innerText(),choices[1].note,'the selected source note');
  }
  assert.deepEqual(errors,[]);await context.close();
  console.log('ok   fill source '+(withChoices?'with':'without')+' the station list');
 }
 console.log('PASS fill source choices: station labels, disabled with the reason, the note, nothing new without the list');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

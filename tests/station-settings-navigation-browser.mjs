// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings > Ground Station is a list of category rows (icon, title, one-line summary,
// chevron) like Client settings; each opens its own page with a way back. Categories do
// not overlap (loadcell zeroing is only in Loadcells), check rows keep their label beside
// the box with the (i) at the row's end, labels are sentence case, choices with more than
// three options are selects, a control Actions Disabled blocks says why, and settings are never blocked by it. Desktop and
// phone widths (440 x 956, 375 x 667).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/admin/sequence-access'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({launch_sequence_only:false,enable_blocked_reason:null,disabled_sequences:[],kept_sequences:['Launch'],always_kept:['Abort'],can_change:true,preset_env:''}));return;}
  if(pathname==='/api/admin/physical-panel'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({panel_mode:null,effective_mode:'valves',station_default:'valves',buttons:[],fixed:[],launch_only_note:null,change_blocked_reason:null,can_change:true}));return;}
  if(pathname==='/api/admin/physical-panel/press-test'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({gpio_available:false,message:null,inputs:[]}));return;}
  if(pathname==='/api/system/power'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({station_name:'GroundStation',supported:true,unsupported_reason:null,blocker:null,in_progress:false}));return;}
  if(pathname==='/api/station/pairing'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({role:'primary',paired:false,source:null,error:null,peers:[],fingerprint:null,restart_required:false,can_manage:true,radio_available:true,unpair_available:false,exchange:null,primary_link:null}));return;}
  if(pathname==='/api/station/parameters'){res.setHeader('Content-Type','application/json');res.end(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/list-'+(session.permissions.send_commands?'operator':'viewer')+'.json','utf8'));return;}
  if(pathname==='/api/auto_zero'){res.setHeader('Content-Type','application/json');res.end('{"enabled":false,"before_launch":false}');return;}
  if(pathname==='/api/checklists'||`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const categories=[['Fill & launch','Fill targets'],['Loadcells','Zeroing, DAQ input, fill source, reference, calibration'],['Sequences & limits','GSE sequences and pressure limits'],['Flight','Apogee planner, signal loss'],['Weather','Simulator weather sources, manual entry'],['Network & clocks','Shared settings, clocks'],['Safety','Proximity lock, safety rules'],['Mode','Operating mode, simulation'],['Users and permissions','Accounts, roles, permissions, passwords'],['Station pairing','RRLS or primary, extra hardware'],['Station locations','Stations, pad, FC launch site, rocket'],['Sequence access','Who may run each sequence'],['Physical panel','Panel button assignments, press test'],['Station power','Reboot or power off the station']];
 async function open(width,height){
  const context=await browser.newContext({viewport:{width,height}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  return {context,page,errors};
 }
 async function settings(page){
  const link=page.locator('a[aria-label="Settings"]').first();
  await link.waitFor({state:'attached',timeout:60000});
  for(const name of ['Expand sidebar','Show navigation sidebar']){if(await link.isVisible())break;const toggle=page.getByRole('button',{name,exact:true});if(await toggle.isVisible())await toggle.click();}
  await link.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
  return list;
 }
 const station=page=>page.locator('.gs26-ground-station-settings');
 // Back is in the header on a phone; a wide window keeps the list beside the page (no Back).
 const back=page=>({click:async()=>{const b=page.getByRole('button',{name:'Back to all Ground Station settings',exact:true});if(await b.count()&&await b.isVisible())await b.click();},waitFor:()=>page.locator('[data-settings-header] [aria-current=page]').waitFor()});
 async function fits(page,label){
  const overflow=await page.evaluate(()=>document.scrollingElement.scrollWidth-window.innerWidth);
  assert(overflow<=1,label+': no horizontal page scroll ('+overflow+')');
 }
 async function noUppercase(page,label){
  const shouting=await station(page).evaluate(root=>[...root.querySelectorAll('*')].filter(e=>e.childElementCount===0&&e.textContent.trim()&&getComputedStyle(e).textTransform==='uppercase').map(e=>e.textContent.trim()).slice(0,5));
  assert.deepEqual(shouting,[],label+': sentence case, nothing set in capitals');
 }
 // A category page holds its controls: a page whose only content is buttons that open
 // another screen ("Open …") fails.
 async function notOnlyOpenButtons(page,label){
  const report=await station(page).evaluate(root=>{
   const body=[...root.querySelectorAll('*')].filter(e=>!e.closest('[data-settings-header],.gs26-settings-sections'));
   const visible=e=>!!(e.offsetWidth||e.offsetHeight||e.getClientRects().length);
   const fields=body.filter(e=>visible(e)&&e.matches('input,select,textarea,details,table,ul,ol,[role=switch],[data-proximity-status]')).length;
   const buttons=body.filter(e=>visible(e)&&e.matches('button')).map(b=>(b.getAttribute('aria-label')||b.textContent||'').trim());
   const working=buttons.filter(t=>!/^Open /.test(t)&&!/^About /.test(t)).length;
   return {fields,buttons,working};
  });
  assert(report.fields+report.working>0,label+': a category page with only "Open …" buttons: '+JSON.stringify(report.buttons));
 }
 async function noBigButtonGroups(page,label){
  // A choice of more than three options is a select, not a row of toggle buttons.
  const groups=await station(page).evaluate(root=>{const parents=new Map();for(const b of root.querySelectorAll('button[aria-pressed]')){const p=b.parentElement;parents.set(p,(parents.get(p)||0)+1);}return [...parents.values()].filter(n=>n>3).length;});
  assert.equal(groups,0,label+': no group of more than three toggle buttons');
 }

 for(const [width,height,tag] of [[1280,1000,'desktop'],[440,956,'phone-440'],[375,667,'phone-375']]){
  session.roles=['admin'];session.permissions.send_commands=true;
  const {context,page,errors}=await open(width,height);
  const list=await settings(page);
  // The list: one single-line row per category (icon and title, what it holds in
  // its tooltip), in groups; a caret lists a category's parts, else a chevron.
  const rows=list.locator('[data-station-section]');
  assert.equal(await rows.count(),categories.length);
  for(const [index,[title,summary]] of categories.entries()){
   const row=rows.nth(index);
   assert.equal(await row.getAttribute('aria-label'),title);
   assert.equal((await row.innerText()).trim(),title);
   assert.equal(await row.getAttribute('title'),summary);
   assert.equal(await row.locator('svg').count(),1,'an icon');
   assert.equal(await row.locator('xpath=..').locator('.gs26-settings-chevron, .gs26-settings-row-caret').count(),1,'a chevron or a caret');
  }
  // Rows stack one per line at every width (no wrapped rows of pills).
  const tops=await rows.evaluateAll(n=>n.map(e=>e.getBoundingClientRect()).map(r=>[Math.round(r.left),Math.round(r.width)]));
  assert(tops.every(([left,w])=>left===tops[0][0]&&w===tops[0][1]),'every row the same width in one column');
  // Where settings are kept is one note in Client → Maintenance → Storage, not under every list.
  assert.equal(await page.locator('[data-settings-saved-note]').count(),0,'no storage note under the Ground Station list');
  await fits(page,tag+' list');
  if(artifacts)await page.screenshot({path:artifacts+'/station-settings-list-'+tag+'.png'});
  // Every category opens its own page, titled, and Back returns to the list.
  for(const [title] of categories){
   await list.getByRole('button',{name:title,exact:true}).click();
   await page.locator('[data-settings-header]').getByRole('heading',{name:title,exact:true}).waitFor();
   if(width<900)assert.equal(await list.count(),0,'on a phone the list is replaced by the page');
   await page.waitForTimeout(400);
   await fits(page,tag+' '+title);await noUppercase(page,tag+' '+title);await noBigButtonGroups(page,tag+' '+title);
   await notOnlyOpenButtons(page,tag+' '+title);
   if(artifacts&&tag!=='desktop')await page.screenshot({path:artifacts+'/station-settings-'+tag+'-'+title.replace(/[^a-z]+/gi,'-').toLowerCase()+'.png',fullPage:true});
   await back(page).click();await list.waitFor();
  }
  // Categories do not overlap: loadcell zeroing is in Loadcells only.
  await list.getByRole('button',{name:'Fill & launch',exact:true}).click();
  await station(page).getByRole('heading',{name:'Fill targets',exact:true}).waitFor();
  assert.equal(await page.locator('[data-loadcell-zero]').count(),0,'no loadcell zero under Fill & launch');
  // The flight and weather profile card is gone (weather comes from the Weather section).
  assert.equal(await station(page).getByRole('button',{name:'Apply to flight computer',exact:true}).count(),0);
  assert.equal(await station(page).getByRole('heading',{name:'Flight and weather profile',exact:true}).count(),0);
  // The station's parameter list renders inside the same page.
  await station(page).locator('[data-station-parameters-group="Fill system supply"]').waitFor();
  await back(page).click();
  await list.getByRole('button',{name:'Loadcells',exact:true}).click();
  const zero=page.locator('[data-loadcell-zero]');await zero.waitFor();
  // Check rows: the label stays beside its box and every (i) sits at the row's end.
  for(const row of await zero.locator('.gs26-check-row').all()){
   const box=await row.locator('input[type=checkbox]').boundingBox(),label=await row.locator('label').boundingBox(),info=await row.locator('.gs26-info-button').boundingBox();
   const text=await row.locator('label').evaluate(l=>{const r=document.createRange();r.selectNodeContents(l);const rects=[...r.getClientRects()].filter(x=>x.width>0);return rects.map(x=>x.left);});
   assert(Math.min(...text.slice(1))>box.x+box.width-1,'no label line starts under the checkbox');
   assert(info.x>=label.x+label.width-1,'(i) after the label');
  }
  const infoRights=await zero.locator('.gs26-check-row .gs26-info-button').evaluateAll(n=>n.map(e=>Math.round(e.getBoundingClientRect().right)));
  assert(infoRights.every(r=>Math.abs(r-infoRights[0])<=1),'the (i) buttons line up: '+infoRights);
  if(artifacts)await zero.screenshot({path:artifacts+'/station-settings-loadcell-zero-'+tag+'.png'});
  await back(page).click();

  // Actions Disabled: the blocked controls say why, in the app's disabled-reason style.
  if(tag==='desktop'){
   await page.getByRole('button',{name:'Close',exact:true}).click();
   await page.getByRole('button',{name:'Actions Enabled',exact:true}).click();
   await settings(page);
  }
  if(tag==='desktop'){
   await list.getByRole('button',{name:'Fill & launch',exact:true}).click();
   assert.equal(await station(page).locator('.gs-disabled-reason[data-control="save-fill-targets"]').innerText(),"Saving unavailable: The station's phase is not known yet: unlock Actions (header toggle) to save.");
   if(artifacts)await page.screenshot({path:artifacts+'/station-settings-actions-disabled-desktop.png',fullPage:true});
   await back(page).click();
   await list.getByRole('button',{name:'Loadcells',exact:true}).click();
   await page.locator('[data-loadcell-zero] input[type=checkbox]').first().waitFor();
   // Settings, not actions: automatic zero, the fill source and the DAQ reference stay editable.
   assert.equal(await page.locator('[data-loadcell-zero] .gs-disabled-reason').count(),0,'no Actions Disabled reason on a setting');
   // Enabled once the station's automatic zero state has loaded.
   await page.waitForFunction(()=>{const boxes=[...document.querySelectorAll('[data-loadcell-zero] input[type=checkbox]')];return boxes.length===2&&boxes.every(b=>!b.disabled);},null,{timeout:15000});
   await page.locator('[data-setting-select="fill-cutoff-loadcell"]').waitFor();
   assert.equal(await page.locator('[data-setting-select="fill-cutoff-loadcell"]').isDisabled(),false,'fill source is a setting');
   // "Ground Station" in the path returns to the list.
   await page.locator('[data-settings-header]').getByRole('button',{name:'Ground Station',exact:true}).click();
   await list.waitFor();
  }
  assert.deepEqual(errors,[]);await context.close();
 }

 // Only what the account may change (the station's /api/station/settings/access): no
 // read-only, disabled or "needs permission" rows, and no category left empty.
 const readOnlyText=/Read only|Administrator required|administrator only|requires command permission|permission is required|access is required|cannot change|An administrator (changes|can pair)|need an administrator/i;
 async function sectionsOf(list){return list.locator('[data-station-section]').evaluateAll(b=>b.map(x=>x.getAttribute('aria-label')));}
 async function visit(page,list,name,label){
  await list.getByRole('button',{name,exact:true}).click();
  const body=station(page);await back(page).waitFor();await page.waitForTimeout(1200);
  const text=await body.innerText();
  assert.doesNotMatch(text,readOnlyText,label+' '+name+': no read-only or needs-permission copy');
  assert.equal(await body.locator('fieldset:disabled [data-station-parameter],[data-station-parameters-readonly],[data-planner-read-only]').count(),0,label+' '+name);
  return body;
 }
 // View only: nothing of the station's to change; the proximity lock status.
 {
  session.roles=[];session.permissions.send_commands=false;session.allowed_commands=[];session.can_view_calibration=false;session.can_edit_calibration=false;
  const {context,page,errors}=await open(375,667);
  const list=await settings(page);
  assert.deepEqual(await sectionsOf(list),['Safety'],'view only: only the section it can use, no empty categories');
  const body=await visit(page,list,'Safety','view-only');
  // The station's lock status; this device's choices are in Settings > Account.
  await body.locator('[data-proximity-status]').waitFor();
  assert.equal(await body.locator('[data-proximity-user]').count(),0,'this device is under Account');
  assert.equal(await body.locator('[data-proximity-enabled]').count(),0,'no station proximity settings');
  assert.equal(await body.locator('[data-station-parameter]').count(),0);
  if(artifacts)await page.screenshot({path:artifacts+'/settings-access-view-only.png',fullPage:true});
  assert.deepEqual(errors,[]);await context.close();
 }
 // An operator (command permission; command list Abort and StationMode; no calibration or
 // clock permission): its settings only.
 {
  session.roles=[];session.permissions.send_commands=true;session.allowed_commands=['Abort','StationMode'];
  const {context,page,errors}=await open(1280,1000);
  const list=await settings(page);
  assert.deepEqual(await sectionsOf(list),['Fill & launch','Loadcells','Sequences & limits','Flight','Weather','Network & clocks','Safety','Mode']);
  let body=await visit(page,list,'Fill & launch','operator');
  await body.getByRole('heading',{name:'Fill targets',exact:true}).waitFor();
  await body.locator('[data-station-parameter="n2o_regulator_set_psi"]').waitFor();
  assert.equal(await body.locator('[data-launch-site]').count(),0,'the launch site is with the station locations');
  if(artifacts)await page.screenshot({path:artifacts+'/settings-access-operator.png',fullPage:true});
  await back(page).click();
  body=await visit(page,list,'Loadcells','operator');
  await body.getByLabel('Fill cutoff loadcell',{exact:true}).waitFor();
  assert.equal(await body.getByLabel('50 kg input',{exact:true}).count(),0,'no calibration-edit settings');
  assert.equal(await body.locator('[data-loadcell-zero],[data-mcp-vref]').count(),0);
  assert.equal(await body.getByRole('button',{name:'Open Calibration page',exact:true}).count(),0);
  await back(page).click();
  body=await visit(page,list,'Sequences & limits','operator');
  await back(page).click();
  body=await visit(page,list,'Network & clocks','operator');
  assert.equal(await body.getByRole('heading',{name:'Station clocks',exact:true}).count(),0);
  assert.equal(await body.getByRole('heading',{name:'Station pairing',exact:true}).count(),0);
  await back(page).click();
  body=await visit(page,list,'Safety','operator');
  assert.equal(await body.locator('[data-proximity-enabled]').count(),0);
  assert.deepEqual(errors,[]);await context.close();
 }
 // An administrator: everything.
 {
  session.roles=['admin'];session.permissions.send_commands=true;session.allowed_commands=[];
  const {context,page,errors}=await open(1280,1000);
  const list=await settings(page);
  assert.deepEqual(await sectionsOf(list),categories.map(([name])=>name));
  await list.getByRole('button',{name:'Safety',exact:true}).click();
  await station(page).locator('[data-proximity-enabled]').waitFor();
  if(artifacts)await page.screenshot({path:artifacts+'/settings-access-admin.png',fullPage:true});
  assert.deepEqual(errors,[]);await context.close();
 }
 // Every former administration console and pairing function, directly in its category.
 {
  session.roles=['admin'];session.permissions.send_commands=true;session.allowed_commands=[];
  const {context,page,errors}=await open(1280,1000);
  const list=await settings(page);
  const reach=[
   ['Users and permissions','[aria-label="Users and permissions"]'],
   ['Station pairing','[aria-label="Station pairing"]'],
   ['Station locations','[aria-label="Station locations"]'],
   ['Sequence access','[aria-label="Sequences"]'],
   ['Physical panel','[aria-label="Physical panel"]'],
   ['Station power','.admin-power'],
  ];
  for(const [title,selector] of reach){
   await list.getByRole('button',{name:title,exact:true}).click();
   await station(page).locator(selector).first().waitFor({state:'attached'});
   assert.equal(await station(page).getByRole('button',{name:/^Open (administration console|Station pairing)$/}).count(),0,title+': no extra screen');
   if(title==='Users and permissions'){
    await station(page).getByText('Add user',{exact:true}).click();
    await station(page).getByRole('button',{name:'Create account',exact:true}).waitFor();
   }
   if(title==='Station locations')await station(page).getByRole('button',{name:'Save positions',exact:true}).waitFor();
   if(artifacts)await page.screenshot({path:artifacts+'/settings-admin-'+title.replace(/[^a-z]+/gi,'-').toLowerCase()+'.png',fullPage:true});
   await back(page).click();await list.waitFor();
  }
  assert.equal(await page.getByText('Administration console',{exact:true}).count(),0,'no console card');
  // Dashboard views (the console's other link) are arranged in Client settings > Layout.
  assert.deepEqual(errors,[]);await context.close();
 }
 // A place saved by an older version (the old console's page) is ignored and removed:
 // Settings always opens at its root on Client.
 {
  const {context,page,errors}=await open(1280,1000);
  await page.evaluate(()=>{localStorage.setItem('settings-scope','station');localStorage.setItem('station-settings-section','administration');localStorage.setItem('station-settings-open','1');});
  await page.reload();
  const link=page.locator('a[aria-label="Settings"]').first();await link.waitFor({state:'attached',timeout:60000});await link.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Client',exact:true}).waitFor();
  assert.equal(await page.locator('[data-settings-back]').count(),0,'the root has no Back');
  assert.deepEqual(await page.evaluate(()=>['settings-scope','station-settings-section','station-settings-open'].map(k=>localStorage.getItem(k))),[null,null,null]);
  assert.deepEqual(errors,[]);await context.close();
 }
 // A non-administrator sees none of the administration categories.
 {
  session.roles=[];session.permissions.send_commands=true;session.allowed_commands=['Abort','StationMode'];
  const {context,page,errors}=await open(1280,1000);
  const list=await settings(page);
  for(const title of ['Users and permissions','Station pairing','Station locations','Sequence access','Physical panel','Station power'])
   assert.equal(await list.getByRole('button',{name:title,exact:true}).count(),0,title);
  assert.deepEqual(errors,[]);await context.close();
  session.roles=['admin'];session.permissions.send_commands=true;session.allowed_commands=[];
 }
 console.log('PASS Ground Station settings (administration categories reachable directly, none for others, old administration page redirects, no "Open …"-only page): category list like Client (icon, title, summary, chevron), each category a page with Back, no overlap, check rows, sentence case, selects for long choices, Actions Disabled reasons, only the settings each account may change (view-only, operator, administrator), at 1280, 440 and 375 px');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

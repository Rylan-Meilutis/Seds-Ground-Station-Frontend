// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings > Ground Station renders the station's generic parameter list (regulator set
// pressures and the like, backend contract fixture station-parameters/list-operator): one
// card per group in the section each parameter names, help behind (i), checked edits saved
// with the list's revision, the station's refusals shown, read only without command
// permission, and the station's supply warning (a fill target above its regulator) shown,
// cleared and followed live. Desktop and phone widths.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
// The station's list, its rule (range, command permission) and the requests it received.
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/station/parameters'){
    res.setHeader('Content-Type','application/json');
    if(req.method==='PUT'){
      let raw='';for await(const part of req)raw+=part;const body=JSON.parse(raw);globalThis.parameterPuts.push(body);
      if(globalThis.parameterRefuse==='forbidden'||!session.permissions.send_commands){res.statusCode=403;res.end(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/put-forbidden.json','utf8'));return;}
      if(body.expected_revision!==globalThis.parameters.revision){res.statusCode=409;res.end(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/put-conflict.json','utf8'));return;}
      for(const [id,value] of Object.entries(body.values)){const p=globalThis.parameters.parameters.find(p=>p.id===id);
        // The station's own rule may be stricter than the form's: it has the last word.
        const max=id==='n2_bottle_psi'?3000:p.max;
        if(value!==null&&(value<p.min||value>max)){res.statusCode=422;res.end(JSON.stringify({error:p.label+' must be between '+p.min+' and '+max+' '+p.unit+'.'}));return;}}
      for(const [id,value] of Object.entries(body.values)){const p=globalThis.parameters.parameters.find(p=>p.id===id);p.value=value===null?p.default:value;p.configured=value!==null;p.updated_by=value===null?null:'ui-test';p.updated_at_ms=value===null?null:Date.now();}
      globalThis.parameters.revision++;
    }
    const list=structuredClone(globalThis.parameters);for(const p of list.parameters)p.editable=!!session.permissions.send_commands;
    // The station's supply warning: the nitrous fill target above the N2O regulator.
    const reg=list.parameters.find(p=>p.id==='n2o_regulator_set_psi').value,target=globalThis.nitrousFillTarget;
    list.warnings=target>reg?[{id:'n2o_fill_target',target:'N2O fill target',target_psi:target,regulator:'n2o_regulator_set_psi',regulator_label:'N2O regulator set pressure',regulator_psi:reg,sections:['mission'],message:'N2O fill target '+target+' psi is above the N2O regulator set pressure '+reg+" psi; it can't be reached."}]:[];
    res.end(JSON.stringify(list));return;
  }
  if(pathname==='/api/checklists'||`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const fresh=()=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/station-parameters/list-operator.json','utf8'));
 globalThis.parameters=fresh();globalThis.parameterPuts=[];globalThis.parameterRefuse=null;globalThis.nitrousFillTarget=750;
 async function open(width,{section=true}={}){
  const context=await browser.newContext({viewport:{width,height:width<600?844:1000}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  // The sidebar may start collapsed (phone width): expand it to reach Settings.
  const settings=page.locator('a[aria-label="Settings"]').first();
  await settings.waitFor({state:'attached',timeout:60000});
  for(const name of ['Expand sidebar','Show navigation sidebar']){
   if(await settings.isVisible())break;
   const toggle=page.getByRole('button',{name,exact:true});
   if(await toggle.isVisible())await toggle.click();
  }
  await settings.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  if(!section)return {context,page,errors};
  await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Fill & launch',exact:true}).click();
  const card=page.locator('[data-station-parameters-group="Fill system supply"]');await card.waitFor({timeout:30000});
  return {context,page,errors,card};
 }
 const field=(card,id)=>card.locator('#gs26-station-parameter-'+id);
 async function fits(page,card,width){
  const overflow=await page.evaluate(()=>document.scrollingElement.scrollWidth-window.innerWidth);
  assert(overflow<=1,'no horizontal page scroll at '+width+' px ('+overflow+')');
  const inside=await card.evaluate(e=>{const box=e.getBoundingClientRect();return [...e.querySelectorAll('input,button,label')].every(n=>n.getBoundingClientRect().right<=box.right+1);});
  assert(inside,'the card holds its controls at '+width+' px');
 }

 for(const width of [1280,390]){
  const tag=width<600?'phone':'desktop';
  globalThis.parameters=fresh();globalThis.parameterPuts=[];globalThis.parameterRefuse=null;globalThis.nitrousFillTarget=750;
  session.roles=['admin'];session.permissions.send_commands=true;
  // Render: the station's three parameters, in its order, with units, defaults and help behind (i).
  {
   const {context,page,errors,card}=await open(width);
   const rows=card.locator('[data-station-parameter]');
   assert.deepEqual(await rows.evaluateAll(n=>n.map(e=>e.dataset.stationParameter)),['n2_regulator_set_psi','n2o_regulator_set_psi','n2_bottle_psi']);
   assert.equal(await field(card,'n2o_regulator_set_psi').inputValue(),'750');
   assert.equal(await field(card,'n2o_regulator_set_psi').getAttribute('max'),'1500');
   assert.match(await card.innerText(),/N2O regulator set pressure/);
   assert.match(await card.innerText(),/Default \\(750 psi\\)/);
   assert.equal(await card.locator('[data-station-parameters-readonly]').count(),0);
   await card.getByRole('button',{name:'About N2O regulator set pressure',exact:true}).click();
   const dialog=page.getByRole('dialog',{name:'N2O regulator set pressure'});await dialog.waitFor();
   assert.match(await dialog.innerText(),/No fill, vent, dump or abort decision uses it/);
   await dialog.getByRole('button',{name:'Close',exact:true}).click();await dialog.waitFor({state:'detached'});
   assert.equal(await card.locator('[data-station-parameters-save]').isDisabled(),true,'nothing to save yet');
   await fits(page,card,width);
   if(artifacts)await page.screenshot({path:artifacts+'/station-parameters-'+tag+'.png',fullPage:true});

   // Validation: out of range is flagged in the form and cannot be sent.
   await field(card,'n2o_regulator_set_psi').fill('2000');
   const problem=card.locator('[data-station-parameter-error]');await problem.waitFor();
   assert.equal(await problem.innerText(),'N2O regulator set pressure must be between 0 and 1500 psi.');
   assert.equal(await field(card,'n2o_regulator_set_psi').getAttribute('aria-invalid'),'true');
   assert.equal(await card.locator('[data-station-parameters-save]').isDisabled(),true);
   if(artifacts)await card.screenshot({path:artifacts+'/station-parameters-invalid-'+tag+'.png'});
   assert.equal(globalThis.parameterPuts.length,0,'nothing sent');

   // Edit: the changed value alone, with the list's revision; the card shows who set it.
   await field(card,'n2o_regulator_set_psi').fill('650');
   await problem.waitFor({state:'detached'});
   await card.locator('[data-station-parameters-save]').click();await page.getByTestId('setting-confirm-button').click();
   await card.locator('[data-station-parameters-result="saved"]').waitFor();
   assert.deepEqual(globalThis.parameterPuts.at(-1),{expected_revision:0,values:{n2o_regulator_set_psi:650}});
   assert.equal(await field(card,'n2o_regulator_set_psi').inputValue(),'650');
   assert.match(await card.locator('[data-station-parameter="n2o_regulator_set_psi"]').innerText(),/Set by ui-test; default 750 psi/);
   // Below the 750 psi nitrous fill target: the station's warning, with both values (a warning only).
   const supply=page.locator('[data-station-supply-warning="n2o_fill_target"]');
   await supply.waitFor();
   assert.equal(await supply.innerText(),"N2O fill target 750 psi is above the N2O regulator set pressure 650 psi; it can't be reached.");
   assert.equal(await supply.getAttribute('role'),'alert');
   if(artifacts)await page.locator('[data-station-supply-warnings]').screenshot({path:artifacts+'/station-parameters-supply-warning-'+tag+'.png'});
   if(artifacts)await card.screenshot({path:artifacts+'/station-parameters-saved-'+tag+'.png'});

   // The station refuses a value the form allows: its message is shown, nothing changes.
   await field(card,'n2_bottle_psi').fill('5000');
   await card.locator('[data-station-parameters-save]').click();await page.getByTestId('setting-confirm-button').click();
   const refused=card.locator('[data-station-parameters-result="refused"]');await refused.waitFor();
   assert.equal(await refused.innerText(),'Not saved: N2 bottle pressure must be between 0 and 3000 psi.');
   assert.equal(globalThis.parameters.parameters.find(p=>p.id==='n2_bottle_psi').value,2200);

   // Use default: sent as null.
   await card.getByRole('button',{name:'Discard changes',exact:true}).click();
   await card.locator('[data-station-parameter="n2o_regulator_set_psi"]').getByRole('button',{name:'Use default',exact:true}).click();
   await card.locator('[data-station-parameters-save]').click();await page.getByTestId('setting-confirm-button').click();
   await card.locator('[data-station-parameters-result="saved"]').waitFor();
   assert.deepEqual(globalThis.parameterPuts.at(-1),{expected_revision:1,values:{n2o_regulator_set_psi:null}});
   assert.equal(await field(card,'n2o_regulator_set_psi').inputValue(),'750');
   // Back at 750 psi: the warning clears.
   await supply.waitFor({state:'detached'});
   // The fill target changed elsewhere (another client, the fill targets page): the open page follows.
   globalThis.nitrousFillTarget=800;
   await supply.waitFor({timeout:10000});
   assert.equal(await supply.innerText(),"N2O fill target 800 psi is above the N2O regulator set pressure 750 psi; it can't be reached.");
   globalThis.nitrousFillTarget=750;
   await supply.waitFor({state:'detached',timeout:10000});

   // Permission denied by the station (an account changed under the page): its refusal.
   globalThis.parameterRefuse='forbidden';
   await field(card,'n2_regulator_set_psi').fill('900');
   await card.locator('[data-station-parameters-save]').click();await page.getByTestId('setting-confirm-button').click();
   await refused.waitFor();
   assert.match(await refused.innerText(),/requires command permission/);
   globalThis.parameterRefuse=null;
   assert.deepEqual(errors,[]);await context.close();
  }

  // A boolean row (control "boolean", choices On/Off) is a switch, not a number field.
  // Flipping it only stages the change: nothing is sent until Save and its confirmation.
  {
   globalThis.parameters=fresh();globalThis.parameterPuts=[];
   const {context,page,errors}=await open(width,{section:false});
   await page.getByRole('navigation',{name:'Ground Station settings sections'}).locator('[data-station-section="network"]').click();
   const card=page.locator('[data-station-parameters-group="Stream audio"]');await card.waitFor({timeout:30000});
   const toggle=card.getByRole('switch',{name:'Level crew voices in the stream',exact:true});
   assert.equal(await toggle.isChecked(),true);
   assert.equal(await card.locator('[data-station-parameter="stream_voice_levelling"] input[type="number"],[data-station-parameter="stream_voice_levelling"] input[inputmode]').count(),0,'no number field');
   assert.match(await card.locator('[data-station-parameter="stream_voice_levelling"]').innerText(),/On/);
   assert.equal(await field(card,'stream_voice_level_dbfs').inputValue(),'-20');
   await toggle.focus();await page.keyboard.press('Space');
   assert.equal(await toggle.isChecked(),false);
   assert.match(await card.locator('[data-station-parameter="stream_voice_levelling"]').innerText(),/Off/);
   await page.waitForTimeout(2500);
   assert.equal(globalThis.parameterPuts.length,0,'a switch press sends nothing by itself');
   await card.locator('[data-station-parameters-save]').click();
   const confirm=page.getByTestId('setting-confirm-button');await confirm.waitFor();
   assert.equal(globalThis.parameterPuts.length,0,'nothing before the confirmation');
   await confirm.click();
   await card.locator('[data-station-parameters-result="saved"]').waitFor();
   assert.deepEqual(globalThis.parameterPuts.at(-1),{expected_revision:0,values:{stream_voice_levelling:0}});
   assert.equal(await toggle.isChecked(),false);
   await fits(page,card,width);
   if(artifacts)await card.screenshot({path:artifacts+'/station-parameters-switch-'+tag+'.png'});
   assert.deepEqual(errors,[]);await context.close();
  }

  // No command permission: the parameters are not shown at all (no read-only card), and
  // Fill & launch, left with nothing this account may change, is not listed.
  {
   session.roles=[];session.permissions.send_commands=false;
   const {context,page,errors}=await open(width,{section:false});
   const sections=page.getByRole('navigation',{name:'Ground Station settings sections'});await sections.waitFor();
   await sections.getByRole('button',{name:'Safety',exact:true}).waitFor();
   assert.equal(await sections.getByRole('button',{name:'Fill & launch',exact:true}).count(),0);
   assert.equal(await page.locator('[data-station-parameters-group],[data-station-parameters-readonly]').count(),0);
   assert.deepEqual(errors,[]);await context.close();
   session.roles=['admin'];session.permissions.send_commands=true;
  }
 }
 console.log('PASS station parameters in Settings > Ground Station > Fill & launch (render, help, validation, save, supply warning shown, cleared and followed live, station refusal, defaults, permission denied, hidden without permission, boolean switch saved only through Save) at 1280 and 390 px');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

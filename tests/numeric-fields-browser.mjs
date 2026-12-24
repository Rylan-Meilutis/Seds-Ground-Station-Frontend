// Actual production Wasm against a synthetic station. No hardware or commands.
// Numeric fields can be emptied and retyped: select all, delete, type a new
// value. The field keeps what is typed ("" included) and never snaps back; the
// value is checked on blur, Enter or Save, and nothing partial is written to
// the station or to this device. An empty required field says "Required" and
// its Save waits. Covered: a station parameter and a fill target (Settings >
// Ground Station > Fill & launch), a calibration known value, the custom
// history minutes and a data filter parameter (Settings > Client). The manual
// rocket position is in tests/station-positions-browser.mjs. Desktop and phone.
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
 const widths=[1280,390];

 for(const width of widths){
  const tag=width<600?'phone':'desktop';
  // Station parameter and fill target: Settings > Ground Station > Fill & launch.
  {
   const {context,page}=await open();
   await page.getByRole('link',{name:'Settings',exact:true}).click();
   await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
   await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Fill & launch',exact:true}).click();
   const card=page.locator('[data-station-parameters-group="Fill system supply"]');await card.waitFor({timeout:30000});
   await page.setViewportSize({width,height:width<600?844:1000});
   const param=card.locator('#gs26-station-parameter-n2o_regulator_set_psi'),save=card.locator('[data-station-parameters-save]');
   const putsBefore=globalThis.parameterPuts.length;
   await clear(page,param);
   await card.locator('[data-station-parameter-error]').getByText('N2O regulator set pressure is required.',{exact:true}).waitFor();
   assert.equal(await param.getAttribute('aria-invalid'),'true');
   assert(await save.isDisabled(),'Save waits for a value');
   await param.blur();await page.waitForTimeout(200);
   assert.equal(await param.inputValue(),'','leaving the empty field keeps it empty');
   assert.equal(globalThis.parameterPuts.length,putsBefore,'nothing sent for an empty field');
   const next=width<600?'640':'645';
   await retype(page,param,next);
   await card.locator('[data-station-parameter-error]').waitFor({state:'detached'});
   await save.click();await save.page().getByTestId('setting-confirm-button').click();await card.locator('[data-station-parameters-result="saved"]').waitFor();
   assert.deepEqual(globalThis.parameterPuts.at(-1).values,{n2o_regulator_set_psi:Number(next)});
   assert.equal(await param.inputValue(),next);

   const mass=page.getByLabel('Nitrous target mass (kg)',{exact:true}),saveTargets=page.getByRole('button',{name:'Save fill targets',exact:true});
   const before=fillTargets.nitrous.target_mass_kg;
   await clear(page,mass);
   assert.equal(fillTargets.nitrous.target_mass_kg,before,'nothing written while typing');
   await mass.press('Tab');
   assert.equal(await mass.inputValue(),'','an empty target is not refilled with the old value');
   await page.locator('[data-number-error]').filter({hasText:'Required'}).first().waitFor();
   assert.equal(await mass.getAttribute('aria-invalid'),'true');
   assert(await saveTargets.isDisabled(),'Save waits for a target');
   await page.getByText('Saving unavailable: Nitrous target mass (kg): Required',{exact:true}).waitFor();
   if(artifacts)await page.screenshot({path:artifacts+'/numeric-fields-required-'+tag+'.png',fullPage:true});
   assert(await fits(page),'no horizontal page scroll at '+width);
   const target=width<600?'21.5':'22.25';
   await retype(page,mass,target);
   await mass.press('Enter');
   await page.getByText('Saving unavailable: Nitrous target mass (kg): Required',{exact:true}).waitFor({state:'detached'});
   assert.equal(fillTargets.nitrous.target_mass_kg,before,'applied to the draft only');
   await saveTargets.click();await page.getByTestId('setting-confirm-button').click();await page.getByText('Fill targets saved.',{exact:true}).waitFor();
   assert.equal(fillTargets.nitrous.target_mass_kg,Number(target));
   await context.close();
  }
  // Calibration: the known value of a manual point.
  {
   const {context,page}=await open();
   await page.getByRole('link',{name:'Calibration',exact:true}).click();
   const cal=page.locator('.gs26-calibration-page');await cal.getByRole('button',{name:'New sequence…',exact:true}).waitFor();
   await page.setViewportSize({width,height:width<600?844:1000});
   await cal.getByText('Advanced fit and manual point tools',{exact:true}).click();
   const known=cal.getByLabel('Known weight or reference value',{exact:true});
   const reading=cal.getByLabel(/^Manual sensor reading/);
   await retype(page,known,'2');await clear(page,known);
   await reading.fill('0.1');
   await cal.getByRole('button',{name:'Add/Update Point',exact:true}).click();
   await cal.getByText('Known value: Required',{exact:true}).waitFor();
   assert.equal(await cal.getByText('Unsaved',{exact:true}).count(),0,'nothing added for an empty known value');
   const value=width<600?'3':'4.5';
   await retype(page,known,value);
   await cal.getByRole('button',{name:'Add/Update Point',exact:true}).click();
   await cal.getByText('Unsaved',{exact:true}).waitFor();
   const posted=page.waitForResponse(r=>r.url().endsWith('/api/calibration')&&r.request().method()==='POST');
   await cal.getByRole('button',{name:'Save',exact:true}).click();await cal.page().getByTestId('setting-confirm-button').click();assert.equal((await posted).status(),200);
   const sent=savePosts.at(-1);
   assert((sent.calibration.extra_channels[sent.channel].points||[]).some(p=>Math.abs(p.expected-Number(value))<1e-9),'the retyped known value is saved');
   assert(await fits(page),'no horizontal page scroll at '+width);
   await context.close();
  }
  // History: the custom "Keep recent data" minutes.
  {
   const {context,page}=await open();
   await page.getByRole('link',{name:'Settings',exact:true}).click();
   await page.locator('[data-settings-scope=client],'+'[data-settings-tab=history]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab=history]').click();
   const keep=page.getByLabel('Keep recent data',{exact:true});await keep.waitFor();
   await page.setViewportSize({width,height:width<600?844:1000});
   await keep.selectOption('custom');
   const minutes=page.locator('[data-history-settings] .gs26-number-unit input').first();await minutes.waitFor();
   const stored=()=>page.evaluate(()=>localStorage.getItem('gs_telemetry_retention_ms'));
   const before=await stored();
   await clear(page,minutes);
   await minutes.press('Tab');
   assert.equal(await minutes.inputValue(),'');
   await page.locator('[data-history-settings] [data-number-error]').getByText('Required',{exact:true}).waitFor();
   assert.equal(await stored(),before,'nothing saved for an empty field');
   // A partial value on the way is not saved either ("1" on the way to 12 is below 5).
   await minutes.click();await page.keyboard.type('1');
   assert.equal(await stored(),before,'nothing saved while typing');
   await page.keyboard.type('2');await minutes.press('Enter');
   await page.waitForFunction(()=>localStorage.getItem('gs_telemetry_retention_ms')==='720000');
   assert.equal(await page.locator('[data-history-settings] [data-number-error]').count(),0);
   // Out of range: said, not clamped, not saved.
   await retype(page,minutes,'90');await minutes.press('Enter');
   await page.locator('[data-history-settings] [data-number-error]').getByText('Enter 5 to 60',{exact:true}).waitFor();
   assert.equal(await stored(),'720000');assert.equal(await minutes.inputValue(),'90');
   assert(await fits(page),'no horizontal page scroll at '+width);
   await context.close();
  }
  // Data filter parameter: the median window of ACCEL.
  {
   const {context,page}=await open({'gs26_data_filter::ACCEL':'median','gs26_data_filter_param::ACCEL::window_ms':'240'});
   await page.getByRole('link',{name:'Settings',exact:true}).click();
   await page.locator('[data-settings-scope=client],'+'[data-settings-tab=data]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab=data]').click();
   const group=page.locator('[data-filter-group="ACCEL"]');await group.waitFor();
   await page.setViewportSize({width,height:width<600?844:1000});
   const window=group.getByLabel('Window (ms)',{exact:true});
   const stored=()=>page.evaluate(()=>localStorage.getItem('gs26_data_filter_param::ACCEL::window_ms'));
   assert.equal(await window.inputValue(),'240');
   await clear(page,window);
   assert.equal(await stored(),'240','nothing written while typing');
   await page.keyboard.type('3');assert.equal(await stored(),'240');
   await page.keyboard.type('6');await window.press('Enter');
   await page.waitForFunction(()=>localStorage.getItem('gs26_data_filter_param::ACCEL::window_ms')==='36');
   // Below its minimum: said, not saved.
   await retype(page,window,'5');await window.press('Tab');
   await group.locator('[data-number-error]').getByText('Enter 20 or more',{exact:true}).waitFor();
   assert.equal(await stored(),'36');
   // Optional: empty returns the parameter to the station's value.
   await clear(page,window);await window.press('Enter');
   await page.waitForFunction(()=>localStorage.getItem('gs26_data_filter_param::ACCEL::window_ms')===null);
   assert.equal(await group.locator('[data-number-error]').count(),0,'empty is allowed here');
   assert(await fits(page),'no horizontal page scroll at '+width);
   await context.close();
  }
 }
 assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);
 console.log('PASS numeric fields: emptied and retyped without snapping back, checked on blur/Enter/Save, Required with Save disabled, nothing partial saved; station parameter, fill target, calibration known value, history minutes and data filter parameter at desktop and phone widths');
}catch(error){console.error('NUMERIC_FIELDS_FAILURE '+String(error));throw error;}finally{if(heldGetRelease)heldGetRelease();for(const release of postReleases.splice(0))release();await browser.close();for(const socket of serverSockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}\`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
`;
script=script.replaceAll('\\`','`');
try{await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

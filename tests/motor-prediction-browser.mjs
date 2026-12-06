// Actual app, synthetic station (the backend's live-prediction and simulator
// settings contract fixtures). The station's motor prediction: the Simulator
// page's Motor section (first in a test fire) with the curves and the
// liquid→vapour transition, the impulse bar, the burn times, the measured
// thrust's source label and predicted against measured, the motor, flight
// ("Apogee if flown") and sensitivity tables, and the run kind select (saved
// as the `run_kind` simulator setting; disabled with the reason for a
// viewer). Mission Live's motor panel overlays the predicted curves on the
// live channels with the transition marked. Nothing else is written and no
// command is sent. GS_UI_ARTIFACTS saves screenshots.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace('let lists={',String.raw`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const status=contract('live-prediction/status'),simSettings=contract('simulator/settings-operator'),simViewer=contract('simulator/settings-viewer');const writes=[],simWrites=[];
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  if(req.method!=='GET'&&pathname.startsWith('/api/'))writes.push(pathname);
  if(pathname==='/api/simulator/settings'){const viewer=!(session.permissions||{}).send_commands&&!(session.roles||[]).includes('admin');if(req.method==='PUT'){let b='';req.on('data',c=>b+=c);req.on('end',()=>{simWrites.push(JSON.parse(b));res.setHeader('Content-Type','application/json');res.end(JSON.stringify(simSettings));});return;}res.setHeader('Content-Type','application/json');res.end(JSON.stringify(viewer?simViewer:simSettings));return;}
  if(pathname==='/api/live_prediction'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(status));return;}
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const errors=[];
 async function contextFor(viewport){
   const context=await browser.newContext({viewport});
   await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
   const commands=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(m=>commands.push(m)));
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(15000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   return {context,page,commands};
 }
 async function openSimulator(page){
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name:'Simulator',exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();await page.locator('[data-simulator-page]').waitFor();
   await page.locator('[data-motor-section]').waitFor();
 }
 async function shot(page,name){if(!process.env.GS_UI_ARTIFACTS)return;const size=page.viewportSize();await page.setViewportSize({width:size.width,height:3600});await page.waitForTimeout(300);await page.screenshot({path:path.join(process.env.GS_UI_ARTIFACTS,name)});await page.setViewportSize(size);}
 const block=status.motor_prediction,p=block.prediction,kns=x=>(x/1000).toFixed(2)+' kN·s';
 assert.equal(block.run_kind.effective,'test_fire','the fixture\'s thrust cell is live');
 for(const viewport of [{width:430,height:932},{width:1280,height:900}]){
   const {context,page,commands}=await contextFor(viewport);
   await openSimulator(page);
   const motor=page.locator('[data-motor-section]');
   assert.equal(await motor.getAttribute('data-run-kind'),'test_fire');
   // A test fire puts the motor first: before the targets.
   const order=await page.evaluate(()=>{const m=document.querySelector('[data-motor-section]'),t=document.querySelector('[data-sim-figure="fill-target"]');return !!(m.compareDocumentPosition(t)&Node.DOCUMENT_POSITION_FOLLOWING);});
   assert(order,'motor section before the targets');
   assert.match(await motor.locator('[data-motor-figure="required-impulse"]').innerText(),new RegExp(kns(p.impulse.required_ns).replace('.','\\.')));
   assert.match(await motor.locator('[data-motor-figure="available-impulse"]').innerText(),new RegExp(kns(p.impulse.available_ns).replace('.','\\.')));
   assert.match(await motor.locator('[data-motor-figure="liquid-burn"]').innerText(),new RegExp(p.phases.liquid_burn_s.toFixed(2)+' s'));
   assert.match(await motor.locator('[data-motor-figure="vapour-burn"]').innerText(),new RegExp(p.phases.vapour_burn_s.toFixed(2)+' s'));
   await motor.locator('[data-impulse-bar] [data-impulse-required]').waitFor();
   assert.equal(await motor.locator('[data-review-chart]').count(),5,'thrust, pressures, mass flow, O/F, oxidiser left');
   assert.match(await motor.locator('[data-review-chart="Thrust"]').innerText(),/vapour/,'the transition is marked');
   assert.match(await motor.locator('[data-review-chart="Thrust"]').innerText(),new RegExp(block.measured.label.replace(/[()]/g,'\\$&')));
   assert.equal(await motor.locator('[data-measured-source]').innerText(),block.measured.label);
   assert.equal(await motor.locator('[data-comparison-row]').count(),block.measured.comparison.length);
   assert.match(await motor.locator('[data-motor-flight] h4').innerText(),/Apogee if flown/);
   await motor.locator('[data-motor-scalar="apogee_m"]').waitFor();
   await motor.locator('[data-motor-scalar="motor_class"]').waitFor();
   assert.equal(await motor.locator('[data-sensitivity]').count(),3);
   assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+viewport.width);
   await shot(page,'motor-'+viewport.width+'.png');
   // The run kind: the station's select, saved as its simulator setting.
   const select=motor.locator('[data-setting-select="run_kind"]');
   assert.equal(await select.isDisabled(),false);
   assert.equal(await select.locator('option').count(),3);
   if(viewport.width>1000){
     await select.selectOption('flight');
     await page.waitForFunction(()=>true);
     for(let i=0;i<50&&!simWrites.length;i++)await page.waitForTimeout(100);
     assert.equal(simWrites.length,1);assert.equal(simWrites[0].values.run_kind,'flight');
   }
   assert.deepEqual(commands,[],'no commands');
   await context.close();
 }
 // A viewer sees the select disabled, with the reason.
 session.roles=[];session.permissions={view_data:true};
 const viewer=await contextFor({width:1280,height:900});
 await openSimulator(viewer.page);
 assert.equal(await viewer.page.locator('[data-setting-select="run_kind"]').isDisabled(),true);
 assert.match(await viewer.page.locator('[data-run-kind-disabled]').innerText(),/Edit simulator settings permission/);
 await viewer.context.close();
 // Mission Live: the predicted curves over the live channels, the transition marked.
 session.roles=['operator'];session.permissions={view_data:true,send_commands:true};
 const op=await contextFor({width:1280,height:900});
 const nav=op.page.locator('nav[aria-label="Mission navigation"]'),link=nav.locator('a[aria-label="Mission Live"]').first();
 if(!(await link.isVisible()))await nav.getByRole('button',{name:/^More/}).first().click();
 await link.click();
 const panel=op.page.locator('[data-mission-motor]');await panel.waitFor();
 assert.equal(await panel.getAttribute('data-run-kind'),'test_fire');
 assert.equal(await panel.locator('[data-mission-motor-toggle]').getAttribute('aria-expanded'),'true','open by itself in a test fire');
 const charts=panel.locator('[data-review-chart]');assert.equal(await charts.count(),block.overlays.length);
 const thrust=panel.locator('[data-review-chart="'+block.overlays[0].label+'"]');
 assert.match(await thrust.innerText(),/liquid → vapour \(predicted\)/);
 assert.match(await thrust.innerText(),new RegExp(block.overlays[0].measured_label.replace(/[()]/g,'\\$&')),'the live series named by the station');
 assert.equal(await thrust.locator('polyline').count(),2,'predicted and live');
 assert.equal(await panel.locator('[data-measured-label]').innerText(),block.measured.label);
 await shot(op.page,'mission-motor.png');
 // Closed: nothing drawn.
 await panel.locator('[data-mission-motor-toggle]').click();
 assert.equal(await panel.locator('[data-review-chart]').count(),0);
 assert.deepEqual(op.commands,[],'no commands');
 await op.context.close();
 assert.deepEqual(writes.filter(p=>!p.startsWith('/api/auth')&&p!=='/api/simulator/settings'),[],'nothing else written: '+writes.join(','));
 assert.deepEqual(errors,[]);
 console.log('PASS Motor prediction: the Simulator Motor section first in a test fire (curves with the transition, impulse bar, burn times, measured label and comparison, motor/flight/sensitivity tables) on a phone and a desktop, the run kind select saving run_kind and disabled with the reason for a viewer, Mission Live\'s predicted-against-live overlay with the transition marked, nothing drawn while closed; no commands, no other writes');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

// Actual app, synthetic station (the backend's contract fixtures). The
// Simulator page never moves sideways on a phone: at 320 to 440 px and at
// 932 px (a phone on its side), with
// normal and with large text, before any run, with runs, with every part of
// the form open, with a result open, comparing, and with the predictor's
// sections filled. Boxes that need their own sideways scrolling (tables) keep
// it inside and reach their end; no text is cut off or outside its button, and
// no focus ring is missing or cut off. In Chromium a real sideways touch drag is
// made as well. GS_BROWSER=webkit runs it in Playwright's WebKit
// (WEBKIT_BINARY names the program); GS_WIDTH_REPORT=1 lists everything past
// the edge in every state instead of stopping.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
const replaced=(text,from,to)=>{if(!text.includes(from))throw Error('Shared browser fixture changed: '+from);return text.replace(from,()=>to);};
let fixture=replaced(source.slice(0,boundary),"process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
const webkit=process.env.GS_BROWSER==='webkit';
if(webkit){
 fixture=replaced(fixture,'const {chromium}=','const {webkit:chromium}=');
 fixture=fixture.replace(/executablePath:process\.env\.CHROME_BINARY\|\|'[^']*'/,'executablePath:process.env.WEBKIT_BINARY||undefined');
}
fixture=replaced(fixture,'let lists={',`const phone=await import(${JSON.stringify(new URL('lib/phone-width.mjs',import.meta.url).href)});const {savedRunDeletion}=await import(${JSON.stringify(new URL('fixtures/sim-saved-delete.mjs',import.meta.url).href)});`+String.raw`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const status=contract('live-prediction/status'),catalog=contract('sim/catalog'),listing=contract('sim/runs');
const runs={};for(const name of ['sim/run-flight','sim/run-ground-test']){const run=contract(name);runs[run.id]=run;}
const station={predictor:false,runs:false};
const deletion=savedRunDeletion(()=>listing.runs);
// Presets as people name them: one word without a break, and a long sentence.
catalog.presets=[...(catalog.presets||[]),{id:'long',name:'Cold day with strong gusts and the second set of tank pressures from the last test'},{id:'word',name:'static_fire_2026_12_configuration_B_final_version'}];
let lists={`);
fixture=replaced(fixture,"  if(pathname==='/api/checklists'||",String.raw`
  const json=(v,code=200)=>{res.statusCode=code;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(v));};
  if(await deletion.handle(req,pathname,json,()=>settingsAccess(session)))return;
  if(pathname==='/api/live_prediction'){station.predictor?json(status):json({error:'none'},404);return;}
  if(pathname.startsWith('/api/live_prediction/history/')){json({...status.estimate,id:pathname.split('/').pop(),stage:'post_fill_estimate',created_ms:1767225600000});return;}
  if(pathname==='/api/sim/catalog'){json(catalog);return;}
  if(pathname==='/api/sim/runs'){json(station.runs?listing:{...listing,runs:[]});return;}
  if(pathname.startsWith('/api/sim/runs/')){const run=runs[pathname.split('/')[4]];run?json(run):json({error:'No such run.'},404);return;}
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const engine=process.env.GS_BROWSER==='webkit'?'webkit':'chromium',report=!!process.env.GS_WIDTH_REPORT;
 const PAGE='[data-simulator-page]',errors=[],found=[];let measured=0,rings=0,inner=0;
 async function check(page,width,state,focus=false,scope=PAGE){
   for(const text of ['normal','large']){
     if(text==='large')await phone.large(page,scope,true);
     const r=await phone.measure(page,scope);measured++;inner+=r.inner;
     if(focus){const f=await phone.focusRings(page,scope);rings+=f.rings;r.out.push(...f.out);}
     if(text==='large')await phone.large(page,scope,false);
     const bad=r.scroll!==r.client||r.moved||r.doc>0||r.out.length;
     if(!bad)continue;
     const line=width+' px, '+text+' text, '+state+': content '+r.scroll+' in '+r.client+(r.moved?', moves '+r.moved:'')+(r.doc>0?', document +'+r.doc:'');
     found.push(line);if(report)console.log(line+'\n   '+r.out.slice(0,40).join('\n   '));else found.push(...r.out.slice(0,8).map(x=>'   '+x));
   }
 }
 async function drag(page,context,width){
   if(engine!=='chromium')return;
   const moved=await phone.drag(page,context,PAGE);
   if(moved){found.push(width+' px: a sideways drag moves the page by '+moved);if(report)console.log(found.at(-1));}
 }
 async function open(width){
   const context=await browser.newContext({viewport:{width,height:width===932?430:900},hasTouch:true,...(engine==='chromium'?{isMobile:true}:{})});
   await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',()=>{});
   const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(20000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name:'Simulator',exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();await page.locator('[data-sim-run-form]').waitFor();
   if(process.env.GS_WIDTH_CSS)await page.addStyleTag({path:process.env.GS_WIDTH_CSS});
   return {context,page};
 }
 const click=(page,selector)=>page.locator(selector).first().dispatchEvent('click');
 const openAll=page=>page.evaluate(()=>{for(const d of document.querySelectorAll('[data-simulator-page] details:not([open])'))d.querySelector('summary')?.click();});
 const [flightId,groundId]=Object.keys(runs);
 for(const width of [320,375,393,430,440,932]){
   station.predictor=false;station.runs=false;
   let {context,page}=await open(width);
   await page.locator('[data-sim-runs]').waitFor();await page.waitForTimeout(200);
   await check(page,width,'no runs, no predictor',true);
   await drag(page,context,width);await context.close();

   station.predictor=true;station.runs=true;
   ({context,page}=await open(width));
   await page.locator('[data-sim-row]').first().waitFor();await page.locator('[data-sim-predictor]').waitFor();await page.waitForTimeout(200);
   await check(page,width,'runs and predictor');
   await drag(page,context,width);
   const form=page.locator('[data-sim-run-form]');
   for(const field of ['set_wind','cut'])await form.locator('[data-sim-field="'+field+'"]').dispatchEvent('click');
   await form.locator('[data-sim-field="cut_s"]').waitFor();
   const modelField = form.locator('[data-sim-field="motor_model"]');
   const shortList = catalog.motor_models.length <= 3;
   const listed = modelField.locator(shortList ? 'button[aria-pressed]' : 'option');
   assert.deepEqual(await listed.evaluateAll(nodes => nodes.map(node => node.value)), catalog.motor_models.map(model => model.id));
   for (const [index, model] of catalog.motor_models.entries()) {
     if (shortList) {
       const button = listed.nth(index);
       await button.click();
       assert.equal(await button.getAttribute('aria-pressed'), 'true');
     } else {
       await modelField.selectOption(model.id);
       assert.equal(await modelField.inputValue(), model.id);
     }
     await check(page,width,'form open, motor model '+model.id);
   }
   const fillMass = form.getByRole('group', {name:'Fill by',exact:true}).getByRole('button', {name:'Fill mass',exact:true});
   await fillMass.click();
   assert.equal(await fillMass.getAttribute('aria-pressed'), 'true');
   for(const preset of ['long','word']){await form.locator('[data-sim-preset]').selectOption(preset);await page.waitForTimeout(50);await check(page,width,'preset '+preset);}
   await openAll(page);await page.waitForTimeout(250);
   await check(page,width,'every section open',true);
   await page.locator('[data-sim-history-entry]').first().dispatchEvent('click');await page.locator('[data-sim-run]').waitFor();await page.waitForTimeout(100);
   await openAll(page);await page.waitForTimeout(150);
   await check(page,width,'a predictor run open');
   await page.locator('[data-sim-row="'+groundId+'"] [data-sim-rename]').dispatchEvent('click');await page.locator('[data-sim-edit-name]').waitFor();
   const preview=page.waitForResponse(res=>new URL(res.url()).pathname==='/api/data/delete/preview');
   await page.locator('[data-sim-row="'+flightId+'"] [data-sim-delete]').dispatchEvent('click');
   await (await preview).finished();
   await page.locator('[data-delete-review] [data-delete-cancel]').waitFor();
   await check(page,width,'renaming a run, delete asked');
   await check(page,width,'saved-run deletion review',false,'[data-delete-review]');
   await click(page,'[data-delete-review] [data-delete-cancel]');
   await page.locator('[data-delete-review]').waitFor({state:'hidden'});
   assert.equal(deletion.commits.length,0);
   for(const id of [flightId,groundId]){
     await click(page,'[data-sim-open="'+id+'"]');await page.locator('[data-sim-result][data-sim-status="done"]').waitFor();await page.waitForTimeout(300);await openAll(page);await page.waitForTimeout(150);
     await check(page,width,'result open: '+runs[id].kind,true);await drag(page,context,width);
     await click(page,'[data-sim-close-result]');
   }
   for(const id of [flightId,groundId])await click(page,'[data-sim-pick="'+id+'"]');
   await click(page,'[data-sim-compare]');await page.locator('[data-sim-compare-view="2"]').waitFor();await page.waitForTimeout(300);await openAll(page);await page.waitForTimeout(150);
   await check(page,width,'comparing',true);await drag(page,context,width);
   if(process.env.GS_UI_ARTIFACTS){await page.setViewportSize({width,height:6000});await page.waitForTimeout(400);await page.screenshot({path:path.join(process.env.GS_UI_ARTIFACTS,'simulator-'+engine+'-'+width+'.png')});}
   await context.close();
 }
 assert.deepEqual(errors,[]);
 assert.ok(rings>0,'no focus ring was looked at');assert.ok(inner>0,'no table with its own scrolling was looked at');
 if(found.length){console.error('FAIL '+engine+': '+found.length+' lines from '+measured+' measurements\n'+(report?'':found.join('\n')));process.exitCode=1;}
 else console.log('PASS Simulator at 320, 375, 393, 430, 440 and 932 px in '+engine+': content as wide as its box in all '+measured+' measurements (normal and large text), nothing cut off, '+inner+' times a box with its own scrolling reached its end, '+rings+' focus rings whole'+(engine==='chromium'?', a sideways touch drag moves nothing':''));
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

// Actual app, synthetic station (invented names and numbers). The one
// Simulator entry carries the station's name for it (here "Sample model",
// one line) and the page the station's title ("Simulator · Sample model");
// the page says once which model runs it (with its commit) or, when the
// station falls back, the station's reason; a run says what made its motor.
// A station that gives no names keeps the translated "Simulator" and says no
// reason. GS_UI_ARTIFACTS saves screenshots at 430 and 1280 px, light and dark.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace('let lists={',String.raw`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const status=contract('live-prediction/status'),catalogOk=contract('sim/catalog'),flightRun=contract('sim/run-flight'),listing=contract('sim/runs');
const sampleModel={id:'sample_provider',label:'Predicted curve: Sample model 1.2 (Motor X, grain Y)',description:'An invented provider model.',needs_curve:false,default:true};
const variants={
  provider:{
    entry:{provider:'station',label:'Sample model',title:'Simulator · Sample model',inactive_reason:null,model:{provider:'sample',label:'Sample model 1.2',program_commit:'abc123def456',reason:null}},
    catalog:{...catalogOk,motor_models:[...catalogOk.motor_models.map(m=>({...m,default:false})),sampleModel],defaults:{...catalogOk.defaults,motor_model:'sample_provider'},model:{provider:'sample',label:'Sample model 1.2',program_commit:'abc123def456',reason:null}},
    made:{provider:'sample',label:'Sample model 1.2',model:'sample_provider',program_commit:'abc123def456',motor_file:{name:'Motor X'},grain:'Y'},
  },
  fallback:{
    entry:{provider:'station',label:'Simulator',title:'Simulator',inactive_reason:null,model:{provider:'built-in',label:'Built-in model',reason:'The sample provider is installed but not usable: it gave no answer. The Simulator runs the built-in model.'}},
    catalog:{...catalogOk,model:{provider:'built-in',label:'Built-in model',reason:'The sample provider is installed but not usable: it gave no answer. The Simulator runs the built-in model.'}},
    made:{provider:'built-in',label:'Built-in model',model:'scaling',reason:'The sample provider is installed but not usable: it gave no answer. The Simulator runs the built-in model.'},
  },
  absent:{
    entry:{provider:'station',label:'Simulator',title:'Simulator',inactive_reason:null,model:{provider:'built-in',label:'Built-in model',reason:null}},
    catalog:{...catalogOk,model:{provider:'built-in',label:'Built-in model',reason:null}},
    made:{provider:'built-in',label:'Built-in model',model:'scaling',reason:null},
  },
};
const sim={variant:'provider'};
let lists={`);
fixture=fixture.replace("pathname==='/api/station/simulator'?{provider:'station'}","pathname==='/api/station/simulator'?variants[sim.variant].entry");
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  const json=(v,code=200)=>{res.statusCode=code;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(v));};
  if(pathname==='/api/live_prediction'){json(status);return;}
  if(pathname==='/api/sim/catalog'){json(variants[sim.variant].catalog);return;}
  if(pathname==='/api/sim/runs'){json({...listing,runs:listing.runs.map(r=>r.id===flightRun.id?{...r,motor_provider:variants[sim.variant].made}:r)});return;}
  if(pathname.startsWith('/api/sim/runs/')){json({...flightRun,motor_provider:variants[sim.variant].made});return;}
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const errors=[];
 const out=process.env.GS_UI_ARTIFACTS;
 async function contextFor(viewport,theme){
   const context=await browser.newContext({viewport,colorScheme:theme});
   await context.addInitScript(({session,origin,theme})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('navigation-rail-collapsed','false');localStorage.setItem('gs_theme_preset',theme==='dark'?'default':'light');localStorage.setItem('gs_map_distance_units','metric');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',()=>{});
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(20000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   return {context,page};
 }
 const nav=page=>page.getByRole('navigation',{name:'Mission navigation',includeHidden:true});
 async function shot(page,name){if(!out)return;await page.waitForTimeout(500);await page.screenshot({path:path.join(out,name)});}
 for(const variant of ['provider','fallback','absent']){
   sim.variant=variant;
   const v=variants[variant];
   const name=variant==='provider'?'Sample model':'Simulator';
   for(const viewport of [{width:430,height:932},{width:1280,height:900}])for(const theme of ['light','dark']){
     const {context,page}=await contextFor(viewport,theme);
     const link=nav(page).getByRole('link',{name,exact:true});
     if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
     await link.waitFor();
     const tag=variant+'-'+viewport.width+'-'+theme;
     // One line in the sidebar.
     const box=await link.boundingBox(),lineHeight=await link.evaluate(el=>parseFloat(getComputedStyle(el).lineHeight)||20);
     assert(box.height<lineHeight*2+20,'the entry stays on one line: '+box.height);
     if(viewport.width<600)await shot(page,'sidebar-'+tag+'.png');
     await link.click();await page.locator('[data-simulator-page]').waitFor();
     const form=page.locator('[data-sim-run-form]');await form.waitFor();
     assert.equal(await page.locator('[data-simulator-page] h2').first().innerText(),v.entry.title);
     const line=form.locator('[data-sim-model]');
     assert.equal(await line.count(),1,'the model is said once');
     if(variant==='provider'){
       assert.equal(await line.getAttribute('data-sim-model'),'provider');
       assert.equal(await line.innerText(),'Motor model: Sample model 1.2 · commit abc123def456');
       assert.equal(await form.locator('[data-sim-field="motor_model"]').inputValue(),'sample_provider','the station\'s default is chosen');
     }else if(variant==='absent'){
       assert.equal(await line.getAttribute('data-sim-model'),'provider');
       assert.equal(await line.innerText(),'Motor model: Built-in model');
       assert.equal(await page.getByText(/sample provider/i).count(),0,'nothing about an absent provider');
     }else{
       assert.equal(await line.getAttribute('data-sim-model'),'fallback');
       assert.equal(await line.innerText(),v.catalog.model.reason);
       assert.equal(await page.getByText(v.catalog.model.reason,{exact:true}).count(),1,'the reason once');
     }
     assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+viewport.width);
     await form.locator('[data-sim-model]').scrollIntoViewIfNeeded();await shot(page,'simulator-'+tag+'.png');
     // A run says what made its motor.
     await page.locator('[data-sim-open="'+flightRun.id+'"]').first().click();await page.locator('[data-sim-made-by]').first().waitFor();
     const made=page.locator('[data-sim-made-by]').first();
     const want=variant==='provider'?'Motor: Sample model 1.2 · Motor X · Y · commit abc123def456':'Motor: Built-in model · scaling';
     assert.equal(await made.innerText(),want);
     await made.scrollIntoViewIfNeeded();await shot(page,'run-'+tag+'.png');
     await context.close();
   }
 }
 assert.deepEqual(errors,[]);
 console.log('PASS Simulator model: the station names the one entry (Sample model, one line) and the page (Simulator · Sample model), the page says the model once with its commit or the station\'s fallback reason once, a run names what made its motor; without names the entry and page stay Simulator and no reason shows; 430 and 1280 px, light and dark');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

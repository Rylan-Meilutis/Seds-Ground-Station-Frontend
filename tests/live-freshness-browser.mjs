// Actual app, 60 s of live data on a client whose clock is 400 ms behind the
// station: the Settings mode line, the execution-domain banner and the
// igniter current-sense panel never show a last-value or unverified state
// while the station keeps answering. Reuses the shared navigation fixture.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace("  if(pathname==='/api/checklists'||",String.raw`
  if(pathname==='/api/station-modes'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(hitlMode()));return;}
  if(pathname==='/api/checklists'||`);
fixture=fixture.replace('let lists={',String.raw`
// The station's HITL status as GroundStation26 serves it: valid for 10 s, no client epoch fencing.
function hitlMode(){return {version:2,backend_instance:'hitl-process',principal_context:'operator',authority_id:'station-mode-switch/primary',revision:'boot-1:epoch-1',policy_epoch:'boot-1:epoch-1',authority_current:true,valid_for_ms:10000,epoch_fencing_supported:false,control_origin_required:false,admissions_open:true,change_supported:false,cancel_supported:false,current:{id:'hitl-live',mode_id:'hitl',label:'HITL · live outputs',simulation:false,firmware_sim:false,output_domain:'Live outputs'},modes:[{id:'hitl',label:'HITL'}],permissions:{can_change:false,can_cancel_transition:false},options:[],transition:null,reason:null};}
let lists={`);
fixture+=String.raw`
const SKEW_MS=-400, WATCH_MS=+(process.env.GS_LIVE_FRESHNESS_MS||60000);
const owner=[4,0,0,0,1,0];
// IGNITER_SENSE_STATUS: code 1 (live), source age, capability, owner words, the station's UTC stamp in four 16-bit limbs.
function igniterRows(now){const age=30+Math.floor(Math.random()*120),stamp=now-age,limbs=[0,16,32,48].map(s=>Math.floor(stamp/2**s)%65536);
 return [{timestamp_ms:now,data_type:'IGNITER_SENSE_STATUS',sender_id:'AB',values:[1,age,0,1,...owner,...limbs]},{timestamp_ms:now,data_type:'IGNITER_SENSE_SIGNAL',sender_id:'AB',values:[2048,1.6504,null,...owner]}];}
const bad=/Last reported|unverified|last signal retained|Stale|No data|Source clock unavailable/;
try {
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin,skew})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  const real=Date.now.bind(Date);Date.now=()=>real()+skew;
  localStorage.setItem('navigation-style','sidebar');
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin,skew:SKEW_MS});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{
  // Network delay on every frame, jittered, as on Wi-Fi.
  const send=frame=>setTimeout(()=>{try{s.send(JSON.stringify(frame))}catch{}},5+Math.random()*250);
  s.send(JSON.stringify({ty:'ResourceSnapshot',data:{version:1,paths:['/api/station-modes'],resources:[{path:'/api/station-modes',status:200,body:hitlMode()}]}}));
  const time=setInterval(()=>send({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}),1000);
  const data=setInterval(()=>send({ty:'TelemetryBatch',data:igniterRows(Date.now())}),200);
  s.onClose(()=>{clearInterval(time);clearInterval(data);});s.onMessage(()=>{});
 });
 const errors=[];
 async function open(steps){
  const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(15000);
  await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
  for(const [name,exact] of steps){
   const el=page.getByRole('link',{name,exact}).or(page.getByRole('button',{name,exact})).first();
   await page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).waitFor({state:'attached'});
   for(const toggle of ['Show navigation sidebar','Expand sidebar']){if(await el.isVisible().catch(()=>false))break;const b=page.getByRole('button',{name:toggle,exact:true});if(await b.isVisible().catch(()=>false))await b.click();}
   await el.click().catch(async e=>{console.error(JSON.stringify(await page.evaluate(()=>[...document.querySelectorAll('a,button')].map(x=>x.innerText.trim()).filter(Boolean).slice(0,60))));throw e;});
  }
  return page;
 }
 const settings=await open([['Settings',true],['Ground Station',true],[/^Mode/,false]]);
 await settings.getByText('Current:',{exact:false}).waitFor();
 const data=await open([[/^(Data|Telemetry)$/,false],['Igniter current sense',true]]);
 await data.getByTestId('igniter-sense-panel').waitFor();
 await data.evaluate(()=>document.querySelectorAll('details').forEach(d=>d.open=true));
 await data.getByText('Live measured signal',{exact:true}).waitFor();
 const dashboard=await open([]);
 // Settle: the first rows and NetworkTime frame arrive just after the page opens.
 for(const page of [settings,data,dashboard])await page.waitForFunction(re=>!new RegExp(re).test(document.body.innerText),bad.source,{timeout:15000});
 const watch=page=>page.evaluate(re=>{window.__bad=[];const rx=new RegExp(re);const check=()=>{const t=document.body.innerText;const m=t.match(rx);if(m)window.__bad.push([Math.round(performance.now()),t.slice(Math.max(0,m.index-60),m.index+60)]);};new MutationObserver(check).observe(document.body,{subtree:true,childList:true,characterData:true});check();},bad.source);
 for(const page of [settings,data,dashboard])await watch(page);
 await new Promise(resolve=>setTimeout(resolve,WATCH_MS));
 for(const [name,page] of [['Settings mode line',settings],['Igniter panel',data],['Dashboard',dashboard]]){
  const found=await page.evaluate(()=>window.__bad);
  if(found.length)throw Error(name+': '+found.length+' last-value/unverified frames, first '+JSON.stringify(found.slice(0,3)));
 }
 if(!/Current: HITL · live outputs/.test(await settings.locator('.gs26-station-mode').innerText()))throw Error('mode line not current at the end');
 if(errors.length)throw Error(errors.join('\n'));
 await context.close();
 console.log('PASS '+WATCH_MS/1000+' s of live data with a 400 ms client clock skew and jittered delivery: mode line, execution banner and igniter panel never showed a last-value or unverified state');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
if(process.env.GS_LIVE_FRESHNESS_DEBUG)fs.writeFileSync(process.env.GS_LIVE_FRESHNESS_DEBUG,fixture);
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

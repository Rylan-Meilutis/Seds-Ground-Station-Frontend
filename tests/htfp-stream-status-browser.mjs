// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Data > Loadcell > HTFP shows the HTFP stream status card where the station layout
// puts it (GroundStation26 backend/layout/layout.json, `live_ingest_status`), from
// GET /api/ingest/live/HTFP (the backend contract fixture integration/htfp-live-status,
// then states derived from it): streaming with refused batches (warn), stale (> 2 s),
// never connected, and the temporary DAQ-chamber stand-in. It polls about once a
// second while the subtab is open and the page is visible, and not otherwise.
// Settings > Ground Station > Users and permissions links to the board data upload
// tokens (Data Export > Recordings), whose list marks tokens expiring within 7 days
// and expired ones.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!process.env.GS_CHAMBER_LAYOUT){console.log('SKIP set GS_CHAMBER_LAYOUT to GroundStation26 backend/layout/layout.json');process.exit(77);}
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/ingest/live/HTFP'){htfpRequests++;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(htfpStatus));return;}
  if(pathname==='/api/admin/upload-tokens'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(uploadTokens));return;}
  if(pathname==='/api/board_sd/uploads'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({uploads:[],max_bytes:268435456,max_waiting:32,boards:['DAQ','FC','HTFP']}));return;}
  if(pathname==='/api/recordings/store'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({always_on:true}));return;}
  if(pathname==='/api/checklists'||`);
fixture+=`
// The station's own layout: its Loadcell tab, HTFP subtab included.
const stationLayout=JSON.parse(fs.readFileSync(process.env.GS_CHAMBER_LAYOUT,'utf8'));
const loadcell=stationLayout.data_tab.tabs.find(t=>(t.subtabs||[]).some(s=>s.id==='loadcell_htfp'));
assert.equal(loadcell.subtabs.find(s=>s.id==='loadcell_htfp').live_ingest_status,'HTFP','the station layout places the card');
dashboardLayout.data_tab.tabs=[loadcell];
const contract=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/integration/htfp-live-status.json','utf8'));
var htfpStatus=structuredClone(contract),htfpRequests=0;
const day=86400000;
var uploadTokens=[
 {id:'t-ok',label:'HTFP UI bench',issuer:'test-admin',created_ms:Date.now()-day,expires_at_ms:Date.now()+30*day,permissions:['upload_board_data']},
 {id:'t-soon',label:'HTFP UI pad',issuer:'test-admin',created_ms:Date.now()-day,expires_at_ms:Date.now()+3*day,permissions:['upload_board_data']},
 {id:'t-old',label:'HTFP UI last fire',issuer:'test-admin',created_ms:Date.now()-40*day,expires_at_ms:Date.now()-day,permissions:['upload_board_data']}
];
try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const shot=async(page,name)=>{if(artifacts)await page.screenshot({path:artifacts+'/'+name+'.png',fullPage:true});};
 const context=await browser.newContext({viewport:{width:1440,height:1000}});
 await context.addInitScript(({session,origin})=>{if(sessionStorage.getItem('gs-test-seeded'))return;sessionStorage.setItem('gs-test-seeded','1');localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const commands=[],errors=[];
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 let socket;
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{socket=s;s.onMessage(data=>commands.push(data));});
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
 while(!socket)await page.waitForTimeout(20);
 // The link stays live (a silent link reconnects, which remounts request owners).
 const keepAlive=globalThis.keepAlive=setInterval(()=>{const now=Date.now();socket.send(JSON.stringify({ty:'TelemetryBatch',data:[{data_type:'OX_TANK_PRESSURE',sender_id:'VB',values:[1],timestamp_ms:now,received_timestamp_ms:now}]}));},200);keepAlive.unref?.();
 await page.getByRole('link',{name:'Telemetry',exact:true}).click();
 await page.getByRole('button',{name:'Loadcell',exact:true}).click();
 assert.equal(await page.locator('[data-live-ingest-status]').count(),0,'only the subtab the layout names shows the card');
 await page.getByRole('button',{name:'HTFP',exact:true}).click();
 const card=page.locator('[data-live-ingest-status="HTFP"]');await card.waitFor();
 const link=name=>page.waitForFunction(n=>document.querySelector('[data-live-ingest-status="HTFP"]')?.dataset.link===n,name,{timeout:10000});
 const row=label=>card.locator('[data-row="'+label+'"]');

 // The contract fixture: streaming, one refused batch (warn), the HTFP tank PT in use.
 await link('Streaming');
 assert.equal(await card.locator('.gs-badge').innerText().then(t=>t.toLowerCase()),'streaming');
 assert.match(await card.locator('[data-notice-tone="warn"]').innerText(),/1 batch\\(es\\) refused/);
 assert.equal(await row('Stream (boot)').innerText(),'htfp-boot-3f2a');
 assert.equal(await row('Tank pressure').innerText(),'HTFP PT: fixture-reason');
 assert.match(await row('Chamber pressure').innerText(),/^none: fixture-reason/);
 assert.equal(await row('Chamber pressure').getAttribute('data-tone'),'warn','no chamber source is a warning');
 assert.equal(await row('Batches').getAttribute('data-tone'),'warn');
 assert.match(await row('Pressure role').innerText(),/ox tank PT/);
 assert.equal(await row('50 kg cell').innerText(),'present');
 assert.match(await row('Missing').innerText(),/1 tank psi/);
 assert.match(await row('Clock skew').innerText(),/\\+1 ms/);
 const radius=await card.evaluate(e=>parseFloat(getComputedStyle(e).borderTopLeftRadius));
 assert(radius>=10,'rounded like the other cards ('+radius+')');
 await shot(page,'htfp-status-streaming');

 // Polled about once a second while shown.
 let before=htfpRequests;await page.waitForTimeout(3200);
 assert(htfpRequests-before>=2&&htfpRequests-before<=5,'about 1 Hz polling ('+(htfpRequests-before)+' in 3.2 s)');

 // Stale: no batch for 12.4 s.
 htfpStatus={...structuredClone(contract),connected:false,last_batch_age_ms:12400,refused:0};
 await link('Stale');
 assert.match(await card.locator('[data-notice-tone="warn"]').first().innerText(),/No HTFP batch for 12 s/);
 assert.equal(await row('Last batch').getAttribute('data-tone'),'warn');
 await shot(page,'htfp-status-stale');

 // Never connected since the station started.
 htfpStatus={...structuredClone(contract),connected:false,last_batch_age_ms:null,last_accepted_utc_ms:null,clock_skew_ms:null,stream_id:null,batches:0,refused:0,totals:{accepted:0,duplicates:0,out_of_range:0,tank_psi_missing:0,chamber_psi_missing:0,kg50_missing:0}};
 await link('Never connected');
 assert.match(await card.innerText(),/No HTFP batch since the station started/);
 assert.equal(await row('Last batch').innerText(),'never');
 assert.equal(await row('Stream (boot)').innerText(),'none yet');
 await shot(page,'htfp-status-never-connected');

 // The HTFP PT as the chamber PT, standing in for the silent DAQ chamber channel.
 htfpStatus={...structuredClone(contract),refused:0,pressure_role:'chamber',tank_pressure_disabled:true,kg50_absent:true,chamber_stand_in:true,
  chamber_pressure_source:{...contract.chamber_pressure_source,source:'htfp',htfp:'healthy',htfp_present:true,reason:'DAQ chamber PT absent (no reading for 1 s); using the HTFP chamber PT'}};
 await page.waitForFunction(()=>document.querySelector('[data-live-ingest-status="HTFP"]')?.textContent.includes('Temporary stand-in'),null,{timeout:10000});
 assert.match(await row('Chamber pressure').innerText(),/HTFP PT: DAQ chamber PT absent.*temporary stand-in/);
 assert.match(await row('Pressure role').innerText(),/chamber PT/);
 assert.match(await row('50 kg cell').innerText(),/absent/);
 await shot(page,'htfp-status-chamber-stand-in');
 // Phone width: no horizontal scroll, the card fits.
 await page.setViewportSize({width:390,height:844});await page.waitForTimeout(300);
 const overflow=await page.evaluate(()=>document.scrollingElement.scrollWidth-window.innerWidth);
 assert(overflow<=1,'no horizontal page scroll at phone width ('+overflow+')');
 await card.screenshot({path:(artifacts||'/tmp')+'/htfp-status-phone.png'}).catch(()=>{});
 await page.setViewportSize({width:1440,height:1000});

 // Hidden page: no polling; shown again: polling resumes.
 await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});document.dispatchEvent(new Event('visibilitychange'));});
 await page.waitForTimeout(1500);before=htfpRequests;await page.waitForTimeout(3000);
 assert(htfpRequests-before<=1,'no polling while hidden ('+(htfpRequests-before)+')');
 await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'visible'});document.dispatchEvent(new Event('visibilitychange'));});
 before=htfpRequests;await page.waitForTimeout(3000);
 assert(htfpRequests-before>=2,'polling resumes when shown ('+(htfpRequests-before)+')');
 // Another subtab: the card and its polling go away.
 await page.getByRole('button',{name:'1000kg',exact:true}).click();
 await card.waitFor({state:'detached'});
 await page.waitForTimeout(1200);before=htfpRequests;await page.waitForTimeout(2500);
 assert(htfpRequests-before<=0,'no polling off the HTFP subtab ('+(htfpRequests-before)+')');

 // Administration: Users and permissions links to the board data upload tokens.
 const settingsLink=page.locator('a[aria-label="Settings"]').first();await settingsLink.waitFor({state:'attached'});await settingsLink.click();
 await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
 const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
 await list.getByRole('button',{name:'Users and permissions',exact:true}).click();
 const entry=page.locator('[data-admin-upload-tokens]');await entry.waitFor();
 assert.match(await entry.innerText(),/stream HTFP live data/);
 await entry.getByRole('button',{name:'Open board data upload tokens',exact:true}).click();
 const panel=page.locator('[data-board-sd-upload]');await panel.waitFor();
 await page.waitForFunction(()=>document.querySelector('[data-board-sd-upload]')?.open===true,null,{timeout:10000});
 const tokens=page.locator('[data-upload-token-admin]');await tokens.waitFor();
 assert.match(await tokens.innerText(),/stream HTFP live ingest batches/);
 assert.doesNotMatch(await tokens.innerText(),/read their match, nothing else/);
 await page.locator('[data-token-expiry="soon"]').waitFor();
 assert.match(await page.locator('[data-token-expiry="soon"]').innerText(),/Expires soon[\\s\\S]*expires in 3 d/i);
 assert.match(await page.locator('[data-token-expiry="expired"]').innerText(),/Expired/i);
 assert.equal(await page.locator('[data-token-expiry="soon"] .gs-badge--warn').count(),1,'warn tone');
 assert.equal(await page.locator('[data-token-expiry="ok"] .gs-badge').count(),0);
 await page.waitForTimeout(600);
 const inView=await tokens.evaluate(e=>{const r=e.getBoundingClientRect();return r.top<innerHeight&&r.bottom>0;});
 assert(inView,'scrolled to the tokens');
 await shot(page,'htfp-upload-tokens');
 assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);await context.close();
 console.log('PASS HTFP stream status: layout-placed card, streaming/refused, stale, never connected, chamber stand-in, 1 Hz polling paused when hidden or off the subtab; admin link to upload tokens with expiry marks');
}finally{clearInterval(globalThis.keepAlive);await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

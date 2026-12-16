// Actual compiled Wasm against a synthetic station; no physical outputs.
// Full fill and dump test (GroundStation26 docs/backend/fill-dump-test.md): the three
// station-offered controls, the live card in the GSE sequence panel at the hold, and the
// saved results in Sequence history (card grid, opened result with plots and data links).
// Mounting, polling and opening a result send no command. GS_UI_ARTIFACTS=DIR keeps a
// screenshot of each state at 320, 430 and 1280 px in the dark and light themes.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const original=fs.readFileSync('tests/valve-toggle-browser.mjs','utf8');
const boundary=original.indexOf('try {\n const commands=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
let fixture=original.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:'playwright'));
fixture=fixture.replace("const dashboardLayout=example('layout.full');",String.raw`const dashboardLayout=example('layout.full');
const runKey={backend_instance:'1'.repeat(32),reset_epoch:'2'.repeat(16)};
const gse=[['ValveSelfTest','Valve self-test'],['NitrogenTest','Nitrogen test'],['StartFill','Start fill'],['PauseFill','Pause fill'],['CancelFill','Cancel fill'],['StartFillDumpTest','Fill and dump test'],['OpenDumpForTest','Open Dump and Vent'],['EndFillDumpTest','End fill and dump test']];
dashboardLayout.actions_tab.actions=gse.map(([cmd,label])=>({label,cmd,group:'GSE sequence actions',section:'sequences',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
const running='Fill and dump test running: other GSE sequences are refused until the test ends';
const reasons={ValveSelfTest:running,NitrogenTest:running,StartFillDumpTest:'A fill and dump test is already running',StartFill:'A GSE sequence is running',PauseFill:'A GSE sequence is running',CancelFill:null};
actionPolicy={key_enabled:true,software_buttons_enabled:true,controls:gse.map(([cmd])=>({cmd,enabled:!reasons[cmd],disabled_reason:reasons[cmd]??null,blink:cmd==='OpenDumpForTest'?'slow':'none',actuated:cmd==='StartFillDumpTest'}))};
const start=Date.UTC(2026,11,15,12,0,0);
const result=(id,t0,state,label,terminal,extra={})=>({version:1,id,started_utc_ms:t0,operator:'ui-test',station_mode:'test_fire',target_kg:8,empty_rule:{mass_kg:0.1,pressure_psi:5,hold_ms:10000,fault_mass_kg:-0.5},state,state_label:label,terminal,reason:null,dump_by:'operator',aborted_from:null,
 times_utc_ms:{closed:t0+2000,fill_started:t0+4000,full:t0+604000,dump:t0+904000,abort:null,ended:t0+1504000},durations_s:{fill:600,hold:300,dump:600,total:1504},
 mass_kg:{at_fill_start:0.02,at_full:8.01,at_dump:7.98,peak:8.04,final:0.06},pressure_psi:{at_full:745,peak:752,final:2},fill_rate_kg_s:0.0133,fill_rate_source:'fill_dump_test_average',dump_rate_kg_s:0.0132,warnings:[],capture:{kind:'fill_dump_test',key:id},daq_file:'DAQ_FILLDUMP_20261215_120000Z.CSV',...extra});
const curve=n=>Array.from({length:n},(_,i)=>{const t=i*1504/(n-1);return [t,t<604?8*t/604:t<904?8:Math.max(0,8-8*(t-904)/600)];});
const psi=t=>t<604?745*t/604:t<904?745:Math.max(1,745-745*(t-904)/560);
let savedTests=[
 result('fill_dump_'+start,start,'empty','Empty',true,{preview:curve(60)}),
 result('fill_dump_'+(start-86400000),start-86400000,'aborted_recording','Aborted: recording',true,{state:'ended',state_label:'Ended',preview:curve(40).slice(0,30),durations_s:{fill:610,hold:120,dump:null,total:900}}),
 result('fill_dump_'+(start-2*86400000),start-2*86400000,'failed','Failed',true,{reason:'Dump and Vent did not both report closed within 10 s; the fill was not begun. The station opened Dump and Vent once.',relief_opened:true,dump_by:null,durations_s:{},mass_kg:{},pressure_psi:{},fill_rate_kg_s:null,dump_rate_kg_s:null,preview:[]}),
];
const detail=id=>{const s=savedTests.find(t=>t.id===id);return {...s,series:Array.from({length:301},(_,i)=>{const t=i*5;return {t_s:t,mass_kg:t<604?8*t/604:t<904?8:Math.max(0.05,8-8*(t-904)/600),pressure_psi:psi(t)};}),
 links:{recording_id:'fill_dump_test_20261215_120000',recording_url:'/api/recordings/fill_dump_test_20261215_120000/file',capture_status:'saved',
  board_files:[{board:'HTFP',file:'HTFP_0007.CSV',rows:15040,bytes:812000,url:'/api/recordings/fill_dump_test_20261215_120000/board_sd/HTFP/HTFP_0007.CSV'}],
  daq:{phase:'waiting',message:'Waiting until SD downloads are allowed',done:false}}};};
const live={...result('fill_dump_'+start,start,'hold_full','Holding full',false),active:true,available:true,prompt:'Full and holding. Optionally disconnect the fill lines, then press Open Dump and Vent.',warning:null,
 mass_now_kg:8.02,pressure_now_psi:744,mass_available:true,pressure_available:true,drift_prompt:false,empty_hold_s:0,state_elapsed_s:75,dump_open:false,vent_open:false,engine_message:'Fill complete'};
live.durations_s={fill:600,hold:75,dump:null,total:679};live.times_utc_ms={...live.times_utc_ms,dump:null,ended:null};
gseStatus={phase:'paused',message:'Fill complete',nitrogen_passed:true,self_test_locked:false,current_step_psi:0,pressure_psi:744,baseline:null,dry_self_test_confirmed:true,valves:[false,false,false,false,false],qualification:{self_test:true,nitrogen_test:true,fill_target:false,fault:null},
 cold_flow:{version:1,start_available:false,active:false,phase:null,key:null,reason:'A GSE sequence is running'},
 sequence_progress:{version:1,backend_instance:runKey.backend_instance,reset_epoch:runKey.reset_epoch,cancel_api_version:1,active:[],terminal:[],result_links:[],reporting_error:null},
 fill_dump_test:live};`);
fixture=fixture.replace("  if(pathname==='/test-camera')",`  if(pathname==='/api/gse/fill-dump-tests'){assert.equal(req.method,'GET');res.setHeader('Content-Type','application/json');res.end(JSON.stringify({version:1,tests:savedTests}));return;}
  if(pathname.startsWith('/api/gse/fill-dump-tests/')){assert.equal(req.method,'GET');const id=decodeURIComponent(pathname.split('/').pop());res.setHeader('Content-Type','application/json');res.end(JSON.stringify(detail(id)));return;}
  if(pathname==='/test-camera')`);
fixture+=String.raw`try {
 const shots=process.env.GS_UI_ARTIFACTS;if(shots)fs.mkdirSync(shots,{recursive:true});
 const errors=[],commands=[];
 for(const theme of ['default','light']){
  const context=await browser.newContext({viewport:{width:430,height:932}});
  await context.addInitScript(({session,origin,theme})=>{if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};localStorage.setItem('navigation-style','tabs');localStorage.setItem('gs_theme_preset',theme);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{socket.onMessage(m=>commands.push(JSON.parse(String(m)).cmd));const timer=setInterval(()=>socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy})),100);socket.onClose(()=>clearInterval(timer));});
  const page=await context.newPage();page.setDefaultTimeout(15000);page.on('pageerror',e=>errors.push(e.message));page.on('dialog',async d=>{errors.push('Browser popup '+d.type());await d.dismiss();});
  const tab=async name=>{await page.getByRole('button',{name:/Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button',{name,exact:true}).click();};
  const name=(state,width)=>shots&&path.join(shots,state+'-'+width+'-'+(theme==='light'?'light':'dark')+'.png');
  const fits=async width=>assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'fits '+width);
  await page.goto(origin+'/dashboard');await tab('Actions');
  const card=page.locator('[data-fill-dump-live="hold_full"]');await card.waitFor();
  for(const cmd of ['ValveSelfTest','NitrogenTest'])assert(await page.locator('button[data-dispatch-command="'+cmd+'"]').isDisabled(),cmd+' refused while the test runs');
  for(const cmd of ['StartFillDumpTest','OpenDumpForTest','EndFillDumpTest'])assert.equal(await page.locator('button[data-dispatch-command="'+cmd+'"]').count(),1,cmd+' shown once');
  const text=await card.innerText();
  for(const want of ['Fill and dump test','Holding full','press Open Dump and Vent','8.02 kg of 8.00 kg','744 psi','closed / closed','10 min 00 s'])assert(text.toLowerCase().includes(want.toLowerCase()),want+' in '+text);
  for(const width of [320,430,1280]){
   await page.setViewportSize({width,height:width===1280?800:932});await page.waitForTimeout(300);await fits(width);
   const box=await card.boundingBox();assert(box.width<=width,'card fits '+width);
   if(shots){await page.locator('[data-gse-sequence-panel]').screenshot({path:name('live-hold',width)});await page.locator('button[data-dispatch-command="StartFillDumpTest"]').scrollIntoViewIfNeeded();await page.screenshot({path:name('controls',width)});}
  }
  await tab('Sequence history');
  const grid=page.locator('.gs26-fill-dump-grid');await grid.waitFor();
  const ids=await page.locator('[data-fill-dump-test]').evaluateAll(l=>l.map(e=>e.dataset.fillDumpTest));
  assert.deepEqual(ids,savedTests.map(t=>t.id),'newest first, as the station sends them');
  for(const width of [320,430,1280]){
   await page.setViewportSize({width,height:width===1280?800:932});await page.waitForTimeout(300);await fits(width);
   const cards=await page.locator('.gs26-fill-dump-card').evaluateAll(l=>l.map(e=>e.getBoundingClientRect().width));
   if(width===1280)assert(Math.max(...cards)<480,'no card is stretched across the page: '+cards);
   const borders=await page.locator('.gs26-fill-dump-card').evaluateAll(l=>l.map(e=>getComputedStyle(e).borderStyle));assert(borders.every(b=>b==='solid'),'solid borders '+borders);
   if(shots)await page.screenshot({path:name('results-grid',width),fullPage:true});
  }
  await page.locator('[data-fill-dump-test]').first().getByRole('button',{name:'Open result'}).click();
  const opened=page.locator('[data-fill-dump-detail]');await opened.waitFor();
  assert.equal(await opened.locator('[data-fill-dump-plot]').count(),2,'mass and pressure plots');
  const detailText=await opened.innerText();
  for(const want of ['Download GS capture','HTFP SD file HTFP_0007.CSV','Waiting until SD downloads are allowed','Final mass','0.06 kg'])assert(detailText.toLowerCase().includes(want.toLowerCase()),want+' in detail');
  for(const width of [320,430,1280]){
   await page.setViewportSize({width,height:width===1280?800:932});await page.waitForTimeout(300);await fits(width);
   if(shots){await opened.evaluate(e=>e.scrollIntoView({block:'start'}));await page.waitForTimeout(200);await page.screenshot({path:name('result-detail-top',width)});await opened.evaluate(e=>e.scrollIntoView({block:'end'}));await page.waitForTimeout(200);await page.screenshot({path:name('result-detail-end',width)});}
  }
  const keep=savedTests;savedTests=[];await page.reload();await tab('Sequence history');
  await page.getByText('No fill and dump tests saved yet.').waitFor({timeout:20000});
  for(const width of [320,430,1280]){await page.setViewportSize({width,height:width===1280?800:932});await page.waitForTimeout(200);if(shots)await page.screenshot({path:name('results-empty',width),fullPage:true});}
  savedTests=keep;
  await context.close();
 }
 assert.deepEqual(commands,[],'mounting, polling and opening results send no command');
 assert.deepEqual(errors,[]);
 console.log('PASS actual Wasm fill and dump test: controls, live hold card, results grid newest first, opened result plots and links, empty state, 320/430/1280 px dark and light');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

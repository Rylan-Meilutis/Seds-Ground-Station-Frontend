// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Collapsible sections remember whether they are open: across leaving and reopening a page,
// across a reload, and across a relaunch (a new browser context with the same stored state).
// Actions keeps its choices per operator and mode; until the station's mode answers after a
// relaunch it shows the station's last mode with the operator's choices (not Normal's defaults),
// and a choice made in that window sticks. Sampled elsewhere: Sequence history and the stream
// manager's sections.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!process.env.GS_CHAMBER_LAYOUT){console.log('SKIP remembered sections: GS_CHAMBER_LAYOUT (the station layout) not set');process.exit(77);}
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
// The station's own actions spread over sections (the station assigns them per mode), every
// one allowed, so every section shows.
fixture=fixture.replace("const dashboardLayout=example('layout.full');",`const dashboardLayout=example('layout.full');{const station=JSON.parse(fs.readFileSync(process.env.GS_CHAMBER_LAYOUT,'utf8'));dashboardLayout.actions_tab.actions=station.actions_tab.actions.map((a,i)=>({...a,section:a.cmd==='Abort'?'safety':['sequences','fill_system','flight_computer','recovery'][i%4]}));}{const names=new Set(dashboardLayout.actions_tab.actions.map(a=>a.cmd));actionPolicy.controls=[...names].map(cmd=>({cmd,enabled:true,blink:'none',actuated:null}));}`);
fixture+=`try {
 // The station is in test fire; its mode answer is late (as after a relaunch on a busy link).
 let modeDelay=1500;
 const setup=async state=>{
  const context=await browser.newContext({viewport:{width:1280,height:1000},...(state?{storageState:state}:{})});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  await context.route(u=>u.pathname==='/api/station_mode',async route=>{await new Promise(f=>setTimeout(f,modeDelay));await route.fulfill({contentType:'application/json',body:JSON.stringify((b=>b&&typeof b.effective_mode==='string'?{...b,mode_profile:JSON.parse(process.getBuiltinModule('node:fs').readFileSync('tests/fixtures/backend-contract/station-modes/snapshot.json','utf8')).modes.find(m=>m.id===b.effective_mode)?.profile??null}:{...b,mode_profile:null})({effective_mode:'test_fire',synchronized:true,configured_mode:'test_fire'}))}).catch(()=>{});});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.getByRole('navigation',{name:'Mission navigation'}).waitFor({timeout:60000});
  return {context,page,errors};
 };
 // The stream manager is a full-screen page; its Back button returns to the navigation.
 const go=async(page,name)=>{const back=page.getByTestId('stream-surface-leave');if(await back.count()&&await back.first().isVisible()){await back.first().click();await page.waitForTimeout(500);}await page.getByRole('navigation',{name:'Mission navigation'}).getByRole('link',{name,exact:true}).first().dispatchEvent('click');await page.waitForTimeout(800);};
 const actions=async page=>Object.fromEntries(await page.locator('button.gs26-action-section-toggle').evaluateAll(l=>l.map(e=>[e.id.replace('gs26-actions-section-','').replace('-heading',''),e.getAttribute('aria-expanded')==='true'])));
 const section=(page,id)=>page.locator('details[data-section-id="'+id+'"]').first();
 const isOpen=(page,id)=>section(page,id).evaluate(e=>e.open);
 const toggle=async(page,id)=>{await section(page,id).locator(':scope > summary').click();await page.waitForTimeout(200);};

 // 1. First run: choose, leave, come back.
 let {context,page,errors}=await setup();
 await go(page,'Actions');
 await page.waitForTimeout(modeDelay+1500);
 const defaults=await actions(page);
 const ids=Object.keys(defaults);
 assert(ids.length>=3,'Actions shows its collapsible sections: '+JSON.stringify(defaults));
 assert(!('safety' in defaults),'Safety / Abort has no collapse toggle');
 const [first,second]=ids;
 await page.locator('#gs26-actions-section-'+first+'-heading').click();await page.waitForTimeout(200);
 const chosen={...defaults,[first]:!defaults[first]};
 assert.deepEqual(await actions(page),chosen,'the click changes only that section');
 await go(page,'Sequence history');
 assert.equal(await isOpen(page,'sequence.history.about'),false,'About starts closed');
 await toggle(page,'sequence.history.about');
 assert.equal(await isOpen(page,'sequence.history.about'),true);
 await go(page,'Stream Manager');
 for(const id of ['studio.rundown','studio.obs_source'])await toggle(page,id);
 await toggle(page,'studio.obs_source');
 assert.equal(await isOpen(page,'studio.rundown'),true);assert.equal(await isOpen(page,'studio.obs_source'),false,'closing again is remembered too');
 await go(page,'Actions');
 assert.deepEqual(await actions(page),chosen,'Actions choice kept after leaving the page');
 await go(page,'Sequence history');
 assert.equal(await isOpen(page,'sequence.history.about'),true,'Sequence history section kept after leaving the page');
 const stored=await page.evaluate(()=>Object.fromEntries(Object.keys(localStorage).filter(k=>k.startsWith('gs26_section_open_v1.')||k.startsWith('gs26_actions_last_mode_v2.')).map(k=>[k,localStorage.getItem(k)])));
 assert.equal(stored['gs26_section_open_v1.actions.user_ui-test.mode_test_fire.'+first],chosen[first]?'1':'0',JSON.stringify(stored));
 assert.equal(stored['gs26_section_open_v1.sequence.history.about'],'1');
 assert(Object.keys(stored).some(k=>k.startsWith('gs26_actions_last_mode_v2.')&&JSON.parse(stored[k]).id==='test_fire'&&JSON.parse(stored[k]).profile.label==='Test fire'),'the station mode is remembered with its served profile');

 // 2. Reload with a slow mode answer: the remembered mode and choices show at once, and a
 // choice made before the mode answers sticks once it does.
 modeDelay=8000;
 await page.reload();
 await page.getByRole('navigation',{name:'Mission navigation'}).waitFor({timeout:60000});
 await go(page,'Actions');
 assert.deepEqual(await actions(page),chosen,'before the mode answers: the last mode with the operator choices');
 await page.locator('#gs26-actions-section-'+second+'-heading').click();await page.waitForTimeout(200);
 chosen[second]=!chosen[second];
 assert.deepEqual(await actions(page),chosen);
 await page.waitForTimeout(modeDelay+1500);
 assert.deepEqual(await actions(page),chosen,'after the mode answers the choices stand');
 assert.deepEqual(errors,[]);
 const state=await context.storageState();
 await context.close();

 // 3. Relaunch: a new browser with the same stored state.
 modeDelay=1500;
 ({context,page,errors}=await setup(state));
 await go(page,'Actions');
 assert.deepEqual(await actions(page),chosen,'Actions choices survive a relaunch (before the mode answers)');
 await page.waitForTimeout(modeDelay+1500);
 assert.deepEqual(await actions(page),chosen,'Actions choices survive a relaunch');
 await go(page,'Sequence history');
 assert.equal(await isOpen(page,'sequence.history.about'),true,'Sequence history section survives a relaunch');
 await go(page,'Stream Manager');
 assert.equal(await isOpen(page,'studio.rundown'),true,'Stream manager section survives a relaunch');
 assert.equal(await isOpen(page,'studio.obs_source'),false);
 assert.equal(await isOpen(page,'studio.interview_scene'),false,'untouched sections keep their default');
 assert.deepEqual(errors,[]);
 await context.close();
 console.log('PASS remembered sections: Actions (per operator and mode, before and after the mode answers) and sampled pages keep open/closed across leaving the page, reload and relaunch');
} finally {
 await browser.close();await new Promise(resolve=>server.close(resolve));
}
`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

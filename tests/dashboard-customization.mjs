// Build with `dx build --platform web`, then run with Node and Playwright.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
// Other tests embed this file as a data: module, so load the helpers by path.
const {openSettings,openSettingsSection,closeSettings,openLayoutEditor,layoutEditor,openCardDetails,closeDetails,addFromPicker,removeFromLayout,saveLayout,closeLayoutEditor,pinCards}=await import(pathToFileURL(path.resolve('tests/layout-editor-helpers.mjs')).href);
import {verifyOwnedResetShield,verifyRetiredResetAuth} from './reset-confirmation-owned-shield.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
// The station's settings access list for the current session (as tests/navigation-checklists.mjs).
const settingsAccess=account=>{
 const list=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/settings-access/admin.json','utf8'));
 const admin=account.authenticated&&!account.anonymous&&(account.roles||[]).includes('admin');
 const perms=account.permissions||{},commands=account.allowed_commands||[];
 const holds=need=>need==='signed_in'?account.authenticated&&!account.anonymous:need==='send_commands'?!!perms.send_commands:need.startsWith('command:')?!!perms.send_commands&&(!commands.length||commands.includes(need.slice(8))):need==='calibration_view'?!!account.can_view_calibration:need==='calibration_edit'?!!account.can_edit_calibration:need==='set_system_time'?!!perms.set_system_time:need==='admin'?admin:false;
 return {...list,settings:list.settings.map(s=>({...s,editable:admin||s.requires.some(all=>all.every(holds))}))};
};
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['stream_master'],permissions:{view_data:true,send_commands:true,voice_transmit:true,camera_publish:true}};
let signedOut=false;
let commandPosts=0;
let cameraOnline=true;
let cameraRunning=true;
let broadcastState=example('live-streams').broadcast;
const alertSockets=new Set(); const alertAckRequests=[]; let alertAckFailure=false;
// Actual current backend alert snapshot contract, independent of legacy event ACKs.
let conditionSnapshot={version:1,authority:'fixture.condition.history',revision:1,complete:true,evaluated:[],awaiting_evidence:[],persistence_error:null,history_integrity:null,records:[]};
let conditionFramesEnabled=false;
const conditionChecks=[];
const publishConditions=snapshot=>{conditionSnapshot=snapshot;conditionFramesEnabled=true;for(const socket of alertSockets)socket.send(JSON.stringify({ty:'AlertConditions',data:snapshot}));};
let fillSource='kg50';
let gseConfig={cold_flow_target_psi:null,nitrogen_target_psi:100,pressure_step_psi:50,nitrogen_steps:[],fill_overfill_kg:0.05,fill_tolerance_kg:0.07,fill_settle_ms:3000,turbocharge_max_added_mass_kg:null,pressure_ceiling_psi:650,maximum_zero_offset_psi:20,dry_self_test_confirmed:false,grouped_panel:false,future_limit:{preserved:true}};
const configSaves=[],calibrationRequests=[],selfTestConfirmations=[];
let gseStatus=null, qualificationResets=0,gseUnavailable=false;
let actionPolicy=example('action-policy');
// A station lists its GSE sequence commands; the Actions tab shows the sequence
// buttons and operation checks only for commands the policy names.
for(const control of JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/action-policy/get.json','utf8')).controls)
  if(['ValveSelfTest','NitrogenTest','StartFill','PauseFill','CancelFill','Turbocharge'].includes(control.cmd))actionPolicy.controls.push(control);
let adminAccounts=[{username:'test-admin',roles:['admin'],permissions:{view_data:true,send_commands:false,set_system_time:false,voice_transmit:false},command_access:{allowed_commands:[]},calibration_access:{view:false,edit:false},disabled:false}];
const dashboardLayout=example('layout.full');
for(const id of ['LOADCELL','DAQ']) dashboardLayout.data_tab.tabs.push({id,label:id,channels:[],subtabs:[
  {id:'large',label:'1000 kg',data_type:'KG1000',channels:['Raw'],chart:{enabled:true},chart_groups:[{title:'Fill %',data_type:'LOADCELL_FILL_PERCENT',channels:[0]}],summary_items:[{label:'Fill %',data_type:'LOADCELL_FILL_PERCENT',index:0}]},
  {id:'small',label:'50 kg',data_type:'KG50',channels:['Raw'],chart:{enabled:true},chart_groups:[],summary_items:[]}
]});
// Default dashboard cards exist only for data types the station layout names.
dashboardLayout.data_tab.tabs.find(tab=>tab.id==='DAQ').subtabs.find(tab=>tab.id==='small').summary_items=
  [['50 kg','LOADCELL_50_WEIGHT_KG'],['Ox tank','OX_TANK_PRESSURE'],['Battery','BATTERY_VOLTAGE']].map(([label,data_type])=>({label,data_type,index:0}));

const server=http.createServer(async(req,res)=>{
  const pathname=new URL(req.url,'http://localhost').pathname;
  if(pathname.startsWith('/api/calibration'))calibrationRequests.push({path:pathname,method:req.method});
  if(pathname==='/api/gse/config'){
    res.setHeader('Content-Type','application/json');
    if(req.method==='POST'){let raw='';for await(const part of req)raw+=part;assert.equal(req.headers.authorization,'Bearer ui-token');gseConfig=JSON.parse(raw);delete gseConfig.actions_unlocked;/* a request flag the station removes (GroundStation26 gse/quiet_ground.rs take_actions_unlocked), not a setting */configSaves.push(structuredClone(gseConfig));}
    res.end(JSON.stringify(gseConfig));return;
  }
  if(pathname==='/test-camera') {res.setHeader('Content-Type','text/html');res.end('<p>Live camera fixture</p>');return;}
  if(pathname==='/radio'||pathname==='/media') {res.setHeader('Content-Type','text/html');res.end(`<p>Media tool fixture</p><script>window.received=[];setTimeout(()=>addEventListener('message',e=>{if(e.source===parent)received.push(e.data)}),900)</script>`);return;}
  if(pathname==='/api/admin/users'||pathname==='/api/admin/users/create'){
    res.setHeader('Content-Type','application/json');
    if(req.method==='POST'){
      let body='';for await(const data of req)body+=data;
      const account=JSON.parse(body);
      assert.equal(req.headers.authorization,'Bearer ui-token');
      if(account.username==='test-admin'&&account.disabled){res.statusCode=409;res.end('Keep at least one enabled application administrator');return;}
      delete account.password;
      const index=adminAccounts.findIndex(old=>old.username===account.username);
      if(index<0)adminAccounts.push(account);else adminAccounts[index]=account;
      res.end(JSON.stringify(account));return;
    }
    res.end(JSON.stringify(adminAccounts));return;
  }
  // Current stations wrap every GSE status in a sequence-progress envelope; the UI treats a status without one as unavailable.
  if(pathname==='/api/gse/status'&&gseStatus&&!gseStatus.sequence_progress)gseStatus.sequence_progress={version:1,backend_instance:'1'.repeat(32),reset_epoch:'2'.repeat(16),cancel_api_version:1,active:[],terminal:[],reporting_error:null};
  if(pathname==='/api/gse/status' && gseUnavailable){res.statusCode=503;res.end('offline fixture');return;}
  if(pathname==='/api/gse/self-test-confirmation'){
    let body='';for await(const data of req)body+=data;gseStatus.dry_self_test_confirmed=JSON.parse(body).confirmed;selfTestConfirmations.push(JSON.parse(body));gseStatus.message='Fixture isolation '+selfTestConfirmations.length+':'+gseStatus.dry_self_test_confirmed;
    res.setHeader('Content-Type','application/json');res.end('{}');return;
  }
  if(pathname==='/api/alerts/ack') {
    let raw=''; for await(const part of req)raw+=part;
    const body=JSON.parse(raw);alertAckRequests.push(body);
    if(alertAckFailure){res.statusCode=503;res.end('fixture unavailable');return;}
    const state={warning_ack_timestamp_ms:body.warning_timestamp_ms,error_ack_timestamp_ms:body.error_timestamp_ms};
    for(const socket of alertSockets)socket.send(JSON.stringify({ty:'AlertAckState',data:state}));
    res.setHeader('Content-Type','application/json');res.end(JSON.stringify(state));return;
  }
  if(pathname==='/api/alert_conditions'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(conditionSnapshot));return;}
  if(pathname==='/api/action_policy'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(actionPolicy));return;}
  if(pathname==='/api/gse/status' && gseStatus){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(gseStatus));return;}
  if(pathname==='/api/gse/qualification/reset'){
    assert.equal(req.method,'POST');assert.equal(req.headers.authorization,'Bearer ui-token');
    qualificationResets++;gseStatus.qualification={self_test:false,nitrogen_test:false,fill_target:false,fault:null};
    res.setHeader('Content-Type','application/json');res.end('{"reset":true}');return;
  }
  if(pathname==='/api/live_streams/control') {
    let body='';for await(const data of req)body+=data;
    const next=JSON.parse(body);assert.equal(next.revision,broadcastState.revision);
    next.revision++;
    if(next.replay && !next.replay.id){next.replay.id='fixture-replay';next.replay.started_at_ms=Date.now();next.replay.source_end_ms=Date.now()-10000;}
    broadcastState=next;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(next));return;
  }
  // A station answers a session read without a token with its guest session
  // once the account signed out (verifyRetiredResetAuth signs out).
  if(pathname==='/api/auth/logout'&&req.method==='POST')signedOut=true;
  if(pathname==='/api/auth/session'&&signedOut&&!req.headers.authorization){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(example('auth-session.anonymous')));return;}
  // No command route either: an ABORT that goes over HTTP without the socket is refused.
  if(pathname==='/api/command'){commandPosts++;res.statusCode=403;res.setHeader('Content-Type','text/plain');res.end('this fixture takes no commands');return;}
  if(pathname.startsWith('/api/')){
    res.setHeader('Content-Type','application/json');
    const data=pathname==='/api/auth/session'?session:pathname==='/api/station/settings/access'?settingsAccess(session):pathname==='/api/layout'?dashboardLayout:pathname==='/api/fill_targets'?{version:1,fill_source:fillSource,nitrogen:{target_mass_kg:10,target_pressure_psi:100},nitrous:{target_mass_kg:20,target_pressure_psi:200}}:pathname==='/api/live_streams'?{...example('live-streams'),broadcast:broadcastState,can_manage_stream:session.roles.some(role=>['stream_master','stream_admin','admin'].includes(role)),program_url:'',can_preview_live:session.roles.some(role=>['stream_master','stream_admin','admin'].includes(role)),streams:[{id:'pad-wide',label:'Pad wide',url:'/test-camera?ticket=fixture',online:cameraOnline,running:cameraRunning,kind:'webrtc'}]}:pathname==='/api/vehicle'?{}:[];
    res.end(JSON.stringify(data));return;
  }
  const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1);
  const file=path.resolve(root,relative);
  if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
  const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
  res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY || (process.platform==='darwin' && fs.existsSync('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome') ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : undefined)});
try{
  const context=await browser.newContext({viewport:{width:1440,height:1000}});
  await context.addInitScript(({session,origin})=>{if(!localStorage.getItem('navigation-style'))localStorage.setItem('navigation-style','tabs');if(!localStorage.getItem('auth_session_v1'))localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  // A device with a working compass: Antenna aim is offered only there.
  await context.addInitScript(()=>setInterval(()=>dispatchEvent(new DeviceOrientationEvent('deviceorientationabsolute',{alpha:10,beta:80,gamma:0,absolute:true})),200));
  const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin);
  await page.waitForTimeout(1000);
  if (!(await page.getByRole('button',{name:/Choose tab/}).count())) console.error('Startup:', await page.locator('body').innerText(), errors);
  const choose=()=>page.getByRole('button',{name:/Choose tab/}).click();
  const openStationSettings=async()=>{
    const settings=page.getByRole('link',{name:'Settings',exact:true}).or(page.getByRole('button',{name:/^Settings$/i}));
    if(!await settings.isVisible())await page.locator('.gs26-header-menu-toggle').filter({hasText:'Tools'}).click();
    await settings.click();
    await page.getByRole('button',{name:'Ground Station',exact:true}).click();
  };
  const openAdmin=async()=>{
    await openStationSettings();
    // Users and permissions is a Settings category; no separate console screen.
    const back=page.getByRole('button',{name:'Back to all Ground Station settings',exact:true});
    if(await back.isVisible())await back.click();
    await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Users and permissions',exact:true}).click();
  };
  assert.equal(await page.getByRole('navigation',{name:'Mission navigation'}).count(),0,'tab preference excludes sidebar');
  assert.equal(await page.getByRole('button',{name:'Admin',exact:true}).count(),0,'stream manager is not a user administrator');
  // Antenna aim lives in the closed Tools menu (since 0f53d0a2), not on the main screen or in Settings.
  const tools=page.locator('details.gs26-utility-menu');
  assert.equal(await page.getByRole('button',{name:'Antenna aim',exact:true}).count(),0,'aiming is not a main-screen action');
  await tools.locator(':scope>summary').click();
  await tools.getByRole('button',{name:'Antenna aim',exact:true}).click();
  await page.getByRole('heading',{name:'Find your alignment',exact:true}).waitFor();
  assert.equal(await page.locator('.gs26-dashboard-card').count(),0,'aiming unmounts ordinary data cards');
  assert.equal(await page.locator('#gs26-media, #gs26-crew-voice').count(),0,'aiming unmounts media views');
  await page.getByRole('button',{name:'Exit aiming',exact:true}).click();
  await page.locator('.gs26-dashboard-card').first().waitFor();
  assert.equal(await page.getByRole('button',{name:'Antenna aim',exact:true}).count(),0,'exit closes the Tools menu');
  await page.screenshot({path:'/tmp/gs-mission-overview-desktop.png',fullPage:true});
  assert.equal(await page.locator('.antenna-aim').count(),0,'exit restores the dashboard');
  await choose();await page.getByRole('button',{name:/^Detailed/}).click();
  await page.getByRole('navigation',{name:'Information categories'}).waitFor();
  await page.getByRole('button',{name:'Arrange panels',exact:true}).click();
  const firstPanel=await page.locator('.gs26-panel-editor-row').first().innerText();
  await page.getByRole('button',{name:'Move Board timing up',exact:true}).click();
  assert.match(await page.locator('.gs26-panel-editor-row').first().innerText(),/Board timing/);
  await page.getByRole('button',{name:'Done arranging',exact:true}).click();
  assert.equal(await page.locator('.gs26-info-panel').first().getAttribute('data-panel-id'),'timing');
  await page.reload();await page.getByRole('navigation',{name:'Information categories'}).waitFor();
  assert.equal(await page.locator('.gs26-info-panel').first().getAttribute('data-panel-id'),'timing','panel order persists across reload');
  await page.getByRole('button',{name:'Network',exact:true}).click();
  await page.getByRole('heading',{name:'Network health',exact:true}).waitFor();
  for(const width of [320,390,844,1440]) {
    await page.setViewportSize({width,height:900});
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'Detailed Info has no horizontal overflow');
    await page.screenshot({path:`/tmp/gs-ui-detailed-${width}.png`,fullPage:true});
  }
  await page.setViewportSize({width:1440,height:1000});
  gseStatus={phase:'idle',message:'Ready',nitrogen_passed:false,self_test_locked:false,current_step_psi:0,pressure_psi:null,baseline:null,dry_self_test_confirmed:false,configuration_error:null,
    qualification:{self_test:true,nitrogen_test:true,fill_target:false,fault:null},topology_stable:true,
    request_gate:{hitl_mode:false,flight_state:'Idle',prelaunch:true,button_interlock_satisfied:true},launch_queued:false,qd:'NotStarted'};
  await choose();await page.getByRole('button',{name:'Actions',exact:true}).click();
  await page.getByText('Operation checks',{exact:true}).waitFor();
  // This isolated server deliberately has no command WebSocket. A click must
  // report failure rather than claiming dispatch or retaining a success pulse.
  // ABORT reports this on its own button (abort_press.rs, since 5b71ecb1), not in the command alert.
  // Without the socket it goes once over POST /api/command, which this server refuses.
  const postsBefore=commandPosts;
  await page.getByRole('button',{name:'Abort',exact:true}).last().click();
  await page.locator('button[data-abort-press]',{hasText:/ABORT refused over HTTP \(HTTP 403\): this fixture takes no commands/}).last().waitFor();
  assert.equal(commandPosts-postsBefore,1,'one POST for the press');
  gseStatus.physical_panel={key_enabled:true,software_buttons_enabled:true,controls:[
    {physical:'Pilot',action:'Valve test',command:'ValveSelfTest',enabled:true,actuated:false,blink:'slow',brightness:.5},
    {physical:'Nitrous',action:'Start fill',command:'StartFill',enabled:false,actuated:null,blink:'none',brightness:.1}]};
  await page.getByText('Physical panel · Enabled',{exact:true}).click();
  const panel=page.locator('.gs26-physical-panel');
  await panel.getByText('Valve test',{exact:true}).waitFor();
  await panel.getByText('● Blinking',{exact:true}).waitFor();
  await panel.getByText('● Locked',{exact:true}).waitFor();
  gseStatus.physical_panel.controls[0].blink='none';gseStatus.physical_panel.controls[0].actuated=true;
  await panel.getByText('● Active',{exact:true}).waitFor();
  gseUnavailable=true;await page.getByText('Sequence and panel status unavailable',{exact:true}).waitFor();
  await panel.waitFor({state:'detached'});
  gseUnavailable=false;await page.getByText('Operation checks',{exact:true}).waitFor();
  // Loadcell zeroing is a calibration setting: shown to an account that may change it.
  // Reload so the session is read again, and wait for the dashboard before opening Settings
  // (openStationSettings decides between the link and the Tools menu by what is visible).
  session.can_edit_calibration=true;await page.reload();
  await page.getByRole('button',{name:/Choose tab/}).waitFor({timeout:60000});
  await openStationSettings();
  // Loadcell zeroing lives in Loadcells (categories do not overlap).
  await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Loadcells',exact:true}).click();
  await page.getByRole('button',{name:'About Automatic zero',exact:true}).click();
  const zeroHelp=page.getByRole('dialog',{name:'Automatic zero',exact:true});
  await zeroHelp.waitFor();
  assert.match(await zeroHelp.innerText(),/200 fresh samples/);
  await zeroHelp.getByRole('button',{name:'Close',exact:true}).click();
  await zeroHelp.waitFor({state:'detached'});
  await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(page.getByRole('button',{name:'Back to all Ground Station settings',exact:true}));
  await page.getByRole('navigation',{name:'Ground Station settings sections'}).getByRole('button',{name:'Sequences & limits',exact:true}).click();
  await page.getByText('Nitrogen test settings',{exact:true}).evaluate(e=>{if(!e.closest('details').open)e.click();});
  const pressureLimit=page.getByLabel('Maximum acceptable empty-tank PT offset (psi, required)',{exact:true});
  await pressureLimit.waitFor();const originalConfig=structuredClone(gseConfig),beforeCalibration=calibrationRequests.length;
  await pressureLimit.fill('12.5');await pressureLimit.blur();assert.deepEqual(gseConfig,originalConfig,'draft pressure acceptance limit does not publish');
  await page.getByRole('button',{name:'Save GSE configuration',exact:true}).click();await page.getByText('GSE configuration saved',{exact:true}).waitFor();
  assert.equal(configSaves.length,1);assert.deepEqual(gseConfig,{...originalConfig,maximum_zero_offset_psi:12.5},'only requested acceptance limit changes, not calibration or unrelated settings');
  assert.equal(calibrationRequests.length,beforeCalibration,'pressure acceptance setting never calls calibration APIs');
  await page.getByRole('button',{name:'Close',exact:true}).click();
  await page.getByRole('button',{name:'Reset operation checks',exact:true}).click();
  await page.getByRole('dialog',{name:'Reset operation checks'}).getByRole('button',{name:'Cancel',exact:true}).click();
  assert.equal(qualificationResets,0,'cancelling must preserve saved checks');
  await page.getByRole('button',{name:'Reset operation checks',exact:true}).click();
  await page.getByRole('button',{name:'Confirm reset',exact:true}).click();
  await page.getByText('Operation checks reset',{exact:true}).waitFor();assert.equal(qualificationResets,1);
  gseStatus.launch_queued=true;gseStatus.qd='Settling { remaining_ms: 3000 }';
  await page.locator('.gs26-launch-queued').waitFor();
  gseStatus.launch_queued=false;await page.locator('.gs26-launch-queued').waitFor({state:'detached'});
  gseStatus.request_gate.flight_state='Launch';
  await page.waitForFunction(()=>[...document.querySelectorAll('button')].some(b=>b.textContent==='Reset operation checks'&&b.disabled));
  gseStatus.request_gate.flight_state='Idle';
  await choose();await page.getByRole('button',{name:'Dashboard',exact:true}).click();

  assert.equal(await page.locator('model-viewer, gs-vehicle-viewer').count(),0,'Dashboard has no 3D model');
  assert.equal((await page.locator('.gs26-title-tab-toggle span').first().innerText()),'Dashboard');
  await choose();await page.getByRole('button',{name:'Mission Live',exact:true}).click();
  assert.equal(await page.locator('.gs26-program-header, .gs26-program-editor').count(),0,'Mission Live is stream only');
  assert.equal(await page.getByText('Ground setup',{exact:true}).count(),0,'no ground controls in stream');
  assert.equal(await page.locator('#ground-checklist-panel').count(),0,'checklist stays collapsed');
  assert.equal(await page.locator('.gs26-status-shell, .gs26-navigation-rail').count(),0,'viewer is dedicated with no dashboard status');
  assert.equal(await page.getByText('GroundStation disconnected. Reconnecting automatically; displayed data may be stale.',{exact:true}).count(),0,'viewer has no mission warnings');
  await page.getByTestId('stream-surface-leave').click();
  await choose();await page.getByRole('button',{name:'Dashboard',exact:true}).click();

  assert.equal(await page.getByRole('heading',{name:'Dashboard',exact:true}).count(),0,'no duplicate dashboard heading');
  await choose();
  await page.getByRole('button',{name:'Stream Manager',exact:true}).click();
  await page.getByRole('heading',{name:'Broadcast studio'}).waitFor();
  await page.getByRole('heading',{name:'Instant replay'}).waitFor();
  await page.getByLabel('Last seconds',{exact:true}).fill('20');
  await page.getByLabel('Playback',{exact:true}).selectOption('0.25');
  await page.getByRole('button',{name:'Play replay',exact:true}).click();
  await page.getByText('Replay on air',{exact:true}).waitFor();
  await page.screenshot({path:'/tmp/gs-stream-manager-replay.png',fullPage:true});
  assert.equal(broadcastState.replay.duration_seconds,20);assert.equal(broadcastState.replay.speed,0.25);
  await page.getByRole('button',{name:'Return to live',exact:true}).click();
  await page.getByText('Live program restored',{exact:true}).waitFor();assert.equal(broadcastState.replay,null);

  assert.equal(await page.locator('.gs26-status-shell').count(),0,'operator is dedicated with no dashboard status');
  await page.getByTestId('stream-surface-leave').click();
  // Pins, card details and new cards live in Settings → Layout.
  await pinCards(page,['50 kg loadcell']);
  await page.locator('[aria-label="Pinned telemetry"]').getByText('50 kg loadcell',{exact:true}).waitFor();
  await openLayoutEditor(page,'dashboard');
  let details=await openCardDetails(page,'50 kg loadcell');await details.getByLabel('Title',{exact:true}).fill('Pinned load');await closeDetails(page);
  await addFromPicker(page,'Dashboard cards','New camera card');await saveLayout(page);
  await page.getByRole('button',{name:'Arrange dashboard',exact:true}).click();await layoutEditor(page).waitFor();
  details=await openCardDetails(page,'Live camera');
  await details.getByLabel(/^Camera source/).selectOption('pad-wide');
  await details.getByLabel(/^Card width/).selectOption('full');
  await closeDetails(page);await closeLayoutEditor(page);await closeSettings(page);
  await page.frameLocator('iframe[title="Live camera"]').getByText('Live camera fixture').waitFor();
  assert.equal(await page.locator('.gs26-dashboard-card').last().getAttribute('data-width'),'full');
  // A started camera that stops sending waits for it; a stopped camera is off (cameras are opt-in).
  cameraOnline=false; await page.getByText('Camera starting — waiting for Pad wide to connect').waitFor();
  assert.equal(await page.locator('iframe[title="Live camera"]').count(),0);
  cameraRunning=false; await page.locator('.gs26-camera-off').getByText('Camera off',{exact:true}).waitFor();
  assert.equal(await page.locator('iframe[title="Live camera"]').count(),0);
  cameraRunning=true;
  cameraOnline=true; await page.frameLocator('iframe[title="Live camera"]').getByText('Live camera fixture').waitFor();
  await page.locator('[aria-label="Pinned telemetry"]').getByText('Pinned load',{exact:true}).waitFor();
  await choose();await page.getByRole('button',{name:'Voice Chat',exact:true}).click();
  await page.waitForFunction(()=>document.querySelector('#gs26-crew-voice')?.contentWindow.received?.some(m=>m.token==='ui-token'&&m.visible));
  await page.frameLocator('#gs26-crew-voice').getByText('Media tool fixture').waitFor({state:'visible'});
  assert((await page.locator('#gs26-crew-voice').boundingBox()).height>300,'voice fills the tab');
  assert.deepEqual((await page.locator('#gs26-crew-voice').getAttribute('sandbox')).split(/\s+/).sort(),
    ['allow-downloads','allow-forms','allow-same-origin','allow-scripts']);
  assert.equal(context.pages().length,1,'opening voice chat stays inside the application');
  assert(await page.evaluate(()=>document.querySelector('#gs26-crew-voice').contentWindow.received.some(m=>m.theme?.['--gs26-app-background'])),'embedded voice receives the selected app theme');
  await page.evaluate(()=>document.querySelector('#gs26-crew-voice').contentWindow.instanceMarker=42);
  await choose();await page.getByRole('button',{name:'Dashboard',exact:true}).click();
  await page.waitForFunction(()=>document.querySelector('#gs26-crew-voice')?.contentWindow.received?.some(m=>m.visible===false));
  assert.equal(await page.evaluate(()=>document.querySelector('#gs26-crew-voice').contentWindow.instanceMarker),42,'media document persists when hidden');
  assert.equal(await page.locator('#gs26-crew-voice').isVisible(),false);
  await choose();await page.getByRole('button',{name:'Cameras & Recordings',exact:true}).click();
  await page.frameLocator('#gs26-media').getByText('Media tool fixture').waitFor({state:'visible'});
  assert((await page.locator('#gs26-media').boundingBox()).height>300,'cameras fill the tab');
  await page.evaluate(()=>document.querySelector('#gs26-media').contentWindow.instanceMarker=43);
  await choose();await page.getByRole('button',{name:'Voice Chat',exact:true}).click();
  await page.frameLocator('#gs26-crew-voice').getByText('Media tool fixture').waitFor({state:'visible'});
  assert.equal(await page.locator('#gs26-media').isVisible(),false);
  await choose();await page.getByRole('button',{name:'Cameras & Recordings',exact:true}).click();
  await page.frameLocator('#gs26-media').getByText('Media tool fixture').waitFor({state:'visible'});
  assert.equal(await page.evaluate(()=>document.querySelector('#gs26-media').contentWindow.instanceMarker),43,'camera document persists when reopened');
  await choose();await page.getByRole('button',{name:'Stream Manager',exact:true}).click();
  await page.getByRole('heading',{name:'Broadcast studio',exact:true}).waitFor();
  assert.equal(await page.evaluate(()=>document.querySelector('#gs26-media').contentWindow.instanceMarker),43,'camera source survives entering exclusive operator mode');
  assert.equal(await page.evaluate(()=>document.querySelector('#gs26-crew-voice').contentWindow.instanceMarker),42,'voice session survives exclusive operator mode');
  assert.equal(await page.locator('#gs26-media').isVisible(),false);
  await page.getByRole('button',{name:'Camera recordings',exact:true}).click();
  await page.frameLocator('#gs26-media').getByText('Media tool fixture').waitFor({state:'visible'});
  assert.equal(await page.evaluate(()=>document.querySelector('#gs26-media').contentWindow.instanceMarker),43,'operator camera management reuses the active source document');
  await page.getByRole('button',{name:'Back to stream controls',exact:true}).click();
  await page.getByTestId('stream-surface-leave').click();

  await choose();await page.getByRole('button',{name:'Dashboard',exact:true}).click();
  // Pages are turned off in Settings → Layout → Arrange pages.
  await openLayoutEditor(page,'pages');await removeFromLayout(page,'Voice Chat');await saveLayout(page);await closeSettings(page);
  await choose();assert.equal(await page.getByRole('button',{name:'Voice Chat',exact:true}).count(),0);
  await page.getByRole('button',{name:'Close tab picker',exact:true}).click();
  await page.reload();
  await page.frameLocator('iframe[title="Live camera"]').getByText('Live camera fixture').waitFor();
  await page.locator('[aria-label="Pinned telemetry"]').getByText('Pinned load',{exact:true}).waitFor();
  await choose();assert.equal(await page.getByRole('button',{name:'Voice Chat',exact:true}).count(),0);
  await page.getByRole('button',{name:'Close tab picker',exact:true}).click();
  await page.locator('iframe[title="Live camera"]').scrollIntoViewIfNeeded();
  await page.screenshot({path:'/tmp/gs-dashboard-desktop.png',fullPage:true});
  await choose();
  await page.setViewportSize({width:390,height:844});
  assert.equal(await page.locator('.gs26-header-row button, .gs26-header-secondary button').evaluateAll(buttons=>buttons.filter(button=>{const box=button.getBoundingClientRect();return box.width>0&&box.height>0&&box.height<44}).length),0,'mobile header controls retain 44 px touch targets');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no horizontal page scrolling on mobile');
  const nav=page.locator('#dashboard-tab-picker');assert(await nav.evaluate(el=>el.scrollWidth<=el.clientWidth),'tab picker does not scroll sideways');
  await page.getByRole('button',{name:'Close tab picker',exact:true}).click();
  await choose();
  const titleToggle=page.locator('.gs26-title-tab-toggle').first();
  assert((await titleToggle.boundingBox()).height>=44,'mobile title has a full touch target');
  await page.screenshot({path:'/tmp/gs-dashboard-mobile-menu.png',fullPage:true});
  await page.getByRole('button',{name:'Close tab picker',exact:true}).click();
  await page.locator('iframe[title="Live camera"]').scrollIntoViewIfNeeded();
  await page.screenshot({path:'/tmp/gs-dashboard-mobile.png',fullPage:true});
  await page.setViewportSize({width:320,height:568});
  await choose();await page.getByRole('button',{name:'Data Export',exact:true}).click();
  const exportPanel=page.locator('.gs26-export-scroll');
  assert(await exportPanel.evaluate(el=>el.scrollHeight>el.clientHeight),'export content exceeds viewport');
  await page.getByText('Legacy CSV / clock settings',{exact:true}).scrollIntoViewIfNeeded();
  assert(await exportPanel.evaluate(el=>el.scrollTop>0),'export scroll reaches lower controls');
  await page.screenshot({path:'/tmp/gs-export-mobile.png',fullPage:true});
  await page.setViewportSize({width:390,height:844});
  // The console never lets the last administrator be demoted, so give the station a
  // second one before changing test-admin's role.
  adminAccounts.push({...structuredClone(adminAccounts[0]),username:'second-admin'});
  session.roles=['admin'];await page.reload();
  await page.locator('.gs26-header-menu-toggle').filter({hasText:'Tools'}).click();
  await openAdmin();
  await page.locator('[data-settings-header]').getByRole('heading',{name:'Users and permissions',exact:true}).waitFor();
  assert.equal(await page.getByRole('button',{name:'Broadcast studio',exact:true}).count(),0,'admin has no stream redirect');
  assert.equal(await page.getByRole('button',{name:'Voice chat',exact:true}).count(),0,'admin has no voice redirect');
  // The console shows each account as a card; edits happen in its "Edit <name>" panel,
  // and removing or narrowing access asks once before saving.
  const account=name=>page.locator('.gs26-admin li.admin-user').filter({has:page.getByRole('heading',{name,exact:true})});
  const editor=async name=>{const card=account(name);const panel=card.locator('details.admin-editor');if(!await panel.evaluate(e=>e.open))await card.getByText('Edit '+name,{exact:true}).click();return card;};
  // Removing access asks first (admin_console.rs); then every account save is confirmed as a
  // setting that matters (setting_confirm.rs, since 47a34471). Either dialog appears after the click.
  const save=async name=>{await page.getByRole('button',{name:'Save '+name,exact:true}).click();const confirm=page.getByRole('dialog',{name:'Confirm account change'}).or(page.getByRole('alertdialog',{name:'Confirm account change'})),setting=page.getByTestId('setting-confirm-button');
    for(let i=0;i<100;i++){if(await confirm.count()&&await confirm.isVisible())await confirm.getByRole('button',{name:'Confirm and save',exact:true}).click();else if(await setting.count()&&await setting.isVisible()){await setting.click();return;}await page.waitForTimeout(50);}};
  let card=await editor('test-admin');
  await card.getByRole('radio',{name:/^Custom access/}).check();
  await save('test-admin');
  await page.getByText('Account saved',{exact:true}).waitFor();
  assert(!adminAccounts[0].roles.includes('admin'));
  card=await editor('test-admin');
  await card.getByLabel('Join and talk on voice chat',{exact:true}).check();
  await save('test-admin');
  await page.getByText('Account saved',{exact:true}).waitFor();
  assert.equal(adminAccounts[0].permissions.voice_transmit,true);
  assert.equal(adminAccounts[0].permissions.send_commands,false,'stored explicit grants stay separate from the role');
  card=await editor('test-admin');
  await card.getByRole('radio',{name:/^Administrator/}).check();
  await save('test-admin');
  await page.getByText('Account saved',{exact:true}).waitFor();
  assert(adminAccounts[0].roles.includes('admin'));
  card=await editor('test-admin');
  await card.getByLabel(/^Disable/).check();
  await save('test-admin');
  await page.getByText(/Keep at least one enabled/).waitFor();
  card=await editor('test-admin');
  await card.getByLabel(/^Disable/).uncheck();
  await page.getByText('Add user',{exact:true}).click();
  await page.getByLabel('Username',{exact:true}).fill('new-viewer');
  await page.getByLabel('Temporary password',{exact:true}).fill('FakeTestPassword42');
  await page.getByRole('radio',{name:/^Viewer/}).check();
  await page.getByRole('button',{name:'Create account',exact:true}).click();
  await page.getByRole('heading',{name:'new-viewer',exact:true}).waitFor();
  assert.equal(await page.getByLabel('Temporary password',{exact:true}).inputValue(),'');
  await page.setViewportSize({width:320,height:780});
  assert(await page.locator('.gs26-admin').evaluate(n=>n.scrollWidth<=n.clientWidth),'admin fits narrow screens: '+await page.locator('.gs26-admin').evaluate(n=>{const box=n.getBoundingClientRect();return [...n.querySelectorAll('*')].filter(e=>e.getBoundingClientRect().right>box.right+1).slice(0,6).map(e=>e.tagName+'.'+e.className+' '+Math.round(e.getBoundingClientRect().right)+'>'+Math.round(box.right)).join(' | ');}));
  assert((await page.getByRole('button',{name:'Back to all Ground Station settings',exact:true}).boundingBox()).height>=44,'the category page uses the shared button height');
  await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(page.getByRole('button',{name:'Back to all Ground Station settings',exact:true}));
  await page.getByRole('button',{name:'Close',exact:true}).click();
  adminAccounts.push({...structuredClone(adminAccounts[0]),username:'ui-test'});
  await openAdmin();
  const ownAccount=page.locator('.gs26-admin li.admin-user').filter({has:page.getByRole('heading',{name:'ui-test',exact:true})});
  await ownAccount.getByText('Edit ui-test',{exact:true}).click();
  assert(await ownAccount.getByRole('radio',{name:/^Custom access/}).isDisabled(),'cannot remove own admin role');
  assert(await ownAccount.getByLabel(/^Disable/).isDisabled(),'cannot disable own account');
  await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(page.getByRole('button',{name:'Back to all Ground Station settings',exact:true}));
  await page.getByRole('button',{name:'Close',exact:true}).click();
  session.roles=[]; session.username='other-user'; session.permissions.send_commands=false;

  await page.reload();await choose();
  assert.equal(await page.getByRole('button',{name:'Stream Manager',exact:true}).count(),0,'manager is permission gated');
  assert.equal(await page.getByRole('button',{name:'Admin',exact:true}).count(),0,'admin area is permission gated');
  assert.equal(await page.locator('[aria-label="Pinned telemetry"]').count(),0,'another user starts with their own pins');
  assert.equal(await page.getByRole('button',{name:'Voice Chat',exact:true}).count(),1,'another user has independent tab visibility');
  await page.getByRole('button',{name:'Voice Chat',exact:true}).click();
  await page.frameLocator('#gs26-crew-voice').getByText('Media tool fixture').waitFor({state:'visible'});
  assert((await page.locator('#gs26-crew-voice').boundingBox()).height>300,'voice fills mobile tab');
  await choose();await page.getByRole('button',{name:'Share camera',exact:true}).click();
  await page.frameLocator('#gs26-media').getByText('Media tool fixture').waitFor({state:'visible'});
  assert((await page.locator('#gs26-media').boundingBox()).height>300,'cameras fill mobile tab');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'media fits mobile width');
  // Leaving Share camera for another tab must show that tab, not a blank page.
  await choose();await page.getByRole('button',{name:'Telemetry',exact:true}).click();await page.locator('.gs26-workspace').waitFor({state:'visible',timeout:5000});
  for(const source of ['kg50','kg1000_absolute']) {
    fillSource=source;
    await page.reload();await choose();await page.getByRole('button',{name:'Telemetry',exact:true}).click();
    for(const tab of ['LOADCELL','DAQ']) {
      // The tab strip collapses behind a toggle only where it does not fit.
      const tabsToggle=page.getByRole('button',{name:/(Show|Hide) data tabs/});await tabsToggle.waitFor();if(/^Show/.test(await tabsToggle.innerText()))await tabsToggle.click();
      await page.getByRole('button',{name:tab,exact:true}).click();
      for(const cell of ['1000 kg','50 kg']) {
        const subtabsToggle=page.getByRole('button',{name:/(Show|Hide) subtabs/});await subtabsToggle.waitFor();if(/^Show/.test(await subtabsToggle.innerText()))await subtabsToggle.click();
        await page.getByRole('button',{name:cell,exact:true}).click();
        const expected=cell===(source==='kg50'?'50 kg':'1000 kg');
        if(expected) await page.getByText('Fill %',{exact:true}).first().waitFor({state:'visible'});
        else assert.equal(await page.getByText('Fill %',{exact:true}).count(),0,`${tab} ${cell} must not show other cell's fill`);
      }
    }
  }
  // Exercise request dispatch for the complete HITL command inventory in an
  // isolated WebSocket mock. Nothing connects to a GroundStation or board.
  const commands=['Postinit','Launch','GroundStationLaunch','ToggleButtonInterlock','ToggleGroundStationControl','ToggleLaunchInterlock','TogglePhysicalLaunchMode','ResetLaunchLatch','ToggleAvBayUnderglow','ToggleFlightBuzzer','Igniter','IgniterSequence','RetractPlumbing','AdvanceFlightState','RewindFlightState','DeployParachute','ExpandParachute','ReinitSensors','ReinitBarometer','ReinitIMU','DisableIMU','KalmanStop','KalmanReset','KalmanStart','Dump','Pilot','NormallyOpen','Nitrogen','Nitrous','Abort','StartFill','PauseFill','CancelFill','NitrogenTest','ValveSelfTest','ResetFlightState','ResetTClock'];
  dashboardLayout.actions_tab.actions=commands.map(cmd=>({label:cmd,cmd,group:['StartFill','PauseFill','CancelFill','NitrogenTest','ValveSelfTest'].includes(cmd)?'GSE sequence actions':'Command acceptance',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
  actionPolicy={key_enabled:true,software_buttons_enabled:true,controls:commands.map(cmd=>({cmd,enabled:true,blink:'none',...(['Nitrogen','Nitrous'].includes(cmd)?{actuated:false}:{})}))};
  session.permissions.send_commands=true;
  gseStatus={phase:'idle',message:'Isolated test',nitrogen_passed:false,self_test_locked:false,current_step_psi:0,pressure_psi:null,baseline:null,dry_self_test_confirmed:false,configuration_error:null,request_gate:{hitl_mode:true,flight_state:'Startup',prelaunch:true,button_interlock_satisfied:true}};
  const commandContext=await browser.newContext({viewport:{width:1280,height:900}});
  await commandContext.addInitScript(({session,origin})=>{if(!localStorage.getItem('navigation-style'))localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  // New Playwright's WebSocket mock uses URL.parse, absent in older system Chrome.
  await commandContext.addInitScript(()=>{if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};});
  const requests=[];let commandSocket;
  // Keep the debug bundle's hot-reload socket inert in this static fixture.
  await commandContext.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await commandContext.routeWebSocket(url=>url.pathname==='/ws'&&url.searchParams.get('token')==='ui-token',socket=>{
    commandSocket=socket;alertSockets.add(socket);
    if(conditionFramesEnabled)socket.send(JSON.stringify({ty:'AlertConditions',data:conditionSnapshot}));
    socket.onMessage(message=>requests.push(JSON.parse(String(message)).cmd));
    const timer=setInterval(()=>socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy})),500);
    socket.onClose(()=>{clearInterval(timer);alertSockets.delete(socket);});
  });
  const commandPage=await commandContext.newPage();
  commandPage.on('console',message=>{if(message.type()==='error')fs.appendFileSync('/tmp/gs-command-inventory-console.log',message.text()+'\n');});
  commandPage.on('pageerror',error=>errors.push(error.message));
  commandPage.on('dialog', dialog => { errors.push('Unexpected platform JS dialog: '+dialog.message()); dialog.dismiss(); });
  await commandPage.goto(origin+'/dashboard');
  await commandPage.getByRole('button',{name:/Choose tab/}).click().catch(async error=>{
    fs.writeFileSync('/tmp/gs-command-inventory-errors.json',JSON.stringify(errors));
    fs.writeFileSync('/tmp/gs-command-inventory-body.txt',await commandPage.locator('body').innerText());
    await commandPage.screenshot({path:'/tmp/gs-command-inventory-failure.png',fullPage:true});
    throw error;
  });
  await commandPage.getByRole('button',{name:'Actions',exact:true}).click();
  await commandPage.getByRole('checkbox',{name:/gas supplies are isolated/}).check();
  // Physical outputs intentionally expose an Unconfirmed badge until board
  // feedback arrives, so their accessible name is not only the action label.
  // Select the actual action label without hiding or fabricating that feedback.
  const actionButton=cmd=>commandPage.locator('button').filter({has:commandPage.locator(`span[title="${cmd}"]`)}).last();
  // Missing/malformed/incomplete history is uncertainty. A successful event
  // acknowledgement is never substituted for this current server evidence.
  const statusValue=commandPage.locator('.gs26-status-value');
  await statusValue.getByText('Attention',{exact:true}).waitFor();
  conditionChecks.push({case:'missing-current-history',status:await statusValue.innerText()});
  const emptyCurrent=revision=>({version:1,authority:'fixture.condition.history',revision,complete:true,evaluated:[],awaiting_evidence:[],persistence_error:null,history_integrity:null,records:[]});
  publishConditions(emptyCurrent(1));await statusValue.getByText('Nominal',{exact:true}).waitFor();
  assert.deepEqual(await (await commandPage.request.get(origin+'/api/alert_conditions')).json(),conditionSnapshot,'HTTP and WS use the actual same current snapshot DTO');
  publishConditions({version:'malformed'});await statusValue.getByText('Attention',{exact:true}).waitFor();
  conditionChecks.push({case:'malformed-history',status:await statusValue.innerText()});
  publishConditions(emptyCurrent(2));await statusValue.getByText('Nominal',{exact:true}).waitFor();
  publishConditions({...emptyCurrent(3),complete:false,awaiting_evidence:['fixture.pending']});
  await statusValue.getByText('Attention',{exact:true}).waitFor();
  conditionChecks.push({case:'incomplete-history',status:await statusValue.innerText()});
  publishConditions(emptyCurrent(4));await statusValue.getByText('Nominal',{exact:true}).waitFor();
  conditionChecks.push({case:'complete-empty-current-history',status:await statusValue.innerText()});
  if(process.env.GS_TYPED_ALERT_RESULT)fs.writeFileSync(process.env.GS_TYPED_ALERT_RESULT,JSON.stringify(conditionChecks,null,2));
  const unconfirmedOutputs=new Set(['Dump','NormallyOpen','NitrogenClose','NitrousClose','Pilot','Igniter','RetractPlumbing']);
  for(const cmd of commands){
    if(cmd==='ValveSelfTest'){const isolated=commandPage.getByRole('checkbox',{name:/gas supplies are isolated/});await isolated.click();assert.equal(await commandPage.getByText('Tick the box above to confirm isolation and unlock the valve self-test.',{exact:true}).count(),0,'the checkbox needs no instruction strip');await (async(p,re)=>{const d=p.getByRole('dialog',{name:'Sequence diagnostics'});await p.getByRole('button',{name:'About Sequence diagnostics',exact:true}).first().click();await d.getByText(re).waitFor();await d.getByRole('button',{name:'Close',exact:true}).click();await d.waitFor({state:'detached'});})(commandPage,/Fixture isolation 2:false/);assert.equal(await isolated.isChecked(),false,'current locked status has reached this UI before renewed confirmation');await isolated.click();await commandPage.getByText('Self-test confirmation accepted. Backend interlocks still apply.',{exact:true}).waitFor();}
    if(cmd==='ValveSelfTest')assert.deepEqual(selfTestConfirmations,[{confirmed:true},{confirmed:false},{confirmed:true}],'renewing isolation sends a fresh actual confirmation, not an already-checked no-op');
    const count=requests.length;
    const button=actionButton(cmd);
    assert(await button.isEnabled(),`${cmd} remains permitted by the authoritative action policy`);
    if(unconfirmedOutputs.has(cmd))assert.match(await button.innerText(),/unconfirmed/i,`${cmd} has no invented output confirmation`);
    if(['Nitrogen','Nitrous'].includes(cmd)){assert.equal(await button.getAttribute('data-dispatch-command'),cmd,`${cmd} known OFF selects explicit OPEN`);assert.equal(await button.getByText('Unconfirmed',{exact:true}).count(),0,'explicit OFF feedback is known');assert(!(await button.evaluate(e=>getComputedStyle(e).boxShadow)).includes('0px 0px 14px'),'known OFF is dark');}
    await button.click().catch(async error=>{fs.writeFileSync('/tmp/gs-command-inventory-body.txt',await commandPage.locator('body').innerText());throw error;});
    if (['ResetFlightState','ResetTClock'].includes(cmd)) {
      const dialog=commandPage.getByRole('alertdialog',{name:'Confirm reset'});
      await dialog.waitFor({state:'visible'});
      assert.equal(requests.length,count,'Opening confirmation cannot dispatch');
      await dialog.getByRole('button',{name:'Confirm reset',exact:true}).click({clickCount:2});
    }
    for(let attempt=0;attempt<100&&requests.length===count;attempt++)await new Promise(resolve=>setTimeout(resolve,20));
    assert.equal(requests.length,count+1,`${cmd} dispatches exactly one request`);
    assert.equal(requests[count],cmd,`${cmd} retains the backend command name`);
    if(unconfirmedOutputs.has(cmd))assert.match(await button.innerText(),/unconfirmed/i,`${cmd} dispatch cannot confirm physical output`);
    if(['Nitrogen','Nitrous'].includes(cmd))assert(!(await button.evaluate(e=>getComputedStyle(e).boxShadow)).includes('0px 0px 14px'),'OPEN request without new owner feedback cannot invent physical ON');
  }
  await verifyOwnedResetShield({commandPage,commandContext,actionButton,requests});
  for(const cmd of ['ResetFlightState','ResetTClock']){
    const count=requests.length;
    await actionButton(cmd).click();
    const dialog=commandPage.getByRole('alertdialog',{name:'Confirm reset'});
    await dialog.waitFor({state:'visible'});
    await dialog.getByRole('button',{name:'Cancel',exact:true}).click();
    await actionButton(cmd).click();
    await dialog.waitFor({state:'visible'});
    await commandPage.keyboard.press('Escape');
    await dialog.waitFor({state:'detached'});
    await new Promise(resolve=>setTimeout(resolve,300));
    assert.equal(requests.length,count,`${cmd} Cancel and Escape send no request`);
  }
  assert.equal(await commandPage.getByRole('alert').filter({hasText:'Command not sent:'}).count(),0);
  await commandPage.getByRole('button',{name:/Choose tab/}).click();
  await commandPage.getByRole('button',{name:'Dashboard',exact:true}).click();
  const liveRows=[
    ['LOADCELL_50_WEIGHT_KG','DAQ',[12.34]],['LOADCELL_WEIGHT_KG','DAQ',[987.65]],
    ['OX_TANK_PRESSURE','VB',[720.5]],['LOADCELL_FILL_PERCENT','DAQ',[82.25]],
    ['BATTERY_VOLTAGE','GB',[14.05]],['BATTERY_VOLTAGE','VB',[16.24]],
    ['VALVE_STATE','VB',[0,1,1,0,0,0,0,0]]
  ];
  for(const width of [1280,844,390,320]) {
    await commandPage.setViewportSize({width,height:900});
    const now=Date.now();commandSocket.send(JSON.stringify({ty:'TelemetryBatch',data:liveRows.map(([data_type,sender_id,values])=>({data_type,sender_id,values,timestamp_ms:now,received_timestamp_ms:now}))}));
    for(const [label,value] of [['50 kg loadcell','12.34 kg'],['1000 kg loadcell','987.65 kg'],['Fill box battery','14.05 V'],['Valve board battery','16.24 V'],['Vent','Open / On'],['Nitrogen','Closed / Off'],['Nitrous','Closed / Off']]) {
      const card=commandPage.locator('.gs26-dashboard-card').filter({has:commandPage.getByText(label,{exact:true})});
      await card.getByText(value,{exact:true}).waitFor();
    }
    assert(await commandPage.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'live overview fits '+width);
    await commandPage.screenshot({path:`/tmp/gs-live-overview-${width}.png`,fullPage:true});
  }
  await pinCards(commandPage,['50 kg loadcell']);
  const cardCount=await commandPage.locator('.gs26-dashboard-card').count();
  for (const [state,fc,phase] of [['Launch',null,'Launch'],['InFlight','Ascent','In flight'],['Landed','Recovery','Landed']]) {
    commandSocket.send(JSON.stringify({ty:'FlightState',data:{state,fill_phase:null,fc_phase:fc&&{value:null,label:fc,source:'fc_state_report',age_ms:0}}}));
    await commandPage.locator('.gs26-status-flight').getByText(phase,{exact:true}).waitFor();
    assert.equal(await commandPage.locator('.gs26-dashboard-card').count(),cardCount,'Dashboard stays stable in '+phase);
    await commandPage.locator('[aria-label="Pinned telemetry"]').getByText('50 kg loadcell',{exact:true}).waitFor();
  }
  await commandPage.setViewportSize({width:1280,height:900});
  await openSettings(commandPage);await openSettingsSection(commandPage,'layout');
  await commandPage.getByLabel('Navigation',{exact:true}).selectOption('sidebar');
  await commandPage.getByRole('button',{name:'Close',exact:true}).click();
  await commandPage.locator('.gs26-navigation-rail').getByRole('link',{name:'Settings',exact:true}).click();
  // Settings reopens at its root after a close; Layout holds the pins.
  await openSettingsSection(commandPage,'layout');
  await commandPage.getByRole('heading',{name:/Pin telemetry to the top bar/}).waitFor();
  await commandPage.getByRole('checkbox',{name:'1000 kg loadcell',exact:true}).check();
  await commandPage.getByRole('button',{name:'Close',exact:true}).click();
  await commandPage.locator('[aria-label="Pinned telemetry"]').getByText('1000 kg loadcell',{exact:true}).waitFor();
  const observer=await commandContext.newPage();
  await observer.goto(origin+'/dashboard');
  await observer.locator('.gs26-status-value').waitFor();
  const warningTime=Date.now();
  const warn=(timestamp,message)=>{for(const socket of alertSockets)socket.send(JSON.stringify({ty:'Warning',data:{timestamp_ms:timestamp,message}}));};
  warn(warningTime,'Isolated warning fixture');
  for(const client of [commandPage,observer])await client.locator('.gs26-status-value').getByText('Attention',{exact:true}).waitFor();
  for(const client of [commandPage,observer])await client.locator('.gs26-status-count').filter({hasText:'Warnings: 1'}).waitFor();
  alertAckFailure=true;
  await commandPage.getByRole('button',{name:'Clear warnings',exact:true}).click();
  await commandPage.getByRole('alert').getByText('Could not clear warnings. Please retry.',{exact:true}).waitFor();
  assert.equal(await commandPage.locator('.gs26-status-value').innerText(),'Attention','a failed request must not clear warning state');
  alertAckFailure=false;
  await commandPage.getByRole('button',{name:'Clear warnings',exact:true}).click();
  for(const client of [commandPage,observer])await client.locator('.gs26-status-value').getByText('Nominal',{exact:true}).waitFor();
  for(const client of [commandPage,observer])assert.equal(await client.locator('.gs26-status-count').filter({hasText:'Warnings:'}).count(),0,'acknowledged warning history must not leave a badge');
  assert.equal(alertAckRequests.length,2);
  assert(alertAckRequests.every(request=>request.warning_timestamp_ms===warningTime&&request.error_timestamp_ms===0),'warning clearing must not acknowledge errors');
  warn(warningTime+1,'A new warning must remain active');
  for(const client of [commandPage,observer])await client.getByRole('button',{name:'Clear warnings',exact:true}).waitFor();
  for(const socket of alertSockets)socket.send(JSON.stringify({ty:'Error',data:{timestamp_ms:warningTime+2,message:'Independent error fixture'}}));
  await commandPage.getByRole('button',{name:'Clear warnings',exact:true}).click();
  await commandPage.getByRole('button',{name:'Clear warnings',exact:true}).waitFor({state:'detached'});
  assert.equal(await commandPage.locator('.gs26-status-value').innerText(),'Attention','clearing warnings must not clear independent errors');
  assert(alertAckRequests.every(request=>request.error_timestamp_ms===0));
  await observer.close();
  await verifyRetiredResetAuth({commandPage,actionButton,requests});
  await commandContext.close();
  session.roles=['admin'];session.username='ui-test';session.permissions.send_commands=true;await page.reload();
  // Dedicated navigation restores the actual last tab, including after reload.
  await choose();await page.getByRole('button',{name:/^Detailed/}).click();
  await page.getByRole('navigation',{name:'Information categories'}).waitFor();
  await choose();await page.getByRole('button',{name:'Stream Manager',exact:true}).click();
  await page.getByRole('heading',{name:'Broadcast studio'}).waitFor();
  await page.reload();await page.getByRole('heading',{name:'Broadcast studio'}).waitFor();
  await page.getByTestId('stream-surface-leave').click();
  await page.getByRole('navigation',{name:'Information categories'}).waitFor();
  await choose();await page.getByRole('button',{name:'Mission Live',exact:true}).click();
  await page.getByTestId('stream-surface-leave').click();
  await page.getByRole('navigation',{name:'Information categories'}).waitFor();
  // A stale remembered primary session must not overwrite live RRLS identity.
  session.station_name='RRLS';session.station_role='rrls';
  await page.reload();await page.waitForFunction(()=>document.title==='RRLS');
  await choose();await page.getByRole('button',{name:'Dashboard',exact:true}).click();
  assert.equal(await page.title(),'RRLS');
  assert.match(await page.locator('.gs26-connection-notice').innerText(),/RRLS/,'connection labels follow the actual server identity');
  session.station_name='GroundStation';session.station_role='primary';
  await page.reload();await page.waitForFunction(()=>document.title==='UBSEDS GS');
  session.roles=['stream_viewer'];session.permissions.send_commands=false;session.permissions.voice_transmit=false;session.permissions.camera_publish=false;
  await page.reload();
  await page.getByText('Waiting for the delayed broadcast program…',{exact:true}).waitFor();
  assert.equal(await page.getByRole('navigation',{name:'Mission navigation'}).count(),0,'viewer role mounts no mission navigation');
  assert.equal(await page.locator('.gs26-status-shell,.gs26-program-editor').count(),0,'viewer has no mission status or operator controls');
  assert.equal(await page.getByTestId('stream-surface-leave').count(),0,'viewer role cannot return to mission controls');
  assert.deepEqual(errors,[]);
  console.log('PASS: no dashboard model, persistent/resizable camera cards, offline recovery, stream manager permissions, card editing, live pins, per-user persistence, hidden tabs, iframe session handoff/lifetime, desktop and mobile tab picker, shared checklist tab (tested separately), stream-only Mission Live, selected-loadcell fill in Loadcell and DAQ, all 55 command buttons, recovery confirmation acceptance and cancellation, phase-independent Dashboard and pins, sidebar pin settings, shared warning clearing and error preservation');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}

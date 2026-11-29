// Real Wasm UI with a synthetic authenticated HTTP/WS backend. No hardware.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
const status=JSON.parse(fs.readFileSync('tests/fixtures/board-recovery/status-example.json'));status.principal.username='ui-test';status.resync_target_state=1;status.boards.find(board=>board.id==='AB').network.age_ms=30000;
const unknown=status.boards.find(board=>board.id==='GB');Object.assign(unknown,{state:null,state_label:'Unknown',message:'Cached application metadata only; no physical recovery'});unknown.capabilities={...unknown.capabilities,query:false,prepare_recover:false,recover:false,resync:false,endpoint_verified:false};
const prepare=JSON.parse(fs.readFileSync('tests/fixtures/board-recovery/prepare-example.json'));
fixture=fixture.replace('let lists={',`const captureDir=${JSON.stringify(process.env.GS_UI_ARTIFACT_DIR||'')};let boardRecovery=${JSON.stringify(status)},challengeTemplate=${JSON.stringify(prepare)},prepared=[],confirmed=[],queried=[],ttl=30000,delayStatusMs=0,recoveryPolls=0,statusFailures=0,prepareFailures=0;
const boardRecoveryInitial=JSON.parse(JSON.stringify(boardRecovery));
const observed=['AB','VB','GB','DAQ'];
const topology=()=>({generated_ms:Date.now(),simulated:false,nodes:[],links:[],health:observed.map(id=>{const b=boardRecovery.boards?.find(b=>b.id===id)||{};return {sender_id:id,healthy:b.network?.healthy??false,age_ms:b.network?.age_ms??0,last_seen_ms:Date.now(),disconnects:b.network?.disconnects??0,reconnects:b.network?.reconnects??0,rx_observations:1,observed_ms:30000,offline_ms:0,longest_outage_ms:0,current_outage_ms:0};})});
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/network_topology'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(topology()));return;}
  if(pathname==='/api/board-recovery/status'){recoveryPolls++;if(statusFailures>0){statusFailures--;res.statusCode=503;res.end('{}');return;}const response=JSON.parse(JSON.stringify(boardRecovery)),delay=delayStatusMs;if(delay){await new Promise(r=>setTimeout(r,delay));const board=response.boards?.find(b=>b.id==='AB');if(board)board.label='AB delayed fixture';}res.setHeader('Content-Type','application/json');res.end(JSON.stringify(response));return;}
 if(pathname.startsWith('/api/board-recovery/')){
 assert.equal(req.headers.authorization,'Bearer ui-token');let text='';for await(const data of req)text+=data;const body=JSON.parse(text);
 res.setHeader('Content-Type','application/json');
 if(pathname.endsWith('/query')){assert.equal(boardRecovery.boards.find(b=>b.id===body.board)?.capabilities.query,true);queried.push(body);res.end(JSON.stringify({accepted:true,operation:null,message:'Synthetic query accepted; no outputs.'}));return;}
 if(pathname.endsWith('/prepare')){const proofBoard=boardRecovery.boards.find(b=>b.id===body.board);if(body.action==='resync'&&proofBoard&&!proofBoard.readback_valid_for_ms){res.statusCode=409;res.end(JSON.stringify({message:'Synthetic: Resync needs fresh board proof; nothing was sent.'}));return;}if(prepareFailures>0){prepareFailures--;res.statusCode=409;res.end(JSON.stringify({message:'Synthetic fresh preparation was refused; no recovery sent.'}));return;}if(body.action==='recover_abort'){const board=boardRecovery.boards.find(b=>b.id===body.board);assert.equal(board?.capabilities.prepare_recover,true,'only explicit server preparation capability opens a challenge');board.age_ms=20;board.readback_valid_for_ms=4950;board.capabilities.recover=true;}prepared.push(body);const targets=body.board?[body.board]:boardRecovery.boards.map(b=>b.id);const confirmation=body.action==='recover_abort'?'RECOVER '+body.board:body.action==='resync'?'RESYNC '+body.board+' TO IDLE':body.action==='change_mode'?'CHANGE MODE '+body.mode.toUpperCase():'RESET ALL STARTUP';const summary=body.action==='reset_startup'?challengeTemplate.summary:'Operator '+body.action+' for '+targets.join(', ')+'. Preserve clock, calibration and network power. Readback is not physical valve position.';const result={...challengeTemplate,summary,action:body.action,targets,backend_instance:boardRecovery.backend_instance,principal_context:boardRecovery.principal.context,reset_epoch:boardRecovery.reset_epoch,expires_in_ms:ttl,confirmation,...(body.action==='resync'?{resync_target_state:boardRecovery.resync_target_state,resync_target_label:'Idle',outputs_unchanged:false}:{})};boardRecovery.confirmation={ticket:result.ticket,backend_instance:result.backend_instance,principal_context:result.principal_context,reset_epoch:result.reset_epoch,action:result.action,targets:result.targets,expires_in_ms:result.expires_in_ms};res.end(JSON.stringify(result));return;}
 if(pathname.endsWith('/confirm')){assert.deepEqual(Object.keys(body).sort(),['backend_instance','confirmation','principal_context','reset_epoch','ticket']);assert.equal(body.backend_instance,boardRecovery.backend_instance);assert.equal(body.principal_context,boardRecovery.principal.context);assert.equal(body.reset_epoch,boardRecovery.reset_epoch);assert.equal(body.ticket,boardRecovery.confirmation?.ticket);boardRecovery.confirmation=null;confirmed.push(body);boardRecovery.operation={id:'c'.repeat(32),action:prepared.at(-1).action,phase:'verifying',targets:prepared.at(-1).board?[prepared.at(-1).board]:boardRecovery.boards.map(b=>b.id),completed:false,success:null,age_ms:0,message:'Awaiting actual board readbacks; ACK alone is insufficient.'};res.end(JSON.stringify({accepted:true,operation:boardRecovery.operation,message:'Synthetic accepted; not device confirmed.'}));return;}
 throw Error('Unexpected recovery path '+pathname);
 }
 if(pathname==='/api/checklists'||`);
fixture+=`try {
 const context=await browser.newContext({viewport:{width:1280,height:1000}});
 await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-more-open','true');if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const sockets=new Set(),commands=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>{sockets.add(s);const heartbeat=setInterval(()=>s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);s.onClose(()=>{clearInterval(heartbeat);sockets.delete(s);});s.onMessage(msg=>commands.push(JSON.parse(msg)));s.send(JSON.stringify({ty:'NetworkTopology',data:topology()}));});
 const publishTopology=()=>{for(const socket of sockets)socket.send(JSON.stringify({ty:'NetworkTopology',data:topology()}));};
 const page=await context.newPage(),errors=[],dialogs=[];page.on('pageerror',e=>errors.push(e.message));page.on('dialog',async d=>{dialogs.push(d.type());await d.dismiss();});
 await page.goto(origin+'/dashboard');await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
 await page.getByRole('link',{name:'Connection',exact:true}).click();await page.getByRole('heading',{name:'Network health',exact:true}).waitFor();
 assert.equal(await page.getByRole('heading',{name:'Board state and recovery'}).count(),0,'no duplicate recovery wall');
 const panel=page.locator('.gs26-network-health'),ab=panel.locator('[data-board="AB"]'),rf=panel.locator('[data-board="GB"]');
 for(const id of ['RF','FC','PB'])assert.equal(await panel.locator('[data-board="'+id+'"]').count(),0,'absent AVBay has no dedicated card '+id);assert.equal(await panel.locator('article[data-board]').count(),4,'one card per observed node');await page.waitForTimeout(2100);assert(recoveryPolls<=5,'all observed cards share one recovery poll owner');
 const stateLine=card=>card.locator('[data-health-line="state"]'),networkLine=card=>card.locator('[data-health-line="network"]');
 await stateLine(ab).getByText(/^Startup/).waitFor();await stateLine(rf).getByText('Unknown',{exact:true}).waitFor();
 assert.equal(await stateLine(ab).getAttribute('data-health'),'unhealthy','a board with a latched Abort is never shown healthy');
 await ab.getByText('Healthy',{exact:true}).waitFor();assert.doesNotMatch(await ab.innerText(),/Boot:|epoch:|register bits:|age .*ms/,'card diagnostics stay folded');
 const healthy=ab.getByText('Healthy',{exact:true});assert.equal(await healthy.evaluate(e=>getComputedStyle(e).color),'rgb(134, 239, 172)','Healthy badge is visibly green');
 const noticeAB=boardRecovery.boards.find(b=>b.id==='AB');
 assert.equal(await ab.getByText('Recovery required',{exact:true}).count(),0,'old status has no inferred recovery badge');
 noticeAB.recovery_required=true;noticeAB.recovery_reason='abort_latched';
 await ab.getByText('Recovery required',{exact:true}).waitFor();
 const recoveryBadge=ab.getByText('Recovery required',{exact:true});assert.equal(await recoveryBadge.evaluate(e=>getComputedStyle(e).color),'rgb(255, 220, 138)','recovery requirement is visibly amber');
 await ab.getByRole('button',{name:'Review recovery…',exact:true}).waitFor();
 await ab.getByRole('button',{name:'More info',exact:true}).click();const recoveryDetails=page.getByRole('dialog',{name:'Board details'});await recoveryDetails.getByText(/This board reports Abort/).waitFor();
 for(const width of[320,390]){await page.setViewportSize({width,height:850});assert(await recoveryDetails.evaluate(e=>e.scrollWidth<=e.clientWidth+1),'recovery explanation wraps on mobile '+width);}
 if(captureDir){fs.mkdirSync(captureDir,{recursive:true});await page.screenshot({path:path.join(captureDir,'recovery-required-mobile.png')});}
 await recoveryDetails.getByRole('button',{name:'Close details',exact:true}).click();noticeAB.recovery_required=false;noticeAB.recovery_reason=null;await ab.getByText('Recovery required',{exact:true}).waitFor({state:'detached'});await page.setViewportSize({width:1280,height:1000});
 assert.equal(prepared.length+confirmed.length+queried.length,0,'recovery notice never autoqueries or prepares');
 // Read-only status queries do not own mutation admission or flicker Recover.
 const backgroundAB=boardRecovery.boards.find(b=>b.id==='AB'),originalBackgroundOp=backgroundAB.operation;
 backgroundAB.operation={action:'query',phase:'querying',completed:false};await page.waitForTimeout(1200);assert(await ab.getByRole('button',{name:'Recover to Idle…'}).isEnabled(),'actual in-flight background query must not disable preparation');
 let queryVisible=true;const queryToggle=setInterval(()=>{queryVisible=!queryVisible;backgroundAB.operation=queryVisible?{action:'query',phase:'querying',completed:false}:null;},500);
 try{for(let until=Date.now()+3200;Date.now()<until;){await page.waitForTimeout(125);assert(await ab.getByRole('button',{name:'Recover to Idle…'}).isEnabled(),'500ms background-query toggles cannot flicker preparation');}}finally{clearInterval(queryToggle);backgroundAB.operation=originalBackgroundOp;}
 boardRecovery.operation={action:'recover_abort',phase:'applying',completed:false};await page.waitForFunction(()=>document.querySelector('[data-board="AB"] button:nth-of-type(2)')?.disabled);assert(await ab.getByRole('button',{name:'Recover to Idle…'}).isDisabled(),'real recovery mutation still owns admission');boardRecovery.operation=null;await page.waitForFunction(()=>!document.querySelector('[data-board="AB"] button:nth-of-type(2)')?.disabled);
 const healthAB=boardRecovery.boards.find(b=>b.id==='AB');healthAB.network.healthy=false;publishTopology();await networkLine(ab).getByText('Unhealthy',{exact:true}).waitFor();healthAB.network.healthy=true;publishTopology();await healthy.waitFor();
 await ab.getByRole('button',{name:'More info',exact:true}).click();let details=page.getByRole('dialog',{name:'Board details'});await details.waitFor();assert(await details.getByText('Boot identity',{exact:true}).isVisible());assert(await details.getByText('Recovery epoch',{exact:true}).isVisible());assert(await details.getByText('Output source',{exact:true}).isVisible());assert(await details.getByText('Query nonce',{exact:true}).isVisible());assert(await details.getByText('Remaining server lease',{exact:true}).isVisible());
 for(const width of[320,390,844,1280]){await page.setViewportSize({width,height:900});assert(await details.evaluate(e=>e.getBoundingClientRect().left>=0&&e.getBoundingClientRect().right<=innerWidth),'details fits '+width);assert(await details.evaluate(e=>e.scrollWidth<=e.clientWidth+1),'details wraps '+width);}
 await page.setViewportSize({width:390,height:850});
 await details.locator('.gs26-modal-scroll-body').evaluate(element=>{element.scrollTop=120;window.__recoveryBody=element;window.__recoveryScroll=element.scrollTop;});
 await details.getByRole('button',{name:'Close details',exact:true}).focus();statusFailures=1;
 for(let until=Date.now()+10000;Date.now()<until;){await page.waitForTimeout(350);assert(await details.locator('.gs26-modal-scroll-body').evaluate(element=>element===window.__recoveryBody&&Math.abs(element.scrollTop-window.__recoveryScroll)<2),'details DOM/scroll persists across refresh');assert(await details.getByRole('button',{name:'Close details',exact:true}).evaluate(element=>element===document.activeElement),'poll must not steal modal focus');assert.match(await ab.locator('[data-health-line="state"]').innerText(),/Startup/,'board state must not flash Unknown');}
 await details.getByRole('button',{name:'Close details',exact:true}).click();await details.waitFor({state:'detached'});await page.setViewportSize({width:1280,height:1000});assert.equal(prepared.length+confirmed.length+queried.length,0,'details never query or prepare');
 assert(await rf.getByRole('button',{name:'Query board'}).isDisabled());assert(await rf.getByRole('button',{name:'Reset metadata to Startup…'}).isDisabled());await rf.getByRole('button',{name:'More info',exact:true}).click();await details.waitFor();assert.match(await details.innerText(),/Cached application metadata only; no physical recovery/);await page.keyboard.press('Escape');await details.waitFor({state:'detached'});
 await panel.getByRole('button',{name:'Recovery tools',exact:true}).click();const tools=page.getByRole('dialog',{name:'Recovery tools',exact:true});
 // Commands are grouped: per-board rows show state and a latched Abort; Reset is its own section.
 assert.deepEqual(await tools.getByRole('tab').allInnerTexts(),['Boards','Reset','Launch readiness']);
 const toolsAB=tools.locator('[data-recovery-board="AB"]');await toolsAB.waitFor();assert.match(await toolsAB.innerText(),/abort latched/i,'latched Abort is visible per board');assert.match(await toolsAB.innerText(),/startup/i);
 await tools.getByRole('tab',{name:'Reset',exact:true}).click();const resetAll=tools.getByRole('button',{name:'Reset all boards to Idle…',exact:true});await resetAll.waitFor();assert(await resetAll.isDisabled(),'reset needs every board fresh and resettable');
 assert((await tools.getByText(/^Unavailable: /).innerText()).length>'Unavailable: '.length,'the refusal reason is shown, not only a disabled button');
 assert.equal(await tools.getByRole('combobox').count(),0,'mode selection belongs in generic Ground Station settings');await tools.getByRole('tab',{name:'Boards',exact:true}).click();await tools.getByRole('button',{name:'Close tools',exact:true}).click();
 assert.equal(prepared.length+confirmed.length+queried.length,0,'mount/poll must not send queries or actions');
 const beforeReasonCommands=commands.filter(message=>typeof message.cmd==='string').length,originalReasonPolicy=JSON.parse(JSON.stringify(actionPolicy));
 actionPolicy={key_enabled:true,software_buttons_enabled:true,controls:[{cmd:'StartFill',enabled:false,blink:'none',actuated:null,disabled_reason:'Fill-system manual control is unavailable while the launch sequence is active.'}]};
 for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy}));
 await page.getByRole('link',{name:'Actions',exact:true}).click();await page.getByRole('button',{name:'Why are controls unavailable?',exact:true}).click();
 const reasonModal=page.getByRole('dialog',{name:'Unavailable controls',exact:true});await reasonModal.getByText('Fill-system manual control is unavailable while the launch sequence is active.',{exact:true}).waitFor();
 for(const width of[320,390]){await page.setViewportSize({width,height:850});assert(await reasonModal.evaluate(e=>e.scrollWidth<=e.clientWidth+1),'backend reason wraps on mobile '+width);}
 if(captureDir){await page.screenshot({path:path.join(captureDir,'unavailable-controls-mobile.png')});}
 actionPolicy.controls[0].enabled=true;actionPolicy.controls[0].disabled_reason=null;for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy}));await reasonModal.getByText('All displayed controls are now available.',{exact:true}).waitFor();assert(await reasonModal.isVisible(),'policy refresh never auto-closes the operator explanation modal');
 await reasonModal.getByRole('button',{name:'Close',exact:true}).click();assert.equal(commands.filter(message=>typeof message.cmd==='string').length,beforeReasonCommands,'reading rejection reasons sends no commands');
 actionPolicy=originalReasonPolicy;for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy}));await page.setViewportSize({width:1280,height:1000});await page.getByRole('link',{name:'Connection',exact:true}).click();

 // Missing/denied new preparation capability never falls back to old fresh recover.
 if(captureDir){fs.mkdirSync(captureDir,{recursive:true});await page.screenshot({path:path.join(captureDir,'connection-desktop.png')});await page.setViewportSize({width:390,height:844});await page.waitForTimeout(300);await page.screenshot({path:path.join(captureDir,'connection-mobile.png')});await page.setViewportSize({width:1280,height:1000});await page.waitForTimeout(300);}
 assert((await panel.boundingBox()).width>700,'observed health cards use the desktop content width rather than a masonry column');
 assert.equal(await page.getByRole('button',{name:'Check launch readiness',exact:true}).count(),0,'launch-readiness detail is not an ever-present network wall');
 await page.getByRole('button',{name:'More network diagnostics',exact:true}).click();const networkDetails=page.getByRole('dialog',{name:'Network diagnostics',exact:true});await networkDetails.waitFor();assert.doesNotMatch(await networkDetails.innerText(),/Flight Computer|RF Board|Power Board/,'advanced board tables omit never-observed AV boards');await networkDetails.getByRole('button',{name:'Close diagnostics',exact:true}).click();await networkDetails.waitFor({state:'detached'});
 const initialPrepareAB=JSON.parse(JSON.stringify(boardRecovery.boards.find(b=>b.id==='AB'))),prepareAB=boardRecovery.boards.find(b=>b.id==='AB');
 for(const capability of[undefined,false]){
  if(capability===undefined)delete prepareAB.capabilities.prepare_recover;else prepareAB.capabilities.prepare_recover=capability;
  await page.waitForFunction(()=>document.querySelector('[data-board="AB"] button:nth-of-type(2)')?.disabled);
  assert.equal(prepared.length+confirmed.length+queried.length,0,'denied preparation must not query or dispatch');
 }
 // An explicit prepare capability refreshes old proof; it never confirms recovery itself.
 prepareAB.capabilities.prepare_recover=true;prepareAB.capabilities.recover=false;prepareAB.age_ms=15000;prepareAB.readback_valid_for_ms=0;
 await page.waitForTimeout(1200);
 {const before=prepared.length;await ab.getByRole('button',{name:'Resync…'}).click();await page.getByText('Synthetic: Resync needs fresh board proof; nothing was sent.').first().waitFor();assert.equal(await page.getByRole('alertdialog').count(),0,'resync still requires actual fresh proof');assert.equal(prepared.length,before);assert.equal(confirmed.length,0);}
 assert(await ab.getByRole('button',{name:'Recover to Idle…'}).isEnabled(),'prepare has no two-second query-click race');
 await ab.getByRole('button',{name:'Recover to Idle…'}).click();const prepareModal=page.getByRole('alertdialog');await prepareModal.waitFor();
 assert.equal(prepared.length,1);assert.equal(prepared[0].action,'recover_abort');assert.equal(confirmed.length,0);assert.equal(queried.length,0,'prepare uses only the server prepare endpoint');
 assert(await prepareModal.getByRole('button',{name:'Confirm recovery action'}).isEnabled(),'server-bound review needs an explicit confirmation click, not typed text');assert.equal(await prepareModal.locator('input').count(),0,'recovery confirmation has no phrase field');
 await prepareModal.getByRole('button',{name:'Cancel',exact:true}).click();await prepareModal.waitFor({state:'detached'});assert.equal(confirmed.length,0);
 Object.assign(prepareAB,initialPrepareAB);boardRecovery.confirmation=null;
 // The original proof lease is supplied by the server, never a UI constant.
 ttl=1200;await ab.getByRole('button',{name:'Recover to Idle…'}).click();await prepareModal.waitFor();const beforeExpiryPrepare=prepared.length;
 await prepareModal.getByRole('button',{name:'Refresh review',exact:true}).waitFor();await prepareModal.getByText(/older than a few seconds/).waitFor();assert.equal(confirmed.length,0,'expiry sends no recovery');
 await page.waitForTimeout(600);assert.equal(prepared.length,beforeExpiryPrepare,'expiry never automatically prepares again');assert(await prepareModal.isVisible(),'expired review remains visible');
 prepareFailures=1;await prepareModal.getByRole('button',{name:'Refresh review',exact:true}).click();await prepareModal.getByText(/Synthetic fresh preparation was refused/).waitFor();assert(await prepareModal.isVisible(),'failed explicit refresh keeps review and visible error');assert.equal(confirmed.length,0);
 ttl=30000;await prepareModal.getByRole('button',{name:'Refresh review',exact:true}).click();await page.waitForFunction(n=>n===document.querySelectorAll('[role=alertdialog]').length,1);await prepareModal.getByRole('button',{name:'Refresh review',exact:true}).waitFor({state:'detached'});assert.equal(prepared.length,beforeExpiryPrepare+1,'only explicit refresh obtains new proof');assert.equal(confirmed.length,0,'refresh never confirms recovery');assert(await prepareModal.getByRole('button',{name:'Confirm recovery action'}).isEnabled());await prepareModal.getByRole('button',{name:'Cancel',exact:true}).click();await prepareModal.waitFor({state:'detached'});boardRecovery.confirmation=null;
 await ab.getByRole('button',{name:'Query board'}).click();await page.getByText(/Synthetic query accepted/).waitFor();assert.deepEqual(queried,[{board:'AB'}]);
 const originalDelayedPolicy=boardRecovery.reset_startup_policy;boardRecovery.reset_startup_policy={version:1,global_startup_best_effort:true,mode:'normal',base_required_boards:['RF','FC','PB','AB','VB','GB','DAQ'],optional_proofs:true};delayStatusMs=2300;
 await ab.getByRole('button',{name:'Recover to Idle…'}).click();let modal=page.getByRole('alertdialog');await modal.waitFor();
 assert.match(await modal.innerText(),/Frozen targets: AB/);assert.equal(confirmed.length,0);assert(await modal.getByRole('button',{name:'Confirm recovery action'}).isEnabled());assert.equal(await modal.locator('input').count(),0);
 const cancelReview=modal.getByRole('button',{name:'Cancel',exact:true});await cancelReview.focus();statusFailures=1;
 for(let until=Date.now()+10000;Date.now()<until;){await page.waitForTimeout(350);assert(await modal.isVisible(),'valid server proof across2.3s status transport must not close manual confirmation');assert(await cancelReview.evaluate(element=>element===document.activeElement),'review focus survives refresh');assert.equal(await modal.locator('input').count(),0,'no typed phrase is introduced during refresh');assert.equal(confirmed.length,0);}
 // Expiring actual state/capability fields cannot destroy a live server ticket.
 const liveAB=boardRecovery.boards.find(b=>b.id==='AB'),savedAB=JSON.parse(JSON.stringify(liveAB));
 Object.assign(liveAB,{age_ms:15000,readback_valid_for_ms:0,state:null,abort_latched:null,safe_outputs:null,commanded_outputs:null});liveAB.capabilities={...liveAB.capabilities,recover:false,reset_startup:false};
 await page.waitForTimeout(2250);assert(await modal.isVisible(),'server30s identity survives real2s null/stale readback fields');assert.equal(confirmed.length,0);assert.equal(queried.length,1,'stale confirmation never autoqueries boards');
 assert.equal(await modal.evaluate(e=>getComputedStyle(e).fontFamily),await panel.evaluate(e=>getComputedStyle(e).fontFamily),'native DOM confirmation inherits system font');
 Object.assign(liveAB,savedAB);
 await modal.getByRole('button',{name:'Cancel',exact:true}).click();await modal.waitFor({state:'detached'});assert.equal(confirmed.length,0);delayStatusMs=0;boardRecovery.reset_startup_policy=originalDelayedPolicy;await page.waitForTimeout(3600);
 // Server revocation cancels the frozen confirmation; no silent reprepare/retry.
 await ab.getByRole('button',{name:'Resync…'}).click();await modal.waitFor();boardRecovery.confirmation=null;await modal.waitFor({state:'detached'});assert.equal(confirmed.length,0);const before=prepared.length;
 await page.reload();await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();await page.getByRole('link',{name:'Connection',exact:true}).click();await panel.waitFor();await ab.getByRole('button',{name:'Recover to Idle…'}).waitFor();assert.equal(prepared.length,before,'reconnect must not repeat preparation/action');
 // Explicit confirmation returns a pending result, never a fictitious safe position.
 await ab.getByRole('button',{name:'Recover to Idle…'}).click();await modal.waitFor();await modal.getByRole('button',{name:'Confirm recovery action'}).click();await page.getByText(/Request accepted; awaiting fresh device confirmation/).waitFor();assert.equal(confirmed.length,1);assert.doesNotMatch(await panel.innerText(),/Confirmed by board readbacks/);
 boardRecovery.operation=null;
 // All seven supported/fresh identities are required before Reset ALL is offered.
 const template=JSON.parse(JSON.stringify(boardRecovery.boards.find(b=>b.id==='AB')));for(const b of boardRecovery.boards){Object.assign(b,JSON.parse(JSON.stringify(template)),{id:b.id,label:b.label});}
 await panel.getByRole('button',{name:'Recovery tools',exact:true}).click();await tools.waitFor();await tools.getByRole('tab',{name:'Reset',exact:true}).click();
 await resetAll.waitFor();await page.waitForFunction(()=>!Array.from(document.querySelectorAll('#gs26-recovery-tools button')).find(b=>b.textContent==='Reset all boards to Idle…')?.disabled);
 await resetAll.click();await modal.waitFor();assert.match(await modal.innerText(),/OPEN/);for(const width of[320,390,844,1280]){await page.setViewportSize({width,height:1000});assert(await modal.evaluate(e=>e.getBoundingClientRect().left>=0&&e.getBoundingClientRect().right<=innerWidth),'DOM modal fits '+width);}await modal.getByRole('button',{name:'Confirm recovery action'}).click();await page.getByText(/Request accepted; awaiting fresh device confirmation/).waitFor();assert.equal(confirmed.length,2);assert.equal(boardRecovery.operation.targets.length,7);boardRecovery.operation=null;
 // Even when the recovery status advertises runtime switching, Recovery tools
 // offers no mode write: mode changes live in Settings › Ground Station.
 boardRecovery.mode_capability.runtime_switch_supported=true;boardRecovery.mode_capability.supported_modes=['normal','testing','hitl','test_fire'];
 await page.waitForTimeout(1200);assert.equal(await tools.getByRole('combobox').count(),0);assert.equal(await tools.getByRole('button',{name:'Review mode change'}).count(),0);
 await tools.getByRole('button',{name:'Close tools',exact:true}).click();
 // Backend/principal/reset transitions each cancel rather than retarget a ticket.
 for(const field of ['backend_instance','principal','reset_epoch']){
  await ab.getByRole('button',{name:'Resync…'}).click();await modal.waitFor();if(field==='principal')boardRecovery.principal.context='d'.repeat(32);else boardRecovery[field]=field==='reset_epoch'?'0000000000000002':'e'.repeat(32);await modal.waitFor({state:'detached'});assert.equal(confirmed.length,2);
 }
 // A response held in transport beyond the server-issuedreadback lease must not
 // reappear as fresh merely because it has just reached the client.
 delayStatusMs=5500;await ab.getByRole('button',{name:'Resync…'}).waitFor();await page.waitForTimeout(7500);{await ab.getByRole('button',{name:'More info',exact:true}).click();const delayed=page.getByRole('dialog',{name:'Board details'});await delayed.waitFor();assert.doesNotMatch(await delayed.locator('.gs26-board-proof').innerText(),/\\(fresh\\)/,'transport delay must be included in actual proof age');await delayed.getByRole('button',{name:'Close details',exact:true}).click();await delayed.waitFor({state:'detached'});}if(await ab.getByRole('button',{name:'Recover to Idle…'}).isDisabled())console.log('Delayed prepare diagnostic',JSON.stringify({title:await ab.getByRole('button',{name:'Recover to Idle…'}).getAttribute('title'),sockets:sockets.size,errors}));assert(await ab.getByRole('button',{name:'Recover to Idle…'}).isEnabled(),'explicit prepare capability may refresh transport-stale proof');delayStatusMs=0;
 for(const width of[320,390,844,1280]){await page.setViewportSize({width,height:1000});assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'populated board cards fit '+width);}
 // An older backend removes capability; the UI never guesses a recovery write.
 boardRecovery={};await panel.getByRole('button',{name:'Recovery tools',exact:true}).click();await tools.getByText('Recovery status unavailable. No control action is enabled.',{exact:true}).waitFor();await tools.getByRole('button',{name:'Close tools',exact:true}).click();assert.equal(confirmed.length,2);
 for(const width of[320,390,844,1280]){await page.setViewportSize({width,height:1000});assert(await panel.evaluate(e=>e.getBoundingClientRect().width<=innerWidth),'panel width '+width);assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'page overflow '+width);}
 assert(prepared.every(row=>row.action!=='change_mode'),'Connectivity never uses the legacy mode write');assert.deepEqual(dialogs,[],'all confirmation stays in DOM');assert.deepEqual(commands,[],'no direct telemetry command escape');assert.deepEqual(errors,[]);await context.close();
 console.log('PASS realWasm Connectivity: actual/unknown states, dedicated endpoint capability, explicit prepare capability with stale proof and old-server failclosed, GET-only poll, query explicit, DOM challenge/cancel/consume, immutable serveridentity/stale-readback separation, server/backend/principal/epoch invalidation, pending/readback honesty, no autoretry, all7 reset scope, no duplicated mode controls, mobile widths');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
if(process.env.GS_RECOVERY_FIXTURE_DEBUG)fs.writeFileSync(process.env.GS_RECOVERY_FIXTURE_DEBUG,fixture);
try{if(!process.env.GS_RECOVERY_PREPARE_ONLY)await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

// ABORT in the real web bundle: every press reaches the station's socket once,
// or the button says why not. Desktop and phone width, mouse, touch, keyboard.
// GS_ABORT_REPORT=1 prints every case instead of stopping at the first failure.
// GS_ABORT_POLICY_MS=100 repeats the action policy at that interval; without it the
// policy comes on connect and on change. A station does both.
// The cases marked "any build" are no ABORT faults: they pass on older builds too
// and show that a failure beside them is not the test's own.
import fs from 'node:fs';
const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'').replace("  if(pathname==='/test-camera')",`  if(session.station_role==='rrls'&&pathname==='/api/rrls/control'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(rrls.control));return;}
  if(session.station_role==='rrls'&&pathname==='/api/command'){let raw='';for await(const part of req)raw+=part;rrls.posts.push(JSON.parse(raw));rrls.control={...rrls.control,...rrls.reply};res.statusCode=202;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(rrls.control));return;}
  if(pathname==='/test-camera')`);
const AsyncFunction=(async()=>{}).constructor;
const {default:assert}=await import('node:assert/strict');
const http=(await import('node:http')).default,path=(await import('node:path')).default;
const rrls={control:null,reply:null,posts:[]};
const test=async({server,origin,browser,session,dashboardLayout,setPolicy})=>{
 const repeat=Number(process.env.GS_ABORT_POLICY_MS||0),shots=process.env.GS_UI_ARTIFACTS,report=Boolean(process.env.GS_ABORT_REPORT),failed=[];
 if(shots)fs.mkdirSync(shots,{recursive:true});
 const style={group:'Safety',border:'#53657c',bg:'#142033',fg:'#ffffff'};
 // RecoverStation is on the page only while the station offers it: the list shifts.
 dashboardLayout.actions_tab.actions=['RecoverStation','CancelFill','Abort'].map(cmd=>({label:cmd,cmd,...style}));
 const controls=['Abort','CancelFill'].map(cmd=>({cmd,enabled:true,blink:'none',actuated:false}));
 const policy={key_enabled:true,software_buttons_enabled:true,controls};setPolicy(policy);
 try {
  for(const phone of [false,true]) {
   const name=phone?'phone':'desktop',check=async(label,run)=>{
    try{await run();console.log(`ok   ${name}: ${label}`);}
    catch(error){console.log(`FAIL ${name}: ${label}: ${error.message.split('\n')[0]}`);if(!report)throw error;failed.push(label);}
   };
   const context=await browser.newContext(phone?{viewport:{width:390,height:844},hasTouch:true,isMobile:true}:{viewport:{width:1280,height:900}});
   await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};},{session,origin});
   let sent=[],up=true,posts=0;const sockets=new Set();
   // ABORT without the socket: one POST /api/command per press (Rylan, 2026-12-30).
   await context.route(url=>new URL(url).pathname==='/api/command'&&session.station_role!=='rrls',route=>{posts++;return route.fulfill({status:202,contentType:'text/plain',body:'manual Abort intent retained; board readback required'});});
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
    if(!up){socket.close();return;}
    sockets.add(socket);socket.onMessage(message=>sent.push(JSON.parse(String(message)).cmd));
    socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
    const timer=setInterval(()=>socket.send(repeat?JSON.stringify({ty:'ActionPolicy',data:policy}):'{"ty":"TestBeat"}'),repeat||1000);
    socket.onClose(()=>{clearInterval(timer);sockets.delete(socket);});
   });
   const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
   await page.goto(origin+'/dashboard');
   const header=page.locator(phone?'.gs26-header-abort-mobile':'.gs26-header-abort-menu');
   await header.waitFor();
   const linked=async()=>{for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);assert(sockets.size,'connected');await page.waitForTimeout(400);};
   await linked();
   const cdp=await context.newCDPSession(page);
   const at=async button=>{const b=await button.boundingBox();return {x:b.x+Math.min(b.width/2,60),y:b.y+b.height/2};};
   const finger=(type,point)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints:point?[{...point,id:1}]:[]});
   const press=async point=>{if(phone)await finger('touchStart',point);else{await page.mouse.move(point.x,point.y);await page.mouse.down();}};
   const release=()=>phone?finger('touchEnd'):page.mouse.up();
   const total=async expected=>{await page.waitForTimeout(800);const got=sent;sent=[];assert.deepEqual(got,Array(expected).fill('Abort'),`${got.length} sent instead of ${expected}`);};
   const setAbort=async values=>{Object.assign(controls[0],values);for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));await page.waitForTimeout(300);};
   const open=async()=>{await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();};
   await open();
   const tile=page.locator('button[data-dispatch-command="Abort"]');await tile.waitFor();
   for(const [where,button] of [['header',header],['Actions',tile]]) {
    const point=await at(button);
    const tap=async()=>{sent=[];const now=await at(button);await press(now);await page.waitForTimeout(60);await release();await total(1);};
    await check(`${where}: one tap is sent once (any build)`,tap);
    for(const held of [600,700,2000,10000]) await check(`${where}: held ${held} ms`,async()=>{
     sent=[];await press(point);await page.waitForTimeout(held);const early=sent.length;await release();await page.waitForTimeout(800);
     assert.deepEqual([early,sent.length],[1,1],`${early} sent before the release and ${sent.length} in all, expected 1 and 1`);
    });
    for(const gap of [100,300]) await check(`${where}: second tap after ${gap} ms`,async()=>{
     sent=[];await press(point);await page.waitForTimeout(40);await release();await page.waitForTimeout(gap-40);await press(point);await page.waitForTimeout(40);await release();await total(2);
    });
    await check(`${where}: 12 px of drift is still a press`,async()=>{
     sent=[];await press(point);
     if(phone)await finger('touchMove',{x:point.x+12,y:point.y});else await page.mouse.move(point.x+12,point.y);
     await release();await total(1);
    });
    await check(`${where}: slid off after 0.5 s is sent once`,async()=>{
     sent=[];await press(point);await page.waitForTimeout(650);const away={x:point.x,y:point.y+250};
     if(phone)await finger('touchMove',away);else await page.mouse.move(away.x,away.y);
     await release();await total(1);
    });
    await check(`${where}: slid off before 0.5 s is not sent, and says so`,async()=>{
     sent=[];await press(point);await page.waitForTimeout(80);const away={x:point.x,y:point.y+250};
     for(const step of [.2,.6,1]){const to={x:point.x,y:point.y+250*step};if(phone)await finger('touchMove',to);else await page.mouse.move(to.x,to.y);}
     const text=await button.evaluate(b=>getComputedStyle(b,'::after').content);await release();await page.evaluate(()=>scrollTo(0,0));await total(0);
     assert.match(text,/ABORT not sent/,`the button says: ${text}`);
    });
    if(phone)await check(`${where}: cancelled by the browser without movement`,async()=>{sent=[];await press(point);await page.waitForTimeout(120);await finger('touchCancel');await total(1);});
    await check(`${where}: no long-press menu`,async()=>{
     const [menu,select]=await button.evaluate(b=>[b.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true})),getComputedStyle(b).userSelect]);
     assert(!menu&&select==='none',`menu ${menu?'opens':'suppressed'}, text selection ${select}; expected suppressed, none`);
    });
    for(const key of ['Enter','Space']) await check(`${where}: ${key}, tapped twice and held`,async()=>{
     sent=[];await button.focus();await page.keyboard.press(key);await page.waitForTimeout(100);await page.keyboard.press(key);await total(2);
     await button.focus();await page.keyboard.down(key);for(let i=0;i<8;i++){await page.waitForTimeout(100);await page.keyboard.down(key);}
     await page.keyboard.up(key);await total(1);
    });
    await check(`${where}: a screen reader's click`,async()=>{sent=[];await button.evaluate(b=>b.click());await total(1);});
    await check(`${where}: reconnect during the press`,async()=>{
     sent=[];posts=0;await press(point);await page.waitForTimeout(100);
     up=false;for(const socket of [...sockets])await socket.close();sockets.clear();
     await page.waitForTimeout(700);const text=await button.innerText();
     const edges=await page.evaluate(()=>[...document.querySelectorAll('[data-abort-press],.gs26-header-menu-toggle')].filter(b=>b.getClientRects().length).map(b=>b.getBoundingClientRect().right-innerWidth));
     if(shots)await page.screenshot({path:path.join(shots,`abort-not-sent-${name}-${where}.png`)});
     up=true;await linked();await release();assert.match(text,/ABORT sent over HTTP/i,`with no link the button says: ${text}`);await total(0);assert.equal(posts,1,'one POST for the press');
     assert(edges.every(over=>over<=0),`ABORT and Tools stay on the screen: ${edges}`);
     const still=await button.innerText();assert.match(still,/ABORT sent over HTTP/i,`after the release the button says: ${still}`);
     await tap();const after=await button.innerText();assert.doesNotMatch(after,/over HTTP/i,`after the next press the button says: ${after}`);assert.equal(posts,1,'the socket press sent no POST');
    });
    // The station's policy never holds a manual ABORT back (Rylan, 2026-12-29).
    await check(`${where}: switched off by the station: still pressable, and sent`,async()=>{
     await setAbort({enabled:false,disabled_reason:'Not in this mode'});
     const style=await button.evaluate((b,where)=>{const s=getComputedStyle(b);return [where==='header'?s.opacity:'1',s.pointerEvents,b.disabled,b.ariaDisabled==='true'];},where);
     assert.deepEqual(style,['1','auto',false,false],`switched off by the station, the button is: ${style}`);
     sent=[];const now=await at(button);await press(now);await release();await page.waitForTimeout(300);
     const text=await button.innerText();await total(1);await setAbort({enabled:true,disabled_reason:null});
     assert.doesNotMatch(text,/not sent/i,`the button says: ${text}`);
    });
    await check(`${where}: switched off and on again by the station: one tap is sent once`,tap);
    await check(`${where}: sent while all software controls are off`,async()=>{
     const all=async on=>{policy.software_buttons_enabled=on;await setAbort({});};
     await all(false);
     try{sent=[];await press(await at(button));await page.waitForTimeout(60);await release();await total(1);}finally{await all(true);}
    });
   }
   // A card that comes or goes during the press moves the others: the press stays ABORT.
   const shift=async on=>{
    if(on)policy.station_recovery={available:true};else delete policy.station_recovery;
    for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
    await page.locator('button[data-dispatch-command="RecoverStation"]').waitFor({state:on?'visible':'detached',timeout:5000});
   };
   const shifts=async(where,button)=>{
    for(const on of [true,false]) for(const when of [150,650]) await check(`${where}: a card ${on?'appears':'goes'} ${when} ms into the press`,async()=>{
     await shift(!on);await page.waitForTimeout(800);sent=[];
     await press(await at(button));await page.waitForTimeout(when);await shift(on);await release();
     await page.waitForTimeout(800);const got=sent;sent=[];
     assert.deepEqual(got,['Abort'],`sent [${got}] instead of [Abort]`);
    });
    for(const key of ['Enter','Space']) await check(`${where}: a card appears while ${key} is down, then ${key} again`,async()=>{
     await shift(false);await page.waitForTimeout(800);sent=[];
     await button.focus();await page.keyboard.down(key);await page.waitForTimeout(100);await shift(true);
     await page.keyboard.down(key);await page.keyboard.up(key);await page.waitForTimeout(300);await page.keyboard.press(key);
     await page.waitForTimeout(800);const got=sent;sent=[];
     assert.deepEqual(got,['Abort','Abort'],`sent [${got}] instead of [Abort,Abort]`);
    });
    await shift(false);
   };
   await shifts('header',header);await shifts('Actions',tile);
   // A tap clicks what is under the finger on release: pressed on another card, it is never an ABORT.
   if(phone)await check('a tap on another card that ABORT slides under',async()=>{
    const column=await page.addStyleTag({content:'.gs26-action-pack{display:flex!important;flex-direction:column!important;gap:0!important}.gs26-action-pack>*{flex:none!important;height:90px!important;overflow:hidden!important}.gs26-action-pack>* button{height:90px!important;min-height:0!important}*{overflow-anchor:none!important}'});
    await shift(true);await page.waitForTimeout(800);sent=[];const point=await at(page.locator('button[data-dispatch-command="CancelFill"]'));
    await press(point);await page.waitForTimeout(80);await shift(false);
    assert(await page.evaluate(({x,y})=>Boolean(document.elementFromPoint(x,y).closest('[data-abort-press]')),point),'ABORT is under the finger');
    await release();await page.waitForTimeout(800);assert.deepEqual(sent,[],`sent [${sent}]`);
    assert.match(await tile.getAttribute('data-abort-note')||'',/not sent: another button was pressed/);
    await press(await at(tile));await page.waitForTimeout(60);await release();await total(1); // The next press on it counts.
    assert.equal(await tile.getAttribute('data-abort-note'),null);await column.evaluate(node=>node.remove());
   });
   if(phone)await check('a tap that the Recover station button slides under opens nothing',async()=>{
    await shift(false);await page.waitForTimeout(800);sent=[];const point=await at(page.locator('button[data-dispatch-command="CancelFill"]'));
    await press(point);await page.waitForTimeout(80);await shift(true);
    const under=await page.evaluate(({x,y})=>document.elementFromPoint(x,y).closest('button')?.dataset.dispatchCommand,point);assert.equal(under,'RecoverStation');
    await release();await page.waitForTimeout(800);assert.deepEqual(sent,[]);assert.equal(await page.locator('[role=alertdialog]:visible').count(),0,'no dialog');await shift(false);
   });
   // A press on another button that ended without a click, or still rests there, takes nothing from ABORT.
   const card=page.locator('button[data-dispatch-command="CancelFill"]');
   for(const before of ['nothing','a tap on another card'])await check(`a click without a press after ${before} (screen reader)`,async()=>{
    await page.waitForTimeout(800);if(before!=='nothing'){await press(await at(card));await page.waitForTimeout(40);await release();}
    await page.waitForTimeout(60);sent=[];await tile.evaluate(node=>node.click());await page.waitForTimeout(800);assert.deepEqual(sent.filter(cmd=>cmd==='Abort'),['Abort'],`sent [${sent}]`);sent=[];
   });
   const ends={cancel:()=>finger('touchCancel'),scroll:async()=>{const from=await at(card);for(let i=1;i<=6;i++){await finger('touchMove',{x:from.x,y:from.y-12*i});await page.waitForTimeout(16);}await finger('touchEnd');},
    'release outside the window':async()=>{await page.mouse.move(-50,-50);await page.mouse.up();},'lost release':async()=>{},'hidden page':()=>page.evaluate(()=>{Object.defineProperty(document,'hidden',{configurable:true,get:()=>true});document.dispatchEvent(new Event('visibilitychange'));window.dispatchEvent(new Event('blur'));delete document.hidden;document.dispatchEvent(new Event('visibilitychange'));})};
   for(const how of phone?['cancel','scroll','hidden page']:['release outside the window','lost release','hidden page'])await check(`another press ended by: ${how}; then a press on ABORT`,async()=>{
    await page.waitForTimeout(800);await press(await at(card));await page.waitForTimeout(40);await ends[how]();
    if(phone&&how==='hidden page')await finger('touchCancel');
    if(!phone&&how!=='release outside the window')await page.mouse.up(); // The test's mouse has one button: free it.
    await page.waitForTimeout(40);sent=[];const point=await at(tile);await press(point);await page.waitForTimeout(60);await release();
    await page.waitForTimeout(800);assert.deepEqual(sent.filter(cmd=>cmd==='Abort'),['Abort'],`sent [${sent}]`);sent=[];
   });
   if(phone)await check('one finger rests on another card, another presses ABORT',async()=>{
    await page.waitForTimeout(800);sent=[];const rest={...await at(card),id:1},point={...await at(tile),id:2},touch=(type,touchPoints)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints});
    await touch('touchStart',[rest]);await page.waitForTimeout(100);await touch('touchStart',[rest,point]);await page.waitForTimeout(80);await touch('touchEnd',[rest]);await page.waitForTimeout(100);await touch('touchEnd',[]);
    await page.waitForTimeout(800);assert.deepEqual(sent,['Abort'],`sent [${sent}]`);sent=[];
   });
   // Split view, a wide screen only: Actions is the second pane.
   if(!phone)await check('split view: one tap is sent once (any build)',async()=>{
    // The key names the station as the app stores it: its address, or nothing for this origin.
    await page.evaluate(([origin,user])=>{for(const base of [origin,''])localStorage.setItem(`gs26_wide_workspace_v1:${JSON.stringify([base,user])}`,JSON.stringify({enabled:true,primary:'data',secondary:'actions'}));},[origin,session.username]);
    await page.reload();await header.waitFor();await linked();await tile.waitFor({timeout:10000});
    assert.equal(await page.locator('.gs26-workspace-pane').count(),2,'two panes');
    sent=[];await press(await at(tile));await page.waitForTimeout(60);await release();await total(1);
   });
   if(!phone){
    await shifts('split view',tile);
    await page.evaluate(()=>{for(const key of Object.keys(localStorage))if(key.startsWith('gs26_wide_workspace'))localStorage.removeItem(key);});
    await page.reload();await header.waitFor();await linked();await open();await tile.waitFor();
   }
   // Every other button keeps its rules: a long hold and a quick repeat send nothing.
   const other=page.locator('button[data-dispatch-command="CancelFill"]');
   await check('another button keeps its limits (any build)',async()=>{
    const point=await at(other);sent=[];
    await press(point);await page.waitForTimeout(900);await release();await page.waitForTimeout(800);const held=[...sent];sent=[];
    for(let i=0;i<2;i++){await press(point);await page.waitForTimeout(40);await release();await page.waitForTimeout(60);}
    await page.waitForTimeout(800);
    console.log(`     sent after 0.9 s: [${held}], after two quick taps: [${sent}]`);
    // Every policy message ends the repeat limit (clear_command_feedback_latches), so with a fast policy both taps count.
    const taps=repeat?[1,2]:[1];
    assert(!held.length&&taps.includes(sent.length)&&sent.every(cmd=>cmd==='CancelFill'),`sent after 0.9 s: [${held}], after two quick taps: [${sent}]; expected [] and ${taps.join(' or ')} CancelFill`);
   });
   if(shots)await page.screenshot({path:path.join(shots,`abort-${name}.png`)});
   assert.deepEqual(errors,[]);await context.close();
  }
  // An RRLS without the main station: ABORT goes to it once, and the button says how far it got.
  session.station_role='rrls';setPolicy({key_enabled:false,software_buttons_enabled:false,controls:[]});
  const request=(phase,error)=>({request_id:'a1',operation:'Abort',phase,primary_accepted:phase==='accepted_by_primary',device_confirmed:false,error});
  for(const phone of [false,true]) for(const [name,reply,later,text] of [
   ['no link',{pending:null,last:request('local_stop_retained','Primary observation and actual board readback are pending.')},null,/cannot reach the Valve Board and Actuator Board itself/],
   ['main station silent',{pending:request('pending_primary',null),last:null},{pending:request('pending_primary','ABORT not confirmed by the main station. Press again.')},/ABORT not confirmed by the main station\. Press again\./],
  ]) {
   rrls.control={supported:true,paired:false,connected:false,available:false,primary_mode:null,supported_commands:[],pending:null,last:null,reason:'No link'};rrls.reply=reply;rrls.posts.length=0;
   const context=await browser.newContext(phone?{viewport:{width:390,height:844},hasTouch:true,isMobile:true}:{viewport:{width:1280,height:900}});
   await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',()=>{});
   const page=await context.newPage();await page.goto(origin+'/dashboard');
   const button=page.locator(phone?'.gs26-header-abort-mobile':'.gs26-header-abort-menu');await button.waitFor();await page.waitForTimeout(1500);
   if(phone)await button.tap();else await button.click();
   await page.waitForTimeout(300);if(later)rrls.control={...rrls.control,...later};
   await page.waitForFunction(([selector,source])=>new RegExp(source).test(document.querySelector(selector).innerText),[phone?'.gs26-header-abort-mobile':'.gs26-header-abort-menu',text.source],{timeout:8000});
   assert.deepEqual(rrls.posts,['Abort']);
   const box=await button.boundingBox();assert(box.x>=0&&box.x+box.width<=(phone?390:1280),'the text stays on the screen');
   if(shots)await page.screenshot({path:path.join(shots,`abort-rrls-${name.replaceAll(' ','-')}-${phone?'phone':'desktop'}.png`)});
   console.log(`ok   RRLS ${phone?'phone':'desktop'}: ${name}`);await context.close();
  }
  if(failed.length){console.log(`${failed.length} cases failed`);process.exitCode=1;}else console.log('PASS ABORT: every press is sent once or says why not');
 } finally {await browser.close();server.closeAllConnections?.();await new Promise(resolve=>server.close(resolve));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','rrls','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,rrls,test);

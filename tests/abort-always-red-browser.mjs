// ABORT is never greyed out or disabled (Rylan, 2026-12-29): in the header and on its
// Actions card it stays red with its ring and bloom and takes every press, in every state:
// the station's controls[Abort].enabled=false (pushed on the socket, and fetched by the
// resync after a press), no connection, a board reporting Abort, all software controls
// off, and an RRLS. The station's policy never holds a manual ABORT back: the press is
// sent. Without a live socket a line beside the label says the press goes over HTTP,
// and a press sends exactly one POST /api/command (Rylan, 2026-12-30); the button
// still looks and acts the same. An account that
// may not send ABORT does not see it, also not as a card on the Actions tab.
import fs from 'node:fs';
const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'').replace("  if(pathname==='/test-camera')",`  if(session.station_role==='rrls'&&pathname==='/api/rrls/control'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(rrls.control));return;}
  if(session.station_role!=='rrls'&&pathname==='/api/command'){let raw='';for await(const part of req)raw+=part;rrls.direct.push({body:JSON.parse(raw),auth:req.headers.authorization});res.statusCode=202;res.setHeader('Content-Type','text/plain');res.end('manual Abort intent retained; board readback required');return;}
  if(session.station_role==='rrls'&&pathname==='/api/command'){let raw='';for await(const part of req)raw+=part;rrls.posts.push(JSON.parse(raw));rrls.control={...rrls.control,...rrls.reply};res.statusCode=202;res.setHeader('Content-Type','application/json');res.end(JSON.stringify(rrls.control));return;}
  if(pathname==='/test-camera')`);
if(body.indexOf('/api/rrls/control')<0)throw new Error('server hook not found in valve-toggle-browser.mjs');
const AsyncFunction=(async()=>{}).constructor;
const {default:assert}=await import('node:assert/strict');
const http=(await import('node:http')).default,path=(await import('node:path')).default;
const rrls={control:null,reply:null,posts:[],direct:[]};
const test=async({server,origin,browser,session,dashboardLayout,setPolicy})=>{
 const shots=process.env.GS_UI_ARTIFACTS;if(shots)fs.mkdirSync(shots,{recursive:true});
 dashboardLayout.actions_tab.actions=['CancelFill','Abort'].map(cmd=>({label:cmd,cmd,group:'Safety',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
 const allowed=structuredClone(session);
 const people={operator:{},limited:{roles:[],permissions:{view_data:true,send_commands:true},allowed_commands:['CancelFill']},viewer:{roles:[],permissions:{view_data:true,send_commands:false}},guest:{authenticated:false,anonymous:true,username:null,roles:[],permissions:{view_data:true,send_commands:false}}};
 const init=({session,origin,guest})=>{localStorage.setItem('navigation-style','tabs');if(!guest)localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(i,b)=>{try{return new URL(i,b);}catch{return null;}};};
 // Red with its solid red outline, not disabled, pointer cursor, on the screen; the line (if any) whole.
 const lookOf=b=>{const s=getComputedStyle(b),[r,g,bl]=s.backgroundColor.match(/\d+/g).map(Number),box=b.getBoundingClientRect(),why=b.querySelector('.gs26-abort-why');
  return {cls:b.className,shadow:s.boxShadow,red:r>2*g&&r>2*bl,ring:(([br,bg,bb])=>br>bg+40&&br>bb+40&&s.borderTopStyle==='solid')(s.borderTopColor.match(/\d+/g).map(Number)),off:b.ariaDisabled==='true'||b.disabled,cursor:s.cursor,opacity:s.opacity,dashed:s.borderTopStyle==='dashed',text:b.innerText.replace(/\s+/g,' '),why:why?.textContent||'',cut:Boolean(why&&why.scrollHeight>why.clientHeight+1),inside:box.left>=0&&box.right<=innerWidth&&box.height>=36};};
 const isRed=(now,where)=>assert(now.red&&now.ring&&!now.off&&now.cursor==='pointer'&&now.opacity==='1'&&!now.dashed&&now.inside&&!now.cut,`${where}: ABORT red, ringed and pressable: ${JSON.stringify(now)}`);
 try {
  for(const [size,width,height] of [['desktop',1280,900],['phone',390,844],['sideways',844,390]]) for(const [who,values] of Object.entries(people)) {
   for(const key of Object.keys(session))delete session[key];Object.assign(session,structuredClone(allowed),values);
   const policy={key_enabled:true,software_buttons_enabled:true,controls:['Abort','CancelFill'].map(cmd=>({cmd,enabled:true,blink:'none',actuated:false}))};setPolicy(policy);
   const phone=size!=='desktop',context=await browser.newContext({viewport:{width,height},hasTouch:phone,isMobile:phone});
   await context.addInitScript(init,{session,origin,guest:who==='guest'});
   let sent=[],up=true,version=0;const sockets=new Set();
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
    if(!up){socket.close();return;}
    sockets.add(socket);socket.onMessage(message=>sent.push(JSON.parse(String(message)).cmd));socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
    const timer=setInterval(()=>socket.send('{"ty":"TestBeat"}'),1000);socket.onClose(()=>{clearInterval(timer);sockets.delete(socket);});
   });
   const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
   const button=page.locator('.gs26-header-abort-mobile:visible,.gs26-header-abort-menu:visible').first();
   const linked=async()=>{for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);assert(sockets.size,'connected');await page.waitForTimeout(400);};
   const look=()=>button.evaluate(lookOf);
   const press=async()=>{sent=[];if(phone)await button.tap({force:true});else await button.click({force:true});await page.waitForTimeout(500);return sent.filter(cmd=>cmd==='Abort').length;};
   const push=()=>{for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));};
   const reload=async()=>{await page.goto(origin+'/dashboard');await button.waitFor();await linked();}; // The not-sent text of a press stays 15 s.
   // Sent: red before and after, one ABORT on the socket.
   const sends=async label=>{const now=await look();isRed(now,`${size} ${label}`);assert.equal(now.why,'',`${size} ${label}: no line`);assert.equal(await press(),1,`${size} ${label}: sent once`);isRed(await look(),`${size} ${label} after the press`);console.log(`ok   ${size}: ${label}: red, sent once`);};
   // No socket: still red and pressable; the line says so, a press is one POST /api/command.
   const overHttp=async(label,reason)=>{
    const now=await look();if(shots)await page.screenshot({path:path.join(shots,`red-${label.replaceAll(' ','-')}-${size}.png`)});
    isRed(now,`${size} ${label}`);assert.match(now.why,reason,`${size} ${label}: the line says why`);
    for(const n of [1,2]){
     rrls.direct.length=0;assert.equal(await press(),0,`${size} ${label}: nothing on a socket`);
     await page.waitForFunction(()=>[...document.querySelectorAll('[data-abort-press]')].some(b=>/ABORT sent over HTTP/.test(b.innerText)),null,{timeout:15000});
     await page.waitForTimeout(1500);isRed(await look(),`${size} ${label} after press ${n}`);
     assert.deepEqual(rrls.direct,[{body:'Abort',auth:'Bearer ui-token'}],`${size} ${label}: press ${n} is one POST, no repeat`);
    }
    console.log(`ok   ${size}: ${label}: red, line "${now.why}", each press one POST /api/command`);
   };
   const card=async(label,reason)=>{
    await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
    const tile=page.locator('button[data-dispatch-command="Abort"]').first();await tile.waitFor();await page.waitForTimeout(300);
    const now=await tile.evaluate(c=>{const s=getComputedStyle(c),[r,g,b]=s.backgroundColor.match(/\d+/g).map(Number);return {red:r>g+40&&r>b+40,glossy:/linear-gradient.*linear-gradient/.test(s.backgroundImage),ring:/0px 0px 0px 1px/.test(s.boxShadow),bloom:/12px 1px|22px 4px/.test(s.boxShadow),off:c.disabled||c.ariaDisabled==='true',dashed:s.borderTopStyle==='dashed',badge:c.querySelector('.gs26-action-badge')?.innerText||'',why:c.querySelector('.gs26-abort-why')?.textContent||''};});
    assert(now.red&&now.glossy&&now.ring&&now.bloom&&!now.off&&!now.dashed&&!/Disabled/i.test(now.badge),`${size} card ${label}: ${JSON.stringify(now)}`);
    if(reason)assert.match(now.why,reason,`${size} card ${label}: the line says why`);else assert.equal(now.why,'',`${size} card ${label}: no line`);
    console.log(`ok   ${size}: Actions card ${label}: red, glossy, ring and bloom${reason?', line "'+now.why+'"':''}`);
    await reload();
   };
   if(who!=='operator'){
    await page.waitForTimeout(800);
    assert.equal(await page.locator('[data-abort-press]:visible').count(),0,`${size} ${who}: no ABORT without the permission`);
    if(who==='limited'){
     // Command access without ABORT: the Actions tab is there, its Abort card is not (never drawn disabled).
     await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
     await page.locator('button[data-dispatch-command="CancelFill"]').first().waitFor();await page.waitForTimeout(300);
     assert.equal(await page.locator('[data-dispatch-command="Abort"],[data-abort-press]').count(),0,`${size} limited: no Abort card`);
    }
    console.log(`ok   ${size}: ${who}: ABORT hidden`);
   }
   else{
    await button.waitFor();await linked();
    await sends('operator');
    policy.software_buttons_enabled=false;push();await page.waitForTimeout(300);await sends('all software controls off');
    if(size==='desktop')await card('all software controls off',null);
    policy.software_buttons_enabled=true;push();
    // A board reports Abort (the station's board-abort status, flight state Aborted).
    const board=active=>{for(const s of sockets)s.send(JSON.stringify({ty:'BoardAbort',data:{version:++version,active_errors:active?[{source:'board_abort:DAQ',board:'DAQ',board_label:'DAQ Board',timestamp_ms:Date.now(),message:'DAQ reports Abort'}]:[],required_boards:[],missing_required_state:[],retraction:null}}));};
    board(true);await page.waitForTimeout(400);await sends('board abort reported');
    if(size==='desktop')await card('board abort reported',null);
    board(true);
    // The station marks its Abort control disabled, on the socket: red, no line, sent.
    Object.assign(policy.controls[0],{enabled:false,disabled_reason:'Not in this mode'});push();await page.waitForTimeout(300);
    if(size==='desktop')await card('station marks Abort disabled',null);
    push();await page.waitForTimeout(300);await sends('station marks Abort disabled');
    Object.assign(policy.controls[0],{disabled_reason:null});push();await page.waitForTimeout(300);await sends('station marks Abort disabled without a reason');
    // Only by the resync after a press (GET /api/action_policy), never pushed: still red, sent.
    Object.assign(policy.controls[0],{enabled:true,disabled_reason:null});push();await page.waitForTimeout(300);board(false);await sends('enabled again');
    Object.assign(policy.controls[0],{enabled:false,disabled_reason:'Resync says off'});await sends('press that fetches a disabled policy');
    await page.waitForTimeout(1500);await sends('after the resync of a disabled Abort');
    Object.assign(policy.controls[0],{enabled:true,disabled_reason:null});push();await page.waitForTimeout(300);
    up=false;for(const socket of [...sockets])await socket.close();sockets.clear();await page.waitForFunction(()=>[...document.querySelectorAll('.gs26-abort-why')].some(e=>/No live link/.test(e.textContent)),null,{timeout:15000});
    await overHttp('no connection',/No live link/);
    up=true;await reload();await page.waitForFunction(()=>!document.querySelector('.gs26-abort-why'),null,{timeout:15000});await sends('connected again');
   }
   assert.deepEqual(errors,[]);await context.close();
  }
  // An RRLS without the main station, serving a policy that disables everything and no
  // connection of its own: ABORT is red, has no line, and a press goes to the RRLS.
  for(const key of Object.keys(session))delete session[key];Object.assign(session,structuredClone(allowed),{station_role:'rrls'});
  setPolicy({key_enabled:false,software_buttons_enabled:false,controls:[{cmd:'Abort',enabled:false,blink:'none',actuated:null,disabled_reason:'No link'}]});
  for(const [size,width,height] of [['desktop',1280,900],['phone',390,844]]){
   const phone=size==='phone';
   rrls.control={supported:true,paired:false,connected:false,available:false,primary_mode:null,supported_commands:[],pending:null,last:null,reason:'No link'};rrls.reply={pending:{request_id:'a1',operation:'Abort',phase:'pending_primary',primary_accepted:false,device_confirmed:false,error:null},last:null};rrls.posts.length=0;
   const context=await browser.newContext({viewport:{width,height},hasTouch:phone,isMobile:phone});
   await context.addInitScript(init,{session,origin,guest:false});
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',()=>{});
   const page=await context.newPage();await page.goto(origin+'/dashboard');
   const button=page.locator(phone?'.gs26-header-abort-mobile':'.gs26-header-abort-menu');await button.waitFor();await page.waitForTimeout(1500);
   const now=await button.evaluate(lookOf);isRed(now,`RRLS ${size}`);assert.equal(now.why,'',`RRLS ${size}: no line`);
   if(phone)await button.tap();else await button.click();
   for(let i=0;i<40&&!rrls.posts.length;i++)await page.waitForTimeout(100);
   assert.deepEqual(rrls.posts,['Abort'],`RRLS ${size}: the press went to the RRLS`);
   isRed(await button.evaluate(lookOf),`RRLS ${size} after the press`);
   if(shots)await page.screenshot({path:path.join(shots,`red-rrls-${size}.png`)});
   console.log(`ok   RRLS ${size}: red, no line, press forwarded`);await context.close();
  }
  console.log('PASS ABORT stays red and pressable in every state');
 } finally {await browser.close();server.closeAllConnections?.();await new Promise(resolve=>server.close(resolve));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','rrls','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,rrls,test);

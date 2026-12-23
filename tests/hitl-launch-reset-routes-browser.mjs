// Actual compiled Wasm against a synthetic station; no physical outputs.
// HITL valve warning (to-do 413) on both send routes (to-do 707): the alert after a
// listed valve press shows when the command went straight to the station over the
// WebSocket and when an RRLS sent it through the primary (`POST /api/command`, HTTP 202).
// Alert only: on the RRLS route the request bytes, headers and timing are the same with
// and without the warning, one request per press, and no other kind of request appears.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const original=fs.readFileSync('tests/valve-toggle-browser.mjs','utf8');
const boundary=original.indexOf('try {\n const commands=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
let fixture=original.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:'playwright'));
fixture+=String.raw`try {
 const commands=['Nitrogen','Nitrous','CancelFill'];
 dashboardLayout.actions_tab.actions=commands.map(cmd=>({label:cmd,cmd,group:'Manual GSE valves',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
 const warning={message:'A Launch was sent in HITL and Reset all boards has not been used since.',launch_seen_utc_ms:1765800000000,commands:['Dump','NormallyOpen','Pilot','Nitrogen','NitrogenClose','Nitrous','NitrousClose']};
 const proxyStatus={supported:true,paired:true,connected:true,available:true,primary_mode:'normal',supported_commands:commands,pending:null,last:null,reason:''};
 const run=async route=>{
  const rrls=route==='rrls';
  if(rrls){session.station_role='rrls';session.command_proxy=structuredClone(proxyStatus);}else{delete session.station_role;delete session.command_proxy;}
  actionPolicy={key_enabled:true,software_buttons_enabled:true,controls:commands.map(cmd=>({cmd,enabled:true,blink:'none',actuated:false}))};
  const context=await browser.newContext({viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};},{session,origin});
  // The RRLS endpoints: the proxy status and the primary request (local admission, HTTP 202).
  const posts=[];
  await context.route(url=>url.pathname==='/api/rrls/control',r=>r.fulfill({status:200,contentType:'application/json',body:JSON.stringify(proxyStatus)}));
  await context.route(url=>url.pathname==='/api/command',async r=>{
   const request=r.request();
   posts.push({at:Date.now(),method:request.method(),body:request.postDataBuffer(),headers:await request.allHeaders()});
   const pending={request_id:String(posts.length),operation:JSON.parse(request.postData()),phase:'pending_primary',primary_accepted:false,device_confirmed:false,error:null};
   await r.fulfill({status:202,contentType:'application/json',body:JSON.stringify({...proxyStatus,pending})});
  });
  const frames=[],sockets=new Set();await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(url=>url.pathname==='/ws'&&url.searchParams.get('token')==='ui-token',socket=>{sockets.add(socket);socket.onMessage(message=>{const text=String(message);try{if(JSON.parse(text).cmd)frames.push({at:Date.now(),text});}catch{}});const timer=setInterval(()=>socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy})),100);socket.onClose(()=>{clearInterval(timer);sockets.delete(socket);});});
  const publish=()=>{for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy}));};
  const page=await context.newPage(),errors=[],requests=[];page.on('pageerror',e=>errors.push(e.message));
  page.on('request',request=>{const url=new URL(request.url());if(url.origin===origin)requests.push({at:Date.now(),kind:request.method()+' '+url.pathname});});
  await page.goto(origin+'/dashboard');await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
  const button=cmd=>page.locator('button').filter({has:page.locator('span[title="'+cmd+'"]')}).last();
  const notice=page.getByTestId('hitl-launch-reset-notice'),alert=page.getByTestId('hitl-launch-reset-press');
  const waitFor=async(test,message)=>{for(let i=0;i<300;i++){if(test())return;await page.waitForTimeout(10);}assert.fail(route+': '+message);};
  const sent=()=>rrls?posts:frames;
  // One press: exactly one command out on this route, none on the other, no dialog.
  const press=async cmd=>{
   const before=sent().length,otherBefore=(rrls?frames:posts).length,t0=Date.now();
   await button(cmd).click();
   await waitFor(()=>sent().length===before+1,cmd+' sent');
   const out=sent().at(-1);
   await page.waitForTimeout(1000);
   assert.equal(sent().length,before+1,route+': '+cmd+' sent once');
   assert.equal((rrls?frames:posts).length,otherBefore,route+': '+cmd+' not also sent the other way');
   assert.equal(await page.getByRole('dialog').count(),0,route+': no confirmation dialog');
   return {...out,latency:out.at-t0,t0,kinds:new Set(requests.filter(r=>r.at>=t0).map(r=>r.kind))};
  };
  await button('Nitrous').waitFor();await page.waitForTimeout(1200);
  if(rrls)await page.getByText('Commands are sent through the primary ground station.',{exact:false}).waitFor();
  // Without the warning: sent, nothing shown.
  const quiet=await press('Nitrous');
  assert.equal(await notice.count(),0,route+': no notice without the station field');
  const kindsBefore=new Set(requests.map(r=>r.kind));
  actionPolicy={...actionPolicy,hitl_launch_reset:warning};publish();
  await notice.waitFor();assert.equal(await alert.count(),0,route+': no alert before a press');
  // An unlisted command is sent and raises no alert.
  await press('CancelFill');assert.equal(await alert.count(),0,route+': unlisted command raises no alert');
  // A listed valve: sent exactly as without the warning, then the alert names it.
  const warned=await press('Nitrous');
  await alert.waitFor();assert.match(await alert.innerText(),/^Nitrous was sent/);
  if(rrls){
   assert.equal(warned.method,'POST');
   assert.equal(warned.body.toString(),'"Nitrous"',route+': body is the command name');
   assert.equal(Buffer.compare(quiet.body,warned.body),0,route+': same request bytes with and without the warning');
   for(const name of ['authorization','content-type'])assert.equal(warned.headers[name],quiet.headers[name],route+': same '+name);
   // No other kind of request than the page made before the warning.
   const added=[...warned.kinds].filter(kind=>!kindsBefore.has(kind));
   assert.deepEqual(added,[],route+': no new kind of request after the warned press');
   assert.equal(requests.filter(r=>r.at>=warned.t0&&r.kind==='POST /api/command').length,1,route+': one primary request per press');
  }else{
   const shape=text=>{const frame=JSON.parse(text);return {cmd:frame.cmd,keys:Object.keys(frame).sort()};};
   assert.deepEqual(shape(warned.text),shape(quiet.text),route+': same frame with and without the warning');
  }
  // Sent at once both times (no hold or delay added by the warning).
  assert(quiet.latency<1500&&warned.latency<1500,route+': not delayed ('+quiet.latency+' / '+warned.latency+' ms)');
  console.log(route+': press to send '+quiet.latency+' ms without the warning, '+warned.latency+' ms with it');
  await page.getByRole('button',{name:'Dismiss'}).click();await alert.waitFor({state:'detached'});
  delete actionPolicy.hitl_launch_reset;publish();await notice.waitFor({state:'detached'});
  assert.deepEqual(errors,[]);await context.close();
 };
 await run('direct');
 await run('rrls');
 console.log('PASS actual Wasm HITL valve alert on both routes: direct WebSocket and RRLS primary request; RRLS request bytes, headers, count and timing unchanged by the warning');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

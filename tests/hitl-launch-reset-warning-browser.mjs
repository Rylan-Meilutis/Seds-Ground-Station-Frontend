// Actual compiled Wasm against a synthetic station; no physical outputs.
// HITL valve warning (GroundStation26 to-do 413, action policy `hitl_launch_reset`):
// while the station reports it, a notice names the risk; a valve press is sent exactly
// as before (no confirmation, no delay) and then the notice adds an alert naming it.
// Without the field nothing is shown. ABORT and other commands never raise the alert.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const original=fs.readFileSync('tests/valve-toggle-browser.mjs','utf8');
const boundary=original.indexOf('try {\n const commands=');
if(boundary<0)throw Error('Shared browser fixture boundary changed');
let fixture=original.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:'playwright'));
fixture+=String.raw`try {
 const commands=['Nitrogen','Nitrous','NitrogenClose','NitrousClose','Abort','CancelFill'];
 dashboardLayout.actions_tab.actions=commands.map(cmd=>({label:cmd,cmd,group:'Manual GSE valves',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
 const controls=commands.map(cmd=>({cmd,enabled:true,blink:'none',actuated:cmd.endsWith('Close')?true:false}));
 const warning={message:'A Launch was sent in HITL and Reset all boards has not been used since.',launch_seen_utc_ms:1765800000000,commands:['Dump','NormallyOpen','Pilot','Nitrogen','NitrogenClose','Nitrous','NitrousClose']};
 actionPolicy={key_enabled:true,software_buttons_enabled:true,controls};
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};},{session,origin});
 const requests=[],sockets=new Set();await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws'&&url.searchParams.get('token')==='ui-token',socket=>{sockets.add(socket);socket.onMessage(message=>requests.push(JSON.parse(String(message)).cmd));const timer=setInterval(()=>socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy})),100);socket.onClose(()=>{clearInterval(timer);sockets.delete(socket);});});
 const publish=()=>{for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:actionPolicy}));};
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
 const button=cmd=>page.locator('button').filter({has:page.locator('span[title="'+cmd+'"]')}).last();
 const notice=page.getByTestId('hitl-launch-reset-notice'),alert=page.getByTestId('hitl-launch-reset-press');
 const waitFor=async(test,message)=>{for(let i=0;i<200;i++){if(test())return;await page.waitForTimeout(10);}assert.fail(message);};
 await button('Nitrogen').waitFor();await page.waitForTimeout(1200);
 assert.equal(await notice.count(),0,'no notice without the station field');
 // Without the warning a press shows nothing.
 let count=requests.length;await button('Nitrogen').click();await waitFor(()=>requests.length===count+1,'press sent');assert.equal(requests.at(-1),'Nitrogen');
 await page.waitForTimeout(300);assert.equal(await notice.count(),0);
 actionPolicy={...actionPolicy,hitl_launch_reset:warning};publish();
 await notice.waitFor();assert.match(await notice.innerText(),/Boards may still be in the launch state/);assert.match(await notice.innerText(),/Reset all boards has not been used since/);
 assert.equal(await alert.count(),0,'no alert before a press');
 // CancelFill is not a listed valve: sent, no alert.
 count=requests.length;await button('CancelFill').click();await waitFor(()=>requests.length===count+1,'CancelFill sent');await page.waitForTimeout(300);assert.equal(await alert.count(),0,'unlisted command raises no alert');
 // A listed valve press is sent at once (no dialog), then the alert names it.
 count=requests.length;const t0=Date.now();await button('Nitrous').click();await waitFor(()=>requests.length===count+1,'valve press sent without a confirmation');assert.equal(requests.at(-1),'Nitrous');assert(Date.now()-t0<1500,'not delayed');
 assert.equal(await page.getByRole('dialog').count(),0,'no confirmation dialog');
 await alert.waitFor();assert.match(await alert.innerText(),/^Nitrous was sent/);
 await page.getByRole('button',{name:'Dismiss'}).click();await page.waitForTimeout(200);assert.equal(await alert.count(),0);assert.equal(await notice.count(),1,'notice stays while the station reports it');
 // ABORT is untouched and raises no alert.
 count=requests.length;await button('Abort').click();await waitFor(()=>requests.length>count,'Abort sent');assert.equal(requests.at(-1),'Abort');await page.waitForTimeout(300);assert.equal(await alert.count(),0);
 // Reset all boards completed: the station drops the field and the notice goes.
 delete actionPolicy.hitl_launch_reset;publish();await notice.waitFor({state:'detached'});
 assert.deepEqual(errors,[]);await context.close();
 console.log('PASS actual Wasm HITL valve warning: notice while reported, alert after a valve press, press not held or delayed, ABORT and other commands unaffected');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

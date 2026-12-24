// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings > Ground Station > Station pairing > Pair extra hardware (GroundStation26
// docs/integration/device-pairing.md), from the backend contract fixtures pairing/*:
// the kind comes from the station (one kind: a pressed chip), "Show pairing code" posts
// {kind, label, ttl_hours} and shows the code big with the station's instructions and a
// countdown; the panel polls the code once a second, shows "Paired: <device name>" when
// the device claims it, and lists the device under Paired devices (only tokens pairing
// issued) with expiry marks and Revoke. Cancel posts …/cancel; an expired code offers a
// new one; the manual token issue stays under Advanced. Phone width: no horizontal scroll.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/station/pairing'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({role:'primary',paired:true,source:'ui',error:null,peers:[{id:'rrls',role:'rrls',urls:['http://rrls.local:3000']}],fingerprint:'AB12-CD34-EF56',restart_required:false,can_manage:true,radio_available:true,unpair_available:true,exchange:null,primary_link:null}));return;}
  if(pathname.startsWith('/api/pairing/')||pathname.startsWith('/api/admin/upload-tokens')){
    res.setHeader('Content-Type','application/json');
    let raw='';for await(const part of req)raw+=part;
    pairing.requests.push({method:req.method,path:pathname,body:raw?JSON.parse(raw):null,auth:req.headers.authorization});
    const reply=pairing.reply(req.method,pathname,raw?JSON.parse(raw):null);
    res.statusCode=reply.status||200;res.end(JSON.stringify(reply.body));return;
  }
  if(pathname==='/api/checklists'||`);
fixture+=`
const contract=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const kinds=contract('pairing/device-kinds'),created=contract('pairing/device-code-created'),waiting=contract('pairing/device-code-waiting'),claimed=contract('pairing/device-code-claimed'),cancelledFixture=contract('pairing/device-code-cancelled');
const day=86400000;
const manualToken={...contract('board-sd/upload-tokens')[0],id:'1111111111111111',label:'HTFP UI by hand',created_ms:Date.now()-day,expires_at_ms:Date.now()+30*day};
const pairedOld={...contract('pairing/paired-upload-tokens')[0],id:'2222222222222222',label:'HTFP: pad laptop',paired:{kind:'HTFP',device_name:'pad laptop',device_id:'pad-1'},created_ms:Date.now()-20*day,expires_at_ms:Date.now()+3*day};
const pairedNew={...contract('pairing/paired-upload-tokens')[0],created_ms:Date.now(),expires_at_ms:Date.now()+365*day};
var pairing={requests:[],tokens:[manualToken,pairedOld],next:'waiting',codes:0,
 reply(method,p,body){
  const now=Date.now();
  if(p==='/api/pairing/device-kinds')return {body:kinds};
  if(p==='/api/pairing/device-codes'&&method==='POST'){this.codes++;return {body:{...created,id:'c0de'.repeat(4),label:body.label??null,ttl_hours:body.ttl_hours,expires_at_ms:now+300000,expires_in_ms:300000}};}
  if(p.endsWith('/cancel'))return {body:{...cancelledFixture,id:'c0de'.repeat(4)}};
  if(p.startsWith('/api/pairing/device-codes/')){
   const state=this.next;
   if(state==='claimed'){if(!this.tokens.includes(pairedNew))this.tokens.push(pairedNew);return {body:{...claimed,id:'c0de'.repeat(4),claimed_at_ms:now}};}
   if(state==='expired')return {body:{...waiting,id:'c0de'.repeat(4),state:'expired',expires_in_ms:0}};
   return {body:{...waiting,id:'c0de'.repeat(4),expires_at_ms:now+240000,expires_in_ms:240000}};
  }
  if(p==='/api/admin/upload-tokens'&&method==='GET')return {body:this.tokens};
  const revoke=p.match(/^\\/api\\/admin\\/upload-tokens\\/([0-9a-f]+)\\/revoke$/);
  if(revoke){const before=this.tokens.length;this.tokens=this.tokens.filter(t=>t.id!==revoke[1]);return {body:{revoked:before-this.tokens.length}};}
  return {status:404,body:{status:'error',code:'not_found',message:'fixture'}};
 }};
try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const shot=async(target,name)=>{if(artifacts)await target.screenshot({path:artifacts+'/'+name+'.png'});};
 const context=await browser.newContext({viewport:{width:1280,height:1000}});
 await context.addInitScript(({session,origin})=>{if(sessionStorage.getItem('gs-test-seeded'))return;sessionStorage.setItem('gs-test-seeded','1');localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const commands=[],errors=[];
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(data=>commands.push(data)));
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
 await page.getByRole('link',{name:'Settings',exact:true}).click();
 await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
 const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
 await list.getByRole('button',{name:'Station pairing',exact:true}).click();
 const panel=page.locator('[data-device-pairing]');await panel.waitFor();
 // Beside the RRLS pairing, in the same section.
 assert.equal(await page.locator('[aria-label="Station pairing"]:not([data-station-section])').count(),1,'the RRLS pairing is still there');
 await panel.getByRole('heading',{name:'Pair extra hardware',exact:true}).waitFor();
 // The station's one kind: a pressed chip with its description (no select for one option).
 const chip=panel.getByRole('button',{name:kinds[0].label,exact:true});await chip.waitFor();
 assert.equal(await chip.getAttribute('aria-pressed'),'true');
 assert.equal(await panel.locator('select').count(),0,'one kind: no drop-down');
 assert.match(await panel.locator('[data-device-kind-description]').innerText(),/data only/);
 // Paired devices: only the tokens pairing issued, with expiry marks.
 const devices=panel.getByRole('list',{name:'Paired devices'});await devices.waitFor();
 assert.match(await devices.innerText(),/HTFP: pad laptop/);
 assert.doesNotMatch(await devices.innerText(),/by hand/,'a manual token is not a paired device');
 assert.equal(await devices.locator('[data-token-expiry="soon"] .gs-badge--warn').count(),1);
 await shot(panel,'device-pairing-form');

 // Show a code.
 await panel.getByLabel('Label (optional)').fill('Bench');
 await panel.getByRole('button',{name:'Show pairing code',exact:true}).click();
 const code=panel.locator('[data-pairing-code]');await code.waitFor();
 assert.equal(await code.innerText(),created.code);
 const post=pairing.requests.find(r=>r.method==='POST'&&r.path==='/api/pairing/device-codes');
 assert.deepEqual(post.body,{kind:'HTFP',label:'Bench',ttl_hours:8760});
 assert.equal(post.auth,'Bearer ui-token');
 assert.match(await panel.innerText(),/Enter this code in the HTFP UI: Pair with station\\./);
 assert.match(await panel.locator('[data-pairing-countdown]').innerText(),/Valid for [45]:\\d\\d/);
 assert.match(await panel.innerText(),/Waiting for the HTFP test-fire data board/);
 const fontSize=await code.evaluate(e=>parseFloat(getComputedStyle(e).fontSize));
 assert(fontSize>=30,'the code is big ('+fontSize+')');
 // Polled about once a second while it waits.
 const polls=()=>pairing.requests.filter(r=>r.method==='GET'&&r.path==='/api/pairing/device-codes/'+'c0de'.repeat(4)).length;
 let before=polls();await page.waitForTimeout(3200);
 const n=polls()-before;assert(n>=2&&n<=5,'about 1 Hz polling ('+n+' in 3.2 s)');
 await shot(panel,'device-pairing-code');
 // The device claims it.
 pairing.next='claimed';
 await panel.locator('[data-pairing-state="claimed"]').waitFor({timeout:10000});
 assert.match(await panel.locator('[data-pairing-state="claimed"]').innerText(),/Paired: HTFP test stand/);
 await devices.getByText('HTFP: HTFP test stand').waitFor({timeout:10000});
 await shot(panel,'device-pairing-paired');
 before=polls();await page.waitForTimeout(2200);
 assert.equal(polls()-before,0,'no polling once claimed');
 await panel.getByRole('button',{name:'Done',exact:true}).click();
 await panel.getByRole('button',{name:'Show pairing code',exact:true}).waitFor();

 // Cancel a waiting code.
 pairing.next='waiting';
 await panel.getByRole('button',{name:'Show pairing code',exact:true}).click();
 await code.waitFor();
 await panel.getByRole('button',{name:'Cancel',exact:true}).click();
 await panel.getByText('Pairing code cancelled.').waitFor();
 assert(pairing.requests.some(r=>r.method==='POST'&&r.path==='/api/pairing/device-codes/'+'c0de'.repeat(4)+'/cancel'));
 assert.equal(await code.count(),0);

 // An expired code offers a new one.
 pairing.next='expired';
 await panel.getByRole('button',{name:'Show pairing code',exact:true}).click();
 await panel.locator('[data-pairing-state="expired"]').waitFor({timeout:10000});
 assert.match(await panel.innerText(),/expired before a device entered it/);
 await panel.getByRole('button',{name:'Show a new code',exact:true}).click();
 await panel.getByRole('button',{name:'Show pairing code',exact:true}).waitFor();

 // Revoke a paired device.
 await devices.getByRole('button',{name:'Revoke HTFP: pad laptop',exact:true}).click();
 await panel.getByText('Device access revoked.').waitFor();
 assert(pairing.requests.some(r=>r.method==='POST'&&r.path==='/api/admin/upload-tokens/2222222222222222/revoke'));
 await page.waitForFunction(()=>!document.querySelector('[data-device-pairing] [aria-label="Paired devices"]')?.textContent.includes('pad laptop'),null,{timeout:10000});

 // The manual issue stays, under Advanced.
 const advanced=panel.locator('details.device-pairing-advanced');
 await advanced.locator('summary').click();
 await advanced.locator('[data-upload-token-admin]').waitFor();
 assert.match(await advanced.innerText(),/Issue upload token/);

 // Phone width: no horizontal scroll, the code fits.
 await advanced.locator('summary').click();
 pairing.next='waiting';
 await panel.getByRole('button',{name:'Show pairing code',exact:true}).click();await code.waitFor();
 await page.setViewportSize({width:390,height:844});await page.waitForTimeout(400);
 const overflow=await page.evaluate(()=>document.scrollingElement.scrollWidth-window.innerWidth);
 assert(overflow<=1,'no horizontal page scroll at phone width ('+overflow+')');
 const fits=await code.evaluate(e=>e.scrollWidth<=e.clientWidth+1&&e.getBoundingClientRect().height<1.6*parseFloat(getComputedStyle(e).fontSize));
 assert(fits,'the code fits on one line at phone width '+await code.evaluate(e=>[e.scrollWidth,e.clientWidth,e.getBoundingClientRect().height,getComputedStyle(e).fontSize].join(',')));
 await code.scrollIntoViewIfNeeded();
 await shot(page,'device-pairing-phone');
 assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);await context.close();
 console.log('PASS pair extra hardware: backend kinds, show code (big, countdown, instructions), 1 Hz state polling, Paired: <device>, cancel, expired, paired devices with revoke, manual issue under Advanced, phone width');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

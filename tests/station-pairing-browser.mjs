// Actual Wasm against the isolated navigation fixture; no station or radio.
// Settings > Ground Station > Station pairing: the primary shows a one-time code and the
// RRLS's administrator enters it. No page shows the same code on both stations or asks
// to compare codes. The station replies are the backend's contract fixtures
// (tests/fixtures/backend-contract/station-pairing). Desktop and phone (375 x 667).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname.startsWith('/api/station/pairing')){
    res.setHeader('Content-Type','application/json');
    if(req.method==='POST'){
      assert.equal(req.headers.authorization,'Bearer ui-token');
      let raw='';for await(const part of req)raw+=part;
      const body=JSON.parse(raw||'{}');pairingRequests.push([pathname,body]);
      if(pathname==='/api/station/pairing/start')pairingState=pairingFixture('primary-show-code');
      else if(pathname==='/api/station/pairing/cancel')pairingState=pairingRole==='rrls'?rrlsUnpaired():pairingFixture('primary-unpaired');
      else if(pathname==='/api/station/pairing/join'){
        if(String(body.code).replace(/[-\\s]/g,'').toUpperCase().length!==8){res.statusCode=409;res.end('Enter the 8-character code shown on the primary GroundStation (for example 7K3M-9QXA).');return;}
        pairingState=pairingFixture('rrls-joining');
      } else {res.statusCode=404;res.end('no route');return;}
    }
    res.end(JSON.stringify(pairingState));return;
  }
  if(pathname==='/api/checklists'||`);
fixture=fixture.replace('const server=http.createServer(',`const pairingFixture=name=>JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/station-pairing/'+name+'.json','utf8'));
const rrlsUnpaired=()=>({...pairingFixture('primary-unpaired'),role:'rrls',primary_link:{connected:true,available:false,reason:''}});
let pairingRole='primary',pairingState=pairingFixture('primary-unpaired');const pairingRequests=[];
const server=http.createServer(`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 async function open(width,height){
  const context=await browser.newContext({viewport:{width,height}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  const link=page.locator('a[aria-label="Settings"]').first();
  await link.waitFor({state:'attached',timeout:60000});
  for(const name of ['Expand sidebar','Show navigation sidebar']){if(await link.isVisible())break;const toggle=page.getByRole('button',{name,exact:true});if(await toggle.isVisible())await toggle.click();}
  await link.click();
  await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
  const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
  await list.getByRole('button',{name:'Station pairing',exact:true}).click();
  // The card's own heading is hidden under the category page's title.
  const card=page.locator('section.station-pairing-admin');await card.locator('strong').first().waitFor();
  return {context,page,errors,card};
 }
 async function fits(page,label){
  const overflow=await page.evaluate(()=>document.scrollingElement.scrollWidth-window.innerWidth);
  assert(overflow<=1,label+': no horizontal page scroll ('+overflow+')');
 }
 async function noCompareFlow(card,label){
  assert.equal(await card.getByRole('button',{name:/Codes match|confirm/i}).count(),0,label+': no confirm-the-code button');
  assert.equal(await card.getByText(/compare|same code/i).count(),0,label+': nothing to compare');
  assert.equal(await card.getByLabel('Verification code').count(),0,label+': no shared verification code');
 }
 session.roles=['admin'];session.permissions.send_commands=true;session.allowed_commands=[];
 for(const [width,height,tag] of [[1280,1000,'desktop'],[375,667,'phone-375']]){
  // The primary: Show a pairing code, then cancel.
  pairingRole='primary';pairingState=pairingFixture('primary-unpaired');pairingRequests.length=0;
  {
   const {context,page,errors,card}=await open(width,height);
   await noCompareFlow(card,tag+' primary');
   assert.equal(await card.getByLabel('Code from the primary').count(),0,'the primary does not ask for a code');
   await card.getByRole('button',{name:'Show a pairing code',exact:true}).click();
   const code=card.getByLabel('Pairing code',{exact:true});
   await code.waitFor();
   assert.equal((await code.innerText()).trim(),'7K3M-9QXA');
   await card.getByText(/Valid for 4 min 35 s, 3 tries left\\./).waitFor();
   await card.getByText('Enter this code on the RRLS within 5 minutes. It works once.',{exact:true}).waitFor();
   assert.deepEqual(pairingRequests,[['/api/station/pairing/start',{}]]);
   assert.equal(await card.getByRole('button',{name:'Show a pairing code',exact:true}).count(),0,'one code at a time');
   await noCompareFlow(card,tag+' primary showing');
   await fits(page,tag+' primary showing');
   if(artifacts)await page.screenshot({path:artifacts+'/station-pairing-primary-'+tag+'.png',fullPage:true});
   // A failed RRLS try is reported with the tries left.
   pairingState=pairingFixture('primary-attempt-failed');
   await card.getByText(/could not use the code .*2 tries left\\./).waitFor({timeout:10000});
   await card.getByText(/Valid for .*, 2 tries left\\./).waitFor();
   await card.getByRole('button',{name:'Cancel',exact:true}).click();
   await card.getByRole('button',{name:'Show a pairing code',exact:true}).waitFor();
   assert.equal(await card.getByLabel('Pairing code',{exact:true}).count(),0,'the code is gone after cancel');
   assert.deepEqual(errors,[]);await context.close();
  }
  // The RRLS: enter the code from the primary.
  pairingRole='rrls';pairingState=rrlsUnpaired();pairingRequests.length=0;
  {
   const {context,page,errors,card}=await open(width,height);
   await noCompareFlow(card,tag+' rrls');
   assert.equal(await card.getByRole('button',{name:'Show a pairing code',exact:true}).count(),0,'the RRLS does not show a code');
   const input=card.getByLabel('Code from the primary',{exact:true});
   await input.waitFor();
   const pair=card.getByRole('button',{name:'Pair',exact:true});
   assert(await pair.isDisabled(),'Pair waits for a code');
   await input.fill('12');
   await pair.click();
   await card.getByText(/Enter the 8-character code/).waitFor();
   await input.fill(' 7k3m-9qxa ');
   await pair.click();
   await card.getByText('Using the code with the primary over the radio.',{exact:true}).waitFor();
   assert.deepEqual(pairingRequests,[['/api/station/pairing/join',{code:'12'}],['/api/station/pairing/join',{code:'7k3m-9qxa'}]]);
   assert.equal(await card.getByLabel('Code from the primary',{exact:true}).count(),0,'no second entry while joining');
   assert.equal(await card.getByLabel('Pairing code',{exact:true}).count(),0,'the RRLS never shows the code');
   await card.getByRole('button',{name:'Cancel',exact:true}).waitFor();
   await fits(page,tag+' rrls joining');
   if(artifacts)await page.screenshot({path:artifacts+'/station-pairing-rrls-'+tag+'.png',fullPage:true});
   // A mismatch: the reason, and the code can be entered again (empty field).
   pairingState=pairingFixture('rrls-failed');
   await card.getByText(/did not match this code/).waitFor({timeout:10000});
   await input.waitFor();
   assert.equal(await input.inputValue(),'','the used code is not kept on the page');
   await noCompareFlow(card,tag+' rrls failed');
   assert.deepEqual(errors,[]);await context.close();
  }
 }
 // Paired: the identity and Unpair, no code anywhere.
 pairingRole='primary';pairingState=pairingFixture('primary-saved');
 {
  const {context,page,errors,card}=await open(1280,1000);
  await card.getByText('Paired',{exact:true}).waitFor();
  await card.getByText(/RRLS at http:\\/\\/rrls\\.local:3000/).waitFor();
  assert.equal(await card.getByLabel('Pairing code',{exact:true}).count(),0);
  assert.equal(await card.getByRole('button',{name:'Show a pairing code',exact:true}).count(),0);
  await card.getByRole('button',{name:'Unpair…',exact:true}).waitFor();
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS station pairing: the primary shows a one-time code (tries and time left, cancel), the RRLS enters it (malformed code refused, field cleared, failure explained), no compare-the-codes step, phone width fits');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}

// Voice chat rejoin, full-call waiting and administrator moderation on the
// voice page, against a fake station socket (GroundStation
// docs/backend/crew-voice.md "Rejoining" and "Moderation"). Headless
// Chromium with fake devices; no station, window or sound device.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const source = process.env.GS_MEDIA_SOURCE || path.resolve('station_ui');
const moderations = [];
const host = `<!doctype html><meta charset=utf-8><body style="margin:0"><iframe id=voice src="/radio?embedded=1" style="width:900px;height:900px;border:0" allow="microphone; autoplay"></iframe>
<script>
// Stands in for the dashboard: keeps the page's intent in memory (gs26-intent)
// and sends the session, the link and the intent back (gs26-session).
window.dashboardIntent={};
addEventListener('message',e=>{if(e.data?.type==='gs26-intent'){if(e.data.intent)window.dashboardIntent[e.data.kind]=e.data.intent;else delete window.dashboardIntent[e.data.kind];}});
window.callStates=[];addEventListener('message',e=>{if(e.data?.type==='gs26-voice-call')window.callStates.push(e.data.active);});
window.session=(link=true,intent=window.dashboardIntent,token='t',account='ada',platform='web')=>document.getElementById('voice').contentWindow.postMessage({type:'gs26-session',token,account,visible:true,app:{platform},link,intent,device:'app-run-1'},location.origin);
</script>`;
const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost');
  const files = {'/radio':'pages/voice.html','/assets/voice.js':'scripts/voice.js','/assets/voice-worklet.js':'scripts/voice-worklet.js','/assets/stay-awake.js':'scripts/stay-awake.js'};
  if (files[url.pathname]) { res.setHeader('Content-Type',url.pathname.endsWith('.js')?'text/javascript':'text/html'); res.end(fs.readFileSync(path.join(source,files[url.pathname]))); return; }
  if (url.pathname === '/assets/media-login.js') { res.setHeader('Content-Type','text/javascript'); res.end('export async function signIn(){return {token:"t"}}'); return; }
  if (url.pathname === '/host') { res.setHeader('Content-Type','text/html'); res.end(host); return; }
  if (url.pathname === '/api/voice/status') { res.setHeader('Content-Type','application/json'); res.end(JSON.stringify({can_transmit:true,max_participants:24,max_talkers:4,radio:{configured:false,available:false}})); return; }
  if (url.pathname === '/api/voice/moderation' && req.method === 'POST') { let body='';req.on('data',c=>body+=c);req.on('end',()=>{moderations.push(JSON.parse(body));res.setHeader('Content-Type','application/json');res.end('{"ok":true}');}); return; }
  res.statusCode=404;res.end('Not found');
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--disable-audio-output','--use-fake-device-for-media-stream','--use-fake-ui-for-media-stream','--autoplay-policy=no-user-gesture-required']});

// Fake station socket and devices, in every frame.
const fakes=()=>{
  window.__sockets=[];window.__down=false;window.__onAuth=null;window.__hidden=false;window.__mics=[];
  Object.defineProperty(document,'hidden',{configurable:true,get:()=>window.__hidden});
  Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>window.__hidden?'hidden':'visible'});
  const real=navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia=async c=>{const s=await real(c);window.__mics.push(s);return s;};
  window.WebSocket=class {
    static OPEN=1;
    constructor(){
      this.readyState=0;this.bufferedAmount=0;this.sent=[];window.__sockets.push(this);
      setTimeout(()=>{if(window.__down){this.readyState=3;this.onerror?.();this.onclose?.();return;}this.readyState=1;this.onopen?.();},0);
    }
    send(data){
      if(typeof data!=='string')return;
      const value=JSON.parse(data);this.sent.push(value);
      if(value.type==='auth'){
        const reply=window.__onAuth?window.__onAuth(value):{type:'joined',id:1,max_participants:24,max_talkers:4};
        if(reply)setTimeout(()=>this.onmessage?.({data:JSON.stringify(reply)}),0);
      }
    }
    close(){this.readyState=3;}
    drop(){this.readyState=3;this.onclose?.();}
  };
  window.__emit=value=>window.__sockets.at(-1).onmessage?.({data:JSON.stringify(value)});
};

async function standalone(){
  const context=await browser.newContext({permissions:['microphone']});
  const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(fakes);
  await page.goto(`${origin}/radio`);
  await page.fill('#username','ada');await page.fill('#password','x');await page.click('#signin');
  await page.getByText('Signed in. Choose Join voice to enable your microphone.').waitFor();
  return {context,page,errors};
}
const sockets=page=>page.evaluate(()=>window.__sockets.length);
const lastAuth=page=>page.evaluate(()=>window.__sockets.at(-1).sent.find(m=>m.type==='auth'));
const status=page=>page.locator('#status').textContent();
const quiet=ms=>new Promise(r=>setTimeout(r,ms));

try {
  // --- Foreground: Wi-Fi drops and comes back; same mode, mute and microphone.
  {
    const {context,page,errors}=await standalone();
    await page.selectOption('#mode','open');
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    const first=await lastAuth(page);
    assert.match(first.device,/^[0-9a-f]{24}$/,'the page names its device');
    assert.deepEqual(first,{type:'auth',token:'t',wait:true,rejoin:false,device:first.device},'a press of Join is not a rejoin');
    await page.click('#mute');
    assert.equal(await page.locator('#mute').getAttribute('aria-pressed'),'true');
    const device=await page.locator('#device').inputValue();
    await page.evaluate(()=>{window.__down=true;window.__sockets.at(-1).drop();});
    await page.getByText(/Voice connection lost\. Rejoining automatically/).waitFor();
    assert.equal(await page.locator('#mic-state').textContent(),'Microphone off · rejoining automatically');
    const mics=await page.evaluate(()=>window.__mics.length);
    assert.ok(await page.evaluate(()=>window.__mics.at(-1).getTracks().every(t=>t.readyState==='ended')),'the microphone is released while away');
    // Out of range: attempts fail quietly (1 s, then 2 s back-off).
    await quiet(1300);
    const tried=await sockets(page);
    assert.ok(tried>=2,'a rejoin was tried');
    // Back in range: the browser's online event rejoins at once.
    await page.evaluate(()=>{window.__down=false;dispatchEvent(new Event('online'));});
    await page.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.deepEqual(await lastAuth(page),{type:'auth',token:'t',wait:true,rejoin:true,device:first.device},'the same device on a rejoin');
    assert.equal(await page.locator('#mode').inputValue(),'open');
    assert.equal(await page.locator('#mute').getAttribute('aria-pressed'),'true','still muted');
    assert.equal(await page.locator('#device').inputValue(),device);
    assert.ok(await page.evaluate(n=>window.__mics.length===n+1,mics),'the same microphone opened again');
    assert.equal(await page.evaluate(()=>window.__sockets.at(-1).sent.some(m=>m.type==='transmitting'&&m.enabled)),false,'a muted open mic stays muted');
    // Leave voice is remembered: nothing rejoins.
    await page.click('#leave');
    const after=await sockets(page);
    await page.evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
    assert.equal(await sockets(page),after,'left by hand: no rejoin');
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Standalone: another account signing in while Ada's call is rejoining
  // stops it; nothing joins for Bob.
  {
    const {context,page,errors}=await standalone();
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(()=>{window.__down=true;window.__sockets.at(-1).drop();});
    await page.getByText(/Voice connection lost\. Rejoining automatically/).waitFor();
    await page.fill('#username','bob');await page.fill('#password','x');await page.click('#signin');
    await page.getByText('Signed in. Choose Join voice to enable your microphone.').waitFor();
    const n=await sockets(page);
    await page.evaluate(()=>{window.__down=false;dispatchEvent(new Event('online'));});
    await quiet(2500);
    assert.equal(await sockets(page),n,'Ada\'s call is not rejoined for Bob');
    assert.equal(await page.locator('#leave').isDisabled(),true,'nothing to leave');
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Background: the drop and the return happen while the page is hidden;
  // voice rejoins there with the same (unmuted, open mic) state.
  {
    const {context,page,errors}=await standalone();
    await page.selectOption('#mode','open');
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(()=>{window.__hidden=true;document.dispatchEvent(new Event('visibilitychange'));});
    await page.evaluate(()=>{window.__down=true;window.__sockets.at(-1).drop();});
    await quiet(300);
    await page.evaluate(()=>{window.__down=false;dispatchEvent(new Event('online'));});
    await page.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.equal(await page.evaluate(()=>document.hidden),true,'rejoined while still in the background');
    assert.equal(await page.locator('#mute').getAttribute('aria-pressed'),'false');
    await page.waitForFunction(()=>window.__sockets.at(-1).sent.some(m=>m.type==='transmitting'&&m.enabled),null,{timeout:3000});
    // Without any event the back-off alone also brings it back.
    await page.evaluate(()=>{window.__sockets.at(-1).drop();});
    await page.getByText('Rejoined voice chat.',{exact:true}).waitFor({timeout:5000});
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Kick: no rejoin; and the race where the kick notice was lost.
  {
    const {context,page,errors}=await standalone();
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(()=>window.__emit({type:'error',code:'kicked',message:'Removed from the call by an admin'}));
    assert.equal(await page.locator('#moderation-notice').textContent(),'Removed from the call by an admin');
    const n=await sockets(page);
    await page.evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
    assert.equal(await sockets(page),n,'a kick is not fought');
    // Join again by hand, then lose the notice: the station refuses the
    // automatic rejoin as kicked and the page stops there.
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(()=>{window.__onAuth=v=>v.rejoin?{type:'error',code:'kicked',message:'Removed from the call by an admin'}:{type:'joined',id:1,max_participants:24,max_talkers:4};window.__sockets.at(-1).drop();dispatchEvent(new Event('online'));});
    await page.getByText('Removed from the call by an admin',{exact:true}).first().waitFor();
    const m=await sockets(page);
    await page.evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
    assert.equal(await sockets(page),m,'the refused rejoin ended the intent');
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Full call (a fresh join): told, no microphone open, joined when a
  // place frees with no further request from the page.
  {
    const {context,page,errors}=await standalone();
    await page.evaluate(()=>{window.__onAuth=()=>({type:'waiting',reason:'full',participants:24,max_participants:24,message:'Voice call is full (24/24)'});});
    await page.click('#join');
    await page.getByText(/^Voice call is full \(24\/24\)\. You join automatically when a place frees/).waitFor();
    assert.equal(await page.locator('#mic-state').textContent(),'Microphone off · waiting for a place');
    assert.equal(await page.evaluate(()=>window.__mics.length),0,'no microphone while waiting for a place');
    const sent=await page.evaluate(()=>window.__sockets.at(-1).sent.length);
    await quiet(1200);
    assert.equal(await page.evaluate(()=>window.__sockets.at(-1).sent.length),sent,'no polling while waiting');
    assert.equal(await sockets(page),1);
    await page.evaluate(()=>window.__emit({type:'joined',id:7,max_participants:24,max_talkers:4}));
    await page.getByText('A place freed: connected to voice chat.',{exact:true}).waitFor();
    assert.equal(await page.evaluate(()=>window.__mics.at(-1).getAudioTracks()[0].readyState),'live');
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Disabled by an admin during the call: the intent stays, the page
  // waits at the station and is admitted when the disable ends.
  {
    const {context,page,errors}=await standalone();
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(()=>{window.__onAuth=()=>({type:'waiting',reason:'disabled',remaining_ms:599000,message:'Voice disabled for 10 min by an admin'});});
    await page.evaluate(()=>window.__emit({type:'error',code:'disabled',message:'Voice disabled for 10 min by an admin',remaining_ms:600000}));
    assert.equal(await page.locator('#moderation-notice').textContent(),'Voice disabled for 10 min by an admin');
    await page.getByText(/^Voice disabled for 10 min by an admin\. You rejoin automatically when it ends/).waitFor({timeout:4000});
    assert.equal((await lastAuth(page)).wait,true);
    await page.evaluate(()=>window.__emit({type:'joined',id:9,max_participants:24,max_talkers:4}));
    await page.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.equal(await page.locator('#moderation-notice').isVisible(),false);
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Server mute: shown, and the page cannot undo it; deafen named too.
  {
    const {context,page,errors}=await standalone();
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(()=>window.__emit({type:'moderation',muted:true,deafened:false}));
    assert.equal(await page.locator('#moderation-notice').textContent(),'Muted by an admin');
    // Hidden, not greyed out: the notice says why.
    for(const id of ['#mute','#ptt','#radio-enable'])assert.equal(await page.locator(id).isVisible(),false,`${id} hidden while muted by an admin`);
    await page.selectOption('#mode','open');await quiet(200);
    assert.equal(await page.evaluate(()=>window.__sockets.at(-1).sent.some(m=>m.type==='transmitting'&&m.enabled)),false);
    await page.evaluate(()=>window.__emit({type:'moderation',muted:false,deafened:true}));
    assert.match(await page.locator('#moderation-notice').textContent(),/Deafened by an admin/);
    await page.getByText('Unmuted by an admin.',{exact:true}).waitFor();
    for(const id of ['#mute','#ptt'])assert.equal(await page.locator(id).isVisible(),true,`${id} back once unmuted`);
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Administrator controls: on others' rows only, for administrators only.
  {
    const roster={type:'roster',peers:[{id:1,name:'ada',transmitting:false,waiting:false,device:'web'},{id:2,name:'bob',transmitting:false,waiting:false,device:'web',admin_muted:false,deafened:false},{id:3,name:'cy',transmitting:false,waiting:false,device:'web',admin:true}]};
    const {context,page,errors}=await standalone();
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(r=>window.__emit(r),roster);
    assert.equal(await page.locator('#peers button').count(),0,'no controls for a non-administrator');
    await page.click('#leave');
    await page.evaluate(()=>{window.__onAuth=()=>({type:'joined',id:1,max_participants:24,max_talkers:4,can_moderate:true});});
    await page.click('#join');await page.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.evaluate(r=>window.__emit(r),roster);
    assert.equal(await page.locator('#peers li').nth(0).locator('button').count(),0,'none on your own row');
    const bob=page.locator('#peers li').nth(1);
    assert.deepEqual(await bob.locator('button').allTextContents(),['Mute','Deafen','Remove from call','Disable voice']);
    assert.equal(await page.locator('#peers li').nth(2).locator('button, select').count(),0,'none on another administrator\'s row');
    await bob.getByRole('button',{name:'Mute'}).click();
    await bob.locator('select').selectOption('30');await bob.getByRole('button',{name:'Disable voice'}).click();
    for(let i=0;i<50&&moderations.length<2;i++)await quiet(20);
    assert.deepEqual(moderations.splice(0),[{action:'mute',peer:2},{action:'disable',peer:2,minutes:30}]);
    await page.evaluate(()=>window.__emit({type:'moderation_list',disabled:[{user:'bob',remaining_ms:1790000,by:'ada'}],restricted:[]}));
    assert.match(await page.locator('#disabled-list').textContent(),/bob · 30 min left · by ada/);
    // A restored disable the station's clock cannot judge yet: its note.
    await page.evaluate(()=>window.__emit({type:'moderation_list',disabled:[{user:'bob',remaining_ms:86400000,by:'ada',clock_synced:false,ends_at_ms:0,note:'ends at 2026-12-27 14:05 UTC (clock not yet synced)'}],restricted:[]}));
    assert.match(await page.locator('#disabled-list').textContent(),/bob · ends at 2026-12-27 14:05 UTC \(clock not yet synced\) · by ada/);
    await page.evaluate(()=>window.__emit({type:'moderation_list',disabled:[{user:'bob',remaining_ms:1790000,by:'ada'}],restricted:[]}));
    await page.locator('#disabled-list').getByRole('button',{name:'Lift'}).click();
    for(let i=0;i<50&&!moderations.length;i++)await quiet(20);
    assert.deepEqual(moderations.splice(0),[{action:'enable',user:'bob'}]);
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- In the phone apps: the call (joined, or rejoining after a drop) is
  // reported for background voice; a first Join still waiting is not a call;
  // leave and disable end it. iOS in the background parks the microphone
  // across a drop and the rejoin reuses it.
  {
    const context=await browser.newContext({permissions:['microphone']});
    const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(fakes);
    await page.goto(`${origin}/host`);
    const frame=page.frameLocator('#voice');
    const voice=()=>page.frames().find(f=>f.url().includes('/radio'));
    await page.waitForFunction(()=>document.getElementById('voice').contentDocument?.readyState==='complete');
    await quiet(200);await page.evaluate(()=>window.session(true,{},'t','ada','ios'));
    await frame.getByText('Ready. Choose Join voice.').waitFor();
    // A full call: waiting for a place is not a call yet.
    await voice().evaluate(()=>{window.__onAuth=()=>({type:'waiting',reason:'full',participants:24,max_participants:24,message:'Voice call is full (24/24)'});});
    await frame.locator('#join').click();await frame.getByText(/Voice call is full \(24\/24\)/).waitFor();
    await quiet(200);assert.deepEqual(await page.evaluate(()=>window.callStates),[],'no call while the first Join waits');
    await voice().evaluate(()=>{window.__onAuth=null;window.__emit({type:'joined',id:1,max_participants:24,max_talkers:4});});
    await frame.getByText(/connected to voice chat/i).waitFor();
    await page.waitForFunction(()=>window.callStates.join()==='true');
    // Backgrounded, the connection drops: the microphone is parked, not closed.
    const mics=await voice().evaluate(()=>window.__mics.length);
    await voice().evaluate(()=>{window.__hidden=true;document.dispatchEvent(new Event('visibilitychange'));window.__down=true;window.__sockets.at(-1).drop();});
    await frame.getByText(/Voice connection lost\. Rejoining automatically/).waitFor();
    assert.deepEqual(await voice().evaluate(()=>window.__mics.at(-1).getAudioTracks().map(t=>[t.readyState,t.enabled])),[['live',false]],'parked: live and muted');
    assert.deepEqual(await page.evaluate(()=>window.callStates),[true],'still in the call while it rejoins');
    await voice().evaluate(()=>{window.__down=false;dispatchEvent(new Event('online'));});
    await frame.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.equal(await voice().evaluate(()=>window.__mics.length),mics,'the parked microphone was reused');
    // Leave ends the call and releases everything.
    await frame.locator('#leave').click();
    await page.waitForFunction(()=>window.callStates.join()==='true,false');
    assert.ok(await voice().evaluate(()=>window.__mics.every(s=>s.getTracks().every(t=>t.readyState==='ended'))));
    // A disable ends the call too (the page still rejoins when it ends).
    await voice().evaluate(()=>{window.__hidden=false;document.dispatchEvent(new Event('visibilitychange'));});
    await frame.locator('#join').click();await frame.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await page.waitForFunction(()=>window.callStates.join()==='true,false,true');
    await voice().evaluate(()=>window.__emit({type:'error',code:'disabled',message:'Voice disabled for 10 min by an admin',remaining_ms:600000}));
    await page.waitForFunction(()=>window.callStates.join()==='true,false,true,false');
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- Android: the microphone service cannot restart from the background,
  // so a disable that ends while the app is in the background rejoins only
  // once the app is open again, and the notice says so.
  {
    const context=await browser.newContext({permissions:['microphone']});
    const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(fakes);
    await page.goto(`${origin}/host`);
    const frame=page.frameLocator('#voice');
    const voice=()=>page.frames().find(f=>f.url().includes('/radio'));
    await page.waitForFunction(()=>document.getElementById('voice').contentDocument?.readyState==='complete');
    await quiet(200);await page.evaluate(()=>window.session(true,{},'t','ada','android'));
    await frame.getByText('Ready. Choose Join voice.').waitFor();
    await frame.locator('#join').click();await frame.getByText('Connected to voice chat.',{exact:true}).waitFor();
    // The app's device id goes with every join (the station's kick fence).
    assert.equal(await voice().evaluate(()=>window.__sockets.at(-1).sent[0].device),'app-run-1');
    // Disabled while open: it waits at the station.
    await voice().evaluate(()=>{window.__onAuth=()=>({type:'waiting',reason:'disabled',remaining_ms:600000,message:'Voice disabled for 10 min by an admin'});window.__emit({type:'error',code:'disabled',message:'Voice disabled for 10 min by an admin',remaining_ms:600000});});
    await frame.getByText(/when it ends while the app is open/).waitFor();
    const before=await voice().evaluate(()=>window.__sockets.length);
    // Backgrounded: the wait is dropped, nothing is tried while hidden.
    await voice().evaluate(()=>{window.__hidden=true;document.dispatchEvent(new Event('visibilitychange'));});
    await frame.getByText(/You rejoin when it ends and the app is open/).waitFor();
    await voice().evaluate(()=>{window.__onAuth=null;dispatchEvent(new Event('online'));});
    await quiet(1500);
    assert.equal(await voice().evaluate(()=>window.__sockets.length),before,'no rejoin while in the background');
    assert.equal(await voice().evaluate(()=>window.__sockets.at(-1).readyState),3,'the waiting socket was closed');
    // Open again: it rejoins (the disable has ended).
    await voice().evaluate(()=>{window.__hidden=false;document.dispatchEvent(new Event('visibilitychange'));});
    await frame.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.deepEqual(errors,[]);await context.close();
  }

  // --- In the app: the dashboard's link drives rejoin (nothing is tried while
  // it is down), a reloaded frame rejoins from the dashboard's memory, and a
  // relaunched app joins nothing.
  {
    const context=await browser.newContext({permissions:['microphone']});
    const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(fakes);
    await page.goto(`${origin}/host`);
    const frame=page.frameLocator('#voice');
    const voice=()=>page.frames().find(f=>f.url().includes('/radio'));
    await page.waitForFunction(()=>document.getElementById('voice').contentDocument?.readyState==='complete');
    await quiet(200);await page.evaluate(()=>window.session(true));
    await frame.getByText('Ready. Choose Join voice.').waitFor();
    await frame.locator('#mode').selectOption('open');
    await frame.locator('#join').click();await frame.getByText('Connected to voice chat.',{exact:true}).waitFor();
    await frame.locator('#mute').click();
    await page.waitForFunction(()=>window.dashboardIntent.voice?.muted===true&&window.dashboardIntent.voice?.mode==='open');
    await page.evaluate(()=>window.session(false));
    await voice().evaluate(()=>{window.__down=true;window.__sockets.at(-1).drop();});
    const n=await voice().evaluate(()=>window.__sockets.length);
    await quiet(2500);
    assert.equal(await voice().evaluate(()=>window.__sockets.length),n,'no attempts while the dashboard reports its link down');
    await voice().evaluate(()=>{window.__down=false;});
    await page.evaluate(()=>window.session(true));
    await frame.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    // The frame reloads while the app runs: rejoined from the dashboard's copy.
    await page.evaluate(()=>{document.getElementById('voice').src='/radio?embedded=1&r=1';});
    await page.waitForFunction(()=>document.getElementById('voice').contentDocument?.location.search.includes('r=1')&&document.getElementById('voice').contentDocument.readyState==='complete');
    await quiet(200);await page.evaluate(()=>window.session(true));
    await frame.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.equal(await frame.locator('#mute').getAttribute('aria-pressed'),'true');
    assert.equal(await frame.locator('#mode').inputValue(),'open');
    // The same account's session is renewed (new token): still rejoined, as it was.
    await page.evaluate(()=>window.session(true,window.dashboardIntent,'t2','ada'));
    await frame.getByText('Rejoined voice chat.',{exact:true}).waitFor();
    assert.equal(await voice().evaluate(()=>window.__sockets.at(-1).sent.find(m=>m.type==='auth').token),'t2');
    assert.equal(await frame.locator('#mute').getAttribute('aria-pressed'),'true');
    // Another account signs in to the same app: Ada's call is not rejoined
    // for Bob, and the dashboard's copy is dropped.
    const before=await voice().evaluate(()=>window.__sockets.length);
    await page.evaluate(()=>window.session(true,{},'tb','bob'));
    await frame.getByText('Ready. Choose Join voice.').waitFor();
    await page.waitForFunction(()=>!window.dashboardIntent.voice);
    await page.evaluate(()=>window.session(false,{},'tb','bob'));
    await page.evaluate(()=>window.session(true,{},'tb','bob'));
    await quiet(1500);
    assert.equal(await voice().evaluate(()=>window.__sockets.length),before,'nothing rejoins for another account');
    assert.ok(await voice().evaluate(()=>window.__mics.every(s=>s.getTracks().every(t=>t.readyState==='ended'))),'the microphone is closed');
    assert.deepEqual(errors,[]);await context.close();

    // Relaunch: a new app process has no intent; nothing opens.
    const relaunched=await browser.newContext({permissions:['microphone']});
    const fresh=await relaunched.newPage();
    await fresh.addInitScript(fakes);
    await fresh.goto(`${origin}/host`);
    await fresh.waitForFunction(()=>document.getElementById('voice').contentDocument?.readyState==='complete');
    await quiet(200);await fresh.evaluate(()=>window.session(true,{}));
    await fresh.frameLocator('#voice').getByText('Ready. Choose Join voice.').waitFor();
    await quiet(1500);
    const opened=await fresh.frames().find(f=>f.url().includes('/radio')).evaluate(()=>({sockets:window.__sockets.length,mics:window.__mics.length}));
    assert.deepEqual(opened,{sockets:0,mics:0},'a relaunched app joins nothing');
    assert.equal(fs.readFileSync(path.join(source,'scripts/voice.js'),'utf8').match(/localStorage\.setItem\(/g)?.length,1,'only the audio output choice is stored');
    await relaunched.close();
  }
  console.log('station-voice-rejoin: ok');
} finally {
  await browser.close();server.close();
}

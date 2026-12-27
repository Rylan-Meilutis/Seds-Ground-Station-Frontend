// Voice moderation on programme commentary (docs/backend/crew-voice.md,
// "Beyond the call"): the station drops a muted account's commentary and
// holds a disabled one waiting; the desk says so, keeps the microphone off
// while held, and carries on when the station admits it again.
// Synthetic oscillator capture and fake sockets in headless Chromium: no
// physical microphone, window or live GroundStation.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
// Audio worklet modules bypass request interception: a real local server.
const server=http.createServer((req,res)=>{if(new URL(req.url,'http://localhost').pathname==='/assets/voice-worklet.js'){res.setHeader('Content-Type','text/javascript');res.end(fs.readFileSync('station_ui/scripts/voice-worklet.js'));}else{res.statusCode=404;res.end();}});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));const origin=`http://127.0.0.1:${server.address().port}`;
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--disable-audio-output','--autoplay-policy=no-user-gesture-required']});
const quiet=ms=>new Promise(r=>setTimeout(r,ms));

async function desk(first={type:'joined',id:2,destination:'audience_program'},ready='Commentary to audience only'){
 const context=await browser.newContext({viewport:{width:900,height:900}});
 const station={down:false,program:[],errors:[]};
 await context.addInitScript(()=>{
  window.micRequests=0;window.micStops=0;
  navigator.mediaDevices.getUserMedia=async constraints=>{
   if(constraints.video)throw Error('No camera capture allowed');window.micRequests++;
   const context=new AudioContext(),oscillator=context.createOscillator(),destination=context.createMediaStreamDestination();
   oscillator.connect(destination);oscillator.start();await context.resume();
   const track=destination.stream.getAudioTracks()[0],stop=track.stop.bind(track);
   track.stop=()=>{if(track.readyState!=='ended'){window.micStops++;stop();oscillator.stop();context.close();}};
   return destination.stream;
  };
 });
 await context.route('**/*',route=>{
  const url=new URL(route.request().url());
  // Stands in for the dashboard: the session (token, link) every 100 ms.
  if(url.pathname==='/fixture')return route.fulfill({contentType:'text/html',body:`<iframe id="desk" src="/studio-audio?embedded=1" style="border:0;width:100%;height:860px" allow="microphone;autoplay"></iframe><script>window.fixtureToken='studio-fixture';window.fixtureAccount='ada';window.fixtureLink=true;setInterval(()=>document.querySelector('iframe').contentWindow.postMessage({type:'gs26-session',token:fixtureToken,account:fixtureToken?fixtureAccount:'',link:fixtureLink,visible:true},location.origin),100);</script>`});
  if(url.pathname==='/studio-audio')return route.fulfill({contentType:'text/html',body:fs.readFileSync('station_ui/pages/studio-audio.html')});
  if(url.pathname==='/assets/studio-audio.js')return route.fulfill({contentType:'text/javascript',body:fs.readFileSync('station_ui/scripts/studio-audio.js')});
  if(url.pathname==='/assets/voice-worklet.js')return route.fulfill({contentType:'text/javascript',body:fs.readFileSync('station_ui/scripts/voice-worklet.js')});
  if(url.pathname==='/assets/stay-awake.js')return route.fulfill({contentType:'text/javascript',body:fs.readFileSync('station_ui/scripts/stay-awake.js')});
  if(url.pathname==='/assets/media-login.js')return route.fulfill({contentType:'text/javascript',body:'export async function signIn(){return {token:"studio-fixture"}}'});
  if(station.down)return route.abort('internetdisconnected');
  if(url.pathname==='/api/voice/status')return route.fulfill({json:{can_listen:true,can_transmit:true,can_commentate:true,commentary_enabled:true,broadcast_enabled:false}});
  return route.fulfill({status:404,body:''});
 });
 await context.routeWebSocket(url=>url.pathname==='/api/program/commentary/ws',socket=>{
  if(station.down){socket.close();return;}
  station.program.push(socket);
  socket.onMessage(message=>{
   if(typeof message!=='string')return;
   const m=JSON.parse(message);
   if(m.type==='auth'){station.lastToken=m.token;socket.send(JSON.stringify(first));}
   if(m.type==='transmitting')station.transmitting=m.enabled;
  });
 });
 await context.routeWebSocket(url=>url.pathname==='/api/voice/ws',socket=>socket.close());
 const page=await context.newPage();page.on('pageerror',e=>station.errors.push(e.message));
 await page.goto(origin+'/fixture');
 const frame=page.frameLocator('#desk');
 await page.waitForFunction(()=>{const b=document.querySelector('iframe').contentDocument?.querySelector('#commentate');return b&&!b.disabled;});
 const doc=()=>page.frames().find(f=>f.url().includes('/studio-audio'));
 await frame.getByRole('button',{name:'Start commentary microphone'}).click();
 await frame.getByText(ready,{exact:true}).waitFor({timeout:8000}).catch(async e=>{console.error(await doc().locator('body').innerText(),station);throw e;});
 return {context,page,frame,doc,station};
}

const send=(station,m)=>station.program.at(-1).send(JSON.stringify(m));
const DISABLED='Voice disabled for 10 min by an admin';
try{
 // Muted while commentating: told, shown on the desk; unmuted: back on air.
 {
  const {context,frame,station}=await desk();
  send(station,{type:'moderation',muted:true,deafened:false});
  await frame.getByText('Muted by an admin',{exact:true}).waitFor();
  assert.equal(await frame.locator('#mic-state').textContent(),'Muted by an admin · the audience does not hear you');
  send(station,{type:'moderation',muted:false,deafened:false});
  await frame.getByText('Unmuted by an admin.',{exact:true}).waitFor();
  assert.equal(await frame.locator('#mic-state').textContent(),'Commentary to audience only');
  assert.equal(station.program.length,1,'a mute never reconnects');
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // Disabled while commentating: held (microphone off, nothing sent), then
 // admitted again on the same connection when the disable ends.
 {
  const {context,frame,doc,station}=await desk();
  for(let i=0;i<50&&station.transmitting!==true;i++)await quiet(50);
  assert.equal(station.transmitting,true);
  send(station,{type:'waiting',reason:'disabled',remaining_ms:600000,message:DISABLED});
  await frame.getByText(DISABLED,{exact:true}).waitFor();
  assert.equal(await frame.locator('#mic-state').textContent(),`Commentary held · ${DISABLED}`);
  assert.equal(await doc().evaluate(()=>document.querySelector('#commentate').textContent),'Stop commentary microphone','the intent is kept');
  await quiet(300);
  send(station,{type:'joined',id:2,destination:'audience_program'});
  await frame.getByText('Disable ended. Commentary reaches the audience again.',{exact:true}).waitFor();
  assert.equal(await frame.locator('#mic-state').textContent(),'Commentary to audience only');
  for(let i=0;i<50&&station.transmitting!==true;i++)await quiet(50);
  assert.equal(station.transmitting,true,'sending again once admitted');
  assert.equal(station.program.length,1);
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // Disabled when starting: waits past the connection timeout, starts when
 // admitted.
 {
  const {context,frame,station}=await desk({type:'waiting',reason:'disabled',remaining_ms:600000,message:DISABLED},`Commentary held · ${DISABLED}`);
  await frame.getByText(DISABLED,{exact:true}).waitFor();
  await quiet(10500);
  assert.equal(station.program.length,1,'a held connection does not time out');
  assert.equal(await frame.locator('#mic-state').textContent(),`Commentary held · ${DISABLED}`);
  send(station,{type:'joined',id:2,destination:'audience_program'});
  await frame.getByText('Commentary to audience only',{exact:true}).waitFor();
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // Moderation unreadable: the station refuses; final, nothing restarts.
 {
  const {context,frame,doc,station}=await desk({type:'error',code:'moderation_unavailable',message:'Voice moderation cannot be read now; commentary is off until it can'},'Voice moderation cannot be read now; commentary is off until it can');
  await doc().evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
  assert.equal(station.program.length,1);
  assert.equal(await frame.getByRole('button',{name:'Start commentary microphone'}).count(),1);
  assert.deepEqual(station.errors,[]);await context.close();
 }
 console.log('PASS: commentary shows an admin mute and its lifting, holds a disabled account with the microphone off and resumes on admission (also from the start, past the connection timeout), and a refusal while moderation cannot be read is final');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}

// Programme commentary restarts by itself after its connection drops (out of
// Wi-Fi range and back, a station restart, the app's link), with the same
// rules as voice chat: the intent lives in the page's memory only, stopping
// it is remembered, another session or a relaunch starts nothing.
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

async function desk(){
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
   if(m.type==='auth'){station.lastToken=m.token;socket.send(JSON.stringify({type:'joined',id:2,destination:'audience_program'}));}
  });
 });
 await context.routeWebSocket(url=>url.pathname==='/api/voice/ws',socket=>socket.close());
 const page=await context.newPage();page.on('pageerror',e=>station.errors.push(e.message));
 await page.goto(origin+'/fixture');
 const frame=page.frameLocator('#desk');
 await page.waitForFunction(()=>{const b=document.querySelector('iframe').contentDocument?.querySelector('#commentate');return b&&!b.disabled;});
 const doc=()=>page.frames().find(f=>f.url().includes('/studio-audio'));
 await frame.getByRole('button',{name:'Start commentary microphone'}).click();
 await frame.getByText('Commentary to audience only',{exact:true}).waitFor({timeout:8000}).catch(async e=>{console.error(await doc().locator('body').innerText(),station);throw e;});
 return {context,page,frame,doc,station};
}

try{
 // Out of range and back: commentary restarts by itself, with the microphone.
 {
  const {context,page,frame,doc,station}=await desk();
  station.down=true;station.program.at(-1).close();
  await frame.getByText(/^Commentary connection lost\. Restarting automatically/).waitFor();
  assert.equal(await frame.locator('#mic-state').textContent(),'Microphone off · commentary restarts automatically');
  assert.equal(await doc().evaluate(()=>micStops),1,'the microphone is released while away');
  assert.equal(await frame.getByRole('button',{name:'Stop commentary microphone'}).count(),1,'the restart can be cancelled');
  await quiet(1500);
  assert.equal(station.program.length,1,'attempts while the station is away fail quietly');
  station.down=false;
  await doc().evaluate(()=>dispatchEvent(new Event('online')));
  await frame.getByText('Commentary to audience only',{exact:true}).waitFor();
  assert.equal(station.program.length,2);assert.equal(station.lastToken,'studio-fixture');
  assert.equal(await doc().evaluate(()=>micRequests),2,'the microphone opened again');
  // Stopping is remembered: a later drop restarts nothing.
  await frame.getByRole('button',{name:'Stop commentary microphone'}).click();
  await frame.getByText('Microphone off',{exact:true}).waitFor();
  await doc().evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
  assert.equal(station.program.length,2,'stopped by hand: nothing restarts');
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // In the app: nothing is tried while the dashboard reports its link down;
 // the link coming back restarts it at once.
 {
  const {context,page,frame,station}=await desk();
  await page.evaluate(()=>{window.fixtureLink=false;});await quiet(250);
  station.down=true;station.program.at(-1).close();
  await frame.getByText(/^Commentary connection lost/).waitFor();
  await quiet(2500);
  assert.equal(station.program.length,1,'no attempts while the link is down');
  station.down=false;await page.evaluate(()=>{window.fixtureLink=true;});
  await frame.getByText('Commentary to audience only',{exact:true}).waitFor();
  assert.equal(station.program.length,2);
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // The station refuses (an error message): final, nothing restarts.
 {
  const {context,frame,doc,station}=await desk();
  station.program.at(-1).send(JSON.stringify({type:'error',message:'Commentary is not permitted'}));
  await frame.getByText('Commentary is not permitted',{exact:true}).waitFor();
  await doc().evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
  assert.equal(station.program.length,1);
  assert.equal(await frame.getByRole('button',{name:'Start commentary microphone'}).count(),1);
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // Another session (sign-out, another account) while it was restarting:
 // nothing restarts under the new one.
 {
  const {context,page,frame,doc,station}=await desk();
  station.down=true;station.program.at(-1).close();
  await frame.getByText(/^Commentary connection lost/).waitFor();
  await page.evaluate(()=>{window.fixtureToken='other-account';window.fixtureAccount='bob';});
  await frame.getByRole('button',{name:'Start commentary microphone'}).waitFor();
  assert.equal(await frame.locator('#mic-state').textContent(),'Microphone off');
  station.down=false;await doc().evaluate(()=>dispatchEvent(new Event('online')));await quiet(2500);
  assert.equal(station.program.length,1,'nothing restarts for another session');
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // The same account's session renewed (a new token): commentary goes on,
 // reconnected with the new token, like voice chat.
 {
  const {context,page,frame,station}=await desk();
  await page.evaluate(()=>{window.fixtureToken='studio-renewed';});
  for(let i=0;i<80&&station.lastToken!=='studio-renewed';i++)await quiet(100);
  assert.equal(station.lastToken,'studio-renewed','commentary reconnected with the renewed session');
  await frame.getByText('Commentary to audience only',{exact:true}).waitFor();
  assert.equal(await frame.getByRole('button',{name:'Stop commentary microphone'}).count(),1);
  assert.deepEqual(station.errors,[]);await context.close();
 }
 // A reloaded or relaunched desk starts nothing by itself.
 {
  const {context,page,frame,doc,station}=await desk();
  await page.evaluate(()=>{document.getElementById('desk').src='/studio-audio?embedded=1&r=1';});
  await page.waitForFunction(()=>document.querySelector('iframe').contentDocument?.location.search.includes('r=1')&&document.querySelector('iframe').contentDocument.readyState==='complete');
  await frame.getByRole('button',{name:'Start commentary microphone'}).waitFor();
  await doc().evaluate(()=>dispatchEvent(new Event('online')));await quiet(1500);
  assert.equal(station.program.length,1,'a reloaded desk does not restart commentary');
  assert.equal(await doc().evaluate(()=>micRequests),0);
  assert.deepEqual(station.errors,[]);await context.close();
 }
 console.log('PASS: commentary restarts after a drop (foreground, link-driven in the app) and across a renewed session of the same account; a stop by hand, a refusal or another account restarts nothing, and a reloaded desk starts nothing');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}

// A shared camera whose connection to the station drops restarts by itself,
// with the same camera, only in the foreground with its preview open; in the
// background it stops as before and nothing restarts. Synthetic routes,
// headless Chromium with a fake camera: no station, window or device.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--use-fake-device-for-media-stream','--use-fake-ui-for-media-stream']});
const quiet=ms=>new Promise(r=>setTimeout(r,ms));
async function open(){
 const context=await browser.newContext({permissions:['camera','microphone']});
 const page=await context.newPage(),errors=[],station={down:false,publishes:0,deletes:0};
 page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(()=>{
  window.peers=[];window.cameras=0;window.__hidden=false;
  Object.defineProperty(document,'hidden',{configurable:true,get:()=>window.__hidden});
  const real=navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia=c=>{if(c.video)window.cameras++;return real(c);};
  RTCRtpSender.getCapabilities=()=>({codecs:[{mimeType:'video/H264'}]});
  window.RTCPeerConnection=class{
   constructor(){this.iceGatheringState='complete';this.connectionState='new';window.peers.push(this);}
   addTransceiver(){return {setCodecPreferences(){}};}
   getSenders(){return [];}
   async createOffer(){return {type:'offer',sdp:'synthetic offer'};}
   async setLocalDescription(offer){this.localDescription=offer;}
   async setRemoteDescription(){this.connectionState='connected';this.onconnectionstatechange?.();}
   close(){this.closed=true;}
   fail(){this.connectionState='failed';this.onconnectionstatechange?.();}
  };
 });
 await page.route('**/*',async route=>{
  const request=route.request(),url=new URL(request.url());
  if(url.pathname==='/media')return route.fulfill({contentType:'text/html',body:readFileSync('station_ui/pages/media.html')});
  if(url.pathname==='/assets/stay-awake.js')return route.fulfill({contentType:'text/javascript',body:readFileSync('station_ui/scripts/stay-awake.js')});
  if(station.down)return route.abort('internetdisconnected');
  if(url.pathname==='/api/live_streams')return route.fulfill({json:{can_publish_camera:true,can_manage_stream:false}});
  if(url.pathname==='/api/stage-models')return route.fulfill({json:[]});
  if(url.pathname==='/api/video/recordings')return route.fulfill({json:{recordings:[],total:0,offset:0}});
  if(url.pathname==='/api/video/publish'){station.publishes++;return route.fulfill({status:201,headers:{Location:`/api/video/publish/phone/s${station.publishes}`},body:'synthetic answer'});}
  if(/^\/api\/video\/publish\/phone\/s\d+$/.test(url.pathname)){if(request.method()==='DELETE')station.deletes++;return route.fulfill({status:204});}
  throw Error('Unexpected request '+url.pathname);
 });
 await page.goto('http://127.0.0.1:19998/media',{waitUntil:'domcontentloaded'});
 await page.evaluate(async()=>{token='producer';await refresh();});
 await page.locator('#publish-start').click();
 await page.getByText('Sharing camera with the Ground Station',{exact:true}).waitFor();
 return {context,page,errors,station};
}
try{
 // Foreground, preview open: the connection drops (Wi-Fi out of range), the
 // viewfinder stays, and sharing restarts by itself once the station is back.
 {
  const {context,page,errors,station}=await open();
  station.down=true;
  await page.evaluate(()=>window.peers.at(-1).fail());
  await page.getByText(/^Camera connection lost\. Sharing restarts by itself when the station is back/).waitFor();
  assert.equal(await page.locator('#publish-preview').isVisible(),true,'the preview stays open');
  assert.equal(await page.evaluate(()=>document.querySelector('#publish-preview').srcObject.getVideoTracks()[0].readyState),'live');
  await page.evaluate(()=>dispatchEvent(new Event('online')));await quiet(300);
  assert.equal(station.publishes,1,'nothing restarts while the station is away');
  station.down=false;
  await page.evaluate(()=>dispatchEvent(new Event('online')));
  await page.getByText('Sharing camera again with the Ground Station',{exact:true}).waitFor();
  assert.equal(station.publishes,2);
  assert.equal(await page.evaluate(()=>window.cameras),1,'the same camera: not opened again');
  // Stop sharing is remembered: a later drop restarts nothing.
  await page.locator('#publish-stop').click();
  await page.evaluate(()=>dispatchEvent(new Event('online')));await quiet(300);
  assert.equal(station.publishes,2);
  assert.deepEqual(errors,[]);await context.close();
 }
 // The regular permission check (every 5 s) also brings it back.
 {
  const {context,page,errors,station}=await open();
  await page.evaluate(()=>window.peers.at(-1).fail());
  await page.getByText('Sharing camera again with the Ground Station',{exact:true}).waitFor({timeout:8000});
  assert.equal(station.publishes,2);
  assert.deepEqual(errors,[]);await context.close();
 }
 // Background: a drop stops sharing exactly as before; nothing restarts,
 // not after the station is back nor on returning to the foreground.
 {
  const {context,page,errors,station}=await open();
  await page.evaluate(()=>{window.__hidden=true;document.dispatchEvent(new Event('visibilitychange'));});
  await page.evaluate(()=>window.peers.at(-1).fail());
  await page.getByText('Camera connection ended. Start sharing to reconnect.',{exact:true}).waitFor();
  assert.equal(await page.locator('#publish-preview').isVisible(),false);
  await page.evaluate(()=>dispatchEvent(new Event('online')));
  await page.evaluate(()=>{window.__hidden=false;document.dispatchEvent(new Event('visibilitychange'));});
  await quiet(5500);
  assert.equal(station.publishes,1,'no new background or return-to-foreground restart');
  assert.deepEqual(errors,[]);await context.close();
 }
 // In the app: another account signing in stops the camera and nothing
 // restarts under the new session, even with the station back.
 {
  const context=await browser.newContext({permissions:['camera','microphone']});
  const page=await context.newPage(),errors=[],station={down:false,publishes:0};
  page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{
   window.peers=[];
   RTCRtpSender.getCapabilities=()=>({codecs:[{mimeType:'video/H264'}]});
   window.RTCPeerConnection=class{
    constructor(){this.iceGatheringState='complete';this.connectionState='new';window.peers.push(this);}
    addTransceiver(){return {setCodecPreferences(){}};}
    getSenders(){return [];}
    async createOffer(){return {type:'offer',sdp:'synthetic offer'};}
    async setLocalDescription(offer){this.localDescription=offer;}
    async setRemoteDescription(){this.connectionState='connected';this.onconnectionstatechange?.();}
    close(){this.closed=true;}
    fail(){this.connectionState='failed';this.onconnectionstatechange?.();}
   };
  });
  const tokens=[];
  await page.route('**/*',async route=>{
   const request=route.request(),url=new URL(request.url());
   if(url.pathname==='/host')return route.fulfill({contentType:'text/html',body:'<!doctype html><iframe id=media src="/media?embedded=1" allow="camera; microphone" style="width:900px;height:900px;border:0"></iframe><script>window.session=(token,account)=>document.getElementById("media").contentWindow.postMessage({type:"gs26-session",token,account,visible:true},location.origin);</script>'});
   if(url.pathname==='/media')return route.fulfill({contentType:'text/html',body:readFileSync('station_ui/pages/media.html')});
   if(url.pathname==='/assets/stay-awake.js')return route.fulfill({contentType:'text/javascript',body:readFileSync('station_ui/scripts/stay-awake.js')});
   if(station.down)return route.abort('internetdisconnected');
   if(url.pathname==='/api/live_streams')return route.fulfill({json:{can_publish_camera:true,can_manage_stream:false}});
   if(url.pathname==='/api/stage-models')return route.fulfill({json:[]});
   if(url.pathname==='/api/video/recordings')return route.fulfill({json:{recordings:[],total:0,offset:0}});
   if(url.pathname==='/api/video/publish'){station.publishes++;tokens.push(request.headers().authorization);return route.fulfill({status:201,headers:{Location:`/api/video/publish/phone/s${station.publishes}`},body:'synthetic answer'});}
   if(/^\/api\/video\/publish\/phone\/s\d+$/.test(url.pathname))return route.fulfill({status:204});
   throw Error('Unexpected request '+url.pathname);
  });
  await page.goto('http://127.0.0.1:19998/host',{waitUntil:'domcontentloaded'});
  const frame=page.frameLocator('#media');
  await page.waitForFunction(()=>document.getElementById('media').contentDocument?.readyState==='complete');
  await quiet(200);await page.evaluate(()=>window.session('ada-token','ada'));
  await frame.getByText('Connected with your dashboard session.').waitFor();
  await frame.locator('#publish-start').click();
  await frame.getByText('Sharing camera with the Ground Station',{exact:true}).waitFor();
  const media=page.frames().find(f=>f.url().includes('/media'));
  station.down=true;
  await media.evaluate(()=>window.peers.at(-1).fail());
  await frame.getByText(/^Camera connection lost\. Sharing restarts by itself/).waitFor();
  station.down=false;
  await page.evaluate(()=>window.session('bob-token','bob'));
  await frame.getByText('Connected with your dashboard session.').waitFor();
  await media.evaluate(()=>dispatchEvent(new Event('online')));
  await page.evaluate(()=>window.session('bob-token','bob'));
  await quiet(5500);
  assert.equal(station.publishes,1,'nothing restarts for another account');
  assert.deepEqual(tokens,['Bearer ada-token']);
  assert.equal(await frame.locator('#publish-preview').isVisible(),false,'the camera is off');
  assert.deepEqual(errors,[]);await context.close();
 }
 // A relaunched app (a new page) shares nothing by itself.
 {
  const context=await browser.newContext({permissions:['camera','microphone']});
  const page=await context.newPage();let publishes=0;
  await page.addInitScript(()=>{window.cameras=0;const real=navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);navigator.mediaDevices.getUserMedia=c=>{if(c.video)window.cameras++;return real(c);};});
  await page.route('**/*',route=>{const url=new URL(route.request().url());
   if(url.pathname==='/media')return route.fulfill({contentType:'text/html',body:readFileSync('station_ui/pages/media.html')});
   if(url.pathname==='/assets/stay-awake.js')return route.fulfill({contentType:'text/javascript',body:readFileSync('station_ui/scripts/stay-awake.js')});
   if(url.pathname==='/api/video/publish')publishes++;
   if(url.pathname==='/api/live_streams')return route.fulfill({json:{can_publish_camera:true,can_manage_stream:false}});
   return route.fulfill({json:url.pathname==='/api/video/recordings'?{recordings:[],total:0,offset:0}:[]});});
  await page.goto('http://127.0.0.1:19998/media',{waitUntil:'domcontentloaded'});
  await page.evaluate(async()=>{token='producer';await refresh();});
  await page.evaluate(()=>dispatchEvent(new Event('online')));await quiet(600);
  assert.equal(publishes,0);assert.equal(await page.evaluate(()=>window.cameras),0);
  await context.close();
 }
 console.log('PASS: camera restarts after a drop in the foreground with the preview open; background drop stops as before; another account restarts nothing; relaunch shares nothing');
}finally{await browser.close();}

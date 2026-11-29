// Cameras are opt-in: the Cameras & Recordings page plays only a started,
// sending camera; an off camera shows "Camera off" and Start, and nothing
// starts by opening the page. Synthetic routes only: no station or devices.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--disable-audio-output']});
try{
 const page=await browser.newPage(),errors=[],controls=[],offers=[];
 const streams=[{id:'pad',name:'Pad',live:true,running:true},{id:'side',name:'Side',live:false,running:false},{id:'tower',name:'Tower',live:false,running:true}];
 page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(()=>{
  window.peers=[];window.captures=0;
  navigator.mediaDevices.getUserMedia=async()=>{window.captures++;throw Error('Opening the page must not open a camera');};
  window.RTCPeerConnection=class{
   constructor(){this.iceGatheringState='complete';this.connectionState='new';window.peers.push(this);}
   addTransceiver(){} async createOffer(){return {type:'offer',sdp:'synthetic offer'};}
   async setLocalDescription(offer){this.localDescription=offer;}
   async setRemoteDescription(){this.connectionState='connected';this.onconnectionstatechange?.();}
   close(){this.closed=true;}
  };
 });
 await page.route('**/*',async route=>{
  const request=route.request(),url=new URL(request.url());
  const json=value=>route.fulfill({json:value});
  if(url.pathname==='/media')return route.fulfill({contentType:'text/html',body:readFileSync(process.env.GS_MEDIA_PAGE_SOURCE||'station_ui/pages/media.html')});
  if(url.pathname==='/assets/stay-awake.js')return route.fulfill({contentType:'text/javascript',body:readFileSync('station_ui/scripts/stay-awake.js')});
  if(url.pathname==='/api/live_streams')return json({can_publish_camera:true,can_manage_stream:true});
  if(url.pathname==='/api/video/streams')return json(streams);
  if(url.pathname==='/api/stage-models')return json([]);
  if(url.pathname==='/api/video/recordings')return json({recordings:[],total:0,offset:0});
  const control=url.pathname.match(/^\/api\/video\/streams\/([^/]+)\/(start|stop)$/);
  if(control){
   assert.equal(request.method(),'POST');controls.push(control[1]+':'+control[2]);
   const feed=streams.find(s=>s.id===control[1]);feed.running=control[2]==='start';
   return json({id:feed.id,running:feed.running});
  }
  const whep=url.pathname.match(/^\/api\/video\/streams\/([^/]+)\/whep$/);
  if(whep){offers.push(whep[1]);return route.fulfill({status:201,headers:{Location:`/api/video/streams/${whep[1]}/whep/s1`},body:'synthetic answer'});}
  if(/\/whep\/[^/]+$/.test(url.pathname))return route.fulfill({status:204});
  throw Error('Unexpected request '+url.pathname);
 });
 await page.goto('http://127.0.0.1:19999/media',{waitUntil:'domcontentloaded'});
 await page.evaluate(async()=>{token='manager';await refresh();});
 const card=id=>page.locator('#cameras article').filter({has:page.locator('h3',{hasText:id})});
 await card('Side').waitFor();
 for(let i=0;i<100&&!offers.length;i++)await new Promise(r=>setTimeout(r,20));
 assert.deepEqual(offers,['pad'],'only the started, sending camera plays');
 assert.equal(await card('Side').getAttribute('data-state'),'off');
 assert.match(await card('Side').locator('p[role=status]').textContent(),/Camera off/);
 assert.equal(await card('Side').locator('video').isVisible(),false,'an off camera shows a placeholder, not a player');
 assert.equal(await card('Side').locator('button.camera-toggle').textContent(),'Start camera');
 assert.equal(await card('Tower').getAttribute('data-state'),'starting');
 assert.equal(await card('Tower').locator('button.camera-toggle').textContent(),'Stop camera');
 assert.equal(await card('Pad').getAttribute('data-state'),'live');
 assert.equal(await page.evaluate(()=>window.captures),0,'Share camera does not start by itself');
 assert.equal(await page.locator('#publish-status').textContent(),'Camera off');
 // Start is explicit; the camera plays once the station reports it sending.
 await card('Side').locator('button.camera-toggle').click();
 await page.waitForFunction(()=>[...document.querySelectorAll('#cameras article')].some(a=>a.querySelector('h3').textContent==='Side'&&a.dataset.state==='starting'));
 assert.deepEqual(controls,['side:start']);
 assert.deepEqual(offers,['pad'],'a started camera that is not sending yet is not played');
 streams[1].live=true;
 await page.evaluate(async()=>{await refreshVideo();});
 for(let i=0;i<100&&offers.length<2;i++)await new Promise(r=>setTimeout(r,20));
 assert.deepEqual(offers,['pad','side']);
 // Stop releases the player and shows the placeholder again.
 await card('Pad').locator('button.camera-toggle').click();
 await page.waitForFunction(()=>[...document.querySelectorAll('#cameras article')].some(a=>a.querySelector('h3').textContent==='Pad'&&a.dataset.state==='off'));
 assert.deepEqual(controls,['side:start','pad:stop']);
 assert.equal(await page.evaluate(()=>peers[0].closed),true,'stopping a camera closes its player');
 assert.equal(await card('Pad').locator('video').isVisible(),false);
 assert.deepEqual(errors,[]);
 console.log('PASS cameras are opt-in on the Cameras & Recordings page');
}finally{await browser.close();}

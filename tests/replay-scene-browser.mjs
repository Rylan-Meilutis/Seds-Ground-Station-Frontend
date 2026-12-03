// Runs actual bundled renderer/model without a Rust build or Playwright dependency.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import {spawn} from 'node:child_process';
import assert from 'node:assert/strict';
import os from 'node:os';
const source=path.resolve('station_ui/rendering');
const html=String.raw`<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0;background:#101722;color:#eee;font:14px system-ui}gs-vehicle-viewer{height:80vh;width:100%;position:relative;display:block}#result{padding:12px;box-sizing:border-box;white-space:pre-wrap;overflow-wrap:anywhere}</style><gs-vehicle-viewer src="/vehicle.glb" aria-label="Saved flight scene"></gs-vehicle-viewer><pre id="result">Loading saved scene fixture…</pre><script type="module">
const checks={},finish=()=>{document.querySelector('#result').textContent=JSON.stringify(checks,null,2);document.body.dataset.pass=String(Object.values(checks).every(Boolean));document.body.dataset.viewport=String(innerWidth);};
try {
 await import('/vehicle-renderer.js');
 const m=document.querySelector('gs-vehicle-viewer');
 m.setAttribute('data-track',JSON.stringify({recording_id:'fixture.db',source_sender_id:'RF',upper_id:42,truncated:false,points:[{timestamp_ms:0,latitude:45,longitude:-73,altitude_m:300},{timestamp_ms:1000,latitude:45.002,longitude:-72.999,altitude_m:4000},{timestamp_ms:2000,latitude:45.004,longitude:-72.998,altitude_m:10000},{timestamp_ms:3000,latitude:45.006,longitude:-72.997,altitude_m:8000}]}));
 m.setAttribute('data-state',JSON.stringify({replay_time_seconds:2,attitude:[15,20,5],gps:[45.004,-72.998,10000],motions:[]}));
 await new Promise((resolve,reject)=>{const timer=setInterval(()=>{if(m.dataset.loaded==='true'&&m.ground&&m.lastFrame){clearInterval(timer);resolve();}},40);setTimeout(()=>{clearInterval(timer);reject(Error(m.status?.textContent||'Scene timed out'));},12000);});
 checks.sceneLoaded=!!m.model&&!!m.ground&&!!m.trajectory;
 checks.highAltitudePose=m.root.position.y>9000;
 checks.recordedPath=m.trajectory.geometry.attributes.position.count===6;checks.progressiveTrail=m.trajectory.geometry.drawRange.count===4;
 checks.followTarget=m.target.distanceTo(m.root.position)<1e-6;
 m.setAttribute('data-state',JSON.stringify({replay_time_seconds:1,replay_timestamp_ms:1000,attitude:[15,20,5],gps:[45.002,-72.999,4000],motions:[]}));await new Promise(r=>setTimeout(r,100));checks.ascentFollow=m.target.distanceTo(m.root.position)<1e-6&&m.root.position.y>3000&&m.trajectory.geometry.drawRange.count===2;
 m.setAttribute('data-state',JSON.stringify({replay_time_seconds:2,replay_timestamp_ms:2000,attitude:[15,20,5],gps:[45.004,-72.998,10000],motions:[]}));await new Promise(r=>setTimeout(r,100));
 m.cameraAction('pan-left');checks.panDetachesFollow=!m.follow&&m.target.distanceTo(m.root.position)>0;
 m.cameraAction('follow');checks.followRestoresTarget=m.follow&&m.target.distanceTo(m.root.position)<1e-6;
 const distance=m.distance;m.cameraAction('zoom-out');checks.zoom=m.distance>distance;
 m.cameraAction('rise');checks.verticalMotion=!m.follow&&m.target.y>m.root.position.y;
 m.cameraAction('overview');await new Promise(r=>setTimeout(r,100));checks.overview=m.distance>9000&&!m.follow;checks.positionMarker=m.dataset.positionMarkerVisible==='true'&&m.positionMarkerLabel.textContent==='Recorded rocket'&&m.root.scale.toArray().every(v=>v===1);
 const cameraState=()=>JSON.stringify({follow:m.follow,overview:m.overview,theta:m.theta,phi:m.phi,distance:m.distance,target:m.target.toArray(),position:m.camera.position.toArray()});
 m.cameraAction('pan-left');m.cameraAction('left');m.cameraAction('zoom-in');await new Promise(r=>setTimeout(r,100));const freeView=cameraState();
 const growingTrack=JSON.parse(m.getAttribute('data-track'));growingTrack.upper_id++;growingTrack.points.push({timestamp_ms:4000,latitude:45.008,longitude:-72.996,altitude_m:6000});m.setAttribute('data-track',JSON.stringify(growingTrack));await new Promise(r=>setTimeout(r,100));checks.compatibleGrowthPreservesFreeCamera=cameraState()===freeView;
 growingTrack.source_sender_id='FC';m.setAttribute('data-track',JSON.stringify(growingTrack));await new Promise(r=>setTimeout(r,100));checks.changedGpsSourceResetsCamera=m.follow&&m.theta===.6&&m.target.distanceTo(m.root.position)<1e-6;
 m.cameraAction('pan-left');growingTrack.upper_id++;growingTrack.points[0].latitude=44;m.setAttribute('data-track',JSON.stringify(growingTrack));await new Promise(r=>setTimeout(r,100));checks.changedOriginResetsCamera=m.follow&&m.origin[0]===44&&m.target.distanceTo(m.root.position)<1e-6;
 m.cameraAction('reset');await new Promise(r=>setTimeout(r,100));checks.reset=m.follow&&m.distance===m.modelDistance&&m.dataset.positionMarkerVisible==='false';
 m.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft',bubbles:true,cancelable:true}));checks.keyboard=Math.abs(m.theta-.45)<1e-6;
 m.setAttribute('data-state',JSON.stringify({replay_time_seconds:2,attitude:[15,20,5],gps:null,motions:[]}));await new Promise(r=>setTimeout(r,150));checks.markerHiddenWithoutSavedGps=m.dataset.positionMarkerVisible==='false';checks.referenceAttitudeWithoutGps=m.root.visible&&!m.ground.visible&&!m.trajectory.visible&&m.root.position.length()===0&&m.dataset.positionAvailable==='false'&&m.status.textContent.includes('Reference attitude mode');
 m.setAttribute('data-state',JSON.stringify({replay_time_seconds:2,attitude:[15,20,5],gps:[45.004,-72.998,10000],motions:[]}));await new Promise(r=>setTimeout(r,150));checks.restoredPosition=m.root.visible;
 m.renderer.render(m.scene,m.camera);const canvas=m.renderer.domElement,gl=m.renderer.getContext?.();let pixels;
 if(gl){pixels=new Uint8Array(canvas.width*canvas.height*4);gl.readPixels(0,0,canvas.width,canvas.height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);}else pixels=m.renderer.context.getImageData(0,0,canvas.width,canvas.height).data;
 let groundPixels=0,skyPixels=0;for(let i=0;i<pixels.length;i+=4){const r=pixels[i],g=pixels[i+1],b=pixels[i+2];if(g>r+5&&g>b+3)groundPixels++;if(b>g+10&&g>r+10)skyPixels++;}
 checks.visibleGroundAndSky=groundPixels>20&&skyPixels>20;
 const savedTrack=m.getAttribute('data-track');
 m.setAttribute('data-track','null');m.setAttribute('data-state',JSON.stringify({replay_time_seconds:2,attitude:[15,20,5],gps:null,motions:[]}));await new Promise(r=>setTimeout(r,150));
 checks.attitudeWithoutAnyGpsTrack=m.root.visible&&!m.origin&&!m.ground&&m.root.position.length()===0&&Math.abs(m.root.rotation.x-15*Math.PI/180)<1e-6&&m.status.textContent.includes('Reference attitude mode');
 m.setAttribute('data-track',savedTrack);m.setAttribute('data-state',JSON.stringify({replay_time_seconds:2,attitude:[15,20,5],gps:[45.004,-72.998,10000],motions:[]}));await new Promise(r=>setTimeout(r,150));
 const savedFlightPosition=m.root.position.clone();
 const visual={replay_time_seconds:2,attitude:[15,20,5],gps:[45.004,-72.998,10000],motions:[],replay_scene:'test_fire',visual_valves:[{label:'Saved pilot',value:1},{label:'Saved dump',value:null}],visual_components:[{kind:'tank',label:'Pressure alone',unit:'psi',min:0,max:1000,value:500,binding:{data_type:'OX_TANK_PRESSURE'}}]};
 m.setAttribute('data-state',JSON.stringify(visual));await new Promise(r=>setTimeout(r,150));
 checks.illustrativeStand=!!m.replayAssembly&&m.model.name==='ReplayMotorStand'&&!!m.model.getObjectByName('HorizontalMotor')&&m.root.position.length()===0;
 checks.savedValveStates=m.replayAssembly.valves[0].part.userData.state==='open'&&m.replayAssembly.valves[1].part.userData.state==='unknown';
 checks.pressureNotLiquid=!m.replayAssembly.tanks[0].fluid.visible&&m.replayAssembly.tanks[0].unknown.visible;
 visual.replay_scene='flight';m.setAttribute('data-state',JSON.stringify(visual));await new Promise(r=>setTimeout(r,150));
 checks.illustrativeFlight=m.model.name==='ReplayFlightVehicle'&&!!m.model.getObjectByName('Nose')&&savedFlightPosition.length()>0&&m.root.position.distanceTo(savedFlightPosition)<1e-6;
 // Flight state from the saved phase: plume in powered ascent, the drogue under canopy.
 visual.phase='Ascent';m.setAttribute('data-state',JSON.stringify(visual));await new Promise(r=>setTimeout(r,150));
 checks.plumeInAscent=m.dataset.flightPhase==='boost'&&m.model.getObjectByName('motor-flame').visible&&!m.model.getObjectByName('main-parachute').visible;
 visual.phase='Descent';m.setAttribute('data-state',JSON.stringify(visual));await new Promise(r=>setTimeout(r,150));
 checks.noPlumeInDescent=m.dataset.flightPhase==='drogue'&&!m.model.getObjectByName('motor-flame').visible&&!m.model.getObjectByName('main-parachute').visible;
 // The generic rocket has only a main chute (the geometry's recovery list).
 visual.phase='Reefing';m.setAttribute('data-state',JSON.stringify(visual));await new Promise(r=>setTimeout(r,150));checks.mainUnderCanopy=m.dataset.flightPhase==='main'&&m.model.getObjectByName('main-parachute').visible;
 // A predicted plan overlay: dashed, lighter tracks and the landing ellipse.
 const ring=Array.from({length:24},(_,i)=>[45.003+.002*Math.cos(i/24*Math.PI*2),-72.997+.003*Math.sin(i/24*Math.PI*2)]);
 m.setAttribute('data-overlays',JSON.stringify([{id:'flight_plan:t',kind:'flight_plan',label:'Predicted: test',predicted:true,tracks:[{id:'boost',phase:'boost',style:'predicted',points:[[44,-73,300],[44.002,-72.999,5000],[44.004,-72.998,9500]]}],markers:[{id:'landing',kind:'landing',label:'Predicted landing',lat_deg:45.003,lon_deg:-72.997,alt_msl_m:300}],areas:[{id:'e',kind:'landing_ellipse',polygon:ring}]}]));
 await new Promise(r=>setTimeout(r,200));
 checks.overlaysDrawn=m.dataset.overlays==='2'&&m.overlayGroup.children.some(n=>n.name==='OverlayTrack'&&n.material.isLineDashedMaterial&&n.material.opacity===.55)&&m.overlayGroup.children.some(n=>n.name==='OverlayAreaFill');
 for(const mode of ['chase','pad','top']){m.cameraAction(mode);await new Promise(r=>setTimeout(r,80));checks['camera_'+mode]=m.dataset.cameraMode===mode;}
 m.cameraAction('orbit');checks.camera_orbit=m.dataset.cameraMode==='free';m.cameraAction('follow');checks.camera_follow=m.dataset.cameraMode==='follow';
 m.setAttribute('data-overlays','[]');await new Promise(r=>setTimeout(r,150));checks.overlaysCleared=!m.overlayGroup;delete visual.phase;
 visual.replay_scene='configured';m.setAttribute('data-state',JSON.stringify(visual));
 await new Promise((resolve,reject)=>{const timer=setInterval(()=>{if(m.model&&!m.replayAssembly){clearInterval(timer);resolve();}},25);setTimeout(()=>{clearInterval(timer);reject(Error('Configured GLB did not restore'));},10000);});
 checks.configuredModelRestored=!!m.model&&!m.replayAssembly;
 checks.noOverflow=document.documentElement.scrollWidth<=innerWidth;document.body.dataset.renderer=m.software?'canvas':'webgl';
 finish();
}catch(error){checks.error=error.message;document.body.dataset.pass='false';document.querySelector('#result').textContent=JSON.stringify(checks);}
</script>
`;
const server=http.createServer((req,res)=>{
 const pathname=new URL(req.url,'http://localhost').pathname;
 if(pathname==='/'){res.setHeader('Content-Type','text/html; charset=utf-8');res.end(html);return;}
 const file=pathname==='/vehicle.glb'?path.join(source,'models/vehicle.glb'):path.resolve(source,'three',pathname.slice(1));
 if(!file.startsWith(source+path.sep)||!fs.existsSync(file)){res.statusCode=404;res.end();return;}
 res.setHeader('Content-Type',file.endsWith('.js')?'text/javascript':'model/gltf-binary');res.end(fs.readFileSync(file));
});
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const profile=fs.mkdtempSync(path.join(os.tmpdir(),'gs-replay-scene-'));
const chrome=spawn(process.env.CHROME_BINARY||'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',['--headless','--no-sandbox','--no-first-run','--disable-background-networking','--disable-component-update','--disable-sync','--disable-extensions',...(process.env.GS_REPLAY_WEBGL==='1'?['--use-gl=angle','--use-angle=swiftshader','--ignore-gpu-blocklist','--enable-webgl','--enable-unsafe-swiftshader']:[]),'--remote-debugging-port=0','--remote-allow-origins=*','--user-data-dir='+profile,'about:blank'],{stdio:['ignore','ignore','pipe']});
let stderr='';chrome.stderr.on('data',d=>stderr=(stderr+d).slice(-65536));let ws;let next=0;const pending=new Map(),events=[];
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
try{
 for(let i=0;i<100&&!fs.existsSync(profile+'/DevToolsActivePort');i++)await sleep(100);
 if(!fs.existsSync(profile+'/DevToolsActivePort'))throw Error('Chrome did not start: '+stderr.slice(-1000));
 const port=fs.readFileSync(profile+'/DevToolsActivePort','utf8').split('\n')[0];
 const targets=await(await fetch(`http://127.0.0.1:${port}/json/list`)).json();
 ws=new WebSocket(targets.find(t=>t.type==='page').webSocketDebuggerUrl);await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
 ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.id){const {resolve,reject}=pending.get(m.id)||{};pending.delete(m.id);m.error?reject?.(Error(JSON.stringify(m.error))):resolve?.(m.result);}else events.push(m);};
 const call=(method,params={})=>new Promise((resolve,reject)=>{const id=++next;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});
 await call('Runtime.enable');await call('Page.enable');
 for(const width of [1280,390,320]){
  await call('Emulation.setDeviceMetricsOverride',{width,height:900,deviceScaleFactor:1,mobile:width<500});
  await call('Page.navigate',{url:`http://127.0.0.1:${server.address().port}/`});
  let result;
  for(let i=0;i<160;i++){await sleep(100);result=await call('Runtime.evaluate',{expression:'JSON.stringify({pass:document.body?.dataset.pass,width:innerWidth,renderer:document.body?.dataset.renderer,result:document.querySelector("#result")?.textContent})',returnByValue:true});if(JSON.parse(result.result.value).pass!==undefined)break;}
  const status=JSON.parse(result.result.value);console.log(JSON.stringify(status,null,2));
  if(process.env.GS_REPLAY_SCREENSHOT_DIR){const screenshot=await call('Page.captureScreenshot',{format:'png'});fs.writeFileSync(path.join(process.env.GS_REPLAY_SCREENSHOT_DIR,`replay-scene-cdp-${width}.png`),Buffer.from(screenshot.data,'base64'));}
  if(status.pass!=='true'){console.log('Runtime errors:',JSON.stringify(events.filter(e=>e.method==='Runtime.exceptionThrown')));throw Error('Scene failed');}
  assert.equal(status.width,width,'actual viewport width');if(process.env.GS_REPLAY_WEBGL==='1')assert.equal(status.renderer,'webgl','Explicit SwiftShader run must exercise WebGL');
  const value=expression=>call('Runtime.evaluate',{expression,returnByValue:true}).then(r=>r.result.value);
  // Follow is the default; a drag pans into a free view (the 3D map's gestures), the follow button returns.
  const viewer='document.querySelector("gs-vehicle-viewer")',camera=`JSON.stringify((v=>({follow:v.follow,mode:v.dataset.cameraMode,button:v.querySelector(".gs26-scene-follow")?.dataset.mode,target:v.target.toArray(),theta:v.theta}))(${viewer}))`;
  await value(`${viewer}.cameraAction("follow")`);await sleep(100);
  const before=JSON.parse(await value(camera));assert.equal(before.follow,true);assert.equal(before.button,'follow','the follow button shows following');
  await call('Input.dispatchMouseEvent',{type:'mousePressed',x:100,y:200,button:'left',clickCount:1});
  await call('Input.dispatchMouseEvent',{type:'mouseMoved',x:145,y:220,button:'left',buttons:1});
  await call('Input.dispatchMouseEvent',{type:'mouseReleased',x:145,y:220,button:'left',clickCount:1});await sleep(150);
  const dragged=JSON.parse(await value(camera));
  assert.equal(dragged.follow,false,'a real pointer drag leaves following');assert.equal(dragged.mode,'free');assert.equal(dragged.button,'idle','the follow button shows the free view');
  assert.notDeepEqual(dragged.target,before.target,'the drag pans the free view');assert.equal(dragged.theta,before.theta,'a pan does not turn');
  await value(`${viewer}.querySelector(".gs26-scene-follow").click()`);await sleep(100);
  assert.equal(JSON.parse(await value(camera)).follow,true,'the follow button returns to following');
  if(width<500){
   const distance=await value('document.querySelector("gs-vehicle-viewer").distance');
   await call('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:100,y:220},{x:220,y:220}]});
   await call('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:80,y:230},{x:240,y:230}]});
   await call('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
   assert.notEqual(await value('document.querySelector("gs-vehicle-viewer").distance'),distance,'twofingerpinchchangesview');
   assert.equal(await value('document.querySelector("gs-vehicle-viewer").follow'),true,'a pinch keeps following the rocket');
  }

 }
 console.log('PASS isolated actual renderer at desktop/mobile widths');
}catch(error){console.log('Chrome log:',stderr.slice(-2000));throw error;}
finally{ws?.close();chrome.kill('SIGTERM');await new Promise(r=>server.close(r));await Promise.race([new Promise(r=>chrome.once('exit',r)),sleep(3000)]);fs.rmSync(profile,{recursive:true,force:true});}

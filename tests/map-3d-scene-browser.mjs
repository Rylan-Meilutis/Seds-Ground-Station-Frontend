// The 3D map shows its scene whatever ground the station has, and the 2D <-> 3D switch only changes
// the perspective. With no terrain and no imagery from the station (plain flat ground) and no 2D view,
// the camera fits the scene: the track and the plan are drawn and in front of it. A handed-over view is
// kept as it is, near the scene or a continent away (no reframing, no zoom-out): 2D -> 3D -> 2D keeps
// the centre, the scale and the bearing; only the locate button frames. The rocket glyph points along
// the station's vehicle attitude, steady while the rocket stands still, and along its track without one.
// Synthetic data and the backend contract fixtures only (no station, no network).
// CHROME_BINARY selects Chrome.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import os from 'node:os';
import {spawn} from 'node:child_process';

const three = path.resolve('station_ui/rendering/three');
const trajectory = JSON.parse(fs.readFileSync(path.resolve('tests/fixtures/backend-contract/replay-trajectory/flight.json'), 'utf8'));
const pad = trajectory.points[0], lat = pad.latitude, lon = pad.longitude, alt = pad.altitude_m;
const overlays = [
  {id: 'flight_plan:fp-1', kind: 'flight_plan', label: 'Predicted: plan', predicted: true,
    tracks: [{id: 'boost', phase: 'boost', style: 'predicted', points: [[lat, lon, alt], [lat + .004, lon + .0015, alt + 3000]]}, {id: 'drogue', phase: 'drogue', style: 'predicted', points: [[lat + .004, lon + .0015, alt + 3000], [lat + .0012, lon + .0135, alt]]}],
    markers: [{id: 'landing', kind: 'landing', label: 'Predicted landing', lat_deg: lat + .0012, lon_deg: lon + .0135, alt_msl_m: alt}]},
  {id: 'predicted_path', kind: 'prediction', label: 'Predicted path', predicted: true, provider: 'predicted_path',
    tracks: [{id: 'p', phase: 'coast', style: 'predicted', points: [[lat + .001, lon, alt + 1000], [lat + .003, lon + .004, alt + 2500]]}]},
];
const html = String.raw`<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0;background:#101722}#card{position:relative;height:600px;width:100%}</style>
<div id="card"><div id="ground-map"></div><div id="gs26-map-3d" style="display:none;position:absolute;inset:0"></div></div><pre id="result">Loading…</pre>
<script type="module">
const checks={},wait=(f,ms=15000)=>new Promise((res,rej)=>{const t0=performance.now(),i=setInterval(()=>{let v;try{v=f();}catch{}if(v){clearInterval(i);res(v);}else if(performance.now()-t0>ms){clearInterval(i);rej(Error('timeout: '+f));}},40);});
try{
 const m=await import('/map-3d.js');
 const el=document.getElementById('gs26-map-3d'),map2d=document.getElementById('ground-map');
 // No 2D view yet: the camera fits the scene.
 window.getGroundMapViewState=()=>null;
 window.__gs26_map_overlays=${JSON.stringify(overlays)};window.__gs26_flight_track=${JSON.stringify(trajectory)};
 // No terrain and no imagery from the station.
 let view=m.setMapViewMode(el,'3d',{map2d,fetchTile:async()=>null});
 view.setTerrain({available:false,reason:'no DEM'},{dem:{available:false},imagery:{available:false}});
 const host=el.querySelector('.gs26-map3d');
 await wait(()=>host.dataset.terrainSource==='generic'&&Number(host.dataset.rendered)>0);
 checks.flatGround=view.heightAt(0,0)===0&&view.terrain.source==='generic';
 const inView=o=>{view.placeCamera();const g=o.geometry.getAttribute('position'),v=new view.target.constructor();let n=0;
  for(let i=0;i<g.count;i++){v.fromBufferAttribute(g,i);o.localToWorld(v);v.project(view.camera);if(Math.abs(v.x)<=1&&Math.abs(v.y)<=1&&v.z<1)n++;}return n;};
 const lines=g=>g.children.filter(c=>c.isLine);
 checks.cameraAtScene=m.viewInReach([view.target.x,0,view.target.z])&&Math.hypot(view.target.x,view.target.z)<10000&&view.distance<120000;
 checks.trackInView=view.trackGroup.visible&&lines(view.trackGroup).filter(l=>l.name.startsWith('track-')).length>=4&&lines(view.trackGroup).every(l=>!l.name.startsWith('track-')||inView(l)>0);
 const plan=view.overlayGroup.children.filter(c=>c.name==='overlay-track-flight_plan'),predicted=view.overlayGroup.children.filter(c=>c.name==='overlay-track-prediction');
 checks.planInView=plan.length===2&&plan.every(l=>inView(l)>=2);
 checks.predictedInView=predicted.length===1&&inView(predicted[0])>=2;
 checks.landingMarker=!!view.overlayGroup.getObjectByName('overlay-marker-landing');
 // The rocket glyph: along the station's attitude, steady while nothing moves; along its track without one.
 const angle=()=>{view.render();return Number(host.querySelector('.gs26-map3d-rocket').dataset.angle);};
 const trackAngle=angle();
 // The nose 60 degrees off vertical towards the east, then the west (ENU: a turn about +y, north).
 const lean=d=>{const h=d*Math.PI/360;window.__gs26_rocket_attitude={q:[Math.cos(h),0,Math.sin(h),0],heading_deg:d>0?90:270,tilt_deg:Math.abs(d)};window.dispatchEvent(new CustomEvent('gs26-rocket-attitude'));};
 lean(60);
 const steady=[angle(),angle(),angle()];
 checks.attitudeSteady=steady.every(a=>Number.isFinite(a)&&a===steady[0]);
 const nose=m.attitudeNose(view.rocketAttitude);
 checks.attitudeNoseEast=Math.abs(nose[0]-Math.sin(Math.PI/3))<1e-6&&Math.abs(nose[1]-0.5)<1e-6&&Math.abs(nose[2])<1e-6;
 checks.attitudeEastRight=steady[0]>20&&steady[0]<160;
 lean(-60);
 checks.attitudeWestLeft=angle()<-20&&angle()>-160;
 window.__gs26_rocket_attitude=null;window.dispatchEvent(new CustomEvent('gs26-rocket-attitude'));
 checks.noAttitudeTrackCourse=angle()===trackAngle;
 // A view near the scene is kept: the same centre as the 2D map's.
 view.setViewState({lat:${lat + 0.02},lon:${lon - 0.03},zoom:13,bearing:30,follow:'idle'});
 const near=view.local(${lat + 0.02},${lon - 0.03},view.origin[2]);
 checks.nearViewKept=Math.hypot(view.target.x-near[0],view.target.z-near[2])<1&&Math.abs(view.bearing-30)<1e-6;
 // A far one (the 2D map a continent away) is kept too: the switch never reframes.
 // The scene's origin moves under it (a flat frame does not reach a continent).
 const FAR={lat:43.0,lon:-78.8,zoom:10,bearing:20,pitch:0,follow:'idle'};
 view.setViewState(FAR);
 await wait(()=>!view.pendingView&&view.viewOrigin);
 const farNow=view.viewState();
 checks.farViewKept=Math.hypot((farNow.lat-FAR.lat)*111320,(farNow.lon-FAR.lon)*111320*Math.cos(FAR.lat*Math.PI/180))<5&&Math.abs(farNow.zoom-FAR.zoom)<0.02&&Math.abs(view.bearing-20)<1e-6;
 // The switch itself: 2D -> 3D -> 2D keeps the centre, the scale and the bearing.
 let back=null;window.applyGroundMapViewState=s=>{back=s;return true;};
 const close=(a,b)=>Math.hypot((a.lat-b.lat)*111320,(a.lon-b.lon)*111320*Math.cos(a.lat*Math.PI/180))<5&&Math.abs(a.zoom-b.zoom)<0.02&&Math.abs(((a.bearing-b.bearing+540)%360)-180)<0.5;
 for(const start of [FAR,{lat:${lat + 0.01},lon:${lon + 0.01},zoom:14.5,bearing:300,pitch:0,follow:'idle'}]){
  m.setMapViewMode(el,'2d',{map2d});
  window.getGroundMapViewState=()=>start;
  view=m.setMapViewMode(el,'3d',{map2d,fetchTile:async()=>null});
  view.setTerrain({available:false,reason:'no DEM'},{dem:{available:false},imagery:{available:false}});
  await wait(()=>view.origin&&view.cameraPlaced&&!view.pendingView);
  const in3d=view.viewState();
  m.setMapViewMode(el,'2d',{map2d});
  checks['toggleKeeps'+(start===FAR?'Far':'Near')]=close(in3d,start)&&!!back&&close(back,start);
 }
 // The locate button keeps its own framing: it goes to the viewer.
 window.getGroundMapViewState=()=>FAR;
 view=m.setMapViewMode(el,'3d',{map2d,fetchTile:async()=>null});
 view.setTerrain({available:false,reason:'no DEM'},{dem:{available:false},imagery:{available:false}});
 await wait(()=>view.origin&&view.cameraPlaced&&!view.pendingView);
 window.__gs26_user_lat=${lat - 0.01};window.__gs26_user_lon=${lon};window.dispatchEvent(new CustomEvent('gs26-map-markers'));
 const farDistance=view.distance;
 view.onLocate();
 // Back to the scene's own origin (the pad) and on the viewer.
 await wait(()=>!view.viewOrigin&&view.origin&&Math.abs(view.origin[0]-${lat})<0.05&&!view.pendingView);view.render();
 const u=view.userPosition();
 checks.locateFrames=view.follow!=='idle'&&!!u&&Math.hypot(view.target.x-u[0],view.target.z-u[2])<5&&view.distance<farDistance;
 checks.reach=m.viewInReach([0,0,m.VIEW_REACH_M])&&!m.viewInReach([m.VIEW_REACH_M+1,0,0])&&!m.viewInReach(null);
}catch(e){checks.error=String(e&&e.stack||e);}
document.querySelector('#result').textContent=JSON.stringify(checks,null,1);document.body.dataset.pass=String(!checks.error&&Object.values(checks).every(v=>v===true));
</script>`;

const server = http.createServer((req, res) => {
  const pathname = new URL(req.url, 'http://localhost').pathname;
  if (pathname === '/') {res.setHeader('Content-Type', 'text/html; charset=utf-8');res.end(html);return;}
  const file = path.resolve(three, pathname.slice(1));
  if (!file.startsWith(three + path.sep) || !fs.existsSync(file)) {res.statusCode = 404;res.end();return;}
  res.setHeader('Content-Type', 'text/javascript');res.end(fs.readFileSync(file));
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'gs-map3d-scene-'));
const chrome = spawn(process.env.CHROME_BINARY || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', ['--headless', '--no-sandbox', '--no-first-run', '--disable-background-networking', '--disable-component-update', '--disable-sync', '--disable-extensions',
  '--use-gl=angle', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl', '--enable-unsafe-swiftshader', '--remote-debugging-port=0', '--remote-allow-origins=*', '--user-data-dir=' + profile, 'about:blank'], {stdio: ['ignore', 'ignore', 'pipe']});
let stderr = '';chrome.stderr.on('data', d => stderr = (stderr + d).slice(-65536));
let ws, next = 0;const pending = new Map(), events = [];
const sleep = ms => new Promise(r => setTimeout(r, ms));
try {
  for (let i = 0; i < 100 && !fs.existsSync(profile + '/DevToolsActivePort'); i++) await sleep(100);
  if (!fs.existsSync(profile + '/DevToolsActivePort')) throw Error('Chrome did not start: ' + stderr.slice(-1000));
  const port = fs.readFileSync(profile + '/DevToolsActivePort', 'utf8').split('\n')[0];
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  ws = new WebSocket(targets.find(t => t.type === 'page').webSocketDebuggerUrl);await new Promise((r, j) => {ws.onopen = r;ws.onerror = j;});
  ws.onmessage = e => {const m = JSON.parse(e.data);if (m.id) {const {resolve, reject} = pending.get(m.id) || {};pending.delete(m.id);m.error ? reject?.(Error(JSON.stringify(m.error))) : resolve?.(m.result);} else events.push(m);};
  const call = (method, params = {}) => new Promise((resolve, reject) => {const id = ++next;pending.set(id, {resolve, reject});ws.send(JSON.stringify({id, method, params}));});
  const value = expression => call('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true}).then(r => r.result.value);
  await call('Runtime.enable');await call('Page.enable');
  for (const width of [1280, 390]) {
    await call('Emulation.setDeviceMetricsOverride', {width, height: 860, deviceScaleFactor: 1, mobile: width < 500});
    await call('Page.navigate', {url: `http://127.0.0.1:${server.address().port}/`});
    let status;
    for (let i = 0; i < 300; i++) {await sleep(100);status = JSON.parse(await value('JSON.stringify({pass:document.body?.dataset.pass,result:document.querySelector("#result")?.textContent})'));if (status.pass !== undefined) break;}
    console.log(`width ${width}:`, status.result);
    if (status.pass !== 'true') {console.log('Runtime errors:', JSON.stringify(events.filter(e => e.method === 'Runtime.exceptionThrown')).slice(0, 4000));throw Error('3D map scene checks failed');}
  }
  console.log('PASS the 3D map fits its scene without a 2D view and draws the track, the plan and the prediction on flat ground; the 2D <-> 3D switch keeps the view near or far, locate frames, and the rocket glyph follows the attitude');
} catch (error) {console.log('Chrome log:', stderr.slice(-2000));throw error;}
finally {ws?.close();chrome.kill('SIGTERM');await new Promise(r => server.close(r));await Promise.race([new Promise(r => chrome.once('exit', r)), sleep(3000)]);fs.rmSync(profile, {recursive: true, force: true});}

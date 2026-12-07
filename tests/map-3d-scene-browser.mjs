// The 3D map shows its scene wherever the 2D map was and whatever ground the station has: a 2D view
// a continent away (the station's default view, map_config, while the rocket is elsewhere) used to
// put the 3D camera there, so the flight plan, the predicted path and the actual path were drawn
// but never in view. Here, with no terrain and no imagery from the station (plain flat ground), the
// track and the plan are drawn and in front of the camera; a view near the scene is kept as handed
// over. Synthetic data and the backend contract fixtures only (no station, no network).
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
 // The 2D map at the station's default view, about 2000 km from the pad.
 window.getGroundMapViewState=()=>({lat:43.0,lon:-78.8,zoom:7,bearing:0,pitch:0,follow:'idle'});
 window.__gs26_map_overlays=${JSON.stringify(overlays)};window.__gs26_flight_track=${JSON.stringify(trajectory)};
 // No terrain and no imagery from the station.
 const view=m.setMapViewMode(el,'3d',{map2d,fetchTile:async()=>null});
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
 // A view near the scene is kept: the same centre as the 2D map's.
 view.setViewState({lat:${lat + 0.02},lon:${lon - 0.03},zoom:13,bearing:30,follow:'idle'});
 const near=view.local(${lat + 0.02},${lon - 0.03},view.origin[2]);
 checks.nearViewKept=Math.hypot(view.target.x-near[0],view.target.z-near[2])<1&&Math.abs(view.bearing-30)<1e-6;
 // A far one again (the 2D map moved a continent away): the camera fits the scene.
 view.setViewState({lat:43.0,lon:-78.8,zoom:7,bearing:0,follow:'idle'});
 checks.farViewFitsScene=Math.hypot(view.target.x,view.target.z)<10000&&plan.every(l=>inView(l)>=2);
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
  console.log('PASS the 3D map fits its scene when the 2D view is a continent away, draws the track, the plan and the prediction in view on flat ground without terrain or imagery, and keeps a nearby 2D view');
} catch (error) {console.log('Chrome log:', stderr.slice(-2000));throw error;}
finally {ws?.close();chrome.kill('SIGTERM');await new Promise(r => server.close(r));await Promise.race([new Promise(r => chrome.once('exit', r)), sleep(3000)]);fs.rmSync(profile, {recursive: true, force: true});}

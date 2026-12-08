// Centred on the viewer, the 3D map shows the rocket and the stations near them (map feedback
// 2026-12-08, iPhone: the view on the user at Cooke Hall showed no rocket, pad, GS or RRLS with
// the pad 0.3 mi away at Furnas Hall). Starting to follow the viewer zooms out (never in) until
// what is within NEARBY_FRAME_M is on screen, once; a station far away does not pull the view out,
// and a zoom by hand is kept. Synthetic positions on flat ground only (no station, no network).
// CHROME_BINARY selects Chrome.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import os from 'node:os';
import {spawn} from 'node:child_process';

const three = path.resolve('station_ui/rendering/three');
const PAD = [43.0019255, -78.7870684], USER = [42.9999829, -78.7915133];
const stations = [{role: 'pad', lat: PAD[0], lon: PAD[1], live: false}, {role: 'gs', lat: PAD[0] - 0.0002, lon: PAD[1] + 0.0003, live: true}, {role: 'rrls', lat: PAD[0] + 0.0004, lon: PAD[1] - 0.0005, live: false}];
const html = String.raw`<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0;background:#101722}#card{position:relative;height:740px;width:100%}</style>
<div id="card"><div id="ground-map"></div><div id="gs26-map-3d" style="display:none;position:absolute;inset:0"></div></div><pre id="result">Loading…</pre>
<script type="module">
const checks={},wait=(f,ms=15000)=>new Promise((res,rej)=>{const t0=performance.now(),i=setInterval(()=>{let v;try{v=f();}catch{}if(v){clearInterval(i);res(v);}else if(performance.now()-t0>ms){clearInterval(i);rej(Error('timeout: '+f));}},40);});
try{
 const m=await import('/map-3d.js');
 const el=document.getElementById('gs26-map-3d'),map2d=document.getElementById('ground-map');
 window.__gs26_user_lat=${USER[0]};window.__gs26_user_lon=${USER[1]};window.__gs26_rocket_lat=${PAD[0]};window.__gs26_rocket_lon=${PAD[1]};
 window.__gs26_pending_stations=${JSON.stringify(stations)};
 // The 2D map following the viewer at street zoom.
 window.getGroundMapViewState=()=>({lat:${USER[0]},lon:${USER[1]},zoom:16.5,bearing:0,pitch:50,follow:'follow'});
 const view=m.setMapViewMode(el,'3d',{map2d,fetchTile:async()=>null});
 view.setOrigin([${PAD[0]},${PAD[1]},180]);
 view.setTerrain({available:false,reason:'no DEM'},{dem:{available:false},imagery:{available:false},check:{lat_deg:${PAD[0]},lon_deg:${PAD[1]}}});
 view.setPositions();
 // 3D opened from a 2D map that follows keeps its scale; the locate button (following starts in 3D) frames what is near.
 const handed=view.distance;view.render();checks.handoffScaleKept=Math.abs(view.distance-handed)<1e-6;
 view.setFollowMode('idle');view.setFollowMode('follow');
 const host=el.querySelector('.gs26-map3d');
 await wait(()=>host.dataset.terrainSource==='generic'&&Number(host.dataset.rendered)>0&&view.stationStands?.length>=3);
 await wait(()=>{view.render();return view.frameNearbyPending===false;});
 const r=host.getBoundingClientRect();
 const onScreen=e=>{if(!e||e.style.display==='none')return false;const b=e.getBoundingClientRect();return b.width>0&&b.left>=r.left-1&&b.right<=r.right+1&&b.top>=r.top-1&&b.bottom<=r.bottom+1;};
 const projected=p=>{const v=p.clone().project(view.camera);return v.z<1&&Math.abs(v.x)<=1&&Math.abs(v.y)<=1;};
 view.render();
 checks.following=view.follow==='follow'&&Math.hypot(view.target.x-view.userPosition()[0],view.target.z-view.userPosition()[2])<1;
 checks.modelsInView=view.stationStands.every(s=>projected(s.group.position));
 checks.rocketShown=onScreen(view.rocketEl);
 const badges=[...host.querySelectorAll('.gs26-map3d-station')].filter(onScreen);
 const named=badges.flatMap(b=>[...b.querySelectorAll('span')].map(s=>s.textContent));
 checks.badgesShown=['Pad','GS','RRLS'].every(n=>named.includes(n));
 checks.zoomedOutOnly=view.distance>=m.distanceForZoom?.(16.5,${USER[0]},740,view.camera.fov)-1;
 // A zoom by hand afterwards is kept (no framing again on the next frames).
 view.zoomBy(0.5);const kept=view.distance;view.render();view.render();checks.handZoomKept=Math.abs(view.distance-kept)<1e-6;
 // A station 20 km away does not pull the view out when following starts again.
 window.__gs26_pending_stations=[{role:'rrls',lat:${PAD[0] + 0.18},lon:${PAD[1]},live:false}];window.dispatchEvent(new CustomEvent('gs26-map-stations'));
 await wait(()=>view.stationStands?.length===2);
 view.setFollowMode('idle');view.distance=900;view.setFollowMode('follow');view.render();view.render();
 checks.farIgnored=Math.abs(view.distance-900)<1e-6||view.distance<=m.NEARBY_FRAME_M*3;
 checks.nearbyConstant=m.NEARBY_FRAME_M>=3000;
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
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'gs-map3d-nearby-'));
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
  for (const width of [390, 1280]) {
    await call('Emulation.setDeviceMetricsOverride', {width, height: 900, deviceScaleFactor: 1, mobile: width < 500});
    await call('Page.navigate', {url: `http://127.0.0.1:${server.address().port}/`});
    let status;
    for (let i = 0; i < 300; i++) {await sleep(100);status = JSON.parse(await value('JSON.stringify({pass:document.body?.dataset.pass,result:document.querySelector("#result")?.textContent})'));if (status.pass !== undefined) break;}
    console.log(`width ${width}:`, status.result);
    if (status.pass !== 'true') {console.log('Runtime errors:', JSON.stringify(events.filter(e => e.method === 'Runtime.exceptionThrown')).slice(0, 4000));throw Error('3D map nearby markers checks failed');}
  }
  console.log('PASS centred on the viewer, the 3D map brings the rocket, pad, GS and RRLS within a few km on screen (zooming out only, once); a hand zoom is kept, a far station ignored');
} catch (error) {console.log('Chrome log:', stderr.slice(-2000));throw error;}
finally {ws?.close();chrome.kill('SIGTERM');await new Promise(r => server.close(r));await Promise.race([new Promise(r => chrome.once('exit', r)), sleep(3000)]);fs.rmSync(profile, {recursive: true, force: true});}

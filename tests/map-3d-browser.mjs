// The map tab's 2D/3D switch in a real browser: 2D by default, 3D mounts the actual map-3d.js
// over the 2D map with terrain, the nominal 10k flight coloured by phase, a mock MapOverlay set,
// the stations and the legend; the map's gestures work (mouse, and real touches at phone width);
// switching back restores 2D. Synthetic data and the backend contract fixtures only (no station,
// no network). CHROME_BINARY selects Chrome.
//   GS_MAP3D_HEIGHTMAP=path  use another heightmap document (for example real DEM, for screenshots)
//   GS_MAP3D_SCREENSHOT_DIR=dir  save a screenshot per viewport width
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import os from 'node:os';
import {spawn} from 'node:child_process';
import assert from 'node:assert/strict';

const three = path.resolve('station_ui/rendering/three');
const fixture = name => fs.readFileSync(path.resolve('tests/fixtures/backend-contract', name + '.json'), 'utf8');
const trajectory = JSON.parse(fixture('replay-trajectory/flight'));
const pad = trajectory.points[0];

/** A synthetic heightmap: a gentle ridge north-west of the pad in the station's encoding. */
function syntheticHeightmap() {
  const size = 129, extent = 7000, base = Math.floor(pad.altitude_m - 30), bytes = Buffer.alloc(size * size * 2);
  for (let r = 0; r < size; r++) for (let c = 0; c < size; c++) {
    const e = -extent / 2 + c * extent / (size - 1), n = extent / 2 - r * extent / (size - 1);
    const h = pad.altitude_m + 60 * Math.exp(-(((e + 1800) / 1200) ** 2 + ((n - 1500) / 900) ** 2)) + 8 * Math.sin(e / 700) * Math.cos(n / 900);
    bytes.writeUInt16LE(Math.round((h - base) / 0.1), (r * size + c) * 2);
  }
  return {available: true, format: 'gs26.heightmap', version: 1, lat_deg: pad.latitude, lon_deg: pad.longitude, extent_m: extent, size, spacing_m: extent / (size - 1), zoom: 12,
    min_m: base, max_m: base + 110, encoding: 'u16le-base64', base_m: base, scale_m: 0.1, values: bytes.toString('base64'), exact_fraction: 1, coverage: 1,
    source: 'synthetic', attribution: 'Terrain: synthetic test grid'};
}
const heightmap = process.env.GS_MAP3D_HEIGHTMAP ? fs.readFileSync(process.env.GS_MAP3D_HEIGHTMAP, 'utf8') : JSON.stringify(syntheticHeightmap());
const lat = pad.latitude, lon = pad.longitude;
const overlays = [
  {id: 'flight_plan:fp-1', kind: 'flight_plan', label: 'Predicted: SWEET V6 8.5 kg', predicted: true,
    tracks: [{id: 'boost', phase: 'boost', style: 'predicted', points: [[lat, lon, 890], [lat + .0015, lon + .0006, 2600]]}, {id: 'coast', phase: 'coast', style: 'predicted', points: [[lat + .0015, lon + .0006, 2600], [lat + .004, lon + .0015, 3900]]},
      {id: 'drogue', phase: 'drogue', style: 'predicted', points: [[lat + .004, lon + .0015, 3900], [lat + .002, lon + .012, 1300]]}, {id: 'main', phase: 'main', style: 'predicted', points: [[lat + .002, lon + .012, 1300], [lat + .0012, lon + .0135, 890]]}],
    markers: [{id: 'landing', kind: 'landing', label: 'Predicted landing', lat_deg: lat + .0012, lon_deg: lon + .0135, alt_msl_m: 890}],
    areas: [{id: 'landing_ellipse', kind: 'landing_ellipse', label: '95% landing area', polygon: Array.from({length: 36}, (_, i) => [lat + .0012 + .0035 * Math.sin(i / 36 * 2 * Math.PI), lon + .0135 + .006 * Math.cos(i / 36 * 2 * Math.PI)])}]},
  {id: 'los', kind: 'los_prediction', label: 'Predicted: no signal', predicted: true, tracks: [{id: 'p', phase: 'drogue', style: 'predicted', points: [[lat + .003, lon + .006, 2400], [lat + .0005, lon + .016, 890]]}],
    markers: [{id: 'n', kind: 'predicted_position', label: 'Predicted position', lat_deg: lat + .002, lon_deg: lon + .01, alt_msl_m: 1700}],
    areas: [{id: 'u', kind: 'position_uncertainty', polygon: Array.from({length: 24}, (_, i) => [lat + .002 + .0012 * Math.sin(i / 24 * 2 * Math.PI), lon + .01 + .0015 * Math.cos(i / 24 * 2 * Math.PI)])}]},
  {id: 'search', kind: 'search_coverage', label: 'Search coverage', tracks: [{id: 's1', style: 'search', label: 'Team A', points: [[lat - .002, lon + .009], [lat + .003, lon + .009], [lat + .003, lon + .012]]}],
    areas: [{id: 'sw', kind: 'search_swath', polygon: [[lat - .0025, lon + .0085], [lat + .0035, lon + .0085], [lat + .0035, lon + .0095], [lat - .0025, lon + .0095]]}]},
];
/** Synthetic buildings around the pad in the station's gs26.buildings reply (tiles of z15 blocks). */
function syntheticBuildings() {
  const z = 15, n = 2 ** z, rad = pad.latitude * Math.PI / 180;
  const fx = (pad.longitude + 180) / 360 * n, fy = (1 - Math.log(Math.tan(rad) + 1 / Math.cos(rad)) / Math.PI) / 2 * n;
  const tiles = [];let total = 0;
  for (let dx = -2; dx <= 2; dx++) for (let dy = -2; dy <= 2; dy++) {
    const out = [0x47, 0x53, 0x42, 0x31], varint = v => {while (v >= 0x80) {out.push((v & 0x7f) | 0x80); v = Math.floor(v / 128);} out.push(v);};
    const zig = v => (v < 0 ? -2 * v - 1 : 2 * v), list = [];
    for (let i = 0; i < 8; i++) for (let j = 0; j < 8; j++) {
      const x = 200 + i * 470, y = 200 + j * 470, h = 4 + ((i * 7 + j * 13 + dx * 5 + dy * 3 + 40) % 9) * 3 + (dx === 0 && dy === 0 && i === 3 && j === 3 ? 45 : 0);
      list.push({top: h, ring: [[x, y], [x + 260, y], [x + 260, y + 180], [x + 120, y + 180], [x + 120, y + 300], [x, y + 300]]});
    }
    varint(list.length);
    for (const b of list) {varint(b.top * 10);varint(0);varint(b.ring.length);let px = 0, py = 0;for (const [x, y] of b.ring) {varint(zig(x - px));varint(zig(y - py));px = x;py = y;}}
    tiles.push({x: Math.floor(fx) + dx, y: Math.floor(fy) + dy, count: list.length, data: Buffer.from(out).toString('base64')});total += list.length;
  }
  return {available: true, format: 'gs26.buildings', version: 1, encoding: 'gs26-bldg-v1-base64', tile_zoom: z, extent: 4096, lat_deg: pad.latitude, lon_deg: pad.longitude,
    radius_m: 6000, buildings: total, truncated: false, tiles, source: 'synthetic', attribution: 'Buildings: synthetic test blocks', license: 'test'};
}
const buildings = syntheticBuildings();
const stations = [{role: 'gs', lat: lat - .006, lon: lon - .004, live: true}, {role: 'rrls', lat: lat + .009, lon: lon + .02, live: false}];

const html = String.raw`<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0;background:#101722;color:#eee;font:14px system-ui}#card{position:relative;height:78vh;width:100%}#ground-map{position:absolute;inset:0;background:repeating-linear-gradient(45deg,#1e293b 0 20px,#243247 20px 40px)}#result{padding:12px;white-space:pre-wrap;overflow-wrap:anywhere}</style>
<div id="card"><div id="ground-map">2D map</div><div id="gs26-map-3d" style="display:none;position:absolute;inset:0"></div></div><pre id="result">Loading…</pre>
<script type="module">
const checks={},wait=(f,ms=15000)=>new Promise((res,rej)=>{const t0=performance.now(),i=setInterval(()=>{let v;try{v=f();}catch{}if(v){clearInterval(i);res(v);}else if(performance.now()-t0>ms){clearInterval(i);rej(Error('timeout: '+f));}},40);});
const finish=()=>{document.querySelector('#result').textContent=JSON.stringify(checks,null,1);document.body.dataset.pass=String(Object.values(checks).every(v=>v===true));};
try{
 const m=await import('/map-3d.js');
 const el=document.getElementById('gs26-map-3d'),map2d=document.getElementById('ground-map');
 // Imagery tiles stand in for the station's: drawn on a canvas, so nothing is fetched.
 const fetchTile=async(z,x,y)=>{const c=new OffscreenCanvas(256,256),g=c.getContext('2d');const h=(x*7+y*13)%5;g.fillStyle=['#8a7a5c','#93835f','#7f7355','#9a8b66','#857858'][h];g.fillRect(0,0,256,256);g.strokeStyle='#6b5f45';g.lineWidth=2;for(let i=0;i<256;i+=64){g.beginPath();g.moveTo(i,0);g.lineTo(i+40,256);g.stroke();}return createImageBitmap(c);};
 checks.defaultIs2d=el.style.display==='none'&&getComputedStyle(map2d).visibility==='visible';
 m.setMapViewMode(el,'2d',{map2d});checks.explicit2dKeeps2d=el.dataset.mapView==='2d'&&!el.__gs26Map3d;
 window.__gs26_pending_stations=${JSON.stringify(stations)};
 const view=m.setMapViewMode(el,'3d',{map2d,fetchTile});
 checks.webgl=el.querySelector('.gs26-map3d')?.dataset.webgl==='true';
 // The 2D map stays visible until the 3D view has its imagery (the view handoff), then hides.
 const mountedNow=el.dataset.mapView==='3d'&&el.style.display==='block';
 view.setTrack(${JSON.stringify(trajectory)});
 view.setTerrain(${heightmap},{check:{radius_m:6000,dem:[{z:12,present:9,checked:9}],imagery:[{z:16,present:0,checked:16}]},dem:{available:true}});
 window.__gs26_map_overlays=${JSON.stringify(overlays)};window.dispatchEvent(new CustomEvent('gs26-map-overlays'));
 view.setBuildings(${JSON.stringify(buildings)});
 const host=el.querySelector('.gs26-map3d');
 await wait(()=>host.dataset.terrainSource==='dem');
 await wait(()=>host.dataset.imageryReady==='true');
 await wait(()=>Number(host.dataset.rendered)>0);
 checks.mounted3d=mountedNow&&await wait(()=>getComputedStyle(map2d).visibility==='hidden',3000).then(()=>true).catch(()=>false);
 checks.terrainFromDem=host.dataset.terrainSource==='dem';
 checks.trackColouredByPhase=host.dataset.trackPhases==='pad,boost,coast,drogue,landed'&&view.trackGroup.children.filter(c=>c.name.startsWith('track-')).length===5;
 checks.trackColours=view.trackGroup.getObjectByName('track-boost').material.color.getHexString()==='f97316'&&view.trackGroup.getObjectByName('track-drogue').material.color.getHexString()==='38bdf8';
 checks.apogeeMarker=!!view.trackGroup.getObjectByName('apogee-marker');
 checks.dropLinesAndShadow=!!view.trackGroup.getObjectByName('drop-lines')&&!!view.trackGroup.getObjectByName('ground-track');
 const legend=[...host.querySelectorAll('.gs26-map3d-legend [data-key]')].map(n=>n.dataset.key);
 checks.legend=JSON.stringify(legend)===JSON.stringify(['pad','boost','coast','apogee','drogue','landed','flight_plan','los_prediction','search_coverage','landing_area']);
 checks.overlays=host.dataset.overlayCount==='3'&&view.overlayGroup.children.some(c=>c.userData.dashed&&c.material.opacity===.55)&&view.overlayGroup.children.some(c=>c.name==='overlay-area-position_uncertainty'&&c.material.color.getHexString()==='f472b6');
 checks.stations=!!view.stationGroup.getObjectByName('station-gs')&&!!view.stationGroup.getObjectByName('pad-marker');
 // A track update rebuilds the line and the markers with new materials, and the shader programs
 // the old ones used stay for them: none is deleted and compiled again (seconds a time with
 // software WebGL; the perf smoke's map-3d idle window drew while they compiled).
 const programs=new Set(view.renderer.info.programs),drawn=view.renderCount;
 view.setTrack(${JSON.stringify(trajectory)});
 await wait(()=>view.renderCount>drawn);
 checks.trackUpdateKeepsPrograms=[...programs].every(p=>view.renderer.info.programs.includes(p))&&view.retired.length===0;
 // A grown track is appended to (trajectory-path.js PhasedTrack): the earlier runs keep their lines
 // untouched, the newest run's line grows in place, a new phase adds its line.
 const trackLines=()=>Object.fromEntries(view.trackGroup.children.filter(c=>c.name.startsWith('track-')).map(c=>[c.name,c]));
 view.setTrack(${JSON.stringify({...trajectory, points: trajectory.points.slice(0, 90)})});
 const early=trackLines(),earlyDrogue=early['track-drogue']?.geometry.drawRange.count||0,earlyPad=early['track-pad']?.geometry;
 view.setTrack(${JSON.stringify(trajectory)});
 const grown=trackLines();
 checks.trackAppends=!early['track-landed']&&['track-pad','track-boost','track-coast','track-drogue'].every(n=>early[n]&&early[n]===grown[n])&&grown['track-pad'].geometry===earlyPad&&grown['track-drogue'].geometry.drawRange.count>earlyDrogue&&!!grown['track-landed']&&host.dataset.trackPhases==='pad,boost,coast,drogue,landed';
 const wpos=o=>{const p=new o.position.constructor();o.getWorldPosition(p);return p;},standY=(x,z)=>{const a=view.standAt(x,z);return Math.max(a.ground,view.buildings.roofShown(a.roof)?a.roof.height:-Infinity);};
 const pad=view.stationGroup.getObjectByName('pad-marker');checks.padOnTerrain=Math.abs(wpos(pad).y-1.5-standY(0,0))<1e-6&&pad.geometry.type==='RingGeometry';
 // A served pad moves the ring there and labels it with the station badge (saved style).
 window.__gs26_pending_stations=[...${JSON.stringify(stations)},{role:'pad',lat:${lat + .002},lon:${lon - .003},live:false}];window.dispatchEvent(new CustomEvent('gs26-map-stations'));
 const served=view.stationGroup.getObjectByName('pad-marker'),at=view.local(${lat + .002},${lon - .003},view.origin[2]);
 const sp=wpos(served);checks.servedPad=served.userData.served===true&&Math.abs(sp.x-at[0])<1e-6&&Math.abs(sp.z-at[2])<1e-6&&Math.abs(sp.y-1.5-standY(at[0],at[2]))<1e-6&&view.stationLabelData.some(s=>s.role==='pad'&&s.label==='Pad'&&s.live===false)&&!view.stationGroup.getObjectByName('station-pad');
 window.__gs26_pending_stations=${JSON.stringify(stations)};window.dispatchEvent(new CustomEvent('gs26-map-stations'));
 checks.unsetPadAtOrigin=view.stationGroup.getObjectByName('pad-marker').userData.served===false&&wpos(view.stationGroup.getObjectByName('pad-marker')).x===0;
 checks.noAttributionOnMap=!host.querySelector('.gs26-map3d-attribution')&&!host.textContent.includes('Terrain: synthetic')&&!host.textContent.includes('Buildings: synthetic');
 checks.buildingsLoaded=host.dataset.buildings==='${buildings.buildings}'&&host.dataset.buildingTiles==='${buildings.tiles.length}';
 view.distance=1800;view.invalidate();
 await wait(()=>Number(host.dataset.buildingsShown)>0);
 const meshes=view.buildings.group.children.filter(c=>c.isMesh);
 // Bases sit on the lowest ground under each footprint: never buried deep, never floating.
 checks.buildingsOnTerrain=meshes.length>0&&meshes.every(m=>{const p=m.geometry.getAttribute('position');let low=Infinity;for(let i=0;i<p.count;i++){const d=p.getY(i)-view.heightAt(p.getX(i),p.getZ(i));if(d<-12)return false;low=Math.min(low,d);}return low<=0;});
 view.setBuildingsEnabled(false);
 checks.buildingsToggle=await wait(()=>view.buildings.group.visible===false&&host.dataset.buildingsShown==='0',3000).catch(()=>false);
 view.setBuildingsEnabled(true);await wait(()=>Number(host.dataset.buildingsShown)>0,3000).catch(()=>false);
 view.distance=200000;view.invalidate();
 checks.buildingsHiddenFarOut=await wait(()=>view.buildings.group.visible===false&&host.dataset.buildingsShown==='0',3000).catch(()=>false);
 view.fitCamera();view.invalidate();
 // Nothing but the legend, labels and controls on the map: no status or coverage text.
 checks.noStatusText=!host.querySelector('.gs26-map3d-info')&&!/No rocket track|Offline coverage|DEM \d|imagery \d|Terrain:/.test(host.textContent)&&host.dataset.terrainZoom===String((${heightmap}).zoom);
 // Controls like the 2D map's: zoom, locate, compass (hidden while north is up).
 const btn=c=>host.querySelector('.gs26-map3d-controls .'+c);
 checks.controls=['gs26-map3d-zoom-in','gs26-map3d-zoom-out','gs26-map3d-locate','gs26-map3d-north'].every(c=>btn(c))&&btn('gs26-map3d-north').parentElement.hidden===true&&btn('gs26-map3d-locate').getAttribute('aria-label')===m.locateLabel('idle')&&btn('gs26-map3d-locate').getAttribute('aria-pressed')==='false';
 // The zoom buttons ease like the 2D map's (240 ms); in and out return to the same distance.
 const d0=view.distance;btn('gs26-map3d-zoom-in').click();const zoomedIn=await wait(()=>Math.abs(view.distance/d0-0.6)<1e-6,2000).then(()=>true).catch(()=>false);
 btn('gs26-map3d-zoom-out').click();
 checks.zoomButtons=zoomedIn&&await wait(()=>Math.abs(view.distance/d0-1)<1e-6,2000).then(()=>true).catch(()=>false);
 // The viewer: same dot and heading fan as the 2D map, from the window and its events.
 checks.noUserYet=host.dataset.user==='false'&&getComputedStyle(host.querySelector('.gs26-map3d-user')).display==='none';
 window.__gs26_user_lat=${lat - .003};window.__gs26_user_lon=${lon - .002};window.__gs26_rocket_lat=${lat + .002};window.__gs26_rocket_lon=${lon + .003};
 window.dispatchEvent(new CustomEvent('gs26-map-markers'));
 view.target.set(0,view.heightAt(0,0),0);view.distance=4000;view.invalidate();
 await wait(()=>host.querySelector('.gs26-map3d-user').style.display==='block');
 checks.userMarker=host.dataset.user==='true'&&!!host.querySelector('.gs26-map3d-user circle[fill="${'#2563eb'}"]')&&!!view.world.getObjectByName('guide-line');
 window.__gs26_user_heading_deg=90;window.dispatchEvent(new CustomEvent('gs26-user-heading'));
 await wait(()=>host.querySelector('.gs26-map3d-user').dataset.heading!=='');
 // North up, heading east: the fan points right on screen.
 checks.userHeadingFan=Math.abs(Number(host.querySelector('.gs26-map3d-user').dataset.heading)-90)<25;
 // The rocket glyph (the shared path), not a grey cone.
 const rocket=host.querySelector('.gs26-map3d-rocket');
 checks.rocketGlyph=rocket.style.display==='block'&&rocket.querySelector('path').getAttribute('d')===m.ROCKET_PATH&&rocket.querySelector('path[fill="${'#f97316'}"]')!==null&&!view.trackGroup.getObjectByName('rocket-marker');
 // Follow me, then heading up, then off; dragging ends following.
 const locate=btn('gs26-map3d-locate');
 locate.click();await wait(()=>Number(host.dataset.rendered)>0);
 const u=view.userPosition();
 await wait(()=>Math.hypot(view.target.x-u[0],view.target.z-u[2])<1);
 checks.followMe=host.dataset.follow==='follow'&&locate.dataset.mode==='follow'&&locate.getAttribute('aria-label').startsWith('Following your location')&&locate.getAttribute('aria-pressed')==='true';
 locate.click();
 await wait(()=>Math.abs(view.bearing-90)<0.5);
 checks.headingUp=host.dataset.follow==='user-up'&&locate.dataset.mode==='user-up';
 window.__gs26_user_heading_deg=200;window.dispatchEvent(new CustomEvent('gs26-user-heading'));
 checks.headingUpTurns=await wait(()=>Math.abs(view.bearing-200)<0.5,3000).then(()=>true).catch(()=>false);
 checks.compassShownWhenRotated=await wait(()=>!btn('gs26-map3d-north').parentElement.hidden,3000).then(()=>true).catch(()=>false);
 locate.click();checks.followOff=host.dataset.follow==='idle';
 btn('gs26-map3d-north').click();
 checks.northReset=await wait(()=>Math.abs(view.bearing)<0.01||Math.abs(view.bearing-360)<0.01,3000).then(()=>btn('gs26-map3d-north').parentElement.hidden).catch(()=>false);
 locate.click();await wait(()=>host.dataset.follow==='follow');
 checks.noOverflow=document.documentElement.scrollWidth<=innerWidth;
 window.__view=view;finish();
}catch(e){checks.error=String(e&&e.stack||e);document.body.dataset.pass='false';document.querySelector('#result').textContent=JSON.stringify(checks,null,1);}
</script>`;

const server = http.createServer((req, res) => {
  const pathname = new URL(req.url, 'http://localhost').pathname;
  if (pathname === '/') {res.setHeader('Content-Type', 'text/html; charset=utf-8');res.end(html);return;}
  const file = path.resolve(three, pathname.slice(1));
  if (!file.startsWith(three + path.sep) || !fs.existsSync(file)) {res.statusCode = 404;res.end();return;}
  res.setHeader('Content-Type', 'text/javascript');res.end(fs.readFileSync(file));
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'gs-map3d-'));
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
    if (status.pass !== 'true') {console.log('Runtime errors:', JSON.stringify(events.filter(e => e.method === 'Runtime.exceptionThrown')).slice(0, 4000));throw Error('3D map checks failed');}
    // A closer, oblique view for the screenshot; then interaction checks.
    await value('(()=>{const v=window.__view;v.theta=-2.2;v.phi=1.1;v.distance=Math.max(v.distance*0.75,4000);v.invalidate();return true;})()');
    await sleep(600);
    if (process.env.GS_MAP3D_SCREENSHOT_DIR) {
      // Close to the pad, where the buildings show.
      await value('(()=>{const v=window.__view;v.theta=-2.0;v.phi=1.0;v.target.set(0,v.heightAt(0,0),0);v.distance=1400;v.invalidate();return true;})()');
      await sleep(900);
      const shot = await call('Page.captureScreenshot', {format: 'png'});
      fs.writeFileSync(path.join(process.env.GS_MAP3D_SCREENSHOT_DIR, `map-3d-buildings-${width}.png`), Buffer.from(shot.data, 'base64'));
      await value('(()=>{const v=window.__view;v.theta=-2.2;v.phi=1.1;v.fitCamera();v.distance=Math.max(v.distance*0.75,4000);v.invalidate();return true;})()');
      await sleep(400);
    }
    if (process.env.GS_MAP3D_SCREENSHOT_DIR) {
      const shot = await call('Page.captureScreenshot', {format: 'png'});
      fs.writeFileSync(path.join(process.env.GS_MAP3D_SCREENSHOT_DIR, `map-3d-${process.env.GS_MAP3D_HEIGHTMAP ? 'dem' : 'synthetic'}-${width}.png`), Buffer.from(shot.data, 'base64'));
    }
    // A right-drag to the right turns the map with the cursor: the bearing rises (as MapLibre's
    // rotate) and the ground between the camera and the centre moves right.
    // A ground point between the camera and the centre, a little to the left of the middle.
    const near = '(()=>{const v=window.__view;v.camera.updateMatrixWorld();return window.__near.clone().project(v.camera).x;})()';
    await value('(()=>{const v=window.__view;v.setFollowMode("follow");v.bearing=0;v.phi=1.0;v.render();const T=v.camera.position.clone().sub(v.target);T.y=0;T.setLength(v.distance*0.25);const p=v.target.clone().add(T);p.x-=v.distance*0.05;p.y=v.heightAt(p.x,p.z);window.__near=p;return true;})()');
    const before = JSON.parse(await value(`JSON.stringify({x:${near},bearing:window.__view.bearing})`));
    await call('Input.dispatchMouseEvent', {type: 'mousePressed', x: 300, y: 300, button: 'right', buttons: 2, clickCount: 1});
    await call('Input.dispatchMouseEvent', {type: 'mouseMoved', x: 360, y: 300, button: 'right', buttons: 2});
    await call('Input.dispatchMouseEvent', {type: 'mouseReleased', x: 360, y: 300, button: 'right', clickCount: 1});
    await value('(()=>{window.__view.render();return true;})()');
    const after = JSON.parse(await value(`JSON.stringify({x:${near},bearing:window.__view.bearing,follow:window.__view.follow})`));
    assert(after.bearing > before.bearing && after.bearing < 90, `right-dragging right raises the bearing (${before.bearing} -> ${after.bearing})`);
    assert(after.x > before.x, `the ground under the cursor moves right (${before.x} -> ${after.x})`);
    assert.equal(after.follow, 'idle', 'turning the map ends following');
    // Helpers: the ground point under a screen point (window.__grab) and where it is on screen now.
    const grab = (x, y) => value(`import('/map-3d.js').then(m=>{const v=window.__view;v.render();v.placeCamera();
      const r=v.host.getBoundingClientRect(),o=v.camera.position,d=new o.constructor((${x}-r.left)/r.width*2-1,1-(${y}-r.top)/r.height*2,0.5).unproject(v.camera).sub(o);
      let y=v.heightAt(v.target.x,v.target.z);for(let i=0;i<4;i++){const g=m.rayGround([o.x,o.y,o.z],[d.x,d.y,d.z],y,1e9);y=v.heightAt(g[0],g[1]);}
      const g=m.rayGround([o.x,o.y,o.z],[d.x,d.y,d.z],y,1e9);window.__grab=new o.constructor(g[0],y,g[1]);
      return JSON.stringify({distance:v.distance,phi:v.phi,bearing:v.bearing,follow:v.follow,target:[v.target.x,v.target.z]});})`).then(JSON.parse);
    const where = () => value(`(()=>{const v=window.__view;v.placeCamera();const r=v.host.getBoundingClientRect(),p=window.__grab.clone().project(v.camera);
      return JSON.stringify({distance:v.distance,phi:v.phi,bearing:v.bearing,follow:v.follow,target:[v.target.x,v.target.z],x:r.left+(p.x+1)/2*r.width,y:r.top+(1-p.y)/2*r.height});})()`).then(JSON.parse);
    const setView = js => value(`(()=>{const v=window.__view;${js};v.render();return true;})()`);
    const touch = (type, points) => call('Input.dispatchTouchEvent', {type, touchPoints: points.map(([x, y], i) => ({x, y, id: i + 1}))});
    // A left drag pans by grabbing the ground: the point under the cursor stays under it.
    {
      await setView('v.setFollowMode("follow");v.bearing=20;v.phi=0.9');
      const start = await grab(300, 420);
      await call('Input.dispatchMouseEvent', {type: 'mousePressed', x: 300, y: 420, button: 'left', buttons: 1, clickCount: 1});
      for (let i = 1; i <= 6; i++) await call('Input.dispatchMouseEvent', {type: 'mouseMoved', x: 300 + 15 * i, y: 420 - 10 * i, button: 'left', buttons: 1});
      await sleep(120);const moved = await where();
      await call('Input.dispatchMouseEvent', {type: 'mouseReleased', x: 390, y: 360, button: 'left', clickCount: 1});
      assert(Math.hypot(moved.x - 390, moved.y - 360) < 4, `a left drag keeps the ground under the cursor (${moved.x.toFixed(1)},${moved.y.toFixed(1)} vs 390,360)`);
      assert(moved.distance === start.distance && moved.bearing === start.bearing && moved.phi === start.phi, 'a pan does not zoom, turn or tilt');
      assert.equal(moved.follow, 'idle', 'dragging the map ends following');
    }
    if (width < 500) {
      // Real touch gestures at phone width (CDP touch events, turned into pointer events by Chrome).
      await sleep(600);
      // Pinch while following: zooms, following goes on.
      {
        await setView('v.setFollowMode("follow");v.phi=1.0');
        const start = await grab(190, 300);
        await touch('touchStart', [[120, 300], [260, 300]]);
        await touch('touchMove', [[90, 300], [300, 300]]);
        await sleep(60);await touch('touchEnd', []);
        const after = await where();
        assert(after.distance < start.distance * 0.8, `a two-finger pinch zooms in (${start.distance.toFixed(0)} -> ${after.distance.toFixed(0)})`);
        assert.equal(after.follow, 'follow', 'a pinch keeps following');
      }
      // One finger grabs the ground: the point under it stays under it; following ends.
      {
        await setView('v.setFollowMode("follow");v.phi=1.0');
        const start = await grab(190, 450);
        await touch('touchStart', [[190, 450]]);
        for (let i = 1; i <= 8; i++) await touch('touchMove', [[190 + 3 * i, 450 - 15 * i]]);
        // Moves reach the page with the next frame; the finger then rests, so there is no fling.
        await sleep(120);const moved = await where();await touch('touchEnd', []);
        assert(Math.hypot(moved.x - 214, moved.y - 330) < 4, `the ground under the finger stayed under it (${moved.x.toFixed(1)},${moved.y.toFixed(1)} vs 214,330)`);
        assert(moved.distance === start.distance && moved.phi === start.phi && moved.bearing === start.bearing, 'a one-finger pan does not zoom, tilt or turn');
        assert.equal(moved.follow, 'idle', 'a one-finger pan ends following');
      }
      // A quick flick flings the map on after the finger lifts. A fling needs the lift within
      // FLING.restMs (50 ms) of the last move; on a loaded machine the CDP round trips can exceed
      // that, so the flick is tried up to three times and one fling is enough.
      {
        let carried = 0;
        for (let attempt = 0; attempt < 3 && carried <= 1; attempt++) {
          await sleep(600);
          await touch('touchStart', [[190, 600]]);
          for (let i = 1; i <= 6; i++) {await touch('touchMove', [[190, 600 - 20 * i]]);await sleep(8);}
          await touch('touchEnd', []);
          const lifted = await where();await sleep(700);const later = await where();
          carried = Math.hypot(later.target[0] - lifted.target[0], later.target[1] - lifted.target[1]);
        }
        assert(carried > 1, 'a flick carries the map on after the release');
      }
      // Two fingers sliding up together tilt towards the horizon and do nothing else.
      {
        await sleep(600);
        await setView('v.setFollowMode("follow");v.phi=0.6');
        const start = await grab(195, 400);
        await touch('touchStart', [[120, 450], [270, 450]]);
        for (let i = 1; i <= 6; i++) await touch('touchMove', [[120, 450 - 10 * i], [270, 450 - 10 * i]]);
        await sleep(60);await touch('touchEnd', []);
        const after = await where();
        assert(Math.abs(after.phi - (0.6 + 60 * 0.5 * Math.PI / 180)) < 0.02, `a 60 px two-finger slide up tilts by 30 degrees (${start.phi} -> ${after.phi.toFixed(3)})`);
        assert(after.distance === start.distance && after.bearing === start.bearing && Math.hypot(after.target[0] - start.target[0], after.target[1] - start.target[1]) < 1e-6, 'a tilt does not zoom, turn or pan');
        assert.equal(after.follow, 'idle', 'tilting ends following');
      }
      // A two-finger twist turns the map about the fingers' midpoint.
      {
        await sleep(600);
        await setView('v.setFollowMode("idle");v.phi=0.5');
        const c = [195, 420], at = a => [[c[0] - 100 * Math.cos(a), c[1] - 100 * Math.sin(a)], [c[0] + 100 * Math.cos(a), c[1] + 100 * Math.sin(a)]];
        const start = await grab(...c);
        await touch('touchStart', at(0));
        for (let i = 1; i <= 8; i++) await touch('touchMove', at(0.05 * i));
        await sleep(60);await touch('touchEnd', []);
        const after = await where();
        const turned = ((after.bearing - start.bearing + 540) % 360) - 180;
        assert(Math.abs(turned + 22.92) < 1, `a 22.9 degree clockwise twist turns the bearing back by as much (${turned.toFixed(2)})`);
        assert(Math.hypot(after.x - c[0], after.y - c[1]) < 4, `the ground under the midpoint stayed put (${after.x.toFixed(1)},${after.y.toFixed(1)})`);
      }
      // Double tap zooms in one level at the finger; a two-finger tap zooms out one level.
      {
        await sleep(600);
        await setView('v.setFollowMode("idle");v.phi=0.7');
        const start = await grab(160, 380);
        await touch('touchStart', [[160, 380]]);await touch('touchEnd', []);await sleep(60);
        await touch('touchStart', [[160, 380]]);await touch('touchEnd', []);
        await sleep(600);
        const zoomed = await where();
        assert(Math.abs(zoomed.distance / start.distance - 0.5) < 0.01, `double tap zooms in one level (${start.distance.toFixed(0)} -> ${zoomed.distance.toFixed(0)})`);
        assert(Math.hypot(zoomed.x - 160, zoomed.y - 380) < 4, `at the tapped point (${zoomed.x.toFixed(1)},${zoomed.y.toFixed(1)})`);
        await sleep(600);
        await touch('touchStart', [[140, 420], [250, 420]]);await touch('touchEnd', []);
        await sleep(600);
        const out = await where();
        assert(Math.abs(out.distance / zoomed.distance - 2) < 0.02, `a two-finger tap zooms out one level (${zoomed.distance.toFixed(0)} -> ${out.distance.toFixed(0)})`);
      }
    }
    const back = await value(`import('/map-3d.js').then(async m=>{const el=document.getElementById('gs26-map-3d');m.setMapViewMode(el,'2d',{map2d:document.getElementById('ground-map')});await new Promise((resolve,reject)=>{const until=performance.now()+3000;function check(){if(el.style.display==='none')resolve();else if(performance.now()>=until)reject(new Error('2D reveal did not finish'));else requestAnimationFrame(check);}check();});return JSON.stringify({mode:el.dataset.mapView,hidden:el.style.display,visible:getComputedStyle(document.getElementById('ground-map')).visibility,children:el.children.length});})`);
    assert.deepEqual(JSON.parse(back), {mode: '2d', hidden: 'none', visible: 'visible', children: 1}, 'switching back restores 2D and keeps the 3D surface for reuse');
    const detached = await value(`import('/map-3d.js').then(m=>{const el=document.getElementById('gs26-map-3d');const v=m.setMapViewMode(el,'3d',{map2d:document.getElementById('ground-map')});el.remove();m.disposeDetached();return v.disposed===true&&!el.__gs26Map3d;})`);
    assert.equal(detached, true, 'a view whose map left the page is disposed');
  }
  console.log('PASS map tab 2D/3D switch, phase-coloured 3D flight, overlays, stations, legend, 3D buildings on the terrain (switch, far-out hiding, no on-map attribution or status text), the 2D map\'s controls (zoom, locate: follow me / heading up / off, compass reset), the viewer with heading, the rocket glyph, right-drag turn direction and left-drag grab-the-ground pan at desktop and phone widths; at phone width real touch gestures: pinch (keeps following), one-finger grab-the-ground pan, fling, two-finger tilt, twist about the midpoint, double tap and two-finger tap zoom');
} catch (error) {console.log('Chrome log:', stderr.slice(-2000));throw error;}
finally {ws?.close();chrome.kill('SIGTERM');await new Promise(r => server.close(r));await Promise.race([new Promise(r => chrome.once('exit', r)), sleep(3000)]);fs.rmSync(profile, {recursive: true, force: true});}

// The flight replay's camera in a real browser at phone width, with real touches (CDP): the
// nominal 10k flight bundle played by the offline player with the bundled Three.js scene, no
// station and no network, as tests/flight-replay-browser.mjs.
// - Follow is the default: the camera tracks the rocket through seeks and playback; a pinch zooms
//   and keeps following; the follow button shows the 3D map's filled locate arrow.
// - One finger, a twist or two fingers sliding up leave following for a free view that starts
//   where the camera was; the free view stays put while the rocket flies (scrubbing, 4x playback),
//   and pans by grabbing (the point under the finger stays under it), turns and tilts as the 3D
//   map; double tap zooms in. The follow button (outline arrow when free) returns to following.
// - From the pad view, a drag gives a free view from the pad; a mouse wheel zooms at the cursor
//   and a right-drag turns and tilts.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import zlib from 'node:zlib';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(new URL('..', import.meta.url).pathname), three = path.join(root, 'station_ui/rendering/three');
function unzip(buffer) {
  const out = {};let eocd = buffer.length - 22;while (eocd >= 0 && buffer.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  let at = buffer.readUInt32LE(eocd + 16);const count = buffer.readUInt16LE(eocd + 10);
  for (let i = 0; i < count; i++) {
    const method = buffer.readUInt16LE(at + 10), size = buffer.readUInt32LE(at + 20), nameLength = buffer.readUInt16LE(at + 28), extra = buffer.readUInt16LE(at + 30), comment = buffer.readUInt16LE(at + 32), local = buffer.readUInt32LE(at + 42), name = buffer.toString('utf8', at + 46, at + 46 + nameLength);
    const start = local + 30 + buffer.readUInt16LE(local + 26) + buffer.readUInt16LE(local + 28), data = buffer.subarray(start, start + size);
    out[name] = method === 8 ? zlib.inflateRawSync(data) : Buffer.from(data);at += 46 + nameLength + extra + comment;
  }
  return out;
}
const files = unzip(fs.readFileSync(path.join(root, 'tests/fixtures/backend-contract/replay-bundle/flight.gsreplay')));
const json = name => JSON.parse(files[name].toString('utf8'));
const replay = json('replay.json');replay.view_config ??= {stages: [], ground_systems: []};replay.valve_mappings ??= [];replay.vehicle_geometry ??= json('models/vehicle_geometry.json');
const extras = {manifest: json('manifest.json'), trajectory: json('derived/trajectory.json'), flight_review: json('derived/flight_review.json'),
  stations: {ground_station: {latitude: 31.7552, longitude: -102.0501, altitude_m: 893}}};
const page = String.raw`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Replay camera</title>
<style>body{margin:0;padding:0;background:#0b1220;color:#e2e8f0;font:14px system-ui}</style><main id="replay"></main>
<script src="/three/offline-replay.js"></script><script type="module">
globalThis.GSLoadReplay3D=async()=>{const [T,visuals,fallback]=await Promise.all([import('/three/three.module.js'),import('/three/replay-scene.js'),import('/three/software-renderer.js')]);return {T,...visuals,SoftwareRenderer:fallback.SoftwareRenderer};};
globalThis.ready=true;
</script>`;
const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  if (url.pathname === '/') return res.writeHead(200, {'content-type': 'text/html'}), res.end(page);
  if (url.pathname === '/three/terrain.js') return res.writeHead(404), res.end();
  const file = path.join(three, path.basename(url.pathname));
  if (url.pathname.startsWith('/three/') && fs.existsSync(file)) return res.writeHead(200, {'content-type': 'text/javascript'}), res.end(fs.readFileSync(file));
  res.writeHead(404);res.end();
});
await new Promise(r => server.listen(0, '127.0.0.1', r));const origin = 'http://127.0.0.1:' + server.address().port;
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};
const sleep = ms => new Promise(r => setTimeout(r, ms));
const dist = (a, b) => Math.hypot(...a.map((v, i) => v - b[i]));
try {
  const context = await browser.newContext({viewport: {width: 390, height: 844}, hasTouch: true, isMobile: true, deviceScaleFactor: 1});
  const tab = await context.newPage(), errors = [];tab.on('pageerror', e => errors.push(e.message));
  await tab.goto(origin + '/');await tab.waitForFunction(() => globalThis.ready && globalThis.GSOfflineReplay);
  await tab.evaluate(([d, e]) => {globalThis.player = GSOfflineReplay.mount(document.getElementById('replay'), d, {extras: e});}, [replay, extras]);
  await tab.waitForFunction(() => player.visual?.canvas?.dataset.rendered === 'true' && document.querySelector('#replay').dataset.loaded === 'true', null, {timeout: 30000});
  const cdp = await context.newCDPSession(tab);
  const touch = (type, points) => cdp.send('Input.dispatchTouchEvent', {type, touchPoints: points.map(([x, y], i) => ({x, y, id: i + 1}))});
  const drawn = () => tab.waitForFunction(() => player.visual.canvas.dataset.rendered === 'true', null, {timeout: 5000}).then(() => sleep(60));
  const seek = async s => {await tab.evaluate(s => player.seek(player.model.timeline.t0 + s * 1000), s);await drawn();};
  const state = () => tab.evaluate(() => {
    const v = player.visual, b = document.querySelector('.gs26-scene-follow'), r = v.canvas.getBoundingClientRect();
    return {mode: v.cameraMode, following: v.following, camera: v.camera.position.toArray(), rocket: v.vehicle.group.position.toArray(), distance: v.view.distance, theta: v.view.theta, phi: v.view.phi,
      target: v.view.target.toArray(), button: b?.dataset.mode, pressed: b?.getAttribute('aria-pressed'), free: document.querySelector('[data-camera="orbit"]')?.getAttribute('aria-pressed'), rect: [r.left, r.top, r.width, r.height]};
  });
  /** Where a scene point is on the page (CSS pixels), with the scene's camera. */
  const screenOf = p => tab.evaluate(p => {
    const v = player.visual, r = v.canvas.getBoundingClientRect(), q = v.camera.position.clone().set(...p).project(v.camera);
    return [r.left + (q.x + 1) / 2 * r.width, r.top + (1 - q.y) / 2 * r.height];
  }, p);
  // The scene is in view without scrolling (touch coordinates are the page's then).
  await tab.evaluate(() => {for (const n of document.querySelectorAll('#replay > h3, #replay > p')) n.style.display = 'none';});await sleep(100);
  let s = await state();
  const [L, Tp, Wd, Ht] = s.rect, cx = L + Wd / 2, cy = Tp + Ht / 2;
  check(Wd <= 390 && Ht >= 300 && Tp >= 0 && Tp + Ht <= 844, `the scene at phone width, in view (${Wd}x${Ht} at ${Tp})`);

  // ---- Follow: the default; the camera tracks the rocket through seeks.
  await seek(8);s = await state();
  check(s.mode === 'follow' && s.following && s.button === 'follow' && s.pressed === 'true', `follow is the default, the button shows it filled (${s.mode}, ${s.button})`);
  const at8 = s.camera;await seek(16);s = await state();
  check(dist(s.camera, at8) > 100, `following, the camera moves with the rocket (${dist(s.camera, at8).toFixed(0)} m)`);
  const mid = await screenOf(s.rocket);check(Math.hypot(mid[0] - cx, mid[1] - cy) < 2, 'the rocket is in the middle');

  // ---- A pinch zooms and keeps following.
  {
    const d0 = s.distance;
    await touch('touchStart', [[cx - 50, cy], [cx + 50, cy]]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [[cx - 50 - 8 * i, cy + i], [cx + 50 + 8 * i, cy + i]]);
    await touch('touchEnd', []);await drawn();s = await state();
    check(s.distance < d0 * 0.7, `a pinch zooms in (${d0.toFixed(1)} -> ${s.distance.toFixed(1)})`);
    check(s.mode === 'follow', `a pinch keeps following (${s.mode})`);
  }

  // ---- One finger: a free view from where the camera was; the point under the finger stays under it.
  {
    const before = await state();
    await touch('touchStart', [[cx, cy + 60]]);await touch('touchMove', [[cx + 1, cy + 60]]);await drawn();
    const entered = await state();
    check(entered.mode === 'orbit' && !entered.following, `one finger leaves following (${entered.mode})`);
    check(dist(entered.camera, before.camera) < 2, `the free view starts where the camera was (${dist(entered.camera, before.camera).toFixed(2)} m)`);
    check(entered.button === 'idle' && entered.pressed === 'false' && entered.free === 'true', `the follow button shows the outline arrow, Free view is pressed (${entered.button}, ${entered.free})`);
    // A point on the free view's level under the finger.
    const grabbed = await tab.evaluate(([x, y]) => {
      const v = player.visual, r = v.canvas.getBoundingClientRect(), c = v.camera, o = c.position.clone();
      const d = o.clone().set((x - r.left) / r.width * 2 - 1, 1 - (y - r.top) / r.height * 2, 0.5).unproject(c).sub(o), t = (v.view.target.y - o.y) / d.y;
      return [o.x + d.x * t, v.view.target.y, o.z + d.z * t];
    }, [cx + 1, cy + 60]);
    let to = [cx + 1, cy + 60];
    for (let i = 1; i <= 8; i++) {to = [cx + 1 + 6 * i, cy + 60 - 9 * i];await touch('touchMove', [to]);}
    await sleep(150);await drawn();
    const at = await screenOf(grabbed);
    check(Math.hypot(at[0] - to[0], at[1] - to[1]) < 2, `the ground under the finger stays under it (${at.map(n => n.toFixed(1))} vs ${to})`);
    await touch('touchEnd', []);await sleep(500);
  }

  if (process.env.GS_UI_ARTIFACTS) await tab.screenshot({path: process.env.GS_UI_ARTIFACTS + '/replay-free-view.png'});
  // ---- The free view stays put while the rocket flies: seeking and 4x playback.
  {
    const free = await state();
    await seek(24);let now = await state();
    check(dist(now.camera, free.camera) < 1e-6 && dist(now.rocket, free.rocket) > 50, `scrubbing: the camera stays, the rocket flies (${dist(now.rocket, free.rocket).toFixed(0)} m)`);
    await tab.evaluate(() => {player.seek(player.model.timeline.t0 + 4000);player.setSpeed(4);player.play();});await sleep(700);
    const playing = await state();await tab.evaluate(() => player.pause());
    check(dist(playing.camera, free.camera) < 1e-6 && playing.mode === 'orbit', 'at 4x speed the free view stays put too');
  }

  // ---- Free view: a twist turns, two fingers sliding up tilt, a double tap zooms in.
  {
    let before = await state();
    const pair = a => [[cx - 70 * Math.cos(a), cy - 70 * Math.sin(a)], [cx + 70 * Math.cos(a), cy + 70 * Math.sin(a)]];
    await touch('touchStart', pair(0));for (let i = 1; i <= 10; i++) await touch('touchMove', pair(0.05 * i));await touch('touchEnd', []);await drawn();
    let now = await state();
    check(Math.abs(now.theta - before.theta) > 0.2, `a twist turns the view (${before.theta.toFixed(2)} -> ${now.theta.toFixed(2)})`);
    before = now;
    await touch('touchStart', [[cx - 70, cy + 100], [cx + 70, cy + 100]]);for (let i = 1; i <= 8; i++) await touch('touchMove', [[cx - 70, cy + 100 - 10 * i], [cx + 70, cy + 100 - 10 * i]]);await touch('touchEnd', []);await drawn();
    now = await state();
    check(now.phi > before.phi + 0.3, `two fingers sliding up tilt towards the horizon (${before.phi.toFixed(2)} -> ${now.phi.toFixed(2)})`);
    before = now;
    await sleep(600);
    await touch('touchStart', [[cx, cy]]);await touch('touchEnd', []);await sleep(90);await touch('touchStart', [[cx + 2, cy + 1]]);await touch('touchEnd', []);
    await sleep(500);await drawn();now = await state();
    check(Math.abs(now.distance - before.distance / 2) < before.distance * 0.02, `a double tap zooms in a level (${before.distance.toFixed(1)} -> ${now.distance.toFixed(1)})`);
    check(now.mode === 'orbit', 'zooming keeps the free view');
  }

  // ---- The follow button returns to following; the camera tracks the rocket again.
  {
    await tab.tap('.gs26-scene-follow');await drawn();
    let now = await state();
    check(now.mode === 'follow' && now.button === 'follow', `the follow button returns to following (${now.mode})`);
    const a = now.camera;await seek(10);now = await state();
    check(dist(now.camera, a) > 50, 'following again, the camera moves with the rocket');
    const r = await screenOf(now.rocket);check(Math.hypot(r[0] - cx, r[1] - cy) < 2, 'the rocket is back in the middle');
    await tab.tap('.gs26-scene-follow');await drawn();now = await state();
    check(now.mode === 'orbit' && now.button === 'idle', 'the follow button also enters the free view');
    await tab.tap('.gs26-scene-follow');await drawn();
  }

  // ---- From the pad view a drag gives a free view from the pad.
  {
    await tab.evaluate(() => player.setCameraMode('pad'));await seek(12);
    const pad = await state();
    await touch('touchStart', [[cx, cy + 80]]);await touch('touchMove', [[cx + 1, cy + 80]]);await drawn();
    const now = await state();await touch('touchEnd', []);
    // The first pixel of the drag pans the free view by a pixel's worth at the rocket's distance.
    const range = dist(pad.camera, pad.rocket);
    check(now.mode === 'orbit' && dist(now.camera, pad.camera) < range * 0.01, `a drag in the pad view leaves a free view at the pad (${dist(now.camera, pad.camera).toFixed(2)} m of ${range.toFixed(0)} m)`);
    await tab.tap('.gs26-scene-follow');await drawn();
    check((await state()).mode === 'pad', 'the follow button goes back to the camera it left (the pad view)');
    await tab.evaluate(() => player.setCameraMode('follow'));await drawn();
  }

  // ---- Desktop: the wheel zooms at the cursor (free view), a right-drag turns and tilts.
  {
    await tab.evaluate(() => player.setCameraMode('orbit'));await drawn();
    const before = await state();
    await tab.mouse.move(cx + 60, cy - 40);await tab.mouse.wheel(0, -225);await sleep(150);await drawn();
    const now = await state();
    check(Math.abs(now.distance - before.distance / Math.SQRT2) < before.distance * 0.02, `half a wheel level zooms in (${before.distance.toFixed(1)} -> ${now.distance.toFixed(1)})`);
    check(dist(now.target, before.target) > 0.01, 'about the cursor (the target moved towards it)');
    await tab.mouse.move(cx, cy);await tab.mouse.down({button: 'right'});await tab.mouse.move(cx + 50, cy + 20, {steps: 5});await tab.mouse.up({button: 'right'});await drawn();
    const turned = await state();
    check(Math.abs(turned.theta - (now.theta - 50 * 0.8 * Math.PI / 180)) < 0.02 && turned.phi < now.phi, `a right-drag turns and tilts (${now.theta.toFixed(3)} -> ${turned.theta.toFixed(3)})`);
  }
  const phone = await tab.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
  check(phone, 'no horizontal scroll at phone width');
  check(errors.length === 0, `no page errors (${errors.join('; ')})`);
} finally {await browser.close();server.close();}
if (failures.length) {console.log(`${failures.length} failed`);process.exit(1);}
console.log('PASS replay camera: follow, free view, gestures at phone width');

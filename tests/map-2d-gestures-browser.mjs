// The 2D map's gestures in a real browser at phone width, with the real 2D runtime (MapLibre +
// static/ground_map/) and real touches (CDP), the same as the 3D view's (tests/map-3d-browser.mjs)
// and a navigation app's (Google Maps, Apple Maps):
//
// - MapLibre's handlers are on: drag pan with inertia, pinch zoom with rotation, two-finger tilt,
//   double tap / double click zoom (and the double tap held), right- and Ctrl-drag turn and tilt.
// - One finger pans and ends following; a pinch zooms and keeps following, the viewer staying in
//   the middle; a twist turns the map and ends following; two fingers sliding up tilt it.
// - Double tap zooms in one level, a two-finger tap zooms out one level, and a tap alone keeps
//   following. Shift-drag turns and tilts. A tilted 2D map hands its tilt to the 3D view.
//
// Synthetic tiles only (no station or tile server).
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui = process.env.FRONTEND_ROOT || new URL('..', import.meta.url).pathname;
const runtime = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(d + '/' + f, 'utf8')).join(''))(ui + '/static/ground_map');
const three = ui + '/station_ui/rendering/three';
const ORIGIN = 'http://map2d.localhost', PAD = [43.0008, -78.789], USER = [42.9958, -78.789];

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || (process.platform === 'darwin' ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : undefined),
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};
const sleep = ms => new Promise(r => setTimeout(r, ms));
let tile = null;

async function openPage() {
  const page = await browser.newPage({viewport: {width: 390, height: 844}, hasTouch: true, isMobile: true});
  page.on('pageerror', e => console.log('pageerror:', e.message));
  await page.route(ORIGIN + '/**', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/tiles/')) {await route.fulfill({contentType: 'image/png', body: tile});return;}
    if (url.pathname.startsWith('/three/')) {
      const file = three + url.pathname.slice('/three'.length);
      if (fs.existsSync(file)) {await route.fulfill({contentType: 'text/javascript', body: fs.readFileSync(file)});return;}
      await route.fulfill({status: 404});return;
    }
    await route.fulfill({contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><body style="margin:0;background:#0b1220"><div id="card" style="position:relative;width:390px;height:700px;overflow:hidden"><div id="ground-map" style="position:absolute;inset:0"></div><div id="gs26-map-3d" style="display:none;position:absolute;inset:0"></div></div></body>'});
  });
  await page.goto(ORIGIN + '/');
  if (!tile) {
    tile = Buffer.from(await page.evaluate(() => {
      const c = document.createElement('canvas');c.width = c.height = 256;const g = c.getContext('2d');g.fillStyle = '#7d8a5a';g.fillRect(0, 0, 256, 256);
      g.strokeStyle = '#d6d3c8';g.lineWidth = 6;g.beginPath();g.moveTo(0, 60);g.lineTo(256, 120);g.stroke();
      return c.toDataURL('image/png').split(',')[1];
    }), 'base64');
  }
  await page.addScriptTag({path: ui + '/static/vendor/maplibre-gl/maplibre-gl.js'});
  await page.addScriptTag({content: runtime});
  await page.evaluate(({PAD, ORIGIN}) => {
    window.__gs26_tile_cache_enabled = false;window.__gs26_tile_cache_disabled = true;
    window.__gs26_tiles_url = ORIGIN + '/tiles/{z}/{x}/{y}.jpg';
    window.setGroundMapRuntimeActive(true);
    window.initGroundMap(window.__gs26_tiles_url, PAD[0], PAD[1], 14, 18, 'Rocket');
  }, {PAD, ORIGIN});
  await page.waitForFunction(() => groundMap && groundMap.loaded() && document.querySelector('#ground-map .gs26-map-center-control'), null, {timeout: 30000});
  const cdp = await page.context().newCDPSession(page);
  return {page, cdp};
}

const state = page => page.evaluate(() => {const c = groundMap.getCenter();return {lat: c.lat, lon: c.lng, zoom: groundMap.getZoom(), bearing: groundMap.getBearing(), pitch: groundMap.getPitch(), follow: window.getGroundMapViewState().follow};});
const near = (a, b, metres) => Math.hypot((a[0] - b[0]) * 111320, (a[1] - b[1]) * 111320 * Math.cos(a[0] * Math.PI / 180)) <= metres;
const turn = (a, b) => ((b - a + 540) % 360) - 180;
const touch = (cdp, type, points) => cdp.send('Input.dispatchTouchEvent', {type, touchPoints: points.map(([x, y], i) => ({x, y, id: i + 1}))});
/** Waits for the map to settle (no easing, no inertia). */
const settle = page => page.waitForFunction(() => !groundMap.isMoving() && !groundMap.isEasing(), null, {timeout: 5000}).then(() => sleep(100));
async function follow(page) {
  await page.evaluate(({USER}) => {
    groundMap.jumpTo({center: [USER[1], USER[0]], zoom: 15, bearing: 0, pitch: 0});
    window.__gs26_user_lat = USER[0];window.__gs26_user_lon = USER[1];window.updateGroundMapMarkers(NaN, NaN, USER[0], USER[1]);
    window.setGroundMapFollowUser(true);
  }, {USER});
  await page.waitForFunction(USER => {const s = window.getGroundMapViewState();return s.follow === 'follow' && Math.abs(s.lat - USER[0]) < 2e-5 && Math.abs(s.lon - USER[1]) < 2e-5;}, USER, {timeout: 10000});
  await settle(page);
}

try {
  const {page, cdp} = await openPage();
  // ---- MapLibre's handlers are on (nothing disabled without a reason).
  const handlers = await page.evaluate(() => ({
    dragPan: groundMap.dragPan.isEnabled(), dragRotate: groundMap.dragRotate.isEnabled(), scrollZoom: groundMap.scrollZoom.isEnabled(),
    doubleClickZoom: groundMap.doubleClickZoom.isEnabled(), touchZoomRotate: groundMap.touchZoomRotate.isEnabled(), touchPitch: groundMap.touchPitch.isEnabled(),
    keyboard: groundMap.keyboard.isEnabled(), maxPitch: groundMap.getMaxPitch(),
  }));
  check(Object.entries(handlers).every(([k, v]) => k === 'maxPitch' || v === true) && handlers.maxPitch === 60, `MapLibre's gesture handlers are all on, tilt up to 60 degrees (${JSON.stringify(handlers)})`);

  // ---- One finger pans the ground with it and ends following.
  await follow(page);
  {
    const before = await state(page);
    const grabbed = await page.evaluate(() => groundMap.unproject([195, 420]).toArray());
    await touch(cdp, 'touchStart', [[195, 420]]);
    for (let i = 1; i <= 8; i++) await touch(cdp, 'touchMove', [[195 + 4 * i, 420 - 12 * i]]);
    await sleep(120);
    const at = await page.evaluate(g => groundMap.project(g), grabbed);
    await touch(cdp, 'touchEnd', []);await settle(page);
    const after = await state(page);
    check(Math.hypot(at.x - 227, at.y - 324) < 3, `one finger: the ground under it stays under it (${at.x.toFixed(1)},${at.y.toFixed(1)} vs 227,324)`);
    check(after.follow === 'idle' && !near([after.lat, after.lon], [before.lat, before.lon], 10), `one finger pans and ends following (${after.follow})`);
    check(Math.abs(after.zoom - before.zoom) < 1e-6 && Math.abs(turn(before.bearing, after.bearing)) < 1e-6 && after.pitch === before.pitch, 'a pan does not zoom, turn or tilt');
  }

  // ---- A pinch while following: zooms, keeps following, the viewer stays in the middle.
  await follow(page);
  {
    const before = await state(page);
    await touch(cdp, 'touchStart', [[150, 420], [240, 420]]);
    for (let i = 1; i <= 8; i++) await touch(cdp, 'touchMove', [[150 - 9 * i, 420 + 2 * i], [240 + 9 * i, 420 + 3 * i]]);
    await sleep(100);
    const during = await state(page);
    await touch(cdp, 'touchEnd', []);await settle(page);
    const after = await state(page);
    check(after.zoom > before.zoom + 0.5, `a pinch zooms in (${before.zoom.toFixed(2)} -> ${after.zoom.toFixed(2)})`);
    check(after.follow === 'follow', `a pinch keeps following (${after.follow})`);
    check(near([during.lat, during.lon], USER, 3) && near([after.lat, after.lon], USER, 3), `the viewer stays in the middle through the pinch (${during.lat.toFixed(6)},${during.lon.toFixed(6)})`);
    check(Math.abs(turn(before.bearing, after.bearing)) < 1e-6, 'a pinch with a slight skew does not turn the map');
  }

  // ---- Not following: a pinch zooms about the fingers.
  {
    await page.evaluate(() => window.setGroundMapFollowUser(false));
    const mid = [150, 300], grabbed = await page.evaluate(p => groundMap.unproject(p).toArray(), mid);
    await touch(cdp, 'touchStart', [[110, 300], [190, 300]]);
    for (let i = 1; i <= 8; i++) await touch(cdp, 'touchMove', [[110 - 6 * i, 300], [190 + 6 * i, 300]]);
    await sleep(100);
    const at = await page.evaluate(g => groundMap.project(g), grabbed);
    await touch(cdp, 'touchEnd', []);await settle(page);
    check(Math.hypot(at.x - mid[0], at.y - mid[1]) < 3, `a pinch zooms about the fingers' midpoint (${at.x.toFixed(1)},${at.y.toFixed(1)} vs ${mid})`);
  }

  // ---- A twist turns the map (past a deliberate twist) and ends following.
  await follow(page);
  {
    const before = await state(page), c = [195, 400];
    const at = a => [[c[0] - 100 * Math.cos(a), c[1] - 100 * Math.sin(a)], [c[0] + 100 * Math.cos(a), c[1] + 100 * Math.sin(a)]];
    await touch(cdp, 'touchStart', at(0));
    for (let i = 1; i <= 10; i++) await touch(cdp, 'touchMove', at(0.05 * i));
    await sleep(100);await touch(cdp, 'touchEnd', []);await settle(page);
    const after = await state(page);
    check(Math.abs(turn(before.bearing, after.bearing)) > 10, `a two-finger twist turns the map (${before.bearing.toFixed(1)} -> ${after.bearing.toFixed(1)})`);
    check(after.follow === 'idle', 'turning ends following');
  }

  // ---- Two fingers sliding up together tilt the map, as in the 3D view.
  {
    await page.evaluate(() => groundMap.jumpTo({pitch: 0}));
    const before = await state(page);
    await touch(cdp, 'touchStart', [[130, 500], [260, 500]]);
    for (let i = 1; i <= 8; i++) await touch(cdp, 'touchMove', [[130, 500 - 10 * i], [260, 500 - 10 * i]]);
    await sleep(100);await touch(cdp, 'touchEnd', []);await settle(page);
    const after = await state(page);
    check(after.pitch > before.pitch + 20, `two fingers sliding up tilt the map (${before.pitch} -> ${after.pitch.toFixed(1)})`);
    check(Math.abs(after.zoom - before.zoom) < 1e-6, 'a tilt does not zoom');
    // The 3D view takes the 2D map's tilt.
    const tilt = await page.evaluate(async () => {
      const m = await import('/three/map-3d.js');const el = document.getElementById('gs26-map-3d'), map2d = document.getElementById('ground-map');
      const v = m.setMapViewMode(el, '3d', {map2d, lowPower: true});const phi = v.phi;m.setMapViewMode(el, '2d', {map2d});return phi;
    });
    check(Math.abs(tilt - after.pitch * Math.PI / 180) < 1e-6, `the 3D view opens with the 2D map's tilt (${tilt.toFixed(3)} rad)`);
    await page.evaluate(() => groundMap.jumpTo({pitch: 0}));
  }

  // ---- Double tap zooms in one level at the finger; a tap alone keeps following; two-finger tap zooms out.
  await follow(page);
  {
    await sleep(600);
    const before = await state(page);
    await touch(cdp, 'touchStart', [[195, 350]]);await touch(cdp, 'touchEnd', []);
    await sleep(700);
    check((await state(page)).follow === 'follow', 'a single tap keeps following');
    await touch(cdp, 'touchStart', [[195, 350]]);await touch(cdp, 'touchEnd', []);await sleep(80);
    await touch(cdp, 'touchStart', [[195, 350]]);await touch(cdp, 'touchEnd', []);
    await sleep(200);await settle(page);
    const zoomed = await state(page);
    check(Math.abs(zoomed.zoom - before.zoom - 1) < 0.05, `double tap zooms in one level (${before.zoom.toFixed(2)} -> ${zoomed.zoom.toFixed(2)})`);
    check(zoomed.follow === 'follow' && near([zoomed.lat, zoomed.lon], USER, 3), `double tap keeps following, the viewer in the middle (${zoomed.follow})`);
    await sleep(600);
    await touch(cdp, 'touchStart', [[150, 420], [240, 420]]);await touch(cdp, 'touchEnd', []);
    await sleep(200);await settle(page);
    const out = await state(page);
    check(Math.abs(zoomed.zoom - out.zoom - 1) < 0.05, `a two-finger tap zooms out one level (${zoomed.zoom.toFixed(2)} -> ${out.zoom.toFixed(2)})`);
  }

  // ---- Double tap held: dragging down zooms in.
  {
    await page.evaluate(() => window.setGroundMapFollowUser(false));await sleep(600);
    const before = await state(page);
    await touch(cdp, 'touchStart', [[195, 350]]);await touch(cdp, 'touchEnd', []);await sleep(80);
    await touch(cdp, 'touchStart', [[195, 350]]);
    for (let i = 1; i <= 8; i++) await touch(cdp, 'touchMove', [[195, 350 + 16 * i]]);
    await sleep(100);await touch(cdp, 'touchEnd', []);await settle(page);
    const after = await state(page);
    check(after.zoom > before.zoom + 0.5, `a double tap held and dragged down zooms in (${before.zoom.toFixed(2)} -> ${after.zoom.toFixed(2)})`);
  }

  // ---- Mouse: Shift-drag and right-drag turn and tilt; the wheel zooms.
  {
    await page.evaluate(() => groundMap.jumpTo({bearing: 0, pitch: 0}));
    const before = await state(page);
    await page.mouse.move(200, 400);await page.keyboard.down('Shift');await page.mouse.down();
    await page.mouse.move(250, 360, {steps: 5});await page.mouse.up();await page.keyboard.up('Shift');await settle(page);
    const shifted = await state(page);
    check(Math.abs(turn(before.bearing, shifted.bearing) - 40) < 1 && Math.abs(shifted.pitch - 20) < 1, `Shift-drag turns 0.8 and tilts 0.5 degrees a pixel (${shifted.bearing.toFixed(1)}, ${shifted.pitch.toFixed(1)})`);
    await page.mouse.move(200, 400);await page.mouse.down({button: 'right'});
    await page.mouse.move(150, 440, {steps: 5});await page.mouse.up({button: 'right'});await settle(page);
    const right = await state(page);
    check(Math.abs(turn(shifted.bearing, right.bearing)) > 5 && right.pitch < shifted.pitch, `right-drag turns and tilts (${right.bearing.toFixed(1)}, ${right.pitch.toFixed(1)})`);
    await page.mouse.move(200, 400);await page.mouse.wheel(0, -300);await sleep(400);await settle(page);
    check((await state(page)).zoom > right.zoom + 0.2, 'the wheel zooms');
  }
  await page.close();
} finally {
  await browser.close();
}
if (failures.length) {console.log(`FAIL ${failures.length}:\n  ${failures.join('\n  ')}`);process.exit(1);}
console.log('PASS 2D map gestures: handlers on, one-finger pan, pinch (about the fingers; on the viewer while following), twist, two-finger tilt (handed to 3D), double tap, two-finger tap, double tap held, Shift/right-drag turn and tilt, wheel');

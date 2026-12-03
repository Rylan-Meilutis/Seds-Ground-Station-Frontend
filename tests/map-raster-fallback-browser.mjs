// The 2D map's raster fallback (no WebGL) in a real browser at phone width, with the real 2D
// runtime (static/ground_map/, window.__gs26_prefer_raster_map as on native ARM Linux) and real
// touches (CDP); the same gestures as the MapLibre map (tests/map-2d-gestures-browser.mjs):
// - one finger grabs the ground and pans with a fling, and ends following;
// - a pinch zooms about the fingers with fractional zoom (the nearest tile level, scaled) and keeps
//   following with the viewer in the middle; a twist turns the map (the tiles turn with it) and
//   ends following; two fingers sliding up do nothing (no tilt without WebGL);
// - double tap zooms in a level, a two-finger tap zooms out, a double tap held zooms;
// - the wheel zooms at the cursor, a right-drag turns; the locate, compass and zoom buttons.
// Synthetic tiles only (no station or tile server).
import fs from 'node:fs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui = process.env.FRONTEND_ROOT || new URL('..', import.meta.url).pathname;
const runtime = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(d + '/' + f, 'utf8')).join(''))(ui + '/static/ground_map');
const ORIGIN = 'http://raster.localhost', PAD = [43.0008, -78.789], USER = [42.9958, -78.789];

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};
const sleep = ms => new Promise(r => setTimeout(r, ms));
let tile = null;
try {
  const page = await browser.newPage({viewport: {width: 390, height: 844}, hasTouch: true, isMobile: true});
  const errors = [];page.on('pageerror', e => errors.push(e.message));
  await page.route(ORIGIN + '/**', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/tiles/')) {await route.fulfill({contentType: 'image/png', body: tile});return;}
    await route.fulfill({contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><body style="margin:0;background:#0b1220"><div id="card" style="position:relative;width:390px;height:700px;overflow:hidden"><div id="ground-map" style="position:absolute;inset:0"></div></div></body>'});
  });
  await page.goto(ORIGIN + '/');
  tile = Buffer.from(await page.evaluate(() => {
    const c = document.createElement('canvas');c.width = c.height = 256;const g = c.getContext('2d');g.fillStyle = '#7d8a5a';g.fillRect(0, 0, 256, 256);
    g.strokeStyle = '#d6d3c8';g.lineWidth = 6;g.beginPath();g.moveTo(0, 60);g.lineTo(256, 120);g.stroke();
    return c.toDataURL('image/png').split(',')[1];
  }), 'base64');
  // No WebGL at all: the fallback is what this browser would get.
  await page.evaluate(() => {const original = HTMLCanvasElement.prototype.getContext;HTMLCanvasElement.prototype.getContext = function (kind, ...a) {return String(kind).startsWith('webgl') ? null : original.call(this, kind, ...a);};});
  await page.evaluate(() => {window.__gs26_prefer_raster_map = true;window.__gs26_disable_compass = true;});
  await page.addScriptTag({content: runtime});
  await page.evaluate(({PAD, ORIGIN}) => {
    window.__gs26_tile_cache_enabled = false;window.__gs26_tile_cache_disabled = true;
    window.__gs26_tiles_url = ORIGIN + '/tiles/{z}/{x}/{y}.jpg';
    window.setGroundMapRuntimeActive(true);
    window.initGroundMap(window.__gs26_tiles_url, PAD[0], PAD[1], 14, 18, 'Rocket');
  }, {PAD, ORIGIN});
  await page.waitForFunction(() => document.getElementById('ground-map').__gs26RasterControls, null, {timeout: 15000});
  const cdp = await page.context().newCDPSession(page);
  const touch = (type, points) => cdp.send('Input.dispatchTouchEvent', {type, touchPoints: points.map(([x, y], i) => ({x, y, id: i + 1}))});
  const state = () => page.evaluate(() => {
    const c = document.getElementById('ground-map'), v = rasterGestures.view(c), level = c.querySelector('.gs26-raster-tiles > div[style*="z-index: 1"]') || c.querySelector('.gs26-raster-tiles > div');
    return {...v, follow: window.getGroundMapViewState().follow, transform: level?.style.transform, level: Number(level?.dataset.level), tiles: c.querySelectorAll('.gs26-raster-tiles img').length,
      loaded: [...c.querySelectorAll('.gs26-raster-tiles img')].filter(i => i.complete && i.naturalWidth > 0).length};
  });
  const project = ll => page.evaluate(ll => {const c = document.getElementById('ground-map'), r = c.getBoundingClientRect(), p = rasterFallbackProject(rasterGestures.view(c), ll[0], ll[1]);return [p[0] + r.left, p[1] + r.top];}, ll);
  const unproject = p => page.evaluate(p => {const c = document.getElementById('ground-map'), r = c.getBoundingClientRect();return rasterFallbackUnproject(rasterGestures.view(c), p[0] - r.left, p[1] - r.top);}, p);
  const settle = () => sleep(700);
  const follow = async () => {
    await page.evaluate(({USER}) => {
      window.updateGroundMapMarkers(NaN, NaN, USER[0], USER[1]);
      rasterFallbackZoom = 15;mapBearingDeg = 0;orientationMode = 'north';window.setGroundMapFollowUser(true);renderRasterFallbackMap();
    }, {USER});
    await sleep(100);
  };
  const off = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);

  let s = await state();
  check(s.tiles > 4 && s.level === 14, `tiles at level 14 (${s.tiles}, level ${s.level})`);
  await sleep(300);s = await state();check(s.loaded > 4, `the tiles load (${s.loaded})`);
  check(await page.evaluate(() => !!document.querySelector('#ground-map .gs26-map-center-control') && !!document.querySelector('#ground-map .gs26-map-north-control') && !!document.querySelector('#ground-map .gs26-raster-zoom-in')), 'locate, compass and zoom buttons');

  // ---- One finger grabs the ground, ends following, flings on.
  await follow();
  {
    const start = [195, 420], grabbed = await unproject(start);
    await touch('touchStart', [start]);let at = start;
    for (let i = 1; i <= 8; i++) {at = [195 + 4 * i, 420 - 12 * i];await touch('touchMove', [at]);}
    await sleep(120);
    const now = await project(grabbed);
    await touch('touchEnd', []);await settle();
    s = await state();
    check(off(now, at) < 1.5, `one finger: the ground under it stays under it (${now.map(n => n.toFixed(1))} vs ${at})`);
    check(s.follow === 'idle', `one finger pans and ends following (${s.follow})`);
  }
  {
    // A fling needs the lift within RASTER_FLING.restMs (50 ms) of the last move; on a loaded
    // machine the CDP round trips can exceed that, so the flick is tried up to three times.
    let flung = false, moved = false, carried = 0;
    for (let attempt = 0; attempt < 3 && !flung; attempt++) {
      const before = await state();
      await touch('touchStart', [[195, 500]]);
      for (let i = 1; i <= 6; i++) {await touch('touchMove', [[195, 500 - 25 * i]]);await sleep(8);}
      await touch('touchEnd', []);
      const released = await state();await settle();
      const after = await state();
      moved = Math.abs(released.lat - before.lat) > 0;
      carried = after.lat - released.lat;
      flung = moved && Math.abs(carried) > 1e-6;
    }
    check(flung, `a quick release flings the map on (${carried.toExponential(2)} deg)`);
  }

  // ---- A pinch while following: zooms (fractional), keeps following, the viewer in the middle.
  await follow();
  {
    const before = await state();
    await touch('touchStart', [[150, 420], [240, 420]]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [[150 - 6 * i, 420 + 2 * i], [240 + 6 * i, 420 + 3 * i]]);
    await sleep(100);
    const during = await state();await touch('touchEnd', []);await settle();
    const after = await state();
    check(after.zoom > before.zoom + 0.5 && Math.abs(after.zoom - Math.round(after.zoom)) > 0.01, `a pinch zooms in, fractionally (${before.zoom.toFixed(2)} -> ${after.zoom.toFixed(2)})`);
    check(after.follow === 'follow', `a pinch keeps following (${after.follow})`);
    const mid = await project(USER);
    check(off(mid, [195, 350]) < 1, `the viewer stays in the middle (${mid.map(n => n.toFixed(1))})`);
    check(/scale\((0\.7|0\.8|0\.9|1\.[0-4])/.test(after.transform) && after.level === Math.round(after.zoom), `the nearest level drawn, scaled (${after.transform}, level ${after.level})`);
    check(during.zoom > before.zoom, 'the zoom follows the fingers as they move');
  }

  // ---- Not following: a pinch zooms about the fingers.
  {
    await page.evaluate(() => window.setGroundMapFollowUser(false));
    const mid = [150, 300], grabbed = await unproject(mid);
    await touch('touchStart', [[110, 300], [190, 300]]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [[110 - 6 * i, 300], [190 + 6 * i, 300]]);
    await sleep(100);const at = await project(grabbed);
    await touch('touchEnd', []);await settle();
    check(off(at, mid) < 1.5, `a pinch zooms about the fingers' midpoint (${at.map(n => n.toFixed(1))} vs ${mid})`);
  }

  // ---- A twist turns the map (and the tiles) about the fingers and ends following.
  await follow();
  {
    const c = [195, 400], at = a => [[c[0] - 100 * Math.cos(a), c[1] - 100 * Math.sin(a)], [c[0] + 100 * Math.cos(a), c[1] + 100 * Math.sin(a)]];
    await touch('touchStart', at(0));
    for (let i = 1; i <= 10; i++) await touch('touchMove', at(0.05 * i));
    await sleep(100);await touch('touchEnd', []);await settle();
    s = await state();
    const turned = ((s.bearing + 540) % 360) - 180;
    check(turned < -10, `a clockwise twist turns the map clockwise (bearing ${s.bearing.toFixed(1)})`);
    const rotate = Number(/rotate\((-?[\d.]+)deg\)/.exec(s.transform)?.[1]);
    check(Math.abs(((rotate + s.bearing) % 360 + 540) % 360 - 180) < 1e-3, `the tiles turn with the map (${s.transform})`);
    check(s.follow === 'idle', 'turning ends following');
    if (process.env.GS_UI_ARTIFACTS) await page.screenshot({path: process.env.GS_UI_ARTIFACTS + '/raster-fallback-turned.png'});
    check(await page.evaluate(() => !document.querySelector('#ground-map .gs26-map-north-control').hidden), 'the compass shows when the map is turned');
    await page.tap('#ground-map .gs26-map-north-control');await settle();
    s = await state();
    check(s.bearing === 0 && await page.evaluate(() => document.querySelector('#ground-map .gs26-map-north-control').hidden), 'the compass puts north up and hides');
  }

  // ---- Two fingers sliding up: no tilt in the raster fallback, nothing moves.
  {
    const before = await state();
    await touch('touchStart', [[130, 500], [260, 500]]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [[130, 500 - 10 * i], [260, 500 - 10 * i]]);
    await touch('touchEnd', []);await settle();
    const after = await state();
    check(after.lat === before.lat && after.lon === before.lon && after.zoom === before.zoom && after.bearing === before.bearing, 'two fingers sliding up change nothing (no tilt without WebGL)');
  }

  // ---- Double tap zooms in a level at the finger; a two-finger tap zooms out; a double tap held zooms.
  {
    await page.evaluate(() => {rasterFallbackZoom = 14;renderRasterFallbackMap();});
    const p = [120, 250], grabbed = await unproject(p);
    await touch('touchStart', [p]);await touch('touchEnd', []);await sleep(80);await touch('touchStart', [p]);await touch('touchEnd', []);await settle();
    s = await state();
    check(Math.abs(s.zoom - 15) < 1e-6, `double tap zooms in a level (${s.zoom})`);
    const at = await project(grabbed);check(off(at, p) < 1, `at the finger (${at.map(n => n.toFixed(1))})`);
    await sleep(600);
    await touch('touchStart', [[150, 300], [250, 300]]);await sleep(60);await touch('touchEnd', []);await settle();
    s = await state();check(Math.abs(s.zoom - 14) < 1e-6, `a two-finger tap zooms out a level (${s.zoom})`);
    await sleep(600);
    await touch('touchStart', [[195, 300]]);await touch('touchEnd', []);await sleep(80);await touch('touchStart', [[195, 300]]);
    for (let i = 1; i <= 8; i++) await touch('touchMove', [[195, 300 + 16 * i]]);
    await touch('touchEnd', []);await settle();
    s = await state();check(Math.abs(s.zoom - 15) < 0.05, `a double tap held and dragged 128 px down zooms in a level (${s.zoom.toFixed(3)})`);
  }

  // ---- A tap alone keeps following; the zoom buttons zoom a level and keep it.
  await follow();
  {
    await touch('touchStart', [[60, 600]]);await touch('touchEnd', []);await settle();
    check((await state()).follow === 'follow', 'a tap alone keeps following');
    await page.tap('#ground-map .gs26-raster-zoom-in');await settle();
    s = await state();check(Math.abs(s.zoom - 16) < 1e-6 && s.follow === 'follow', `the zoom-in button: a level, still following (${s.zoom})`);
    await page.tap('#ground-map .gs26-map-center-control');await settle();
    s = await state();check(s.follow === 'idle' && await page.evaluate(() => document.querySelector('#ground-map .gs26-map-center-control').dataset.mode) === 'idle', 'locate: following -> off (no compass here)');
    await page.tap('#ground-map .gs26-map-center-control');await settle();
    s = await state();check(s.follow === 'follow' && await page.evaluate(() => document.querySelector('#ground-map .gs26-map-center-control').dataset.mode) === 'follow', 'locate: off -> following, the filled arrow');
  }

  // ---- Mouse: the wheel zooms at the cursor; a right-drag turns.
  {
    await page.evaluate(() => {window.setGroundMapFollowUser(false);rasterFallbackZoom = 14;renderRasterFallbackMap();});
    const p = [300, 150], grabbed = await unproject(p);
    await page.mouse.move(...p);await page.mouse.wheel(0, -225);await settle();
    s = await state();check(Math.abs(s.zoom - 14.5) < 0.01, `the wheel zooms half a level (${s.zoom.toFixed(3)})`);
    const at = await project(grabbed);check(off(at, p) < 1, `at the cursor (${at.map(n => n.toFixed(1))})`);
    await page.mouse.move(195, 350);await page.mouse.down({button: 'right'});await page.mouse.move(245, 350, {steps: 5});await page.mouse.up({button: 'right'});await settle();
    s = await state();check(Math.abs(s.bearing - 40) < 0.5, `a right-drag 50 px right turns the map 40 degrees (${s.bearing.toFixed(1)})`);
  }
  check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'no horizontal scroll at phone width');
  check(errors.length === 0, `no page errors (${errors.join('; ')})`);
} finally {await browser.close();}
if (failures.length) {console.log(`${failures.length} failed`);process.exit(1);}
console.log('PASS raster fallback map: pan with fling, pinch (fractional zoom, about the fingers; on the viewer while following), twist, no tilt, double tap, two-finger tap, double tap held, wheel, right-drag, locate, compass, zoom buttons');

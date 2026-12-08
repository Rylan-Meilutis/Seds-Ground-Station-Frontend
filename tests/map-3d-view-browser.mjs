// The 2D/3D switch keeps the view, and the 3D map renders wherever the view is, in a real browser
// with the real 2D map runtime (MapLibre + static/ground_map/) under the real map-3d.js:
//
// - Switching 2D -> 3D -> 2D keeps the centre (the viewer while following), the zoom (as the 3D
//   camera distance at the same ground scale), the bearing and the follow mode; nothing recentres
//   on the pad.
// - The locate button shows each mode (icon, data-mode, aria-pressed, label) in 2D and 3D, with
//   readable colours in a dark and a light theme; screenshots of the icons go to
//   GS_MAP_ICON_SCREENSHOT_DIR when it is set.
// - 3D at the viewer ~2 km from the pad (UB North Campus area), at the pad and with no location:
//   terrain and imagery render (many colours in the canvas, the ground's height varies), the
//   camera stays on the viewer, buildings stand at campus zoom, and the sky meets the ground in a
//   gradient (no hard horizon edge).
// - The build 44 blank 3D (only sky colour): no DEM from the station and an imagery tile request
//   that never answers. The ground still shows and the problem is logged.
//
// Fixtures (CI-deterministic, no station or tile server): imagery tiles are synthetic PNGs drawn
// per tile (field and road patterns), the DEM is a synthetic gs26.heightmap with hills (100 m of
// relief), the buildings a synthetic gs26.buildings reply of extruded blocks around the pad. They
// cover rendering and placement, not real elevation or real OpenStreetMap data: what a station
// serves for a real area is GroundStation26's own tests (terrain::tests, buildings).
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui = process.env.FRONTEND_ROOT || new URL('..', import.meta.url).pathname;
const three = ui + '/station_ui/rendering/three';
const shots = process.env.GS_MAP_ICON_SCREENSHOT_DIR || '';
const runtime = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(d + '/' + f, 'utf8')).join(''))(ui + '/static/ground_map');
const PAD = [43.0008, -78.789], USER = [42.9828, -78.789]; // the viewer ~2 km south of the pad
const ORIGIN = 'http://map3d.localhost';

/** A synthetic heightmap around a point: hills with 100 m of relief, in the station's encoding. */
function heightmap(lat, lon, {base = 170, scale = 1} = {}) {
  const size = 129, extent = 12000, bytes = Buffer.alloc(size * size * 2);
  for (let r = 0; r < size; r++) for (let c = 0; c < size; c++) {
    const e = -extent / 2 + c * extent / (size - 1), n = extent / 2 - r * extent / (size - 1);
    const h = scale * (40 + 35 * Math.sin(e / 900) * Math.cos(n / 1100) + 25 * Math.exp(-(((e - 1500) / 1400) ** 2 + ((n + 800) / 1000) ** 2)));
    bytes.writeUInt16LE(Math.round(h / 0.1), (r * size + c) * 2);
  }
  return {available: true, format: 'gs26.heightmap', version: 1, lat_deg: lat, lon_deg: lon, extent_m: extent, size, spacing_m: extent / (size - 1), zoom: 11,
    min_m: base, max_m: base + 110 * scale, encoding: 'u16le-base64', base_m: base, scale_m: 0.1, values: bytes.toString('base64'), exact_fraction: 1, coverage: 1, source: 'synthetic', attribution: 'Terrain: synthetic'};
}
/** Synthetic buildings around a point (z15 tiles of blocks, gs26-bldg-v1). */
function buildings(lat, lon, grid = 6) {
  const z = 15, n = 2 ** z, r = lat * Math.PI / 180, fx = (lon + 180) / 360 * n, fy = (1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2 * n;
  const tiles = [];let total = 0;
  for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
    const out = [0x47, 0x53, 0x42, 0x31], varint = v => {while (v >= 0x80) {out.push((v & 0x7f) | 0x80);v = Math.floor(v / 128);} out.push(v);};
    const zig = v => (v < 0 ? -2 * v - 1 : 2 * v), list = [];
    const step = Math.floor(3600 / grid);
    for (let i = 0; i < grid; i++) for (let j = 0; j < grid; j++) {const x = 300 + i * step, y = 300 + j * step;list.push({top: 8 + ((i + j) % 4) * 6, ring: [[x, y], [x + Math.min(300, step - 40), y], [x + Math.min(300, step - 40), y + Math.min(220, step - 40)], [x, y + Math.min(220, step - 40)]]});}
    varint(list.length);
    for (const b of list) {varint(b.top * 10);varint(0);varint(b.ring.length);let px = 0, py = 0;for (const [x, y] of b.ring) {varint(zig(x - px));varint(zig(y - py));px = x;py = y;}}
    tiles.push({x: Math.floor(fx) + dx, y: Math.floor(fy) + dy, count: list.length, data: Buffer.from(out).toString('base64')});total += list.length;
  }
  return {available: true, format: 'gs26.buildings', version: 1, encoding: 'gs26-bldg-v1-base64', tile_zoom: z, extent: 4096, lat_deg: lat, lon_deg: lon, radius_m: 6000, buildings: total, truncated: false, tiles, source: 'synthetic'};
}

const DARK = {'--gs26-panel-background': '#0b1220', '--gs26-button-background': '#111827', '--gs26-button-text': '#e5e7eb', '--gs26-border': '#334155'};
const LIGHT = {'--gs26-panel-background': '#ffffff', '--gs26-button-background': '#f1f5f9', '--gs26-button-text': '#0f172a', '--gs26-border': '#cbd5e1'};

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || (process.platform === 'darwin' ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : undefined),
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
let tilePngs = null;
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};

async function openPage({hangTiles = false} = {}) {
  const page = await browser.newPage({viewport: {width: 430, height: 900}});
  page.on('pageerror', e => console.log('pageerror:', e.message));
  // Every tile request that reaches the network, in order.
  page.tileRequests = [];
  await page.route(ORIGIN + '/**', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/tiles/')) {
      page.tileRequests.push(url.pathname);
      if (hangTiles) return; // a request that never answers
      const [, , z, x, y] = url.pathname.replace('.jpg', '').split('/').map(Number);
      await route.fulfill({contentType: 'image/png', body: tilePngs[(x * 7 + y * 13 + z) % tilePngs.length]});return;
    }
    if (url.pathname.startsWith('/three/')) {
      const file = three + url.pathname.slice('/three'.length);
      if (fs.existsSync(file)) {await route.fulfill({contentType: 'text/javascript', body: fs.readFileSync(file)});return;}
      await route.fulfill({status: 404});return;
    }
    await route.fulfill({contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><body style="margin:0;background:#0b1220"><div id="card" style="position:relative;width:430px;height:760px;overflow:hidden"><div id="ground-map" style="position:absolute;inset:0"></div><div id="gs26-map-3d" style="display:none;position:absolute;inset:0"></div></div></body>'});
  });
  await page.goto(ORIGIN + '/');
  if (!tilePngs) {
    tilePngs = (await page.evaluate(() => ['#7d8a5a', '#8c7c58', '#5f7a4e', '#9a9070'].map((base, k) => {
      const c = document.createElement('canvas');c.width = c.height = 256;const g = c.getContext('2d');g.fillStyle = base;g.fillRect(0, 0, 256, 256);
      for (let i = 0; i < 9; i++) {g.fillStyle = ['#4b5d3a', '#b9ae8c', '#6e8f57', '#3f4f33'][(i + k) % 4];g.fillRect((i * 53 + k * 31) % 220, (i * 97 + k * 17) % 220, 30 + (i * 13) % 50, 20 + (i * 29) % 40);}
      g.strokeStyle = '#d6d3c8';g.lineWidth = 6;g.beginPath();g.moveTo(0, 40 + k * 50);g.lineTo(256, 90 + k * 30);g.stroke();
      return c.toDataURL('image/png').split(',')[1];
    }))).map(b => Buffer.from(b, 'base64'));
  }
  await page.addScriptTag({path: ui + '/static/vendor/maplibre-gl/maplibre-gl.js'});
  await page.addScriptTag({content: runtime});
  await page.evaluate(({PAD, ORIGIN}) => {
    window.__gs26_tile_cache_enabled = false;window.__gs26_tile_cache_disabled = true;
    window.__gs26_tiles_url = ORIGIN + '/tiles/{z}/{x}/{y}.jpg';
    window.setGroundMapRuntimeActive(true);
    window.initGroundMap(window.__gs26_tiles_url, PAD[0], PAD[1], 14, 18, 'Rocket');
  }, {PAD, ORIGIN});
  await page.waitForFunction(hang => {const m = groundMap;return m && (hang || m.loaded()) && document.querySelector('#ground-map .gs26-map-center-control');}, hangTiles, {timeout: 30000});
  return page;
}

const setTheme = (page, vars) => page.evaluate(vars => {for (const [k, v] of Object.entries(vars)) document.documentElement.style.setProperty(k, v);document.body.style.background = vars['--gs26-panel-background'];}, vars);
const setUser = (page, at) => page.evaluate(at => {
  window.__gs26_user_lat = at ? at[0] : undefined;window.__gs26_user_lon = at ? at[1] : undefined;
  if (at) window.updateGroundMapMarkers(NaN, NaN, at[0], at[1]);
  window.dispatchEvent(new CustomEvent('gs26-map-markers'));
}, at);
const view2d = page => page.evaluate(() => window.getGroundMapViewState());
/** Switches like map_3d.rs view_js + terrain_js: the module, then the station's terrain around `centre`. */
const to3d = (page, {dem = true, centre = PAD, hmDoc = null, bldDoc = null} = {}) => page.evaluate(async ({dem, centre, hm, PAD, bld}) => {
  const m = await import('/three/map-3d.js');window.__m = m;
  const el = document.getElementById('gs26-map-3d'), map2d = document.getElementById('ground-map');
  const view = m.setMapViewMode(el, '3d', {map2d, lowPower: true});window.__view = view;
  view.setOrigin([PAD[0], PAD[1], null]);
  view.setTerrain(dem ? hm : {available: false, reason: 'no DEM tiles cached for this area'}, {}, centre);
  view.setBuildings(bld);
  return true;
}, {dem, centre, hm: hmDoc || heightmap(centre[0], centre[1]), PAD, bld: bldDoc || buildings(PAD[0], PAD[1])});
const to2d = page => page.evaluate(() => {window.__m.setMapViewMode(document.getElementById('gs26-map-3d'), '2d', {map2d: document.getElementById('ground-map')});return window.getGroundMapViewState();});
const near = (a, b, metres) => Math.hypot((a[0] - b[0]) * 111320, (a[1] - b[1]) * 111320 * Math.cos(a[0] * Math.PI / 180)) <= metres;
const bearingClose = (a, b, tol = 0.5) => Math.abs(((a - b + 540) % 360) - 180) <= tol;

/** Canvas facts after a synchronous render: distinct colours, the user's screen position and the horizon. */
const canvasFacts = page => page.evaluate(() => {
  const v = window.__view;v.render();
  const gl = v.renderer.getContext(), w = gl.drawingBufferWidth, h = gl.drawingBufferHeight, px = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
  const colours = new Set();for (let i = 0; i < px.length; i += 4 * 37) colours.add((px[i] >> 3) << 10 | (px[i + 1] >> 3) << 5 | (px[i + 2] >> 3));
  const u = v.userPosition(), rect = v.host.getBoundingClientRect();
  let userAt = null;if (u) {const p = new v.camera.position.constructor(u[0], u[1], u[2]).project(v.camera);userAt = [(p.x + 1) / 2 * rect.width, (1 - p.y) / 2 * rect.height];}
  // The horizon: the ground point at the visible horizon along the view (where the ground ends in
  // the haze), and the pixels just above and below it.
  const camHeight = v.camera.position.y - v.heightAt(v.camera.position.x, v.camera.position.z);
  const dir = v.target.clone().sub(v.camera.position);dir.y = 0;dir.setLength(Math.min(v.scene.fog.far, window.__m.horizonDistance(camHeight)) * 0.97);
  const far = v.target.clone().add(dir);far.y = v.heightAt(far.x, far.z);const fp = far.clone().project(v.camera);
  const hy = Math.round((1 - fp.y) / 2 * h), hx = Math.round(w / 2), pick = y => {const i = ((h - 1 - y) * w + hx) * 4;return [px[i], px[i + 1], px[i + 2]];};
  // The largest colour step between neighbouring rows across the horizon (a hard edge is one big step).
  let step = 0;if (hy > 12 && hy < h - 12) for (let y = hy - 12; y < hy + 12; y++) {const a = pick(y), b = pick(y + 1);step = Math.max(step, ...[0, 1, 2].map(k => Math.abs(a[k] - b[k])));}
  const horizon = hy > 12 && hy < h - 12 ? {above: pick(hy - 6), below: pick(hy + 6), sky: pick(2), step} : null;
  const ci = (Math.round(h / 2) * w + Math.round(w / 2)) * 4, sky = [1, 3, 5].map(k => parseInt(window.__m.SKY_HORIZON.slice(k, k + 2), 16));
  const centreIsGround = Math.max(...[0, 1, 2].map(k => Math.abs(px[ci + k] - sky[k]))) > 20;
  return {colours: colours.size, horizon, centreIsGround, userAt, size: [rect.width, rect.height], source: v.host.dataset.terrainSource, follow: v.follow, state: v.viewState(),
    heights: [[0, 0], [1500, -800], [-2500, 2000], [3000, 3000]].map(([x, z]) => v.heightAt(x, z)), buildingsShown: Number(v.host.dataset.buildingsShown || 0), log: [...(window.__gs26_map3d_log || [])]};
});
const locateState = (page, sel) => page.evaluate(sel => {
  const b = document.querySelector(sel);if (!b) return null;const cs = getComputedStyle(b);
  return {mode: b.dataset.mode, pressed: b.getAttribute('aria-pressed'), label: b.getAttribute('aria-label'), title: b.title, bg: cs.backgroundColor, fg: cs.color, svg: !!b.querySelector('svg'), fill: b.querySelector('svg path')?.getAttribute('fill')};
}, sel);
const rgb = s => s.match(/\d+(\.\d+)?/g).slice(0, 3).map(Number);
const lum = c => {const v = c.map(x => x / 255).map(x => x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];};
const contrast = (a, b) => {const [x, y] = [lum(rgb(a)), lum(rgb(b))].sort((p, q) => q - p);return (x + 0.05) / (y + 0.05);};
const L2D = '#ground-map .gs26-map-center-control', L3D = '.gs26-map3d-locate';

try {
  // ---- 1. Tracking the viewer 2 km from the pad: 2D -> 3D -> 2D keeps the view and the mode.
  {
    const page = await openPage();
    await setTheme(page, DARK);
    await setUser(page, USER);
    const idle = await locateState(page, L2D);
    check(idle.mode === 'idle' && idle.pressed === 'false' && /^Not following/.test(idle.label) && idle.fill === 'none', `2D locate off: outline icon, aria-pressed false, "${idle.label}"`);
    await page.evaluate(() => groundMap.jumpTo({zoom: 15.4}));
    await page.click(L2D);
    await page.waitForFunction(USER => {const s = window.getGroundMapViewState();return s.follow === 'follow' && Math.abs(s.lat - USER[0]) < 2e-5;}, USER, {timeout: 10000});
    const following = await locateState(page, L2D);
    check(following.mode === 'follow' && following.pressed === 'true' && /^Following your location/.test(following.label) && following.fill === 'currentColor', `2D locate following: filled icon, aria-pressed true, "${following.label}"`);
    check(following.bg !== idle.bg && contrast(following.fg, following.bg) >= 4.5, `2D following has its own background (${following.bg}) with contrast ${contrast(following.fg, following.bg).toFixed(1)}`);
    if (shots) {await page.locator(L2D).screenshot({path: `${shots}/locate-2d-follow-dark.png`});}
    const before = await view2d(page);
    await to3d(page);
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem' && window.__view.host.dataset.imageryReady === 'true', null, {timeout: 20000});
    const f = await canvasFacts(page);
    check(f.follow === 'follow', '3D keeps following the viewer');
    check(near([f.state.lat, f.state.lon], USER, 5), `3D centre stays on the viewer (${f.state.lat.toFixed(5)},${f.state.lon.toFixed(5)}), not the pad`);
    check(Math.abs(f.state.zoom - before.zoom) < 0.02, `3D ground scale matches 2D zoom ${before.zoom.toFixed(2)} (3D ${f.state.zoom.toFixed(2)})`);
    check(bearingClose(f.state.bearing, before.bearing), `3D bearing kept (${before.bearing.toFixed(1)})`);
    check(f.userAt && Math.abs(f.userAt[0] - f.size[0] / 2) < 4 && Math.abs(f.userAt[1] - f.size[1] / 2) < 4, `the viewer is at the centre of the 3D view (${f.userAt?.map(v => v.toFixed(0))})`);
    check(f.colours > 40, `terrain and imagery render at the viewer (${f.colours} colours, not one fill)`);
    check(new Set(f.heights.map(h => Math.round(h))).size >= 3 && Math.max(...f.heights) - Math.min(...f.heights) > 20, `the ground's height varies (${f.heights.map(h => h.toFixed(0)).join(', ')} m)`);
    const l3 = await locateState(page, L3D);
    check(l3.mode === 'follow' && l3.pressed === 'true' && l3.label === following.label && l3.bg === following.bg, '3D locate button shows the same mode, label and colours as 2D');
    if (shots) {await page.locator(L3D).screenshot({path: `${shots}/locate-3d-follow-dark.png`});await page.locator('#card').screenshot({path: `${shots}/map-3d-viewer.png`});}
    const back = await to2d(page);
    check(near([back.lat, back.lon], USER, 5) && back.follow === 'follow', `back in 2D: still on the viewer and following (${back.follow})`);
    check(Math.abs(back.zoom - before.zoom) < 0.02 && bearingClose(back.bearing, before.bearing), `back in 2D: zoom ${back.zoom.toFixed(2)} and bearing ${back.bearing.toFixed(1)} kept`);
    const l2back = await locateState(page, L2D);
    check(l2back.mode === 'follow' && l2back.pressed === 'true', '2D locate button still shows following');
    await page.close();
  }

  // ---- 2. Not following, panned away and turned: the view is kept both ways; the 3D pan comes back to 2D.
  {
    const page = await openPage();
    await setTheme(page, LIGHT);
    await setUser(page, USER);
    const spot = [43.0102, -78.7712];
    await page.evaluate(spot => {window.setGroundMapBearing(52);groundMap.jumpTo({center: [spot[1], spot[0]], zoom: 14.2, bearing: 52});window.rememberMapView?.();}, spot);
    const before = await view2d(page);
    check(before.follow === 'idle' && near([before.lat, before.lon], spot, 2), '2D not following, away from the pad');
    if (shots) {await page.locator(L2D).screenshot({path: `${shots}/locate-2d-idle-light.png`});}
    const idle = await locateState(page, L2D);
    check(contrast(idle.fg, idle.bg) >= 4.5, `light theme: the off icon reads on its button (contrast ${contrast(idle.fg, idle.bg).toFixed(1)})`);
    await to3d(page, {centre: spot});
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem', null, {timeout: 20000});
    let f = await canvasFacts(page);
    check(f.follow === 'idle' && near([f.state.lat, f.state.lon], spot, 5), `3D opens on the same spot, not the pad (${f.state.lat.toFixed(4)},${f.state.lon.toFixed(4)})`);
    check(Math.abs(f.state.zoom - before.zoom) < 0.02 && bearingClose(f.state.bearing, before.bearing), '3D keeps zoom and bearing');
    const l3 = await locateState(page, L3D);
    check(l3.mode === 'idle' && l3.pressed === 'false' && contrast(l3.fg, l3.bg) >= 4.5, '3D off: outline icon, readable in the light theme');
    if (shots) {await page.locator(L3D).screenshot({path: `${shots}/locate-3d-idle-light.png`});}
    // Heading up in 3D (a compass answers): the third icon.
    await page.evaluate(() => {window.__gs26_user_heading_deg = 120;window.dispatchEvent(new CustomEvent('gs26-user-heading'));window.__view.setFollowMode('user-up');});
    const up = await locateState(page, L3D);
    check(up.mode === 'user-up' && up.pressed === 'true' && /heading up/.test(up.label) && contrast(up.fg, up.bg) >= 4.5, `3D heading up: its own icon, "${up.label}"`);
    if (shots) {await page.locator(L3D).screenshot({path: `${shots}/locate-3d-user-up-light.png`});await page.evaluate(() => window.__view.setFollowMode('follow'));await page.locator(L3D).screenshot({path: `${shots}/locate-3d-follow-light.png`});}
    await page.evaluate(() => window.__view.setFollowMode('idle'));
    // Pan in 3D, then back to 2D: the 2D map shows where 3D was.
    const moved = await page.evaluate(() => {const v = window.__view;v.target.x += 900;v.target.z -= 400;v.bearing = 75;v.render();return v.viewState();});
    const back = await to2d(page);
    check(near([back.lat, back.lon], [moved.lat, moved.lon], 5) && bearingClose(back.bearing, 75) && back.follow === 'idle', '3D pan and turn carry back to 2D');
    if (shots) {await setTheme(page, DARK);await page.locator(L2D).screenshot({path: `${shots}/locate-2d-idle-dark.png`});
      await page.evaluate(() => {window.setGroundMapFollowUser(true);window.setGroundMapOrientationMode('user');});await page.locator(L2D).screenshot({path: `${shots}/locate-2d-user-up-dark.png`});
      await setTheme(page, LIGHT);await page.locator(L2D).screenshot({path: `${shots}/locate-2d-user-up-light.png`});
      await page.evaluate(() => window.setGroundMapOrientationMode('north'));await page.locator(L2D).screenshot({path: `${shots}/locate-2d-follow-light.png`});}
    await page.close();
  }

  // ---- 3. At the pad: terrain, buildings at campus zoom, a horizon that fades into the sky.
  {
    const page = await openPage();
    await setUser(page, PAD);
    await page.evaluate(() => groundMap.jumpTo({zoom: 15.6}));
    await page.click(L2D);
    await to3d(page);
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem' && window.__view.host.dataset.imageryReady === 'true', null, {timeout: 20000});
    await page.waitForFunction(() => {window.__view.invalidate();return Number(window.__view.host.dataset.buildingsShown) > 0;}, null, {timeout: 10000});
    let f = await canvasFacts(page);
    check(near([f.state.lat, f.state.lon], PAD, 5) && f.colours > 40, `3D at the pad renders terrain and imagery (${f.colours} colours)`);
    check(f.buildingsShown > 0, `buildings stand at campus zoom (${f.buildingsShown} shown)`);
    // Station markers never float: the GS (a GPS altitude 120 m above the ground) inside a building
    // stands on its roof, the RRLS (no altitude) and the pad on the ground; the viewer stays at its
    // real height (80 m above the ground, an ellipsoid altitude as Android and browsers give).
    const heights = await page.evaluate(async ({PAD}) => {
      const v = window.__view, {geoidUndulation} = await import('/three/terrain.js');
      // The first building near the pad: the GS stands at its footprint's centre.
      const e = v.buildings.entries.slice().sort((a, b) => Math.hypot(...a.frame.centre) - Math.hypot(...b.frame.centre))[0], ring = e.tile.buildings[0].ring;
      let cx = 0, cz = 0;for (let k = 0; k < ring.length; k += 2) {const p = e.frame.map(ring[k], ring[k + 1]);cx += p[0] / (ring.length / 2);cz += p[1] / (ring.length / 2);}
      const gs = v.gpsOf(cx, cz), rrls = [PAD[0] - 0.0031, PAD[1] + 0.0042];
      const groundMsl = (lat, lon) => {const l = v.local(lat, lon, v.origin[2]);return v.heightAt(l[0], l[2]) + v.origin[2];};
      window.__gs26_pending_stations = [{role: 'pad', lat: PAD[0], lon: PAD[1], live: false},
        {role: 'gs', lat: gs[0], lon: gs[1], live: true, alt_m: groundMsl(...gs) + 120, alt_ref: 'mean_sea_level'},
        {role: 'rrls', lat: rrls[0], lon: rrls[1], live: true, alt_m: null, alt_ref: 'unknown'}];
      window.dispatchEvent(new CustomEvent('gs26-map-stations'));
      window.__gs26_user_alt = groundMsl(PAD[0], PAD[1]) + 80 + geoidUndulation(PAD[0], PAD[1]);window.__gs26_user_alt_ref = 'ellipsoid';
      v.readPositions();v.rebuildGuide();v.target.set(cx, v.heightAt(cx, cz), cz);v.distance = 1200;
      for (let i = 0; i < 20; i++) v.render();
      const world = name => {const o = v.stationGroup.getObjectByName(name);if (!o) return null;const p = new o.position.constructor();o.parent.getWorldPosition(p);return p;};
      const at = name => {const p = world(name);return p && {y: p.y, ground: v.heightAt(p.x, p.z), roof: v.buildings.roofAt(p.x, p.z)?.height ?? null};};
      const res = {gs: at('station-gs'), rrls: at('station-rrls'), pad: at('pad-marker'), gsLabel: v.stationLabelData.find(x => x.role === 'gs')?.label,
        drops: v.stationGroup.children.flatMap(c => c.children).filter(o => /^drop-/.test(o.name)).length,
        userAbove: Number(v.host.dataset.userAboveGround), userDrop: !!v.world.getObjectByName('drop-user'), userLabel: v.host.querySelector('.gs26-map3d-user-height')?.textContent};
      // Buildings off: the GS is on the ground under the building.
      v.setBuildingsEnabled(false);v.render();res.gsOff = at('station-gs');v.setBuildingsEnabled(true);v.render();
      return res;
    }, {PAD});
    check(heights.gs && heights.gs.roof > heights.gs.ground + 5 && Math.abs(heights.gs.y - heights.gs.roof) < 0.01, `GS inside a building stands on its roof (y ${heights.gs?.y.toFixed(1)}, roof ${heights.gs?.roof?.toFixed(1)}, ground ${heights.gs?.ground.toFixed(1)}), not at its GPS altitude 120 m up`);
    check(heights.gsLabel === 'GS' && heights.drops === 0, `no height readout or drop line for a station ("${heights.gsLabel}")`);
    check(heights.gsOff && Math.abs(heights.gsOff.y - heights.gsOff.ground) < 0.01, `buildings off: the GS stands on the ground (${heights.gsOff?.y.toFixed(1)} vs ${heights.gsOff?.ground.toFixed(1)})`);
    check(heights.rrls && Math.abs(heights.rrls.y - Math.max(heights.rrls.ground, heights.rrls.roof ?? -Infinity)) < 0.01, 'RRLS stands on the ground (or a roof there)');
    check(heights.pad && Math.abs(heights.pad.y - Math.max(heights.pad.ground, heights.pad.roof ?? -Infinity)) < 0.01, 'the pad stands on the ground (or a roof there)');
    // The owner's default view (iPhone, 05/07): the GS a few hundred metres behind the pad. Their
    // badges do not overlap: the GS's stacks above with a leader line.
    const badges = await page.evaluate(async ({PAD}) => {
      const v = window.__view, saved = window.__gs26_pending_stations;
      window.__gs26_pending_stations = [{role: 'pad', lat: PAD[0], lon: PAD[1], live: false}, {role: 'gs', lat: PAD[0] + 0.0025, lon: PAD[1] - 0.0004, live: false}];
      window.dispatchEvent(new CustomEvent('gs26-map-stations'));
      v.setFollowMode('idle');const l = v.local(PAD[0], PAD[1], v.origin[2]);v.target.set(l[0], v.heightAt(l[0], l[2]), l[2]);v.bearing = 0;v.phi = 1.42;v.distance = 6000;v.render();
      const rect = role => {const d = v.host.querySelector(`.gs26-map3d-station[data-station="${role}"]`);const r = d.getBoundingClientRect();return {x0: r.left, x1: r.right, y0: r.top, y1: r.bottom, shown: d.style.display !== 'none', lift: Number(d.dataset.lift), lead: d.style.getPropertyValue('--gs26-lead'), svg: !!d.querySelector('svg path'), group: d.dataset.group || '', border: getComputedStyle(d).borderTopStyle, partBorders: [...d.querySelectorAll('b')].map(b => getComputedStyle(b).borderLeftStyle)};};
      const out = {pad: rect('pad'), gs: rect('gs')};
      window.__gs26_pending_stations = saved;window.dispatchEvent(new CustomEvent('gs26-map-stations'));
      return out;
    }, {PAD});
    const apart = (a, b) => a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
    // Close on screen: one badge for both (pad first); else two that do not overlap, the GS's stacked over the pad's.
    const grouped = badges.pad.shown && !badges.gs.shown && badges.pad.group === 'pad,gs';
    check(grouped || (badges.pad.shown && badges.gs.shown && apart(badges.pad, badges.gs)), `GS and Pad badges do not overlap at a low tilt (${grouped ? 'one grouped badge' : `GS lifted ${badges.gs.lift} px, leader ${badges.gs.lead}`})`);
    check(grouped ? badges.pad.svg : badges.gs.lift > 0 && parseFloat(badges.gs.lead) > 0 && badges.gs.y1 <= badges.pad.y0 && badges.gs.svg && badges.pad.svg, 'the GS badge joins or stacks over the pad\'s; the badges show their glyphs');
    check(![badges.pad.border, ...badges.pad.partBorders].includes('dashed'), `no dashed badge borders (${badges.pad.border}, ${badges.pad.partBorders})`);
    // The viewer standing at the pad (map-feedback-5: the Pad badge was hidden under the blue
    // dot): the badge moves off the dot and shows its whole name.
    await setUser(page, PAD);
    const atPad = await page.evaluate(async ({PAD}) => {
      const v = window.__view, saved = window.__gs26_pending_stations;
      window.__gs26_pending_stations = [{role: 'pad', lat: PAD[0], lon: PAD[1], live: false}];
      window.dispatchEvent(new CustomEvent('gs26-map-stations'));
      v.readPositions?.();v.setFollowMode('idle');const l = v.local(PAD[0], PAD[1], v.origin[2]);v.target.set(l[0], v.heightAt(l[0], l[2]), l[2]);v.bearing = 0;v.phi = 1.42;v.distance = 6000;v.render();
      const d = v.host.querySelector('.gs26-map3d-station[data-station="pad"]'), r = d.getBoundingClientRect(), span = d.querySelector('span'), sr = span.getBoundingClientRect();
      const u = v.userEl.getBoundingClientRect(), dot = {x: u.left + u.width / 2, y: u.top + u.height / 2};
      const out = {shown: d.style.display !== 'none', text: span.textContent, clipped: span.scrollWidth > span.clientWidth + 1 || sr.right > r.right + 0.5 || sr.left < r.left - 0.5,
        userShown: v.userEl.style.display !== 'none', overDot: dot.x > r.left - 11 && dot.x < r.right + 11 && dot.y > r.top - 11 && dot.y < r.bottom + 11, lift: Number(d.dataset.lift)};
      // The viewer's height under the dot (iPhone audit: "GS · 42 m [dot] ground") is not covered either.
      const hl = v.userHeightEl, hr = hl.getBoundingClientRect();
      out.heightText = hl.style.display === 'none' ? '' : hl.textContent;
      out.overHeight = !!out.heightText && r.left < hr.right && hr.left < r.right && r.top < hr.bottom && hr.top < r.bottom;
      window.__gs26_pending_stations = saved;window.dispatchEvent(new CustomEvent('gs26-map-stations'));
      return out;
    }, {PAD});
    check(atPad.shown && atPad.userShown && !atPad.overDot && atPad.text === 'Pad' && !atPad.clipped, `with the viewer at the pad the Pad badge shows its whole name off the dot (lifted ${atPad.lift} px, ${JSON.stringify(atPad)})`);
    check(/above ground/.test(atPad.heightText) && !atPad.overHeight, `the badge keeps off the viewer's height label too (${JSON.stringify(atPad)})`);
    check(Math.abs(heights.userAbove - 80) <= 2 && heights.userDrop && /80 m above ground/.test(heights.userLabel || ''), `the viewer's ellipsoid altitude converts: ${heights.userAbove} m above ground ("${heights.userLabel}")`);
    await page.evaluate(() => {window.__gs26_user_alt = null;const v = window.__view;v.readPositions();v.rebuildGuide();v.render();});
    const clamped = await page.evaluate(() => ({alt: window.__view.host.dataset.userAltitude, drop: !!window.__view.world.getObjectByName('drop-user')}));
    check(clamped.alt === 'none' && !clamped.drop, 'no altitude: the viewer sits on the ground (data-user-altitude="none")');
    if (shots) {await page.evaluate(() => {const v = window.__view;v.setFollowMode('idle');v.phi = 1.0;v.theta = -2.0;v.distance = 1400;v.render();});await page.waitForTimeout(300);await page.locator('#card').screenshot({path: `${shots}/map-3d-buildings.png`});}
    // Low and far: the horizon in view.
    await page.evaluate(() => {const v = window.__view;v.setFollowMode('idle');v.phi = 1.45;v.distance = 9000;v.render();});
    f = await canvasFacts(page);
    const hz = f.horizon;
    check(hz && hz.step <= 24, `no hard horizon edge: sky ${hz?.above} fades into the far ground ${hz?.below} (largest step between rows ${hz?.step})`);
    check(hz && hz.sky.join() !== hz.above.join(), `the sky is a gradient (top ${hz?.sky}, at the horizon ${hz?.above})`);
    if (shots) await page.locator('#card').screenshot({path: `${shots}/map-3d-pad-horizon.png`});
    // Low over the ground (camera ~360 m up): the ground and its imagery reach the visible horizon
    // (~68 km), the haze ends there, and ground 30 km out is still ground, not sky-coloured haze
    // (the ground used to stop at 6 km and the haze hid everything past ~23 km).
    const low = await page.evaluate(async () => {
      const v = window.__view, m = window.__m;v.setFollowMode('idle');v.target.set(0, v.heightAt(0, 0), 0);v.phi = 1.45;v.distance = 3000;v.bearing = 0;v.render();
      await v.terrain.ready;v.render();
      const height = v.camera.position.y - v.heightAt(v.camera.position.x, v.camera.position.z), seen = m.horizonDistance(height);
      let reach = 0;const p = v.terrain.group.getObjectByName('terrain-far-horizon').geometry.getAttribute('position');for (let i = 0; i < p.count; i++) reach = Math.max(reach, Math.hypot(p.getX(i), p.getZ(i)));
      const gl = v.renderer.getContext(), w = gl.drawingBufferWidth, h = gl.drawingBufferHeight, px = new Uint8Array(w * h * 4);gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
      const at = d => {const dir = v.target.clone().sub(v.camera.position);dir.y = 0;dir.setLength(d);const q = v.target.clone().add(dir);q.y = v.heightAt(q.x, q.z);const s = q.project(v.camera);
        const y = Math.round((1 - s.y) / 2 * h), i = ((h - 1 - y) * w + Math.round(w / 2)) * 4;return {y, rgb: [px[i], px[i + 1], px[i + 2]]};};
      const skyRgb = [1, 3, 5].map(k => parseInt(m.SKY_HORIZON.slice(k, k + 2), 16));
      return {height, seen, reach, fog: [v.scene.fog.near, v.scene.fog.far], ring: !!v.terrain.group.getObjectByName('terrain-far-horizon').material.map, at30: at(30000), at15: at(15000), skyRgb, farZooms: v.terrain.group.userData.farImageryZooms};
    });
    const rgbStep = (a, b) => Math.max(...a.map((x, k) => Math.abs(x - b[k])));
    check(low.reach >= low.seen && low.fog[1] >= low.seen * 0.75 && low.fog[1] <= low.reach, `low tilt: ground to ${Math.round(low.reach / 1000)} km covers the horizon at ${Math.round(low.seen / 1000)} km; haze ends at ${Math.round(low.fog[1] / 1000)} km`);
    check(low.ring && low.farZooms.length === 2, `the far rings have their own coarse imagery (zooms ${low.farZooms})`);
    check(rgbStep(low.at30.rgb, low.skyRgb) > 20 && rgbStep(low.at15.rgb, low.skyRgb) > 20, `ground 15 and 30 km out is drawn, not sky (${low.at15.rgb} / ${low.at30.rgb} vs sky ${low.skyRgb})`);
    if (shots) await page.locator('#card').screenshot({path: `${shots}/map-3d-low-horizon.png`});
    await page.close();
  }

  // ---- 3b. UB North as the live station serves it: a z11 grid with 14 m of relief (173.4-187.2 m)
  // and 1,822 buildings, on a phone (low power); the log has one line per success.
  {
    const page = await openPage();
    await setUser(page, PAD);
    await page.evaluate(() => groundMap.jumpTo({zoom: 15.6}));
    const flat = heightmap(PAD[0], PAD[1], {base: 173.4, scale: 13.8 / 110}), bld = buildings(PAD[0], PAD[1], 15);
    bld.tiles = bld.tiles.slice(0, 9);bld.buildings = bld.tiles.reduce((n, t) => n + t.count, 0);
    // 9 z15 tiles of 15 x 15 blocks: 2,025 buildings, about the 1,822 the station sends there.
    check(flat.max_m - flat.min_m < 15, `near-flat DEM (${(flat.max_m - flat.min_m).toFixed(1)} m of relief)`);
    await to3d(page, {hmDoc: flat, bldDoc: bld});
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem' && window.__view.host.dataset.imageryReady === 'true', null, {timeout: 20000});
    await page.evaluate(() => {const v = window.__view;v.setFollowMode('idle');v.target.set(0, v.heightAt(0, 0), 0);v.phi = 0.9;v.distance = 1500;v.invalidate();});
    await page.waitForFunction(() => {window.__view.invalidate();return Number(window.__view.host.dataset.buildingsShown) > 0;}, null, {timeout: 10000});
    // The same data again (a re-render, a status refresh): no second success line.
    await page.evaluate(({flat}) => {const v = window.__view;v.setTerrain(flat, {}, [flat.lat_deg, flat.lon_deg]);}, {flat});
    await page.waitForTimeout(800);
    const f = await canvasFacts(page);
    const count = k => f.log.filter(l => l.startsWith(k)).length;
    check(f.source === 'dem' && f.colours > 40, `UB North: DEM ground with imagery (${f.colours} colours)`);
    check(f.buildingsShown > 0 && Number(await page.evaluate(() => window.__view.host.dataset.buildings)) === bld.buildings, `UB North: ${bld.buildings} buildings decoded, ${f.buildingsShown} tiles shown at campus zoom`);
    check(count('info view-ready:') === 1 && count('info terrain-built:') === 1 && count('info imagery-loaded:') === 1 && count('info buildings-decoded:') === 1,
      `one log line per success: ${JSON.stringify(f.log)}`);
    check(!f.log.some(l => l.startsWith('warn ')), 'no warnings for a complete area');
    if (shots) await page.locator('#card').screenshot({path: `${shots}/map-3d-ub-north.png`});
    await page.close();
  }

  // ---- 3c. Real station heights: the replies a station sent for UB North (GET /api/terrain/heightmap,
  // 12 km at z11: 172.2-216.0 m; the inner 3 km at z13: 173.3-186.5 m), saved as fixtures. The mesh
  // the view draws carries those heights: the relief in its vertices (curvature removed) is the
  // documents' relief, and the height under each grid sample is the decoded value. Drawn at true
  // scale (no exaggeration), so 13 m over 3 km looks flat, as it is.
  {
    const page = await openPage();
    await setUser(page, PAD);
    const live = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/terrain-live/${name}.json`, import.meta.url)));
    const hm12 = live('heightmap-12km'), hm3 = live('heightmap-3km');
    const r = await page.evaluate(async ({hm12, hm3}) => {
      const m = await import('/three/map-3d.js'), t = await import('/three/terrain.js'), rs = await import('/three/replay-scene.js');window.__m = m;
      const el = document.getElementById('gs26-map-3d'), view = m.setMapViewMode(el, '3d', {map2d: document.getElementById('ground-map'), lowPower: true});window.__view = view;
      view.setFollowMode('idle');view.setOrigin([hm12.lat_deg, hm12.lon_deg, null]);view.setTerrain(hm12, {}, [hm12.lat_deg, hm12.lon_deg], hm3);
      for (let i = 0; i < 200 && view.host.dataset.terrainSource !== 'dem'; i++) await new Promise(r => setTimeout(r, 50));
      const relief = name => {const p = view.terrain.group.getObjectByName(name).geometry.getAttribute('position');let lo = Infinity, hi = -Infinity;
        for (let i = 0; i < p.count; i++) {const y = p.getY(i) - t.curvatureDrop(Math.hypot(p.getX(i), p.getZ(i)));lo = Math.min(lo, y);hi = Math.max(hi, y);}return [lo, hi];};
      // Every 9th sample of each grid (inside its edge): the drawn ground under it against the document's value.
      let worst = 0;
      for (const doc of [hm12, hm3]) {const d = t.decodeHeightmap(doc), n = d.size, step = d.extent_m / (n - 1);
        for (let row = 0; row < n; row += 9) for (let col = 0; col < n; col += 9) {
          const [lat, lon] = t.localToGps(d.lat, d.lon, -d.extent_m / 2 + col * step, d.extent_m / 2 - row * step), l = rs.gpsToLocal([lat, lon, d.heights[row * n + col]], view.origin);
          // The near grid replaces the 12 km grid in its square; its own edge is stitched onto the 12 km grid.
          if (doc === hm12 && Math.abs(l[0]) < 1600 && Math.abs(l[2]) < 1600) continue;
          if (row === 0 || col === 0 || row === n - 1 || col === n - 1) continue;
          worst = Math.max(worst, Math.abs(view.heightAt(l[0], l[2]) - l[1]));
        }}
      return {source: view.host.dataset.terrainSource, near: view.terrain.group.userData.near, nearRelief: relief('terrain-near'), farRelief: relief('terrain-far'), worst, origin: view.origin};
    }, {hm12, hm3});
    const span = ([lo, hi]) => hi - lo;
    check(r.source === 'dem' && r.near?.gridSize === 129, `the station's 12 km and 3 km heightmaps build the DEM ground with the near grid (${r.source}, near ${r.near?.gridSize})`);
    check(Math.abs(r.origin[2] - hm12.min_m) < 0.01, `with no track the scene sits at the DEM's lowest point (${r.origin[2]} m)`);
    check(Math.abs(span(r.farRelief) - (hm12.max_m - hm12.min_m)) < 1, `the 12 km mesh has the document's relief: ${span(r.farRelief).toFixed(1)} m (station ${(hm12.max_m - hm12.min_m).toFixed(1)} m)`);
    check(Math.abs(span(r.nearRelief) - (hm3.max_m - hm3.min_m)) < 1, `the near 3 km mesh has the document's relief: ${span(r.nearRelief).toFixed(1)} m (station ${(hm3.max_m - hm3.min_m).toFixed(1)} m)`);
    check(r.worst < 0.6, `the drawn ground under each sampled DEM value is that value (worst ${r.worst.toFixed(2)} m)`);
    await page.close();
  }

  // ---- 3d. Panning away and back: the ground comes back from the tile cache. Counted at the
  // network layer (every /tiles/ request the page makes); the 2D map's own caches are off here (as
  // in a WebView without the Cache API), so only the 3D view's cache can answer. The heightmaps are
  // handed in as map_3d.rs does (its own cache answers those: terrain_cache.rs).
  {
    const page = await openPage();
    // The 2D map's own requests (before 3D opens) are not the 3D view's.
    const start = page.tileRequests.length;
    await to3d(page);
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem', null, {timeout: 20000});
    await page.evaluate(async () => {const v = window.__view;await v.terrain.ready;for (let i = 0; i < 400 && v.clipmap && (v.clipmap.queue.length || v.clipmap.running || v.clipmap.pending()); i++) {v.render();await new Promise(r => setTimeout(r, 25));}});
    page.tileRequests.splice(0, start);
    const first = page.tileRequests.length;
    /** Moves the view's centre east by `dx` metres, fetches the ground the view asks for (as map_3d.rs) and waits for its imagery. */
    const moveTo = async dx => {
      const centre = await page.evaluate(dx => {const v = window.__view;v.setFollowMode('idle');v.target.x = dx;v.target.z = 0;v.render();return v.wantedTerrainCentre();}, dx);
      return page.evaluate(async ({centre, doc}) => {
        const v = window.__view, before = v.terrain;
        v.setTerrain(doc, v.status, centre);
        for (let i = 0; i < 400 && (v.terrain === before || v.terrain?.placeholder); i++) await new Promise(r => setTimeout(r, 25));
        // Right after the new ground is built, before any tile: every texture already shows imagery.
        const shown = ['terrain-near', 'terrain-far', 'terrain-far-mid', 'terrain-far-horizon'].map(n => !!v.terrain.group.getObjectByName(n)?.material.map);
        await v.terrain.ready;
        // And the clipmap's levels around the camera (terrain.js ImageryClipmap) are drawn.
        for (let i = 0; i < 400 && v.clipmap && (v.clipmap.queue.length || v.clipmap.running || v.clipmap.pending()); i++) {v.render();await new Promise(r => setTimeout(r, 25));}
        return {centre, shown};
      }, {centre, doc: heightmap(centre[0], centre[1])});
    };
    const away = await moveTo(9000);
    const afterAway = page.tileRequests.length;
    const back = await moveTo(0);
    const returned = page.tileRequests.slice(afterAway), seen = new Set(page.tileRequests.slice(0, afterAway));
    const repeats = page.tileRequests.filter((t, i) => page.tileRequests.indexOf(t) !== i);
    const stats = await page.evaluate(async () => (await import('/three/terrain.js')).tileCache.stats());
    check(!near(away.centre, PAD, 3000), `panned 9 km east, the view asks for ground there (${away.centre.map(v => v.toFixed(4))})`);
    check(near(back.centre, PAD, 1), `back at the pad it asks for the ground it built there first (${back.centre.map(v => v.toFixed(4))}), not a new centre`);
    check(first > 0 && afterAway > first, `tiles requested: ${first} for the first ground, ${afterAway - first} more for the new area`);
    check(returned.length === 0 && repeats.length === 0, `back at the pad: ${returned.length} tile requests (${returned.filter(t => seen.has(t)).length} for tiles already seen); ${repeats.length} repeated requests in all`);
    check(away.shown.every(Boolean) && back.shown.every(Boolean), `every texture shows imagery as soon as a ground is built, before its tiles arrive (away ${away.shown}, back ${back.shown})`);
    check(stats.maxBytes === 16 * 1024 * 1024 && stats.bytes > 0 && stats.bytes <= stats.maxBytes && stats.hits > 0, `tile cache: ${stats.entries} tiles, ${(stats.bytes / 1024).toFixed(0)} KiB of ${stats.maxBytes / 1048576} MiB (phone), ${stats.hits} hits, ${stats.misses} misses`);
    console.log(`tile requests: first ground ${first}, new area ${afterAway - first}, back ${returned.length}; repeated ${repeats.join(" ")}`);
    await page.close();
  }

  // ---- 4. No location: 3D still opens on the pad with ground.
  {
    const page = await openPage();
    await to3d(page);
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem', null, {timeout: 20000});
    const f = await canvasFacts(page);
    check(f.follow === 'idle' && f.colours > 20 && f.userAt === null, `no location: ground renders (${f.colours} colours), no viewer marker`);
    await setTheme(page, DARK);
    const off = await locateState(page, L3D);
    check(off.mode === 'idle' && contrast(off.fg, off.bg) >= 4.5, `dark theme: the 3D off icon reads on its button (contrast ${contrast(off.fg, off.bg).toFixed(1)})`);
    if (shots) await page.locator(L3D).screenshot({path: `${shots}/locate-3d-idle-dark.png`});
    await page.close();
  }

  // ---- 5. Build 44's blank 3D: no DEM and an imagery tile that never answers; no track or launch site.
  {
    const page = await openPage({hangTiles: true});
    await setUser(page, USER);
    await page.click(L2D);
    await page.evaluate(async ({PAD}) => {
      const m = await import('/three/map-3d.js');window.__m = m;
      window.__gs26_pending_stations = [{role: 'pad', lat: PAD[0], lon: PAD[1], live: false}];
      const view = m.setMapViewMode(document.getElementById('gs26-map-3d'), '3d', {map2d: document.getElementById('ground-map'), lowPower: true});window.__view = view;
      // map_3d.rs with no track and no terrain status: no origin, no DEM.
      view.setOrigin(null);view.setTerrain({available: false, reason: 'no point to fetch terrain around'}, null, null);
    }, {PAD});
    let f = await canvasFacts(page);
    check(f.source === 'pending' && f.colours >= 2 && f.centreIsGround, `while the ground loads it is already drawn (${f.colours} colours, ground at the centre, ${f.source})`);
    await page.waitForFunction(() => window.__view.host.dataset.terrainSource !== 'pending', null, {timeout: 10000});
    f = await canvasFacts(page);
    check(f.source === 'flat-imagery' && f.colours >= 2 && f.centreIsGround && f.follow === 'follow' && f.userAt && Math.abs(f.userAt[1] - f.size[1] / 2) < 4, `after the tile probe times out: flat ground, camera on the viewer (${f.source}, ${f.colours} colours)`);
    check(Math.abs(f.state.lat - USER[0]) < 1e-4, 'the view stays on the viewer');
    check(f.log.some(l => l.startsWith('warn no-dem:')) && f.log.some(l => l.startsWith('warn imagery-slow:')), `the missing DEM and the slow imagery are logged: ${JSON.stringify(f.log)}`);
    const origin = await page.evaluate(() => window.__view.origin.slice(0, 2));
    check(near(origin, PAD, 1), 'with no track or launch site the scene is placed at the saved pad, never 0,0');
    // A camera that is not a number is put right and logged.
    await page.evaluate(() => {const v = window.__view;v.setFollowMode('idle');v.target.x = NaN;v.render();});
    f = await canvasFacts(page);
    check(Number.isFinite(f.state.lat) && f.log.some(l => l.startsWith('warn camera-invalid:')), 'an invalid camera is reset and logged');
    // The view asks for ground at the viewer when it is far from the ground built so far.
    const close = await page.evaluate(() => {const v = window.__view;v.setFollowMode('follow');v.render();return v.wantedTerrainCentre();});
    check(close && near(close, PAD, 1), `2 km out the ground stays where it is (${close})`);
    const away = [42.93, -78.75];
    const wanted = await page.evaluate(away => {window.__gs26_user_lat = away[0];window.__gs26_user_lon = away[1];const v = window.__view;v.readPositions();v.render();return v.wantedTerrainCentre();}, away);
    check(wanted && near(wanted, away, 3000 / Math.SQRT2 + 50), `the view asks for ground around the viewer when far from it, on the 3 km grid (${wanted})`);
    await page.close();
  }
  if (failures.length) throw Error(`${failures.length} check(s) failed:\n${failures.join('\n')}`);
  console.log('PASS 2D/3D switch keeps the view and follow mode both ways; locate icons per mode in light and dark; 3D renders terrain, imagery, buildings and a soft horizon at the viewer, at the pad and with no location; the build 44 blank 3D is fixed and logged');
} finally {await browser.close();}

// The map's Layers sheet in the real web build against the synthetic station
// (scripts/perf/station.mjs), on a phone (430 x 932, touch) and a desktop (1440 x 900):
//
// - The layers button opens a modal sheet (a bottom sheet on the phone, a popover on the
//   desktop): focus moves in and Tab wraps inside it, Escape closes it and focus returns to the
//   button, a tap outside closes it.
// - Every switch hides and shows its layer on the 2D map (MapLibre layout visibility and the
//   features in its GeoJSON sources) and on the 3D view (its three.js objects and DOM markers),
//   one at a time, the others staying drawn; the data behind a hidden layer keeps arriving.
// - The separate map control switches between 2D and 3D. The sheet lists overlays.
// - The choices survive a reload (gs26_map_layer_v1.<id> in localStorage) on both views.
// - A hidden layer costs nothing: with every layer hidden the 2D map draws no frame while the
//   rocket keeps moving, and the 3D view none while idle.
//
// The station's real layers come from routes here with the contract fixtures, drawn by the app's
// own code: the live predictor's landing_area and predicted_path (GET /api/live_prediction, the
// Simulator page's layers) and the shared searched_area (GET /api/recovery_search/searched_area);
// station positions from /api/antenna/status. Other overlays a station sends (a flight plan, a
// loss-of-signal prediction, a recovery search's coverage) are handed to the map with
// window.setGroundMapOverlays under test providers, from the fixtures.
// Needs the release web bundle (GS_UI_BUNDLE, as scripts/run-browser-suite.sh provides).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const ui = path.resolve(new URL('..', import.meta.url).pathname);
const bundle = path.resolve(process.env.GS_UI_BUNDLE || path.join(ui, 'target/dx/groundstation_frontend/release/web/public'));
if (!fs.existsSync(path.join(bundle, 'index.html'))) {console.log(`SKIP: no web bundle at ${bundle}`);process.exit(77);}
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {startStation, PAD} = await import(pathToFileURL(path.join(ui, 'scripts/perf/station.mjs')).href);
const json = p => JSON.parse(fs.readFileSync(path.join(ui, 'tests/fixtures', p), 'utf8'));
const sleep = ms => new Promise(r => setTimeout(r, ms));

const station = await startStation({bundle});
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});

// Everything the map can draw, near the synthetic pad.
const near = (dn, de) => [PAD.lat + dn / 111195, PAD.lon + de / (111195 * Math.cos(PAD.lat * Math.PI / 180))];
const fix = (dn, de, extra = {}) => {const [latitude, longitude] = near(dn, de);return {latitude, longitude, age_ms: 0, stale: false, source: 'GPS', manual: false, ...extra};};
const STATIONS = {rocket: null, ground_station: fix(-900, -300), rrls: fix(-600, 700), pad: fix(0, 0, {manual: true, source: 'Saved Pad (manual)'})};
function moved(overlay, anchor) {
  const o = JSON.parse(JSON.stringify(overlay));
  const first = o.tracks?.[0]?.points?.[0] || o.areas?.[0]?.polygon?.[0] || [o.markers[0].lat_deg, o.markers[0].lon_deg];
  const [dLat, dLon] = [anchor[0] - first[0], anchor[1] - first[1]];
  for (const t of o.tracks || []) t.points = t.points.map(p => [p[0] + dLat, p[1] + dLon, p[2] ?? null]);
  for (const a of o.areas || []) a.polygon = a.polygon.map(p => [p[0] + dLat, p[1] + dLon]);
  for (const m of o.markers || []) {m.lat_deg += dLat;m.lon_deg += dLon;}
  return o;
}
const findSearch = o => {if (o && typeof o === 'object') {if (o.kind === 'search_coverage' && Array.isArray(o.areas)) return o;for (const v of Object.values(o)) {const f = findSearch(v);if (f) return f;}}return null;};
const square = (dn, de, r) => [[...near(dn - r, de - r)], [...near(dn - r, de + r)], [...near(dn + r, de + r)], [...near(dn + r, de - r)]];
const OVERLAYS = {
  test_plan: [moved(json('flight-predict-mock/plan.json').overlay, near(0, 0))],
  test_los: [moved(json('flight-predict-mock/los-predicting.json').overlay, near(400, 400))],
  test_search: [moved(findSearch(json('backend-contract/recovery-search/status.json')), near(-300, 900))],
};
const SIM_TRACK = [near(-200, -200), near(-150, -100), near(-100, 0)];

// The ids each view draws, and the switches tested (in the sheet's order).
const IDS_2D = ['rocket', 'me', 'station.gs', 'station.pad', 'station.rrls', 'guide', 'searchers', 'sim_track', 'flight_plan', 'predicted_path', 'actual_path', 'landing_area', 'landing_spot', 'searched_area', 'signal_loss'];
const IDS_3D = IDS_2D.filter(id => id !== 'sim_track');
const ALWAYS = ['buildings', 'rocket', 'me', 'flight_plan', 'predicted_path', 'actual_path', 'landing_area', 'landing_spot', 'searched_area'];

async function openContext(phone) {
  const context = await browser.newContext(phone
    ? {viewport: {width: 430, height: 932}, deviceScaleFactor: 2, isMobile: true, hasTouch: true, geolocation: {latitude: near(-1500, 0)[0], longitude: near(-1500, 0)[1], accuracy: 5}, permissions: ['geolocation']}
    : {viewport: {width: 1440, height: 900}, geolocation: {latitude: near(-1500, 0)[0], longitude: near(-1500, 0)[1], accuracy: 5}, permissions: ['geolocation']});
  await context.addInitScript(({session, origin, phone}) => {
    if (!localStorage.getItem('auth_session_v1')) localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');
    if (phone) localStorage.setItem('navigation-style', 'tabs');
  }, {session: station.session, origin: station.origin, phone});
  await context.route(station.origin + '/api/antenna/status', route => route.fulfill({contentType: 'application/json', body: JSON.stringify(STATIONS)}));
  await context.route(station.origin + '/api/live_prediction', route => route.fulfill({contentType: 'application/json', body: JSON.stringify(json('backend-contract/live-prediction/status.json'))}));
  await context.route(station.origin + '/api/recovery_search/searched_area', route => route.fulfill({contentType: 'application/json', body: JSON.stringify(json('backend-contract/recovery-search/searched-area.json'))}));
  return context;
}
async function openMap(page, phone) {
  await page.goto(station.origin + '/dashboard');
  await page.locator('.gs26-dashboard-card:visible, nav:visible, [data-map-layers-button]:visible').first().waitFor({timeout: 60000});
  // A reload comes back to the map tab it left.
  if (await page.locator('[data-map-layers-button]').isVisible()) {
  } else if (phone) {
    await page.getByRole('button', {name: /Choose tab/}).click();
    await page.locator('#dashboard-tab-picker').getByRole('button', {name: 'Recovery Map', exact: true}).click();
  } else {
    const nav = page.locator('nav[aria-label="Mission navigation"]');
    const link = nav.locator('a[aria-label="Recovery Map"], a[title="Recovery Map"]').or(nav.locator('a').filter({hasText: /^\s*Recovery Map\s*$/})).first();
    await link.waitFor({state: 'attached', timeout: 30000});
    if (!(await link.isVisible())) await nav.getByRole('button', {name: /^More/}).first().click();
    await link.click();
  }
  await page.locator('[data-map-layers-button]').waitFor({timeout: 30000});
  await page.waitForFunction(() => window.__gs26_ground_station_loaded === true && typeof window.gs26MapLayerKinds === 'function', null, {timeout: 30000});
  await page.evaluate(({overlays, sim}) => {
    for (const [provider, list] of Object.entries(overlays)) window.setGroundMapOverlays(provider, list);
    window.setGroundMapSimTrack(sim);
  }, {overlays: OVERLAYS, sim: SIM_TRACK});
}

/** What the 2D map draws now, per layer id: from MapLibre's layer visibility and its sources' data. */
const drawn2d = page => page.evaluate(async () => {
  const m = window.__gs26_ground_map, out = new Set();
  if (!m || !m.getSource('gs26-overlay-source')) return [];
  const vis = id => !m.getLayer(id) || (m.getLayoutProperty(id, 'visibility') || 'visible') === 'visible';
  for (const f of (await m.getSource('gs26-overlay-source').getData()).features) {
    const r = f.properties.role;
    if (r === 'rocket' && vis('gs26-rocket-layer') && vis('gs26-rocket-layer-course')) out.add('rocket');
    if (r === 'user' && vis('gs26-user-layer')) out.add('me');
    if (r === 'guide' && vis('gs26-guide-layer')) out.add('guide');
    if (r === 'station') out.add('station.' + f.properties.station);
    if (r === 'sim-track' && vis('gs26-sim-track-layer')) out.add('sim_track');
  }
  const track = m.getSource('gs26-flight-track');
  if (track && vis('gs26-flight-track-line') && (await track.getData()).features.length) out.add('actual_path');
  const overlays = window.__gs26_map_overlays || [];
  for (const f of (await m.getSource('gs26-map-overlays-source').getData()).features) {
    const o = overlays.find(x => x.id === f.properties.overlay), part = {'ov-track': 'track', 'ov-area': 'area', 'ov-marker': 'marker'}[f.properties.role];
    const e = o && o[part + 's'].find(x => x.id === f.properties.id);
    if (e) out.add(window.gs26MapOverlayLayer(o, part, e));
  }
  return [...out].sort();
});
/** What the 3D view draws now, per layer id: its three.js objects and DOM markers. */
const drawn3d = page => page.evaluate(() => {
  const v = window.__gs26Map3dView, out = new Set();
  if (!v || v.disposed || !v.renderer) return [];
  v.render();
  if (v.trackGroup.visible && v.trackGroup.children.some(c => c.name.startsWith('track-'))) out.add('actual_path');
  for (const c of v.overlayGroup.children) if (c.userData.layer) out.add(c.userData.layer);
  for (const g of v.stationGroup.children) {
    if (!g.visible) continue;
    if (g.name === 'pad-stand') out.add('station.pad');
    else if (g.name.startsWith('stand-')) out.add('station.' + g.name.slice(6));
  }
  if (v.rocketEl.style.display !== 'none') out.add('rocket');
  if (v.userEl.style.display !== 'none') out.add('me');
  if (v.guide) out.add('guide');
  return [...out].sort();
});
/** How much of the station's real layer (overlay id) each view draws: 2D features, 3D objects. */
const REAL_LAYERS = ['landing_area', 'predicted_path', 'landing_spot', 'searched_area'];
const real2d = page => page.evaluate(async ids => {
  const m = window.__gs26_ground_map, out = {};
  const features = (await m.getSource('gs26-map-overlays-source').getData()).features;
  for (const id of ids) out[id] = features.filter(({properties: p}) => {
    if (!ids.includes(p.overlay)) return false;
    return (p.role === 'ov-marker' && p.kind === 'landing' ? 'landing_spot' : p.overlay) === id;
  }).length;
  return out;
}, REAL_LAYERS);
const real3d = page => page.evaluate(ids => {
  const v = window.__gs26Map3dView, out = {};
  for (const id of ids) out[id] = v.overlayGroup.children.filter(c => ids.includes(c.userData.overlay) && c.userData.layer === id).length;
  return out;
}, REAL_LAYERS);
/** Each real layer's toggle hides exactly that layer, and shows it again. */
async function realLayers(page, read, who) {
  await until(() => read(page), n => REAL_LAYERS.every(id => n[id] > 0), `${who}: the station's ${REAL_LAYERS} are drawn`, 30000);
  for (const id of REAL_LAYERS) {
    await setLayer(page, id, false);
    const n = await until(() => read(page), n => n[id] === 0, `${who}: the ${id} switch hides the station's ${id} layer`);
    for (const other of REAL_LAYERS) if (other !== id) assert(n[other] > 0, `${who}: hiding ${id} keeps ${other}`);
    await setLayer(page, id, true);
    await until(() => read(page), n => n[id] > 0, `${who}: the ${id} switch shows it again`);
  }
}
async function until(read, ok, what, ms = 8000) {
  let last;
  for (const t0 = Date.now(); Date.now() - t0 < ms;) {
    last = await read();
    if (ok(last)) return last;
    await sleep(150);
  }
  assert.fail(`${what} (last: ${JSON.stringify(last)})`);
}

async function openSheet(page) {
  const button = page.locator('[data-map-layers-button]');
  if (await page.locator('[data-map-layers-sheet]').count()) return;
  await button.click();
  await page.locator('[data-map-layers-sheet]').waitFor();
}
const toggle = page => id => page.locator(`[data-map-layer="${id}"]`);
async function setLayer(page, id, on) {
  await openSheet(page);
  const input = toggle(page)(id);
  await input.waitFor({timeout: 10000});
  if ((await input.isChecked()) !== on) await input.click();
  await page.waitForFunction(([id, on]) => {const i = document.querySelector(`[data-map-layer="${id}"]`);return i && i.checked === on;}, [id, on]);
}

async function sheetBehaviour(page, phone, who) {
  const button = page.locator('[data-map-layers-button]');
  assert.equal(await button.getAttribute('aria-expanded'), 'false');
  await button.click();
  const sheet = page.locator('[data-map-layers-sheet]');
  await sheet.waitFor();
  assert.equal(await button.getAttribute('aria-expanded'), 'true', `${who}: the button says the sheet is open`);
  assert.equal(await sheet.getAttribute('role'), 'dialog');
  assert.equal(await sheet.getAttribute('aria-modal'), 'true');
  assert.equal(await page.locator('#gs26-map-layers-title').textContent(), 'Map layers');
  await page.waitForFunction(() => document.querySelector('[data-map-layers-sheet]').contains(document.activeElement), null, {timeout: 3000});
  // Every switch is labelled and announced as a switch; the always-listed ones are there.
  const listed = await page.$$eval('[data-map-layer]', inputs => inputs.map(i => ({id: i.dataset.mapLayer, role: i.getAttribute('role'), label: i.closest('label')?.textContent.trim()})));
  assert(!listed.some(l => l.id === 'view_3d'), `${who}: the view control stays outside the layer sheet`);
  assert(!listed.some(l => l.id === 'preview_distances'), `${who}: preview distance labels stay out of the main Map`);
  for (const id of ALWAYS) assert(listed.some(l => l.id === id), `${who}: "${id}" is listed`);
  for (const id of IDS_2D) await until(() => page.$$eval('[data-map-layer]', i => i.map(x => x.dataset.mapLayer)), ids => ids.includes(id), `${who}: "${id}" is listed once the map draws it`);
  for (const l of listed) assert(l.role === 'switch' && l.label, `${who}: ${l.id} is a labelled switch`);
  // Tab wraps inside the sheet (both ways).
  const count = await page.locator('[data-map-layers-sheet] button, [data-map-layers-sheet] input').count();
  for (let i = 0; i < count + 2; i++) await page.keyboard.press('Tab');
  assert(await page.evaluate(() => document.querySelector('[data-map-layers-sheet]').contains(document.activeElement)), `${who}: Tab stays in the sheet`);
  await page.keyboard.press('Shift+Tab');
  assert(await page.evaluate(() => document.querySelector('[data-map-layers-sheet]').contains(document.activeElement)), `${who}: Shift+Tab stays in the sheet`);
  // Where it sits: from the bottom of the screen on the phone, beside the buttons on the desktop.
  const box = await sheet.boundingBox(), vp = page.viewportSize(), stage = await page.locator('.gs26-map-stage').boundingBox();
  if (phone) {
    assert(Math.abs(box.y + box.height - vp.height) <= 1 && box.x <= 0.5 && Math.abs(box.width - vp.width) <= 1, `${who}: a bottom sheet across the screen (${JSON.stringify(box)})`);
  } else {
    assert(box.x >= stage.x && box.x + box.width <= stage.x + stage.width && box.y >= stage.y && box.width <= 341, `${who}: a popover inside the map (${JSON.stringify(box)})`);
  }
  assert(box.y >= 0 && box.y + box.height <= vp.height + 1, `${who}: the sheet fits the screen`);
  const hit = await page.evaluate(([x, y]) => !!document.elementFromPoint(x, y)?.closest('[data-map-layers-sheet]'), [box.x + box.width / 2, box.y + 30]);
  assert(hit, `${who}: nothing covers the sheet`);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), true, `${who}: no sideways scroll`);
  // Escape closes it and focus goes back to the button.
  await page.keyboard.press('Escape');
  await sheet.waitFor({state: 'detached'});
  await page.waitForFunction(() => document.activeElement?.hasAttribute('data-map-layers-button'), null, {timeout: 3000});
  assert.equal(await button.getAttribute('aria-expanded'), 'false');
  // The close button and a tap outside close it too.
  await button.click();await page.locator('[data-map-layers-close]').click();await sheet.waitFor({state: 'detached'});
  await button.click();await sheet.waitFor();
  if (phone) await page.mouse.click(vp.width / 2, 40); else await page.mouse.click(stage.x + 40, stage.y + stage.height - 40);
  await sheet.waitFor({state: 'detached'});
}

/** Each switch hides only its layer in a view, and shows it again. */
async function eachSwitch(page, ids, drawn, who) {
  const all = await until(() => drawn(page), d => ids.every(id => d.includes(id)), `${who}: every layer is drawn to start with`, 30000);
  for (const id of ids) {
    await setLayer(page, id, false);
    // A toggle updates the style and GeoJSON sources on different frames. Observe
    // the requested layer and every unaffected layer in the same settled snapshot.
    const others = all.filter(other => other !== id);
    await until(() => drawn(page), d => !d.includes(id) && others.every(other => d.includes(other)),
      `${who}: hiding ${id} stops drawing it and keeps ${others}`);
    await setLayer(page, id, true);
    await until(() => drawn(page), d => d.includes(id), `${who}: showing ${id} draws it again`);
  }
}

/** Frames the 2D map draws in `ms` (MapLibre render events). */
const renders2d = (page, ms) => page.evaluate(ms => new Promise(resolve => {
  const m = window.__gs26_ground_map;let n = 0;const f = () => n++;m.on('render', f);
  setTimeout(() => {m.off('render', f);resolve(n);}, ms);
}), ms);

/** Capture the same scrolled Paths and areas switches on a baseline or candidate web bundle. */
async function captureLayers(directory) {
  fs.mkdirSync(directory, {recursive: true});
  const report = [];
  for (const width of [320, 430, 1280]) for (const scheme of ['light', 'dark']) {
    const phone = width < 700, height = phone ? 932 : 900;
    const context = await openContext(phone);
    try {
      await context.addInitScript(scheme => localStorage.setItem('gs_theme_preset', scheme === 'dark' ? 'default' : 'light'), scheme);
      const page = await context.newPage();
      await page.setViewportSize({width, height});
      await page.emulateMedia({colorScheme: scheme});
      await openMap(page, phone);
      await openSheet(page);
      for (const scale of [1, 2]) {
        if (scale === 2) await page.addStyleTag({content: 'html {font-size:200% !important}'});
        const spot = toggle(page)('landing_spot');
        const hasSpot = await spot.count() === 1;
        const last = hasSpot ? spot : toggle(page)('landing_area');
        await last.evaluate(el => el.closest('label').scrollIntoView({block: 'center'}));
        assert(await last.isVisible());
        const sheet = page.locator('[data-map-layers-sheet]');
        const overflow = await sheet.evaluate(el => el.scrollWidth - el.clientWidth);
        assert(overflow <= 1, `sheet overflows at ${width}px ${scheme} ${scale}x: ${overflow}`);
        const name = `map-layers-${width}-${scheme}-${scale}x.png`;
        await page.screenshot({path: path.join(directory, name), scale: 'css'});
        report.push({name, width, height, scheme, scale, hasSpot, overflow});
      }
    } finally {
      await context.close();
    }
  }
  fs.writeFileSync(path.join(directory, 'captures.json'), JSON.stringify(report, null, 2) + '\n');
  console.log(`PASS captured ${report.length} Map layers views`);
}

try {
  if (process.argv.includes('--gallery')) {
    assert(process.env.GS_UI_ARTIFACTS, 'set GS_UI_ARTIFACTS to an output directory');
    await captureLayers(process.env.GS_UI_ARTIFACTS);
  } else for (const phone of [true, false]) {
    const who = phone ? 'phone 430x932' : 'desktop 1440x900';
    const context = await openContext(phone);
    const page = await context.newPage();
    const errors = [];page.on('pageerror', e => errors.push(e.message));
    station.stream(40);
    await openMap(page, phone);
    await sheetBehaviour(page, phone, who);

    // ---- 2D
    await eachSwitch(page, IDS_2D, drawn2d, `${who} 2D`);
    await realLayers(page, real2d, `${who} 2D`);
    // The data behind a hidden layer keeps arriving.
    await setLayer(page, 'rocket', false);await setLayer(page, 'actual_path', false);
    const before = await page.evaluate(() => ({rocket: JSON.stringify(window.__gs26_rocket_lat), track: window.__gs26_flight_track?.points?.length || 0}));
    await until(() => page.evaluate(() => ({rocket: JSON.stringify(window.__gs26_rocket_lat), track: window.__gs26_flight_track?.points?.length || 0})),
      now => now.rocket !== before.rocket && now.track > before.track, `${who}: a hidden rocket and track keep updating`, 15000);
    await setLayer(page, 'rocket', true);await setLayer(page, 'actual_path', true);

    // ---- No work for hidden layers: everything hidden, the rocket moving, the 2D map draws no frame.
    await page.keyboard.press('Escape');
    await sleep(1500);
    const shownFrames = await renders2d(page, 3000);
    for (const id of IDS_2D) await setLayer(page, id, false);
    await page.keyboard.press('Escape');
    await until(() => drawn2d(page), d => d.length === 0, `${who}: nothing is drawn with every layer hidden`);
    await sleep(1500);
    const hiddenFrames = await renders2d(page, 3000);
    console.log(`${who}: 2D frames in 3 s while the rocket moves: ${shownFrames} with the layers shown, ${hiddenFrames} with them hidden`);
    assert(hiddenFrames <= 1, `${who}: hidden layers draw nothing (${hiddenFrames} frames)`);
    for (const id of IDS_2D) await setLayer(page, id, true);

    // ---- 3D, switched on from the map controls.
    await page.locator('[data-map-layers-close]').click();
    await page.getByRole('button',{name:'Show the 3D map',exact:true}).click();
    await page.waitForFunction(() => document.getElementById('gs26-map-3d')?.dataset.mapView === '3d' && window.__gs26Map3dView?.renderer, null, {timeout: 30000});
    assert.equal(await page.locator('button[data-map-view]').getAttribute('data-map-view'), '2d', `${who}: the map control now offers 2D`);
    await eachSwitch(page, IDS_3D, drawn3d, `${who} 3D`);
    await realLayers(page, real3d, `${who} 3D`);
    await setLayer(page, 'buildings', false);
    await page.waitForFunction(() => window.__gs26Map3dView.host.dataset.buildingsEnabled === 'false' && !window.__gs26Map3dView.buildings.enabled);
    await setLayer(page, 'buildings', true);
    await page.waitForFunction(() => window.__gs26Map3dView.host.dataset.buildingsEnabled === 'true');
    // An idle 3D view with everything hidden draws nothing either.
    station.stop();
    for (const id of IDS_3D) await setLayer(page, id, false);
    await page.keyboard.press('Escape');
    await until(() => drawn3d(page), d => d.length === 0, `${who}: the 3D view draws nothing with every layer hidden`);
    await sleep(4000);
    const frames3d = await page.evaluate(() => {const v = window.__gs26Map3dView, n = v.renderCount;return new Promise(r => setTimeout(() => r(v.renderCount - n), 3000));});
    console.log(`${who}: 3D frames in 3 s idle with every layer hidden: ${frames3d}`);
    assert(frames3d <= 2, `${who}: an idle 3D view with hidden layers does not redraw (${frames3d})`);
    for (const id of IDS_3D) await setLayer(page, id, true);

    // ---- Remembered across a reload: some hidden, 3D on.
    const keep = ['rocket', 'station.pad', 'landing_area', 'landing_spot', 'searched_area', 'actual_path'];
    for (const id of keep) await setLayer(page, id, false);
    const stored = await page.evaluate(ids => ids.map(id => {
      const prefix = ['landing_area','landing_spot','actual_path'].includes(id) ? 'gs26_map_layer_user_v1.4:perf.' : 'gs26_map_layer_v1.';
      return localStorage.getItem(prefix + id);
    }), [...keep, 'view_3d']);
    assert.deepEqual(stored, ['0', '0', '0', '0', '0', '0', '1'], `${who}: one key per switch`);
    station.stream(40);
    await page.reload();
    await openMap(page, phone);
    await page.waitForFunction(() => document.getElementById('gs26-map-3d')?.dataset.mapView === '3d' && window.__gs26Map3dView?.renderer, null, {timeout: 30000});
    await until(() => drawn3d(page), d => d.includes('station.gs') && d.includes('flight_plan') && keep.every(id => !d.includes(id)), `${who}: after a reload the 3D view still hides ${keep}`, 30000);
    await openSheet(page);
    for (const id of keep) assert.equal(await toggle(page)(id).isChecked(), false, `${who}: the sheet remembers ${id} hidden`);
    assert.equal(await toggle(page)('view_3d').count(), 0, 'Remembering 3D does not add a switch to Layers');
    await page.locator('[data-map-layers-close]').click();
    await page.getByRole('button',{name:'Show the 2D map',exact:true}).click();
    await page.waitForFunction(() => document.getElementById('gs26-map-3d')?.dataset.mapView === '2d', null, {timeout: 30000});
    await until(() => drawn2d(page), d => d.includes('station.gs') && d.includes('flight_plan') && keep.every(id => !d.includes(id)), `${who}: the 2D map hides the same layers`, 30000);
    for (const id of keep) await setLayer(page, id, true);
    station.stop();
    assert.deepEqual(errors, [], `${who}: no page errors`);
    console.log(`PASS ${who}: the sheet, every switch on 2D and 3D, the 3D switch, reload and no work for hidden layers`);
    await context.close();
  }
} finally {
  await browser.close();
  await station.close();
}

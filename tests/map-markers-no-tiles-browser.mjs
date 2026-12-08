// Markers without tiles (static/ground_map/16_plain_base.js, docs/native-map-and-gse.md "Without map
// tiles"), on the real web build against the synthetic station at phone size: a station that serves no
// tile at all (every /tiles/ request 404, terrain status "no imagery") still gets the rocket, the
// GroundStation, RRLS and pad markers, the viewer and the guide line drawn on screen, on the plain
// base (the theme's background with a metric grid and a scale bar) in the dark and the light theme;
// the "No map tiles from the station" notice stays. Screenshots (2D dark and light, 3D) go to
// GS_UI_ARTIFACTS when set.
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
const empty = fs.readFileSync(path.join(ui, 'tests/fixtures/backend-contract/terrain/status-empty.json'), 'utf8');
const artifacts = process.env.GS_UI_ARTIFACTS;
const fix = (lat, lon, extra = {}) => ({latitude: lat, longitude: lon, altitude_m: PAD.alt, age_ms: 1000, stale: false, source: 'gps', manual: false, ...extra});
const antenna = JSON.stringify({ground_station: fix(PAD.lat - 0.004, PAD.lon - 0.006), rrls: fix(PAD.lat + 0.003, PAD.lon - 0.004),
  pad: fix(PAD.lat, PAD.lon, {manual: true, source: 'manual'})});

const station = await startStation({bundle});
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
async function openMap(theme) {
  const context = await browser.newContext({viewport: {width: 430, height: 932}, deviceScaleFactor: 2, isMobile: true, hasTouch: true,
    geolocation: {latitude: PAD.lat - 0.002, longitude: PAD.lon + 0.003, accuracy: 5}, permissions: ['geolocation']});
  await context.addInitScript(({session, origin, theme}) => {
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');localStorage.setItem('navigation-style', 'tabs');
    localStorage.setItem('gs_theme_preset', theme);
  }, {session: station.session, origin: station.origin, theme});
  const tileRequests = [];
  await context.route(/\/tiles\//, route => {tileRequests.push(route.request().url());return route.fulfill({status: 404, body: ''});});
  await context.route(station.origin + '/api/terrain/status', route => route.fulfill({contentType: 'application/json', body: empty}));
  await context.route(station.origin + '/api/antenna/status', route => route.fulfill({contentType: 'application/json', body: antenna}));
  const page = await context.newPage(), errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  // Telemetry: the rocket's GPS walks slowly north-east from the pad.
  station.stream(40);
  await page.goto(station.origin + '/dashboard');
  await page.getByRole('button', {name: /Choose tab/}).click();
  await page.locator('#dashboard-tab-picker').getByRole('button', {name: 'Recovery Map', exact: true}).click();
  await page.locator('[data-map-layers-button]').waitFor({timeout: 60000});
  await page.waitForFunction(() => window.__gs26_ground_map && window.__gs26_ground_map.loaded && window.__gs26_ground_map.loaded(), null, {timeout: 60000});
  return {context, page, errors, tileRequests};
}
/** The overlay roles MapLibre actually drew inside the map's box. */
async function drawnRoles(page) {
  return page.evaluate(() => {
    const m = window.__gs26_ground_map, out = {};
    const layers = ['gs26-rocket-layer', 'gs26-rocket-layer-course', 'gs26-user-layer', 'gs26-station-layer', 'gs26-guide-layer'].filter(id => m.getLayer(id));
    for (const f of m.queryRenderedFeatures({layers})) {
      // The rocket is drawn upright, or along its course once it has one (another layer).
      const key = f.layer.id === 'gs26-station-layer' ? `station:${f.properties.station}` : f.layer.id.replace('-course', '');
      out[key] = (out[key] || 0) + 1;
    }
    return out;
  });
}
try {
  for (const theme of ['default', 'light']) {
    const {context, page, errors, tileRequests} = await openMap(theme);
    await page.locator('[data-map-no-tiles]').waitFor({timeout: 30000});
    // Fit the rocket, the stations and the viewer in view, as the viewer would by zooming out.
    await page.evaluate(([lat, lon]) => window.__gs26_ground_map.jumpTo({center: [lon, lat], zoom: 13.5}), [PAD.lat, PAD.lon]);
    let roles = {};
    for (let i = 0; i < 40; i++) {
      roles = await drawnRoles(page);
      if (roles['gs26-rocket-layer'] && roles['gs26-user-layer'] && Object.keys(roles).filter(k => k.startsWith('station:')).length >= 3) break;
      await page.waitForTimeout(500);
    }
    assert(tileRequests.length > 0, 'the map asked for tiles and got none');
    assert(roles['gs26-rocket-layer'] >= 1, `rocket drawn without tiles (${theme}): ${JSON.stringify(roles)}`);
    assert(roles['gs26-user-layer'] >= 1, `viewer drawn without tiles (${theme}): ${JSON.stringify(roles)}`);
    assert(Object.keys(roles).filter(k => k.startsWith('station:')).length >= 3, `GroundStation, RRLS and pad drawn: ${JSON.stringify(roles)}`);
    assert(roles['gs26-guide-layer'] >= 1, 'guide line drawn');
    // The plain base: the theme's background and the grid, and the scale bar.
    const base = await page.evaluate(() => {
      const m = window.__gs26_ground_map;
      return {background: m.getPaintProperty('gs26-map-background-layer', 'background-color'),
        gridLines: m.queryRenderedFeatures({layers: ['gs26-graticule-layer']}).length, theme: document.getElementById('ground-map').dataset.plainTheme,
        scale: document.querySelector('[data-map-scale]')?.textContent || ''};
    });
    assert.equal(base.theme, theme === 'light' ? 'light' : 'dark');
    assert.equal(base.background, theme === 'light' ? '#e7ecf2' : '#111827');
    assert(base.gridLines >= 4, `grid lines: ${base.gridLines}`);
    assert.match(base.scale, /^\d+(\.\d+)? (m|km|ft|mi)$/);
    const scaleBox = await page.locator('[data-map-scale]').boundingBox(), stage = await page.locator('.gs26-map-stage').boundingBox();
    assert(scaleBox && scaleBox.y + scaleBox.height <= stage.y + stage.height && scaleBox.x >= stage.x, 'the scale bar is on the map');
    assert.equal((await page.locator('[data-map-no-tiles]').textContent()).trim(), 'No map tiles from the station', 'the notice stays');
    if (artifacts) await page.screenshot({path: path.join(artifacts, `map-no-tiles-2d-${theme === 'light' ? 'light' : 'dark'}.png`)});
    if (theme === 'default') {
      await page.locator('[data-map-view="3d"]').click();
      await page.waitForFunction(() => document.getElementById('gs26-map-3d')?.dataset.mapView === '3d', null, {timeout: 30000});
      await page.waitForTimeout(2500);
      if (artifacts) await page.screenshot({path: path.join(artifacts, 'map-no-tiles-3d-dark.png')});
    }
    assert.deepEqual(errors, []);
    station.stop();
    await context.close();
  }
  console.log('PASS with no tiles at all the rocket, the stations, the viewer and the guide line draw on the plain grid in both themes');
} finally {
  await browser.close();
  await station.close();
}

// "No map tiles from the station" on the map (map_tab/tiles_notice.rs), in the real web build
// against the synthetic station (scripts/perf/station.mjs) at phone size: a station whose
// GET /api/terrain/status says it has no imagery (the backend's own reply, the contract fixture
// terrain/status-empty) gets the notice over the map in 2D and 3D; a station with imagery around
// its launch site gets none. The plain map (the 2D grid, the 3D view's plain ground) alone looked
// like a fault on the phone, while the watch already said why.
// Needs the release web bundle (GS_UI_BUNDLE, as scripts/run-browser-suite.sh provides).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const ui = path.resolve(new URL('..', import.meta.url).pathname);
const bundle = path.resolve(process.env.GS_UI_BUNDLE || path.join(ui, 'target/dx/groundstation_frontend/release/web/public'));
if (!fs.existsSync(path.join(bundle, 'index.html'))) {console.log(`SKIP: no web bundle at ${bundle}`);process.exit(77);}
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {startStation} = await import(pathToFileURL(path.join(ui, 'scripts/perf/station.mjs')).href);
const empty = fs.readFileSync(path.join(ui, 'tests/fixtures/backend-contract/terrain/status-empty.json'), 'utf8');
const withTiles = JSON.stringify({...JSON.parse(empty), imagery: {available: true, max_zoom: 17},
  check: {...JSON.parse(empty).check, imagery: [{z: 12, present: 6, checked: 6, total: 6, fraction: 1}]}});

const station = await startStation({bundle});
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
async function openMap(status) {
  const context = await browser.newContext({viewport: {width: 430, height: 932}, deviceScaleFactor: 2, isMobile: true, hasTouch: true});
  await context.addInitScript(({session, origin}) => {
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');localStorage.setItem('navigation-style', 'tabs');
  }, {session: station.session, origin: station.origin});
  await context.route(station.origin + '/api/terrain/status', route => route.fulfill({contentType: 'application/json', body: status}));
  const page = await context.newPage(), errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.goto(station.origin + '/dashboard');
  await page.getByRole('button', {name: /Choose tab/}).click();
  await page.locator('#dashboard-tab-picker').getByRole('button', {name: 'Recovery Map', exact: true}).click();
  await page.locator('[data-map-layers-button]').waitFor({timeout: 60000});
  return {context, page, errors};
}
try {
  {
    const {context, page, errors} = await openMap(empty);
    const chip = page.locator('[data-map-no-tiles]');
    await chip.waitFor({timeout: 30000});
    assert.equal((await chip.textContent()).trim(), 'No map tiles from the station');
    assert.equal(await chip.getAttribute('role'), 'status');
    const box = await chip.boundingBox(), map = await page.locator('.gs26-map-stage').boundingBox();
    assert(box && map && box.y >= map.y && box.y + box.height <= map.y + map.height && box.x + box.width <= map.x + map.width, 'the notice is on the map');
    // 3D: the same notice over the plain ground.
    await page.locator('[data-map-view="3d"]').click();
    await page.waitForFunction(() => document.getElementById('gs26-map-3d')?.dataset.mapView === '3d', null, {timeout: 30000});
    assert(await chip.isVisible(), 'still shown in 3D');
    assert.deepEqual(errors, []);
    await context.close();
  }
  {
    const {context, page, errors} = await openMap(withTiles);
    await page.waitForFunction(() => window.__gs26_ground_station_loaded === true, null, {timeout: 30000});
    await page.waitForTimeout(3000);
    assert.equal(await page.locator('[data-map-no-tiles]').count(), 0, 'a station with tiles: no notice');
    assert.deepEqual(errors, []);
    await context.close();
  }
  console.log('PASS the map says "No map tiles from the station" from the station\'s terrain status, in 2D and 3D, and nothing when it has tiles');
} finally {
  await browser.close();
  await station.close();
}

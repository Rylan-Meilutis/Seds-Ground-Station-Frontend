// The ground test view (System overview, `ground_test`) shows the vehicle
// side as the flight view does: the rocket, the AV bay boards, the flight
// computer and estimator, IMU, barometer and GPS, the pyro channels, the RF
// and power boards and the station links, with live values from the demo
// station, at desktop (1440x900) and phone (430x932) sizes; in an integrated
// ground test (a replay recorded in that mode) the rocket and AV bay frames
// read SIMULATED. The view's content comes from the station's topology
// (`include`), not from the client. No station and zero network.
//
//   GS_PREVIEW_URL=http://127.0.0.1:19096 node tests/ground-test-vehicle-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves a screenshot of each size)
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {expectFile, notebook} from './r1-portable-fixtures.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const base = (process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096').replace(/\/$/, '');
const shots = process.env.GS_UI_ARTIFACTS;
if (shots) fs.mkdirSync(shots, {recursive: true});

// What the vehicle side must show: nodes (boards, sensors, pyro channels,
// the bus) and readings (the FC's data, the estimator, pyro, power, links).
const NODES = ['fc', 'imu', 'baro', 'gps', 'drogue', 'main_chute', 'av_can', 'pb', 'rf', 'gs'];
const READINGS = ['accel_x', 'gyro_r', 'baro_alt', 'gps_sats', 'estimator', 'pyro_drogue', 'pyro_main', 'pb_v', 'av_bay_link', 'fc_phase'];
// Bound to telemetry the demo station sends (FC accelerometer and barometer,
// PB battery), with their labels: the value is the text after the label.
const NUMERIC = {accel_x: 'Accel X', accel_z: 'Accel Z', baro_alt: 'Altitude', baro_p: 'Pressure', pb_v: 'Battery'};

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const errors = [], requests = [];
const watch = (page) => {
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.protocol === 'blob:' || u.protocol === 'data:') return;
    if (['document', 'script', 'stylesheet', 'font', 'image'].includes(r.resourceType()) && u.origin === new URL(base).origin && !u.pathname.startsWith('/api')) return;
    if (r.method()==='GET' && u.origin===new URL(base).origin && !u.search &&
        (u.pathname==='/wasm/groundstation_frontend_bg.wasm' ||
         (/\.(wasm|js|glb|json)$/.test(u.pathname) && u.pathname.startsWith('/assets/')))) return;
    requests.push(r.method() + ' ' + r.url());
  });
};
const panel = (page) => page.locator('#gs26-pid-panel');
async function openTab(page) {
  const link = page.locator('nav[aria-label="Mission navigation"] a[aria-label="System overview"]');
  if (!(await link.isVisible().catch(() => false))) {
    const menu = page.getByRole('button', {name: /menu|navigation|tabs/i}).first();
    if (await menu.count()) await menu.click();
  }
  await link.waitFor({timeout: 30000});
  await link.click();
  await panel(page).waitFor({timeout: 30000});
}
async function showGroundTest(page) {
  await page.locator('[role=toolbar][aria-label=Diagram] button[data-view="ground_test"]').click();
  await page.locator('#gs26-pid-panel[data-diagram-panel="ground_test"]').waitFor({timeout: 30000});
}
async function expectVehicle(diagram, where) {
  for (const id of NODES) assert.equal(await diagram.locator(`[data-node="${id}"]`).count(), 1, `${where}: node ${id}`);
  for (const id of READINGS) assert.equal(await diagram.locator(`[data-reading="${id}"]`).count(), 1, `${where}: reading ${id}`);
  // The stand stays: KG1000 and the chamber PT.
  for (const id of ['kg1000_kg', 'chamber_pt']) assert.equal(await diagram.locator(`[data-reading="${id}"]`).count(), 1, `${where}: ${id}`);
  const all = await diagram.textContent();
  assert(!/\bNaN\b|undefined/.test(all), `${where}: no NaN/undefined`);
}
// Live: the demo's AV bay values are numbers and move in place.
async function expectLive(page, where) {
  await page.getByLabel('Speed').selectOption('50').catch(() => {});
  const values = () => page.evaluate((numeric) => Object.entries(numeric).map(([id, label]) => {
    const t = document.querySelector(`#gs26-pid-panel [data-reading="${id}"]`)?.textContent || '';
    return t.startsWith(label) ? t.slice(label.length).trim() : t;
  }), NUMERIC);
  await page.waitForFunction((numeric) => Object.entries(numeric).every(([id, label]) => /^-?\d/.test((document.querySelector(`#gs26-pid-panel [data-reading="${id}"]`)?.textContent || '').slice(label.length).trim())), NUMERIC, {timeout: 30000})
    .catch(async () => assert.fail(`${where}: AV bay values missing: ${(await values()).join(' | ')}`));
  const before = (await values()).join('|');
  await page.waitForFunction(([numeric, before]) => Object.entries(numeric).map(([id, label]) => (document.querySelector(`#gs26-pid-panel [data-reading="${id}"]`)?.textContent || '').slice(label.length).trim()).join('|') !== before, [NUMERIC, before], {timeout: 30000})
    .catch(() => assert.fail(`${where}: the AV bay values never changed: ${before}`));
}

try {
  for (const [width, height, isMobile] of [[1440, 900, false], [430, 932, true]]) {
    const where = `${width}x${height}`;
    const context = await browser.newContext({viewport: {width, height}, ...(isMobile ? {deviceScaleFactor: 2, isMobile: true, hasTouch: true} : {})});
    const page = await context.newPage(); watch(page);
    await page.goto(base + '/preview');
    await page.getByText('Demo mode — no station connected', {exact: true}).waitFor();
    await openTab(page);
    await showGroundTest(page);
    await expectVehicle(panel(page), where);
    assert(await panel(page).locator('[data-vehicle]').count() >= 1, `${where}: the rocket is drawn`);
    // Outside a ground test the frames are not labelled SIMULATED.
    await panel(page).getByText('Rocket on the ground', {exact: true}).waitFor({state: 'attached'});
    await panel(page).getByText('Rocket: AV bay', {exact: true}).waitFor({state: 'attached'});
    assert.equal(await panel(page).getByText('FC replaying: SIMULATED').count(), 0, `${where}: not SIMULATED outside IGT`);
    await expectLive(page, where);
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `${where}: no page overflow`);
    if (shots) await page.screenshot({path: `${shots}/ground-test-vehicle-${where}.png`});

    if (!isMobile) {
      // A recording made in an integrated ground test: the mode's view, with
      // the rocket and its AV bay labelled SIMULATED (the station's IGT flag).
      const title = 'Ground test notebook';
      const file = notebook(title);
      // Older exports name the recorded mode at the top level.
      delete file.replay_context.recorded_mode;
      file.mode = 'integrated_ground_test';
      // An invented rectangular outline identifies the source drawn in this pane.
      file.vehicle_geometry = {
        schema: 'gs26.vehicle_geometry', version: 1, source: {kind: 'notebook'},
        length_m: 1, diameter_m: 0.5, profile: [[0, 0.25], [1, 0.25]],
      };
      await page.getByLabel('Open replay file').setInputFiles({
        name: 'ground-test.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(file)),
      });
      await expectFile(page, title);
      const workspace = page.locator('[data-replay-workspace][data-replay-source="file"]');
      const firstPane = workspace.locator('[data-replay-pane]').filter({
        has: page.getByRole('button', {name: 'Choose view for pane 1', exact: true}),
      });
      await firstPane.getByRole('button', {name: 'Choose view for pane 1', exact: true}).click();
      const picker = page.getByRole('dialog', {name: 'Choose view', exact: true});
      await picker.getByLabel('View', {exact: true}).selectOption({label: 'System overview'});
      await picker.getByRole('button', {name: 'Use view', exact: true}).click();
      const diagram = firstPane.locator('[data-replay-observations="overview"] svg[data-diagram="ground_test"]');
      await diagram.waitFor();
      await expectVehicle(diagram, `${where} IGT`);
      await diagram.getByText('Rocket on the ground (FC replaying: SIMULATED)').waitFor({state: 'attached'});
      await diagram.getByText(/FC flying a replayed flight: SIMULATED/).first().waitFor({state: 'attached'});
      assert.equal(await diagram.locator('[data-reading="sim_alt"]').count(), 1, 'IGT: simulated altitude');
      assert(await diagram.locator('[data-vehicle][data-vehicle-source="notebook"]').count() >= 1,
        'The recorded diagram draws the vehicle outline supplied by this notebook');
      if (shots) await page.screenshot({path: `${shots}/ground-test-vehicle-igt-${where}.png`});
    }
    await context.close();
  }
  assert.deepEqual(requests, [], 'no network requests');
  assert.deepEqual(errors, []);
  console.log('PASS: ground test view: rocket, AV bay boards, FC and estimator, IMU, barometer and GPS, pyro, RF and power boards with live demo values at 1440x900 and 430x932; SIMULATED only in an integrated ground test; zero network');
} catch (e) {
  for (const c of browser.contexts()) for (const p of c.pages()) if (shots) await p.screenshot({path: `${shots}/ground-test-vehicle-failure.png`}).catch(() => {});
  throw e;
} finally { await browser.close(); }

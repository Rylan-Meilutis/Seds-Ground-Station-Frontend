// The viewer's own dot on the real web build (static/ground_map/15_user_motion.js, docs/user-motion.md),
// against the synthetic station at phone size with Playwright's geolocation: a walk at 1.4 m/s with a
// fix every second moves the dot smoothly (no frame-to-frame jump near a fix's step) and it ends on
// the last fix; standing still afterwards (the same fix again) draws no user-motion frames and costs
// next to no script time. Prints script ms per second walking and standing (Chrome's Performance
// metrics). GS_USER_MOTION_WALK_S sets the walk (default 20 s; 600 for the 10-minute measurement).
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
const WALK_S = Math.max(5, Number(process.env.GS_USER_MOTION_WALK_S) || 20);
const STEP_M = 1.4, M_PER_DEG = 111320;
const start = {latitude: PAD.lat + 0.002, longitude: PAD.lon};

const station = await startStation({bundle});
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
try {
  const context = await browser.newContext({viewport: {width: 430, height: 932}, deviceScaleFactor: 2, isMobile: true, hasTouch: true,
    geolocation: {...start, accuracy: 5}, permissions: ['geolocation']});
  await context.addInitScript(({session, origin}) => {
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');localStorage.setItem('navigation-style', 'tabs');
  }, {session: station.session, origin: station.origin});
  const page = await context.newPage(), errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.goto(station.origin + '/dashboard');
  await page.getByRole('button', {name: /Choose tab/}).click();
  await page.locator('#dashboard-tab-picker').getByRole('button', {name: 'Recovery Map', exact: true}).click();
  await page.locator('[data-map-layers-button]').waitFor({timeout: 60000});
  await page.waitForFunction(() => Array.isArray(userMarkerDisplayedLatLng), null, {timeout: 30000});
  const cdp = await context.newCDPSession(page);
  await cdp.send('Performance.enable');
  const scriptSeconds = async () => (await cdp.send('Performance.getMetrics')).metrics.find(m => m.name === 'ScriptDuration').value;
  // Every displayed dot position, per animation frame.
  await page.evaluate(() => {
    window.__dotTrace = [];
    const tick = () => {
      const p = userMarkerDisplayedLatLng;
      if (Array.isArray(p)) window.__dotTrace.push([performance.now(), p[0], p[1]]);
      window.__dotTraceFrame = requestAnimationFrame(tick);
    };
    tick();
  });
  const t0 = Date.now(), s0 = await scriptSeconds();
  let lat = start.latitude;
  for (let i = 1; i <= WALK_S; i++) {
    lat = start.latitude + i * STEP_M / M_PER_DEG;
    await context.setGeolocation({latitude: lat, longitude: start.longitude, accuracy: 5});
    await page.waitForTimeout(Math.max(0, t0 + i * 1000 - Date.now()));
  }
  await page.waitForTimeout(2000);
  const walkScript = (await scriptSeconds() - s0) / ((Date.now() - t0) / 1000) * 1000;
  const trace = await page.evaluate(() => {cancelAnimationFrame(window.__dotTraceFrame);return window.__dotTrace;});
  let maxStep = 0;
  for (let i = 1; i < trace.length; i++) maxStep = Math.max(maxStep, Math.abs(trace[i][1] - trace[i - 1][1]) * M_PER_DEG);
  const last = trace[trace.length - 1];
  assert(Math.abs(last[1] - lat) * M_PER_DEG < 0.05 && Math.abs(last[2] - start.longitude) < 1e-9, 'the dot ends on the last fix');
  // Raw, the dot would jump 1.4 m once a second; smoothed, no frame moves it more than 0.5 m.
  assert(maxStep < 0.5, `smooth: largest frame-to-frame move ${maxStep.toFixed(3)} m`);
  // Standing still: the same fix again; no user-motion frames.
  const s1 = await scriptSeconds(), t1 = Date.now();
  let idleFrames = 0;
  for (let i = 0; i < 10; i++) {
    await context.setGeolocation({latitude: lat, longitude: start.longitude, accuracy: 5});
    await page.waitForTimeout(1000);
    if (await page.evaluate(() => userMarkerAnimationFrame != null)) idleFrames++;
  }
  const idleScript = (await scriptSeconds() - s1) / ((Date.now() - t1) / 1000) * 1000;
  assert.equal(idleFrames, 0, 'standing still: no user-motion frames');
  assert.deepEqual(errors, []);
  console.log(`walk ${WALK_S} s: ${trace.length} frames traced, largest frame move ${maxStep.toFixed(3)} m, script ${walkScript.toFixed(1)} ms/s; standing: ${idleScript.toFixed(1)} ms/s`);
  console.log('PASS the viewer\'s dot glides between fixes, ends on the last one, and standing still draws nothing');
  await context.close();
} finally {
  await browser.close();
  await station.close();
}

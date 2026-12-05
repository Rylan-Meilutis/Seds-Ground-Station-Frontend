// Performance and battery smoke for the web build.
//
//   node scripts/perf/perf-smoke.mjs [--bundle DIR] [--scenarios a,b] [--seconds N]
//        [--runs N] [--rate ROWS_PER_S] [--out FILE] [--check] [--update-baseline]
//        [--baseline FILE]
//        [--tolerance F] [--gate-time] [--trace] [--timers] [--mutations]
//        [--cpu-throttle N]
//
// Drives the release web bundle (default target/dx/.../release/web/public, under CARGO_TARGET_DIR when set)
// against a synthetic station (scripts/perf/station.mjs) and measures each
// scenario in windows:
//   live    telemetry streaming at --rate rows/s (default 400, 50 ms batches)
//   idle    the stream stopped, the page left alone
//   hidden  the page hidden (backgrounded) with the stream still running
//   orbit   (3D map) a mouse drag orbiting the camera, the stream stopped
//   layers-hidden:idle  (maps) every map layer hidden in the Layers sheet, the page left alone
//           (gated by the idle ceilings)
// Per window it reports, per second: animation-frame callbacks, timer
// callbacks, DOM mutations, WebGL and 2D canvas draw calls, layouts and style
// recalcs (Chrome Performance metrics), main-thread task/script/layout/style
// milliseconds and long tasks; and JS heap growth (after a full garbage
// collection at each end of the window) and DOM node count. With
// --trace it also counts paints from a DevTools timeline trace; --timers
// prints the timer callbacks of each window by delay (t250 = a 250 ms
// setTimeout), which tells the app's polling loops apart; --mutations prints
// where each window's DOM mutations land and which canvas made its WebGL and
// 2D draw calls (the 3D view, the 2D map under it, an offscreen texture).
// --cpu-throttle N slows the page's
// CPU N times (Chrome's CPU throttling), roughly a CI runner or a phone.
// --tile-delay MS answers every map tile MS late (a slow station link, or a
// CI runner where the maps are still loading during the measured windows).
//
// --check compares the medians with scripts/perf/baseline.json (see
// budget.mjs) and exits 1 on a regression; --update-baseline rewrites it.
// --baseline FILE uses another baseline for both, e.g. the CI runner's
// scripts/perf/baseline-ci.json (built by update-ci-baseline.mjs).
// Environment: PLAYWRIGHT_MODULE (Playwright's index.mjs) and CHROME_BINARY.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {startStation} from './station.mjs';
import {installProbe} from './probe.mjs';
import {compare, medianRuns, round} from './budget.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, '../..');
const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf('--' + name); return i >= 0 ? args[i + 1] : fallback; };
const flag = name => args.includes('--' + name);
// dx builds under cargo's target directory (CARGO_TARGET_DIR when set: a shared one).
const targetDir = process.env.CARGO_TARGET_DIR ? path.resolve(process.env.CARGO_TARGET_DIR) : path.join(ui, 'target');
const bundle = path.resolve(opt('bundle', process.env.GS_UI_BUNDLE || path.join(targetDir, 'dx/groundstation_frontend/release/web/public')));
const seconds = Number(opt('seconds', 5));
const runs = Number(opt('runs', 1));
const rate = Number(opt('rate', 400));
const tolerance = Number(opt('tolerance', 0.5));
const baselinePath = path.resolve(opt('baseline', path.join(here, 'baseline.json')));
const trace = flag('trace');
if (flag('check') && !fs.existsSync(baselinePath)) { console.error(`No baseline at ${baselinePath}`); process.exit(2); }
const cpuThrottle = Number(opt('cpu-throttle', 1));
const tileDelay = Number(opt('tile-delay', 0));
if (!fs.existsSync(path.join(bundle, 'index.html'))) { console.error(`No web bundle at ${bundle}; build it with: dx build --platform web --release`); process.exit(2); }
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {openLayoutEditor} = await import(pathToFileURL(path.join(ui, 'tests/layout-editor-helpers.mjs')).href);

const sleep = ms => new Promise(r => setTimeout(r, ms));

/** One page of the app against the synthetic station, with the probe installed. */
async function openApp(browser, station, {storage = {}, path: route = '/dashboard', viewport = {width: 1440, height: 1000}, ready = '.gs26-dashboard-card, nav', socket = true} = {}) {
  const context = await browser.newContext({viewport});
  await context.addInitScript(({session, origin, storage}) => {
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    // The map's background tile pre-cache stays out of these measurements; the
    // *-precache scenarios measure it on its own.
    localStorage.setItem('gs_map_prefetch_enabled', 'off');
    for (const [k, v] of Object.entries(storage)) localStorage.setItem(k, v);
  }, {session: station.session, origin: station.origin, storage});
  await context.addInitScript(installProbe);
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  const cdp = await context.newCDPSession(page);
  await cdp.send('Performance.enable', {timeDomain: 'threadTicks'});
  if (cpuThrottle > 1) await cdp.send('Emulation.setCPUThrottlingRate', {rate: cpuThrottle});
  await page.goto(station.origin + route);
  await page.locator(ready).first().waitFor({timeout: 60000});
  for (let i = 0; i < 200 && socket && !station.sockets.size; i++) await sleep(50);
  return {context, page, cdp, errors};
}

/** Live JS heap after a full garbage collection, so heap growth counts what
 * the page kept, not where the collector happened to be in its cycle. */
async function retainedHeap(cdp) {
  await cdp.send('HeapProfiler.collectGarbage');
  return (await cdp.send('Runtime.getHeapUsage')).usedSize;
}

async function snapshot(page, cdp) {
  const metrics = Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map(m => [m.name, m.value]));
  const counters = await page.evaluate(() => window.__perfProbe.counters());
  return {metrics, counters, at: Date.now()};
}

async function collectTrace(cdp, run) {
  const events = [];
  const onData = e => events.push(...e.value);
  cdp.on('Tracing.dataCollected', onData);
  await cdp.send('Tracing.start', {categories: 'devtools.timeline', transferMode: 'ReportEvents'});
  await run();
  const done = new Promise(resolve => cdp.once('Tracing.tracingComplete', resolve));
  await cdp.send('Tracing.end');
  await done;
  cdp.off('Tracing.dataCollected', onData);
  const paints = events.filter(e => e.name === 'Paint' && e.ph === 'X');
  return {paints: paints.length, paintMs: paints.reduce((s, e) => s + (e.dur || 0), 0) / 1000};
}

/** Measures one window: settle, then count for `seconds`. */
async function measure(app, station, {stream = 0, hidden = false, settle = 1500, during = null} = {}) {
  const {page, cdp} = app;
  if (stream) station.stream(stream); else station.stop();
  await page.evaluate(h => window.__perfProbe.setHidden(h), hidden);
  await sleep(settle);
  let paint = null, before, after, heapBefore, heapAfter;
  const body = async () => {
    // The collections sit outside the counted window: their cost is not the app's.
    heapBefore = await retainedHeap(cdp);
    before = await snapshot(page, cdp);
    const end = Date.now() + seconds * 1000;
    if (during) await during(end);
    const left = end - Date.now(); if (left > 0) await sleep(left);
    after = await snapshot(page, cdp);
    heapAfter = await retainedHeap(cdp);
  };
  if (trace) paint = await collectTrace(cdp, body); else await body();
  const dt = (after.at - before.at) / 1000;
  const d = (key, scale = 1) => ((after.metrics[key] || 0) - (before.metrics[key] || 0)) * scale / dt;
  const c = key => (after.counters[key] - before.counters[key]) / dt;
  const out = {
    raf: c('raf'), timers: c('timers'), mutations: c('mutations'), gl: c('gl'), canvas2d: c('canvas2d'),
    layouts: d('LayoutCount'), styles: d('RecalcStyleCount'), longTasks: c('longTasks'),
    taskMs: d('TaskDuration', 1000), scriptMs: d('ScriptDuration', 1000), layoutMs: d('LayoutDuration', 1000), styleMs: d('RecalcStyleDuration', 1000),
    heapGrowthMB: (heapAfter - heapBefore) / 1048576,
    nodes: after.metrics.Nodes,
  };
  // Main-thread cost of each animation frame the page drew (0 when it drew none).
  out.msPerFrame = out.raf >= 1 ? out.taskMs / out.raf : 0;
  if (flag('timers')) {
    const delays = Object.entries(after.counters.byDelay).map(([k, v]) => [k, (v - (before.counters.byDelay[k] || 0)) / dt]).filter(([, v]) => v > 0.2).sort((a, b) => b[1] - a[1]);
    console.log(`  timers by delay: ${delays.slice(0, 12).map(([k, v]) => `${k}:${round(v)}`).join(' ')}`);
  }
  if (flag('mutations')) {
    const where = Object.entries(after.counters.byTarget).map(([k, v]) => [k, (v - (before.counters.byTarget[k] || 0)) / dt]).filter(([, v]) => v > 0.2).sort((a, b) => b[1] - a[1]);
    console.log(`  mutations by element: ${where.slice(0, 10).map(([k, v]) => `${k}=${round(v)}`).join('  ')}`);
    const draws = Object.entries(after.counters.byCanvas).map(([k, v]) => [k, (v - (before.counters.byCanvas[k] || 0)) / dt]).filter(([, v]) => v > 0.2).sort((a, b) => b[1] - a[1]);
    if (draws.length) console.log(`  draws by canvas: ${draws.map(([k, v]) => `${k}=${round(v)}`).join('  ')}`);
  }
  if (paint) { out.paints = paint.paints / dt; out.paintMs = paint.paintMs / dt; }
  for (const k of Object.keys(out)) out[k] = round(out[k]);
  return out;
}

/** Shows the dashboard's flight trend cards (live graphs; hidden on the pad by default) and reloads. */
async function showTrendCards(page) {
  await page.waitForFunction(() => Object.keys(localStorage).some(k => k.includes('_cards_v1_')), null, {timeout: 20000});
  await page.evaluate(() => {
    for (const key of Object.keys(localStorage).filter(k => /_cards_v1_[^_]*$/.test(k))) {
      const cards = JSON.parse(localStorage.getItem(key));
      for (const card of cards) if (card.display === 'trend') card.visible = true;
      localStorage.setItem(key, JSON.stringify(cards));
    }
  });
  await page.reload();
  await page.locator('.gs26-dashboard-card').first().waitFor({timeout: 60000});
}

/** A user orbiting the camera: a slow mouse drag across the element until `end`. */
function orbit(page, selector) {
  return async end => {
    const box = await page.locator(selector).first().boundingBox();
    if (!box) return;
    const cx = box.x + box.width / 2, cy = box.y + box.height / 2;
    await page.mouse.move(cx, cy); await page.mouse.down();
    for (let i = 0; Date.now() < end; i++) { await page.mouse.move(cx + 200 * Math.sin(i / 20), cy + 60 * Math.cos(i / 20)); await sleep(16); }
    await page.mouse.up();
  };
}

async function openTab(page, label) {
  const nav = page.locator('nav[aria-label="Mission navigation"]');
  const link = nav.locator(`a[aria-label="${label}"], a[title="${label}"]`).or(nav.locator('a').filter({hasText: new RegExp(`^\\s*${label}\\s*$`)})).first();
  await link.waitFor({state: 'attached', timeout: 30000});
  if (!(await link.isVisible())) await nav.getByRole('button', {name: /^More/}).first().click();
  await link.click();
}

/** Hides every map layer (not the view switches) in the map's Layers sheet, then closes it. */
async function hideMapLayers(page) {
  await page.locator('[data-map-layers-button]').click();
  await page.locator('[data-map-layers-sheet]').waitFor();
  const ids = await page.$$eval('[data-map-layer]:checked', inputs => inputs.map(i => i.dataset.mapLayer));
  for (const id of ids.filter(id => id !== 'view_3d' && id !== 'buildings')) await page.locator(`[data-map-layer="${id}"]`).click();
  await page.keyboard.press('Escape');
  await page.locator('[data-map-layers-sheet]').waitFor({state: 'detached'});
}

/** The offline demo workspace (/preview): the local station plays a flight, no station involved. */
async function openPreview(browser, tab) {
  const context = await browser.newContext({viewport: {width: 1440, height: 900}});
  // Every page enabled, as the System overview browser test does.
  await context.addInitScript(() => { const k = 'gs26_dashboard_customization_v1_local_station___this_device'; if (!localStorage.getItem(k)) localStorage.setItem(k, '{}'); });
  await context.addInitScript(installProbe);
  const page = await context.newPage();
  const errors = []; page.on('pageerror', e => errors.push(e.message));
  const cdp = await context.newCDPSession(page);
  await cdp.send('Performance.enable', {timeDomain: 'threadTicks'});
  if (cpuThrottle > 1) await cdp.send('Emulation.setCPUThrottlingRate', {rate: cpuThrottle});
  const preview = await startStation({bundle});
  await page.goto(preview.origin + '/preview');
  await page.getByText('Demo mode — no station connected', {exact: true}).waitFor({timeout: 60000});
  await openTab(page, tab);
  return {app: {context, page, cdp, errors, close: () => preview.close()}, preview};
}

/** Waits until the map's background tile pre-cache (on in this context) is
 * caching, or gives up after `ms` (a build that never starts it). */
async function precacheRunning(page, ms = 45000) {
  await page.waitForFunction(() => /^(warming|paused)$/.test(String((window.__gs26_ground_map_cache_state || {}).state || '')), null, {timeout: ms, polling: 250}).catch(() => {});
  return page.evaluate(() => ({...(window.__gs26_ground_map_cache_state || {})}));
}

/** A page with the map tile pre-cache on (every other scenario turns it off):
 * what the background caching costs while the operator is elsewhere. */
function precacheScenario(open) {
  const scenario = async (browser, station) => {
    const app = await openApp(browser, station, {storage: {gs_map_prefetch_enabled: 'on'}});
    station.stream(rate); await sleep(1000);
    await open(app.page);
    station.stop();
    const before = await precacheRunning(app.page);
    before.served = station.tilesServed;
    console.log(`  pre-cache: ${before.state || 'not started'} ${before.completed ?? 0}/${(before.completed ?? 0) + (before.pending ?? 0)}; ${before.served} tiles served`);
    const windows = {
      idle: await measure(app, station, {settle: 1500}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
      'hidden-idle': await measure(app, station, {hidden: true}),
    };
    const after = await app.page.evaluate(() => ({...(window.__gs26_ground_map_cache_state || {})}));
    console.log(`  pre-cache after: ${after.state || 'not started'} ${after.completed ?? 0} done, ${after.pending ?? 0} pending ${after.detail || ''}; ${station.tilesServed} tiles served`);
    return {windows, app};
  };
  // Tiles take as long as from a station over Wi-Fi, so the caching spans the
  // measured windows instead of finishing in the first second over loopback.
  scenario.station = {tileDelayMs: 60};
  return scenario;
}

/** The pre-cache was caching the area when the operator opened the 3D map:
 * it waits while the map is on screen, so the map costs what map-3d does. */
function map3dPrecacheScenario() {
  const scenario = async (browser, station) => {
    const app = await openApp(browser, station, {storage: {gs26_map_view_mode_v1: '3d', gs_map_prefetch_enabled: 'on'}});
    const state = () => app.page.evaluate(() => ({...(window.__gs26_ground_map_cache_state || {})}));
    // Telemetry until the pre-cache has a position and is caching the area.
    station.stream(rate);
    await app.page.waitForFunction(() => {const s = window.__gs26_ground_map_cache_state || {}; return s.phase === 'area' && s.state === 'warming';}, null, {timeout: 90000, polling: 250}).catch(() => {});
    const before = await state();
    if (!(before.phase === 'area' && before.state === 'warming')) throw new Error(`map-3d-precache: the area pre-cache was not running (${JSON.stringify(before)})`);
    await openTab(app.page, 'Recovery Map');
    await app.page.locator('#gs26-map-3d canvas').first().waitFor({timeout: 30000}).catch(() => {});
    await sleep(4000);
    const open = await state();
    console.log(`  pre-cache: area ${before.completed} tiles before the map; with it open: ${open.state} ${open.detail || ''}`);
    const served = station.tilesServed;
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
    };
    console.log(`  pre-cache with the map open: ${station.tilesServed - served} tiles served during the windows`);
    return {windows, app};
  };
  scenario.station = {tileDelayMs: 60};
  return scenario;
}

// Each scenario returns {windows: {name: metrics}}; the page is fresh.
const SCENARIOS = {
  async dashboard(browser, station) {
    const app = await openApp(browser, station);
    await showTrendCards(app.page);
    station.stream(rate); await sleep(2000);
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
      'hidden-idle': await measure(app, station, {hidden: true}),
    };
    return {windows, app};
  },
  async 'data-charts'(browser, station) {
    const app = await openApp(browser, station);
    station.stream(rate); await sleep(1000);
    await openTab(app.page, 'Telemetry');
    await app.page.locator('canvas[id^="gs26-chart-canvas-"]').first().waitFor({timeout: 20000});
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
    };
    return {windows, app};
  },
  async 'map-2d'(browser, station) {
    const app = await openApp(browser, station, {storage: {gs26_map_view_mode_v1: '2d'}});
    station.stream(rate); await sleep(1000);
    await openTab(app.page, 'Recovery Map');
    await app.page.locator('#ground-map canvas, #ground-map .maplibregl-canvas').first().waitFor({timeout: 30000}).catch(() => {});
    await sleep(2000);
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
    };
    // Every map layer hidden in the Layers sheet: no more work than idle (its ceilings).
    await hideMapLayers(app.page);
    windows['layers-hidden:idle'] = await measure(app, station, {settle: 3000});
    return {windows, app};
  },
  async 'map-3d'(browser, station) {
    const app = await openApp(browser, station, {storage: {gs26_map_view_mode_v1: '3d'}});
    station.stream(rate); await sleep(1000);
    await openTab(app.page, 'Recovery Map');
    await app.page.locator('#gs26-map-3d canvas').first().waitFor({timeout: 30000}).catch(() => {});
    await sleep(4000);
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
      orbit: await measure(app, station, {settle: 500, during: orbit(app.page, '#gs26-map-3d canvas')}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
    };
    await hideMapLayers(app.page);
    windows['layers-hidden:idle'] = await measure(app, station, {settle: 3000});
    return {windows, app};
  },
  async 'network-topology'(browser) {
    const {app, preview} = await openPreview(browser, 'Network Topology');
    await sleep(3000);
    const windows = {
      live: await measure(app, preview, {}),
      hidden: await measure(app, preview, {hidden: true}),
    };
    return {windows, app};
  },
  async 'layout-editor'(browser, station) {
    const app = await openApp(browser, station);
    station.stream(rate); await sleep(1000);
    await openLayoutEditor(app.page, 'dashboard');
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
    };
    return {windows, app};
  },
  'map-3d-precache': map3dPrecacheScenario(),
  'dashboard-precache': precacheScenario(async page => { await showTrendCards(page); }),
  'data-charts-precache': precacheScenario(async page => {
    await openTab(page, 'Telemetry');
    await page.locator('canvas[id^="gs26-chart-canvas-"]').first().waitFor({timeout: 20000});
  }),
  'layout-editor-precache': precacheScenario(async page => { await openLayoutEditor(page, 'dashboard'); }),
  // The System overview tab against the synthetic station's telemetry.
  async 'overview-station'(browser, station) {
    const key = 'gs26_dashboard_customization_v1_' + station.origin.replace(/[^a-zA-Z0-9]/g, '_');
    const app = await openApp(browser, station, {storage: {[key]: '{}'}});
    station.stream(rate); await sleep(1000);
    await openTab(app.page, 'System overview');
    await app.page.locator('#gs26-pid-panel').waitFor({timeout: 30000});
    await sleep(2000);
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
    };
    return {windows, app};
  },
  // Mission Live's programme page in flight (no camera, so the trajectory view fills it): the path
  // grows while rows stream (live) and stands still when they stop (idle: no drawing at all).
  async 'mission-live-trajectory'(browser, station) {
    const app = await openApp(browser, station, {path: '/program?ticket=perf', ready: '#program-bar', socket: false, viewport: {width: 1440, height: 900}});
    station.stream(rate);
    await app.page.locator('#trajectory-scene canvas').waitFor({timeout: 30000});
    await sleep(2000);
    const windows = {
      live: await measure(app, station, {stream: rate}),
      idle: await measure(app, station, {settle: 3000}),
      hidden: await measure(app, station, {stream: rate, hidden: true}),
    };
    return {windows, app};
  },
  // The offline demo (no station): the local station plays a flight, and the
  // System overview tab (id live-diagrams) renders it.
  async 'live-diagrams'(browser) {
    const {app, preview} = await openPreview(browser, 'System overview');
    await app.page.locator('#gs26-pid-panel').waitFor({timeout: 30000});
    await sleep(2000);
    const windows = {
      live: await measure(app, preview, {}),
      hidden: await measure(app, preview, {hidden: true}),
    };
    return {windows, app};
  },
};

const names = (opt('scenarios') || Object.keys(SCENARIOS).join(',')).split(',').filter(Boolean);
for (const n of names) if (!SCENARIOS[n]) { console.error('unknown scenario ' + n + '; known: ' + Object.keys(SCENARIOS).join(', ')); process.exit(2); }

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY,
  args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
const all = [];
let failed = false;
try {
  for (let r = 0; r < runs; r++) {
    const result = {scenarios: {}};
    for (const name of names) {
      const own = SCENARIOS[name].station || {};
      const station = await startStation({bundle, ...own, ...(tileDelay > 0 ? {tileDelayMs: Math.max(tileDelay, own.tileDelayMs || 0)} : {})});
      let app;
      try {
        const out = await SCENARIOS[name](browser, station);
        app = out.app;
        result.scenarios[name] = {windows: out.windows};
        if (app.errors.length) console.error(`${name}: page errors: ${app.errors.slice(0, 3).join(' | ')}`);
        console.log(`${name} ${JSON.stringify(out.windows)}`);
      } catch (e) {
        failed = true; console.error(`${name}: ${e.stack || e}`);
      } finally {
        station.stop();
        if (app) { await app.context.close().catch(() => {}); await app.close?.(); }
        await station.close();
      }
    }
    all.push(result);
  }
} finally { await browser.close(); }

const summary = medianRuns(all);
summary.meta = {seconds, runs, rate, bundle: path.relative(ui, bundle) || bundle, chrome: path.basename(path.dirname(process.env.CHROME_BINARY || '')), at: new Date().toISOString()};
const out = opt('out');
if (out) fs.writeFileSync(out, JSON.stringify(summary, null, 1) + '\n');

// A table per scenario: one row per window, the gated counts first.
const COLS = ['raf', 'timers', 'mutations', 'gl', 'canvas2d', 'layouts', 'styles', 'longTasks', 'taskMs', 'scriptMs', 'msPerFrame', 'heapGrowthMB', 'nodes', 'paints'];
console.log('\nper second (heapGrowthMB over the window, nodes at its end)');
console.log(['scenario/window'.padEnd(28), ...COLS.map(c => c.padStart(9))].join(''));
for (const [scenario, data] of Object.entries(summary.scenarios)) for (const [w, m] of Object.entries(data.windows))
  console.log([`${scenario}/${w}`.padEnd(28), ...COLS.map(c => String(m[c] ?? '').padStart(9))].join(''));

if (flag('update-baseline')) {
  const previous = fs.existsSync(baselinePath) ? JSON.parse(fs.readFileSync(baselinePath, 'utf8')) : {};
  const next = {...previous, meta: summary.meta, scenarios: {...(previous.scenarios || {}), ...summary.scenarios}};
  fs.writeFileSync(baselinePath, JSON.stringify(next, null, 1) + '\n');
  console.log(`\nbaseline written: ${path.relative(ui, baselinePath)}`);
}
if (flag('check')) {
  const baseline = JSON.parse(fs.readFileSync(baselinePath, 'utf8'));
  const {failures} = compare(baseline, summary, {tolerance, gateTime: flag('gate-time')});
  if (failures.length) { console.error(`\nPerformance regressions (against ${path.relative(ui, baselinePath)}):\n  ` + failures.join('\n  ')); failed = true; }
  else console.log(`\nwithin budget of ${path.relative(ui, baselinePath)} (tolerance ${tolerance}${flag('gate-time') ? ', times gated' : ''})`);
}
process.exit(failed ? 1 : 0);

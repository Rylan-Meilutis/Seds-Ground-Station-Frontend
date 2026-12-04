// Focused benchmark of the 2D map (MapLibre) in the release web bundle.
//
//   node scripts/perf/map-bench.mjs [--bundle [NAME=]DIR[,NAME=DIR...]] [--runs N]
//        [--sizes phone,desktop] [--seconds N] [--cpu-throttle N] [--out FILE]
//
// Several bundles (say one built with each MapLibre version) are measured
// interleaved, in alternating order, so a busy machine slows them alike.
// Against the synthetic station (station.mjs), for each viewport size
// (phone 430x932 at 3x, desktop 1440x1000) and run, on a fresh page:
//   loadMs     Recovery Map tab click until the map has loaded every tile
//   pan / zoom / ease  a mouse drag back and forth, wheel zooms in and out,
//              then the map's own eased camera moves, for --seconds each with
//              the telemetry stream stopped (input every animation frame)
//   live       the telemetry stream running at 400 rows/s, the map untouched
// Per window: drawn map frames per second, the main-thread time of each map
// frame (MapLibre's render, median and p95), the interval between drawn
// frames (median and p95), WebGL draw calls per frame and script ms per
// second (Chrome's Performance metrics). The JS heap is read after a full
// garbage collection once the map has loaded and again at the end. Each web
// bundle is sized raw and gzipped (it carries MapLibre inside its Wasm).
// Prints medians across runs (p95s are the median of each run's p95). Used to
// compare MapLibre versions on one machine; it gates nothing.
// Environment: PLAYWRIGHT_MODULE (Playwright's index.mjs) and CHROME_BINARY.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import {fileURLToPath} from 'node:url';
import {startStation} from './station.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, '../..');
const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf('--' + name); return i >= 0 ? args[i + 1] : fallback; };
const targetDir = process.env.CARGO_TARGET_DIR ? path.resolve(process.env.CARGO_TARGET_DIR) : path.join(ui, 'target');
const bundles = opt('bundle', process.env.GS_UI_BUNDLE || path.join(targetDir, 'dx/groundstation_frontend/release/web/public')).split(',')
  .map((b, i, all) => { const [name, dir] = b.includes('=') ? b.split('=') : [all.length > 1 ? `bundle${i + 1}` : 'bundle', b]; return {name, dir: path.resolve(dir)}; });
const runs = Number(opt('runs', 3));
const seconds = Number(opt('seconds', 4));
const cpuThrottle = Number(opt('cpu-throttle', 1));
const SIZES = {
  phone: {viewport: {width: 430, height: 932}, deviceScaleFactor: 3, isMobile: true, hasTouch: true},
  desktop: {viewport: {width: 1440, height: 1000}, deviceScaleFactor: 1},
};
const sizes = opt('sizes', 'phone,desktop').split(',');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const quantile = (values, q) => { const s = [...values].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(q * (s.length - 1) + 0.5))] : 0; };
const median = values => quantile(values, 0.5);
const r2 = v => Math.round(v * 100) / 100;

/** Before the app loads: counts WebGL draw calls with as little overhead as
 * possible (the perf smoke's probe does more per call, which would charge a
 * version that draws more with script time of the probe's own). */
function installDrawCounter() {
  window.__glDraws = 0;
  for (const proto of [window.WebGLRenderingContext?.prototype, window.WebGL2RenderingContext?.prototype]) {
    if (!proto) continue;
    for (const name of ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced', 'drawRangeElements', 'clear']) {
      const fn = proto[name];
      if (typeof fn === 'function') proto[name] = function (...a) { window.__glDraws++; return fn.apply(this, a); };
    }
  }
}

/** In the page: times every MapLibre render and notes when it ran. */
function installFrameRecorder() {
  const map = window.__gs26_ground_map;
  if (!map || map.__benchWrapped) return;
  const render = map._render;
  window.__mapFrames = [];
  map._render = function (...a) {
    const t0 = performance.now();
    const out = render.apply(this, a);
    window.__mapFrames.push([t0, performance.now() - t0]);
    return out;
  };
  map.__benchWrapped = true;
}

/**
 * In the page, one input per animation frame for `ms` (so the input keeps up
 * with the display, unlike one Playwright call per move): 'pan' drags the
 * mouse in a loop, 'zoom' turns the wheel in then out, 'ease' runs the map's
 * own camera animations (zoom, pan and turn) back to back.
 */
function gesture({kind, ms}) {
  const map = window.__gs26_ground_map, el = map.getCanvas(), b = el.getBoundingClientRect();
  const cx = b.left + b.width / 2, cy = b.top + b.height / 2, reach = Math.min(b.width, b.height) * 0.3;
  const fire = (type, x, y, extra = {}) => el.dispatchEvent(new (type === 'wheel' ? WheelEvent : MouseEvent)(type, {bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, buttons: type === 'mouseup' ? 0 : 1, ...extra}));
  const start = performance.now(), home = map.getCenter(), z0 = map.getZoom();
  return new Promise(resolve => {
    let i = 0;
    if (kind === 'pan') fire('mousedown', cx, cy);
    const step = () => {
      const t = performance.now() - start;
      if (t >= ms) {
        if (kind === 'pan') fire('mouseup', cx, cy);
        map.stop(); resolve(); return;
      }
      i++;
      if (kind === 'pan') fire('mousemove', cx + reach * Math.sin(i / 20), cy + reach * 0.6 * (Math.cos(i / 20) - 1));
      else if (kind === 'zoom') fire('wheel', cx, cy, {deltaY: (Math.floor(i / 40) % 2 ? 1 : -1) * 20, deltaMode: 0, buttons: 0});
      else if (!map.isMoving()) {
        const k = Math.floor(t / 1000) % 4;
        map.easeTo({center: [home.lng + (k === 1 ? 0.01 : 0), home.lat + (k === 2 ? 0.01 : 0)], zoom: z0 + (k % 2 ? 1.5 : 0), bearing: k * 30, duration: 900});
      }
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
}

async function window_(page, cdp, during) {
  await page.evaluate(() => { window.__mapFrames = []; });
  const m0 = Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map(m => [m.name, m.value]));
  const gl0 = await page.evaluate(() => window.__glDraws);
  const t0 = Date.now();
  await during(t0 + seconds * 1000);
  const left = t0 + seconds * 1000 - Date.now(); if (left > 0) await sleep(left);
  const dt = (Date.now() - t0) / 1000;
  const m1 = Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map(m => [m.name, m.value]));
  const gl1 = await page.evaluate(() => window.__glDraws);
  const frames = await page.evaluate(() => window.__mapFrames);
  const cost = frames.map(f => f[1]);
  const gaps = frames.slice(1).map((f, i) => f[0] - frames[i][0]);
  return {
    fps: frames.length / dt, renderMs: median(cost), renderP95: quantile(cost, 0.95),
    frameGapMs: median(gaps), frameGapP95: quantile(gaps, 0.95),
    glPerFrame: frames.length ? (gl1 - gl0) / frames.length : 0,
    scriptMsPerS: (m1.ScriptDuration - m0.ScriptDuration) * 1000 / dt,
    taskMsPerS: (m1.TaskDuration - m0.TaskDuration) * 1000 / dt,
  };
}

const heap = async cdp => { await cdp.send('HeapProfiler.collectGarbage'); return (await cdp.send('Runtime.getHeapUsage')).usedSize / 1048576; };

async function once(browser, size, bundle) {
  const station = await startStation({bundle});
  const context = await browser.newContext(SIZES[size]);
  try {
    await context.addInitScript(({session, origin}) => {
      localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
      localStorage.setItem('gs_map_prefetch_enabled', 'off');
      localStorage.setItem('gs26_map_view_mode_v1', '2d');
    }, {session: station.session, origin: station.origin});
    await context.addInitScript(installDrawCounter);
    const page = await context.newPage();
    const errors = []; page.on('pageerror', e => errors.push(e.message));
    const cdp = await context.newCDPSession(page);
    await cdp.send('Performance.enable', {timeDomain: 'threadTicks'});
    if (cpuThrottle > 1) await cdp.send('Emulation.setCPUThrottlingRate', {rate: cpuThrottle});
    await page.goto(station.origin + '/dashboard');
    await page.locator('.gs26-dashboard-card').first().waitFor({timeout: 60000});
    for (let i = 0; i < 200 && !station.sockets.size; i++) await sleep(50);
    station.stream(400); await sleep(1500);
    // Recovery Map, from the navigation (the phone keeps it in a drawer).
    const toggle = page.locator('.gs26-mobile-sidebar-toggle');
    if (await toggle.isVisible()) await toggle.click();
    const nav = page.locator('nav[aria-label="Mission navigation"]');
    const link = nav.locator('a[aria-label="Recovery Map"], a[title="Recovery Map"]').or(nav.locator('a').filter({hasText: /^\s*Recovery Map\s*$/})).first();
    await link.waitFor({state: 'attached', timeout: 30000});
    if (!(await link.isVisible())) await nav.getByRole('button', {name: /^More/}).first().click();
    const clicked = Date.now();
    await link.click();
    await page.waitForFunction(() => { const m = window.__gs26_ground_map; return !!(m && m.loaded() && m.areTilesLoaded() && m.isStyleLoaded()); }, null, {timeout: 60000, polling: 'raf'});
    const loadMs = Date.now() - clicked;
    station.stop();
    await page.evaluate(installFrameRecorder);
    await sleep(1500);
    const heapLoaded = await heap(cdp);
    const pan = await window_(page, cdp, end => page.evaluate(gesture, {kind: 'pan', ms: end - Date.now()}));
    await sleep(800);
    const zoom = await window_(page, cdp, end => page.evaluate(gesture, {kind: 'zoom', ms: end - Date.now()}));
    await sleep(800);
    const ease = await window_(page, cdp, end => page.evaluate(gesture, {kind: 'ease', ms: end - Date.now()}));
    await sleep(800);
    station.stream(400);
    const live = await window_(page, cdp, async () => {});
    station.stop();
    const heapEnd = await heap(cdp);
    if (errors.length) console.error(`  page errors: ${errors.slice(0, 3).join(' | ')}`);
    const maplibre = await page.evaluate(() => (window.maplibregl && window.maplibregl.getVersion && window.maplibregl.getVersion()) || '?');
    return {maplibre, loadMs, heapLoadedMB: heapLoaded, heapEndMB: heapEnd, pan, zoom, ease, live};
  } finally {
    station.stop(); await context.close().catch(() => {}); await station.close();
  }
}

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY,
  args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
const results = {};
try {
  for (let r = 0; r < runs; r++) for (const size of sizes) {
    for (const b of r % 2 ? [...bundles].reverse() : bundles) {
      const out = await once(browser, size, b.dir);
      ((results[b.name] ||= {})[size] ||= []).push(out);
      console.log(`${b.name} (MapLibre ${out.maplibre}) ${size} run ${r + 1}: load ${out.loadMs} ms; render median/p95 ms: pan ${r2(out.pan.renderMs)}/${r2(out.pan.renderP95)} at ${r2(out.pan.fps)} fps, zoom ${r2(out.zoom.renderMs)}/${r2(out.zoom.renderP95)}, ease ${r2(out.ease.renderMs)}/${r2(out.ease.renderP95)}`);
    }
  }
} finally { await browser.close(); }

const gz = f => zlib.gzipSync(fs.readFileSync(f), {level: 9}).length;
const WINDOWS = ['pan', 'zoom', 'ease', 'live'];
const summary = {};
for (const b of bundles) {
  // The files the page loads: index.html and what it, or a script it loads, names (a dx
  // output directory keeps earlier builds' hashed files too).
  const all = fs.readdirSync(b.dir, {recursive: true}).map(f => path.join(b.dir, f)).filter(f => fs.statSync(f).isFile());
  const files = [path.join(b.dir, 'index.html')];
  for (let i = 0; i < files.length; i++) {
    if (!/\.(html|js)$/.test(files[i])) continue;
    const text = fs.readFileSync(files[i], 'utf8');
    for (const f of all) if (!files.includes(f) && text.includes(path.basename(f))) files.push(f);
  }
  const sum = {webBytes: files.reduce((n, f) => n + fs.statSync(f).size, 0), webGzip: files.reduce((n, f) => n + gz(f), 0), sizes: {}};
  for (const [size, list] of Object.entries(results[b.name] || {})) {
    const s = {maplibre: list[0].maplibre, loadMs: median(list.map(x => x.loadMs)), loadP95: quantile(list.map(x => x.loadMs), 0.95),
      heapLoadedMB: r2(median(list.map(x => x.heapLoadedMB))), heapEndMB: r2(median(list.map(x => x.heapEndMB)))};
    for (const w of WINDOWS) {
      s[w] = {};
      for (const k of Object.keys(list[0][w])) s[w][k] = r2(median(list.map(x => x[w][k])));
    }
    sum.sizes[size] = s;
  }
  summary[b.name] = sum;
}
// One table per viewport size: a row per metric, a column per bundle.
for (const size of sizes) {
  console.log(`\n${size} (medians of ${runs} runs)`);
  const row = (label, get) => console.log([label.padEnd(24), ...bundles.map(b => String(get(summary[b.name]) ?? '').padStart(14))].join(''));
  row('', s => s.sizes[size]?.maplibre);
  row('web bundle KiB (gzip)', s => `${Math.round(s.webBytes / 1024)} (${Math.round(s.webGzip / 1024)})`);
  for (const k of ['loadMs', 'loadP95', 'heapLoadedMB', 'heapEndMB']) row(k, s => s.sizes[size]?.[k]);
  for (const w of WINDOWS) for (const k of Object.keys(summary[bundles[0].name].sizes[size][w])) row(`${w} ${k}`, s => s.sizes[size]?.[w]?.[k]);
}
const out = opt('out');
if (out) fs.writeFileSync(out, JSON.stringify({summary, results}, null, 1) + '\n');

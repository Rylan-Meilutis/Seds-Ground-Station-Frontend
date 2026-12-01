// The audience programme's live diagram (station_ui/scripts/program-diagram.js)
// on the real programme page, drawn by the browser at broadcast sizes
// (1920×1080 and 1280×720): in every bundled view (and the ground test with
// its IGT rocket), with fresh, stale and missing values, no text meets
// another text, a shape or a line, text inside a node stays inside it
// (tests/lib/diagram-overlap.mjs, half a screen pixel of tolerance), and a
// changing text never outgrows the room reserved for it. The header is the
// title and the provenance badge. Local routes only; no station.
//
//   node tests/program-diagram-overlap-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves a screenshot of each view and size)
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {overlaps, readRenderedModel} from './lib/diagram-overlap.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const shots = process.env.GS_UI_ARTIFACTS;
if (shots) fs.mkdirSync(shots, {recursive: true});
const dir = 'src/telemetry_dashboard/live_diagrams/topologies';
const topologies = fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort().map((f) => JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')));
for (const id of ['flight', 'test_fire', 'ground_test', 'network']) assert(topologies.some((t) => t.id === id), id);

// The delayed snapshot's diagram inputs for every binding in `topology`:
// fresh values, everything stale, or nothing reported.
function inputs(topology, moment, igt) {
  const rows = new Map(), boards = new Set(), controls = new Set(), links = {}, topo = {}, status = {igt};
  const fresh = moment === 'fresh', age = fresh ? 100 : 9000;
  const walk = (o) => {
    if (Array.isArray(o)) return o.forEach(walk);
    if (!o || typeof o !== 'object') return;
    if (typeof o.telemetry === 'string') {
      const key = o.telemetry + '|' + (o.sender || 'X'), row = rows.get(key) || {t: o.telemetry, s: o.sender || 'X', v: [], age_ms: age};
      while (row.v.length <= (o.index || 0)) row.v.push(row.t === 'VALVE_STATE' ? 1 : 1234.5678);
      rows.set(key, row);
    }
    if (typeof o.board === 'string') boards.add(o.board);
    if (typeof o.control === 'string') controls.add(o.control);
    if (typeof o.status === 'string') {
      if (o.status.startsWith('link:')) links[o.status.slice(5)] = {state: fresh ? 'fresh' : 'stale', summary: fresh ? '4/4 boards' : '0/4 boards', age_ms: age};
      else if (o.status.startsWith('topology:')) topo[o.status.slice(9)] = {online: fresh, age_ms: age};
      else status[o.status] = fresh ? 'Pressurizing the run tank' : 'Waiting for the station';
    }
    for (const v of Object.values(o)) walk(v);
  };
  walk(topology);
  if (moment === 'missing') return {rows: [], boards: [], controls: [], status: {igt}};
  return {rows: [...rows.values()], boards: [...boards].map((s) => ({s, seen: fresh, age_ms: fresh ? 100 : 720000})),
    controls: [...controls].map((cmd) => ({cmd, actuated: true, requested: fresh ? true : null})),
    status: {...status, links, topology: topo, provenance: fresh ? 'Live' : 'SIMULATED'}};
}

let state = null;
const browser = await chromium.launch({headless: true, ...(process.env.CHROME_BINARY ? {executablePath: process.env.CHROME_BINARY} : {})});
const checked = [], failures = [], errors = [];
async function open(width, height) {
  const page = await browser.newPage({viewport: {width, height}});
  page.on('pageerror', (e) => errors.push(e.message));
  page.setDefaultTimeout(12000);
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== 'http://station.invalid') return route.abort();
    const files = {'/api/media-assets/program': 'station_ui/pages/program.html', '/assets/program-diagram.js': 'station_ui/scripts/program-diagram.js', '/assets/program-studio.js': 'station_ui/scripts/program-studio.js', '/assets/program-art.js': 'station_ui/scripts/program-art.js', '/assets/stream-sequence-visuals.js': 'station_ui/scripts/stream-sequence-visuals.js'};
    if (files[url.pathname]) return route.fulfill({contentType: url.pathname.endsWith('/program') ? 'text/html' : 'text/javascript', body: fs.readFileSync(files[url.pathname])});
    if (url.pathname === '/api/media-assets/program/state') return route.fulfill({json: {...state, server_now_ms: Date.now()}});
    if (url.pathname.startsWith('/api/')) return route.fulfill({json: {}});
    return route.fulfill({contentType: 'text/javascript', body: ''});
  });
  return page;
}
async function check(page, label) {
  const model = await page.evaluate(readRenderedModel, '#diagram-scene svg');
  assert(model.texts.length > 10 && model.shapes.length > 5 && model.lines.length > 3, label + ': the diagram is drawn');
  const tolerance = Math.min(0.5 / model.scale, 0.5);
  const found = overlaps(model, {tolerance});
  assert.deepEqual(found, [], `${label} (${model.scale.toFixed(2)} px per unit): ${found.length} overlaps\n${found.join('\n')}`);
  const over = await page.evaluate((slack) => [...document.querySelectorAll('#diagram-scene svg text[data-slot]')]
    .filter((t) => t.textContent.trim() && t.getBBox().width > Number(t.dataset.slot) + slack)
    .map((t) => `"${t.textContent}" ${t.getBBox().width.toFixed(1)} > ${t.dataset.slot}`), 2 * tolerance);
  assert.deepEqual(over, [], label + ': text wider than its room');
  checked.push(label);
}

try {
  for (const [width, height] of [[1920, 1080], [1280, 720]]) {
    const page = await open(width, height);
    let first = true;
    for (const topology of topologies) {
      for (const igt of topology.id === 'ground_test' ? [false, true] : [false]) {
        for (const moment of ['fresh', 'stale', 'missing']) {
          const label = `${topology.id}${igt ? ' (IGT)' : ''}, ${moment}, at ${width}×${height}`;
          state = {broadcast: {label: 'Programme', layout: `diagram-${topology.id}`, delay_seconds: 3, replay: null}, streams: [], studio: null,
            diagram_topology: topology, telemetry: {phase: 'Fill', profile: 'ground', scene: 'inherit', cycle_seconds: 5, stats_per_page: 3, t_clock: 'T- 00:10:00.00', stats: [], diagram: inputs(topology, moment, igt)}, vehicle_geometry_hash: null};
          if (first) { await page.goto('http://station.invalid/api/media-assets/program?ticket=EXAMPLE&clean=1'); first = false; }
          await page.waitForFunction(([id, prov]) => {
            const svg = document.querySelector('#diagram-scene svg');
            return svg && svg.getAttribute('aria-label') && document.querySelector('#diagram-scene')?.dataset.diagram === id
              && document.querySelector('#diagram-scene .gs-pd-badge')?.textContent === prov;
          }, [topology.id + (igt ? ':igt' : ''), moment === 'fresh' ? 'Live' : moment === 'stale' ? 'SIMULATED' : 'Live']);
          await page.waitForTimeout(400);
          if (shots && moment !== 'missing') await page.screenshot({path: `${shots}/program-${topology.id}${igt ? '-igt' : ''}-${moment}-${width}.png`});
          try { await check(page, label); } catch (e) { failures.push(e.message); }
        }
      }
    }
    // The header: the title and the provenance badge, on one line.
    const head = await page.locator('#diagram-scene .gs-pd-head').boundingBox();
    assert(head.height < height * 0.08, `the header stays one line (${head.height} px)`);
    await page.close();
  }
  assert.deepEqual(failures, [], failures.join('\n\n'));
  assert.deepEqual(errors, []);
  console.log(`PASS: programme diagram: no text overlaps a line, a shape or other text, and changing text keeps to its room (${checked.length} checks: ${checked.join('; ')})`);
} finally { await browser.close(); }

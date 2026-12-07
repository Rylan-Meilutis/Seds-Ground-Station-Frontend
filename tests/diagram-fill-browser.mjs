// Full-screen diagrams fill their area (docs/live-diagrams.md, "Full screen"):
// the System overview's full screen (every bundled view, at /preview of the
// web bundle) and the audience programme's diagram scene (the real programme
// page, local routes only), at 1920×1080, 1440×900, 1180×820 and 820×1180
// (iPad) and 430×932 (phone). The drawn diagram fills at least 95 % of the
// limiting dimension of the area between the header row and the legend (the
// legend moves beside the diagram when that leaves it larger), keeps its
// aspect ratio, overlaps neither the header nor the legend, and no text meets
// another; the page never scrolls. Below the readable floor (a phone) it keeps
// that scale and pans inside the screen instead of shrinking. Turning an iPad
// re-fits it, and the exit button stays reachable. No station, zero network.
//
//   GS_PREVIEW_URL=http://127.0.0.1:19096 node tests/diagram-fill-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves a screenshot per size)
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {overlaps, readRenderedModel} from './lib/diagram-overlap.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const base = (process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096').replace(/\/$/, '');
const shots = process.env.GS_UI_ARTIFACTS;
if (shots) fs.mkdirSync(shots, {recursive: true});
const SIZES = [[1920, 1080], [1440, 900], [1180, 820], [820, 1180], [430, 932]];
// render.rs FIT_MIN_SCALE / program-diagram.js FIT_MIN_SCALE.
const FLOOR = 0.55;
const dir = 'src/telemetry_dashboard/live_diagrams/topologies';
const topologies = fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort().map((f) => JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')));

// The geometry of a filling diagram, read in the page: `root` holds the
// header, the SVG's scroll box and the legend.
function readFit([rootSel, headSel, boxSel, legendSel]) {
  const root = document.querySelector(rootSel), head = root.querySelector(headSel), box = root.querySelector(boxSel);
  const svg = box.querySelector('svg'), legend = root.querySelector(legendSel);
  const vb = svg.viewBox.baseVal, r = svg.getBoundingClientRect(), cs = getComputedStyle(root);
  const scale = Math.min(r.width / vb.width, r.height / vb.height);
  const dw = vb.width * scale, dh = vb.height * scale;
  const drawn = {x0: r.x + (r.width - dw) / 2, y0: r.y + (r.height - dh) / 2};
  Object.assign(drawn, {x1: drawn.x0 + dw, y1: drawn.y0 + dh});
  const rr = root.getBoundingClientRect(), hr = head.getBoundingClientRect(), lr = legend.getBoundingClientRect();
  const side = root.dataset.legend === 'side', shown = lr.width > 0 && lr.height > 0;
  const left = rr.left + parseFloat(cs.paddingLeft), right = rr.right - parseFloat(cs.paddingRight);
  const bottom = rr.bottom - parseFloat(cs.paddingBottom);
  const area = {w: right - left - (side && shown ? lr.width + (parseFloat(cs.columnGap) || 0) : 0), h: (!side && shown ? lr.top : bottom) - hr.bottom};
  // The frames, as drawn, against the view box: the aspect ratio holds.
  let ux0 = Infinity, uy0 = Infinity, ux1 = -Infinity, uy1 = -Infinity, sx0 = Infinity, sy0 = Infinity, sx1 = -Infinity, sy1 = -Infinity;
  for (const f of svg.querySelectorAll('rect.pid-frame')) {
    const b = f.getBBox(), s = f.getBoundingClientRect();
    ux0 = Math.min(ux0, b.x); uy0 = Math.min(uy0, b.y); ux1 = Math.max(ux1, b.x + b.width); uy1 = Math.max(uy1, b.y + b.height);
    sx0 = Math.min(sx0, s.left); sy0 = Math.min(sy0, s.top); sx1 = Math.max(sx1, s.right); sy1 = Math.max(sy1, s.bottom);
  }
  const ratioDrawn = (sx1 - sx0) / (sy1 - sy0), ratioUnits = (ux1 - ux0) / (uy1 - uy0);
  const hit = (a, b) => a.x0 < b.right - 0.5 && b.left < a.x1 - 0.5 && a.y0 < b.bottom - 0.5 && b.top < a.y1 - 0.5;
  const pans = box.scrollWidth > box.clientWidth + 1 || box.scrollHeight > box.clientHeight + 1;
  // Clip the drawn box to what the scroll box shows before comparing with the header and legend.
  const br = box.getBoundingClientRect(), seen = {x0: Math.max(drawn.x0, br.left), y0: Math.max(drawn.y0, br.top), x1: Math.min(drawn.x1, br.right), y1: Math.min(drawn.y1, br.bottom)};
  let smallest = Infinity;
  for (const t of svg.querySelectorAll('text')) if (t.textContent.trim()) smallest = Math.min(smallest, parseFloat(getComputedStyle(t).fontSize) * scale);
  return {scale, dw, dh, area, side, pans, ratioDrawn, ratioUnits, smallest,
    headHit: hit(seen, hr), legendHit: shown && hit(seen, lr),
    pageScrolls: document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight};
}

function checkFit(label, m) {
  const fill = Math.max(m.dw / m.area.w, m.dh / m.area.h);
  assert(fill >= 0.95, `${label}: fills ${(fill * 100).toFixed(1)} % of the limiting dimension ${JSON.stringify(m)}`);
  assert(Math.abs(m.ratioDrawn / m.ratioUnits - 1) < 0.01, `${label}: aspect ratio kept ${JSON.stringify(m)}`);
  assert(!m.pageScrolls, `${label}: the page does not scroll`);
  assert(!m.headHit && !m.legendHit, `${label}: clear of the header and the legend ${JSON.stringify(m)}`);
  if (m.pans) assert(Math.abs(m.scale - FLOOR) < 0.01, `${label}: pans only at the readable floor ${JSON.stringify(m)}`);
  else assert(m.dw <= m.area.w + 1 && m.dh <= m.area.h + 1, `${label}: whole diagram on screen ${JSON.stringify(m)}`);
  assert(m.scale >= FLOOR - 0.01, `${label}: never drawn below the floor (scale ${m.scale.toFixed(2)}, smallest text ${m.smallest.toFixed(1)} px)`);
}

async function noOverlaps(page, sel, label) {
  const model = await page.evaluate(readRenderedModel, sel);
  const found = overlaps(model, {tolerance: Math.min(0.5 / model.scale, 0.5)});
  assert.deepEqual(found, [], `${label}: ${found.length} overlaps\n${found.join('\n')}`);
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const errors = [], requests = [], checked = [];
try {
  // The System overview's full screen.
  const PANEL = ['#gs26-pid-panel', '.gs26-pid-title', '.gs26-pid-svg', '.gs26-pid-legend'];
  for (const [width, height] of SIZES) {
    const phone = width < 600;
    const context = await browser.newContext({viewport: {width, height}, ...(phone ? {deviceScaleFactor: 2, isMobile: true, hasTouch: true} : {})});
    const page = await context.newPage();
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('request', (r) => { const u = new URL(r.url()); if (u.protocol === 'blob:' || u.protocol === 'data:' || u.origin === new URL(base).origin && !u.pathname.startsWith('/api')) return; requests.push(r.method() + ' ' + r.url()); });
    await page.goto(base + '/preview');
    await page.getByText('Demo mode — no station connected', {exact: true}).waitFor({timeout: 60000});
    const link = page.locator('nav[aria-label="Mission navigation"] a[aria-label="System overview"]');
    if (!(await link.isVisible())) { const menu = page.getByRole('button', {name: /menu|navigation|tabs/i}).first(); if (await menu.count()) await menu.click(); }
    await link.click();
    await page.locator('#gs26-pid-panel').waitFor({timeout: 30000});
    for (const view of ['flight', 'test_fire', 'ground_test', 'network']) {
      await page.locator(`[role=toolbar][aria-label=Diagram] button[data-view="${view}"]`).click();
      await page.locator(`#gs26-pid-panel[data-diagram-panel="${view}"]`).waitFor();
      await page.locator('#gs26-pid-panel').getByRole('button', {name: 'Full screen'}).click();
      await page.locator('#gs26-pid-panel[data-full=true][data-legend]').waitFor({timeout: 5000});
      await page.waitForTimeout(250);
      const label = `overview ${view} at ${width}×${height}`;
      const m = await page.evaluate(readFit, PANEL);
      checkFit(label, m);
      if (view === 'flight') {
        assert.equal(m.side, width / height > 1.2, `${label}: legend ${m.side ? 'beside' : 'below'} the diagram`);
        await noOverlaps(page, '#gs26-pid-panel svg.gs26-pid', label);
        if (shots) await page.screenshot({path: `${shots}/diagram-fill-overview-${width}x${height}.png`});
      }
      if (m.pans) {
        // It pans along whichever side overflows (a tall view, such as the
        // ground test with the vehicle, pans down): the scroll box moves, the page does not.
        const moved = await page.locator('#gs26-pid-panel .gs26-pid-svg').evaluate((b) => {
          if (b.scrollWidth > b.clientWidth + 1) b.scrollLeft = 120;
          else b.scrollTop = 120;
          return b.scrollLeft + b.scrollTop;
        });
        assert(moved > 0, `${label}: pans`);
      }
      // The exit button stays on top and reachable.
      const exit = page.locator('#gs26-pid-panel').getByRole('button', {name: 'Exit full screen'});
      assert(await exit.evaluate((b) => { const r = b.getBoundingClientRect(); return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === b; }), `${label}: exit button reachable`);
      checked.push(label);
      await exit.click();
      await page.locator('#gs26-pid-panel[data-full=false]').waitFor();
      assert.equal(await page.locator('#gs26-pid-panel').getAttribute('data-legend'), null, `${label}: placement dropped on leaving`);
    }
    // An iPad turned: the same full screen re-fits (legend beside, then below).
    if (width === 1180) {
      await page.locator('[role=toolbar][aria-label=Diagram] button[data-view="flight"]').click();
      await page.locator('#gs26-pid-panel').getByRole('button', {name: 'Full screen'}).click();
      await page.locator('#gs26-pid-panel[data-legend=side]').waitFor({timeout: 5000});
      await page.setViewportSize({width: 820, height: 1180});
      await page.locator('#gs26-pid-panel[data-legend=below]').waitFor({timeout: 5000});
      await page.waitForTimeout(250);
      checkFit('overview flight turned to 820×1180', await page.evaluate(readFit, PANEL));
      await page.setViewportSize({width: 1180, height: 820});
      await page.locator('#gs26-pid-panel[data-legend=side]').waitFor({timeout: 5000});
      await page.waitForTimeout(250);
      checkFit('overview flight turned back to 1180×820', await page.evaluate(readFit, PANEL));
      checked.push('overview turned');
    }
    await context.close();
  }

  // The programme's diagram scene: the broadcast (clean feed) fits the whole
  // diagram at any size; its full screen keeps the readable floor.
  let state = null;
  const ROOT = ['#diagram-scene .gs-pd', '.gs-pd-head', '.gs-pd-box', '.gs-pd-legend'];
  for (const [width, height] of SIZES) {
    const page = await browser.newPage({viewport: {width, height}});
    page.on('pageerror', (e) => errors.push(e.message));
    await page.route('**/*', async (route) => {
      const url = new URL(route.request().url());
      if (url.origin !== 'http://station.invalid') return route.abort();
      const files = {'/api/media-assets/program': 'station_ui/pages/program.html', '/assets/program-diagram.js': 'station_ui/scripts/program-diagram.js', '/assets/program-studio.js': 'station_ui/scripts/program-studio.js', '/assets/program-art.js': 'station_ui/scripts/program-art.js', '/assets/stream-sequence-visuals.js': 'station_ui/scripts/stream-sequence-visuals.js'};
      if (files[url.pathname]) return route.fulfill({contentType: url.pathname.endsWith('/program') ? 'text/html' : 'text/javascript', body: fs.readFileSync(files[url.pathname])});
      if (url.pathname === '/api/media-assets/program/state') return route.fulfill({json: {...state, server_now_ms: Date.now()}});
      if (url.pathname.startsWith('/api/')) return route.fulfill({json: {}});
      return route.fulfill({contentType: 'text/javascript', body: ''});
    });
    let first = true;
    for (const topology of topologies) {
      state = {broadcast: {label: 'Programme', layout: `diagram-${topology.id}`, delay_seconds: 3, replay: null}, streams: [], studio: null, diagram_topology: topology,
        telemetry: {phase: 'Fill', profile: 'ground', scene: 'inherit', cycle_seconds: 5, stats_per_page: 3, t_clock: 'T- 00:10:00.00', stats: [], diagram: {rows: [], boards: [], controls: [], status: {}}}, vehicle_geometry_hash: null};
      if (first) { await page.goto('http://station.invalid/api/media-assets/program?ticket=EXAMPLE&clean=1'); first = false; }
      await page.waitForFunction((id) => document.querySelector('#diagram-scene')?.dataset.diagram === id && document.querySelector('#diagram-scene .gs-pd[data-legend]'), topology.id);
      await page.waitForTimeout(250);
      const label = `programme ${topology.id} at ${width}×${height}`;
      const m = await page.evaluate(readFit, ROOT);
      assert(!m.pans, `${label}: the broadcast never crops`);
      const fill = Math.max(m.dw / m.area.w, m.dh / m.area.h);
      assert(fill >= 0.95 && !m.pageScrolls && !m.headHit && !m.legendHit && Math.abs(m.ratioDrawn / m.ratioUnits - 1) < 0.01, `${label}: fills ${(fill * 100).toFixed(1)} % ${JSON.stringify(m)}`);
      if (topology.id === 'flight') {
        await noOverlaps(page, '#diagram-scene svg', label);
        if (shots) await page.screenshot({path: `${shots}/diagram-fill-programme-${width}x${height}.png`});
        // Its full screen: fitted, never below the floor.
        await page.evaluate(() => window.gsProgramDiagram.enterFull(document.querySelector('#diagram-scene')));
        await page.waitForTimeout(300);
        checkFit(label + ', full screen', await page.evaluate(readFit, ROOT));
        await page.evaluate(() => window.gsProgramDiagram.leaveFull());
      }
      checked.push(label);
    }
    await page.close();
  }
  assert.deepEqual(requests, [], 'no network requests');
  assert.deepEqual(errors, []);
  console.log(`PASS: full-screen diagrams fill their area at every size, aspect kept, no overlaps, the page never scrolls, a readable floor that pans (${checked.length} checks)`);
} finally { await browser.close(); }

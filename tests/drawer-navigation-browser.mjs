// Leaving the Map (2D and 3D) through the phone navigation drawer, as the
// iPhone UI audit does: the real web bundle against the synthetic map station
// (tests/lib/map-station.mjs) at 430x932 with touch, in Chromium and in
// Playwright's WebKit (WEBKIT_BINARY: its executable; without one Playwright's
// own WebKit is tried, and a machine without WebKit runs Chromium only and
// says so). For each view, and again after Mission Live's Back has returned to
// the Map:
// - the open drawer covers the page: every point of its panel hit-tests to the
//   panel (no page text, map, canvas or map control drawn over it), no page
//   text under it is reachable, and the phone text audit (tests/lib/text-audit.mjs)
//   reports no drawer label over the page behind;
// - a tap on another page in the drawer lands on that page's link and
//   completes within 1 s: the title names the page, the drawer is closed and
//   neither map is left in the document;
// - the page then responds (evaluate round trips under 250 ms) and the drawer
//   opens and closes again.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/drawer-navigation-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {startMapStation, session, trajectory} from './lib/map-station.mjs';
import {auditText} from './lib/text-audit.mjs';
const pw = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/release/web/public');
if (!fs.existsSync(path.join(root, 'index.html'))) { console.log('SKIP: no web bundle at ' + root); process.exit(77); }
const station = await startMapStation(root), {origin} = station;

const launchers = [['Chromium', () => pw.chromium.launch({headless: true,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl'],
  ...(process.env.CHROME_BINARY ? {executablePath: process.env.CHROME_BINARY} : {})})],
 ['WebKit', () => pw.webkit.launch(process.env.WEBKIT_BINARY ? {executablePath: process.env.WEBKIT_BINARY} : {})]];
const host3d = '#gs26-map-3d .gs26-map3d';
const passed = [];

async function run(name, browser) {
  const context = await browser.newContext({viewport: {width: 430, height: 932}, hasTouch: true, isMobile: name !== 'WebKit'});
  await context.addInitScript(({session, origin}) => {
    if (window !== window.top) return;
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'ui-token', session, remember_me: true}}]}));
    localStorage.removeItem('navigation-style');
    localStorage.setItem('navigation-rail-collapsed', 'true');
  }, {session, origin});
  const sockets = new Set();
  await context.routeWebSocket(url => url.pathname === '/_dioxus', () => {});
  await context.routeWebSocket(url => url.pathname === '/ws', s => { sockets.add(s); s.onClose(() => sockets.delete(s)); s.onMessage(() => {}); });
  const pad = trajectory.points[0];
  let tick = 0;
  const pump = setInterval(() => { tick++; const now = Date.now(); for (const s of sockets) {
    s.send(JSON.stringify({ty: 'NetworkTime', data: {timestamp_ms: now}}));
    s.send(JSON.stringify({ty: 'TelemetryBatch', data: [{timestamp_ms: now, data_type: 'GPS_DATA', sender_id: 'FC', values: [pad.latitude + tick * 1e-6, pad.longitude, pad.altitude_m]}]}));
  } }, 500);
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(60000);
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    const toggle = page.locator('.gs26-mobile-sidebar-toggle'), rail = page.locator('#gs26-sidebar-navigation');
    const title = () => page.evaluate(() => document.querySelector('.gs26-desktop-tab-title')?.textContent.trim() || '');
    // A finger tap at the centre of what `locator` shows, reporting what is under it.
    const tap = async (locator) => {
      const b = await locator.boundingBox();
      const x = b.x + b.width / 2, y = b.y + b.height / 2;
      const hit = await page.evaluate(([x, y]) => { const e = document.elementFromPoint(x, y); return e && (e.closest('a,button')?.getAttribute('aria-label') || e.closest('a,button')?.textContent.trim() || e.tagName); }, [x, y]);
      await page.touchscreen.tap(x, y);
      return hit;
    };
    const openDrawer = async () => {
      await tap(toggle);
      await page.locator('#gs26-sidebar-navigation[data-collapsed="false"]').waitFor({timeout: 5000});
    };
    const responds = async (label) => {
      const times = [];
      for (let i = 0; i < 10; i++) { const t = Date.now(); await page.evaluate(() => 1); times.push(Date.now() - t); await page.waitForTimeout(30); }
      assert(Math.max(...times) < 250, `${name} ${label}: the page answers within 250 ms ${JSON.stringify(times)}`);
    };
    // The open drawer is the top layer over its whole panel, and the page under it is unreachable.
    const covers = async (label) => {
      const report = await page.evaluate(() => {
        const panel = document.getElementById('gs26-sidebar-navigation'), b = panel.getBoundingClientRect(), over = [];
        // A grid inside the panel, clear of its rounded corners.
        for (let x = b.left + 12; x <= b.right - 12; x += (b.width - 24) / 12)
          for (let y = b.top + 12; y <= Math.min(b.bottom, innerHeight) - 12; y += 24) {
            const e = document.elementFromPoint(x, y);
            if (!e || !panel.contains(e)) over.push(`${Math.round(x)},${Math.round(y)} ${e ? e.tagName + '.' + (e.className?.baseVal ?? e.className) + ' "' + (e.textContent || '').trim().slice(0, 30) + '"' : 'none'}`);
          }
        // Page text whose centre is under the panel must hit-test to the panel.
        const reached = [], walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        for (let n = walker.nextNode(); n; n = walker.nextNode()) {
          const el = n.parentElement;
          if (!n.textContent.trim() || !el || panel.contains(el) || el.closest('style,script')) continue;
          const range = document.createRange(); range.selectNodeContents(n);
          for (const r of range.getClientRects()) {
            const x = r.left + r.width / 2, y = r.top + r.height / 2;
            if (r.width < 1 || x < b.left || x > b.right || y < b.top || y > Math.min(b.bottom, innerHeight)) continue;
            const e = document.elementFromPoint(x, y);
            if (e && !panel.contains(e)) reached.push(`"${n.textContent.trim().slice(0, 30)}" via ${e.tagName}`);
          }
        }
        return {rect: [b.top, b.bottom, b.width], over: over.slice(0, 12), reached: [...new Set(reached)].slice(0, 12)};
      });
      assert.deepEqual(report.over, [], `${name} ${label}: nothing is drawn over the open drawer ${JSON.stringify(report)}`);
      assert.deepEqual(report.reached, [], `${name} ${label}: no page text shows over the drawer ${JSON.stringify(report)}`);
      // The phone text audit with the drawer open (as the iPhone audit runs it) finds no drawer
      // label over the page behind: that page is covered, not on screen.
      const audit = await page.evaluate(auditText, {root: 'body'});
      const labels = await rail.locator('a').evaluateAll(as => as.map(a => a.textContent.trim()));
      const drawerOverlaps = audit.overlaps.filter(o => labels.some(l => o.includes(`"${l}"`)));
      assert.deepEqual(drawerOverlaps, [], `${name} ${label}: the text audit reports no drawer label over the page`);
    };
    // Drawer -> `target`, timed from the tap on the link.
    const leave = async (target, label) => {
      await openDrawer();
      await covers(label);
      const link = rail.locator(`a[aria-label="${target}"]`).first();
      await link.scrollIntoViewIfNeeded();
      const start = Date.now();
      const hit = await tap(link);
      assert.equal(hit, target, `${name} ${label}: the tap lands on the "${target}" link`);
      await page.waitForFunction(target => document.querySelector('.gs26-desktop-tab-title')?.textContent.trim() === target
        && document.querySelector('#gs26-sidebar-navigation')?.dataset.collapsed === 'true'
        && !document.getElementById('ground-map') && !document.getElementById('gs26-map-3d'), target, {timeout: 15000, polling: 20});
      const ms = Date.now() - start;
      assert(ms < 1000, `${name} ${label}: drawer navigation to ${target} completes within 1 s (${ms} ms)`);
      await responds(label + ', after leaving');
      await openDrawer();
      await tap(toggle);
      await page.locator('#gs26-sidebar-navigation[data-collapsed="true"]').waitFor({state: 'attached', timeout: 5000});
      return ms;
    };
    const openMap = async (view) => {
      await openDrawer();
      await tap(rail.locator('a[aria-label="Recovery Map"]').first());
      await page.waitForFunction(() => document.querySelector('.gs26-desktop-tab-title')?.textContent.trim() === 'Recovery Map');
      // The view button names the other view (data-map-view is where it goes).
      await page.locator('button[data-map-view]').waitFor();
      const other = page.locator(`button[data-map-view="${view}"]`);
      if (await other.count()) await tap(other);
      if (view === '2d') await page.locator('#ground-map canvas, #ground-map img').first().waitFor({timeout: 60000});
      else await page.waitForFunction(sel => { const h = document.querySelector(sel); return h && Number(h.dataset.rendered) > 0; }, host3d, {timeout: 120000});
      // Tiles loaded and loading (the pre-cache): the map is busy, as on a phone.
      await page.waitForTimeout(3000);
    };

    await page.goto(origin + '/dashboard');
    await toggle.waitFor();
    const times = {};
    for (const view of ['2d', '3d']) {
      await openMap(view);
      times[view] = await leave('Actions', `Map ${view.toUpperCase()}`);
    }
    // The audit's order: the Map, then Mission Live from the drawer and its Back to the Map.
    await openMap('3d');
    await openDrawer();
    await tap(rail.locator('a[aria-label="Mission Live"]').first());
    const back = page.getByTestId('stream-surface-leave');
    await back.waitFor();
    await tap(back);
    await page.waitForFunction(() => document.querySelector('.gs26-desktop-tab-title')?.textContent.trim() === 'Recovery Map');
    assert.equal(await page.locator('#gs26-sidebar-navigation[data-collapsed="false"]').count(), 0, `${name}: back from Mission Live the drawer is closed`);
    await page.waitForTimeout(2000);
    times.missionBack = await leave('Checklists', 'Map after Mission Live');
    assert.deepEqual(errors, [], `${name}: no page errors`);
    passed.push(`${name} ${JSON.stringify(times)} ms`);
  } finally {
    clearInterval(pump);
    await context.close();
  }
}

try {
  for (const [name, launch] of launchers) {
    let browser;
    try { browser = await launch(); } catch (e) {
      if (name === 'Chromium') throw e;
      console.log(`NOTE: ${name} not available here (${e.message.split('\n')[0]}); set WEBKIT_BINARY to run it`);
      continue;
    }
    try { await run(name, browser); } finally { await browser.close(); }
  }
  console.log('PASS drawer navigation away from the Map at 430x932 (touch): the open drawer covers the page, a tap on a page lands on its link and completes within 1 s, the page responds; 2D, 3D and after Mission Live: ' + passed.join('; '));
} finally {
  await station.close();
}

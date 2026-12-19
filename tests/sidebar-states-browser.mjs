// The sidebar's two states in the real web bundle against the synthetic map
// station (loopback only): the phone pop-out (never saved, closed by the pick
// itself) and the wide-screen column (saved, changed only by its own toggles).
// At 430x932 with touch:
// - choosing a page closes the pop-out when the web view answers a script with
//   an error, never, or after 5 s, also for heavy pages (Map, Replay, Mission
//   Live), the page that is already active, and Settings;
// - the frame that shows the new page no longer shows the pop-out;
// - 100 fast open/pick cycles leave it closed and the history no longer;
// - it starts closed after a relaunch whatever was saved, and stays closed over
//   a reconnect;
// - crossing 900 px (rotation) closes it, also right after a pick.
// At 1280x800 and 1000x800 the column keeps its state through the same steps.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/sidebar-states-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {startMapStation, session} from './lib/map-station.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/release/web/public');
if (!fs.existsSync(path.join(root, 'index.html'))) { console.log('SKIP: no web bundle at ' + root); process.exit(77); }
const station = await startMapStation(root), {origin} = station;
const browser = await chromium.launch({headless: true, args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl'],
  ...(process.env.CHROME_BINARY ? {executablePath: process.env.CHROME_BINARY} : {})});
const PHONE = {width: 430, height: 932}, LANDSCAPE = {width: 932, height: 430};
const failures = [];
// Every step runs even after a failure, so one run lists all that is broken.
const step = async (name, body) => {
  try { await body(); console.log('ok   ' + name); } catch (e) { failures.push(name); console.log(`FAIL ${name}: ${e.message.split('\n')[0]}`); }
};

const closeSettings = async page => {
  await page.getByRole('button', {name: 'Close', exact: true}).click();
  await page.locator('.gs26-dashboard-shell[data-covered="false"]').waitFor();
};

async function replayLanding(page) {
  const pane = page.locator('[data-workspace-pane="primary"][data-workspace-tab="replay"]');
  await pane.locator('[data-replay-workspace] [data-replay-picker]').getByRole('heading', {name: 'Saved recordings', exact: true}).waitFor();
  assert.equal(await pane.locator('[data-r1-scrubber]').count(), 0, 'navigation opens Replay without selecting a recording');
  assert.equal(await page.locator('#gs26-sidebar-navigation a[aria-label="3D replay"]').count(), 0, 'the old page has no second sidebar link');
}

async function open(viewport, saved) {
  const phone = viewport.width <= 900;
  const context = await browser.newContext({viewport, isMobile: phone, hasTouch: phone});
  await context.addInitScript(({session, origin, saved}) => {
    if (window !== window.top) return;
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'ui-token', session, remember_me: true}}]}));
    if (!sessionStorage.getItem('sidebar-test')) { sessionStorage.setItem('sidebar-test', '1'); localStorage.removeItem('navigation-style'); localStorage.setItem('navigation-rail-collapsed', saved); }
    // While __fault is set, a script that asks for the width gets an error, no
    // answer, or one after 5 s (an async script waits for a returned promise).
    const real = window.matchMedia.bind(window);
    window.matchMedia = query => {
      const list = real(query), fault = window.__fault;
      if (!fault || !query.includes('900px')) return list;
      if (fault === 'error') throw new Error('no answer from the web view');
      return {addEventListener() {}, removeEventListener() {}, matches: fault === 'never' ? new Promise(() => {}) : new Promise(done => setTimeout(() => done(list.matches), 5000))};
    };
  }, {session, origin, saved});
  const sockets = new Set();
  let down = false;
  await context.routeWebSocket(url => url.pathname === '/_dioxus', () => {});
  await context.routeWebSocket(url => url.pathname === '/ws', s => { if (down) { s.close(); return; } sockets.add(s); s.onClose(() => sockets.delete(s)); s.onMessage(() => {}); });
  const pump = setInterval(() => { for (const s of sockets) s.send(JSON.stringify({ty: 'NetworkTime', data: {timestamp_ms: Date.now()}})); }, 500);
  const page = await context.newPage();
  page.setDefaultTimeout(30000);
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.goto(origin + '/dashboard');
  const rail = page.locator('#gs26-sidebar-navigation');
  await rail.waitFor({state: 'attached'});
  return {
    page, rail, errors,
    toggle: page.locator('.gs26-mobile-sidebar-toggle'),
    link: name => rail.locator(`a[aria-label="${name}"]`).first(),
    title: name => page.waitForFunction(name => document.querySelector('.gs26-desktop-tab-title')?.textContent.trim() === name, name),
    reconnect: async () => {
      down = true; for (const s of [...sockets]) { sockets.delete(s); s.close(); }
      await page.waitForTimeout(1500); down = false;
      const deadline = Date.now() + 30000;
      while (!sockets.size) { assert(Date.now() < deadline, 'the station socket came back'); await page.waitForTimeout(100); }
      await page.waitForTimeout(500);
    },
    close: async () => { clearInterval(pump); await context.close(); },
  };
}

async function phone() {
  const ui = await open(PHONE, 'true'), {page, rail, toggle, link} = ui;
  const ensureClosed = async () => {
    await page.evaluate(() => { window.__fault = null; });
    if (await page.getByTestId('stream-surface-leave').isVisible()) await page.getByTestId('stream-surface-leave').click();
    await toggle.waitFor();
    if (await rail.isVisible()) { await page.keyboard.press('Escape'); await rail.waitFor({state: 'hidden'}); }
  };
  const show = async () => {
    await toggle.tap();
    await rail.waitFor();
    await page.waitForFunction(() => document.getElementById('gs26-sidebar-navigation').contains(document.activeElement));
  };
  const closesWithin = async (ms, what) => {
    try { await rail.waitFor({state: 'hidden', timeout: ms}); } catch { assert.fail(`${what}: the pop-out is still open after ${ms} ms`); }
    assert.equal(await page.locator('.gs26-navigation-backdrop').count(), 0, what + ': no veil left');
  };
  for (const fault of ['error', 'never', 'after 5 s'])
    for (const name of ['Actions', 'Recovery Map', 'Replay', 'Mission Live', 'the active page', 'Settings'])
      await step(`phone, script answer: ${fault}; ${name}`, async () => {
        await ensureClosed();
        await show();
        const target = name === 'the active page' ? rail.locator('nav a[aria-current="page"]') : link(name);
        await page.evaluate(fault => { window.__fault = fault; }, fault);
        await target.tap();
        if (name === 'Mission Live') {
          await page.getByTestId('stream-surface-leave').waitFor();
          await page.evaluate(() => { window.__fault = null; });
          await page.getByTestId('stream-surface-leave').click();
          await toggle.waitFor();
        }
        await closesWithin(2000, name);
        if (name === 'Replay') await replayLanding(page);
        if (name === 'Settings') { await page.evaluate(() => { window.__fault = null; }); await closeSettings(page); }
      });
  await step('phone: the frame that shows the new page has no pop-out', async () => {
    for (const name of ['Recovery Map', 'Actions', 'Replay', 'Actions']) {
      await ensureClosed();
      await show();
      // Page script and rendering share one thread: a check after every change
      // of the document sees every state that could be drawn.
      await page.evaluate(name => {
        window.__both = 0;
        window.__watch = new MutationObserver(() => {
          const panel = document.getElementById('gs26-sidebar-navigation');
          if (document.querySelector('.gs26-desktop-tab-title')?.textContent.trim() === name && panel && getComputedStyle(panel).display !== 'none') window.__both++;
        });
        window.__watch.observe(document.body, {subtree: true, childList: true, attributes: true, characterData: true});
      }, name);
      await link(name).tap();
      await ui.title(name);
      await page.waitForTimeout(300);
      assert.equal(await page.evaluate(() => { window.__watch.disconnect(); return window.__both; }), 0, `${name} was shown under the open pop-out`);
      if (name === 'Replay') await replayLanding(page);
    }
  });
  await step('phone: 100 fast open/pick cycles', async () => {
    await ensureClosed();
    const names = ['Actions', 'Recovery Map', 'Checklists', 'Checklists'];
    const before = await page.evaluate(() => history.length);
    const stuck = await page.evaluate(async names => {
      const frame = () => new Promise(done => requestAnimationFrame(() => done()));
      const until = async test => { for (let i = 0; i < 120; i++) { if (test()) return true; await frame(); } return false; };
      const panel = () => document.getElementById('gs26-sidebar-navigation'), shown = () => getComputedStyle(panel()).display !== 'none';
      let stuck = 0;
      for (let i = 0; i < 100; i++) {
        document.querySelector('.gs26-mobile-sidebar-toggle').click();
        if (!await until(shown)) { stuck++; continue; }
        panel().querySelector(`a[aria-label="${names[i % names.length]}"]`).click();
        if (!await until(() => !shown())) { stuck++; document.querySelector('.gs26-navigation-backdrop')?.click(); await until(() => !shown()); }
      }
      return stuck;
    }, names);
    assert.equal(stuck, 0, 'cycles that did not open or close');
    await page.waitForTimeout(1500);
    assert.equal(await rail.isVisible(), false, 'closed at the end');
    assert.equal(await page.evaluate(() => history.state?.gs26NavPopout === true), false, 'no history entry left');
    assert(await page.evaluate(() => history.length) <= before + 1, 'the history did not grow');
  });
  await step('phone: closed after a pick and a relaunch', async () => {
    await ensureClosed();
    await show();
    await link('Actions').tap();
    await closesWithin(2000, 'pick');
    await page.reload();
    await toggle.waitFor();
    await page.waitForTimeout(500);
    assert.equal(await rail.isVisible(), false, 'open over the page after the relaunch');
  });
  await step('phone: an older version\'s saved "false" does not open it', async () => {
    await page.evaluate(() => localStorage.setItem('navigation-rail-collapsed', 'false'));
    await page.reload();
    await toggle.waitFor();
    await page.waitForTimeout(500);
    assert.equal(await rail.isVisible(), false, 'open over the page');
    await show();
    await link('Actions').tap();
    await closesWithin(2000, 'pick');
    assert.equal(await page.evaluate(() => localStorage.getItem('navigation-rail-collapsed')), 'false', 'the pop-out leaves the column\'s saved state alone');
  });
  await step('phone: closed over a reconnect', async () => {
    await ensureClosed();
    await show();
    await link('Checklists').tap();
    await closesWithin(2000, 'pick');
    await ui.reconnect();
    assert.equal(await rail.isVisible(), false, 'open after the reconnect');
  });
  await step('phone: rotation closes it, and so does a pick during one', async () => {
    await page.evaluate(() => localStorage.setItem('navigation-rail-collapsed', 'true'));
    await page.reload();
    await toggle.waitFor();
    await ensureClosed();
    const width = () => rail.evaluate(e => Math.round(e.getBoundingClientRect().width));
    await show();
    await page.setViewportSize(LANDSCAPE);
    await page.waitForTimeout(500);
    assert.equal(await width(), 64, 'the column is as saved (compact)');
    await page.setViewportSize(PHONE);
    await page.waitForTimeout(500);
    assert.equal(await rail.isVisible(), false, 'closed after rotating there and back');
    assert.equal(await page.evaluate(() => history.state?.gs26NavPopout === true), false, 'no history entry left');
    await show();
    await Promise.all([link('Recovery Map').evaluate(a => a.click()), page.setViewportSize(LANDSCAPE)]);
    await ui.title('Recovery Map');
    assert.equal(await width(), 64, 'the column is as saved after a pick during the rotation');
    await page.setViewportSize(PHONE);
    await page.waitForTimeout(500);
    assert.equal(await rail.isVisible(), false, 'closed after a pick during the rotation');
  });
  await step('phone: no page errors', async () => assert.deepEqual(ui.errors.filter(e => !e.includes('no answer from the web view')), []));
  await ui.close();
}

// The column at `width`: `expanded` through picks, script faults, a relaunch and a reconnect.
async function column(width, expanded) {
  const label = `${width} px, ${expanded ? 'expanded' : 'compact'} column`;
  const ui = await open({width, height: 800}, expanded ? 'false' : 'true'), {page, rail, link} = ui;
  const unchanged = async what => {
    assert.equal(await rail.evaluate(e => Math.round(e.getBoundingClientRect().width)), expanded ? 200 : 64, what);
    assert.equal(await page.evaluate(() => localStorage.getItem('navigation-rail-collapsed')), expanded ? 'false' : 'true', what + ' (saved)');
    assert.equal(await page.locator('.gs26-navigation-backdrop').isVisible(), false, what + ': no veil');
  };
  await step(label + ' unchanged', async () => {
    await rail.waitFor();
    await unchanged('start');
    for (const fault of [null, 'error', 'never', 'after 5 s']) {
      await page.evaluate(fault => { window.__fault = fault; }, fault);
      for (const name of ['Actions', 'Recovery Map', 'Replay', 'Replay']) {
        await link(name).click(); await ui.title(name); await unchanged(`${name}, script answer: ${fault}`);
        if (name === 'Replay') await replayLanding(page);
      }
    }
    await page.evaluate(() => { window.__fault = null; });
    await page.keyboard.press('Escape');
    await unchanged('Escape');
    await link('Settings').click();
    await page.locator('.gs26-dashboard-shell[data-covered="true"]').waitFor();
    await closeSettings(page);
    await unchanged('Settings');
    await ui.reconnect();
    await unchanged('reconnect');
    await page.reload();
    await rail.waitFor();
    await unchanged('relaunch');
    await page.setViewportSize(PHONE);
    await page.waitForTimeout(400);
    assert.equal(await rail.isVisible(), false, 'narrow: the pop-out is closed');
    await page.setViewportSize({width, height: 800});
    await page.waitForTimeout(400);
    await unchanged('narrow and back');
  });
  await step(label + ': its own toggles change and save it', async () => {
    const toggles = [page.locator('.gs26-rail-toggle')];
    // Up to 1199 px the header has a button for the column too.
    const header = page.getByRole('button', {name: /^(Show|Hide) navigation sidebar$/});
    if (width < 1200) toggles.push(header); else assert.equal(await header.count(), 0, 'no header button');
    for (const toggle of toggles) {
      await toggle.click();
      await page.waitForFunction(w => Math.round(document.getElementById('gs26-sidebar-navigation').getBoundingClientRect().width) === w, expanded ? 64 : 200);
      assert.equal(await page.evaluate(() => localStorage.getItem('navigation-rail-collapsed')), expanded ? 'true' : 'false');
      await toggle.click();
      await unchanged('toggled back');
    }
  });
  await step(label + ': no page errors', async () => assert.deepEqual(ui.errors.filter(e => !e.includes('no answer from the web view')), []));
  await ui.close();
}

try {
  await phone();
  for (const width of [1280, 1000]) for (const expanded of [true, false]) await column(width, expanded);
  assert.deepEqual(failures, [], `${failures.length} steps failed`);
  console.log('PASS sidebar: the phone pop-out closes with the pick and never reopens by itself; the wide-screen column only changes by its own toggles');
} finally {
  await browser.close();
  await station.close();
}

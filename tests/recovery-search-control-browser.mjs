// The recovery search's place on the Map page, in the real web build against the synthetic
// station (scripts/perf/station.mjs), on a phone (430 x 932, touch) and a desktop (1440 x 900):
//
// - No card above the map: nothing of the recovery search shows on the Map page until it is
//   asked for, and the map stage starts right under the tab's top edge.
// - Its controls are behind a labelled 44 px search button in the map's control column (beside
//   Layers): a modal sheet (bottom sheet on the phone, popover on the desktop) with focus moved
//   in, Escape and the close button closing it and focus going back to the button.
// - "Start search" in the sheet posts /api/recovery_search/start (the same handler as the old
//   card); while it runs the button shows its state and a small chip ("Search on · …") sits over
//   the map; the chip opens the sheet, and "Stop search" posts /api/recovery_search/stop, after
//   which the chip goes away.
// The station's replies are the backend contract fixtures (recovery-search/started.json,
// stopped.json). Needs the release web bundle (GS_UI_BUNDLE, as scripts/run-browser-suite.sh
// provides).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const ui = path.resolve(new URL('..', import.meta.url).pathname);
const bundle = path.resolve(process.env.GS_UI_BUNDLE || path.join(ui, 'target/dx/groundstation_frontend/release/web/public'));
if (!fs.existsSync(path.join(bundle, 'index.html'))) {console.log(`SKIP: no web bundle at ${bundle}`);process.exit(77);}
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {startStation} = await import(pathToFileURL(path.join(ui, 'scripts/perf/station.mjs')).href);
const json = p => JSON.parse(fs.readFileSync(path.join(ui, 'tests/fixtures', p), 'utf8'));

const station = await startStation({bundle});
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
// An operator (may start and stop a search).
const session = {...station.session, permissions: {...station.session.permissions, send_commands: true}};
const OFF = {format: 'gs26.recovery_search', active: false, overlay: null};

async function run(phone) {
  const who = phone ? 'phone' : 'desktop';
  const context = await browser.newContext(phone
    ? {viewport: {width: 430, height: 932}, deviceScaleFactor: 2, isMobile: true, hasTouch: true}
    : {viewport: {width: 1440, height: 900}});
  await context.addInitScript(({session, origin, phone}) => {
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');
    if (phone) localStorage.setItem('navigation-style', 'tabs');
  }, {session, origin: station.origin, phone});
  let current = OFF;
  const posts = [];
  await context.route(station.origin + '/api/auth/session', route => route.fulfill({contentType: 'application/json', body: JSON.stringify(session)}));
  await context.route(url => url.pathname.startsWith('/api/recovery_search'), route => {
    const {pathname} = new URL(route.request().url());
    if (route.request().method() === 'POST' && pathname === '/api/recovery_search/start') {posts.push('start');current = json('backend-contract/recovery-search/started.json');}
    else if (route.request().method() === 'POST' && pathname === '/api/recovery_search/stop') {posts.push('stop');current = json('backend-contract/recovery-search/stopped.json');}
    else if (pathname === '/api/recovery_search/searched_area') return route.fulfill({contentType: 'application/json', body: JSON.stringify(json('backend-contract/recovery-search/searched-area.json'))});
    else if (pathname !== '/api/recovery_search') return route.fulfill({status: 404, contentType: 'application/json', body: '{"error":"not in this test"}'});
    return route.fulfill({contentType: 'application/json', body: JSON.stringify(current)});
  });
  const page = await context.newPage(), errors = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.goto(station.origin + '/dashboard');
  await page.locator('.gs26-dashboard-card:visible, nav:visible').first().waitFor({timeout: 60000});
  if (phone) {
    await page.getByRole('button', {name: /Choose tab/}).click();
    await page.locator('#dashboard-tab-picker').getByRole('button', {name: 'Recovery Map', exact: true}).click();
  } else {
    const nav = page.locator('nav[aria-label="Mission navigation"]');
    const link = nav.locator('a[aria-label="Recovery Map"], a[title="Recovery Map"]').or(nav.locator('a').filter({hasText: /^\s*Recovery Map\s*$/})).first();
    await link.waitFor({state: 'attached', timeout: 30000});
    if (!(await link.isVisible())) await nav.getByRole('button', {name: /^More/}).first().click();
    await link.click();
  }
  const button = page.locator('[data-map-search-button]');
  await button.waitFor({timeout: 30000});

  // No card above the map: nothing of the search shows, and the stage follows the notices only.
  assert.equal(await page.locator('[data-recovery-search]:visible').count(), 0, `${who}: no recovery search card on the Map page`);
  assert.equal(await page.getByText('Recovery search', {exact: true}).locator('visible=true').count(), 0, `${who}: no "Recovery search" heading on the map`);
  const card = await page.locator('.gs26-map-card').boundingBox(), stage = await page.locator('.gs26-map-stage').boundingBox();
  assert(stage.y - card.y <= 12, `${who}: the map starts at the top of its card (${stage.y - card.y} px)`);
  assert(stage.width >= card.width - 4, `${who}: the map fills the card's width`);
  assert.equal(await page.locator('[data-map-search-chip]').count(), 0, `${who}: no chip while no search runs`);

  // The button: labelled, 44 px, in the control column under Layers.
  assert.equal(await button.getAttribute('aria-label'), 'Recovery search');
  assert.equal(await button.getAttribute('aria-expanded'), 'false');
  const b = await button.boundingBox(), layers = await page.locator('[data-map-layers-button]').boundingBox();
  assert(b.width >= 44 && b.height >= 44, `${who}: a 44 px target (${JSON.stringify(b)})`);
  assert(Math.abs(b.x - layers.x) < 1 && b.y > layers.y, `${who}: in the control column under Layers`);

  // Opens a modal sheet; Escape closes it and focus returns to the button.
  await button.click();
  const sheet = page.locator('[data-map-search-sheet="open"]');
  await sheet.waitFor();
  assert.equal(await button.getAttribute('aria-expanded'), 'true');
  assert.equal(await sheet.getAttribute('role'), 'dialog');
  assert.equal(await page.locator('#gs26-map-search-title').textContent(), 'Recovery search');
  await page.waitForFunction(() => document.getElementById('gs26-map-search-sheet').contains(document.activeElement), null, {timeout: 3000});
  const box = await sheet.boundingBox(), vp = page.viewportSize();
  if (phone) assert(Math.abs(box.y + box.height - vp.height) <= 1 && box.x <= 0.5, `${who}: a bottom sheet (${JSON.stringify(box)})`);
  else assert(box.x >= stage.x && box.x + box.width <= stage.x + stage.width, `${who}: a popover over the map (${JSON.stringify(box)})`);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), true, `${who}: no sideways scroll`);
  await page.keyboard.press('Escape');
  await page.locator('[data-map-search-sheet="closed"]').waitFor({state: 'attached'});
  await page.waitForFunction(() => document.activeElement?.hasAttribute('data-map-search-button'), null, {timeout: 3000});

  // Start from the sheet: the same request as the old card's "Start search".
  await button.click();
  await page.locator('[data-search-start]').click();
  await page.locator('[data-map-search-sheet="open"] [data-recovery-search="active"]').waitFor({timeout: 20000});
  assert.deepEqual(posts, ['start'], `${who}: Start search posts /api/recovery_search/start`);
  await page.locator('[data-map-search-sheet="open"]').getByText('Search started.', {exact: false}).waitFor();
  await page.locator('[data-map-search-close]').click();
  await page.locator('[data-map-search-sheet="closed"]').waitFor({state: 'attached'});
  assert.equal(await button.getAttribute('data-search-state'), 'on');
  assert.equal(await button.getAttribute('aria-label'), 'Recovery search (on)');

  // The running search: a small chip over the map (not a card); it opens the sheet.
  const chip = page.locator('[data-map-search-chip="on"]');
  await chip.waitFor();
  const pill = await chip.locator('.gs26-map-chip').boundingBox(), c = await chip.boundingBox();
  assert(pill.height <= 32 && pill.width < stage.width / 2, `${who}: a small pill (${JSON.stringify(pill)})`);
  assert(c.height >= 44, `${who}: with a 44 px tap target`);
  assert(pill.y >= stage.y, `${who}: over the map, not above it`);
  assert.match(await chip.textContent(), /^Search on · \d/);
  await chip.click();
  await page.locator('[data-map-search-sheet="open"]').waitFor();
  await page.locator('[data-search-stop]').click();
  await page.locator('[data-map-search-sheet="open"] [data-search-state="stopped"]').waitFor({timeout: 20000});
  assert.deepEqual(posts, ['start', 'stop'], `${who}: Stop search posts /api/recovery_search/stop`);
  await page.keyboard.press('Escape');
  await chip.waitFor({state: 'detached', timeout: 10000});
  assert.equal(await button.getAttribute('data-search-state'), 'stopped');
  if (process.env.GS_UI_ARTIFACTS) await page.screenshot({path: path.join(process.env.GS_UI_ARTIFACTS, `recovery-search-control-${who}.png`)});
  assert.deepEqual(errors, [], `${who}: no page errors`);
  console.log(`PASS ${who}: no card above the map; a labelled 44 px map button opens the recovery search sheet; start and stop go to the station; a small chip while it runs`);
  await context.close();
}

try {
  await run(true);
  await run(false);
} finally {
  await browser.close();
  await station.close();
}

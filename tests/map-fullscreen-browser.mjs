// The map's full-screen button goes in and comes back out, in 2D and in 3D, on a phone (390 x 844,
// touch) and a desktop. Dioxus keeps an inline style property that a new style string leaves out
// (so a script's custom property survives a re-render); the card used to switch between a
// `position:fixed; inset:0; z-index:9999` style and the normal one, so leaving full screen kept it
// fixed over the page. The card's look is now in classes; this checks the layout really returns.
// Demo mode at /preview of the web bundle; no station.
//
// The demo's page above the map changes while it starts: about a second after the map shows, the
// header's "Warnings: ?" becomes "Warnings: 2" with a row of warnings, 30 px taller on a phone,
// which moves and shortens the map card. Measured before that, "the card is back where it was"
// failed with nothing wrong in full screen. So the round trip starts once the page has settled
// (the card's place unchanged for a second), and the card is compared with where it was only while
// the page pane around it is unchanged; it must always fill its pane.
import assert from 'node:assert/strict';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const base = (process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096').replace(/\/$/, '');
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader']});
const errors = [];
const card = page => page.evaluate(() => {
  const c = document.querySelector('.gs26-map-card'), cs = getComputedStyle(c), r = c.getBoundingClientRect();
  const b = document.querySelector('[data-map-fullscreen]'), br = b.getBoundingClientRect();
  const hit = document.elementFromPoint(br.left + br.width / 2, br.top + br.height / 2);
  const pr = c.parentElement.getBoundingClientRect();
  return {parent: [pr.x, pr.y, pr.width, pr.height].map(Math.round), id: c.id, position: cs.position, zIndex: cs.zIndex, rect: [r.x, r.y, r.width, r.height].map(Math.round), pressed: b.dataset.mapFullscreen, buttonHit: !!hit && b.contains(hit)};
});
/** Waits until the card's place and size have not changed for a second (the demo's header settled). */
async function settled(page) {
  let last = '', same = 0;
  for (let i = 0; i < 300 && same < 10; i++) {
    const now = JSON.stringify(await card(page).then(c => [c.rect, c.parent]));
    same = now === last ? same + 1 : 0;last = now;
    await page.waitForTimeout(100);
  }
  assert(same >= 10, 'the page settles');
}
async function roundTrip(page, label, tap) {
  const press = () => tap ? page.locator('[data-map-fullscreen]').tap() : page.locator('[data-map-fullscreen]').click();
  await settled(page);
  const before = await card(page);
  assert.equal(before.position, 'static', `${label}: the card starts in the page`);
  await press();
  await page.waitForFunction(() => document.querySelector('[data-map-fullscreen]')?.dataset.mapFullscreen === 'true');
  const full = await card(page), vp = page.viewportSize();
  assert.equal(full.position, 'fixed', `${label}: full screen is fixed`);
  assert.deepEqual(full.rect, [0, 0, vp.width, vp.height], `${label}: full screen covers the viewport`);
  assert(full.buttonHit, `${label}: the exit button is on top and can be pressed`);
  await press();
  await page.waitForFunction(() => document.querySelector('[data-map-fullscreen]')?.dataset.mapFullscreen === 'false');
  await page.waitForTimeout(200);
  const after = await card(page);
  assert.equal(after.position, 'static', `${label}: leaving full screen puts the card back in the page (was ${after.position})`);
  assert.equal(after.zIndex, 'auto', `${label}: no full-screen z-index left`);
  // Where it was, unless the page around it changed meanwhile (then its pane is the reference).
  if (after.parent.join() === before.parent.join()) assert.deepEqual(after.rect, before.rect, `${label}: the card is back where it was`);
  else console.log(`${label}: the page around the map changed during the round trip (pane ${before.parent} -> ${after.parent})`);
  assert.deepEqual(after.rect, after.parent, `${label}: the card fills its page pane again`);
  assert.equal(after.id, 'map-card');
  // Twice in a row works too.
  await press();await page.waitForFunction(() => document.querySelector('[data-map-fullscreen]')?.dataset.mapFullscreen === 'true');
  await press();await page.waitForFunction(() => document.querySelector('[data-map-fullscreen]')?.dataset.mapFullscreen === 'false');
  const again = await card(page);
  assert(again.position === 'static' && again.rect.join() === again.parent.join(), `${label}: a second round trip also restores the layout`);
}
try {
  for (const phone of [true, false]) {
    const context = await browser.newContext(phone ? {viewport: {width: 390, height: 844}, deviceScaleFactor: 3, isMobile: true, hasTouch: true} : {viewport: {width: 1280, height: 860}});
    if (phone) await context.addInitScript(() => localStorage.setItem('navigation-style', 'tabs'));
    const page = await context.newPage();page.on('pageerror', e => errors.push(e.message));
    await page.goto(base + '/preview');
    await page.getByText('Demo mode — no station connected', {exact: true}).waitFor({timeout: 60000});
    if (phone) {await page.getByRole('button', {name: /Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button', {name: 'Map', exact: true}).click();}
    else await page.locator('nav[aria-label="Mission navigation"] a[aria-label="Map"]').click();
    await page.locator('[data-map-fullscreen]').waitFor({timeout: 30000});
    const who = phone ? 'phone' : 'desktop';
    await roundTrip(page, `${who} 2D`, phone);
    await page.locator('[data-map-view="3d"]').click();
    await page.waitForFunction(() => document.getElementById('gs26-map-3d')?.dataset.mapView?.startsWith('3d'), null, {timeout: 20000});
    await roundTrip(page, `${who} 3D`, phone);
    if (process.env.GS_MAP_SCREENSHOT_DIR) await page.screenshot({path: `${process.env.GS_MAP_SCREENSHOT_DIR}/map-fullscreen-${who}-after-exit.png`});
    await context.close();
  }
  assert.deepEqual(errors, []);
  console.log('PASS map full screen enters and exits in 2D and 3D on a phone and a desktop; the layout returns each time');
} finally {await browser.close();}

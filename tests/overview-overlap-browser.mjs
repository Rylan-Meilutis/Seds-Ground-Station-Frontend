// System overview (tab live-diagrams) at /preview of the web bundle, drawn by
// the browser: in every view (flight demo with moving values, test fire,
// ground test without and with the IGT rocket, network) at desktop, mid and
// phone widths and at broadcast size, no text meets another text, a shape or
// a line, text inside a node stays inside it (tests/lib/diagram-overlap.mjs,
// half a screen pixel of tolerance), and a changing text never outgrows the
// room reserved for it. The header is the title, mode chip and Live badge,
// the view's explanation behind the (i) button. No station.
//
//   GS_PREVIEW_URL=http://127.0.0.1:19096 node tests/overview-overlap-browser.mjs
//   (GS_UI_ARTIFACTS=dir saves a screenshot of each view and width)
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {fileURLToPath} from 'node:url';
import {overlaps, readRenderedModel} from './lib/diagram-overlap.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const base = (process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096').replace(/\/$/, '');
const shots = process.env.GS_UI_ARTIFACTS;
const fixture = (name) => fileURLToPath(new URL(`./fixtures/${name}`, import.meta.url));

// A portable replay file recorded in another mode (its layout names no view).
function replayFile(mode, testFire) {
  const file = JSON.parse(fs.readFileSync(fixture('backend-contract/replay-export/flight.json'), 'utf8'));
  file.mode = mode; if (file.replay_context) file.replay_context.recorded_mode = mode;
  file.layout.test_fire_mode = testFire; delete file.layout.live_diagram; delete file.layout.live_diagrams;
  return Buffer.from(JSON.stringify(file));
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const errors = [];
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
const checked = [], failures = [];
// Every view and width is checked; the failures are reported together.
async function check(page, label) {
  try { await checkNow(page, label); } catch (e) { failures.push(e.message); }
}
async function checkNow(page, label) {
  await page.waitForTimeout(250);
  const model = await page.evaluate(readRenderedModel, 'svg.gs26-pid');
  assert(model.texts.length > 10 && model.shapes.length > 5 && model.lines.length > 3, label + ': the diagram is drawn');
  const tolerance = Math.min(0.5 / model.scale, 0.5);
  const found = overlaps(model, {tolerance});
  assert.deepEqual(found, [], `${label} (${model.scale.toFixed(2)} px per unit): ${found.length} overlaps\n${found.join('\n')}`);
  // A value, state or status is fitted to its room at run time (the same
  // half pixel at each end; tiny text on a phone rounds its glyphs up).
  const over = await page.evaluate((slack) => [...document.querySelectorAll('svg.gs26-pid text[data-slot]')]
    .filter((t) => t.textContent.trim() && t.getBBox().width > Number(t.dataset.slot) + slack)
    .map((t) => `"${t.textContent}" ${t.getBBox().width.toFixed(1)} > ${t.dataset.slot}`), 2 * tolerance);
  assert.deepEqual(over, [], label + ': text wider than its room');
  checked.push(label);
}
async function views(page, width, prefix) {
  const ids = await page.locator('[role=toolbar][aria-label=Diagram] button[data-view]').evaluateAll((b) => b.map((x) => x.dataset.view));
  for (const id of ids) {
    await page.locator(`[role=toolbar][aria-label=Diagram] button[data-view="${id}"]`).click();
    await page.locator(`#gs26-pid-panel[data-diagram-panel="${id}"]`).waitFor();
    await check(page, `${prefix}${id} at ${width} px`);
    if (shots) await page.screenshot({path: `${shots}/overview-${prefix}${id}-${width}.png`, fullPage: true});
  }
  return ids;
}

try {
  for (const [width, height, opts] of [[1440, 900, {}], [1024, 768, {}], [390, 844, {deviceScaleFactor: 2, isMobile: true, hasTouch: true}]]) {
    const context = await browser.newContext({viewport: {width, height}, ...opts});
    const page = await context.newPage();
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(base + '/preview');
    await page.getByText('Demo mode — no station connected', {exact: true}).waitFor();
    await openTab(page);
    await panel(page).locator('[data-reading="tank_pt"]').waitFor({state: 'attached'});

    // The header: title, mode chip, Live; the explanation behind (i).
    const title = await panel(page).locator('.gs26-pid-title strong').innerText();
    assert.equal(title, 'Flight: fill system and vehicle on the pad');
    assert.equal(await panel(page).locator('.gs26-pid-desc').count(), 0, 'no description paragraph');
    const header = await panel(page).locator('.gs26-pid-title').innerText();
    assert.match(header, /station mode view/); assert.match(header, /Live/);
    assert.doesNotMatch(header, /fill plumbing/, 'the explanation is not in the header');
    const info = panel(page).getByRole('button', {name: `About ${title}`});
    await info.click();
    const dialog = page.getByRole('dialog', {name: title});
    await dialog.waitFor();
    assert.match(await dialog.innerText(), /fill plumbing from the bottles/);
    await dialog.getByRole('button', {name: 'Close'}).click();
    await dialog.waitFor({state: 'detached'});
    const titleBox = await panel(page).locator('.gs26-pid-title').boundingBox();
    assert(titleBox.height < (width < 640 ? 120 : 60), `the header stays short (${titleBox.height} px)`);

    // The demo's values move: check the flight view at three moments.
    await page.getByLabel('Speed').selectOption('50').catch(() => {});
    for (let i = 0; i < 3; i++) { await check(page, `flight demo, moment ${i + 1}, at ${width} px`); await page.waitForTimeout(1500); }
    const ids = await views(page, width, '');
    for (const id of ['flight', 'test_fire', 'ground_test', 'network']) assert(ids.includes(id), id + ' listed');
    if (width === 1440) {
      await page.locator('[role=toolbar][aria-label=Diagram] button[data-view="flight"]').click();
      await page.getByRole('button', {name: 'Broadcast size'}).click();
      await page.locator('#gs26-pid-panel[data-program=true]').waitFor();
      await check(page, 'flight at broadcast size');
      if (shots) await page.screenshot({path: `${shots}/overview-broadcast-flight.png`});
      await page.getByRole('button', {name: 'Broadcast size'}).click();
      await page.locator('#gs26-pid-panel[data-program=false]').waitFor();
    }
    // An integrated ground test: the stand and the rocket with its FC.
    await page.getByLabel('Open replay file').setInputFiles({name: 'ground-test.json', mimeType: 'application/json', buffer: replayFile('integrated_ground_test', false)});
    await page.getByText('Replay: ground-test.json', {exact: true}).waitFor();
    await openTab(page);
    await page.locator('#gs26-pid-panel[data-diagram-panel="ground_test"]').waitFor();
    await panel(page).locator('[data-node="fc"]').waitFor({state: 'attached'});
    await check(page, `ground test (IGT) at ${width} px`);
    if (shots) await page.screenshot({path: `${shots}/overview-igt-${width}.png`, fullPage: true});
    await context.close();
  }
  assert.deepEqual(failures, [], failures.join('\n\n'));
  assert.deepEqual(errors, []);
  console.log(`PASS: system overview: no text overlaps a line, a shape or other text, and changing text keeps to its room (${checked.length} checks: ${checked.join('; ')}); the header keeps title, mode chip and Live with the explanation behind (i)`);
} catch (e) {
  for (const c of browser.contexts()) for (const p of c.pages()) if (shots) await p.screenshot({path: `${shots}/overview-overlap-failure.png`}).catch(() => {});
  throw e;
} finally { await browser.close(); }

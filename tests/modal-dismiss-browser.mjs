// A modal's panel and its backdrop leave together, in the real web build against the synthetic
// station (scripts/perf/station.mjs), on a desktop (1280 x 900) and a phone (430 x 932, touch).
// The same webview code runs on desktop, iOS and Android.
//
// Every animation frame while a modal is dismissed is sampled (requestAnimationFrame): the panel
// is never drawn without its backdrop, the backdrop never without its panel, and both go in the
// same frame (no exit transition is used). Kinds and ways to dismiss:
//
// - The command confirmation (a danger dialog: Confirm reset): Cancel, Escape, Confirm (the
//   command goes out over the WebSocket), and a tap on the backdrop, which leaves it open (both
//   stay). After Cancel or Confirm the former dialog keeps an invisible hit area for the
//   activation interval (burst protection, tests/reset-confirmation-owned-shield.mjs); it is not
//   drawn.
// - The map's Layers sheet: the close button, Escape and a tap outside.
// - The recovery search sheet: the close button, Escape and a tap outside.
// - The shared confirm dialog (igt_view::ConfirmDialog, here "Clear my searched area"): Cancel,
//   Escape, and Confirm, which starts a DELETE the station answers 400 ms later.
// The station's replies are the backend contract fixtures. Needs the release web bundle
// (GS_UI_BUNDLE, as scripts/run-browser-suite.sh provides).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const ui = path.resolve(new URL('..', import.meta.url).pathname);
const bundle = path.resolve(process.env.GS_UI_BUNDLE || path.join(ui, 'target/dx/groundstation_frontend/release/web/public'));
if (!fs.existsSync(path.join(bundle, 'index.html'))) {console.log(`SKIP: no web bundle at ${bundle}`);process.exit(77);}
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {startStation} = await import(pathToFileURL(path.join(ui, 'scripts/perf/station.mjs')).href);
const json = p => JSON.parse(fs.readFileSync(path.join(ui, p), 'utf8'));
const sleep = ms => new Promise(r => setTimeout(r, ms));

const layout = json('docs/api-examples/layout.full.json');
const RESETS = ['ResetFlightState', 'ResetTClock'];
layout.actions_tab.actions.push(...RESETS.map(cmd => ({label: cmd, cmd, border: '#53657c', bg: '#142033', fg: '#ffffff'})));
const policy = json('docs/api-examples/action-policy.json');
policy.controls.push(...RESETS.map(cmd => ({cmd, enabled: true, blink: 'none'})));
const station = await startStation({bundle, layout});
const session = {...station.session, permissions: {...station.session.permissions, send_commands: true}};
const searchStatus = {...json('tests/fixtures/backend-contract/recovery-search/started.json'), can_clear_own: true};
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});

/** Samples the backdrop and the panel every animation frame until stopped. */
function startTrace(page, backdrop, panel) {
  return page.evaluate(({backdrop, panel}) => {
    const shown = el => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1 || getComputedStyle(el).visibility === 'hidden') return false;
      let opacity = 1;
      for (let e = el; e && e.nodeType === 1; e = e.parentElement) {
        const s = getComputedStyle(e);
        if (s.display === 'none') return false;
        opacity *= parseFloat(s.opacity);
      }
      return opacity > 0.01;
    };
    const alpha = el => {
      const m = el && getComputedStyle(el).backgroundColor.match(/rgba?\(([^)]+)\)/);
      if (!m) return 0;
      const parts = m[1].split(/[\s,/]+/).filter(Boolean);
      return parts.length > 3 ? parseFloat(parts[3]) : 1;
    };
    // A backdrop drawn dark when open counts as gone once it is clear (a transparent one, as the
    // desktop map sheets use, counts while it is there).
    const dark = alpha(document.querySelector(backdrop)) > 0.01;
    const frames = [];
    let on = true;
    const tick = () => {
      if (!on) return;
      const b = document.querySelector(backdrop), p = document.querySelector(panel);
      frames.push({t: performance.now(), b: shown(b) && (!dark || alpha(b) > 0.01), p: shown(p)});
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    window.__gs26ModalTrace = () => {on = false;return frames;};
  }, {backdrop, panel});
}
const stopTrace = page => page.evaluate(() => window.__gs26ModalTrace());
const results = [];

/** Dismisses with `act` while sampling; the panel and backdrop must leave in the same frame. */
async function dismiss(page, who, kind, how, {backdrop, panel}, act, {stays = false} = {}) {
  await page.locator(panel).waitFor({state: 'visible'});
  await startTrace(page, backdrop, panel);
  await sleep(100);
  await act();
  // Long enough to see a panel that outlives its backdrop (the old 450 ms retired dialog).
  await sleep(stays ? 400 : 700);
  const frames = await stopTrace(page);
  const label = `${who} ${kind} (${how})`;
  assert(frames.length > 10, `${label}: frames were sampled (${frames.length})`);
  assert(frames[0].b && frames[0].p, `${label}: open when sampling started`);
  const split = frames.filter(f => f.b !== f.p);
  if (stays) {
    assert(frames.every(f => f.b && f.p), `${label}: stays open, panel and backdrop both drawn`);
  } else {
    const panelGone = frames.findIndex(f => !f.p), backdropGone = frames.findIndex(f => !f.b);
    assert(panelGone > 0 && backdropGone > 0, `${label}: dismissed (panel frame ${panelGone}, backdrop frame ${backdropGone})`);
    assert.equal(split.length, 0, `${label}: panel and backdrop leave in the same frame; ` +
      `panel ${split.filter(f => f.p).length} frames (${split.filter(f => f.p).length ? Math.round(split.filter(f => f.p).at(-1).t - split[0].t) : 0} ms) without its backdrop, ` +
      `backdrop ${split.filter(f => f.b).length} frames without its panel`);
    assert(frames.slice(panelGone).every(f => !f.b && !f.p), `${label}: stays gone`);
  }
  results.push({who, kind, how, frames: frames.length, split: split.length});
}

async function openPage(phone) {
  const context = await browser.newContext(phone
    ? {viewport: {width: 430, height: 932}, deviceScaleFactor: 2, isMobile: true, hasTouch: true}
    : {viewport: {width: 1280, height: 900}});
  await context.addInitScript(({session, origin}) => {
    if (!URL.parse) URL.parse = (input, base) => {try {return new URL(input, base);} catch {return null;}};
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');
    localStorage.setItem('navigation-style', 'tabs');
  }, {session, origin: station.origin});
  await context.route(station.origin + '/api/auth/session', route => route.fulfill({contentType: 'application/json', body: JSON.stringify(session)}));
  await context.route(station.origin + '/api/action_policy', route => route.fulfill({contentType: 'application/json', body: JSON.stringify(policy)}));
  const deletes = [];
  await context.route(url => url.pathname.startsWith('/api/recovery_search'), async route => {
    const {pathname} = new URL(route.request().url());
    if (route.request().method() === 'DELETE') {
      deletes.push(pathname);
      await sleep(400);
      return route.fulfill({contentType: 'application/json', body: JSON.stringify(searchStatus)});
    }
    if (pathname === '/api/recovery_search/searched_area') return route.fulfill({contentType: 'application/json', body: JSON.stringify(json('tests/fixtures/backend-contract/recovery-search/searched-area.json'))});
    if (pathname !== '/api/recovery_search') return route.fulfill({status: 404, contentType: 'application/json', body: '{"error":"not in this test"}'});
    return route.fulfill({contentType: 'application/json', body: JSON.stringify(searchStatus)});
  });
  // The command socket: records what the app sends and keeps the action policy current.
  const commands = [];
  await context.routeWebSocket(url => url.pathname === '/ws', socket => {
    socket.onMessage(message => {try {const cmd = JSON.parse(String(message)).cmd;if (cmd) commands.push(cmd);} catch {}});
    socket.send(JSON.stringify({ty: 'ActionPolicy', data: policy}));
    const timer = setInterval(() => socket.send(JSON.stringify({ty: 'ActionPolicy', data: policy})), 500);
    socket.onClose(() => clearInterval(timer));
  });
  const page = await context.newPage(), errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('dialog', d => {errors.push('platform dialog: ' + d.message());d.dismiss();});
  await page.goto(station.origin + '/dashboard');
  await page.getByRole('button', {name: /Choose tab/}).waitFor({timeout: 60000});
  const tab = async name => {
    await page.getByRole('button', {name: /Choose tab/}).click();
    await page.locator('#dashboard-tab-picker').getByRole('button', {name, exact: true}).click();
  };
  return {context, page, errors, commands, deletes, tab};
}
const tap = async (page, phone, x, y) => phone ? page.touchscreen.tap(x, y) : page.mouse.click(x, y);

async function commandConfirmation(who, phone, {page, commands, tab}) {
  await tab('Actions');
  const sel = {panel: '.gs26-modal:has(#gs26-command-confirm-title)', backdrop: 'div:has(> .gs26-modal #gs26-command-confirm-title)'};
  const button = cmd => page.locator('button').filter({has: page.locator(`span[title="${cmd}"]`)}).last();
  const open = async cmd => {
    await page.locator('[data-confirmation-retired="true"]').waitFor({state: 'detached'});
    await button(cmd).scrollIntoViewIfNeeded();
    await button(cmd).click();
    const dialog = page.locator('[data-confirmation-retired="false"]');
    await dialog.waitFor({state: 'visible'});
    return dialog;
  };
  let dialog = await open('ResetFlightState');
  await dismiss(page, who, 'command confirmation', 'backdrop tap', sel, () => tap(page, phone, 8, 8), {stays: true});
  await dismiss(page, who, 'command confirmation', 'Cancel', sel, () => dialog.getByRole('button', {name: 'Cancel', exact: true}).click());
  dialog = await open('ResetTClock');
  await dismiss(page, who, 'command confirmation', 'Escape', sel, () => page.keyboard.press('Escape'));
  dialog = await open('ResetFlightState');
  const before = commands.length;
  await dismiss(page, who, 'command confirmation', 'Confirm', sel, () => dialog.getByRole('button', {name: 'Confirm reset', exact: true}).click());
  for (let i = 0; i < 100 && commands.length === before; i++) await sleep(20);
  assert.deepEqual(commands.slice(before), ['ResetFlightState'], `${who}: Confirm sends the command once`);
  // The burst shield is still there for its interval, but never drawn.
  dialog = await open('ResetTClock');
  await dialog.getByRole('button', {name: 'Cancel', exact: true}).click();
  const shield = page.locator('[data-confirmation-retired="true"]');
  if (await shield.count()) {
    assert.equal(await shield.evaluate(e => getComputedStyle(e).opacity), '0', `${who}: the retired hit area is not drawn`);
    assert.equal(await shield.getAttribute('aria-hidden'), 'true', `${who}: the retired hit area is hidden from assistive tech`);
  }
}

async function mapSheets(who, phone, {page, deletes, tab}) {
  await tab('Recovery Map');
  await page.locator('[data-map-layers-button]').waitFor({timeout: 30000});
  const stage = await page.locator('.gs26-map-stage').boundingBox();
  // Outside the sheet: over the map's left part (desktop popover) or above the bottom sheet (phone).
  const outside = () => tap(page, phone, phone ? 215 : stage.x + 40, phone ? 120 : stage.y + stage.height - 40);
  const layers = {backdrop: '[data-map-layers-backdrop]', panel: '[data-map-layers-sheet]'};
  const openLayers = () => page.locator('[data-map-layers-button]').click();
  await openLayers();
  await dismiss(page, who, 'layers sheet', 'close button', layers, () => page.locator('[data-map-layers-close]').click());
  await openLayers();
  await dismiss(page, who, 'layers sheet', 'Escape', layers, () => page.keyboard.press('Escape'));
  await openLayers();
  await dismiss(page, who, 'layers sheet', 'tap outside', layers, outside);

  const search = {backdrop: '[data-map-search-backdrop]', panel: '#gs26-map-search-sheet'};
  const openSearch = () => page.locator('[data-map-search-button]').click();
  await openSearch();
  await dismiss(page, who, 'recovery search sheet', 'close button', search, () => page.locator('[data-map-search-close]').click());
  await openSearch();
  await dismiss(page, who, 'recovery search sheet', 'Escape', search, () => page.keyboard.press('Escape'));
  await openSearch();
  await dismiss(page, who, 'recovery search sheet', 'tap outside', search, outside);

  // The shared confirm dialog over the sheet; Confirm starts an async DELETE.
  const confirm = {backdrop: 'div:has(> #gs26-search-clear)', panel: '#gs26-search-clear'};
  const openClear = async () => {
    if (!(await page.locator('#gs26-map-search-sheet:visible').count())) await openSearch();
    await page.locator('[data-search-clear-own]').click();
  };
  await openClear();
  await dismiss(page, who, 'confirm dialog', 'Cancel', confirm, () => page.locator('#gs26-search-clear').getByRole('button', {name: 'Cancel', exact: true}).click());
  await openClear();
  await dismiss(page, who, 'confirm dialog', 'Escape', confirm, () => page.keyboard.press('Escape'));
  await openClear();
  const before = deletes.length;
  await dismiss(page, who, 'confirm dialog', 'Confirm (async DELETE)', confirm, () => page.locator('#gs26-search-clear [data-confirm]').click());
  assert.equal(deletes.length, before + 1, `${who}: Confirm sent one DELETE`);
}

try {
  for (const phone of [false, true]) {
    const who = phone ? 'phone' : 'desktop';
    const ctx = await openPage(phone);
    await commandConfirmation(who, phone, ctx);
    await mapSheets(who, phone, ctx);
    assert.deepEqual(ctx.errors, [], `${who}: no page errors`);
    await ctx.context.close();
  }
  if (process.env.GS_UI_ARTIFACTS) fs.writeFileSync(path.join(process.env.GS_UI_ARTIFACTS, 'modal-dismiss.json'), JSON.stringify(results, null, 2));
  console.log(`modal dismissal: ${results.length} cases, panel and backdrop leave together`);
} finally {
  await browser.close();
  await station.close();
}

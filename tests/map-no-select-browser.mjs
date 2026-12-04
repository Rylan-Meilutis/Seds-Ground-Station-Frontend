// The map is not text: a drag or a long press on the 2D or the 3D map (its canvas, markers and
// labels) selects nothing, while text outside the map stays selectable. In a real browser with the
// real 2D runtime (MapLibre + static/ground_map/) and map-3d.js; Chromium by default, WebKit with
// MAP_TEST_BROWSER=webkit (Playwright's WebKit build), as the iOS WebView is WebKit.
import fs from 'node:fs';
import assert from 'node:assert/strict';
const pw = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui = process.env.FRONTEND_ROOT || new URL('..', import.meta.url).pathname;
const three = ui + '/station_ui/rendering/three';
const runtime = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(d + '/' + f, 'utf8')).join(''))(ui + '/static/ground_map');
const ORIGIN = 'http://map-select.localhost', PAD = [43.0008, -78.789];
const webkit = process.env.MAP_TEST_BROWSER === 'webkit';
const browser = webkit ? await pw.webkit.launch() : await pw.chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};
try {
  const page = await browser.newPage({viewport: {width: 430, height: 900}, hasTouch: true});
  page.on('pageerror', e => console.log('pageerror:', e.message));
  const tile = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
  await page.route(ORIGIN + '/**', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/tiles/')) {await route.fulfill({contentType: 'image/png', body: tile});return;}
    if (url.pathname.startsWith('/three/')) {const f = three + url.pathname.slice(6);await route.fulfill(fs.existsSync(f) ? {contentType: 'text/javascript', body: fs.readFileSync(f)} : {status: 404});return;}
    await route.fulfill({contentType: 'text/html', body: `<!doctype html><meta charset="utf-8"><body style="margin:0;font:16px system-ui">
      <p id="outside" style="margin:0;padding:12px;height:60px">Recovery notes: the text outside the map stays selectable.</p>
      <div class="gs26-map-stage" style="position:relative;width:430px;height:360px"><div id="ground-map" style="position:absolute;inset:0"></div></div>
      <div class="gs26-map-stage" style="position:relative;width:430px;height:360px"><div id="gs26-map-3d" style="position:absolute;inset:0"></div></div></body>`});
  });
  await page.goto(ORIGIN + '/');
  await page.addScriptTag({path: ui + '/static/vendor/maplibre-gl/maplibre-gl.js'});
  await page.addScriptTag({content: runtime});
  await page.evaluate(({PAD, ORIGIN}) => {
    window.__gs26_tile_cache_enabled = false;window.__gs26_tile_cache_disabled = true;
    window.__gs26_pending_stations = [{role: 'pad', lat: PAD[0], lon: PAD[1], live: false}, {role: 'gs', lat: PAD[0] + 0.002, lon: PAD[1], live: true}];
    window.setGroundMapRuntimeActive(true);
    window.initGroundMap(ORIGIN + '/tiles/{z}/{x}/{y}.png', PAD[0], PAD[1], 14, 18, 'Rocket');
  }, {PAD, ORIGIN});
  await page.waitForFunction(() => typeof groundMap !== 'undefined' && groundMap && document.querySelector('#ground-map canvas, #ground-map img'), null, {timeout: 30000});
  await page.evaluate(async PAD => {
    const m = await import('/three/map-3d.js');
    const view = m.mountMap3d(document.getElementById('gs26-map-3d'), {lowPower: true});
    view.setOrigin([PAD[0], PAD[1], 170]);view.setStations(window.__gs26_pending_stations);view.render();
  }, PAD);
  const selection = () => page.evaluate(() => {const s = window.getSelection();return s ? s.toString() : '';});
  const clear = () => page.evaluate(() => window.getSelection()?.removeAllRanges());
  const drag = async (sel, from, to) => {
    const box = await page.locator(sel).first().boundingBox();
    await page.mouse.move(box.x + box.width * from[0], box.y + box.height * from[1]);await page.mouse.down();
    for (let i = 1; i <= 12; i++) await page.mouse.move(box.x + box.width * (from[0] + (to[0] - from[0]) * i / 12), box.y + box.height * (from[1] + (to[1] - from[1]) * i / 12));
    await page.mouse.up();
  };
  // A drag from the text above across the whole of both maps and back selects text only up to the map.
  for (const [name, sel] of [['2D', '#ground-map'], ['3D', '#gs26-map-3d']]) {
    await clear();await drag(sel, [0.1, 0.2], [0.9, 0.9]);
    check(await selection() === '', `${name}: a drag across the map selects nothing`);
    await clear();
    const box = await page.locator(sel).boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, {clickCount: 3});
    check(await selection() === '', `${name}: a triple click on the map selects nothing`);
    // A long press (touch held, as on a phone) and the selection it would start.
    await clear();
    const prevented = await page.evaluate(sel => {
      const target = document.querySelector(sel).querySelector('canvas') || document.querySelector(sel);
      const out = {};
      for (const type of ['selectstart', 'dragstart']) {const e = new Event(type, {bubbles: true, cancelable: true});target.dispatchEvent(e);out[type] = e.defaultPrevented;}
      out.css = getComputedStyle(target).webkitUserSelect || getComputedStyle(target).userSelect;
      out.callout = getComputedStyle(target).webkitTouchCallout ?? 'none';
      return out;
    }, sel);
    check(prevented.selectstart && prevented.dragstart, `${name}: selectstart and dragstart are cancelled on the map`);
    check(prevented.css === 'none', `${name}: the map is user-select none (${prevented.css})`);
    await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
    check(await selection() === '', `${name}: a tap leaves nothing selected`);
  }
  // A selection started in the text above and dragged down over both maps takes no map text
  // (the badges, the zoom buttons): as a long press on a phone extends a selection.
  await clear();
  {
    const a = await page.locator('#outside').boundingBox(), b = await page.locator('#gs26-map-3d').boundingBox();
    await page.mouse.move(a.x + 8, a.y + a.height / 2);await page.mouse.down();
    for (let i = 1; i <= 16; i++) await page.mouse.move(a.x + 8 + (b.width - 20) * i / 16, a.y + a.height / 2 + (b.y + b.height - 10 - a.y - a.height / 2) * i / 16);
    await page.mouse.up();
  }
  const across = await selection();
  check(!/Pad|GS|\u2212|Zoom/.test(across), `a selection dragged over the maps takes no map text (${JSON.stringify(across.slice(0, 80))})`);
  // The badges' text is not selectable either.
  const label = await page.evaluate(() => {const d = document.querySelector('.gs26-map3d-station');return d ? getComputedStyle(d).webkitUserSelect || getComputedStyle(d).userSelect : 'none';});
  check(label === 'none', `3D station badges are not selectable (${label})`);
  // Control: text outside the map still selects.
  await clear();await drag('#outside', [0.02, 0.5], [0.9, 0.5]);
  const outside = await selection();
  check(outside.length > 10, `text outside the map still selects ("${outside.slice(0, 30)}")`);
  await clear();
  await page.evaluate(() => {const r = document.createRange();r.selectNodeContents(document.getElementById('outside'));window.getSelection().addRange(r);});
  check((await selection()).startsWith('Recovery notes'), 'a programmatic selection outside the map works');
  await page.close();
  if (failures.length) throw Error(`${failures.length} check(s) failed:\n${failures.join('\n')}`);
  console.log(`PASS the 2D and 3D maps are not selectable (drag, triple click, long press, tap) and text outside them is (${webkit ? 'WebKit' : 'Chromium'})`);
} finally {
  await browser.close();
}
assert.equal(failures.length, 0);

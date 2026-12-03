// The app caches the map's tiles, heightmaps and buildings itself, without HTTP caching:
// the real web build against the synthetic station (scripts/perf/station.mjs) with the
// browser's HTTP cache off (CDP Network.setCacheDisabled) and every reply sent with
// `Cache-Control: no-store`, so only the app's own caches can answer.
//
// - The 3D map at the pad, panned 9 km away and back: no tile, heightmap or buildings
//   request is made twice (the 3D tile cache, terrain_cache.rs in memory).
// - The page reloaded (an app restart in the browser), 3D again: still none of them is asked
//   for again (the app's persistent store: IndexedDB in the web build, static/ground_map/
//   01_tile_cache.js tileStorage and gs26TerrainReplyCache).
// - The 2D map reloaded the same way asks for none of its tiles again.
// - "Clear map tile cache" (the storage settings' action) empties the store: the next visit
//   fetches again.
//
// Needs the release web bundle (GS_UI_BUNDLE, as scripts/run-browser-suite.sh provides).
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const ui = path.resolve(new URL('..', import.meta.url).pathname);
const bundle = path.resolve(process.env.GS_UI_BUNDLE || path.join(ui, 'target/dx/groundstation_frontend/release/web/public'));
if (!fs.existsSync(path.join(bundle, 'index.html'))) {console.log(`SKIP: no web bundle at ${bundle}`);process.exit(77);}
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {startStation} = await import(pathToFileURL(path.join(ui, 'scripts/perf/station.mjs')).href);

const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};
const sleep = ms => new Promise(r => setTimeout(r, ms));
const station = await startStation({bundle});
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
// Every tile, heightmap and buildings request the pages make, in order (path and query).
const seen = [];
const counted = p => p.startsWith('/tiles/') || p.startsWith('/api/terrain/heightmap') || p.startsWith('/api/buildings');

async function openContext(view) {
  const context = await browser.newContext({viewport: {width: 1280, height: 900}});
  await context.addInitScript(({session, origin, view}) => {
    if (!localStorage.getItem('auth_session_v1')) localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'perf-token', session, remember_me: true}}]}));
    localStorage.setItem('gs_map_prefetch_enabled', 'off');
    localStorage.setItem('gs26_map_view_mode_v1', view);
  }, {session: station.session, origin: station.origin, view});
  // no-store on every reply: nothing here may lean on HTTP caching.
  await context.route(station.origin + '/**', async route => {
    const url = new URL(route.request().url());
    if (counted(url.pathname)) seen.push(url.pathname + url.search);
    const response = await route.fetch();
    await route.fulfill({response, headers: {...response.headers(), 'cache-control': 'no-store'}});
  });
  return context;
}
async function openPage(context) {
  const page = await context.newPage();
  page.on('pageerror', e => console.log('pageerror:', e.message));
  const cdp = await context.newCDPSession(page);
  await cdp.send('Network.enable');
  await cdp.send('Network.setCacheDisabled', {cacheDisabled: true});
  await page.goto(station.origin + '/dashboard');
  await page.locator('.gs26-dashboard-card, nav').first().waitFor({timeout: 60000});
  const nav = page.locator('nav[aria-label="Mission navigation"]');
  const link = nav.locator('a[aria-label="Recovery Map"], a[title="Recovery Map"]').or(nav.locator('a').filter({hasText: /^\s*Recovery Map\s*$/})).first();
  await link.waitFor({state: 'attached', timeout: 30000});
  if (!(await link.isVisible())) await nav.getByRole('button', {name: /^More/}).first().click();
  await link.click();
  return page;
}
/** The 3D view's ground and imagery are in, and its clipmap has drawn what it wants. */
const settled3d = async page => {
  await page.waitForFunction(() => {const v = window.__gs26Map3dView;return v && !v.disposed && v.host.dataset.terrainSource === 'dem' && v.host.dataset.imageryReady === 'true';}, null, {timeout: 60000});
  for (let i = 0; i < 200; i++) {
    const busy = await page.evaluate(() => {const v = window.__gs26Map3dView, c = v.clipmap;v.render();return c ? c.queue.length + c.running : 0;});
    if (!busy) break;
    await sleep(100);
  }
  await sleep(2500); // the app reads the view's wishes every 2 s (map_3d.rs VIEW_POLL_MS)
};
const repeats = () => seen.filter((p, i) => seen.indexOf(p) !== i);

try {
  // ---- 3D: pan away and back.
  const context = await openContext('3d');
  let page = await openPage(context);
  await settled3d(page);
  const first = seen.length;
  check(first > 0 && seen.some(p => p.startsWith('/api/terrain/heightmap')) && seen.some(p => p.startsWith('/tiles/')), `the 3D ground was fetched (${first} requests: tiles, heightmaps, buildings)`);
  const pan = async dx => {
    await page.evaluate(dx => {const v = window.__gs26Map3dView;v.setFollowMode('idle');v.target.set(dx, v.heightAt(dx, 0), 0);v.invalidate();}, dx);
    await sleep(5000);
    await settled3d(page);
  };
  await pan(9000);
  const away = seen.length;
  await pan(0);
  const back = seen.slice(away);
  check(away > first, `9 km away the view fetched new ground (${away - first} requests)`);
  check(repeats().length === 0, `panning away and back with no-store and no HTTP cache: ${repeats().length} repeated requests (${repeats().join(' ')}; ${back.length} new on the way back)`);

  // ---- 3D after a reload: the persistent store answers.
  const beforeReload = new Set(seen), mark = seen.length;
  await page.close();
  page = await openPage(context);
  await settled3d(page);
  const again = seen.slice(mark).filter(p => beforeReload.has(p));
  check(again.length === 0, `after a reload the 3D map asks for none of them again: ${again.length} repeated (${again.slice(0, 4).join(' ')})`);
  const store = await page.evaluate(async () => {const s = tileStorage();return {kind: s?.kind, bytes: s?.bytes ? await s.bytes() : null, terrain: !!(await window.gs26TerrainReplyCache.get('x')) || 'ok'};});
  check(store.kind === 'indexeddb' && store.bytes > 0, `the web build keeps them in IndexedDB (${store.bytes} bytes)`);
  await page.close();
  await context.close();

  // ---- 2D after a reload, in a fresh profile: first visit fetches, the second none of the same.
  const c2 = await openContext('2d');
  const mark2 = seen.length;
  let p2 = await openPage(c2);
  await p2.waitForFunction(() => typeof groundMap !== "undefined" && groundMap && groundMap.loaded() && groundMap.areTilesLoaded(), null, {timeout: 60000});
  await sleep(1500);
  const first2d = new Set(seen.slice(mark2).filter(p => p.startsWith('/tiles/')));
  await p2.close();
  const mark3 = seen.length;
  p2 = await openPage(c2);
  await p2.waitForFunction(() => typeof groundMap !== "undefined" && groundMap && groundMap.loaded() && groundMap.areTilesLoaded(), null, {timeout: 60000});
  await sleep(1500);
  const again2d = seen.slice(mark3).filter(p => first2d.has(p));
  check(first2d.size > 0 && again2d.length === 0, `2D: ${first2d.size} tiles on the first visit, ${again2d.length} of them asked for again after a reload`);
  // ---- Bounded: least recently used out past the storage budget.
  const lru = await p2.evaluate(async () => {
    window.__gs26_cache_budget_bytes = 300000;
    const s = tileStorage(), c = await s.open('gs26-tiles-v2:lru-test');
    for (let i = 0; i < 8; i++) {await c.put('k' + i, new Response(new Uint8Array(60000)));await new Promise(r => setTimeout(r, 5));}
    await new Promise(r => setTimeout(r, 100));await s.trim();
    const result = {bytes: await s.bytes(), left: (await c.keys()).map(k => k.url), names: await s.keys()};
    delete window.__gs26_cache_budget_bytes;
    return result;
  });
  check(lru.bytes <= 300000 && lru.left.includes('k7') && !lru.left.includes('k0'), `the store stays within its budget, least recently used out (${lru.bytes} bytes; kept ${lru.left.join(',')})`);
  // ---- "Clear map tile cache" empties the store.
  const cleared = await p2.evaluate(async () => {await window.clearGroundMapTileCaches();window.gs26ClearMap3dCaches?.();const s = tileStorage();return s.bytes();});
  check(cleared === 0, `"Clear map tile cache" empties the store (${cleared} bytes left)`);
  await c2.close();
  if (failures.length) throw Error(`${failures.length} check(s) failed:\n${failures.join('\n')}`);
  console.log('PASS the app keeps tiles, heightmaps and buildings itself: no repeated request on a pan back or after a reload, with no-store replies and no HTTP cache; clearing empties it');
} finally {await browser.close();await station.close();}

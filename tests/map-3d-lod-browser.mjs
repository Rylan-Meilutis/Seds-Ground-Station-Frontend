// Close-up detail under the camera (terrain.js ImageryClipmap), in a real browser with WebGL on an
// iPhone-sized touch screen (390 x 844, DPR 3, the phone quality):
//
// - At a low tilt the imagery zoom drawn at the bottom of the screen (the ground nearest the
//   camera) is at least the zoom at the centre, which is at least the zoom further out
//   (view.imageryZoomAt, the clipmap's own record of the tiles it drew), and the pixels say the
//   same: each zoom's synthetic tiles have their own colour, so the colour at the bottom of the
//   canvas is the zoom drawn there.
// - The same view without the clipmap (the old ground: fine imagery around the view centre only)
//   fails that order, so the check tells the two apart.
// - The finer DEM follows the camera: panned 3 km east, the view asks for the block there
//   (wantedNearCentre) and setNearTerrain moves it, with no crack (the block's edge heights are the
//   coarse grid's).
// - Moving the camera a few metres fetches nothing; the levels move a whole tile at a time.
// - Only zooms the station has: with a station whose imagery stops at z15 no z16 or z17 tile is asked for.
// - One colour and no seam across zooms: with Esri's two tones (z12 and coarser a dark green
//   mosaic, z13 and finer pale photos, the means measured on the owner's screenshots) the ground
//   from the bottom of the screen to the horizon changes colour gradually (no step between rows
//   where the DEM square's imagery meets the middle ring's) and the far ground has the near
//   ground's colour; without the tone match (tone: false) it does not.
//
// Synthetic DEM and tiles (no station).
import fs from 'node:fs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui = process.env.FRONTEND_ROOT || new URL('..', import.meta.url).pathname;
const three = ui + '/station_ui/rendering/three';
const ORIGIN = 'http://map3d-lod.localhost', PAD = [43.0008, -78.789];
// One colour per zoom: the canvas tells which zoom is drawn where.
const ZOOM_COLOURS = {17: [230, 40, 40], 16: [40, 200, 40], 15: [40, 60, 230], 14: [230, 220, 40], 13: [220, 40, 220], 12: [40, 220, 220], 11: [140, 140, 140]};

function heightmap(lat, lon, extent = 12000, size = 129, base = 170) {
  const bytes = Buffer.alloc(size * size * 2);
  for (let r = 0; r < size; r++) for (let c = 0; c < size; c++) {
    const e = -extent / 2 + c * extent / (size - 1), n = extent / 2 - r * extent / (size - 1);
    const h = 50 + 35 * Math.sin(e / 900) * Math.cos(n / 1100) + 8 * Math.sin(e / 97) * Math.cos(n / 131);
    bytes.writeUInt16LE(Math.round(h / 0.1), (r * size + c) * 2);
  }
  return {available: true, format: 'gs26.heightmap', version: 1, lat_deg: lat, lon_deg: lon, extent_m: extent, size, spacing_m: extent / (size - 1), zoom: 13,
    min_m: base, max_m: base + 90, encoding: 'u16le-base64', base_m: base, scale_m: 0.1, values: bytes.toString('base64'), exact_fraction: 1, coverage: 1, source: 'synthetic'};
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what);console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};
let tilePngs = null, tonePngs = null;
// sRGB means of Esri's imagery measured on an iOS screenshot of the map: z11 far, z13 and finer near.
const TONES = {coarse: [64, 77, 37], fine: [118, 119, 106]};

async function openView({clipmap = true, maxZoom = 17, tones = false, tone = false} = {}) {
  const ctx = await browser.newContext({viewport: {width: 390, height: 844}, deviceScaleFactor: 3, isMobile: true, hasTouch: true});
  const page = await ctx.newPage();
  page.on('pageerror', e => console.log('pageerror:', e.message));
  page.tiles = [];
  await page.route(ORIGIN + '/**', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/tiles/')) {
      const z = Number(url.pathname.split('/')[2]);page.tiles.push(url.pathname);
      await route.fulfill({contentType: 'image/png', body: tones ? tonePngs[z <= 12 ? 0 : 1] : tilePngs[Math.max(11, Math.min(17, z))]});return;
    }
    if (url.pathname.startsWith('/three/')) {const f = three + url.pathname.slice(6);return fs.existsSync(f) ? route.fulfill({contentType: 'text/javascript', body: fs.readFileSync(f)}) : route.fulfill({status: 404});}
    await route.fulfill({contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><body style="margin:0"><div id="gs26-map-3d" style="position:absolute;inset:0"></div></body>'});
  });
  await page.goto(ORIGIN + '/');
  if (!tilePngs) {
    tilePngs = Object.fromEntries((await page.evaluate(colours => Object.entries(colours).map(([z, c]) => {
      const cv = document.createElement('canvas');cv.width = cv.height = 256;const g = cv.getContext('2d');g.fillStyle = `rgb(${c})`;g.fillRect(0, 0, 256, 256);
      return [z, cv.toDataURL('image/png').split(',')[1]];
    }), ZOOM_COLOURS)).map(([z, b]) => [z, Buffer.from(b, 'base64')]));
    // Each tone with a little texture (seeded speckle), so the colour is a mean like a photo's.
    tonePngs = (await page.evaluate(t => [t.coarse, t.fine].map((c, k) => {
      const cv = document.createElement('canvas');cv.width = cv.height = 256;const g = cv.getContext('2d');g.fillStyle = `rgb(${c})`;g.fillRect(0, 0, 256, 256);
      let s = 7 + k;const rnd = () => (s = (s * 16807) % 2147483647) / 2147483647;
      for (let i = 0; i < 400; i++) {const d = (rnd() - 0.5) * 30;g.fillStyle = `rgb(${c.map(v => Math.max(0, Math.min(255, v + d)))})`;g.fillRect(rnd() * 256, rnd() * 256, 6, 6);}
      return cv.toDataURL('image/png').split(',')[1];
    }), TONES)).map(b => Buffer.from(b, 'base64'));
  }
  await page.evaluate(async ({PAD, ORIGIN, hm, clipmap, maxZoom, tone}) => {
    const m = await import('/three/map-3d.js');
    const view = m.setMapViewMode(document.getElementById('gs26-map-3d'), '3d', {lowPower: true, clipmap, tone, fetchImage: async p => {const r = await fetch(ORIGIN + p);return r.ok ? createImageBitmap(await r.blob()) : null;}});
    window.__view = view;
    view.setOrigin([PAD[0], PAD[1], null]);
    view.setTerrain(hm, {imagery: {max_zoom: maxZoom, available: true}}, PAD);
  }, {PAD, ORIGIN, hm: heightmap(PAD[0], PAD[1]), clipmap, maxZoom, tone});
  await page.waitForFunction(() => window.__view.host.dataset.terrainSource === 'dem' && window.__view.host.dataset.imageryReady === 'true', null, {timeout: 30000});
  return page;
}
/** Places the camera and waits until the clipmap has drawn what it wants. */
async function settle(page, setup) {
  await page.evaluate(src => {const v = window.__view;v.setFollowMode('idle');(0, eval)(src)(v);v.render();}, setup.toString());
  for (let i = 0; i < 80; i++) {
    await page.waitForTimeout(150);
    const busy = await page.evaluate(() => {const v = window.__view, c = v.clipmap;v.render();return c ? c.queue.length + c.running + c.pending() : 0;});
    if (!busy && i > 3) break;
  }
  await page.waitForTimeout(400);
}
/** Zooms at the bottom, centre and upper ground of the screen, and the canvas colour at the bottom. */
const facts = page => page.evaluate(colours => {
  const v = window.__view;v.render();
  const [w, h] = [v.host.clientWidth, v.host.clientHeight];
  const at = f => v.imageryZoomAt(w / 2, h * f);
  const gl = v.renderer.getContext(), W = gl.drawingBufferWidth, H = gl.drawingBufferHeight, px = new Uint8Array(W * H * 4);gl.readPixels(0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, px);
  const pixel = f => {const i = ((H - 1 - Math.round(H * f)) * W + Math.round(W / 2)) * 4;return [px[i], px[i + 1], px[i + 2]];};
  // The zoom whose colour (hue: lighting scales it) is nearest the pixel's.
  const norm = c => {const m = Math.max(...c, 1);return c.map(x => x / m);};
  const zoomOfPixel = c => Object.entries(colours).map(([z, k]) => [Number(z), norm(k).reduce((s, x, i) => s + (x - norm(c)[i]) ** 2, 0)]).sort((a, b) => a[1] - b[1])[0][0];
  // The upper ground: the highest screen row still on the ground (not sky).
  let top = null;for (let f = 0.5; f > 0.2; f -= 0.02) {const z = at(f);if (z) top = {f, ...z};}
  return {bottom: at(0.95), centre: at(0.55), top, pixelBottom: pixel(0.95), pixelZoomBottom: zoomOfPixel(pixel(0.95)), pixelZoomCentre: zoomOfPixel(pixel(0.55)),
    clipZooms: v.host.dataset.clipZooms, levels: v.clipmap?.info() || null, near: v.host.dataset.terrainNearBlock};
}, ZOOM_COLOURS);
const LOW_TILT = v => {v.target.set(0, v.heightAt(0, 0), 0);v.phi = 1.45;v.distance = 3000;v.bearing = 0;};

try {
  // ---- 1. Low tilt over the pad: the finest imagery is nearest the camera.
  {
    const page = await openView();
    await settle(page, LOW_TILT);
    const f = await facts(page);
    console.log(JSON.stringify(f));
    check(f.bottom?.zoom >= 16 && f.bottom.clip === f.bottom.zoom, `the ground at the bottom of the screen is drawn from a camera level at z${f.bottom?.zoom} (levels ${f.clipZooms})`);
    check(f.bottom?.zoom >= f.centre?.zoom && f.centre?.zoom >= (f.top?.zoom ?? 0), `zoom falls with distance: bottom z${f.bottom?.zoom} >= centre z${f.centre?.zoom} >= far z${f.top?.zoom} (at ${f.top?.f?.toFixed(2)} of the height)`);
    check(f.pixelZoomBottom === f.bottom.zoom, `the pixels at the bottom are the z${f.bottom.zoom} tiles' colour (pixel ${f.pixelBottom}, reads z${f.pixelZoomBottom})`);
    check(Array.isArray(f.levels) && f.levels.length === 4 && f.levels.every(l => l.tiles <= 16), `4 levels of at most 16 tiles (${JSON.stringify(f.levels)})`);
    // A small move fetches nothing; the levels stay where they are.
    const before = page.tiles.length;
    await settle(page, v => {v.target.x += 30;});
    check(page.tiles.length === before, `moving the camera 30 m asks for no tile (${page.tiles.length - before})`);
    // The finer DEM follows: panned 3 km east, the view asks for that block and takes it.
    await settle(page, v => {v.target.set(3000, v.heightAt(3000, 0), 0);});
    const wanted = await page.evaluate(() => window.__view.wantedNearCentre());
    check(Array.isArray(wanted) && wanted[1] > PAD[1] + 0.02, `panned 3 km east the view wants the finer DEM there (${wanted})`);
    const moved = await page.evaluate(({wanted, hm}) => {
      const v = window.__view, before = v.host.dataset.terrainNearBlock, ok = v.setNearTerrain(hm, wanted);
      // The seam: the near mesh's edge heights equal the coarse grid's surface there.
      const near = v.terrain.group.getObjectByName('terrain-near').geometry.getAttribute('position'), n = Math.round(Math.sqrt(near.count));let worst = 0;
      const coarse = v.terrain.group.getObjectByName('terrain-far').geometry, pos = coarse.getAttribute('position'), idx = coarse.getIndex();
      const edge = [];for (let k = 0; k < n; k++) edge.push(k, (n - 1) * n + k, k * n, k * n + n - 1);
      // Each edge vertex lies on a coarse triangle edge: its height matches the coarse mesh's (barycentric) height there.
      const tri = (x, z) => {for (let i = 0; i < idx.count; i += 3) {const a = idx.getX(i), b = idx.getX(i + 1), c = idx.getX(i + 2);
        const [ax, az, bx, bz, cx, cz] = [pos.getX(a), pos.getZ(a), pos.getX(b), pos.getZ(b), pos.getX(c), pos.getZ(c)], d = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz);
        const l1 = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / d, l2 = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / d, l3 = 1 - l1 - l2;
        if (l1 >= -1e-4 && l2 >= -1e-4 && l3 >= -1e-4) return l1 * pos.getY(a) + l2 * pos.getY(b) + l3 * pos.getY(c);}return null;};
      for (const i of edge.filter((_, j) => j % 5 === 0)) {const y = tri(near.getX(i), near.getZ(i));if (y != null) worst = Math.max(worst, Math.abs(y - near.getY(i)));}
      return {ok, before, after: v.host.dataset.terrainNearBlock, worst};
    }, {wanted, hm: heightmap(wanted[0], wanted[1], 3000, 65)});
    check(moved.ok && moved.after !== moved.before, `setNearTerrain moved the finer DEM's block (${moved.before} -> ${moved.after})`);
    check(moved.worst < 0.01, `no crack: the moved block's edge is on the coarse surface (worst ${moved.worst.toFixed(4)} m)`);
    await page.context().close();
  }
  // ---- 2. The old ground (no clipmap) fails the order: the check tells them apart.
  {
    const page = await openView({clipmap: false});
    await settle(page, LOW_TILT);
    const f = await facts(page);
    check(f.bottom?.zoom < f.centre?.zoom, `without the clipmap the bottom is coarser than the centre (z${f.bottom?.zoom} < z${f.centre?.zoom}): the bug this fixes`);
    await page.context().close();
  }
  // ---- 3. Only zooms the station has.
  {
    const page = await openView({maxZoom: 15});
    await settle(page, LOW_TILT);
    const f = await facts(page), deepest = Math.max(...page.tiles.map(t => Number(t.split('/')[2])));
    check(deepest <= 15 && f.bottom?.zoom === 15, `a station with imagery to z15: nothing finer asked for (deepest z${deepest}), z${f.bottom?.zoom} at the bottom`);
    await page.context().close();
  }
  // ---- 4. One colour and no seam across zooms (the default view: the square's edge is on screen).
  {
    const rows = async tone => {
      const page = await openView({tones: true, tone});
      await settle(page, v => {v.target.set(0, v.heightAt(0, 0), 0);v.phi = 1.05;v.distance = 6000;v.bearing = 0;});
      // Mean colour of 6 px bands of the middle half of the canvas, bottom to the horizon (ground only).
      const out = await page.evaluate(() => {
        const v = window.__view;v.render();
        const gl = v.renderer.getContext(), W = gl.drawingBufferWidth, H = gl.drawingBufferHeight, px = new Uint8Array(W * H * 4);gl.readPixels(0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, px);
        const cssPerPx = v.host.clientHeight / H, bands = [];
        for (let y = 0; y + 6 <= H; y += 6) {
          if (!v.imageryZoomAt(v.host.clientWidth / 2, (H - 1 - y - 6) * cssPerPx)) break;
          const m = [0, 0, 0];let n = 0;
          for (let yy = y; yy < y + 6; yy++) for (let x = Math.round(W * 0.25); x < W * 0.75; x++) {const i = (yy * W + x) * 4;m[0] += px[i];m[1] += px[i + 1];m[2] += px[i + 2];n++;}
          bands.push(m.map(c => c / n));
        }
        return bands;
      });
      await page.context().close();
      const step = Math.max(...out.slice(1).map((b, i) => Math.max(...b.map((c, k) => Math.abs(c - out[i][k])))));
      const far = out.slice(-3), near = out.slice(0, 3), mean = a => [0, 1, 2].map(k => a.reduce((s, b) => s + b[k], 0) / a.length);
      const apart = Math.max(...mean(far).map((c, k) => Math.abs(c - mean(near)[k])));
      return {bands: out.length, step, apart};
    };
    const on = await rows(true), off = await rows(false);
    console.log(JSON.stringify({on, off}));
    check(on.bands > 20 && on.step < 12, `no seam: the ground's colour changes by at most ${on.step.toFixed(1)} between 6 px rows (${on.bands} rows to the horizon; the hard edge was 37)`);
    check(on.apart < 25, `one colour: the far ground (z11 imagery) is within ${on.apart.toFixed(1)} of the near ground's (z13 and finer)`);
    check(off.apart > 2 * on.apart && off.apart > 25, `without the tone match the far ground stands apart (${off.apart.toFixed(1)}): the check tells them apart`);
  }
  if (failures.length) throw Error(`${failures.length} check(s) failed:\n${failures.join('\n')}`);
  console.log('PASS the finest imagery is nearest the camera at a low tilt (state and pixels), the finer DEM follows the camera without a crack, small moves fetch nothing, only the station\'s zooms are asked for');
} finally {await browser.close();}

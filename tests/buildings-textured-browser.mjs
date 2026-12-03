// Textured 3D buildings in a real browser (WebGL2 through SwiftShader), in both places they are
// drawn: the map tab's 3D view (map-3d.js) and the 3D flight replay (replay-scene.js
// mountFlightScene, as the app's replay panel and the standalone file mount it).
//
// - The station's v2 buildings (appearance: type, levels, materials, roof shape, colours) and a v1
//   tile beside them build into one mesh per tile with the facade texture array; the material's
//   shader compiles (no WebGL program error) and draws.
// - Roofs show the ground's imagery where a tile was drawn there (read back from the frame: a roof
//   over magenta imagery is magenta) and their own material where none was (a roof over a missing
//   tile is not); turning the imagery off puts the material back.
// - The finer near DEM grid is used when the app sends it, in both views.
// - The replay is lit by the map's TERRAIN_LIGHT once its terrain is up, and its buildings stand on
//   that terrain.
// Synthetic data only (no station or network). GS_UI_ARTIFACTS saves screenshots.
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const ui = process.env.FRONTEND_ROOT || new URL('..', import.meta.url).pathname;
const three = ui + '/station_ui/rendering/three';
const shots = process.env.GS_UI_ARTIFACTS || '';
const ORIGIN = 'http://buildings.localhost';
const PAD = [43.0008, -78.789, 180];

/** A gs26.heightmap around the pad: gentle hills, `extent` metres square. */
function heightmap(extent, size) {
  const bytes = Buffer.alloc(size * size * 2), base = 170;
  for (let r = 0; r < size; r++) for (let c = 0; c < size; c++) {
    const e = -extent / 2 + c * extent / (size - 1), n = extent / 2 - r * extent / (size - 1);
    bytes.writeUInt16LE(Math.round((12 + 8 * Math.sin(e / 400) * Math.cos(n / 500)) / 0.1), (r * size + c) * 2);
  }
  return {available: true, format: 'gs26.heightmap', version: 1, lat_deg: PAD[0], lon_deg: PAD[1], extent_m: extent, size, spacing_m: extent / (size - 1), zoom: 13,
    min_m: base, max_m: base + 30, encoding: 'u16le-base64', base_m: base, scale_m: 0.1, values: bytes.toString('base64'), exact_fraction: 1, coverage: 1, source: 'synthetic', attribution: 'Terrain: synthetic'};
}
/** The pad's z15 tile and its neighbour: v2 (styled) and v1 (as an older download left it). */
function buildings() {
  const z = 15, n = 2 ** z, r = PAD[0] * Math.PI / 180, fx = (PAD[1] + 180) / 360 * n, fy = (1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2 * n;
  const [tx, ty] = [Math.floor(fx), Math.floor(fy)], [px, py] = [Math.floor((fx - tx) * 4096), Math.floor((fy - ty) * 4096)];
  const encode = (list, v2) => {
    const out = [0x47, 0x53, 0x42, v2 ? 0x32 : 0x31], varint = v => {while (v >= 0x80) {out.push((v & 0x7f) | 0x80); v = Math.floor(v / 128);} out.push(v);};
    const zig = v => (v < 0 ? -2 * v - 1 : 2 * v);
    varint(list.length);
    for (const b of list) {varint(b.top * 10); varint(0); varint(4); let lx = 0, ly = 0; for (const [x, y] of [[0, 0], [b.w, 0], [b.w, b.h], [0, b.h]]) {varint(zig(b.x + x - lx)); varint(zig(b.y + y - ly)); lx = b.x + x; ly = b.y + y;}}
    if (v2) for (const b of list) out.push(...b.look);
    return Buffer.from(out).toString('base64');
  };
  // ~0.2 m per unit. A brick house with a gabled tile roof, a white-sided house, an eight-level
  // tinted glass office, a big flat warehouse and an untagged block.
  const styled = [
    {x: px - 300, y: py - 300, w: 70, h: 50, top: 8, look: [0b0011_1001, 1, 1, 1, 2]},
    {x: px - 150, y: py - 300, w: 60, h: 45, top: 7, look: [0b1100_0011, 1, 2, 0xf0, 0xee, 0xe8, 0x8b, 0x3a, 0x2a]},
    {x: px + 100, y: py - 200, w: 160, h: 160, top: 30, look: [0b0100_1011, 3, 8, 3, 0x78, 0x96, 0xaa]},
    {x: px - 300, y: py + 100, w: 400, h: 250, top: 10, look: [0b0000_0001, 4]},
    {x: px + 150, y: py + 150, w: 120, h: 120, top: 14, look: [0]},
  ];
  const plain = [{x: 2000, y: 2000, w: 200, h: 120, top: 12}];
  return {available: true, format: 'gs26.buildings', version: 1, encoding: 'gs26-bldg-v2-base64', tile_zoom: z, extent: 4096, lat_deg: PAD[0], lon_deg: PAD[1], radius_m: 3000,
    buildings: styled.length + plain.length, truncated: false, appearance_tiles: 1, source: 'synthetic', attribution: 'Buildings: © OpenStreetMap contributors', license: 'test',
    tiles: [{x: tx, y: ty, count: styled.length, data: encode(styled, true)}, {x: tx + 1, y: ty, count: plain.length, data: encode(plain, false)}]};
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined,
  args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl']});
const failures = [];
const check = (ok, what) => {if (!ok) failures.push(what); console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);};

async function openPage() {
  const page = await browser.newPage({viewport: {width: 900, height: 700}});
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => {if (/WebGLProgram|Shader Error|GL_INVALID|program not valid/i.test(m.text())) errors.push(m.text());});
  await page.route(ORIGIN + '/**', async route => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/three/')) {
      const file = three + url.pathname.slice('/three'.length);
      if (fs.existsSync(file)) {await route.fulfill({contentType: 'text/javascript', body: fs.readFileSync(file)}); return;}
    }
    await route.fulfill({contentType: 'text/html', body: '<!doctype html><body style="margin:0;background:#111"><div id="host" style="position:relative;width:900px;height:700px"></div></body>'});
  });
  await page.goto(ORIGIN + '/');
  return {page, errors};
}

// Imagery: every tile magenta.
const PAGE_HELPERS = `
window.__fetchTile = async (z, x, y) => {
  const c = new OffscreenCanvas(256, 256), g = c.getContext('2d'); g.fillStyle = 'rgb(192,64,128)'; g.fillRect(0, 0, 256, 256); return createImageBitmap(c);
};
window.__wait = (f, ms = 30000) => new Promise((res, rej) => {const t0 = performance.now(), i = setInterval(() => {let v; try {v = f();} catch {} if (v) {clearInterval(i); res(v);} else if (performance.now() - t0 > ms) {clearInterval(i); rej(Error('timeout: ' + f));}}, 50);});
// The colour drawn at a world point, read back right after a frame.
window.__pixel = (renderer, camera, render, p) => {
  render();
  const gl = renderer.getContext(), v = p.clone().project(camera), w = gl.drawingBufferWidth, h = gl.drawingBufferHeight;
  const x = Math.round((v.x + 1) / 2 * w), y = Math.round((v.y + 1) / 2 * h), out = new Uint8Array(4);
  gl.readPixels(x, y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, out);
  return [...out.slice(0, 3)];
};
// The roof centre of building i of tile 0 (its ring's mean, at its roof height).
window.__roofCentre = (layer, i) => {
  const e = layer.entries[0], b = e.tile.buildings[i], n = b.ring.length / 2;let x = 0, z = 0;
  for (let k = 0; k < n; k++) {const p = e.frame.map(b.ring[2 * k], b.ring[2 * k + 1]); x += p[0] / n; z += p[1] / n;}
  return {x, z};
};`;

// ---- the map tab's 3D view
{
  const {page, errors} = await openPage();
  await page.addScriptTag({content: PAGE_HELPERS});
  const result = await page.evaluate(async ({hm, near, doc, pad}) => {
    const m = await import('/three/map-3d.js'), T = await import('/three/three.module.js');
    const host = document.getElementById('host');
    const view = m.setMapViewMode(host, '3d', {fetchTile: (z, x, y) => window.__fetchTile(z, x, y), maxPixelRatio: 1});
    view.setOrigin([pad[0], pad[1], pad[2]]);
    view.setTerrain(hm, null, [pad[0], pad[1]], near);
    view.setBuildings(doc);
    const el = host.querySelector('.gs26-map3d');
    await window.__wait(() => el.dataset.terrainSource === 'dem' && el.dataset.imageryReady === 'true');
    view.target.set(0, view.heightAt(0, 0), 0); view.distance = 700; view.theta = -2.1; view.phi = 0.9; view.invalidate();
    await window.__wait(() => Number(el.dataset.buildingsShown) > 0 && view.buildings.stats.built >= 2);
    for (let i = 0; i < 10; i++) {view.render(); await new Promise(r => setTimeout(r, 30));}
    const b = view.buildings, mesh = b.group.children.find(c => c.isMesh && c.name.startsWith('buildings-'));
    const out = {near: el.dataset.terrainNear, imagery: b.stats.imagery, styled: b.stats.styled, built: b.stats.built,
      oneMaterial: b.group.children.filter(c => c.isMesh).every(c => c.material === b.material), facadeArray: !!b.facades?.isDataArrayTexture,
      attributes: ['tint', 'look', 'uv', 'normal'].every(a => mesh?.geometry.getAttribute(a)), pitched: mesh?.geometry.userData.pitched,
      programs: view.renderer.info.programs.length, drawCalls: view.renderer.info.render.calls};
    // Top-down over the office roof: the imagery (magenta).
    const office = window.__roofCentre(b, 2), top = new T.Vector3(office.x, view.heightAt(office.x, office.z) + 31, office.z);
    view.target.copy(top); view.phi = 0.05; view.distance = 150; view.follow = 'idle';
    const render = () => {view.placeCamera(); view.buildings.update(view.target, view.distance); view.renderer.render(view.scene, view.camera);};
    out.officeRoof = window.__pixel(view.renderer, view.camera, render, top);
    // The same roof with the imagery withdrawn: its own material (light grey, not magenta).
    b.setImagery(null); out.officeNoImagery = window.__pixel(view.renderer, view.camera, render, top);
    b.setImagery(view.terrain.imagery);
    return out;
  }, {hm: heightmap(12000, 129), near: heightmap(3000, 129), doc: buildings(), pad: PAD});
  console.log('map view:', JSON.stringify(result));
  check(result.near === '129', 'the map view draws the finer near DEM grid');
  check(result.imagery === 2, 'roofs take both imagery textures');
  check(result.styled === 5 && result.built >= 2, 'v2 appearance decoded beside a v1 tile');
  check(result.oneMaterial && result.facadeArray && result.attributes, 'one material with the facade texture array; tint, look, uv and normals per vertex');
  check(result.pitched >= 1, 'the tagged gabled house has a pitched roof');
  check(isMagenta(result.officeRoof), `a roof over imagery shows the imagery (${result.officeRoof})`);
  check(!isMagenta(result.officeNoImagery) && result.officeNoImagery[0] > 90, `without imagery the roof shows its material (${result.officeNoImagery})`);
  check(errors.length === 0, `no shader or page errors (${errors.join(' | ').slice(0, 500)})`);
  if (shots) {
    await page.evaluate(() => {const v = document.querySelector('#host').__gs26Map3d; v.target.set(0, v.heightAt(0, 0), 0); v.distance = 420; v.theta = -2.3; v.phi = 1.05; v.render();});
    await page.screenshot({path: `${shots}/buildings-textured-map.png`});
  }
  await page.close();
}

// ---- the 3D flight replay (the replay panel's and the standalone file's scene)
{
  const {page, errors} = await openPage();
  await page.addScriptTag({content: PAGE_HELPERS});
  const result = await page.evaluate(async ({hm, near, doc, pad}) => {
    const T = await import('/three/three.module.js'), scene = await import('/three/replay-scene.js'), sw = await import('/three/software-renderer.js');
    const terrainModule = await import('/three/terrain.js');
    const host = document.getElementById('host');
    const v = scene.mountFlightScene(T, sw.SoftwareRenderer, host, {
      loadTerrain: () => import('/three/terrain.js'), loadBuildings: () => import('/three/buildings.js'),
      terrainBundle: {heightmap: hm, nearHeightmap: near}, fetchTile: (z, x, y) => window.__fetchTile(z, x, y), buildings: doc, quality: 'high'});
    const points = Array.from({length: 40}, (_, i) => ({t: i * 1000, lat: pad[0] + i * 0.00002, lon: pad[1], alt: pad[2] + i * i * 2}));
    v.setTrack(points, [pad[0], pad[1], pad[2]]);
    v.update({t: 0, phase: 'pad'});
    await window.__wait(() => v.canvas.dataset.terrain === 'dem' && v.buildings && Number(v.canvas.dataset.buildings) === doc.buildings);
    await window.__wait(() => v.scene.getObjectByName('terrain-near')?.material?.map);
    v.setCameraMode('orbit');
    for (let i = 0; i < 20; i++) {v.update({t: 0, phase: 'pad'}); await new Promise(r => requestAnimationFrame(r));}
    await window.__wait(() => v.buildings.stats.built >= 1 && v.buildings.stats.imagery === 2);
    const lights = [];v.scene.traverse(o => {if (o.isHemisphereLight || o.isDirectionalLight) lights.push(o.intensity);});
    const terrainGroup = v.scene.getObjectByName('terrain');
    const out = {near: terrainGroup?.userData?.near?.gridSize, imagery: v.buildings.stats.imagery, styled: Number(v.canvas.dataset.buildingsStyled), built: v.buildings.stats.built,
      lights, light: terrainModule.TERRAIN_LIGHT};
    // Buildings stand on the replay's terrain.
    const mesh = v.buildings.group.children.find(c => c.isMesh), p = mesh.geometry.getAttribute('position');
    let low = Infinity;for (let i = 0; i < p.count; i++) low = Math.min(low, p.getY(i) - v.heightAt(p.getX(i), p.getZ(i)));
    // Bases sit on the lowest ground under each footprint: never floating, never buried deep.
    out.onGround = low <= 0 && low > -12; out.low = low;
    out.software = v.software;
    return out;
  }, {hm: heightmap(6000, 129), near: heightmap(1500, 129), doc: buildings(), pad: PAD});
  console.log('replay:', JSON.stringify(result));
  check(!result.software, 'the replay draws with WebGL');
  check(result.near === 129, 'the replay draws the finer near DEM grid');
  check(result.imagery === 2 && result.styled === 5 && result.built >= 1, 'the replay draws the station\'s buildings with appearance and imagery roofs');
  check(result.onGround, 'replay buildings stand on the replay terrain');
  check(result.lights.includes(result.light.sky) && result.lights.includes(result.light.sun), `the replay is lit by TERRAIN_LIGHT (${result.lights})`);
  check(errors.length === 0, `no shader or page errors in the replay (${errors.join(' | ').slice(0, 500)})`);
  if (shots) await page.screenshot({path: `${shots}/buildings-textured-replay.png`});
  await page.close();
}

function isMagenta(c) {return Array.isArray(c) && c[0] > 110 && c[2] > 70 && c[1] < c[0] * 0.6 && c[1] < c[2] * 0.8;}

await browser.close();
if (failures.length) {console.log(`FAIL ${failures.length} check(s)`); process.exit(1);}
console.log('PASS textured buildings: facades, imagery roofs with material fallback and the finer near DEM, in the 3D map and the 3D flight replay');

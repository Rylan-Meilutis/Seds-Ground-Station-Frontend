// terrain.js: Terrarium decode, heightmap decode, mesh placement, bundle round trip, fallbacks
// and performance bounds. Synthetic data and the backend contract fixtures only; no network.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as T from '../station_ui/rendering/three/three.module.js';
import {gpsToLocal} from '../station_ui/rendering/three/replay-scene.js';
import {terrariumHeight, decodeTerrariumPixels, decodeHeightmap, loadTerrain, terrainGrid, groundOffset, gridSizeFor, imageryPlan, imageryZoom,
  curvatureDrop, localToGps, TERRAIN_DEFAULTS, FAR_FIELD, farRings, drawImagerySource, horizonCoverage, TileCache, TILE_CACHE_BYTES} from '../station_ui/rendering/three/terrain.js';

const fixture = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/${name}.json`, import.meta.url), 'utf8'));
const near = (a, b, tol = 1e-6, msg = '') => assert(Math.abs(a - b) <= tol, `${msg} ${a} != ${b} (±${tol})`);

// ---- Terrarium RGB -> metres
assert.equal(terrariumHeight(128, 0, 0), 0);
assert.equal(terrariumHeight(131, 122, 0), 890);
assert.equal(terrariumHeight(128, 0, 128), 0.5);
assert.equal(terrariumHeight(0, 0, 0), -32768);
const rgba = new Uint8Array([131, 122, 0, 255, 127, 255, 0, 255, 138, 23, 64, 255, 128, 0, 0, 0]);
assert.deepEqual([...decodeTerrariumPixels(rgba, 2, 2)], [890, -1, 2583.25, 0]);
console.log('PASS Terrarium RGB decodes to metres');

// ---- the station's heightmap document (backend contract fixture, real serializer)
const doc = fixture('terrain/heightmap');
const hm = decodeHeightmap(doc);
assert(hm, 'the station heightmap decodes');
assert.equal(hm.size, 17);assert.equal(hm.heights.length, 17 * 17);
assert(hm.heights.every(h => h >= doc.min_m - doc.scale_m && h <= doc.max_m + doc.scale_m), 'heights within the stated range');
// The synthetic tile rises 0.5 m per pixel eastward: the east edge is higher than the west.
assert(hm.heights[8 * 17 + 16] > hm.heights[8 * 17], 'east is higher in the synthetic ramp');
assert.equal(decodeHeightmap(fixture('terrain/heightmap-unavailable')), null, 'an unavailable heightmap is null');
assert.equal(decodeHeightmap({...doc, values: doc.values.slice(0, 8)}), null, 'truncated values are refused');
assert.equal(decodeHeightmap({...doc, version: 2}), null);
assert.equal(decodeHeightmap('not json'), null);
console.log('PASS station heightmap decodes and malformed documents are refused');

/** A synthetic heightmap document in the station's encoding. */
function syntheticDoc(lat, lon, extent, size, metres) {
  const heights = [];
  for (let r = 0; r < size; r++) for (let c = 0; c < size; c++) heights.push(metres(-extent / 2 + c * extent / (size - 1), extent / 2 - r * extent / (size - 1)));
  const base = Math.floor(Math.min(...heights)), bytes = Buffer.alloc(size * size * 2);
  heights.forEach((h, i) => bytes.writeUInt16LE(Math.round((h - base) / 0.1), i * 2));
  return {available: true, format: 'gs26.heightmap', version: 1, lat_deg: lat, lon_deg: lon, extent_m: extent, size, spacing_m: extent / (size - 1), zoom: 12,
    min_m: Math.min(...heights), max_m: Math.max(...heights), encoding: 'u16le-base64', base_m: base, scale_m: 0.1, values: bytes.toString('base64'),
    exact_fraction: 1, coverage: 1, source: 'AWS Terrain Tiles (Terrarium)', attribution: 'Terrain: test'};
}

// ---- mesh placement: the nominal 10k flight over a sloped synthetic DEM
const trajectory = fixture('replay-trajectory/flight');
const pad = [trajectory.points[0].latitude, trajectory.points[0].longitude, trajectory.points[0].altitude_m];
// Ground rises 1 m per 100 m east and sits 6 m above the GPS pad altitude (a datum difference).
const slope = (east) => pad[2] + 6 + east * 0.01;
const slopeDoc = syntheticDoc(pad[0], pad[1], 8000, 65, slope);
const terrain = await loadTerrain(T, pad, {bundle: {heightmap: JSON.stringify(slopeDoc), offline: true}, fetchJson: () => {throw Error('offline bundle must not fetch');}});
assert.equal(terrain.source, 'dem');
assert(terrain.group instanceof T.Group && terrain.group.getObjectByName('terrain-near') && terrain.group.getObjectByName('terrain-far-mid') && terrain.group.getObjectByName('terrain-far-horizon'));
assert.equal(terrain.attribution, 'Terrain: test', 'bundle terrain without imagery attributes the DEM only');
near(terrain.heightAt(0, 0), 6, 0.06, 'pad height');
near(terrain.heightAt(1000, 0) - terrain.heightAt(0, 0), 10, 0.15, 'slope eastward');
near(terrain.heightAt(0, -1000), terrain.heightAt(0, 0) + curvatureDrop(1000), 0.1, 'flat northward but curved');
const local = trajectory.points.map(p => gpsToLocal([p.latitude, p.longitude, p.altitude_m], pad));
const offset = groundOffset(local, terrain.heightAt);
const lowest = local.reduce((a, b) => (b[1] < a[1] ? b : a));
near(lowest[1] + offset, terrain.heightAt(lowest[0], lowest[2]), 1e-6, 'the lowest track point sits on the ground');
for (const p of local) assert(p[1] + offset >= terrain.heightAt(p[0], p[2]) - 12, 'no track point is buried');
assert.equal(groundOffset(local, () => 5000), 0, 'an implausible mismatch is not applied');
assert.equal(groundOffset([], terrain.heightAt), 0);
// The grid itself: corner positions follow the station's equirectangular frame.
const grid = terrainGrid(pad, decodeHeightmap(slopeDoc));
const [neLat, neLon] = localToGps(pad[0], pad[1], 4000, 4000), ne = gpsToLocal([neLat, neLon, slope(4000)], pad);
near(grid.positions[(64) * 3], ne[0], 1e-3);near(grid.positions[64 * 3 + 2], ne[2], 1e-3);
terrain.dispose();
console.log('PASS mesh placement: DEM heights, slope, curvature and the track resting on the ground');

// ---- bundle round trip: the GS bundle entry body decodes identically from bytes and from an object
const entryBytes = Buffer.from(JSON.stringify(doc));
const fromBytes = decodeHeightmap(entryBytes.toString('utf8')), fromObject = decodeHeightmap(doc);
assert.deepEqual([...fromBytes.heights], [...fromObject.heights]);
const bundled = await loadTerrain(T, [doc.lat_deg, doc.lon_deg, doc.min_m], {bundle: {heightmap: entryBytes.toString('utf8'), tiles: {}, offline: true}});
assert.equal(bundled.source, 'dem', 'a bundle heightmap gives DEM terrain with no station');
const manifest = fixture('replay-bundle/flight.manifest');
assert.equal(manifest.terrain.included, false, 'the fixture station has no DEM, so its bundle says so');
assert(!manifest.entries.some(e => e.path.startsWith('terrain/')));
bundled.dispose();
console.log('PASS bundle round trip');

// ---- fallbacks: never throws, generic ground last
const generic = await loadTerrain(T, pad, {});
assert.equal(generic.source, 'generic');assert(generic.group);assert.equal(generic.attribution, '');
near(generic.heightAt(0, 0), 0, 1e-9);near(generic.heightAt(10000, 0), curvatureDrop(10000), 1e-6);assert(generic.heightAt(10000, 0) < -7);
assert.equal((await loadTerrain(T, pad, {fetchJson: async () => fixture('terrain/heightmap-unavailable')})).source, 'generic', 'no DEM and no imagery');
assert.equal((await loadTerrain(T, pad, {fetchJson: async () => {throw Error('offline');}})).source, 'generic', 'a failed request');
assert.equal((await loadTerrain(T, pad, {fetchJson: async () => fixture('terrain/heightmap-unavailable'), fetchTile: async () => null, createCanvas: () => null})).source, 'generic', 'imagery absent too');
assert.equal((await loadTerrain(null, pad, {})).source, 'generic', 'no three.js');
assert.equal((await loadTerrain(T, [NaN, 0, 0], {})).source, 'generic', 'invalid origin');
// Flat ground with imagery: a fake canvas and tile stand in for the browser.
const drawn = [];
const fakeCanvas = (w, h) => ({width: w, height: h, getContext: () => ({fillRect() {}, drawImage: (...a) => drawn.push(a), set fillStyle(v) {}})});
const flat = await loadTerrain(T, pad, {fetchJson: async () => ({available: false}), fetchTile: async () => ({width: 256, height: 256}), createCanvas: fakeCanvas, maxTiles: 4});
assert.equal(flat.source, 'flat-imagery');
assert(flat.attribution.includes('Esri'));
const flatTiles = await flat.ready;
assert(flatTiles[0] >= 1 && flatTiles[0] <= 4, `imagery tiles drawn within the budget (${flatTiles})`);
assert(flatTiles.length === 3 && flatTiles[1] > 0 && flatTiles[2] > 0, `the far rings get their own coarse imagery (${flatTiles})`);
assert(flat.group.getObjectByName('terrain-far-horizon').material.map, 'horizon imagery attached');
near(flat.heightAt(0, 0), 0, 1e-9, 'flat at pad altitude');
assert(flat.group.getObjectByName('terrain-flat').material.map, 'imagery attached');
flat.dispose();
// Tiles arriving together are uploaded and redrawn together: the first at once, the rest batched.
let updates = 0;
const batched = await loadTerrain(T, pad, {fetchJson: async () => ({available: false}), fetchTile: async () => ({width: 256, height: 256}), createCanvas: fakeCanvas, maxTiles: 9, imageryFlushMs: 1000, onUpdate: () => updates++});
const [tiles, ...ringTiles] = await batched.ready;
assert(tiles >= 4, `tiles drawn: ${tiles}`);
// Per texture: the first tile at once, then one batch (plus one when a ring starts from a coarser one).
assert(updates <= 2 * 3 + 2, `${tiles} + ${ringTiles} tiles, ${updates} redraws (first tile, then one batch, per texture)`);
assert(batched.group.getObjectByName('terrain-flat').material.map, 'imagery attached');
batched.dispose();
console.log('PASS fallback chain: DEM -> flat imagery -> generic, never throwing; imagery redraws batched');

// ---- performance bounds
assert.equal(gridSizeFor(TERRAIN_DEFAULTS.maxTriangles), 129);
assert(gridSizeFor(30000) < 129 && 2 * (gridSizeFor(30000) - 1) ** 2 + 24 * 96 * 2 <= 30000);
const big = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 129, () => 900)}, maxTriangles: 60000});
assert(big.group.userData.triangles <= 60000, `triangles ${big.group.userData.triangles}`);
for (const extent of [2000, 12000, 60000]) {
  const plan = imageryPlan(pad[0], pad[1], extent, {maxTiles: 36, maxTextureSize: 2048, maxImageryZoom: 17});
  assert(plan.tiles.length <= 36 && plan.width <= 2048 && plan.height <= 2048, JSON.stringify({extent, n: plan.tiles.length, w: plan.width}));
}
assert(imageryZoom(pad[0], 3000, 36, 17) > imageryZoom(pad[0], 12000, 36, 17), 'finer imagery near the pad than over the whole grid');
big.dispose();
console.log('PASS bounded triangles, tiles and texture sizes');

// ---- the finer near grid: the inner quarter at four times the resolution, stitched to the coarse grid
{
  // Ripples 180 m long: the 94 m coarse grid misses them, the 23 m near grid draws them.
  const ripple = (e, n) => 900 + 10 * Math.sin(e / 90 * Math.PI) * Math.cos(n / 90 * Math.PI) + e * 0.01;
  const coarseDoc = syntheticDoc(pad[0], pad[1], 12000, 129, ripple), nearDoc = syntheticDoc(pad[0], pad[1], 3000, 129, ripple);
  const withNear = await loadTerrain(T, pad, {bundle: {heightmap: coarseDoc, nearHeightmap: nearDoc}, maxTriangles: 60000});
  const plain = await loadTerrain(T, pad, {bundle: {heightmap: coarseDoc}, maxTriangles: 60000});
  const nearInfo = withNear.group.userData.near;
  assert(nearInfo && nearInfo.gridSize === 129 && Math.abs(nearInfo.spacing_m - 3000 / 128) < 1e-9, JSON.stringify(nearInfo));
  assert.equal(plain.group.userData.near, null, 'without it the coarse grid is drawn there');
  const mesh = withNear.group.getObjectByName('terrain-near');
  assert.equal(mesh.geometry.getAttribute('position').count, 129 * 129, 'the near mesh is the fine grid');
  assert.equal(withNear.group.userData.triangles, plain.group.userData.triangles + 128 * 128 * 2 - 32 * 32 * 2);
  // Inside, heights follow the fine data; outside, the coarse grid.
  const err = t => {let worst = 0; for (let e = -1300; e <= 1300; e += 37) for (let n = -1300; n <= 1300; n += 41) {
    const l = gpsToLocal([...localToGps(pad[0], pad[1], e, n), 0], [pad[0], pad[1], 0]);
    worst = Math.max(worst, Math.abs(t.heightAt(l[0], l[2]) - (ripple(e, n) - pad[2]) - (l[1])));
  } return worst;};
  assert(err(withNear) < 2 && err(plain) > 6, `near grid error ${err(withNear).toFixed(2)} m, coarse ${err(plain).toFixed(2)} m`);
  near(withNear.heightAt(4000, 0), plain.heightAt(4000, 0), 1e-9, 'outside the near square the coarse grid');
  // The seam: every edge vertex of the fine grid lies on the coarse surface (no crack).
  const p = mesh.geometry.getAttribute('position'), coarse = terrainGrid(pad, decodeHeightmap(coarseDoc));
  let seam = 0;
  for (let k = 0; k < 129; k++) for (const i of [k, 128 * 129 + k, k * 129, k * 129 + 128]) seam = Math.max(seam, Math.abs(p.getY(i) - coarse.sampleGrid(p.getX(i), p.getZ(i)).y));
  assert(seam < 1e-3, `seam gap ${seam} m`);
  // A near grid of another square (centre or extent) is ignored.
  const off = await loadTerrain(T, pad, {bundle: {heightmap: coarseDoc, nearHeightmap: syntheticDoc(pad[0] + 0.001, pad[1], 3000, 129, ripple)}});
  assert.equal(off.group.userData.near, null);
  const wide = await loadTerrain(T, pad, {bundle: {heightmap: coarseDoc, nearHeightmap: syntheticDoc(pad[0], pad[1], 6000, 129, ripple)}});
  assert.equal(wide.group.userData.near, null);
  for (const t of [withNear, plain, off, wide]) t.dispose();
  console.log('PASS the near grid: finer heights inside, coarse outside, no crack at the seam');
}

// ---- imagery for the buildings' roofs: slots attached as the textures are drawn, half-transparent background
{
  const fills = [];
  const canvas = (w, h) => ({width: w, height: h, getContext: () => ({fillRect() {}, drawImage() {}, set fillStyle(v) {fills.push(v);}})});
  const t = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 129, () => 900)}, fetchTile: async () => ({width: 256, height: 256}), createCanvas: canvas, maxTiles: 4, nearMaxTiles: 4});
  assert.equal(t.imagery.length, 2, 'near and far');
  assert(t.imagery.every(s => Array.isArray(s.xf) && s.xf.length === 6 && s.plan));
  await t.ready;
  assert(t.imagery.every(s => s.attached && s.texture === t.group.getObjectByName(s === t.imagery[0] ? 'terrain-near' : 'terrain-far').material.map), 'each slot holds its mesh texture');
  assert(fills.every(f => /rgba\(65, 94, 85, 0\.5\)/.test(f)), `unpainted texels are half transparent (${fills})`);
  t.dispose();
  assert(t.imagery.every(s => !s.attached && !s.texture), 'disposed textures are not offered');
  console.log('PASS imagery slots for the buildings attach as drawn and clear on dispose');
}

// ---- the far field reaches the horizon, with coarse imagery rings, and nothing pops to empty
{
  const hm = syntheticDoc(pad[0], pad[1], 12000, 129, () => 900);
  const tiles = [];
  const canvas = (w, h) => ({width: w, height: h, getContext: () => ({fillRect() {}, drawImage() {}, set fillStyle(v) {}})});
  const t = await loadTerrain(T, pad, {bundle: {heightmap: hm}, fetchTile: async (z, x, y) => {tiles.push(z);return {width: 256, height: 256};}, createCanvas: canvas});
  const reach = name => {const p = t.group.getObjectByName(name).geometry.getAttribute('position');let r = 0;for (let i = 0; i < p.count; i++) r = Math.max(r, Math.hypot(p.getX(i), p.getZ(i)));return r;};
  assert(reach('terrain-far-horizon') > FAR_FIELD.radius_m * 0.98, `the ground reaches ${reach('terrain-far-horizon')} m`);
  // The horizon from 7 km up (the farthest a 3D map camera at 250 km distance tilted down sees past the haze) is inside it.
  assert(horizonCoverage(7000) <= FAR_FIELD.radius_m, 'the far field covers the horizon from 7 km up');
  assert(reach('terrain-far-mid') >= 12000 * FAR_FIELD.midScale / 2 && reach('terrain-far-mid') < reach('terrain-far-horizon'));
  // Normals point up (the rings are lit like the ground).
  for (const name of ['terrain-far-mid', 'terrain-far-horizon']) {const n = t.group.getObjectByName(name).geometry.getAttribute('normal');assert(n.getY(0) > 0.9 && n.getY(n.count - 1) > 0.9, `${name} faces up`);}
  const drawnPer = await t.ready;
  assert.equal(drawnPer.length, 4, 'near, far, middle ring, horizon ring');
  assert(t.group.userData.farImageryZooms.length === 2 && t.group.userData.farImageryZooms.every(z => z < t.group.userData.imageryZooms[1]), `rings use coarser zooms (${t.group.userData.farImageryZooms})`);
  // Coarsest first: the horizon's tiles are requested before the near square's.
  assert(tiles.indexOf(Math.min(...tiles)) < tiles.indexOf(Math.max(...tiles)), 'coarse tiles load first');
  assert(t.group.userData.triangles <= TERRAIN_DEFAULTS.maxTriangles + 32000, 'the rings add no triangles beyond the old far ring');
  // A new ground starts from the previous ground's imagery: its textures show before any tile arrives.
  const sources = t.imagerySources();
  assert(sources.length === 4 && sources.every(s => s.plan && s.canvas));
  const draws = [];
  const canvas2 = (w, h) => ({width: w, height: h, getContext: () => ({fillRect() {}, drawImage: (...a) => draws.push(a), set fillStyle(v) {}})});
  const moved = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0] + 0.02, pad[1], 12000, 129, () => 900)}, fetchTile: () => new Promise(() => {}), createCanvas: canvas2, previousImagery: sources});
  for (const name of ['terrain-near', 'terrain-far', 'terrain-far-mid', 'terrain-far-horizon']) assert(moved.group.getObjectByName(name).material.map, `${name} shows the previous imagery while its tiles load`);
  assert(draws.length > 0 && draws.every(a => a.length === 9), 'drawn from the previous canvases (source rectangles)');
  moved.dispose();t.dispose();
  // drawImagerySource: a z12 source into a z13 plan doubles; no overlap draws nothing.
  const calls = [];const ctx = {drawImage: (...a) => calls.push(a)};
  const src = {plan: {z: 12, x0: 1000, y0: 2000, x1: 1512, y1: 2512, scale: 1}, canvas: {width: 512, height: 512}};
  assert(drawImagerySource(ctx, {z: 13, x0: 2200, y0: 4200, x1: 2456, y1: 4456, scale: 1}, src));
  assert.deepEqual(calls[0].slice(1).map(v => Math.round(v)), [100, 100, 128, 128, 0, 0, 256, 256]);
  assert.equal(drawImagerySource(ctx, {z: 13, x0: 9000, y0: 9000, x1: 9256, y1: 9256, scale: 1}, src), false);
  console.log('PASS the far field: imagery rings to 300 km, coarse first, the previous ground shown while tiles load');
}

// ---- the tile cache: bytes-bounded LRU, missing tiles remembered, failures not, one request per key
{
  const c = new TileCache(100), bytes = n => new Uint8Array(n).buffer;
  let calls = 0;const fetch = n => async () => {calls++;await new Promise(r => setTimeout(r, 5));return bytes(n);};
  const k = (z, x, y, v = 'v1') => TileCache.key('imagery', v, z, x, y);
  const [a, b] = await Promise.all([c.load(k(1, 0, 0), fetch(40)), c.load(k(1, 0, 0), fetch(40))]);
  assert(a === b && calls === 1, 'concurrent askers share one request');
  await c.load(k(1, 1, 0), fetch(40));
  assert.equal(c.get(k(1, 0, 0)).byteLength, 40, 'used: now the most recent');
  await c.load(k(1, 2, 0), fetch(40));
  assert(c.has(k(1, 0, 0)) && !c.has(k(1, 1, 0)) && c.stats().bytes <= 100, 'the least recently used goes first, within the bytes');
  calls = 0;await c.load(k(1, 0, 0), fetch(40));assert.equal(calls, 0, 'a kept tile is not asked for');
  await c.load(k(1, 0, 0, 'v2'), fetch(40));assert.equal(calls, 1, 'another station data version is another tile');
  assert.equal(await c.load(k(2, 0, 0), async () => null), null);calls = 0;
  assert.equal(await c.load(k(2, 0, 0), fetch(10)), null);assert.equal(calls, 0, 'a tile the station has not is remembered');
  await assert.rejects(c.load(k(3, 0, 0), async () => {throw Error('offline');}));
  assert(!c.has(k(3, 0, 0)), 'a failed request is not remembered');
  c.resize(50);assert(c.stats().bytes <= 50);
  assert(TILE_CACHE_BYTES.lowPower < TILE_CACHE_BYTES.full && TILE_CACHE_BYTES.lowPower === 16 * 1024 * 1024);
  console.log('PASS tile cache: LRU by bytes, versioned keys, missing tiles remembered, failures not, shared requests');
}

// terrain.js: Terrarium decode, heightmap decode, mesh placement, bundle round trip, fallbacks
// and performance bounds. Synthetic data and the backend contract fixtures only; no network.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as T from '../station_ui/rendering/three/three.module.js';
import {gpsToLocal} from '../station_ui/rendering/three/replay-scene.js';
import {terrariumHeight, decodeTerrariumPixels, decodeHeightmap, loadTerrain, terrainGrid, groundOffset, gridSizeFor, imageryPlan, imageryZoom,
  curvatureDrop, localToGps, TERRAIN_DEFAULTS, FAR_FIELD, farRings, drawImagerySource, horizonCoverage, TileCache, TILE_CACHE_BYTES,
  CLIPMAP, ImageryClipmap, clipmapLayout, clipWindow, clipPlan, zoomForPixel, tileMetres, gpsOfWorldPixel, worldPixel, nearBlockAt, clipShader,
  toneGridOf, toneOf, toneFit, toneSums, NO_TONE, TONE, OUTER_BAND} from '../station_ui/rendering/three/terrain.js';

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

// ---- true scale at a high latitude: a 2,000 m cone at 60 deg N is drawn 2,000 m tall, where the
// station's grid puts it (east/north metres at cos 60 = 0.5 degrees of longitude per metre twice
// those at the equator), with its slope unchanged: no vertical exaggeration, no latitude error.
{
  const lat = 60, lon = 10, base = 500, peak = [1500, -937.5], radius = 1500;
  const cone = (e, n) => base + 2000 * Math.max(0, 1 - Math.hypot(e - peak[0], n - peak[1]) / radius);
  const coneDoc = syntheticDoc(lat, lon, 6000, 129, cone), origin = [lat, lon, base];
  const t = await loadTerrain(T, origin, {bundle: {heightmap: JSON.stringify(coneDoc), offline: true}});
  assert.equal(t.source, 'dem');
  // The drawn height at a point, as heightAt gives it, minus where [lat, lon, h] is: 0 when it is h.
  const off = (e, n, h) => {const [la, lo] = localToGps(lat, lon, e, n), l = gpsToLocal([la, lo, h], origin);return t.heightAt(l[0], l[2]) - l[1];};
  const p = t.group.getObjectByName('terrain-near').geometry.getAttribute('position');
  // A mesh vertex stands exactly where the DEM point is, at its height (local metres of [lat, lon, h]).
  const vertexAt = (e, n, h) => {const [la, lo] = localToGps(lat, lon, e, n), want = gpsToLocal([la, lo, h], origin);let best = Infinity;
    for (let i = 0; i < p.count; i++) best = Math.min(best, Math.hypot(p.getX(i) - want[0], p.getY(i) - want[1], p.getZ(i) - want[2]));return {want, best};};
  const top = vertexAt(...peak, 2500);
  near(top.best, 0, 0.01, 'a vertex at the summit, 2,500 m');
  // 1,500 m east and 937.5 m south (+Z) to within 0.1 % (the sphere: 2.5 km up is 0.04 % further
  // out, and the meridians converge 0.03 % over the 937.5 m).
  near(top.want[0], 1500, 1.5, 'the summit is 1,500 m east');near(top.want[2], 937.5, 1, 'and 937.5 m south (+Z)');
  near(top.want[1] - gpsToLocal([...localToGps(lat, lon, ...peak), base], origin)[1], 2000, 0.01, '2,000 m above the base: metres up are metres');
  near(Math.abs(localToGps(lat, lon, 1500, 0)[1] - lon), 1500 / (6371008.8 * Math.PI / 180 * 0.5), 1e-9, 'east metres use cos(latitude)');
  near(vertexAt(peak[0] + 750, peak[1], 1500).best, 0, 0.01, 'half way down the east slope');
  near(vertexAt(peak[0], peak[1] + 750, 1500).best, 0, 0.01, 'half way down the north slope');
  // heightAt (markers, the camera, the track) reads the mesh itself: the vertices are not a regular
  // grid in local metres (here the summit vertex is ~1 m east of 1,500), which it once assumed.
  near(off(...peak, 2500), 0, 0.05, 'heightAt at the summit');near(off(peak[0] - 1500, peak[1], base), 0, 0.05, 'heightAt at the foot');
  near(off(peak[0] + 750, peak[1], 1500), 0, 0.05, 'heightAt half way down');
  let lo = Infinity, hi = -Infinity;
  for (let i = 0; i < p.count; i++) {const y = p.getY(i) - curvatureDrop(Math.hypot(p.getX(i), p.getZ(i)));lo = Math.min(lo, y);hi = Math.max(hi, y);}
  near(hi - lo, 2000, 0.2, 'the mesh relief is the DEM relief');
  t.dispose();
}
console.log('PASS true scale at 60 deg N: the summit height, position and slopes as the DEM gives them');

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

// ---- the clipmap: imagery detail placed by the camera (ImageryClipmap)
{
  const lat = 43;
  // Zoom for a screen pixel's ground footprint: z17 texels are ~0.87 m here.
  near(tileMetres(lat, 17) / 256, 0.873, 0.01, 'z17 texel');
  assert.equal(zoomForPixel(lat, 0.9, 17), 17);assert.equal(zoomForPixel(lat, 1.8, 17), 16);assert.equal(zoomForPixel(lat, 0.1, 17), 17, 'capped at the station zoom');
  assert.equal(zoomForPixel(lat, 0.1, 15), 15);
  const [la, lo] = gpsOfWorldPixel(...worldPixel(43.0008, -78.789, 16), 16);near(la, 43.0008, 1e-9);near(lo, -78.789, 1e-9);
  // Low tilt (camera 3 km from the target, 7 degrees above the horizon): the finest level is at the
  // camera's nearest ground, each next one a zoom coarser and twice the side, placed ahead of it.
  const low = clipmapLayout({eye: [0, 365, 2980], target: [0, 0, 0], ground: 0, fovDeg: 50, heightPx: 1266}, lat);
  assert.deepEqual(low.levels.map(l => l.z), [17, 16, 15, 14], JSON.stringify(low));
  assert(low.levels.every((l, i) => i === 0 || near(l.side, low.levels[i - 1].side * 2, 1) === undefined));
  assert(low.levels.every(l => l.centre[1] < 2980 && l.centre[1] > 2980 - l.side * 0.5), 'each level is ahead of the camera (towards the target), within half its side');
  // Top-down from 6 km: coarser and centred under the camera.
  const top = clipmapLayout({eye: [0, 6000, 0.01], target: [0, 0, 0], ground: 0, fovDeg: 50, heightPx: 1266}, lat);
  assert(top.levels[0].z <= 15 && Math.hypot(...top.levels[0].centre) < 1, JSON.stringify(top.levels[0]));
  assert.equal(clipmapLayout({eye: [0, 300, 2000], target: [0, 0, 0], ground: 0, heightPx: 1266}, lat, {maxZoom: 15}).levels[0].z, 15, 'never finer than the station has');
  assert.deepEqual(clipmapLayout({eye: [0, 365, 2980], target: [0, 0, 0], ground: 0, fovDeg: 50, heightPx: 1266}, lat, {floorZoom: 15}).levels.map(l => l.z), [17, 16], 'no level as coarse as the ground texture');
  assert.equal(clipmapLayout({eye: [0, 40000, 1], target: [0, 0, 0], ground: 0, heightPx: 1266}, lat, {floorZoom: 13}).levels.length, 0, "none from high up (40 km: z13 is a screen pixel)");
  // A level stays put until the camera has gone 3/4 of a tile; then it moves a whole tile.
  const w = clipWindow(1000.2 * 256, 2000.2 * 256, 16, 4, null);
  assert.deepEqual([w.tx0, w.ty0], [998, 1998]);
  assert.equal(clipWindow(1000.2 * 256 + 100, 2000.2 * 256 - 100, 16, 4, w), w, 'a small move keeps the window');
  assert.deepEqual(clipWindow(1000.2 * 256 + 250, 2000.2 * 256, 16, 4, w).tx0, 999, 'most of a tile moves it a whole tile');
  const plan = clipPlan(w, 4, 1024, [998.3 * 256, 1998.3 * 256]);
  assert.equal(plan.tiles.length, 16);assert.equal(plan.scale, 1);assert.deepEqual(plan.tiles[0].slice(1, 3), [998, 1998], 'nearest the camera first');
  // The shader composites finest first (it wins), weights by the drawn alpha, fades the edge and skips covered pixels.
  const sh = clipShader(4);
  assert(sh.fragment.indexOf('gsClipMap0') < sh.fragment.indexOf('gsClipMap3') && /smoothstep\(0\.55,0\.95,t\.a\)\*gsRest/.test(sh.fragment) && /if\(gsRest>0\.002&&gsClipOn0>0\.5\)/.test(sh.fragment) && sh.vertex === 'vGsXZ=position.xz;', 'finest first, stopping once covered');
  // Each level is read through its wrap offset (rows top-down) in its tone; the outer blend fades
  // the ground texture into the next coarser one over its outer band, in that one's tone.
  assert(/gsClipO0\.x,gsClipO0\.y\+1\.0-uv\.y/.test(sh.fragment) && /gsClipT0\.w\+gsClipT0\.xyz/.test(sh.fragment) && !sh.fragmentPars.includes('gsOutMap'), 'wrapped, toned levels; no outer blend unless asked');
  const so = clipShader(0, true);
  assert(so.fragmentPars.includes('uniform sampler2D gsOutMap') && /smoothstep\(vec2\(0\.0\),vec2\(gsOutBand\),vMapUv\)/.test(so.fragment) && /gsOutT\.w\+gsOutT\.xyz,gsM,k/.test(so.fragment) && /gsTone\.w\+gsTone\.xyz/.test(so.fragment), 'outer blend over the band, each texture in its tone');
  assert(OUTER_BAND > 0.05 && OUTER_BAND < 0.25 && CLIPMAP.edge >= 0.1, 'blends over a band, not a hairline');
  // The class: levels drawn from the tile source, a small move draws nothing, zoomAt says which zoom is drawn.
  const asked = [], drawn = [];
  const canvas = (w2, h2) => ({width: w2, height: h2, getContext: () => ({clearRect() {}, drawImage(img) {if (img?.tile) drawn.push(img.tile);}})});
  let updates = 0;
  const clip = new ImageryClipmap(T, {createCanvas: canvas, imageryFlushMs: 0, onUpdate: () => updates++});
  const origin = [43.0008, -78.789, 180];
  clip.configure(origin, {fetchTile: async (z, x, y) => {asked.push(`${z}/${x}/${y}`);return {width: 256, height: 256, tile: `${z}/${x}/${y}`};}, maxImageryZoom: 17});
  const cam = {eye: [0, 365, 2980], target: [0, 0, 0], ground: 0, fovDeg: 50, heightPx: 1266};
  assert.equal(clip.update(cam), true, 'first placement');
  for (let i = 0; i < 50 && (clip.queue.length || clip.running); i++) await new Promise(r => setTimeout(r, 5));
  assert.equal(asked.length, 64, `4 levels x 16 tiles (${asked.length})`);
  assert(asked.slice(0, 16).every(k => k.startsWith('14/')), 'coarsest level first');
  assert(updates > 0 && clip.info().every(l => l.drawn === 16));
  assert.equal(clip.zoomAt(0, 2400), 17, 'the ground just ahead of the camera is drawn at z17');
  assert.equal(clip.zoomAt(0, -3000), 14, 'far beyond the target only the coarsest level has it');
  assert.equal(clip.update({...cam, eye: [5, 365, 2975]}), false, 'a 5 m move changes nothing');
  assert.equal(asked.length, 64);
  // Moving one tile at z17 (~220 m) redraws one row of z17 tiles, keeping the rest.
  clip.update({...cam, eye: [0, 365, 2980 - 260], target: [0, 0, -260]});
  for (let i = 0; i < 50 && (clip.queue.length || clip.running); i++) await new Promise(r => setTimeout(r, 5));
  const more = asked.slice(64);
  assert(more.length > 0 && more.length <= 8 && more.every(k => /^1[67]\//.test(k)), `a one-tile move fetches the new row only (${more})`);
  // Uploads: a tile goes into its slot (column and row mod 4) of the level's texture, a few a frame;
  // the slots a move frees are cleared first and in the same frame; mipmaps after the last copy.
  const copies = [];
  const gl = {copyTextureToTexture: (src, dst, region, at) => copies.push({tile: src.image?.tile || 'blank', dst, x: at.x, y: at.y, mips: dst.mipmapsAutoUpdate})};
  const pendingBefore = clip.pending();
  assert(pendingBefore >= 64, `tiles wait for upload (${pendingBefore} copies and clears)`);
  assert.equal(clip.upload(gl, 4), true, 'more left after one frame');
  assert.equal(copies.filter(c => c.tile !== 'blank').length, 4, 'four tiles a frame');
  for (let i = 0; i < 40 && clip.upload(gl, 4); i++);
  assert.equal(clip.pending(), 0);
  const z17 = clip.levels.find(l => l.plan.z === 17), last = new Map();
  for (const c of copies.filter(c => c.dst === z17.texture)) last.set(`${c.x},${c.y}`, c.tile);
  for (const [, key] of z17.slots) {
    const [tx, ty] = key.split('/').map(Number), at = `${(tx % 4 + 4) % 4 * 256},${(ty % 4 + 4) % 4 * 256}`;
    assert.equal(last.get(at)?.split('/').slice(1).join('/'), `${(tx % 2 ** 17 + 2 ** 17) % 2 ** 17}/${ty}`, `tile ${key} is in its slot (${at})`);
  }
  const byTexture = new Map();for (const c of copies) {const list = byTexture.get(c.dst) || [];list.push(c);byTexture.set(c.dst, list);}
  assert([...byTexture.values()].every(list => list.some(c => c.mips)), 'mipmaps made after copies');
  // Another move: the freed row is cleared in the next frame, before any new tile.
  copies.length = 0;
  clip.update({...cam, eye: [0, 365, 2980 - 520], target: [0, 0, -520]});
  clip.upload(gl, 0);
  assert(copies.length > 0 && copies.every(c => c.tile === 'blank'), `a move clears the freed slots at once, even with no tile budget (${copies.length})`);
  // Uniforms: level i's texture and transform, on once drawn.
  assert.equal(clip.uniforms.gsClipOn0.value, 1);assert(clip.uniforms.gsClipU0.value.x !== 0);
  const m = clip.patch(new T.MeshLambertMaterial());assert(m.userData.gsClip && m.customProgramCacheKey() === 'gs26-ground-4-0');
  const slot = clip.slotAt(0, 2400);assert(slot && slot.attached && slot.xf.length === 6 && slot.plan.z === 17);
  clip.dispose();
  console.log('PASS the clipmap: zoom per screen pixel, levels nested ahead of the camera, whole-tile moves, coarse first, only changed tiles fetched, wrapped uploads a few a frame');
}

// ---- tone: one colour across zooms (Esri's z11 mosaic vs its z13 photos)
{
  const grid = (plan, n, colour, holes = () => false) => {
    const rgba = new Uint8Array(n * n * 4);
    for (let i = 0; i < n * n; i++) {rgba.set(colour(i), i * 4);rgba[i * 4 + 3] = holes(i) ? 128 : 255;}
    return toneGridOf(plan, n, rgba);
  };
  // The square (z13, 4 x 4 tiles) inside the middle ring's window (z11, 4 x 4 tiles around it).
  const square = {z: 13, x0: 1000 * 256, y0: 2000 * 256, x1: 1004 * 256, y1: 2004 * 256};
  const ring = {z: 11, x0: 249 * 256, y0: 499 * 256, x1: 253 * 256, y1: 503 * 256};
  const fine = grid(square, 16, () => [118, 119, 106]), coarse = grid(ring, 16, i => i % 2 ? [70, 83, 41] : [58, 71, 33], i => i % 7 === 0);
  const t = toneOf(fine, coarse);
  assert(t && t[3] > 2 && t[3] < 4, `the dark mosaic is lifted (scale ${t?.[3]})`);
  // Applied to the mosaic's mean (linear light), the tone gives the photos' mean.
  const lin = v => {const c = v / 255;return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;};
  const s = toneSums(fine, coarse), n = s[6], srcMean = [3, 4, 5].map(c => s[c] / n);
  [118, 119, 106].forEach((v, c) => near(srcMean[c] * t[3] + t[c], lin(v), 1e-3, `channel ${c} matches`));
  assert(n > 0 && n < 16 * 16, 'only cells drawn in both (and inside the square) count');
  // The same colour needs nothing; no overlap or too little gives no tone; the scale is bounded.
  const same = toneOf(fine, grid(ring, 16, () => [118, 119, 106]));
  assert(same && Math.abs(same[3] - 1) < 1e-6 && same.slice(0, 3).every(v => Math.abs(v) < 1e-6), 'one colour: no change');
  assert.equal(toneOf(fine, grid({z: 11, x0: 0, y0: 0, x1: 1024, y1: 1024}, 16, () => [1, 2, 3])), null, 'no overlap');
  assert.equal(toneFit([1, 1, 1, 1, 1, 1, TONE.minCells - 1]), null, 'too few cells');
  assert.equal(toneOf(fine, grid(ring, 16, () => [1, 1, 1]))[3], TONE.max, 'scale bounded');
  // A chain: the reference's own tone carries on (the horizon matches the ring as the ring is shown).
  const t2 = toneOf(coarse, grid({z: 7, x0: 15 * 256, y0: 31 * 256, x1: 16 * 256, y1: 32 * 256}, 16, () => [64, 77, 37]), t);
  assert(t2 && Math.abs(t2[3] - t[3]) / t[3] < 0.2, `the horizon takes about the ring's tone (${t2?.[3]} vs ${t[3]})`);
  assert.deepEqual(NO_TONE, [0, 0, 0, 1]);
  console.log('PASS tone: the coarse mosaic is matched to the photos (mean colour, bounded scale), chains outward, none without overlap');
}

// ---- a tile's tone is read from a CPU canvas: a GPU canvas's read waits for the GPU's queued frames
{
  const reads = [];
  const canvas = (w2, h2) => {
    let options = null;
    return {width: w2, height: h2, getContext: (kind, o) => {options = o;return {clearRect() {}, drawImage() {}, fillRect() {},
      getImageData: (x, y, w3, h3) => {reads.push(options);return {data: new Uint8Array(w3 * h3 * 4).fill(255)};}};}};
  };
  const clip = new ImageryClipmap(T, {createCanvas: canvas, imageryFlushMs: 0});
  clip.configure([43.0008, -78.789, 180], {fetchTile: async () => ({width: 256, height: 256}), maxImageryZoom: 17});
  clip.update({eye: [0, 365, 2980], target: [0, 0, 0], ground: 0, fovDeg: 50, heightPx: 1266});
  for (let i = 0; i < 50 && (clip.queue.length || clip.running); i++) await new Promise(r => setTimeout(r, 5));
  assert(reads.length >= 64 && reads.every(o => o?.willReadFrequently === true), `every tile's tone read is from a willReadFrequently canvas (${reads.length})`);
  clip.dispose();
  console.log('PASS tone reads: from CPU canvases, never a GPU read-back per tile');
}

// ---- a ground texture's tone comes from its tiles as they arrive, never from reading the texture
// canvas back (a whole-texture GPU read-back: 0.8-1.6 s a texture with software WebGL on a phone)
{
  const made = [], reads = [], textureReads = [];
  const canvas = (w2, h2) => {
    const c = {width: w2, height: h2, options: null};
    c.getContext = (kind, o) => {c.options = o;return {clearRect() {}, fillRect() {}, set fillStyle(v) {},
      drawImage: src => {if (made.includes(src) && src.width > TONE.grid && w2 <= TONE.grid) textureReads.push([src.width, w2]);},
      getImageData: (x, y, w3, h3) => {reads.push([w2, c.options]);return {data: new Uint8Array(w3 * h3 * 4).fill(255)};}};};
    made.push(c);return c;
  };
  const t = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 129, () => 900)}, fetchTile: async () => ({width: 256, height: 256}), createCanvas: canvas, maxTiles: 4, nearMaxTiles: 4});
  await t.ready;
  assert.deepEqual(textureReads, [], 'no texture canvas is drawn into a tone canvas');
  assert(reads.length >= 2 && reads.every(([w, o]) => w === TONE.grid && o?.willReadFrequently === true), `tones read from the small CPU canvases only (${JSON.stringify(reads)})`);
  t.dispose();
  console.log('PASS ground tones: from each texture\'s tiles into a small CPU canvas, no texture read-back');
}

// ---- a view that goes away stops its ground's tile loads; a hidden page asks for no tile until it shows
{
  const asked = [], canvas = (w2, h2) => ({width: w2, height: h2, getContext: () => ({fillRect() {}, drawImage() {}, clearRect() {}, set fillStyle(v) {}, getImageData: (x, y, w, h) => ({data: new Uint8Array(w * h * 4)})})});
  const life = new AbortController();
  let open = null;const gate = () => open || new Promise(() => {});
  const fetchTile = async (z, x, y) => {asked.push(z);await new Promise(r => setTimeout(r, 2));return {width: 256, height: 256, close() {}};};
  const t = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 129, () => 900)}, fetchTile, createCanvas: canvas, signal: life.signal, gate});
  await new Promise(r => setTimeout(r, 30));
  assert.equal(asked.length, 0, 'hidden: no tile is asked for');
  open = Promise.resolve();
  // Shown: the waiting loads go on once the gate answers again (a new gate promise each tile).
  const t2 = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 129, () => 900)}, fetchTile, createCanvas: canvas, signal: life.signal, gate});
  for (let i = 0; i < 100 && asked.length < 6; i++) await new Promise(r => setTimeout(r, 2));
  assert(asked.length >= 6, `shown: tiles are asked for (${asked.length})`);
  life.abort();
  await new Promise(r => setTimeout(r, 20));
  const atAbort = asked.length;
  await new Promise(r => setTimeout(r, 60));
  assert(asked.length <= atAbort, `aborted: no more tiles (${atAbort} -> ${asked.length})`);
  const total = (await t2.ready).reduce((a, b) => a + b, 0);
  assert(total < 36 + 16 + 64, `the aborted ground stopped short (${total} tiles drawn)`);
  t.dispose();t2.dispose();
  // An already aborted signal loads nothing at all.
  asked.length = 0;
  const t3 = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 129, () => 900)}, fetchTile, createCanvas: canvas, signal: life.signal});
  await t3.ready;assert.equal(asked.length, 0, 'aborted before: no tile');t3.dispose();
  console.log('PASS ground tile loads wait while the page is hidden and stop when the view goes away');
}

// ---- a tile request that never answers holds no loader: given up, asked for again (the iOS stall)
{
  const asked = new Map();let hang = true;
  const canvas = (w2, h2) => ({width: w2, height: h2, getContext: () => ({clearRect() {}, drawImage() {}, fillRect() {}})});
  const clip = new ImageryClipmap(T, {createCanvas: canvas, imageryFlushMs: 0, tileRetryMs: 20, concurrency: 4});
  clip.configure([43.0008, -78.789, 180], {tileTimeoutMs: 30, maxImageryZoom: 17, fetchTile: (z, x, y) => {
    const k = `${z}/${x}/${y}`;asked.set(k, (asked.get(k) || 0) + 1);
    return hang ? new Promise(() => {}) : Promise.resolve({width: 256, height: 256, close() {}});
  }});
  clip.update({eye: [0, 365, 2980], target: [0, 0, 0], ground: 0, fovDeg: 50, heightPx: 1266});
  await new Promise(r => setTimeout(r, 120));
  assert(clip.info().every(l => l.drawn === 0) && clip.running <= 4, 'nothing drawn while the station does not answer');
  assert(asked.size > 4, `hung requests are given up and the queue moves on (${asked.size} tiles asked)`);
  hang = false;
  for (let i = 0; i < 200 && clip.info().some(l => l.drawn < 16); i++) await new Promise(r => setTimeout(r, 10));
  assert(clip.info().every(l => l.drawn === 16), `once it answers every level fills (${JSON.stringify(clip.info())})`);
  clip.dispose();
  // A ground texture asks again too; a tile the station does not have (null) is not asked again.
  const tries = new Map();
  const t = await loadTerrain(T, pad, {bundle: {heightmap: syntheticDoc(pad[0], pad[1], 12000, 33, () => pad[2])}, maxTriangles: 4000, tileTimeoutMs: 20, tileRetryMs: 5, imageryFlushMs: 0,
    createCanvas: canvas, fetchTile: (z, x, y) => {const k = `${z}/${x}/${y}`, n = (tries.get(k) || 0) + 1;tries.set(k, n);
      if (y % 2) return Promise.resolve(null);
      return n === 1 ? new Promise(() => {}) : Promise.resolve({width: 256, height: 256, close() {}});}});
  const drawnPerLayer = await t.ready;
  const even = [...tries].filter(([k]) => Number(k.split('/')[2]) % 2 === 0), odd = [...tries].filter(([k]) => Number(k.split('/')[2]) % 2 === 1);
  assert(even.every(([, n]) => n === 2) && odd.every(([, n]) => n === 1), 'a timed-out tile is asked once more; a missing one is not');
  assert(drawnPerLayer.some(n => n > 0), `the textures fill after the retry (${drawnPerLayer})`);
  t.dispose();
  console.log('PASS a tile request that never answers is given up and asked again; the levels and textures fill');
}

// ---- the finer DEM block follows the camera (nearBlockAt / setNear)
{
  const coarseDoc = syntheticDoc(pad[0], pad[1], 12000, 129, (e, n) => pad[2] + 30 * Math.sin(e / 700) + 20 * Math.cos(n / 500));
  const hmc = decodeHeightmap(coarseDoc), step = 12000 / 128;
  // A block centred 24 cells east and 16 cells south of the centre (on the grid, a quarter of the side).
  const [blat, blon] = localToGps(hmc.lat, hmc.lon, 24 * step, -16 * step);
  const nearDoc = syntheticDoc(blat, blon, 3000, 65, (e, n) => pad[2] + 50 + 3 * Math.sin(e / 60));
  assert.deepEqual(nearBlockAt(hmc, decodeHeightmap(nearDoc), 32), {r0: 48 + 16, c0: 48 + 24});
  assert.equal(nearBlockAt(hmc, decodeHeightmap(syntheticDoc(blat + 0.0003, blon, 3000, 65, () => 0)), 32), null, 'off the grid');
  assert.equal(nearBlockAt(hmc, decodeHeightmap(syntheticDoc(blat, blon, 2000, 65, () => 0)), 32), null, 'another size');
  const clip = new ImageryClipmap(T, {createCanvas: (w2, h2) => ({width: w2, height: h2, getContext: () => ({clearRect() {}, drawImage() {}, fillRect() {}})})});
  clip.configure(pad, {fetchTile: async () => null});
  const t = await loadTerrain(T, pad, {bundle: {heightmap: coarseDoc}, fetchTile: async () => null, clipmap: clip, createCanvas: (w2, h2) => ({width: w2, height: h2, getContext: () => ({fillRect() {}, drawImage() {}, clearRect() {}})})});
  assert(t.group.userData.clipmap && t.group.userData.near === null && t.imagery.length === 1, 'with a clipmap: no near texture, one ground texture');
  const nearMesh = t.group.getObjectByName('terrain-near'), farMesh = t.group.getObjectByName('terrain-far');
  assert(nearMesh.material === farMesh.material && nearMesh.material.userData.gsClip && t.group.getObjectByName('terrain-far-mid').material.userData.gsClip, 'ground materials carry the clipmap');
  const want = t.nearCentreFor(24 * step, 16 * step);
  assert.deepEqual(want.block, [64, 72]);near(want.gps[0], blat, 2e-6);near(want.gps[1], blon, 2e-6);
  assert(t.setNear(nearDoc), 'the block is taken');
  assert.deepEqual(t.group.userData.near.block, [64, 72]);
  // Inside the block the finer heights (50 m up), outside the coarse ones; the edge on the coarse surface.
  near(t.heightAt(24 * step, 16 * step) - (pad[2] + 50 - pad[2]), 0, 3.5, 'finer heights inside');
  const coarse = terrainGrid(pad, hmc);near(t.heightAt(-3000, -3000), coarse.heightAt(-3000, -3000), 1e-6, 'coarse outside');
  const p = nearMesh.geometry.getAttribute('position');let worst = 0;
  for (let k = 0; k < 65; k++) {const i = k;worst = Math.max(worst, Math.abs(p.getY(i) - coarse.sampleGrid(p.getX(i), p.getZ(i)).y));}
  assert(worst < 0.05, `the block's north edge is on the coarse surface (worst ${worst})`);
  assert.equal(farMesh.geometry.getIndex().count, (128 * 128 - 32 * 32) * 6, 'the coarse mesh leaves out exactly the block');
  assert.equal(t.setNear(syntheticDoc(blat + 0.0003, blon, 3000, 65, () => 0)), false, 'a heightmap off the grid is refused');
  t.dispose();clip.dispose();
  console.log('PASS the finer DEM block moves to where the camera is, stitched to the coarse grid');
}

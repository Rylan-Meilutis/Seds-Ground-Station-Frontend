// buildings.js: gs26-bldg-v1 and -v2 tile decode (synthetic and the backend contract fixtures),
// reply validation, tile framing, appearance (facade, tint, roof) choice, the facade texture
// array, textured geometry (walls, gables, flat and pitched roofs) on the terrain, the imagery
// roof transforms and the layer's LOD/culling.
//   node tests/buildings.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as T from '../station_ui/rendering/three/three.module.js';
import {decodeBuildingsTile, decodeBuildingsDoc, tileToGps, tileFrame, buildTileGeometry, BuildingsLayer, BUILDINGS_DEFAULTS, BUILDINGS_ENCODING,
  buildingStyle, facadePixels, FACADES, FACADE_SIZE, KINDS, WALL_MATERIALS, ROOF_MATERIALS, ROOF_SHAPES, pitchedRoof, STOREY_M, roofHeightAt, insideRing} from '../station_ui/rendering/three/buildings.js';
import {markerStandHeight} from '../station_ui/rendering/three/map-3d.js';
import {gpsToLocal} from '../station_ui/rendering/three/replay-scene.js';
import {imageryPlan, planUv, planTransform, localToGps} from '../station_ui/rendering/three/terrain.js';

const fixture = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/${name}.json`, import.meta.url), 'utf8'));

/**
 * Encodes a tile like the station: buildings = [{top, base, ring: [[x, y], ...], look?}] in tile
 * units; with any `look` ({kind, levels, roofLevels, wall, roof, shape, wallColour, roofColour}
 * as names and [r, g, b]) it is a v2 tile.
 */
export function encodeTile(buildings) {
  const v2 = buildings.some(b => b.look);
  const out = [0x47, 0x53, 0x42, v2 ? 0x32 : 0x31], varint = v => {while (v >= 0x80) {out.push((v & 0x7f) | 0x80); v = Math.floor(v / 128);} out.push(v);};
  const zig = v => (v < 0 ? -2 * v - 1 : 2 * v);
  varint(buildings.length);
  for (const b of buildings) {
    varint(Math.round(b.top * 10)); varint(Math.round(b.base * 10)); varint(b.ring.length);
    let px = 0, py = 0;
    for (const [x, y] of b.ring) {varint(zig(x - px)); varint(zig(y - py)); px = x; py = y;}
  }
  if (v2) for (const b of buildings) {
    const l = b.look || {}, fields = [KINDS.indexOf(l.kind || ''), l.levels || 0, l.roofLevels || 0, WALL_MATERIALS.indexOf(l.wall || ''),
      ROOF_MATERIALS.indexOf(l.roof || ''), ROOF_SHAPES.indexOf(l.shape || '')];
    let flags = 0;fields.forEach((v, i) => {if (v > 0) flags |= 1 << i;});
    if (l.wallColour) flags |= 64;if (l.roofColour) flags |= 128;
    out.push(flags, ...fields.filter(v => v > 0), ...(l.wallColour || []), ...(l.roofColour || []));
  }
  return new Uint8Array(out);
}

// ---- tile decode (v1 as before; v2 adds one appearance record per building)
const square = (x, y, s) => [[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
const bytes = encodeTile([{top: 12.3, base: 0, ring: square(100, 100, 200)}, {top: 40, base: 15, ring: [[-20, 4000], [300, 4100], [10, 4300]]}]);
const tile = decodeBuildingsTile(bytes);
assert.equal(tile.length, 2);
assert.equal(tile[0].height_m, 12.3);
assert.equal(tile[0].look, null, 'a v1 tile has no appearance');
assert.deepEqual([...tile[0].ring], [100, 100, 300, 100, 300, 300, 100, 300]);
assert.deepEqual([tile[1].height_m, tile[1].min_height_m], [40, 15]);
assert.deepEqual([...tile[1].ring.slice(0, 2)], [-20, 4000], 'points straddling the tile edge keep their sign');
assert.equal(decodeBuildingsTile(bytes.slice(0, bytes.length - 1)), null, 'truncated');
assert.equal(decodeBuildingsTile(new Uint8Array([...bytes, 0])), null, 'trailing bytes');
assert.equal(decodeBuildingsTile(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0])), null, 'not a buildings tile');
const styledBytes = encodeTile([
  {top: 9, base: 0, ring: square(100, 100, 60), look: {kind: 'house', wall: 'brick', roof: 'tiles', shape: 'gabled', roofLevels: 1, roofColour: [139, 58, 42]}},
  {top: 30, base: 0, ring: square(600, 600, 300), look: {kind: 'commercial', levels: 8, wall: 'glass', wallColour: [120, 150, 170]}},
  {top: 6, base: 0, ring: square(2000, 2000, 80)},
]);
const styled = decodeBuildingsTile(styledBytes);
assert.deepEqual(styled[0].look, {kind: 'house', levels: 0, roofLevels: 1, wall: 'brick', roof: 'tiles', shape: 'gabled', wallColour: null, roofColour: [139, 58, 42]});
assert.deepEqual([styled[1].look.kind, styled[1].look.levels, styled[1].look.wall, styled[1].look.wallColour], ['commercial', 8, 'glass', [120, 150, 170]]);
assert.deepEqual(styled[2].look, {kind: '', levels: 0, roofLevels: 0, wall: '', roof: '', shape: '', wallColour: null, roofColour: null}, 'an untagged building in a v2 tile');
assert.equal(decodeBuildingsTile(styledBytes.slice(0, styledBytes.length - 1)), null, 'a truncated appearance record');
console.log('PASS gs26-bldg-v1 and -v2 tiles decode and reject damage');

// ---- the station's replies (backend contract fixtures) and validation
assert.equal(BUILDINGS_ENCODING, 'gs26-bldg-v2', 'the app asks for appearance');
const area = fixture('buildings/area');
const doc = decodeBuildingsDoc(area);
assert.equal(doc.z, 15);assert.equal(doc.extent, 4096);
assert.equal(doc.count, area.buildings);
assert.equal(doc.styled, 0, 'v1: nothing styled');
assert.equal(doc.tiles.length, area.tiles.length);
assert.match(doc.attribution, /OpenStreetMap contributors/);
const areaV2 = fixture('buildings/area-v2');
const doc2 = decodeBuildingsDoc(areaV2);
assert.equal(doc2.count, areaV2.buildings);
assert.equal(doc2.styled, areaV2.buildings, 'every tile of the v2 fixture carries appearance');
assert.deepEqual(doc2.tiles[0].buildings.map(b => [b.look.kind, b.look.wall]), [['house', 'brick'], ['commercial', 'glass']]);
assert.deepEqual(doc2.tiles[0].buildings.map(b => b.ring), doc.tiles[0].buildings.map(b => b.ring), 'v2 geometry is the v1 geometry');
// A v2 reply may hold v1 tiles (chunks downloaded before appearance existed).
const mixed = decodeBuildingsDoc({...areaV2, tiles: [areaV2.tiles[0], area.tiles[1]]});
assert.equal(mixed.tiles.length, 2);assert.equal(mixed.styled, areaV2.tiles[0].count);
assert.equal(decodeBuildingsDoc(fixture('buildings/area-unavailable')), null, 'no bundle on the station: nothing to draw');
assert.equal(decodeBuildingsDoc({...area, version: 2}), null);
assert.equal(decodeBuildingsDoc({...area, encoding: 'other'}), null);
assert.equal(decodeBuildingsDoc('not json'), null);
const damaged = decodeBuildingsDoc({...area, tiles: [{x: 1, y: 2, data: 'AAAA'}, ...area.tiles]});
assert.equal(damaged.tiles.length, area.tiles.length, 'a damaged tile is skipped, the rest drawn');
console.log('PASS the station reply decodes (v1, v2 and mixed); unavailable and malformed replies draw nothing');

// ---- tile frame: tile units to scene metres around an origin
const origin = [42.7004, -77.1941, 250];
const [tx, ty] = area.tiles.map(t => [t.x, t.y])[0];
const toLocal = (lat, lon) => gpsToLocal([lat, lon, origin[2]], origin);
const frame = tileFrame(15, tx, ty, 4096, toLocal);
const [nwLat, nwLon] = tileToGps(15, tx, ty), [seLat, seLon] = tileToGps(15, tx + 1, ty + 1);
assert(nwLat > seLat && nwLon < seLon, 'tile y grows southward');
const nw = toLocal(nwLat, nwLon), se = toLocal(seLat, seLon);
assert.deepEqual(frame.map(0, 0).map(v => Math.round(v * 1000)), [nw[0], nw[2]].map(v => Math.round(v * 1000)));
assert.deepEqual(frame.map(4096, 4096).map(v => Math.round(v * 1000)), [se[0], se[2]].map(v => Math.round(v * 1000)));
const width = se[0] - nw[0], depth = se[2] - nw[2];
assert(width > 850 && width < 950 && depth > 850 && depth < 950, `a z15 tile here is ~0.9 km (${width} x ${depth})`);
assert(frame.radius > 600 && frame.radius < 700);
console.log('PASS tile units map onto scene metres (east +X, south +Z)');

// ---- appearance: tags win, else the type, else the size
const look = (l) => ({height_m: 9, min_height_m: 0, ring: new Int32Array(8), look: {kind: '', levels: 0, roofLevels: 0, wall: '', roof: '', shape: '', wallColour: null, roofColour: null, ...l}});
let st = buildingStyle(look({kind: 'house', wall: 'stone', roof: 'slate', wallColour: [10, 20, 30]}), 120, 4, 1);
assert.deepEqual([st.wall, st.wallTint, st.roof, st.shape], ['stone', [10, 20, 30], 'roof-slate', 'gabled'], 'tagged material and colour; a small four-cornered house is pitched');
st = buildingStyle(look({kind: 'industrial'}), 5000, 4, 1);
assert(['shed', 'metal', 'concrete'].includes(st.wall) && st.shape === 'flat' && st.roof === 'roof-flat');
assert.equal(buildingStyle(look({kind: 'greenhouse'}), 300, 4, 1).wall, 'glass');
assert.equal(buildingStyle(look({kind: 'farm', wall: 'wood'}), 300, 4, 1).wall, 'barn', 'a wooden farm building has boards, not windows');
assert.equal(buildingStyle(look({shape: 'hipped', roof: 'metal'}), 900, 6, 1).roof, 'roof-metal');
const tall = buildingStyle({height_m: 60, min_height_m: 0, ring: new Int32Array(8), look: null}, 900, 4, 3);
assert(['glass', 'concrete'].includes(tall.wall) && tall.shape === 'flat', 'an untagged tower: glass or concrete');
assert(['wood', 'plaster', 'brick'].includes(buildingStyle({height_m: 7, min_height_m: 0, ring: new Int32Array(8), look: null}, 120, 4, 5).wall), 'an untagged small building reads as a house');
const picks = new Set(Array.from({length: 40}, (_, i) => buildingStyle({height_m: 7, min_height_m: 0, ring: new Int32Array(8), look: null}, 120, 4, i).wall));
assert(picks.size >= 2, 'neighbours differ');
assert.equal(buildingStyle({height_m: 7, min_height_m: 0, look: null}, 120, 4, 9).wall, buildingStyle({height_m: 7, min_height_m: 0, look: null}, 120, 4, 9).wall, 'steady per building');
console.log('PASS appearance: tags, then type, then size; steady and varied');

// ---- the facade texture array: windows on windowed facades only, untinted glass
const px = facadePixels(FACADE_SIZE), layerOf = name => FACADES.indexOf(name), S = FACADE_SIZE;
// Window glass: untinted (alpha 0) and dark. (Brick mortar is untinted too, but light.)
const alphaZero = name => {let n = 0; const base = layerOf(name) * S * S * 4; for (let i = 0; i < S * S; i++) if (px[base + i * 4 + 3] === 0 && px[base + i * 4] < 130) n++; return n / (S * S);};
assert.equal(px.length, FACADES.length * S * S * 4);
for (const name of ['plaster', 'brick', 'wood', 'stone', 'concrete', 'metal']) assert(alphaZero(name) > 0.08, `${name} has windows (${alphaZero(name).toFixed(2)})`);
for (const name of ['plain', 'shed', 'barn', 'roof-asphalt', 'roof-tiles', 'roof-flat']) assert.equal(alphaZero(name), 0, `${name} has no windows`);
assert(alphaZero('concrete') > alphaZero('brick'), 'office concrete has wider windows than brick');
assert.deepEqual(facadePixels(FACADE_SIZE).slice(0, 4096), px.slice(0, 4096), 'generated the same every time');
console.log('PASS facade texture array: windowed facades, plain sheds and roofs, deterministic');

// ---- pitched roofs
const rect = [[0, 0], [0, 6], [10, 6], [10, 0]];
const gabled = pitchedRoof(rect, 5, 8, 'gabled');
assert.equal(gabled.faces.length, 2);assert.equal(gabled.gables.length, 2);
assert(gabled.faces.every(f => Math.max(...f.map(p => p[1])) === 8 && Math.min(...f.map(p => p[1])) === 5), 'eave to ridge');
const ridge = gabled.faces[0].filter(p => p[1] === 8);
assert(ridge.every(p => p[0] === 0 || p[0] === 10) && ridge.every(p => p[2] === 3), 'the ridge runs along the long side, centred');
const hipped = pitchedRoof(rect, 5, 8, 'hipped');
assert.equal(hipped.faces.length, 4);assert.equal(hipped.gables.length, 0);
const pyramid = pitchedRoof([[0, 0], [0, 6], [5, 9], [10, 6], [10, 0]], 5, 8, 'pyramidal');
assert.equal(pyramid.faces.length, 5);
assert.equal(pitchedRoof([[0, 0], [0, 6], [3, 3], [10, 6], [10, 0]], 5, 8, 'gabled'), null, 'a concave footprint keeps a flat roof');
assert.equal(pitchedRoof(rect, 5, 8, 'skillion'), null);
console.log('PASS gabled, hipped and pyramidal roofs over fitting footprints');

// ---- geometry: one mesh, base on the lowest ground, textured walls and roofs
const slope = (x, z) => 100 + x * 0.1;
const g = buildTileGeometry(T, tile, frame, slope);
assert.equal(g.userData.buildings, 2);
assert.deepEqual(g.groups, [], 'one material, one draw call per tile');
for (const name of ['position', 'normal', 'uv', 'tint', 'look']) assert(g.getAttribute(name), `${name} attribute`);
assert.equal(g.getAttribute('color'), undefined, 'lit by the scene, not baked');
const pos = g.getAttribute('position'), nor = g.getAttribute('normal'), uv = g.getAttribute('uv'), lk = g.getAttribute('look');
const ring0 = [[100, 100], [300, 100], [300, 300], [100, 300]].map(q => frame.map(...q));
const ground = Math.min(...ring0.map(p => slope(p[0], p[1])));
const ys = Array.from({length: 16}, (_, i) => pos.getY(i));
assert(Math.abs(Math.min(...ys) - (ground - 0.5)) < 1e-3, 'walls start just under the lowest ground');
const cx = ring0.reduce((a, p) => a + p[0] / 4, 0), cz = ring0.reduce((a, p) => a + p[1] / 4, 0);
for (let w = 0; w < 4; w++) {
  const i = w * 4, mx = (pos.getX(i) + pos.getX(i + 1)) / 2, mz = (pos.getZ(i) + pos.getZ(i + 1)) / 2;
  assert(nor.getX(i) * (mx - cx) + nor.getZ(i) * (mz - cz) > 0, `wall ${w} faces outward`);
  assert.equal(nor.getY(i), 0);assert.equal(lk.getY(i), 0, 'walls are not roofs');
}
// Window rows: one per storey (12.3 m and no level tag: about STOREY_M each), whole bays across.
const wallTop = Math.max(...ys), storeys = Math.round((wallTop - ground) / STOREY_M);
assert(Math.abs(uv.getY(2) - storeys) < 1e-6, `v counts storeys at the top (${uv.getY(2)} vs ${storeys})`);
assert(Number.isInteger(Math.round(uv.getX(1) * 1e6) / 1e6) && uv.getX(1) >= 1, 'u counts whole window bays');
const roofVerts = Array.from({length: pos.count}, (_, i) => i).filter(i => lk.getY(i) === 1);
assert(roofVerts.length >= 4 && roofVerts.every(i => nor.getY(i) > 0), 'roofs face up and take the imagery');
assert(Math.abs(Math.max(...roofVerts.filter(i => i < 20).map(i => pos.getY(i))) - (ground + 12.3)) < 1e-3, 'roof at ground + height');
// Triangles face their normals (lighting is right on both sides of a DoubleSide material).
const idx = g.getIndex();
for (let t = 0; t < idx.count; t += 3) {
  const [a, b, c] = [idx.getX(t), idx.getX(t + 1), idx.getX(t + 2)], P = i => new T.Vector3(pos.getX(i), pos.getY(i), pos.getZ(i));
  const n = P(b).sub(P(a)).cross(P(c).sub(P(a)));
  if (n.length() < 1e-9) continue;
  assert(n.dot(new T.Vector3(nor.getX(a), nor.getY(a), nor.getZ(a))) > 0, `triangle ${t / 3} is wound towards its normal`);
}
const partYs = Array.from({length: 12}, (_, i) => pos.getY(16 + 4 + i));
const partGround = Math.min(...[[-20, 4000], [300, 4100], [10, 4300]].map(q => slope(...frame.map(...q))));
assert(Math.abs(Math.min(...partYs) - (partGround + 15)) < 1e-3 && Math.abs(Math.max(...partYs) - (partGround + 40)) < 1e-3, 'a part spans min_height..height above its ground');
assert.equal(buildTileGeometry(T, [], frame, slope), null);
assert.equal(buildTileGeometry(T, tile, frame, () => NaN), null, 'no terrain height: nothing placed');
// A tagged gabled house gets a pitched roof and gable ends; the tinted glass office a flat one.
const sg = buildTileGeometry(T, styled, frame, () => 100);
assert.equal(sg.userData.pitched, 1);assert.equal(sg.userData.styled, 3);
const sl = sg.getAttribute('look'), sp = sg.getAttribute('position'), st2 = sg.getAttribute('tint');
const layers = new Set(Array.from({length: sl.count}, (_, i) => FACADES[sl.getX(i)]));
for (const name of ['brick', 'glass', 'roof-tiles']) assert(layers.has(name), `${name} drawn`);
const glassAt = Array.from({length: sl.count}, (_, i) => i).find(i => FACADES[sl.getX(i)] === 'glass');
assert(st2.getZ(glassAt) > st2.getX(glassAt), 'the glass office is tinted with its (blue-grey) colour');
const houseTop = Math.max(...Array.from({length: 16 + 6 + 8}, (_, i) => sp.getY(i))); // 4 walls, 2 gables, 2 roof planes
assert(Math.abs(houseTop - 109) < 1e-3, 'the gabled ridge is at the building height');
console.log('PASS textured footprints stand on the terrain with outward walls and pitched roofs');

// ---- imagery on roofs: local x/z to the texture's uv, as the terrain maps it
const plan = imageryPlan(origin[0], origin[1], 3000, {maxImageryZoom: 17});
const xf = planTransform(plan, origin);
for (const [e, n] of [[0, 0], [700, -400], [-1200, 1300]]) {
  const [lat, lon] = localToGps(origin[0], origin[1], e, n), l = gpsToLocal([lat, lon, origin[2]], origin), want = planUv(plan, [[lat, lon]]);
  const u = xf[0] * l[0] + xf[1] * l[2] + xf[2], v = xf[3] * l[0] + xf[4] * l[2] + xf[5];
  const metres = Math.hypot((u - want[0]) * 3000, (v - want[1]) * 3000);
  assert(metres < 0.5, `roof imagery lands within half a metre (${metres.toFixed(3)} m at ${e}, ${n})`);
}
console.log('PASS roof imagery transform matches the terrain texture');

// ---- the layer: lazy builds near the view, LOD radius, hidden far out or when switched off
const many = {...area, tiles: []};
for (let dx = -4; dx <= 4; dx++) for (let dy = -4; dy <= 4; dy++) many.tiles.push({x: tx + dx, y: ty + dy, count: 1, data: Buffer.from(encodeTile([{top: 9, base: 0, ring: square(1000, 1000, 300)}])).toString('base64')});
const layer = new BuildingsLayer(T, {lowPower: true});
assert.equal(layer.material, null, 'no texture work before a building is built');
const stats = layer.setData(many, toLocal, () => 250);
assert.equal(stats.tiles, 81);
const centre = new T.Vector3(...[0, 0, 0]);
let rounds = 0;while (layer.update(centre, 1500) && rounds < 50) rounds++;
assert(layer.group.visible);
assert(layer.material && layer.facades?.isDataArrayTexture, 'one facade texture array, made with the first building');
assert(layer.group.children.every(m => !m.isMesh || m.material === layer.material), 'every tile shares the one material');
assert(layer.stats.built > 0 && layer.stats.built < 81, `only tiles near the view are built (${layer.stats.built})`);
assert(rounds >= 1, 'builds are spread over frames');
// Imagery: off until the terrain's texture is drawn, then on with its transform.
const u = layer.material.userData.uniforms, slot = {xf: [1, 0, 0.5, 0, 1, 0.5], texture: null, attached: false};
layer.setImagery([slot]);assert.equal(u.imageryOn.value.x, 0);
slot.texture = new T.Texture();slot.attached = true;layer.update(centre, 1500);
assert.equal(u.imageryOn.value.x, 1);assert.equal(u.imageryNear.value, slot.texture);assert.equal(u.nearXf.value.elements[6], 0.5, 'column-major: the u offset');
assert.equal(layer.stats.imagery, 1);assert.equal(u.nearWrap.value.z, 0, 'a ground texture: read as is');
// A clipmap level's texture wraps (rows top-down): the roof reads it at the level's offset.
layer.setImagery([{...slot, wrap: [0.25, 0.75]}]);assert.deepEqual(u.nearWrap.value.toArray(), [0.25, 0.75, 1]);
layer.setImagery(null);assert.equal(u.imageryOn.value.x, 0);
const builtNear = layer.stats.built;
layer.update(centre, 1e6);assert.equal(layer.group.visible, false, 'hidden when zoomed far out');
layer.update(centre, 1500);assert(layer.group.visible);
layer.setEnabled(false);layer.update(centre, 1500);assert.equal(layer.group.visible, false, 'the switch hides them');
layer.setEnabled(true);
// Panning far away frees the distant meshes.
for (let i = 0; i < 50 && layer.update(new T.Vector3(20000, 0, 20000), 1500); i++);
assert(layer.stats.built < builtNear, 'far tiles are freed');
assert(BUILDINGS_DEFAULTS.lowPowerShowWithin_m < BUILDINGS_DEFAULTS.showWithin_m && BUILDINGS_DEFAULTS.lowPowerMaxBuildings < BUILDINGS_DEFAULTS.maxBuildings);
layer.setData(null, toLocal, () => 0);assert.equal(layer.stats.tiles, 0);assert.equal(layer.update(centre, 100), false);
layer.dispose();assert.equal(layer.material, null);
console.log('PASS layer builds lazily near the view, shares one material, hides far out and frees distant tiles');

// ---- markers stand on roofs: roofHeightAt / BuildingsLayer.roofAt (map-3d.js markerStandHeight)
{
  const sloped = (x, z) => 200 + x * 0.05; // terrain rising east
  // A flat 12 m block and a small gabled house (four corners, house-sized, tagged gabled).
  const tileBytes = encodeTile([{top: 12, base: 0, ring: square(1000, 1000, 600)}, {top: 9, base: 0, ring: square(2500, 2500, 120), look: {kind: 'house', shape: 'gabled'}}]);
  const blocks = decodeBuildingsTile(tileBytes), map = frame.map;
  const centreOf = (x0, s) => map(x0 + s / 2, x0 + s / 2);
  const [bx, bz] = centreOf(1000, 600), corners = square(1000, 1000, 600).map(([x, y]) => map(x, y));
  const lowest = Math.min(...corners.map(([x, z]) => sloped(x, z)));
  const flat = roofHeightAt(blocks, frame, sloped, bx, bz, 0);
  assert(Math.abs(flat - (lowest + 12)) < 1e-9, `a flat roof is 12 m over the footprint's lowest ground (${flat} vs ${lowest + 12})`);
  const [hx, hz] = centreOf(2500, 120), houseLowest = Math.min(...square(2500, 2500, 120).map(([x, y]) => sloped(...map(x, y))));
  const eave = roofHeightAt(blocks, frame, sloped, hx, hz, 0);
  assert(eave < houseLowest + 9 && eave >= houseLowest + 2 - 1e-9, `a pitched roof gives its eave, never above the roof (${eave - houseLowest} m over the ground)`);
  assert.equal(roofHeightAt(blocks, frame, sloped, ...map(200, 200), 0), null, 'open ground: no roof');
  assert(insideRing([[0, 0], [10, 0], [10, 10], [0, 10]], 5, 5) && !insideRing([[0, 0], [10, 0], [10, 10], [0, 10]], 15, 5));
  // The layer finds the roof through its tiles, keeps it per point and says whether it is drawn.
  const layer = new BuildingsLayer(T, {});
  const tileDoc = {available: true, format: 'gs26.buildings', version: 1, encoding: 'gs26-bldg-v2-base64', tile_zoom: 15, extent: 4096, tiles: [{x: tx, y: ty, data: Buffer.from(tileBytes).toString('base64')}]};
  layer.setData(tileDoc, toLocal, sloped);
  const roof = layer.roofAt(bx, bz);
  assert(roof && Math.abs(roof.height - flat) < 1e-9 && layer.roofAt(bx, bz) === roof, 'roofAt: the drawn roof, cached');
  assert.equal(layer.roofAt(...map(200, 200)), null);
  assert.equal(layer.roofShown(roof), false, 'not drawn until its tile is built');
  layer.update(new T.Vector3(bx, 0, bz), 1500);
  assert.equal(layer.roofShown(roof), true, 'drawn once its tile is built near the view');
  layer.setEnabled(false);assert.equal(layer.roofShown(roof), false, 'buildings off: no roof to stand on');
  // The stand height: the roof when drawn and above the ground, else the ground; never a GPS height.
  const ground = sloped(bx, bz);
  assert.equal(markerStandHeight(ground, roof.height), roof.height);
  assert.equal(markerStandHeight(ground, null), ground);
  assert.equal(markerStandHeight(ground, ground - 3), ground, 'a roof under the ground (bad data) does not bury the marker');
  layer.dispose();
  console.log('PASS station markers stand on the ground or on the roof of the building drawn under them');
}

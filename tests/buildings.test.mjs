// buildings.js: gs26-bldg-v1 tile decode (synthetic and the backend contract fixture), reply
// validation, tile framing, extruded geometry on the terrain and the layer's LOD/culling.
//   node tests/buildings.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as T from '../station_ui/rendering/three/three.module.js';
import {decodeBuildingsTile, decodeBuildingsDoc, tileToGps, tileFrame, buildTileGeometry, BuildingsLayer, BUILDINGS_DEFAULTS, wallShade, WALL_AMBIENT} from '../station_ui/rendering/three/buildings.js';
import {gpsToLocal} from '../station_ui/rendering/three/replay-scene.js';

const fixture = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/${name}.json`, import.meta.url), 'utf8'));

/** Encodes a tile like the station: buildings = [{top, base, ring: [[x, y], ...]}] in tile units. */
export function encodeTile(buildings) {
  const out = [0x47, 0x53, 0x42, 0x31], varint = v => {while (v >= 0x80) {out.push((v & 0x7f) | 0x80); v = Math.floor(v / 128);} out.push(v);};
  const zig = v => (v < 0 ? -2 * v - 1 : 2 * v);
  varint(buildings.length);
  for (const b of buildings) {
    varint(Math.round(b.top * 10)); varint(Math.round(b.base * 10)); varint(b.ring.length);
    let px = 0, py = 0;
    for (const [x, y] of b.ring) {varint(zig(x - px)); varint(zig(y - py)); px = x; py = y;}
  }
  return new Uint8Array(out);
}

// ---- tile decode
const square = (x, y, s) => [[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
const bytes = encodeTile([{top: 12.3, base: 0, ring: square(100, 100, 200)}, {top: 40, base: 15, ring: [[-20, 4000], [300, 4100], [10, 4300]]}]);
const tile = decodeBuildingsTile(bytes);
assert.equal(tile.length, 2);
assert.equal(tile[0].height_m, 12.3);
assert.deepEqual([...tile[0].ring], [100, 100, 300, 100, 300, 300, 100, 300]);
assert.deepEqual([tile[1].height_m, tile[1].min_height_m], [40, 15]);
assert.deepEqual([...tile[1].ring.slice(0, 2)], [-20, 4000], 'points straddling the tile edge keep their sign');
assert.equal(decodeBuildingsTile(bytes.slice(0, bytes.length - 1)), null, 'truncated');
assert.equal(decodeBuildingsTile(new Uint8Array([...bytes, 0])), null, 'trailing bytes');
assert.equal(decodeBuildingsTile(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0])), null, 'not a buildings tile');
console.log('PASS gs26-bldg-v1 tiles decode and reject damage');

// ---- the station's reply (backend contract fixture) and validation
const area = fixture('buildings/area');
const doc = decodeBuildingsDoc(area);
assert.equal(doc.z, 15);assert.equal(doc.extent, 4096);
assert.equal(doc.count, area.buildings);
assert.equal(doc.tiles.length, area.tiles.length);
assert.match(doc.attribution, /OpenStreetMap contributors/);
assert.equal(decodeBuildingsDoc(fixture('buildings/area-unavailable')), null, 'no bundle on the station: nothing to draw');
assert.equal(decodeBuildingsDoc({...area, version: 2}), null);
assert.equal(decodeBuildingsDoc({...area, encoding: 'other'}), null);
assert.equal(decodeBuildingsDoc('not json'), null);
const damaged = decodeBuildingsDoc({...area, tiles: [{x: 1, y: 2, data: 'AAAA'}, ...area.tiles]});
assert.equal(damaged.tiles.length, area.tiles.length, 'a damaged tile is skipped, the rest drawn');
console.log('PASS the station reply decodes; unavailable and malformed replies draw nothing');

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

// ---- geometry: base on the lowest ground under the footprint, flat shaded rings
const slope = (x, z) => 100 + x * 0.1;
const g = buildTileGeometry(T, tile, frame, slope);
assert.equal(g.userData.buildings, 2);
assert.equal(g.userData.vertices, (4 * 4 + 4) + (3 * 4 + 3), 'a quad per wall (own shade) and a roof ring per building');
assert.equal(g.getAttribute('normal'), undefined, 'unlit: no stored normals');
assert.deepEqual(g.groups.map(x => x.materialIndex), [0, 1]);
assert.equal(g.groups[0].count, 6 * (4 + 3), 'two wall triangles per edge');
assert.equal(g.groups[1].count, 3 * (2 + 1), 'roofs triangulated');
const pos = g.getAttribute('position'), colour = g.getAttribute('color');
const first = [0, 1, 2, 3].map(i => frame.map(...[[100, 100], [300, 100], [300, 300], [100, 300]][i]));
const ground = Math.min(...first.map(p => slope(p[0], p[1])));
const ys = Array.from({length: 20}, (_, i) => pos.getY(i));
assert(Math.abs(Math.min(...ys) - (ground - 0.5)) < 1e-3, 'walls start just under the lowest ground');
assert(Math.abs(Math.max(...ys) - (ground + 12.3)) < 1e-3, 'roof at ground + height');
// Shading: walls lighter than roofs, walls facing the sun lighter than the others, feet darker.
const lumAt = i => 0.2126 * colour.getX(i) + 0.7152 * colour.getY(i) + 0.0722 * colour.getZ(i);
const wallTops = [0, 1, 2, 3].map(k => lumAt(k * 4 + 2)), roofLum = lumAt(16);
assert(Math.min(...wallTops) > roofLum * 1.8, `walls (${wallTops.map(v => v.toFixed(2))}) read lighter than roofs (${roofLum.toFixed(2)})`);
assert(Math.max(...wallTops) - Math.min(...wallTops) > 0.12, 'wall faces differ by their direction to the sun');
assert(lumAt(0) < lumAt(2), 'a wall darkens towards its foot');
assert(wallShade(-0.6, 0.8) === 1 && wallShade(0.6, -0.8) === WALL_AMBIENT, 'lit face full, shaded face ambient');
const partYs = Array.from({length: 15}, (_, i) => pos.getY(20 + i));
const partGround = Math.min(...[[-20, 4000], [300, 4100], [10, 4300]].map(q => slope(...frame.map(...q))));
assert(Math.abs(Math.min(...partYs) - (partGround + 15)) < 1e-3 && Math.abs(Math.max(...partYs) - (partGround + 40)) < 1e-3, 'a part spans min_height..height above its ground');
assert.equal(buildTileGeometry(T, [], frame, slope), null);
assert.equal(buildTileGeometry(T, tile, frame, () => NaN), null, 'no terrain height: nothing placed');
console.log('PASS extruded footprints stand on the terrain');

// ---- the layer: lazy builds near the view, LOD radius, hidden far out or when switched off
const many = {...area, tiles: []};
for (let dx = -4; dx <= 4; dx++) for (let dy = -4; dy <= 4; dy++) many.tiles.push({x: tx + dx, y: ty + dy, count: 1, data: Buffer.from(encodeTile([{top: 9, base: 0, ring: square(1000, 1000, 300)}])).toString('base64')});
const layer = new BuildingsLayer(T, {lowPower: true});
const stats = layer.setData(many, toLocal, () => 250);
assert.equal(stats.tiles, 81);
const centre = new T.Vector3(...[0, 0, 0]);
let rounds = 0;while (layer.update(centre, 1500) && rounds < 50) rounds++;
assert(layer.group.visible);
assert(layer.stats.built > 0 && layer.stats.built < 81, `only tiles near the view are built (${layer.stats.built})`);
assert(rounds >= 1, 'builds are spread over frames');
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
layer.dispose();
console.log('PASS layer builds lazily near the view, hides far out and frees distant tiles');

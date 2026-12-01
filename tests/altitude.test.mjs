// Marker heights for the 3D map (station_ui/rendering/three/terrain.js): the EGM96 geoid grid,
// ellipsoid -> orthometric conversion, and the on-the-ground rule.
import assert from 'node:assert/strict';
import {geoidUndulation, orthometricHeight, markerHeight, aboveGroundText, ON_GROUND_WITHIN_M} from '../station_ui/rendering/three/terrain.js';

// Reference geoid heights (EGM96, NGA's 15-minute grid at these grid points; the bundled grid is
// 1-degree, so it is within a few metres; scripts/build_geoid_grid.py has the accuracy).
for (const [lat, lon, want, tol, where] of [
  [43, -78.75, -35.99, 1.5, 'Buffalo (UB North Campus)'],
  [31.75, -102, -25.40, 1.5, 'Midland, Texas'],
  [33, -107, -23.95, 1.5, 'Spaceport America'],
  [0, 0, 17.16, 1.5, 'Gulf of Guinea'],
  [-10, 150, 78.44, 3, 'Coral Sea (a high)'],
  [5, 78, -104.68, 3, 'Indian Ocean (the low)'],
]) {
  const n = geoidUndulation(lat, lon);
  assert(Math.abs(n - want) <= tol, `${where}: N=${n.toFixed(2)}, want ${want}`);
}
assert.equal(geoidUndulation(90, 0), geoidUndulation(90, 120), 'the pole is one value');
assert(Math.abs(geoidUndulation(10, 179.9) - geoidUndulation(10, -180)) < 1.5, 'continuous across the antimeridian');
assert.equal(geoidUndulation(NaN, 0), 0);
console.log('PASS EGM96 geoid heights from the bundled 1-degree grid');

// Ellipsoid heights (Android, the browser) lose the geoid height; mean sea level stays; unknown is
// taken as mean sea level; nothing is no altitude.
const n = geoidUndulation(43.0008, -78.789);
assert(Math.abs(orthometricHeight(150, 'ellipsoid', 43.0008, -78.789) - (150 - n)) < 1e-9);
assert(Math.abs(orthometricHeight(150, 'ellipsoid', 43.0008, -78.789) - 186) < 2, 'h 150 m above WGS84 here is about 186 m above sea level');
assert.equal(orthometricHeight(186, 'mean_sea_level', 43, -78.8), 186);
assert.equal(orthometricHeight(186, 'unknown', 43, -78.8), 186);
assert.equal(orthometricHeight(186, undefined, 43, -78.8), 186);
for (const none of [null, undefined, '', NaN, 'x', -5000, 2e5]) assert.equal(orthometricHeight(none, 'ellipsoid', 43, -78.8), null, `no altitude: ${none}`);
console.log('PASS ellipsoid and sea-level altitudes into the terrain datum');

// Above the ground: its own height; near or under it: on the ground; no altitude: clamped.
assert.deepEqual(markerHeight(320, 200), {height: 320, aboveGround: 120, clamped: false});
assert.deepEqual(markerHeight(200 + ON_GROUND_WITHIN_M - 1, 200), {height: 200, aboveGround: 0, clamped: false}, 'GPS noise stays on the ground');
assert.deepEqual(markerHeight(150, 200), {height: 200, aboveGround: 0, clamped: false});
assert.deepEqual(markerHeight(null, 200), {height: 200, aboveGround: 0, clamped: true});
assert.equal(aboveGroundText(120.4), '120 m above ground');assert.equal(aboveGroundText(2500), '2.5 km above ground');assert.equal(aboveGroundText(0), '');
console.log('PASS markers above the ground keep their height; noise and missing altitudes sit on it');

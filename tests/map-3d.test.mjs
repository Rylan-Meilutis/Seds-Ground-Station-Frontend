// map-3d.js and the 2D track in static/ground_map/: phase lookup at boundaries, phase runs, the
// CONTRACT.md palette and legend, overlay styles with a mock MapOverlay, and the 2D GeoJSON.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import {PHASE_COLORS, PHASE_ORDER, phaseAt, pointPhase, phaseRuns, legendEntries, overlayStyle, apogeeOf, trackUntil, phaseColor,
  LOS_COLOR, PLAN_ELLIPSE_COLOR, SWATH_COLOR, UNCOVERED_COLOR, SEARCHER_COLORS, ROCKET_PATH, ROCKET_FILL, ROCKET_STROKE, ROCKET_WINDOW,
  USER_DOT_FILL, USER_DOT_RING, USER_HEADING_FILL, orbitAngles, bearingOfTheta, thetaOfBearing, nextFollowMode, lastMovement} from '../station_ui/rendering/three/map-3d.js';

const fixture = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/${name}.json`, import.meta.url), 'utf8'));

// ---- the CONTRACT.md palette
assert.deepEqual({...PHASE_COLORS}, {pad: '#94a3b8', boost: '#f97316', coast: '#facc15', apogee: '#ffffff', drogue: '#38bdf8', main: '#22c55e', landed: '#a78bfa', unknown: '#64748b'});
assert.deepEqual([LOS_COLOR, PLAN_ELLIPSE_COLOR, SWATH_COLOR, UNCOVERED_COLOR], ['#f472b6', '#a78bfa', '#22c55e', '#ef4444']);
assert.deepEqual([...SEARCHER_COLORS], ['#0ea5e9', '#eab308', '#ec4899', '#14b8a6', '#f97316', '#8b5cf6']);
assert.equal(phaseColor('nonsense'), '#64748b');
console.log('PASS phase palette matches CONTRACT.md');

// ---- phase lookup, including at the boundaries (the station's [start, end) rule)
const phases = [
  {phase: 'pad', start_ms: 0, end_ms: 10}, {phase: 'boost', start_ms: 10, end_ms: 20}, {phase: 'coast', start_ms: 20, end_ms: 40},
  {phase: 'drogue', start_ms: 40, end_ms: 90}, {phase: 'main', start_ms: 90, end_ms: 200}, {phase: 'landed', start_ms: 200, end_ms: 300},
];
for (const [t, want] of [[-1, null], [0, 'pad'], [9, 'pad'], [10, 'boost'], [19, 'boost'], [20, 'coast'], [40, 'drogue'], [90, 'main'], [199, 'main'], [200, 'landed'], [300, 'landed'], [301, null]]) {
  assert.equal(phaseAt(phases, t), want, `t=${t}`);
}
assert.equal(phaseAt([{phase: 'boost', start_ms: 5, end_ms: null}], 1e12), 'boost', 'an open live segment holds');
assert.equal(pointPhase({timestamp_ms: 15, phase: 'coast'}, phases), 'coast', "the station's per-point phase wins");
assert.equal(pointPhase({timestamp_ms: 15}, phases), 'boost');
assert.equal(pointPhase({timestamp_ms: -5}, phases), 'unknown');
console.log('PASS phase lookup at every boundary');

// ---- every point of the nominal 10k flight gets the station's phase
const trajectory = fixture('replay-trajectory/flight');
for (const p of trajectory.points) assert.equal(pointPhase(p, trajectory.phases), p.phase || 'unknown', `t=${p.timestamp_ms}`);
const recomputed = trajectory.points.map(p => phaseAt(trajectory.phases, p.timestamp_ms) || undefined);
assert.deepEqual(recomputed, trajectory.points.map(p => p.phase), 'the UI lookup agrees with the station on every point');
const runs = phaseRuns(trajectory.points, trajectory.phases);
assert.deepEqual(runs.map(r => r.phase), ['pad', 'boost', 'coast', 'drogue', 'landed']);
for (let i = 1; i < runs.length; i++) assert.equal(runs[i].points[0], runs[i - 1].points.at(-1), 'runs share their boundary point');
assert.equal(runs.reduce((n, r) => n + r.points.length, 0), trajectory.points.length + runs.length - 1);
const live = fixture('flight-phases/live');
assert.deepEqual(phaseRuns(live.points, live.phases).map(r => r.phase), ['pad', 'boost', 'coast', 'drogue', 'landed']);
assert.equal(live.phases.at(-1).end_ms, null);
// A recording break starts a new run without joining across the gap.
const broken = phaseRuns([{timestamp_ms: 0, latitude: 1, longitude: 1, altitude_m: 1}, {timestamp_ms: 1, latitude: 1, longitude: 1, altitude_m: 2}, {timestamp_ms: 9, latitude: 1, longitude: 1, altitude_m: 3, break_before: true}], [{phase: 'boost', start_ms: 0, end_ms: null}]);
assert.equal(broken.length, 2);assert.equal(broken[1].points.length, 1);
console.log('PASS track phase segmentation (recorded and live)');

// ---- legend: phases present in order, the apogee marker, overlay kinds
const legend = legendEntries(trajectory, []);
assert.deepEqual(legend.map(r => r.key), ['pad', 'boost', 'coast', 'apogee', 'drogue', 'landed']);
assert(legend.every(r => r.color === PHASE_COLORS[r.key]));
assert.equal(legend.find(r => r.key === 'apogee').style, 'marker');
assert(apogeeOf(trajectory) && apogeeOf(trajectory).altitude_m > 3000);
const early = trajectory.phases[1].start_ms + 2000;
assert.deepEqual(legendEntries(trajectory, [], early).map(r => r.key), ['pad', 'boost'], 'replay cursor limits the legend');
assert.equal(trackUntil(trajectory, early).at(-1).timestamp_ms <= early, true);
assert.deepEqual(legendEntries(null, []), []);
for (const name of PHASE_ORDER) assert(PHASE_COLORS[name]);
console.log('PASS colour and legend mapping');

// ---- overlays (mock MapOverlay per CONTRACT.md)
const plan = {id: 'flight_plan:fp-1', kind: 'flight_plan', label: 'Predicted: SWEET V6 8.5 kg', predicted: true,
  tracks: [{id: 'boost', phase: 'boost', style: 'predicted', points: [[31.758, -102.046, 890], [31.7581, -102.0461, 1200]]}],
  markers: [{id: 'landing', kind: 'landing', lat_deg: 31.76, lon_deg: -102.03, alt_msl_m: 890}], areas: [{id: 'e', kind: 'landing_ellipse', polygon: [[31.76, -102.03], [31.761, -102.031], [31.759, -102.032]]}]};
const los = {id: 'los', kind: 'los_prediction', label: 'Predicted: no signal', predicted: true, tracks: [{id: 'p', phase: 'drogue', points: [[31.759, -102.04, 2500]]}],
  markers: [{id: 'n', kind: 'predicted_position', lat_deg: 31.7591, lon_deg: -102.039}, {id: 'f', kind: 'last_fix', lat_deg: 31.759, lon_deg: -102.04}], areas: [{id: 'u', kind: 'position_uncertainty', polygon: []}]};
const search = {id: 'search', kind: 'search_coverage', tracks: [{id: 'a', style: 'search', points: []}, {id: 'b', style: 'search', points: []}], areas: [{kind: 'search_swath'}, {kind: 'uncovered'}]};
assert.deepEqual(overlayStyle(plan, plan.tracks[0]), {color: '#f97316', opacity: 0.55, dashed: true}, 'predicted plan tracks: phase colour, dashed, 55 %');
assert.deepEqual(overlayStyle(plan, plan.areas[0]), {color: '#a78bfa', fill: 0.12, dashed: true, opacity: 0.9});
assert.equal(overlayStyle(los, los.tracks[0]).color, '#f472b6');assert.equal(overlayStyle(los, los.tracks[0]).dashed, true);
assert.equal(overlayStyle(los, los.markers[0]).ring, true, 'the predicted position is a hollow ring');
assert.equal(overlayStyle(los, los.markers[1]).dashed, false, 'the last real fix stays solid');
assert.equal(overlayStyle(los, los.areas[0]).fill, 0.15);
assert.deepEqual([overlayStyle(search, search.areas[0]).fill, overlayStyle(search, search.areas[1]).color], [0.30, '#ef4444']);
assert.deepEqual([overlayStyle(search, search.tracks[0], 0).color, overlayStyle(search, search.tracks[1], 1).color], ['#0ea5e9', '#eab308']);
assert.deepEqual(legendEntries(trajectory, [plan, los, search]).slice(-3).map(r => r.key), ['flight_plan', 'los_prediction', 'search_coverage']);
console.log('PASS overlay styles and legend rows for a mock overlay');

// ---- the 2D map uses the same palette and segments the same way (static/ground_map/, one classic script in parts)
const source = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(new URL(f, d), 'utf8')).join(''))(new URL('../static/ground_map/', import.meta.url));
const start = source.indexOf('const GS26_PHASE_COLORS'), end = source.indexOf('function syncGroundMapFlightTrack');
const sandbox = {isUsableLatLng: (a, b) => Number.isFinite(a) && Number.isFinite(b) && Math.abs(a) <= 90 && Math.abs(b) <= 180 && !(a === 0 && b === 0)};
vm.runInNewContext(source.slice(start, end) + ';this.colors=GS26_PHASE_COLORS;this.fc=flightTrackFeatureCollection;this.at=flightTrackPhaseAt;', sandbox);
assert.deepEqual({...sandbox.colors}, {...PHASE_COLORS}, 'the 2D and 3D palettes are the same');
for (const t of [-1, 0, 10, 20, 300, 301]) assert.equal(sandbox.at(phases, t), phaseAt(phases, t));
const fc = sandbox.fc(trajectory);
const lines = fc.features.filter(f => f.geometry.type === 'LineString');
assert.deepEqual(Array.from(lines, f => f.properties.phase), runs.map(r => r.phase));
assert(lines.every(f => f.properties.color === PHASE_COLORS[f.properties.phase]));
assert.equal(fc.features.filter(f => f.geometry.type === 'Point').length, 1, 'apogee point');
assert.equal(sandbox.fc(null).features.length, 0);
console.log('PASS 2D track GeoJSON coloured by phase with the shared palette');

// ---- one-finger orbit turns the way MapLibre rotates: dragging right raises the bearing
const north = thetaOfBearing(0);
assert.equal(bearingOfTheta(north), 0, 'the view starts north up');
assert(Math.abs(bearingOfTheta(thetaOfBearing(90)) - 90) < 1e-9);
const right = orbitAngles(north, 1, 40, 0);
assert(bearingOfTheta(right.theta) > 0 && bearingOfTheta(right.theta) < 90, 'dragging right turns the bearing clockwise (MapLibre: bearing += dx)');
const left = orbitAngles(north, 1, -40, 0);
assert(bearingOfTheta(left.theta) > 270, 'dragging left turns it back');
// A point between the camera and the target (lower half of the screen) moves with the finger.
const screenX = (theta, p) => {
  const cam = [Math.cos(theta), Math.sin(theta)];         // camera direction from the target (x east, z south)
  const rightVec = [cam[1], -cam[0]];                     // screen right when looking at the target (north up: east)
  return p[0] * rightVec[0] + p[1] * rightVec[1];
};
const nearPoint = [0, 500];                                // 500 m south of the target, on the camera's side
assert(screenX(north, [100, 0]) > 0 && Math.abs(screenX(north, nearPoint)) < 1e-9, 'north up: east is to the right');
assert(screenX(right.theta, nearPoint) > screenX(north, nearPoint), 'ground under a rightward drag moves right');
assert.equal(orbitAngles(north, 1, 0, 30).phi < 1, true, 'dragging down tilts towards straight down');
assert.equal(orbitAngles(north, 0.13, 0, 100).phi, 0.12, 'tilt is clamped');
console.log('PASS one-finger orbit direction');

// ---- locate button: off -> follow -> heading up (with a compass) -> off
assert.equal(nextFollowMode('idle', true), 'follow');
assert.equal(nextFollowMode('follow', true), 'user-up');
assert.equal(nextFollowMode('follow', false), 'idle', 'no compass: follow then off');
assert.equal(nextFollowMode('user-up', true), 'idle');
const moved = lastMovement([[0, 0, 0], [0, 0, -10], [0, 0, -10.5]]);
assert.deepEqual(moved, [[0, 0, 0], [0, 0, -10.5]], 'the last movement of at least 3 m');assert.equal(lastMovement([[0, 0, 0], [1, 0, 0]]), null, 'standing still: no course');
console.log('PASS locate cycle and rocket course');

// ---- the rocket and viewer markers are drawn the same on the 2D map
for (const [name, value] of Object.entries({GS26_ROCKET_PATH: ROCKET_PATH, GS26_ROCKET_FILL: ROCKET_FILL, GS26_ROCKET_STROKE: ROCKET_STROKE, GS26_ROCKET_WINDOW: ROCKET_WINDOW,
  GS26_USER_DOT_FILL: USER_DOT_FILL, GS26_USER_DOT_RING: USER_DOT_RING, GS26_USER_HEADING_FILL: USER_HEADING_FILL})) {
  assert(source.includes(`${name} = "${value}"`) || new RegExp(`${name} = "${value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"`).test(source), `${name} matches the 3D map`);
}
// The 2D course of the same rocket glyph.
const courseStart = source.indexOf('/** Course (degrees from north)'), courseEnd = source.indexOf('// Live station GPS: solid badge.');
const courseBox = {normalizeAngle: d => ((d % 360) + 360) % 360, latLngOffsetMeters: (a, b) => ({north: (b[0] - a[0]) * 111320, east: (b[1] - a[1]) * 111320 * Math.cos(a[0] * Math.PI / 180)})};
vm.runInNewContext(source.slice(courseStart, courseEnd) + ';this.course=rocketCourseDeg;', courseBox);
assert(Math.abs(courseBox.course([[31, -102], [31, -101.999]]) - 90) < 0.5, 'moving east: course 90');
assert(Number.isNaN(courseBox.course([[31, -102], [31, -102.0000001]])), 'not moving: no course (upright)');
console.log('PASS 2D and 3D markers share the rocket glyph, colours and course');

// ---- compass heading from device orientation (static/ground_map/08): iOS heading, else 360 - alpha, plus the screen's rotation
const hStart = source.indexOf('/**\n * The compass heading of the top of the screen'), hEnd = source.indexOf('function screenRotationDeg');
const hBox = {normalizeAngle: courseBox.normalizeAngle};
vm.runInNewContext(source.slice(hStart, hEnd) + ';this.h=compassHeadingFromOrientation;', hBox);
assert.equal(hBox.h({webkitCompassHeading: 30}, 0), 30);
assert.equal(hBox.h({alpha: 90, absolute: true}, 0), 270, 'alpha turns counter-clockwise: facing west');
assert.equal(hBox.h({alpha: 0, absolute: true}, 90), 90, 'landscape adds the screen rotation');
assert.equal(hBox.h({alpha: null}, 0), null);
console.log('PASS compass heading from device orientation');

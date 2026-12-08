// map-3d.js and the 2D track in static/ground_map/: phase lookup at boundaries, phase runs, the
// CONTRACT.md palette and legend, overlay styles with a mock MapOverlay, and the 2D GeoJSON.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import {PHASE_COLORS, PHASE_ORDER, phaseAt, pointPhase, phaseRuns, legendEntries, overlayStyle, apogeeOf, trackUntil, phaseColor,
  LOS_COLOR, LANDING_COLOR, LANDING_FILL, LANDING_CASING, SWATH_COLOR, UNCOVERED_COLOR, SEARCHER_COLORS, ROCKET_PATH, ROCKET_FILL, ROCKET_STROKE, ROCKET_WINDOW,
  USER_DOT_FILL, USER_DOT_RING, USER_HEADING_FILL, orbitAngles, bearingOfTheta, thetaOfBearing, nextFollowMode, lastMovement, readRocketAttitude, attitudeNose, rocketScreenAngle,
  LOCATE_ICONS, LOCATE_ICON_IDLE, LOCATE_ICON_FOLLOW, LOCATE_ICON_USER_UP, LOCATE_ACTIVE_BACKGROUND, LOCATE_ACTIVE_TEXT, LOCATE_ACTIVE_RING, locateLabel,
  metresPerPixel, distanceForZoom, zoomForDistance, normalizeViewState, report3d, info3d, resetReports, skyColorAt, hazeRange, horizonDistance, clipPlanes, stationDataVersion, chooseTerrainCentre, SKY_HORIZON,
  sameHeightmap, setStyle, setText, setData, TERRAIN_LIGHT, STATION_GLYPHS, stationGlyphSvg, declutterLabels, labelBox, STATION_PRIORITY, groupStationLabels, STATION_GROUP_PX, LABEL_CSS, stationBadgeHtml, ROCKET_GROUNDED_M, ROCKET_STAND_PX,
  retireTree, flushRetired, RETIRED_MAX, guideLineStyle, GUIDE_FALLBACK_ACCENT} from '../station_ui/rendering/three/map-3d.js';
import * as T from '../station_ui/rendering/three/three.module.js';
import {PhasedTrack} from '../station_ui/rendering/three/trajectory-path.js';

const fixture = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/${name}.json`, import.meta.url), 'utf8'));

// ---- the CONTRACT.md palette
assert.deepEqual({...PHASE_COLORS}, {pad: '#94a3b8', boost: '#f97316', coast: '#facc15', apogee: '#ffffff', drogue: '#38bdf8', main: '#22c55e', landed: '#a78bfa', unknown: '#64748b'});
assert.deepEqual([LOS_COLOR, LANDING_COLOR, LANDING_FILL, LANDING_CASING, SWATH_COLOR, UNCOVERED_COLOR], ['#f472b6', '#d8b4fe', '#a855f7', '#0f172a', '#22c55e', '#ef4444']);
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
assert.deepEqual(overlayStyle(plan, plan.areas[0]), {color: LANDING_COLOR, fillColor: LANDING_FILL, fill: 0.25, dashed: true, opacity: 1}, 'the landing area: lavender outline, purple tint');
assert.deepEqual(overlayStyle(plan, plan.markers[0]), {color: LANDING_COLOR, opacity: 1, dashed: false, outline: LANDING_CASING}, 'the landing point: lavender with a dark outline, not grey');
const liveLanding = {id: 'landing_area', kind: 'landing_area', predicted: true, markers: [{id: 'predicted_landing', kind: 'landing', lat_deg: 31.76, lon_deg: -102.03, alt_msl_m: null}], areas: [{id: 'e', kind: 'landing_ellipse', polygon: []}]};
assert.equal(overlayStyle(liveLanding, liveLanding.markers[0]).color, LANDING_COLOR, 'the live predictor\'s landing point (it has no phase) is not the unknown grey');
assert.equal(overlayStyle(liveLanding, liveLanding.areas[0]).color, LANDING_COLOR);
assert.equal(overlayStyle(los, {kind: 'landing_ellipse'}).color, LOS_COLOR, 'a loss-of-signal prediction stays pink');
assert.equal(overlayStyle(los, los.tracks[0]).color, '#f472b6');assert.equal(overlayStyle(los, los.tracks[0]).dashed, true);
assert.equal(overlayStyle(los, los.markers[0]).ring, true, 'the predicted position is a hollow ring');
assert.equal(overlayStyle(los, los.markers[1]).dashed, false, 'the last real fix stays solid');
assert.equal(overlayStyle(los, los.areas[0]).fill, 0.15);
assert.deepEqual([overlayStyle(search, search.areas[0]).fill, overlayStyle(search, search.areas[1]).color], [0.30, '#ef4444']);
assert.deepEqual([overlayStyle(search, search.tracks[0], 0).color, overlayStyle(search, search.tracks[1], 1).color], ['#0ea5e9', '#eab308']);
assert.deepEqual(legendEntries(trajectory, [plan, los, search]).slice(-4).map(r => r.key), ['flight_plan', 'los_prediction', 'search_coverage', 'landing_area']);
assert(!legendEntries(trajectory, [los, search]).some(r => r.key === 'landing_area'), 'no landing row without a landing area');
console.log('PASS overlay styles and legend rows for a mock overlay');

// ---- the 2D map uses the same palette and segments the same way (static/ground_map/, one classic script in parts)
const source = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(new URL(f, d), 'utf8')).join(''))(new URL('../static/ground_map/', import.meta.url));
const start = source.indexOf('const GS26_PHASE_COLORS'), end = source.indexOf('function syncGroundMapFlightTrack');
const sandbox = {isUsableLatLng: (a, b) => Number.isFinite(a) && Number.isFinite(b) && Math.abs(a) <= 90 && Math.abs(b) <= 180 && !(a === 0 && b === 0)};
vm.runInNewContext(source.slice(start, end) + ';this.colors=GS26_PHASE_COLORS;this.fc=flightTrackFeatureCollection;', sandbox);
assert.deepEqual({...sandbox.colors}, {...PHASE_COLORS}, 'the 2D and 3D palettes are the same');
// The 2D map draws the shared module's PhasedTrack (tests/map-track-path.test.mjs checks the paths).
const paths2d = new PhasedTrack();paths2d.sync(trajectory);
const fc = sandbox.fc(trajectory, paths2d);
const lines = fc.features.filter(f => f.geometry.type === 'LineString');
assert.deepEqual(Array.from(lines, f => f.properties.phase), runs.map(r => r.phase));
assert(lines.every(f => f.properties.color === PHASE_COLORS[f.properties.phase]));
assert.equal(fc.features.filter(f => f.geometry.type === 'Point').length, 1, 'apogee point');
assert.equal(sandbox.fc(null, null).features.length, 0);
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
// The 2D heading of the same rocket glyph: the station's attitude, else the course.
const courseStart = source.indexOf("/**\n * The station's vehicle heading"), courseEnd = source.indexOf('// Live station GPS: solid badge.');
assert(courseStart > 0 && courseEnd > courseStart, 'the 2D heading helpers are found');
const courseBox = {normalizeAngle: d => ((d % 360) + 360) % 360, latLngOffsetMeters: (a, b) => ({north: (b[0] - a[0]) * 111320, east: (b[1] - a[1]) * 111320 * Math.cos(a[0] * Math.PI / 180)})};
vm.runInNewContext(source.slice(courseStart, courseEnd) + ';this.course=rocketCourseDeg;this.display=rocketDisplayHeadingDeg;', courseBox);
const resting = [[31, -102], [31, -102], [31, -102.0000001]], east = [[31, -102], [31, -101.999]];
const attitude = {q: [1, 0, 0, 0], heading_deg: 212.4, tilt_deg: 0.4};
const atRest = courseBox.display(attitude, resting);
assert(Math.abs(atRest - 212.4) < 1e-9, 'at rest: the attitude heading');
for (let i = 0; i < 5; i++) assert.equal(courseBox.display(attitude, resting), atRest, 'steady');
assert(Math.abs(courseBox.display({...attitude, heading_deg: 372}, resting) - 12) < 1e-9, 'normalised');
assert(Math.abs(courseBox.display(attitude, east) - 212.4) < 1e-9, 'moving: still the attitude, not the course');
assert(Math.abs(courseBox.display(null, east) - 90) < 0.5, 'no attitude: the course (moving east: 90)');
assert(Math.abs(courseBox.display({q: [1, 0, 0, 0], heading_deg: null}, east) - 90) < 0.5, 'an attitude without a heading: the course');
assert(Number.isNaN(courseBox.display(null, resting)), 'no attitude, not moving: upright');
assert(Math.abs(courseBox.course(east) - 90) < 0.5, 'moving east: course 90');
assert(Number.isNaN(courseBox.course([[31, -102], [31, -102.0000001]])), 'not moving: no course (upright)');
console.log('PASS 2D and 3D markers share the rocket glyph and colours; 2D points it by the attitude, else the course');
// ---- 3D: the glyph along the attitude's nose on screen (ENU quaternion -> scene x east, y up, z south)
{
  assert.equal(readRocketAttitude(null), null);
  assert.equal(readRocketAttitude({q: [0, 0, 0, 0], heading_deg: 1}), null, 'no length: none');
  assert.equal(readRocketAttitude({q: [1, 0, 0], heading_deg: 1}), null);
  assert.equal(readRocketAttitude({q: [1, 0, 0, 0]}), null, 'no heading: none');
  const up = readRocketAttitude({q: [2, 0, 0, 0], heading_deg: -10});
  assert.deepEqual(up, {q: [1, 0, 0, 0], heading: 350}, 'normalised');
  assert.deepEqual(attitudeNose(up).map(v => Math.round(v * 1e9) / 1e9 + 0), [0, 1, 0], 'upright: the nose up, never flipped');
  const h = 30 * Math.PI / 360, n = attitudeNose({q: [Math.cos(h), Math.sin(h), 0, 0]});// a turn about east tips the nose south
  assert(Math.abs(n[0]) < 1e-9 && Math.abs(n[1] - Math.cos(Math.PI / 6)) < 1e-9 && Math.abs(n[2] - Math.sin(Math.PI / 6)) < 1e-9, 'tipped south: +z (south) in the scene');
  // A camera looking north, tilted: screen x east, screen y down = -up (an oblique orthographic view).
  const side = (x, y, z) => [400 + x, 300 - y + z * 0.3];
  assert(Math.abs(rocketScreenAngle(side, [0, 0, 0], [0, 1, 0], 123, 50)) < 1e-9, 'upright seen from the side: straight up, whatever the heading');
  const leanEast = rocketScreenAngle(side, [0, 0, 0], [Math.sin(0.5), Math.cos(0.5), 0], 90, 50);
  assert(leanEast > 20 && leanEast < 40, `leaning east: turned right (${leanEast})`);
  // Straight down: an upright nose points at the camera, so the glyph points along the heading.
  const top = (x, y, z) => [400 + x, 300 + z];
  for (const [heading, want] of [[0, 0], [90, 90], [180, 180], [270, -90]]) {
    const a = rocketScreenAngle(top, [0, 0, 0], [0, 1, 0], heading, 50);
    assert(Math.abs(((a - want + 540) % 360) - 180) < 1e-6, `from above, heading ${heading}: ${a}`);
  }
  assert.equal(rocketScreenAngle(() => null, [0, 0, 0], [0, 1, 0], 90, 50), 0, 'off screen: upright');
  // Steady input, steady glyph: the same attitude gives the same angle every frame.
  const q = [Math.cos(0.1), 0, Math.sin(0.1), 0], once = rocketScreenAngle(side, [0, 0, 0], attitudeNose({q}), 90, 50);
  for (let i = 0; i < 5; i++) assert.equal(rocketScreenAngle(side, [0, 0, 0], attitudeNose({q}), 90, 50), once);
}
console.log('PASS 3D rocket glyph follows the attitude: nose on screen, heading from above, steady at rest');
// ---- the guide line (viewer to rocket): the theme's accent, not a status red, the same in 2D and 3D
{
  const themed = {documentElement: {}};
  const realGcs = globalThis.getComputedStyle;
  globalThis.getComputedStyle = () => ({getPropertyValue: n => (n === '--gs26-info-accent' ? ' #1d4ed8 ' : '')});
  try {
    assert.deepEqual(guideLineStyle(themed), {color: '#1d4ed8', dashed: true, fade: [0.35, 0.9]}, 'the theme\'s accent (a light theme), dashed, fading');
  } finally {globalThis.getComputedStyle = realGcs;}
  assert.equal(guideLineStyle(undefined).color, GUIDE_FALLBACK_ACCENT, 'no page styles: the default accent');
  assert.notEqual(GUIDE_FALLBACK_ACCENT.toLowerCase(), '#ef4444');
  assert(source.includes(`GUIDE_FALLBACK_ACCENT = "${GUIDE_FALLBACK_ACCENT}"`), 'the 2D map has the same default accent');
  assert(!/"line-color": "#ef4444"/.test(source), 'no red guide line on the 2D map');
}
console.log('PASS the guide line uses the theme accent in 2D and 3D');
// ---- the station badges' glyphs: the GS a dish on a building (not the pad's tower), the same in 2D
for (const role of ['gs', 'pad', 'rrls']) {
  assert(source.includes(`${role}: "${STATION_GLYPHS[role]}"`), `2D GS26_STATION_GLYPHS.${role} matches the 3D map`);
  assert(/^<svg viewBox="0 0 24 24"[^>]*stroke="currentColor"/.test(stationGlyphSvg(role)), `${role} glyph is a stroked 24 px SVG`);
}
assert.notEqual(STATION_GLYPHS.gs, STATION_GLYPHS.pad, 'the ground station is not drawn as the launch tower');
assert(/H18A1\.5 1\.5/.test(STATION_GLYPHS.gs) && /H22L20\.5 15\.5/.test(STATION_GLYPHS.gs), 'the GS glyph is a laptop: a screen over a keyboard base');
assert(/A7\.5 7\.5/.test(STATION_GLYPHS.rrls) && /V15H16/.test(STATION_GLYPHS.rrls), 'the RRLS glyph is a backpack: a rounded body with a front pocket');
assert(!/A8\.8 8\.8/.test(STATION_GLYPHS.rrls), 'not the radio mast it looked like');
assert.equal(stationGlyphSvg('weather'), '', 'another station kind: its name only');
console.log('PASS station badges: a laptop for the GS, the tower for the pad, a backpack for the RRLS; 2D and 3D share them');

// ---- compass heading from device orientation (static/ground_map/08): iOS heading, else 360 - alpha, plus the screen's rotation
const hStart = source.indexOf('/**\n * The compass heading of the top of the screen'), hEnd = source.indexOf('function screenRotationDeg');
const hBox = {normalizeAngle: courseBox.normalizeAngle};
vm.runInNewContext(source.slice(hStart, hEnd) + ';this.h=compassHeadingFromOrientation;', hBox);
assert.equal(hBox.h({webkitCompassHeading: 30}, 0), 30);
assert.equal(hBox.h({alpha: 90, absolute: true}, 0), 270, 'alpha turns counter-clockwise: facing west');
assert.equal(hBox.h({alpha: 0, absolute: true}, 90), 90, 'landscape adds the screen rotation');
assert.equal(hBox.h({alpha: null}, 0), null);
console.log('PASS compass heading from device orientation');

// ---- the locate button: the same icons, colours and labels on both maps, one per mode
for (const [name, value] of Object.entries({GS26_LOCATE_ICON_IDLE: LOCATE_ICON_IDLE, GS26_LOCATE_ICON_FOLLOW: LOCATE_ICON_FOLLOW, GS26_LOCATE_ICON_USER_UP: LOCATE_ICON_USER_UP})) {
  assert(source.includes(`const ${name} = '${value}';`), `${name} matches the 3D map`);
}
assert(source.includes(`GS26_LOCATE_ACTIVE_BACKGROUND = "${LOCATE_ACTIVE_BACKGROUND}", GS26_LOCATE_ACTIVE_TEXT = "${LOCATE_ACTIVE_TEXT}", GS26_LOCATE_ACTIVE_RING = "${LOCATE_ACTIVE_RING}"`));
assert.equal(new Set(Object.values(LOCATE_ICONS)).size, 3, 'three distinct icons');
assert(LOCATE_ICON_IDLE.includes('fill="none"') && LOCATE_ICON_FOLLOW.includes('fill="currentColor"'), 'off is an outline, following is filled');
const lStart = source.indexOf('function locateLabel('), lEnd = source.indexOf('/** Shows a mode on a locate button');
const lBox = {};vm.runInNewContext(source.slice(lStart, lEnd) + ';this.label=locateLabel;', lBox);
for (const mode of ['idle', 'follow', 'user-up']) for (const compass of [true, false]) assert.equal(lBox.label(mode, compass), locateLabel(mode, compass), `2D and 3D labels: ${mode}`);
assert.match(locateLabel('idle'), /^Not following/);assert.match(locateLabel('follow', true), /^Following your location\. Tap for heading up/);
assert.match(locateLabel('user-up'), /heading up/);
// WCAG contrast of the icon on its background: following (fixed colours) and off (the theme's
// button colours, which the theme already keeps at 4.5:1) in a dark and a light theme.
const lum = hex => {const v = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255).map(c => c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];};
const contrast = (a, b) => {const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);return (x + 0.05) / (y + 0.05);};
assert(contrast(LOCATE_ACTIVE_TEXT, LOCATE_ACTIVE_BACKGROUND) >= 4.5, 'following: white on blue');
for (const [theme, button, panel] of [['dark', '#111827', '#0b1220'], ['light', '#f1f5f9', '#ffffff']]) {
  assert(contrast(LOCATE_ACTIVE_BACKGROUND, button) >= 1.8 || contrast(LOCATE_ACTIVE_RING, button) >= 1.8, `${theme}: the following button stands out from the off one`);
  assert(contrast(LOCATE_ACTIVE_BACKGROUND, panel) >= 3 || contrast(LOCATE_ACTIVE_RING, panel) >= 3, `${theme}: the following button stands out from the map controls' panel`);
}
console.log('PASS locate icons, colours and labels shared by both maps, with contrast in light and dark themes');
// ---- the landing area's colours: the same on both maps, and seen on any imagery and legend panel.
// Imagery runs from dark forest and water to bright fields, sand and snow; the legends sit on the
// 3D map's dark plate and on the app's light and dark panels. The light outline and its dark
// casing (or the point's dark outline) are drawn together: on every background one of them keeps
// 3:1 (WCAG non-text contrast), and the two keep 3:1 between them so the outline reads as a line.
assert(source.includes(`MAP_OVERLAY_LANDING_COLOR = "${LANDING_COLOR}", MAP_OVERLAY_LANDING_FILL = "${LANDING_FILL}", MAP_OVERLAY_LANDING_CASING = "${LANDING_CASING}"`), 'the 2D map has the same landing colours');
const backgrounds = {forest: '#1f2a1a', water: '#16222c', 'dark field': '#3b4a2c', field: '#6b7a4c', 'dry grass': '#8a7a5c', sand: '#c8b890', concrete: '#bcbcb4', snow: '#f1f5f9',
  '3D legend': '#0f172a', 'dark panel': '#0b1220', 'dark card': '#142033', 'light panel': '#ffffff', 'light card': '#f1f5f9'};
assert(contrast(LANDING_COLOR, LANDING_CASING) >= 3, 'the outline stands out from its casing');
for (const [name, bg] of Object.entries(backgrounds)) {
  const best = Math.max(contrast(LANDING_COLOR, bg), contrast(LANDING_CASING, bg));
  assert(best >= 3, `landing area on ${name} (${bg}): ${best.toFixed(2)}:1`);
}
assert(contrast(LANDING_FILL, '#0b1220') >= 3 && contrast(LANDING_FILL, '#ffffff') >= 3, 'the tint colour itself reads on the dark and the light panels');
for (const other of [LOS_COLOR, PHASE_COLORS.unknown, PHASE_COLORS.pad]) assert.notEqual(LANDING_COLOR, other, 'not the LOS pink nor a grey');
console.log('PASS landing area colours: 2D and 3D alike, 3:1 on dark and light imagery and on light and dark panels');

// ---- the view across the 2D/3D switch: zoom <-> camera distance at the same ground scale
assert(Math.abs(metresPerPixel(0, 0) - 78271.517) < 0.01, "MapLibre's 512 px tiles");
for (const [zoom, lat] of [[3, 0], [12.5, 43.0008], [17.2, -33.9], [20, 60]]) {
  const d = distanceForZoom(zoom, lat, 700);
  assert(Math.abs(zoomForDistance(d, lat, 700) - zoom) < 1e-9, `round trip at zoom ${zoom}`);
  assert(Math.abs(zoomForDistance(d * 2, lat, 700) - (zoom - 1)) < 1e-9, 'twice as far is one zoom out');
}
// What the browser test checks end to end: the 2D map's state in, the same state out.
const view2d = {lat: 42.9625, lon: -77.364, zoom: 15.25, bearing: 37, follow: 'follow'};
assert.deepEqual(normalizeViewState(view2d), view2d);
assert.equal(normalizeViewState({...view2d, follow: 'nonsense'}).follow, 'idle');
assert.equal(normalizeViewState({...view2d, bearing: -10}).bearing, 350);
assert.equal(normalizeViewState({lat: NaN, lon: 1, zoom: 3}), null);assert.equal(normalizeViewState(null), null);
// The 2D map's side (static/ground_map/07): read its view, take the 3D view as is, no re-centring.
const vStart = source.indexOf('// ---- the view across the 2D/3D switch'), vEnd = source.indexOf('\n', source.indexOf('function applyGroundMapViewState')) ;
const fake = {center: {lat: 42.98, lng: -77.36}, zoom: 13, bearing: 0, jumps: [], getCenter() {return this.center;}, getZoom() {return this.zoom;}, getBearing() {return this.bearing;},
  jumpTo(o) {this.jumps.push(o);this.center = {lat: o.center[1], lng: o.center[0]};this.zoom = o.zoom;this.bearing = o.bearing;}};
const box2d = {groundMap: fake, mapBearingDeg: 0, followUserEnabled: false, orientationMode: 'north', followEnableGuardUntilMs: 0, followCameraCenterLocked: false, pendingUserUpRealign: false,
  lastMapView: null, lastMapZoom: null, rasterFallbackCenterLat: null, rasterFallbackCenterLon: null, rasterFallbackZoom: null, followCalls: 0, window: {dispatchEvent() {}}, CustomEvent: class {},
  usingRasterFallback: () => false, normalizeAngle: courseBox.normalizeAngle, shortestAngleDiff: (a, b) => {let d = courseBox.normalizeAngle(b) - courseBox.normalizeAngle(a);if (d > 180) d -= 360;if (d < -180) d += 360;return d;},
  markInternalCameraUpdate() {}, rememberMapView() {}, syncWindowMapControlState() {}, persistMapState() {}, updateCenterControlAppearance() {}, rememberRasterFallbackView() {}, renderRasterFallbackMap() {}};
box2d.centerControlMode = () => box2d.followUserEnabled && box2d.orientationMode === 'user' ? 'user-up' : box2d.followUserEnabled ? 'follow' : 'idle';
box2d.applyFollowUserIfPossible = () => {box2d.followCalls++;};
const fnSrc = source.slice(vStart, source.indexOf('\n}\n', source.indexOf('function applyGroundMapViewState')) + 3);
vm.runInNewContext(`var groundMap=this.groundMap,mapBearingDeg=this.mapBearingDeg,followUserEnabled=false,orientationMode='north',followEnableGuardUntilMs=0,followCameraCenterLocked=false,pendingUserUpRealign=false,lastMapView=null,lastMapZoom=null,rasterFallbackCenterLat=null,rasterFallbackCenterLon=null,rasterFallbackZoom=null;
var usingRasterFallback=this.usingRasterFallback,normalizeAngle=this.normalizeAngle,shortestAngleDiff=this.shortestAngleDiff,markInternalCameraUpdate=this.markInternalCameraUpdate,rememberMapView=this.rememberMapView,syncWindowMapControlState=this.syncWindowMapControlState,persistMapState=this.persistMapState,updateCenterControlAppearance=this.updateCenterControlAppearance,rememberRasterFallbackView=this.rememberRasterFallbackView,renderRasterFallbackMap=this.renderRasterFallbackMap,applyFollowUserIfPossible=this.applyFollowUserIfPossible;
function centerControlMode(){return followUserEnabled&&orientationMode==='user'?'user-up':followUserEnabled?'follow':'idle';}
${fnSrc};this.get=()=>JSON.stringify(getGroundMapViewState());this.apply=applyGroundMapViewState;this.state=()=>JSON.stringify({followUserEnabled,orientationMode,mapBearingDeg});`, box2d);
const get2d = () => JSON.parse(box2d.get()), state2d = () => JSON.parse(box2d.state());
assert.deepEqual(get2d(), {lat: 42.98, lon: -77.36, zoom: 13, bearing: 0, pitch: 0, follow: 'idle'}, 'the 2D view, with its tilt (pitch, flat here)');
// 3D -> 2D: the 3D view (centred on the user, following, turned 37 degrees) is taken as it is.
assert.equal(box2d.apply(view2d), true);
assert.deepEqual(JSON.parse(JSON.stringify(fake.jumps.at(-1))), {center: [-77.364, 42.9625], zoom: 15.25, bearing: 37}, 'one jump to the same centre, zoom and bearing');
assert.deepEqual(state2d(), {followUserEnabled: true, orientationMode: 'manual', mapBearingDeg: 37});
assert.equal(box2d.followCalls, 1, 'following resumes on the user');
assert.deepEqual(get2d(), {...view2d, pitch: 0}, '2D -> 3D reads back what 3D handed over');
box2d.apply({...view2d, follow: 'user-up'});assert.equal(get2d().follow, 'user-up');
box2d.apply({...view2d, follow: 'idle', bearing: 0});assert.deepEqual(state2d(), {followUserEnabled: false, orientationMode: 'north', mapBearingDeg: 0});
assert.equal(box2d.apply({lat: 'x'}), false);
console.log('PASS view handoff: zoom <-> distance, the 2D map reads and takes a view without re-centring');

// ---- the 3D map's log: rate-limited per kind
resetReports();
globalThis.window = {};
assert.equal(info3d('terrain-built', '43.0008,-78.7890', 'ground ready'), true);
assert.equal(info3d('terrain-built', '43.0008,-78.7890', 'ground ready'), false, 'a success once per area');
assert.equal(info3d('terrain-built', '42.9625,-77.3640', 'ground ready'), true, 'another area logs again');
for (let t = 0; t < 5; t++) report3d('webgl-context-lost', 'lost', 1000 + t);
assert.deepEqual(window.__gs26_map3d_log, ['info terrain-built: ground ready', 'info terrain-built: ground ready', 'warn webgl-context-lost: lost'], 'one queued line per event within the limit');
delete globalThis.window;
resetReports();
assert.equal(report3d('no-dem', 'a', 0), true);assert.equal(report3d('no-dem', 'b', 30000), false, 'once a minute per kind');
assert.equal(report3d('camera-invalid', 'c', 30000), true, 'other kinds still log');assert.equal(report3d('no-dem', 'd', 61000), true);
resetReports();
// ---- the horizon: a sky gradient from the haze colour up, and haze that ends the ground in it
assert.equal('#' + skyColorAt(0).getHexString(), SKY_HORIZON, 'the sky starts at the haze colour');
assert(skyColorAt(0.6).b < skyColorAt(0).b && skyColorAt(0.6).r < skyColorAt(0).r, 'deeper blue overhead');
for (const d of [300, 2500, 6000, 40000]) {const h = hazeRange(d, 12000);assert(h.near > Math.min(d * 0.8, h.far * 0.55) && h.far > h.near && h.far <= 300000 * 1.01, `haze at ${d} m`);}
// The haze ends at the visible horizon (or the end of the ground), not 20 km out: low over the
// ground the horizon is tens of kilometres away and the ground is drawn to it.
assert(Math.abs(horizonDistance(360) - 67750) < 300, `horizon from 360 m: ${horizonDistance(360)}`);
{const h = hazeRange(3000, 12000, 360);assert(Math.abs(h.far - 0.8 * horizonDistance(360)) < 1 && h.near < h.far / 4, `low tilt: haze ${h.near}-${h.far} reaches the horizon`);}
{const h = hazeRange(250000, 12000, 250000);assert(h.far <= Math.hypot(300000, 250000) + 1 && h.near < 250000 && h.far > 250000, `far out: the ground (300 km) ends in the haze (${h.near}-${h.far})`);}
assert.deepEqual(clipPlanes(10, 60000), {near: 5, far: 200000});
assert(clipPlanes(250000, 390000).far >= 390000 && clipPlanes(250000, 390000).near <= 2000, 'clip planes hold the ground to the haze');
console.log('PASS 3D log rate limit, sky gradient and haze');
// ---- caching: the station's data version and where the next ground goes
{
  const status = {dem: {tiles: 1186, max_zoom: 13, zooms: [{z: 13, tiles: 177}]}, imagery: {available: true, max_zoom: 17}, buildings: {tiles: 1108, buildings: 100897}, check: {lat_deg: 1}};
  const v = stationDataVersion(status);
  assert(v && v === stationDataVersion({...status, check: {lat_deg: 2}}), 'where it checked is not data');
  assert.notEqual(stationDataVersion({...status, dem: {...status.dem, zooms: [{z: 13, tiles: 180}]}}), v, 'new DEM tiles');
  assert.notEqual(stationDataVersion({...status, data_version: 'x'}), v, "the station's own version");
  assert.equal(stationDataVersion(null), '');assert.equal(stationDataVersion({}), '', 'no data, no version');
  const snap = f => ['snapped', ...f], cur = {gps: [1, 1], at: [0, 0]}, old = {gps: [2, 2], at: [9000, 0]};
  assert.deepEqual(chooseTerrainCentre([1000, 0], cur, [old], 12000, snap), [1, 1], 'near the current ground: keep it');
  assert.deepEqual(chooseTerrainCentre([8000, 500], cur, [cur, old], 12000, snap), [2, 2], 'near a ground built before: that one');
  assert.deepEqual(chooseTerrainCentre([20000, 0], cur, [old], 12000, snap), ['snapped', 20000, 0], 'elsewhere: a snapped new centre');
  // A low tilt: the view's centre on the current ground but the nearest ground on screen (where the
  // camera is, 6 km behind it) off its edge: a new ground between the two, so the bottom of the
  // screen is DEM and imagery, not the far ring.
  assert.deepEqual(chooseTerrainCentre([[0, -2000], [0, 5500]], cur, [], 12000, snap), ['snapped', 0, 1750], 'the nearest ground pulls the ground towards the camera');
  assert.deepEqual(chooseTerrainCentre([[0, -2000], [0, 1500]], cur, [], 12000, snap), [1, 1], 'both well inside: keep it');
  console.log('PASS cache keys follow the station data version; revisits ask for the ground built before');
}

// ---- battery: a frame writes only what changed, and a repeated heightmap reply is not a new ground
{
  const writes = [];
  const style = new Proxy({}, {set(o, k, v) {writes.push(k);o[k] = v;return true;}});
  let text = '';
  const el = {style, dataset: {}, get textContent() {return text;}, set textContent(v) {writes.push('text');text = v;}};
  for (let i = 0; i < 3; i++) {setStyle(el, 'transform', 'translate(10.0px,20.0px)');setText(el, 'GS · 12 m');setData(el, 'angle', '0.0');}
  assert.deepEqual(writes, ['transform', 'text'], 'the same marker place and label written once');
  assert.equal(el.dataset.angle, '0.0');
  assert.equal(setStyle(el, 'transform', 'translate(11.0px,20.0px)'), true, 'a move is written');
  const hm = {available: true, lat_deg: 31.758, lon_deg: -102.046, extent_m: 12000, size: 129, zoom: 12, base_m: 800, scale_m: 0.1, values: 'AAAA'};
  assert.equal(sameHeightmap(hm, {...hm}), true, 'the same reply again');
  assert.equal(sameHeightmap(hm, {...hm, lat_deg: 31.8}), false, 'another area');
  assert.equal(sameHeightmap(hm, {...hm, values: 'AAAB'}), false, 'new heights');
  assert.equal(sameHeightmap(hm, null), false);
}
console.log('PASS change-only DOM writes and repeated heightmap replies');

// ---- the ground's light: flat ground as bright as with the old high sun, slopes three times as distinct
{
  // three.js r180 Lambert: (hemisphere irradiance + sun * max(0, n . L)) / pi times the imagery colour.
  const unit = v => {const l = Math.hypot(...v);return v.map(x => x / l);};
  const ground = 0x4b / 255, hemi = (i, n) => i * (1 - (1 - (0.5 * n[1] + 0.5)) * (1 - ground));
  const lit = (sky, sun, dir, n) => (hemi(sky, n) + sun * Math.max(0, n.reduce((a, x, i) => a + x * unit(dir)[i], 0))) / Math.PI;
  const toward = (dir, deg) => {const h = unit([dir[0], 0, dir[2]]), a = deg * Math.PI / 180;return [h[0] * Math.sin(a), Math.cos(a), h[2] * Math.sin(a)];};
  const L = TERRAIN_LIGHT, OLD = [-3, 5, 2];
  const flatNew = lit(L.sky, L.sun, L.direction, [0, 1, 0]), flatOld = lit(2.2, 1.4, OLD, [0, 1, 0]);
  assert.ok(Math.abs(flatNew - flatOld) < 0.01, `flat ground keeps its brightness (${flatNew.toFixed(3)} vs ${flatOld.toFixed(3)})`);
  const spread = (sky, sun, dir) => lit(sky, sun, dir, toward(dir, 10)) - lit(sky, sun, dir, toward(dir, -10));
  assert.ok(spread(L.sky, L.sun, L.direction) > 2.5 * spread(2.2, 1.4, OLD), 'a 10 degree slope towards the sun and one away are far more distinct');
  assert.ok(Math.abs(Math.asin(unit(L.direction)[1]) * 180 / Math.PI - 35) < 1e-9, 'the sun is 35 degrees up');
}
console.log('PASS terrain light: same flat brightness, readable slopes');

// ---- 3D label decluttering: vehicle (obstacle) > pad > GS > RRLS > overlays; stack up or hide
{
  const overlap = (a, b) => Math.abs(a.x - b.x) * 2 < a.w + b.w && Math.abs(a.cy + a.dy - (b.cy + b.dy)) * 2 < a.h + b.h;
  const station = (role, x, cy, label = role.toUpperCase()) => ({role, x, cy, ...labelBox('station', label, true), priority: STATION_PRIORITY[role]});
  // The owner's default view: GS and Pad a few pixels apart.
  const pad = station('pad', 195, 318, 'Pad'), gs = station('gs', 186, 312, 'GS');
  declutterLabels([gs, pad]);
  assert.equal(pad.dy, 0, 'the pad keeps its place');
  assert(gs.dy < 0 && !gs.hidden && !overlap(gs, pad), `the GS badge stacks above the pad's (lift ${-gs.dy} px)`);
  // Its last lift is tried first (no jumping between frames), and a free label stays put.
  const again = [station('gs', 186, 312, 'GS'), station('pad', 195, 318, 'Pad')];again[0].dy = gs.dy;declutterLabels(again);
  assert.equal(again.find(i => i.role === 'gs').dy, gs.dy);
  const alone = station('rrls', 360, 336, 'RRLS');declutterLabels([alone]);assert.equal(alone.dy, 0);
  // Nothing covers the rocket: a label on it lifts clear.
  const onRocket = station('rrls', 100, 100, 'RRLS');declutterLabels([onRocket], [{x: 100, y: 100, w: 30, h: 34}]);
  assert(onRocket.dy <= -25 && !onRocket.hidden);
  // A crowd: priority order holds; what has no place hides (lowest first), the pad never loses to an overlay.
  const crowd = [{x: 50, cy: 50, w: 60, h: 17, priority: 4.5}, ...Array.from({length: 5}, (_, i) => ({x: 50, cy: 50 + i, w: 60, h: 17, priority: 5})), station('pad', 50, 52, 'Pad')];
  declutterLabels(crowd);
  assert.equal(crowd[0].priority, STATION_PRIORITY.pad, 'sorted by priority');assert.equal(crowd[0].dy, 0);
  assert(crowd.filter(i => !i.hidden).length === 4 && crowd.filter(i => i.hidden).every(i => i.priority === 5), 'four rows fit; the rest hide');
  for (const a of crowd) for (const b of crowd) if (a !== b && !a.hidden && !b.hidden) assert(!overlap(a, b), 'no two shown labels overlap');
  assert(STATION_PRIORITY.pad < STATION_PRIORITY.gs && STATION_PRIORITY.gs < STATION_PRIORITY.rrls);
  console.log('PASS 3D labels declutter: pad > GS > RRLS > overlays, stacked with a leader or hidden, the rocket never covered');
}

// ---- 3D station badges: markers a few metres apart share one badge; shown badges never overlap
{
  const overlap = (a, b) => Math.abs(a.x - b.x) * 2 < a.w + b.w && Math.abs(a.cy + a.dy - (b.cy + b.dy)) * 2 < a.h + b.h;
  // The layout renderLabels does: group, then one item per group, decluttered.
  const layout = stations => {
    const groups = groupStationLabels(stations.map(s => ({...s, ...labelBox('station', s.label, true), priority: STATION_PRIORITY[s.role]})));
    const items = groups.map(g => ({x: g[0].x, cy: g[0].y, roles: g.map(m => m.role), ...labelBox('station', g.map(m => [m.label, true])), priority: g[0].priority}));
    return declutterLabels(items);
  };
  // Pad, GS and RRLS within a few metres (a few px apart at a typical zoom): one badge, pad first.
  const close = layout([{role: 'rrls', label: 'RRLS', x: 202, y: 300}, {role: 'gs', label: 'GS', x: 196, y: 306}, {role: 'pad', label: 'Pad', x: 200, y: 302}]);
  assert.equal(close.length, 1, 'one combined badge');
  assert.deepEqual(close[0].roles, ['pad', 'gs', 'rrls']);
  assert(close[0].w > labelBox('station', 'Pad', true).w + labelBox('station', 'RRLS', true).w, 'wide enough for every name');
  // Badges that would overlap (points further apart than STATION_GROUP_PX): combined, never hidden.
  const touching = layout([{role: 'pad', label: 'Pad', x: 200, y: 300}, {role: 'gs', label: 'GS', x: 250, y: 330}]);
  assert.equal(touching.length, 1);assert.deepEqual(touching[0].roles, ['pad', 'gs']);assert(!touching[0].hidden);
  // Apart on screen: separate badges that do not overlap.
  const apart = layout([{role: 'pad', label: 'Pad', x: 200, y: 300}, {role: 'gs', label: 'GS', x: 330, y: 304}, {role: 'rrls', label: 'RRLS', x: 60, y: 298}]);
  assert.equal(apart.length, 3);
  for (const a of apart) for (const b of apart) if (a !== b) assert(!a.hidden && !b.hidden && !overlap(a, b), `${a.roles} and ${b.roles} badges do not overlap`);
  // Many positions around: whatever is shown never overlaps.
  for (let k = 0; k < 200; k++) {
    const r = i => 200 + Math.sin(k * 7.1 + i * 3.3) * 60;
    const out = layout(['pad', 'gs', 'rrls'].map((role, i) => ({role, label: role === 'pad' ? 'Pad' : role.toUpperCase(), x: r(i), y: r(i + 5)})));
    for (const a of out) for (const b of out) if (a !== b && !a.hidden && !b.hidden) assert(!overlap(a, b));
    assert(out.every(i => !i.hidden), 'no station badge hides: close ones combine');
  }
  // Style: no dashed label borders anywhere (the construction-tape look); badges in the theme's panel colours.
  assert(!/dashed/.test(LABEL_CSS), 'no dashed borders in the label styles');
  assert(/var\(--gs26-panel-background/.test(LABEL_CSS) && /var\(--gs26-app-text/.test(LABEL_CSS), 'theme panel colours');
  const html = stationBadgeHtml([{role: 'pad', label: 'Pad', live: false}, {role: 'gs', label: 'GS', live: true}]);
  assert(!/dashed/.test(html) && (html.match(/<b /g) || []).length === 2 && /data-live="true"/.test(html) && /data-live="false"/.test(html));
  assert(html.includes(STATION_GLYPHS.pad) && html.includes(STATION_GLYPHS.gs), 'each part shows its shared glyph');
  const src = fs.readFileSync(new URL('../station_ui/rendering/three/map-3d.js', import.meta.url), 'utf8');
  assert(!/dashed #/.test(src), 'no label is given a dashed border at render time');
  assert(ROCKET_GROUNDED_M > 0 && ROCKET_STAND_PX > 0);
  console.log('PASS 3D station badges: close markers share one badge, shown badges never overlap, no dashed borders');
}

// ---- replaced objects: geometry and textures freed at once, materials after the next frame
{
  const disposed = new Set(), watch = o => {o.addEventListener('dispose', () => disposed.add(o));return o;};
  const map = watch(new T.Texture()), shared = watch(new T.MeshBasicMaterial({map})), line = watch(new T.LineBasicMaterial());
  const g1 = watch(new T.SphereGeometry(1)), g2 = watch(new T.BoxGeometry()), g3 = watch(new T.BufferGeometry());
  const group = new T.Group();group.add(new T.Mesh(g1, shared), new T.Mesh(g2, shared), new T.Line(g3, line));
  const retired = [];retireTree(group, retired);
  assert([g1, g2, g3, map].every(o => disposed.has(o)), 'geometry and textures go at once');
  assert(!disposed.has(shared) && !disposed.has(line), 'materials wait for the next frame (their programs stay for the replacements)');
  assert.deepEqual(retired, [shared, line], 'a shared material is kept once');
  flushRetired(retired);
  assert(disposed.has(shared) && disposed.has(line) && retired.length === 0, 'the frame after: disposed');
  // No frame for a long time (a hidden page): the list stays bounded, the oldest go first.
  const many = Array.from({length: RETIRED_MAX + 5}, () => watch(new T.MeshBasicMaterial()));
  for (const m of many) retireTree(new T.Mesh(new T.BufferGeometry(), m), retired);
  assert.equal(retired.length, RETIRED_MAX);assert(many.slice(0, 5).every(m => disposed.has(m)) && !disposed.has(many[5]));
  flushRetired(retired);
  console.log('PASS replaced 3D objects keep their materials until the next frame (no shader program deleted and compiled again)');
}

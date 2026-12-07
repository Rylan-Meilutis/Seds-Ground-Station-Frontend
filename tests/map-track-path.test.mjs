// The maps' flight track through the shared path module (station_ui/rendering/three/trajectory-path.js
// PhasedTrack, docs/trajectory-paths.md): the 2D map, the 3D map and Mission Live draw the same
// curve; a growing track is appended to, never rebuilt; the phase runs are the station's.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import test from 'node:test';
import {PhasedTrack, TrajectoryModel, localFrame, phaseRuns} from '../station_ui/rendering/three/trajectory-path.js';
import {gpsToLocal} from '../station_ui/rendering/three/replay-scene.js';

const fixture = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/${name}.json`, import.meta.url), 'utf8'));
const flight = fixture('replay-trajectory/flight');
const live = fixture('flight-phases/live');
const vertices = buf => Array.from(buf.positions.subarray(0, buf.count * 3));

// The 2D map's GeoJSON builder, as the app joins static/ground_map/ (one classic script in parts).
const source = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(new URL(f, d), 'utf8')).join(''))(new URL('../static/ground_map/', import.meta.url));
const box2d = {isUsableLatLng: (a, b) => Number.isFinite(a) && Number.isFinite(b) && Math.abs(a) <= 90 && Math.abs(b) <= 180};
vm.runInNewContext(source.slice(source.indexOf('const GS26_PHASE_COLORS'), source.indexOf('function syncGroundMapFlightTrack')) + ';this.fc=flightTrackFeatureCollection;', box2d);

test('the 2D map, the 3D map and Mission Live draw the same curve through the same samples', () => {
  const frame = localFrame({lat: flight.points[0].latitude, lon: flight.points[0].longitude, alt_m: flight.points[0].altitude_m});
  // Mission Live: the programme trajectory's points through TrajectoryModel (one FlownTrack a stage).
  const model = new TrajectoryModel();
  model.ingest({cycle: 'c', pad: {lat: frame.origin.lat, lon: frame.origin.lon, alt_m: frame.origin.alt_m},
    points: flight.points.map(p => ({t_ms: p.timestamp_ms, lat: p.latitude, lon: p.longitude, alt_m: p.altitude_m}))});
  const mission = model.tracks.get(model.primary).buffer;
  // The maps: the station's track (one span: only its first point has break_before).
  const maps = new PhasedTrack({frame});
  assert.equal(maps.sync(flight), 'appended');
  assert.equal(maps.spans.length, 1);
  assert.deepEqual(vertices(maps.spans[0].track.buffer), vertices(mission), 'identical vertices');
  assert.deepEqual(Array.from(maps.spans[0].track.buffer.times.subarray(0, mission.count)), Array.from(mission.times.subarray(0, mission.count)));
  assert.ok(mission.count > flight.points.length * 4, 'smoothed between the samples, not straight segments');

  // 2D: the GeoJSON lines are those vertices, through the PhasedTrack's own frame, run by run.
  const paths2d = new PhasedTrack();paths2d.sync(flight);
  const lines = box2d.fc(flight, paths2d).features.filter(f => f.geometry.type === 'LineString');
  const all = [];for (const [i, f] of lines.entries()) all.push(...(i ? f.geometry.coordinates.slice(1) : f.geometry.coordinates));
  assert.equal(all.length, mission.count, 'every vertex once (runs share their boundary)');
  for (let i = 0; i < mission.count; i++) {
    const g = frame.toGeo(mission.positions[i * 3], mission.positions[i * 3 + 1], mission.positions[i * 3 + 2]);
    assert.ok(Math.abs(g.lon - all[i][0]) < 1e-8 && Math.abs(g.lat - all[i][1]) < 1e-8, `vertex ${i}`);
  }

  // 3D: the scene's own frame (gpsToLocal around its origin) gives the same curve in its metres.
  const origin = [flight.points[0].latitude, flight.points[0].longitude, flight.points[0].altitude_m];
  const paths3d = new PhasedTrack({frame: {toLocal: (lat, lon, alt) => {const l = gpsToLocal([lat, lon, alt], origin);return l && [l[0], -l[2], l[1]];}}});
  paths3d.sync(flight);
  const v3 = paths3d.spans[0].track.buffer;
  assert.equal(v3.count, mission.count);
  for (let i = 0; i < v3.count; i++) {
    // Within the curvature of the Earth (the 3D frame is not flat): a few metres over kilometres.
    const d = Math.hypot(...[0, 1, 2].map(k => v3.positions[i * 3 + k] - mission.positions[i * 3 + k]));
    assert.ok(d < 3, `3D vertex ${i} within ${d} m`);
  }
});

test('runs are the station phase runs: shared boundaries, recording breaks, one-sample runs', () => {
  const paths = new PhasedTrack();paths.sync(flight);
  const runs = paths.runs(), want = phaseRuns(flight.points, flight.phases);
  assert.deepEqual(runs.map(r => r.phase), want.map(r => r.phase));
  for (let i = 1; i < runs.length; i++) assert.equal(runs[i].from, runs[i - 1].to, 'consecutive runs share a vertex');
  const track = paths.spans[0].track;
  for (const [i, r] of runs.entries()) {
    assert.equal(track.buffer.times[r.from], want[i].points[0].timestamp_ms, `run ${i} starts at its first point`);
    assert.equal(track.buffer.times[r.to], want[i].points.at(-1).timestamp_ms, `run ${i} ends at its last point`);
  }
  const broken = {phases: [{phase: 'boost', start_ms: 0, end_ms: null}], points: [
    {timestamp_ms: 0, latitude: 1, longitude: 1, altitude_m: 1}, {timestamp_ms: 1000, latitude: 1, longitude: 1.0001, altitude_m: 2},
    {timestamp_ms: 9000, latitude: 1, longitude: 1.001, altitude_m: 3, break_before: true}]};
  const b = new PhasedTrack();b.sync(broken);
  assert.equal(b.spans.length, 2, 'a recording break starts a new span: the path does not join across it');
  assert.deepEqual(b.runs().map(r => [r.span, r.to - r.from + 1 > 1]), phaseRuns(broken.points, broken.phases).map((r, i) => [i, r.points.length > 1]));
  const live2 = new PhasedTrack();live2.sync(live);
  assert.deepEqual(live2.runs().map(r => r.phase), phaseRuns(live.points, live.phases).map(r => r.phase));
});

test('a growing track is appended to: frozen vertices stay, each update writes only its tail', () => {
  const paths = new PhasedTrack();
  const grown = n => ({...flight, points: flight.points.slice(0, n)});
  paths.sync(grown(20));
  const buf = paths.spans[0].track.buffer;
  buf.take();
  let before = vertices(buf);
  for (let n = 21; n <= flight.points.length; n++) {
    const writes = buf.writes, frozen = paths.spans[0].track.frozenVertexCount;
    assert.equal(paths.sync(grown(n)), 'appended');
    const {from} = buf.take();
    assert.ok(from >= frozen, 'nothing before the frozen history is written again');
    assert.ok(buf.writes - writes <= 3 * 40 + 1, `a few segments written per update, not the path (${buf.writes - writes})`);
    assert.deepEqual(vertices(buf).slice(0, from * 3), before.slice(0, from * 3), 'earlier vertices unchanged');
    before = vertices(buf);
  }
  // The whole track at once gives the same path.
  const once = new PhasedTrack();once.sync(flight);
  assert.deepEqual(vertices(once.spans[0].track.buffer), vertices(buf));
  assert.equal(paths.sync(flight), 'unchanged', 'the same reply again changes nothing');
});

test('only the changed vertices are converted for the 2D map', () => {
  let conversions = 0;
  const frame = localFrame({lat: flight.points[0].latitude, lon: flight.points[0].longitude, alt_m: 0});
  const counted = {toLocal: frame.toLocal, toGeo: (...a) => {conversions++;return frame.toGeo(...a);}};
  const paths = new PhasedTrack({frame: counted});
  paths.sync({...flight, points: flight.points.slice(0, 100)});paths.geoRuns();
  const first = conversions;
  paths.sync(flight);conversions = 0;paths.geoRuns();
  const total = paths.spans[0].track.buffer.count;
  assert.ok(first > 0 && conversions < total - first + 3 * 40 + 2, `${conversions} of ${total} vertices converted for the new points`);
  conversions = 0;paths.geoRuns();
  assert.equal(conversions, 0, 'nothing new, nothing converted');
});

test('another flight, a replay cursor moved back or recoloured history start again', () => {
  const paths = new PhasedTrack();
  assert.equal(paths.sync(flight), 'appended');
  const v = paths.version;
  assert.equal(paths.sync(flight, flight.points[50].timestamp_ms), 'reset', 'replay cursor moved back');
  assert.ok(paths.version > v);
  assert.equal(paths.sampleCount, 51);
  assert.equal(paths.sync(flight, flight.points[80].timestamp_ms), 'appended', 'and forward again appends');
  const moved = {...flight, points: flight.points.map((p, i) => i === 0 ? {...p, latitude: p.latitude + 0.001} : p)};
  assert.equal(paths.sync(moved), 'reset', 'another track');
  // The live segment closing (end_ms set) moves no drawn point: kept. A phase boundary moving earlier recolours: again.
  const open = {...live, phases: live.phases.map((s, i) => i === live.phases.length - 1 ? {...s, end_ms: null} : s)};
  assert.equal(paths.sync(open), 'reset');
  assert.equal(paths.sync({...open, phases: open.phases.map((s, i) => i === open.phases.length - 1 ? {...s, end_ms: s.start_ms + 1e9} : s)}), 'unchanged');
  const pts = live.points.map(p => { const {phase, ...rest} = p; return rest; });
  const unlabelled = {...live, points: pts};
  assert.equal(paths.sync(unlabelled), 'reset');
  const shifted = {...unlabelled, phases: unlabelled.phases.map((s, i) => i === 1 ? {...s, start_ms: s.start_ms - 1} : s)};
  assert.equal(paths.sync(shifted), 'unchanged', 'no drawn point changes phase');
  const recoloured = {...unlabelled, phases: unlabelled.phases.map(s => s.phase === 'coast' ? {...s, phase: 'boost'} : s)};
  assert.equal(paths.sync(recoloured), 'reset', 'a drawn point changes phase');
  assert.equal(paths.sync(null), 'reset');
  assert.equal(paths.spans.length, 0);
});

test('unusable or out-of-order points are left out', () => {
  const paths = new PhasedTrack();
  const pts = flight.points.slice(0, 10).map(p => ({...p, break_before: false}));
  paths.sync({points: [...pts.slice(0, 5), {...pts[5], altitude_m: NaN}, {...pts[3], timestamp_ms: pts[3].timestamp_ms}, ...pts.slice(6)], phases: flight.phases});
  assert.equal(paths.sampleCount, 9);
});

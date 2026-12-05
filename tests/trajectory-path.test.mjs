// Flight path rules shared by Mission Live's trajectory view and the map path layers
// (station_ui/rendering/three/trajectory-path.js, docs/trajectory-paths.md).
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  FlownTrack, PathBuffer, PredictionEaser, GrowthClock, TrajectoryModel, clipAfter, joinPrediction,
  localFrame, pointAt, sampleVelocity, trajectoryActive,
} from '../station_ui/rendering/three/trajectory-path.js';

const G = 9.81;
// A ballistic arc: 200 m/s up, 40 m/s east.
const truth = t => [40 * t, 0, Math.max(0, 200 * t - G * t * t / 2)];
const sample = s => ({t_ms: s * 1000, pos: truth(s)});
const vertices = buf => Array.from({length: buf.count}, (_, i) => [buf.positions[i * 3], buf.positions[i * 3 + 1], buf.positions[i * 3 + 2], buf.times[i]]);

test('sparse, irregular samples give a smooth arc that never overshoots them', () => {
  const times = [0, 0.3, 1.1, 1.4, 2.9, 3.0, 4.7, 7.5, 9.0, 12.2, 16.0, 20.1, 21.0, 24.4, 28.9, 33.0, 37.5];
  const track = new FlownTrack();
  for (const s of times) assert.equal(track.add(sample(s)), 'appended');
  const v = vertices(track.buffer);
  const peak = Math.max(...times.map(s => truth(s)[2]));
  for (const [e, , u, t] of v) {
    assert.ok(u <= peak + 1e-3, `no overshoot above the highest sample (${u} > ${peak})`);
    assert.ok(u >= -1e-3, 'never under the ground');
    assert.ok(Math.abs(u - truth(t / 1000)[2]) < 60, `close to the real arc at ${t}`);
    assert.ok(Math.abs(e - truth(t / 1000)[0]) < 1, 'east is linear and stays so');
  }
  // Within each segment the height stays between its samples where they are monotone (no zigzag).
  for (let i = 0; i + 1 < times.length; i++) {
    const a = truth(times[i])[2], b = truth(times[i + 1])[2];
    if ((times[i + 1] <= 200 / G) === (times[i] <= 200 / G)) {
      for (const [, , u, t] of v) if (t > times[i] * 1000 && t < times[i + 1] * 1000) {
        assert.ok(u >= Math.min(a, b) - 1e-3 && u <= Math.max(a, b) + 1e-3, `segment ${i} monotone`);
      }
    }
  }
  // No kinks: consecutive directions turn gently everywhere.
  let worst = 0;
  for (let i = 1; i + 1 < v.length; i++) {
    const d1 = [v[i][0] - v[i - 1][0], v[i][2] - v[i - 1][2]], d2 = [v[i + 1][0] - v[i][0], v[i + 1][2] - v[i][2]];
    const n1 = Math.hypot(...d1), n2 = Math.hypot(...d2);
    if (n1 < 1e-6 || n2 < 1e-6) continue;
    worst = Math.max(worst, Math.acos(Math.max(-1, Math.min(1, (d1[0] * d2[0] + d1[1] * d2[1]) / (n1 * n2)))));
  }
  assert.ok(worst < 0.35, `largest turn between vertices ${worst} rad`);
});

test('a reported velocity is the tangent, kept inside the monotone region', () => {
  const track = new FlownTrack();
  for (const s of [0, 2, 4]) track.add({...sample(s), vel: [40, 0, 200 - G * s]});
  const mid = track.positionAt(1000);
  assert.ok(Math.abs(mid[2] - truth(1)[2]) < 2, `velocity-guided midpoint ${mid[2]} vs ${truth(1)[2]}`);
});

test('a late packet in the unconfirmed tail is inserted; older ones never redraw frozen history', () => {
  const track = new FlownTrack({settle: 2});
  for (const s of [0, 1, 2, 3, 4, 5, 7]) track.add(sample(s));
  const frozenCount = track.frozenVertexCount;
  assert.ok(frozenCount > 0);
  const before = track.buffer.positions.slice(0, frozenCount * 3);
  assert.equal(track.add(sample(6)), 'inserted', 'inside the tail');
  assert.deepEqual(track.buffer.positions.slice(0, frozenCount * 3), before, 'frozen vertices unchanged');
  const frozenNow = track.frozenVertexCount, kept = track.buffer.positions.slice(0, frozenNow * 3);
  assert.equal(track.add(sample(1.5)), 'late', 'older than the frozen history');
  assert.equal(track.lateFrozen.length, 1);
  assert.deepEqual(track.buffer.positions.slice(0, frozenNow * 3), kept);
  assert.equal(track.add(sample(6)), 'duplicate');
  assert.deepEqual(track.t, [0, 1, 2, 3, 4, 5, 6, 7].map(s => s * 1000), 'time order');
});

test('an append rewrites only the tail: cost does not grow with the history', () => {
  const track = new FlownTrack({settle: 2, stepMs: 50, maxSteps: 40});
  let worst = 0, lastFrom = 0;
  for (let i = 0; i < 3000; i++) {
    const writes = track.buffer.writes;
    track.add({t_ms: i * 250, pos: [i, 0, i % 7]});
    worst = Math.max(worst, track.buffer.writes - writes);
    const {from, count} = track.buffer.take();
    if (i > 10) assert.ok(count - from <= 5 * 3 + 1, `dirty range ${count - from} at ${i}`);
    assert.ok(i < 4 || from >= lastFrom, 'the dirty range only moves forward');
    lastFrom = from;
  }
  assert.ok(worst <= (2 + 1) * 5 + 1, `at most the tail segments per append (${worst})`);
  assert.equal(track.buffer.count, (3000 - 1) * 5 + 1);
});

test('PathBuffer grows by doubling and reports what to upload', () => {
  const b = new PathBuffer(2);
  b.push(0, 0, 0, 0); b.push(1, 0, 0, 1); b.take();
  b.push(2, 0, 0, 2);
  assert.deepEqual(b.take(), {from: 2, count: 3, grew: true});
  b.truncate(1); b.push(9, 0, 0, 5);
  assert.deepEqual(b.take(), {from: 1, count: 2, grew: false});
  assert.equal(b.indexAt(4), 0); assert.equal(b.indexAt(5), 1); assert.equal(b.indexAt(-1), -1);
});

test('the prediction is drawn only beyond the last real point', () => {
  const pred = [0, 1000, 2000, 3000].map(t => ({t_ms: t, pos: [t, 0, 0]}));
  const clipped = clipAfter(pred, 1500);
  assert.deepEqual(clipped.map(p => p.t_ms), [1500, 2000, 3000]);
  assert.deepEqual(clipped[0].pos, [1500, 0, 0]);
  assert.deepEqual(clipAfter(pred, 3000), []);
});

test('the joined prediction starts at the rocket with its tangent and fades into the raw path', () => {
  const head = {t_ms: 10_000, pos: [400, 0, 1500], vel: [0.04, 0, 0.1]};
  // A prediction made earlier, off by 30 m and pointing elsewhere.
  const raw = Array.from({length: 30}, (_, i) => ({t_ms: 8000 + i * 1000, pos: [430 + (i - 2) * 30, 0, 1500 + (i - 2) * 60]}));
  const joined = joinPrediction(raw, head, {blendMs: 4000});
  assert.deepEqual(joined[0].pos, head.pos, 'C0 at the rocket');
  const dt = joined[1].t_ms - joined[0].t_ms;
  const tangent = [0, 1, 2].map(k => (joined[1].pos[k] - joined[0].pos[k]) / dt);
  for (let k = 0; k < 3; k++) assert.ok(Math.abs(tangent[k] - head.vel[k]) < 0.01, `tangent axis ${k}: ${tangent[k]} vs ${head.vel[k]}`);
  for (const p of joined) assert.ok(p.t_ms >= head.t_ms);
  const far = joined.filter(p => p.t_ms >= head.t_ms + 4000);
  for (const p of far) assert.deepEqual(p.pos, pointAt(raw, p.t_ms), 'unchanged after the blend window');
  // Gentle: no step between neighbours bigger than the raw path's own.
  for (let i = 1; i < joined.length; i++) {
    const step = Math.hypot(...[0, 1, 2].map(k => joined[i].pos[k] - joined[i - 1].pos[k])) / (joined[i].t_ms - joined[i - 1].t_ms);
    assert.ok(step < 0.2, `speed ${step} m/ms at ${joined[i].t_ms}`);
  }
});

test('one prediction eases into the next instead of snapping', () => {
  const a = Array.from({length: 11}, (_, i) => ({t_ms: i * 1000, pos: [i * 100, 0, 0]}));
  const b = Array.from({length: 11}, (_, i) => ({t_ms: i * 1000, pos: [i * 100, 0, 200]}));
  const easer = new PredictionEaser({durationMs: 300});
  easer.set(a, 0);
  assert.equal(easer.animating(0), false, 'the first prediction just appears');
  easer.set(b, 1000);
  assert.equal(easer.sample(1000).points[5].pos[2], 0, 'starts where it was');
  const mid = easer.sample(1150);
  assert.ok(mid.animating && mid.points[5].pos[2] > 0 && mid.points[5].pos[2] < 200, 'in between');
  assert.equal(easer.sample(1300).points[5].pos[2], 200);
  assert.equal(easer.animating(1300), false);
  // Retargeting mid-way starts from what is on screen, not from the old target.
  easer.set(a, 1100);
  const shown = easer.sample(1100).points[5].pos[2];
  assert.ok(shown > 0 && shown < 200, 'continues from the displayed blend');
});

test('the displayed head runs on to each delivery evenly', () => {
  const clock = new GrowthClock({maxMs: 600});
  clock.update(1000, 0);
  assert.equal(clock.time(0), 1000);
  clock.update(1500, 500);
  assert.equal(clock.time(500), 1000, 'no jump when the new sample arrives');
  assert.equal(clock.time(750), 1250);
  assert.ok(clock.animating(750));
  assert.equal(clock.time(1000), 1500);
  assert.equal(clock.animating(1000), false);
  clock.update(1400, 1100);
  assert.equal(clock.time(1100), 1500, 'an older head never moves it back');
});

test('layout switch: the trajectory shows once the rocket is off the ground', () => {
  assert.equal(trajectoryActive({phase: 'Armed'}), false);
  assert.equal(trajectoryActive({phase: 'Launch', altitudeAbovePadM: 5}), false, 'still at the pad');
  assert.equal(trajectoryActive({phase: 'Launch', altitudeAbovePadM: 45, liftoffAltitudeM: 30}), true);
  assert.equal(trajectoryActive({phase: 'InFlight'}), true);
  assert.equal(trajectoryActive({phase: 'Landed'}), true, 'stays for the landing');
  assert.equal(trajectoryActive({phase: 'InFlight', testFire: true}), false);
  assert.equal(trajectoryActive({phase: 'Idle', altitudeAbovePadM: 500}), false);
});

const pad = {lat: 43, lon: -78, alt_m: 200};
const frame = localFrame(pad);
const geo = (e, n, u) => frame.toGeo(e, n, u);
function reply(extra = {}) {
  return {
    schema: 'gs26.program_trajectory', version: 1, cycle: 1, reset: false, cursor: '1.0', pad,
    config: {liftoff_altitude_m: 30, stages: [{id: 'stage-1', label: 'Single stage', separates: false, tracked: false}],
      events: [{id: 'recovery-0', kind: 'drogue', label: 'Drogue', stage_id: 'stage-1'}, {id: 'recovery-1', kind: 'main', label: 'Main', stage_id: 'stage-1'}]},
    points: [], events: [], predicted: null, ...extra,
  };
}
const pt = (s, track) => { const [e, n, u] = truth(s), g = geo(e, n, u); return {t_ms: s * 1000, lat: g.lat, lon: g.lon, alt_m: g.alt_m, ...(track ? {track} : {})}; };

test('the model builds tracks from deltas and starts over on a new cycle', () => {
  const model = new TrajectoryModel();
  assert.equal(model.ingest(null), false);
  assert.ok(model.ingest(reply({reset: true, points: [0, 1, 2].map(s => pt(s)), cursor: '1.3'})));
  assert.equal(model.tracks.get('stage-1').length, 3);
  assert.ok(Math.abs(model.altitudeAbovePad() - truth(2)[2]) < 0.01);
  assert.ok(model.ingest(reply({points: [pt(3)], cursor: '1.4'})));
  assert.equal(model.ingest(reply({points: [pt(3)], cursor: '1.4'})), false, 'nothing new, nothing to draw');
  assert.equal(model.cursor, '1.4');
  model.ingest(reply({cycle: 2, reset: true, points: [pt(0)]}));
  assert.equal(model.tracks.get('stage-1').length, 1);
});

test('events: observed on the track when reached, predicted ones ghosted and only for configured kinds', () => {
  const model = new TrajectoryModel();
  const apex = 200 / G;
  const predicted = {computed_ms: 5000, points: Array.from({length: 60}, (_, i) => pt(5 + i)),
    events: [{kind: 'apogee', ...pt(apex)}, {kind: 'drogue', ...pt(apex + 1.5)}, {kind: 'reefing', ...pt(30)}, {kind: 'main', ...pt(60)}]};
  model.ingest(reply({reset: true, points: [0, 1, 2, 3, 4, 5].map(s => pt(s)),
    events: [{id: 'liftoff', kind: 'liftoff', label: 'Liftoff', stage_id: 'stage-1', t_ms: 0, ...geo(0, 0, 0)}], predicted}));
  const head = model.tracks.get('stage-1').head();
  const joined = new Map([['stage-1', joinPrediction(model.predictedPoints(), head)]]);
  let placed = model.placeEvents(Infinity, joined);
  assert.deepEqual(placed.map(e => [e.kind, e.state]), [['liftoff', 'observed'], ['apogee', 'predicted'], ['drogue', 'predicted'], ['main', 'predicted']],
    'reefing is not a configured event here');
  assert.ok(placed.find(e => e.kind === 'drogue').label.startsWith('Predicted'));
  // The flight reaches apogee and the drogue: the real ones replace the ghosts.
  const pts = []; for (let s = 6; s <= 23; s++) pts.push(pt(s));
  model.ingest(reply({points: pts, predicted, events: [
    {id: 'liftoff', kind: 'liftoff', label: 'Liftoff', stage_id: 'stage-1', t_ms: 0},
    {id: 'apogee', kind: 'apogee', label: 'Apogee', stage_id: 'stage-1', t_ms: Math.round(apex * 1000)},
    {id: 'recovery-0', kind: 'drogue', label: 'Drogue', stage_id: 'stage-1', t_ms: 22_000}]}));
  placed = model.placeEvents(21_000, new Map());
  assert.ok(!placed.some(e => e.kind === 'drogue'), 'not shown before the displayed path reaches it');
  placed = model.placeEvents(Infinity, new Map());
  const apogee = placed.find(e => e.kind === 'apogee');
  assert.equal(apogee.state, 'observed');
  assert.ok(Math.abs(apogee.pos[2] - truth(apex)[2]) < 30, 'on the track at its time');
  assert.equal(placed.filter(e => e.kind === 'drogue').length, 1);
  assert.equal(placed.find(e => e.kind === 'drogue').state, 'observed');
  assert.equal(placed.find(e => e.kind === 'main').state, 'predicted');
});

test('two stages: each stage has its own track from the separation on', () => {
  const model = new TrajectoryModel();
  const config = {liftoff_altitude_m: 30, events: [],
    stages: [{id: 'booster', label: 'Booster', separates: true, tracked: true}, {id: 'sustainer', label: 'Sustainer', separates: false, tracked: false}]};
  const sep = {id: 'separation:booster', kind: 'separation', label: 'Booster separation', stage_id: 'booster', t_ms: 4000, ...pt(4)};
  delete sep.track;
  model.ingest(reply({reset: true, config, points: [0, 1, 2, 3, 4].map(s => pt(s, 'sustainer'))}));
  assert.deepEqual([...model.tracks.keys()], ['sustainer']);
  const booster = s => { const [e, n, u] = truth(4), g = geo(e - (s - 4) * 15, n, u - (s - 4) ** 2 * 20); return {t_ms: s * 1000, lat: g.lat, lon: g.lon, alt_m: g.alt_m, track: 'booster'}; };
  model.ingest(reply({config, events: [sep], points: [5, 6].map(s => pt(s, 'sustainer')).concat([5, 6, 7].map(booster))}));
  assert.deepEqual(model.stageIds(), ['booster', 'sustainer']);
  const b = model.tracks.get('booster'), s = model.tracks.get('sustainer');
  assert.equal(b.startT, 4000, 'the booster track starts at the separation');
  const at = s.positionAt(4000);
  for (let k = 0; k < 3; k++) assert.ok(Math.abs(b.positionAt(4000)[k] - at[k]) < 0.5, 'where it left the stack');
  assert.ok(b.positionAt(7000)[2] < s.positionAt(6000)[2], 'and then its own path');
  const placed = model.placeEvents(Infinity, new Map());
  assert.deepEqual(placed.map(e => [e.kind, e.stage_id]), [['separation', 'booster']]);
});

test('the station\'s contract fixtures decode into the model', async () => {
  const fs = await import('node:fs');
  const read = name => JSON.parse(fs.readFileSync(new URL(`./fixtures/backend-contract/program/${name}.json`, import.meta.url)));
  const one = new TrajectoryModel();
  assert.ok(one.ingest(read('trajectory')));
  assert.equal(one.cursor, read('trajectory').cursor);
  assert.ok(one.tracks.get('stage-1').length > 10);
  assert.ok(one.altitudeAbovePad() > 100);
  const head = one.tracks.get('stage-1').head();
  const joined = joinPrediction(one.predictedPoints(), head);
  assert.deepEqual(joined[0].pos, head.pos);
  const placed = one.placeEvents(Infinity, new Map([['stage-1', joined]]));
  assert.deepEqual(placed.filter(e => e.state === 'observed').map(e => e.kind), ['liftoff', 'apogee', 'drogue']);
  assert.ok(placed.some(e => e.kind === 'main' && e.state === 'predicted'), 'the predictor\'s main deployment, ghosted');
  assert.equal(trajectoryActive({phase: 'InFlight', altitudeAbovePadM: one.altitudeAbovePad(), liftoffAltitudeM: one.config.liftoff_altitude_m}), true);
  const two = new TrajectoryModel();
  two.ingest(read('trajectory-two-stage'));
  assert.deepEqual(two.stageIds(), ['booster', 'sustainer']);
  assert.ok(two.tracks.get('booster').length >= 3 && two.tracks.get('sustainer').length > 10);
  const sep = two.events.find(e => e.kind === 'separation');
  assert.equal(two.tracks.get('booster').startT, sep.t_ms, 'the booster leaves from its separation');
});

test('a point\'s measured velocity (east/north/up or north/east/down) becomes the curve\'s tangent', () => {
  assert.deepEqual(sampleVelocity({velocity_ned: [3, 4, -50]}), [4, 3, 50]);
  assert.deepEqual(sampleVelocity({vel: [1, 2, 3], velocity_ned: [9, 9, 9]}), [1, 2, 3]);
  assert.equal(sampleVelocity({velocity_ned: [1, null, 2]}), null);
  // Three sparse fixes on a ballistic arc: with their velocities the midpoint follows the arc.
  const model = new TrajectoryModel(), with_ = [0, 4, 8].map(s => { const [e, n, u] = truth(s), g = geo(e, n, u); return {t_ms: s * 1000, lat: g.lat, lon: g.lon, alt_m: g.alt_m, track: 'stage-1', velocity_ned: [0, 40, -(200 - G * s)]}; });
  model.ingest(reply({reset: true, points: with_}));
  const mid = model.tracks.get('stage-1').positionAt(2000)[2];
  assert.ok(Math.abs(mid - truth(2)[2]) < 5, `with velocities ${mid} vs ${truth(2)[2]}`);
});

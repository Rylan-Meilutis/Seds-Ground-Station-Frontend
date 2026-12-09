// The 3D replay page's player (src/telemetry_dashboard/replay/replay_map.js) without a browser:
// the station's recorded track (tests/fixtures/backend-contract/replay-trajectory/flight.json)
// as the page reads it at a scrub time (the rocket, T-clock, flight state, readouts), the
// timeline's events, and the clock (play, pause, speed 0.25x-16x, steps).
//
//   node tests/replay-map.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';

const root = new URL('..', import.meta.url).pathname;
const window = {};
// The classic script installs window.GS26ReplayMap (run in this realm, so its arrays compare equal).
new Function('window', fs.readFileSync(root + 'src/telemetry_dashboard/replay/replay_map.js', 'utf8'))(window);
const R = window.GS26ReplayMap;
const {formatTClock} = await import(root + 'station_ui/rendering/three/tclock.js');
const doc = JSON.parse(fs.readFileSync(root + 'tests/fixtures/backend-contract/replay-trajectory/flight.json', 'utf8'));

const m = R.model(doc);
const pad = doc.points[0], liftoff = doc.events.find(e => e.kind === 'liftoff');
// T-0 is the station's liftoff event; the span is the track's (or the recording's when given).
assert.equal(m.t0, liftoff.t_ms);
assert.equal(m.start, pad.timestamp_ms);
assert.equal(m.end, doc.points.at(-1).timestamp_ms);
assert.deepEqual(R.model(doc, {start_ms: pad.timestamp_ms - 5000, end_ms: m.end + 5000}).start, pad.timestamp_ms - 5000);
// A station-named T-0 wins over the liftoff.
assert.equal(R.model({...doc, t0_ms: liftoff.t_ms - 3000}).t0, liftoff.t_ms - 3000);

// The timeline's events are the recording's, in order, with the station's names in words.
assert.deepEqual(m.events.map(e => [e.kind, e.t, e.label]), doc.events.map(e => [e.kind, e.t_ms, e.kind[0].toUpperCase() + e.kind.slice(1)]));
// Any kind the station sends is shown (generic), a label it gives wins, an abort is red.
const extra = R.model({...doc, events: [...doc.events, {kind: 'abort', t_ms: m.start + 1000}, {kind: 'igniter_attempt', t_ms: m.start + 500, label: 'Igniter attempt 1'}]});
assert.deepEqual(extra.events.slice(0, 2).map(e => [e.label, e.color]), [['Igniter attempt 1', '#e2e8f0'], ['Abort', '#ef4444']]);

// Scrubbed to a time: the rocket between the two fixes around it, the state of the phase there.
const fmt = t => formatTClock(t - m.t0, {fractionDigits: 1});
const at = (t, expect) => {
  const r = R.readout(m, t);
  for (const [k, v] of Object.entries(expect)) assert.deepEqual(k === 'rows' ? r.rows.map(x => x.id) : r[k], v, `${k} at ${t - m.t0} ms from T-0`);
  return r;
};
const i = doc.points.findIndex(p => p.timestamp_ms > liftoff.t_ms + 20000), a = doc.points[i - 1], b = doc.points[i];
const mid = (a.timestamp_ms + b.timestamp_ms) / 2;
const r = at(mid, {phase: 'coast', state: 'Coast', rows: ['altitude', 'speed', 'vertical']});
assert.ok(Math.abs(r.fix.lat - (a.latitude + b.latitude) / 2) < 1e-9 && Math.abs(r.fix.lon - (a.longitude + b.longitude) / 2) < 1e-9, 'the rocket halfway between the fixes');
assert.equal(r.rows[0].value, `${Math.round((a.altitude_m + b.altitude_m) / 2 - pad.altitude_m).toLocaleString('en-US')} m`, 'altitude above the pad');
assert.equal(fmt(mid), 'T+ 00:' + String(Math.floor((mid - m.t0) / 1000)).padStart(2, '0') + '.' + String(Math.floor((mid - m.t0) % 1000 / 100)));
at(m.start, {phase: 'pad', state: 'Pad'});
at(liftoff.t_ms + 3000, {phase: 'boost', state: 'Boost'});
at(doc.events.find(e => e.kind === 'drogue').t_ms + 1000, {phase: 'drogue'});
at(m.end, {phase: 'landed', state: 'Landed'});
// Past the track (a recording longer than its fixes): no position, so no altitude or speed.
const after = R.model(doc, {start_ms: m.start, end_ms: m.end + 60000});
assert.deepEqual(R.readout(after, m.end + 30000).rows, []);
assert.equal(R.readout(after, m.end + 30000).fix, null);
// Imperial units follow the map's setting.
assert.match(R.readout(m, mid, {metric: false}).rows[0].value, / ft$/);
// Recorded velocity wins over the fixes' difference.
const v = R.model({points: [{timestamp_ms: 0, latitude: 31, longitude: -102, altitude_m: 900, velocity_ned: [3, 4, -12]}, {timestamp_ms: 1000, latitude: 31, longitude: -102, altitude_m: 912, velocity_ned: [3, 4, -12]}]});
assert.equal(Math.round(R.velocityAt(v, 500).speed), 13);
assert.equal(R.velocityAt(v, 500).vertical, 12);
// A recorded break is not bridged.
const gap = R.model({points: [{timestamp_ms: 0, latitude: 31, longitude: -102, altitude_m: 900}, {timestamp_ms: 20000, latitude: 31.1, longitude: -102, altitude_m: 900}]});
assert.equal(R.fixAt(gap, 10000), null);
assert.ok(R.fixAt(gap, 3000));

// The clock: play to the end and stop there, speeds 0.25x-16x, steps clamp to the recording.
const c = R.createClock(0, 10000);
c.play();c.tick(100);assert.equal(c.t, 100);
assert.equal(c.setSpeed(16), 16);c.tick(200);assert.equal(c.t, 3300);
assert.equal(c.setSpeed(0.25), 0.25);c.tick(400);assert.equal(c.t, 3400);
assert.equal(c.setSpeed(3), 2, 'the nearest offered speed');assert.equal(c.setSpeed(100), 16);
c.setSpeed(1);c.tick(5000);assert.equal(c.t, 4400, 'a stalled frame advances at most a second of wall time');
c.setSpeed(16);c.tick(1000);assert.equal(c.t, 10000);assert.equal(c.playing, false, 'stops at the end');
c.play();assert.equal(c.t, 0, 'play at the end starts again');
c.pause();c.tick(500);assert.equal(c.t, 0, 'paused does not move');
assert.equal(c.step(-1000), 0);assert.equal(c.step(10000), 10000);assert.equal(c.step(-1000), 9000);
assert.deepEqual(R.SPEEDS, [0.25, 0.5, 1, 2, 4, 8, 16]);
console.log('PASS replay map: scrub time -> rocket, T-clock, state, readouts; events from the recording; clock play/pause/speed/steps');

// The viewer's own dot and heading arrow move smoothly and cheaply (static/ground_map/15_user_motion.js,
// docs/user-motion.md): between fixes the dot glides onto the new fix without a jump and ends on it,
// dead reckoning stops at its horizon and at the fix's accuracy, a standing viewer (the same fix
// again, a steady compass) draws no frames, and the heading low-pass goes the short way round and
// settles on a step turn in a set time without overshoot. Pure math plus the 2D runtime in a VM with
// a fake clock and frame queue.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const dir = path.join(__dirname, '../static/ground_map');
const source = fs.readdirSync(dir).sort().map(f => fs.readFileSync(path.join(dir, f), 'utf8')).join('');

function runtime() {
  const clock = {now: 1_000_000};
  const frames = new Map();
  let nextId = 1;
  class FakeDate extends Date {
    constructor(...a) {super(...(a.length ? a : [clock.now]));}
    static now() {return clock.now;}
  }
  const window = {addEventListener() {}, localStorage: {getItem() {return null;}, setItem() {}}, dispatchEvent() {return true;}};
  const context = vm.createContext({window, document: {getElementById() {return null;}}, navigator: {}, console, Uint8Array,
    ArrayBuffer, URL, Headers, Response, Date: FakeDate, setTimeout: () => 0, clearTimeout() {}, setInterval: () => 0,
    clearInterval() {}, requestAnimationFrame: fn => {const id = nextId++;frames.set(id, fn);return id;},
    cancelAnimationFrame: id => frames.delete(id), performance: {now: () => clock.now}, CustomEvent: class {}});
  vm.runInContext(source, context);
  /** Runs display frames of 16 ms for ms; returns how many frame callbacks ran. */
  context.advance = ms => {
    let ran = 0;
    for (let t = 0; t < ms; t += 16) {
      clock.now += 16;
      const due = [...frames.entries()];
      frames.clear();
      for (const [, fn] of due) {fn(clock.now);ran++;}
    }
    return ran;
  };
  context.clock = clock;
  context.pending = () => frames.size;
  return context;
}
const run = (c, code) => vm.runInContext(code, c);
const metres = (a, b) => {
  const n = (b.lat - a.lat) * 111320, e = (b.lon - a.lon) * 111320 * Math.cos(a.lat * Math.PI / 180);
  return Math.hypot(n, e);
};
const PAD = {lat: 32.99, lon: -106.97};

test('between two fixes the dot moves continuously and ends on the new fix', () => {
  const c = runtime();
  run(c, `t=userMotionCreate();userMotionAddFix(t,{lat:${PAD.lat},lon:${PAD.lon}},0);`);
  // A fix 10 m north a second later, without speed or course.
  const next = {lat: PAD.lat + 10 / 111320, lon: PAD.lon};
  assert.equal(run(c, `userMotionAddFix(t,{lat:${next.lat},lon:${next.lon}},1000)`), 'blend');
  let prev = run(c, 'userMotionPositionAt(t,1000)');
  assert(metres(prev, PAD) < 1e-6, 'starts where the dot was drawn: no jump');
  let maxStep = 0;
  for (let ms = 1010; ms <= 2400; ms += 10) {
    const p = run(c, `userMotionPositionAt(t,${ms})`);
    maxStep = Math.max(maxStep, metres(prev, p));
    prev = p;
  }
  // Smoothstep over the blend (at most 1.2 s): the steepest 10 ms is 1.5x the mean, well under 0.3 m.
  assert(maxStep < 0.3, `continuous: largest 10 ms step ${maxStep} m`);
  const end = run(c, 'userMotionPositionAt(t,3000)');
  assert(metres(end, next) < 1e-6, 'ends on the new fix');
  assert.equal(end.moving, false, 'and stops');
});

test('dead reckoning stops at the horizon and at the fix accuracy; bad speed or course is the raw fix', () => {
  const c = runtime();
  run(c, `t=userMotionCreate();userMotionAddFix(t,{lat:${PAD.lat},lon:${PAD.lon},atMs:0,speedMps:1.5,courseDeg:90,accuracyM:50},0);`);
  const at1 = run(c, 'userMotionPositionAt(t,1000)');
  assert(Math.abs(metres(at1, PAD) - 1.5) < 0.01, 'walks east at its speed');
  assert(at1.lon > PAD.lon && Math.abs(at1.lat - PAD.lat) < 1e-9, 'along its course');
  const atHorizon = run(c, `userMotionPositionAt(t,${2000})`), later = run(c, 'userMotionPositionAt(t,10000)');
  assert(Math.abs(metres(atHorizon, PAD) - 3) < 0.01, '2 s at most');
  assert(metres(atHorizon, later) < 1e-9, 'no further after the horizon');
  assert.equal(later.moving, false);
  // A fast fix with a small accuracy radius: never past the radius.
  run(c, `u=userMotionCreate();userMotionAddFix(u,{lat:${PAD.lat},lon:${PAD.lon},atMs:0,speedMps:20,courseDeg:0,accuracyM:5},0);`);
  assert(Math.abs(metres(run(c, 'userMotionPositionAt(u,1500)'), PAD) - 5) < 0.01, 'capped at the accuracy');
  for (const bad of ['speedMps:NaN,courseDeg:90', 'speedMps:3,courseDeg:-1', 'speedMps:3', 'courseDeg:45', 'speedMps:0.1,courseDeg:10']) {
    run(c, `v=userMotionCreate();userMotionAddFix(v,{lat:${PAD.lat},lon:${PAD.lon},atMs:0,${bad}},0);`);
    const p = run(c, 'userMotionPositionAt(v,1500)');
    assert(metres(p, PAD) < 1e-9 && !p.moving, bad);
  }
});

test('a standing viewer draws no frames; a walking one draws until the dot settles', () => {
  const c = runtime();
  run(c, 'groundMap={getSource(){return null;},getBearing(){return 0;},jumpTo(){}};mapRuntimeActive=true;followUserEnabled=false;');
  run(c, `animateUserMarkerTo([${PAD.lat},${PAD.lon}]);`);
  c.advance(2000);
  assert.equal(run(c, 'userMarkerAnimationFrame'), null, 'the first fix: drawn, no frames after');
  for (let i = 0; i < 20; i++) {
    run(c, `animateUserMarkerTo([${PAD.lat},${PAD.lon}]);`);
    assert.equal(run(c, 'userMarkerAnimationFrame'), null, 'the same fix again: no frame');
    c.advance(1000);
  }
  run(c, `animateUserMarkerTo([${PAD.lat + 8 / 111320},${PAD.lon}]);`);
  assert.notEqual(run(c, 'userMarkerAnimationFrame'), null, 'a new fix: frames');
  const frames = c.advance(3000);
  assert(frames > 10 && frames < 120, `frames while gliding: ${frames}`);
  assert.equal(run(c, 'userMarkerAnimationFrame'), null, 'then none');
  const shown = run(c, 'userMarkerDisplayedLatLng');
  assert(metres({lat: shown[0], lon: shown[1]}, {lat: PAD.lat + 8 / 111320, lon: PAD.lon}) < 1e-6, 'on the fix');
  // Hidden map: no frames at all.
  run(c, 'mapRuntimeActive=false;');
  run(c, `animateUserMarkerTo([${PAD.lat + 16 / 111320},${PAD.lon}]);`);
  assert.equal(c.pending(), 0);
});

test('heading: the short way round, no overshoot, settles in a set time, steady is still', () => {
  const c = runtime();
  const first = run(c, 'userHeadingStep(359,1,16)');
  assert(first.deg > 359 || first.deg < 1, `359 -> 1 through north: ${first.deg}`);
  assert.equal(run(c, 'userHeadingStep(1,359,16)').deg < 1 || run(c, 'userHeadingStep(1,359,16)').deg > 359, true);
  for (const [from, to] of [[0, 90], [350, 80], [200, 20], [10, 190.5]]) {
    let deg = from, ms = 0, settled = false, sign = null;
    const turn = run(c, `userHeadingTurnDeg(${from},${to})`);
    while (!settled && ms < 2000) {
      const s = run(c, `userHeadingStep(${deg},${to},16)`);
      const left = run(c, `userHeadingTurnDeg(${s.deg},${to})`);
      if (sign == null) sign = Math.sign(turn);
      assert(Math.sign(left) === sign || left === 0, `no overshoot ${from}->${to} at ${ms} ms`);
      deg = s.deg;settled = s.settled;ms += 16;
    }
    assert(settled && ms <= 700, `${from}->${to} settles in ${ms} ms`);
    assert.equal(deg, ((to % 360) + 360) % 360);
  }
  assert.equal(run(c, 'userHeadingStep(123,123,16)').settled, true);
  // In the runtime: a steady compass asks for no frames once the arrow is there.
  run(c, 'groundMap={getSource(){return null;},getBearing(){return 0;},jumpTo(){},getLayer(){return null;}};mapRuntimeActive=true;followUserEnabled=false;orientationMode="north";');
  run(c, 'setGroundMapUserHeading(40);');
  c.advance(1000);
  assert.equal(run(c, 'headingAnimationFrame'), null);
  for (let i = 0; i < 10; i++) {
    run(c, 'setGroundMapUserHeading(40);');
    assert.equal(run(c, 'headingAnimationFrame'), null, 'steady heading: no frame');
  }
  run(c, 'setGroundMapUserHeading(130);');
  assert.notEqual(run(c, 'headingAnimationFrame'), null, 'a turn: frames');
  c.advance(1000);
  assert.equal(run(c, 'headingAnimationFrame'), null, 'settled');
  assert.equal(run(c, 'userHeadingArrowDeg'), 130);
});

test('the browser compass is magnetic: the map adds the declination at the viewer (true north)', () => {
  const c = runtime();
  run(c, 'window.screen={orientation:{angle:0}};groundMap=null;mapRuntimeActive=false;');
  run(c, 'handleOrientation({webkitCompassHeading:100});');
  assert.equal(run(c, 'deviceHeadingDeg'), 100, 'no declination known yet: as read');
  // Buffalo, Dec 2026: about 10.9 degrees west (map_tab.rs sets it from WMM2025).
  run(c, 'window.__gs26_declination_deg=-10.9;handleOrientation({webkitCompassHeading:100});');
  assert(Math.abs(run(c, 'deviceHeadingDeg') - 89.1) < 1e-9);
  run(c, 'handleOrientation({alpha:355});');
  assert(Math.abs(run(c, 'deviceHeadingDeg') - 354.1) < 1e-9, '360 - alpha, then true');
});

test('a native fix (window.__gs26_device_fix from map_tab.rs) gives the dot its speed and course', () => {
  const c = runtime();
  run(c, 'groundMap={getSource(){return null;},getBearing(){return 0;},jumpTo(){}};mapRuntimeActive=true;followUserEnabled=false;');
  // The object native_device_fix_js writes, then the same position through updateGroundMapMarkers.
  run(c, `window.__gs26_device_fix={latitude:${PAD.lat},longitude:${PAD.lon},altitude_m:null,accuracy_m:10,speed_mps:2,course_deg:90,at:${c.clock.now}};`);
  run(c, `animateUserMarkerTo([${PAD.lat},${PAD.lon}]);`);
  const p = run(c, `userMotionPositionAt(userMotionTrack,${c.clock.now + 1000})`);
  assert(Math.abs(metres(p, PAD) - 2) < 0.01 && p.lon > PAD.lon, 'dead-reckons east at 2 m/s');
  assert.notEqual(run(c, 'userMarkerAnimationFrame'), null, 'and draws frames while it does');
  // A fix for another position is not this one's details.
  run(c, `window.__gs26_device_fix.latitude=${PAD.lat + 1};animateUserMarkerTo([${PAD.lat + 5 / 111320},${PAD.lon}]);`);
  assert.equal(run(c, 'userMotionTrack.fix.vEast'), 0);
});

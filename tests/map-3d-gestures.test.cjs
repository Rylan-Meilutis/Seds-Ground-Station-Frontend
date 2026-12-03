// The 3D map's gestures (station_ui/rendering/three/map-3d.js), a navigation app's (Google Maps,
// Apple Maps) and the 2D map's (MapLibre):
// - one finger (or a left mouse drag) grabs the ground: the point under it stays under it (ray cast
//   onto the ground), so sliding up moves the view backwards; near the horizon the move is
//   bounded; a quick release flings the map on, slowing down;
// - a pinch zooms about the fingers' midpoint and a twist turns about it (the ground under the
//   midpoint stays under it); two fingers sliding up or down together tilt; a two-finger gesture
//   is decided from the fingers' first ~10 px, then a pinch turns only past a 25 px twist;
// - double tap zooms in at the finger, a two-finger tap zooms out, a double tap held zooms as it drags;
// - scroll zooms at the cursor (a trackpad pinch faster); right- or Ctrl-drag turns and tilts;
// - panning, turning and tilting end following; zooming keeps it, about the viewer.
// The real view methods run against a camera with no WebGL (placeCamera, panScreen, controls).
const {test} = require('node:test');
const assert = require('node:assert/strict');

const load = (() => {
  let mod = null;
  return async () => mod || (mod = {
    m: await import('../station_ui/rendering/three/map-3d.js'),
    T: await import('../station_ui/rendering/three/three.module.js'),
  });
})();

const RECT = {left: 0, top: 0, width: 400, height: 800};

/**
 * A view with the real camera maths and gesture handling, and no renderer or DOM. Time is the
 * test's (clock.t, ms); animation frames queue in `frames` and run with runFrames.
 */
async function fakeView({heightAt = () => 150, theta, phi = 1.0, distance = 3000, follow = 'idle'} = {}) {
  const {m, T} = await load();
  const v = Object.create(m.Map3dView.prototype);
  const listeners = {}, clock = {t: 1000}, frames = [];
  globalThis.requestAnimationFrame = fn => {frames.push(fn);return frames.length;};
  globalThis.cancelAnimationFrame = id => {frames[id - 1] = null;};
  v.host = {addEventListener: (type, fn) => {listeners[type] = fn;}, setPointerCapture() {}, getBoundingClientRect: () => RECT};
  v.camera = new T.PerspectiveCamera(50, RECT.width / RECT.height, 5, 400000);v.camera.updateProjectionMatrix();
  v.theta = theta ?? m.thetaOfBearing(30);v.phi = phi;v.distance = distance;
  v.target = new T.Vector3(0, heightAt(0, 0), 0);v.heightAt = heightAt;v.follow = follow;v.now = () => clock.t;
  v.setFollowMode = mode => {v.follow = mode;};v.invalidate = () => {};v.updateControls = () => {};
  v.controls();
  const fire = (type, id, x, y, extra = {}) => listeners[type]({pointerId: id, pointerType: 'touch', clientX: x, clientY: y, button: 0, shiftKey: false, ctrlKey: false, timeStamp: clock.t, preventDefault() {}, ...extra});
  const wheel = (x, y, extra = {}) => listeners.wheel({clientX: x, clientY: y, deltaX: 0, deltaY: 0, deltaMode: 0, ctrlKey: false, shiftKey: false, timeStamp: clock.t, preventDefault() {}, ...extra});
  /** Runs queued animation frames, `ms` apart, until none is left (or `max` ran). */
  const runFrames = (ms = 16, max = 1000) => {let n = 0;while (n < max) {const i = frames.findIndex(Boolean);if (i < 0) break;const fn = frames[i];frames[i] = null;clock.t += ms;fn(clock.t);n++;}return n;};
  /** A one-finger tap at (x, y). */
  const tap = (id, x, y, holdMs = 60) => {fire('pointerdown', id, x, y);clock.t += holdMs;fire('pointerup', id, x, y);};
  return {v, fire, wheel, tap, runFrames, clock, T, m};
}

/** The ground point (plane at y) under a screen point, with the view's current camera. */
function groundUnder(v, T, rayGround, p, y) {
  v.placeCamera();
  const o = v.camera.position, d = new T.Vector3(p[0] / RECT.width * 2 - 1, 1 - p[1] / RECT.height * 2, 0.5).unproject(v.camera).sub(o);
  const [x, z] = rayGround([o.x, o.y, o.z], [d.x, d.y, d.z], y, 1e9);
  return new T.Vector3(x, y, z);
}
function screenOf(v, point) {
  v.placeCamera();
  const p = point.clone().project(v.camera);
  return [(p.x + 1) / 2 * RECT.width, (1 - p.y) / 2 * RECT.height];
}
const off = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const fmt = p => p.map(n => n.toFixed(2)).join(',');

test('rayGround meets the ground plane and stops at the range', async () => {
  const {m} = await load();
  assert.deepEqual(m.rayGround([10, 500, 20], [0, -1, 0], 100, 1000), [10, 20], 'straight down lands under the camera');
  const [x, z] = m.rayGround([0, 1000, 0], [1, -1, 0], 0, 1e6);
  assert.ok(Math.abs(x - 1000) < 1e-9 && Math.abs(z) < 1e-9, '45 degrees down lands as far out as the camera is high');
  assert.deepEqual(m.rayGround([0, 1000, 0], [0, 0.1, -1], 0, 2000).map(v => Math.round(v)), [0, -2000], 'above the horizon: stops at the range');
  assert.deepEqual(m.rayGround([0, 1000, 0], [1, -0.001, 0], 0, 2000).map(v => Math.round(v)), [2000, 0], 'past the range: stops at the range');
  assert.deepEqual(m.rayGround([0, 100, 0], [1, -0.5, 0], 500, 3000).map(v => Math.round(v)), [3000, 0], 'ground above the camera never met: the range');
});

test('the ground under the fingers stays under them (flat ground, any bearing and tilt)', async () => {
  const {m} = await load();
  for (const bearing of [0, 30, 135, 250]) for (const phi of [0.3, 0.8, 1.2]) for (const [from, to] of [[[200, 500], [200, 380]], [[120, 600], [260, 520]], [[300, 300], [240, 420]]]) {
    const {v, T} = await fakeView({theta: m.thetaOfBearing(bearing), phi});
    const grabbed = groundUnder(v, T, m.rayGround, from, 150);
    v.panScreen(from, to, RECT);
    const at = screenOf(v, grabbed);
    assert.ok(Math.hypot(at[0] - to[0], at[1] - to[1]) < 0.5, `bearing ${bearing}, tilt ${phi}: ${from} -> ${to} left the ground at ${at.map(n => n.toFixed(2))}`);
  }
});

test('on sloping terrain the grabbed point stays under the fingers too', async () => {
  const {m} = await load();
  const slope = (x, z) => 150 + 0.08 * x - 0.05 * z;
  const {v, T} = await fakeView({heightAt: slope, phi: 0.9});
  // The real ground point under the finger: walk the ray until it meets the terrain.
  v.placeCamera();
  const from = [200, 520], to = [210, 430], o = v.camera.position.clone();
  const d = new T.Vector3(from[0] / RECT.width * 2 - 1, 1 - from[1] / RECT.height * 2, 0.5).unproject(v.camera).sub(o).normalize();
  let lo = 0, hi = 40000;
  for (let i = 0; i < 80; i++) {const mid = (lo + hi) / 2, p = o.clone().addScaledVector(d, mid);(p.y > slope(p.x, p.z) ? (lo = mid) : (hi = mid));}
  const grabbed = o.clone().addScaledVector(d, lo);
  v.panScreen(from, to, RECT);
  const at = screenOf(v, grabbed);
  assert.ok(Math.hypot(at[0] - to[0], at[1] - to[1]) < 1.5, `the grabbed ground drifted to ${at.map(n => n.toFixed(1))}`);
});

test('sliding up moves the view backwards; down forwards; right moves it left', async () => {
  const {m} = await load();
  for (const bearing of [0, 90, 200]) {
    const {v} = await fakeView({theta: m.thetaOfBearing(bearing), phi: 1.0});
    v.placeCamera();
    const look = v.target.clone().sub(v.camera.position);look.y = 0;look.normalize();
    const right = look.clone().cross({x: 0, y: 1, z: 0});
    const start = v.target.clone();
    v.panScreen([200, 500], [200, 400], RECT);
    const up = v.target.clone().sub(start);
    assert.ok(up.dot(look) < -10, `bearing ${bearing}: sliding up moved the view ${up.dot(look).toFixed(1)} m along the look direction`);
    const mid = v.target.clone();
    v.panScreen([200, 400], [200, 500], RECT);
    assert.ok(v.target.clone().sub(mid).dot(look) > 10, `bearing ${bearing}: sliding down moves the view forwards`);
    const before = v.target.clone();
    v.panScreen([200, 500], [300, 500], RECT);
    assert.ok(v.target.clone().sub(before).dot(right) < -10, `bearing ${bearing}: sliding right moves the view left`);
  }
});

test('a drag at the horizon moves the map a bounded distance', async () => {
  const {v} = await fakeView({phi: 1.52, distance: 3000});
  const start = v.target.clone();
  v.panScreen([200, 20], [200, 0], RECT);
  const moved = v.target.clone().sub(start);
  assert.ok(Number.isFinite(moved.x) && Number.isFinite(moved.z) && Math.hypot(moved.x, moved.z) <= 3000 * 4 * 2, `moved ${Math.hypot(moved.x, moved.z)} m`);
});

test('one finger grabs the ground: the point under it stays within 0.5 px, and panning ends following', async () => {
  const {m} = await load();
  for (const bearing of [0, 70, 200]) for (const phi of [0.3, 0.9, 1.3]) {
    const {v, fire, T, clock} = await fakeView({theta: m.thetaOfBearing(bearing), phi, follow: 'follow'});
    const start = [190, 520], grabbed = groundUnder(v, T, m.rayGround, start, 150), d0 = v.distance, theta0 = v.theta, phi0 = v.phi;
    fire('pointerdown', 1, ...start);
    let at = start;
    for (let i = 1; i <= 12; i++) {at = [190 + 9 * i, 520 - 14 * i];clock.t += 16;fire('pointermove', 1, ...at);}
    const now = screenOf(v, grabbed);
    assert.ok(off(now, at) < 0.5, `bearing ${bearing}, tilt ${phi}: the ground left the finger (${fmt(now)} vs ${fmt(at)})`);
    assert.equal(v.distance, d0, 'a pan does not zoom');assert.equal(v.theta, theta0, 'or turn');assert.equal(v.phi, phi0, 'or tilt');
    assert.equal(v.follow, 'idle', 'panning ends following');
    clock.t += 200;fire('pointerup', 1, ...at);
  }
  // The mouse's left drag is the same pan.
  const {v, fire, T} = await fakeView({});
  const grabbed = groundUnder(v, T, m.rayGround, [200, 500], 150);
  fire('pointerdown', 1, 200, 500, {pointerType: 'mouse'});fire('pointermove', 1, 240, 430, {pointerType: 'mouse'});fire('pointermove', 1, 280, 380, {pointerType: 'mouse'});
  assert.ok(off(screenOf(v, grabbed), [280, 380]) < 0.5, 'a left drag keeps the ground under the cursor');
});

test('a quick release flings the map on, slowing down to a stop; a rested finger does not', async () => {
  const {m} = await load();
  assert.equal(m.releaseVelocity([[0, 0, 0], [50, 50, 0], [100, 100, 0]], 105).join(), '1,0', 'speed over the last 100 ms');
  assert.equal(m.releaseVelocity([[0, 0, 0], [100, 100, 0]], 200), null, 'the finger rested before lifting');
  assert.equal(m.releaseVelocity([[0, 0, 0], [100, 2, 0]], 100), null, 'too slow');
  assert.ok(Math.abs(Math.hypot(...m.releaseVelocity([[0, 0, 0], [10, 50, 0]], 10)) - m.FLING.maxSpeed) < 1e-9, 'capped');
  const v1 = [1, 0];
  assert.ok(m.flingOffset(v1, 1e6)[0] <= m.FLING.tauMs + 1e-9 && m.flingOffset(v1, 100)[0] < m.flingOffset(v1, 200)[0], 'the fling carries on but never past v * tau');
  assert.equal(m.flingMoving(v1, 0), true);assert.equal(m.flingMoving(v1, 5000), false, 'and stops');
  {
    const {v, fire, runFrames, clock, T} = await fakeView({phi: 0.6});
    fire('pointerdown', 1, 200, 600);
    for (let i = 1; i <= 6; i++) {clock.t += 16;fire('pointermove', 1, 200, 600 - 12 * i);}
    clock.t += 8;fire('pointerup', 1, 200, 528);
    const released = v.target.clone(), grabbed = groundUnder(v, T, m.rayGround, [200, 528], 150);
    const n = runFrames(16);
    assert.ok(n > 10 && n < 200, `the fling ran ${n} frames and stopped`);
    const glide = screenOf(v, grabbed);
    // Released at 0.75 px/ms upwards: the ground glides on up by about v * tau, then stops.
    assert.ok(glide[1] < 528 - 0.75 * m.FLING.tauMs * 0.9 && glide[1] > 528 - 0.75 * m.FLING.tauMs * 1.01 && Math.abs(glide[0] - 200) < 0.5, `the ground glided on with the finger's motion (${fmt(glide)})`);
    assert.ok(v.target.distanceTo(released) > 1, 'the map moved after the release');
    // A touch stops a fling at once.
    fire('pointerdown', 1, 200, 600);for (let i = 1; i <= 6; i++) {clock.t += 16;fire('pointermove', 1, 200, 600 - 12 * i);}
    clock.t += 8;fire('pointerup', 1, 200, 528);runFrames(16, 3);
    const caught = v.target.clone();fire('pointerdown', 2, 100, 100);
    assert.equal(runFrames(16), 0, 'no frames after a touch');assert.equal(v.target.distanceTo(caught), 0);
    fire('pointerup', 2, 100, 100);
  }
  {
    const {v, fire, runFrames, clock} = await fakeView({});
    fire('pointerdown', 1, 200, 600);
    for (let i = 1; i <= 6; i++) {clock.t += 16;fire('pointermove', 1, 200, 600 - 12 * i);}
    clock.t += 300;fire('pointerup', 1, 200, 528);
    const t = v.target.clone();runFrames(16);
    assert.equal(v.target.distanceTo(t), 0, 'held still before lifting: no fling');
  }
});

test('classifyTwoFinger tells pinch, twist, tilt and slide apart; twoFingerJoins uses MapLibre\'s thresholds', async () => {
  const {m} = await load();
  const A = [[100, 400], [300, 400]];
  const shift = (f, dx, dy) => f.map(p => [p[0] + dx, p[1] + dy]);
  assert.equal(m.classifyTwoFinger(A, shift(A, 3, -4)), null, 'under the threshold: undecided');
  assert.equal(m.classifyTwoFinger(A, shift(A, 0, -40)), 'tilt', 'both fingers up together: tilt');
  assert.equal(m.classifyTwoFinger(A, shift(A, 0, 40)), 'tilt', 'both down: tilt');
  assert.equal(m.classifyTwoFinger(A, [[103, 360], [303, 362]]), 'tilt', 'up, the spacing barely changing: still a tilt');
  assert.equal(m.classifyTwoFinger(A, shift(A, 40, 5)), 'pan', 'sideways together: a slide');
  assert.equal(m.classifyTwoFinger(A, shift(A, 30, -25)), 'pan', 'diagonally together: a slide');
  assert.equal(m.classifyTwoFinger([[200, 300], [200, 500]], shift([[200, 300], [200, 500]], 0, -40)), 'pan', 'one finger above the other sliding up: a slide, not a tilt (MapLibre)');
  assert.equal(m.classifyTwoFinger(A, [[70, 400], [330, 400]]), 'zoom', 'apart: pinch');
  assert.equal(m.classifyTwoFinger(A, [[130, 404], [270, 396]]), 'zoom', 'together, a little skewed: pinch');
  assert.equal(m.classifyTwoFinger(A, [[60, 395], [330, 395]]), 'zoom', 'a pinch with its midpoint drifting: still a pinch');
  const twist = a => [[200 - 100 * Math.cos(a), 400 - 100 * Math.sin(a)], [200 + 100 * Math.cos(a), 400 + 100 * Math.sin(a)]];
  assert.equal(m.classifyTwoFinger(A, twist(0.3)), 'rotate', 'a twist: rotate');
  assert.equal(m.classifyTwoFinger(A, twist(0.05)), null, 'a slight twist alone decides nothing');
  assert.equal(m.classifyTwoFinger(A, [[100, 400], [340, 400]]), 'zoom', 'one finger held, the other moving away: a pinch, not a slide');
  assert.equal(m.gestureSettled(A, [[75, 400], [300, 400]]), false, 'only one finger reported a 25 px move: still waiting');
  assert.equal(m.gestureSettled(A, [[70, 400], [330, 400]]), true, 'both moved: decide');
  assert.equal(m.gestureSettled(A, [[100, 400], [335, 400]]), true, 'one finger alone well past the threshold: decide');
  assert.deepEqual(m.twoFingerJoins(A, twist(0.2)), {zoom: false, rotate: false}, '20 px of twist: no turn joins a pinch');
  assert.deepEqual(m.twoFingerJoins(A, twist(0.3)), {zoom: false, rotate: true}, '30 px of twist: the turn joins');
  assert.deepEqual(m.twoFingerJoins(A, [[95, 400], [305, 400]]), {zoom: false, rotate: false}, 'a 5% spread: no zoom joins a twist');
  assert.deepEqual(m.twoFingerJoins(A, [[90, 400], [310, 400]]), {zoom: true, rotate: false}, 'a 10% spread: the zoom joins');
  const motion = m.twoFingerMotion(A, [[50, 400], [350, 400]]);
  assert.ok(Math.abs(motion.zoom - 2 / 3) < 1e-9 && motion.pan === 0, 'spreading to 1.5x the spacing zooms in to 2/3 the distance');
  assert.ok(m.twoFingerMotion(A, twist(0.2)).turn > 0, 'a clockwise twist (screen, y down) is a positive turn');
});

test('a pinch zooms about the fingers\' midpoint and keeps following; it turns only past a deliberate twist', async () => {
  const {m} = await load();
  // Off-centre pinch: the ground under the midpoint stays under it.
  {
    const {v, fire, T} = await fakeView({phi: 0.8});
    const mid = [150, 560], grabbed = groundUnder(v, T, m.rayGround, mid, 150), d0 = v.distance, b0 = v.bearing;
    fire('pointerdown', 1, 100, 560);fire('pointerdown', 2, 200, 560);
    for (let i = 1; i <= 8; i++) {fire('pointermove', 1, 100 - 8 * i, 560 + i * 0.5);fire('pointermove', 2, 200 + 8 * i, 560 - i * 0.5);}
    assert.ok(v.distance < d0 * 0.45, `pinched out: distance ${d0} -> ${v.distance.toFixed(0)}`);
    assert.ok(off(screenOf(v, grabbed), mid) < 0.5, `the ground under the midpoint stayed under it (${fmt(screenOf(v, grabbed))})`);
    assert.ok(Math.abs(((v.bearing - b0 + 540) % 360) - 180) < 1e-9, 'a pinch with a slight skew does not turn the map');
  }
  // The midpoint drifting: the ground slides with it.
  {
    const {v, fire, T} = await fakeView({});
    const grabbed = groundUnder(v, T, m.rayGround, [200, 500], 150);
    fire('pointerdown', 1, 150, 500);fire('pointerdown', 2, 250, 500);
    for (let i = 1; i <= 8; i++) {fire('pointermove', 1, 150 - 10 * i, 500 + 3 * i);fire('pointermove', 2, 250 + 10 * i, 500 + 3 * i);}
    assert.ok(off(screenOf(v, grabbed), [200, 524]) < 0.5, 'the ground under the drifting midpoint followed it');
  }
  // While following: zoom only, about the viewer (the target does not move), following goes on.
  {
    const {v, fire} = await fakeView({follow: 'follow'});
    const t0 = v.target.clone(), d0 = v.distance;
    fire('pointerdown', 1, 150, 400);fire('pointerdown', 2, 250, 400);
    for (let i = 1; i <= 8; i++) {fire('pointermove', 1, 150 - 8 * i, 400 + i);fire('pointermove', 2, 250 + 8 * i, 400 + 2 * i);}
    fire('pointerup', 1, 0, 0);fire('pointerup', 2, 0, 0);
    assert.ok(v.distance < d0 * 0.6, `pinched out: distance ${d0} -> ${v.distance}`);
    assert.equal(v.target.distanceTo(t0), 0, 'the view stays on the viewer');
    assert.equal(v.follow, 'follow', 'zooming keeps following');
  }
  // A pinch reported one finger at a time in large steps is still a pinch.
  {
    const {v, fire} = await fakeView({follow: 'follow'});
    const d0 = v.distance;
    fire('pointerdown', 1, 120, 300);fire('pointerdown', 2, 260, 300);
    fire('pointermove', 1, 90, 300);fire('pointermove', 2, 300, 300);
    assert.ok(Math.abs(v.distance - d0 * 140 / 210) < 1e-6, `zoomed by the spacing ratio (${v.distance})`);
  }
  // A pinch that then twists past 25 px turns as well (and that ends following).
  {
    const {v, fire} = await fakeView({follow: 'follow'});
    const b0 = v.bearing, at = (a, r) => [[200 - r * Math.cos(a), 400 - r * Math.sin(a)], [200 + r * Math.cos(a), 400 + r * Math.sin(a)]];
    fire('pointerdown', 1, ...at(0, 100)[0]);fire('pointerdown', 2, ...at(0, 100)[1]);
    for (let i = 1; i <= 4; i++) {const f = at(0, 100 + 10 * i);fire('pointermove', 1, ...f[0]);fire('pointermove', 2, ...f[1]);}
    assert.equal(v.bearing, b0, 'a pure pinch does not turn');assert.equal(v.follow, 'follow');
    for (let i = 1; i <= 6; i++) {const f = at(0.06 * i, 140);fire('pointermove', 1, ...f[0]);fire('pointermove', 2, ...f[1]);}
    assert.ok(Math.abs(((v.bearing - b0 + 540) % 360) - 180) > 5, `past the threshold it turns (${b0} -> ${v.bearing})`);
    assert.equal(v.follow, 'idle', 'turning ends following');
  }
});

test('a twist turns the map about the fingers\' midpoint and ends following', async () => {
  const {m} = await load();
  const {v, fire, T} = await fakeView({phi: 0.12, follow: 'user-up'});
  const d0 = v.distance, b0 = v.bearing, c = [160, 460];
  const at = a => [[c[0] - 120 * Math.cos(a), c[1] - 120 * Math.sin(a)], [c[0] + 120 * Math.cos(a), c[1] + 120 * Math.sin(a)]];
  const centre = groundUnder(v, T, m.rayGround, c, 150), finger = groundUnder(v, T, m.rayGround, at(0)[0], 150);
  fire('pointerdown', 1, ...at(0)[0]);fire('pointerdown', 2, ...at(0)[1]);
  for (let i = 1; i <= 6; i++) {const f = at(i * 0.05);fire('pointermove', 1, ...f[0]);fire('pointermove', 2, ...f[1]);}
  assert.equal(v.distance, d0, 'a twist does not zoom');
  assert.ok(Math.abs(((v.bearing - b0 + 540) % 360) - 180 + 17.19) < 0.1, `a 17.2 degree clockwise twist turns the bearing back by as much (${b0} -> ${v.bearing})`);
  assert.ok(off(screenOf(v, centre), c) < 0.5, `the ground under the midpoint stayed put (${fmt(screenOf(v, centre))})`);
  assert.ok(off(screenOf(v, finger), at(0.3)[0]) < 3, `the ground turned with the finger (${fmt(screenOf(v, finger))} vs ${fmt(at(0.3)[0])})`);
  assert.equal(v.follow, 'idle', 'turning ends following');
});

test('two fingers sliding up tilt towards the horizon, down towards straight down; a tilt does nothing else', async () => {
  const {m} = await load();
  const {v, fire} = await fakeView({phi: 0.8, follow: 'follow'});
  const t0 = v.target.clone(), d0 = v.distance, theta0 = v.theta;
  fire('pointerdown', 1, 120, 500);fire('pointerdown', 2, 280, 500);
  for (let i = 1; i <= 8; i++) {fire('pointermove', 1, 120, 500 - 10 * i);fire('pointermove', 2, 281, 500 - 10 * i);}
  assert.ok(Math.abs(v.phi - (0.8 + 80 * m.TILT_RAD_PER_PX)) < 1e-9, `80 px up tilts by 80 * TILT_RAD_PER_PX (${v.phi})`);
  assert.equal(v.distance, d0);assert.equal(v.theta, theta0);assert.equal(v.target.distanceTo(t0), 0, 'no pan, zoom or turn');
  assert.equal(v.follow, 'idle', 'tilting ends following');
  for (let i = 1; i <= 80; i++) {fire('pointermove', 1, 120, 420 + 10 * i);fire('pointermove', 2, 281, 420 + 10 * i);}
  assert.equal(v.phi, m.PHI_MIN, 'tilt is clamped as before (straight down)');
  fire('pointerup', 1, 0, 0);fire('pointerup', 2, 0, 0);
  fire('pointerdown', 1, 120, 700);fire('pointerdown', 2, 280, 700);
  for (let i = 1; i <= 200; i++) {fire('pointermove', 1, 120, 700 - 10 * i);fire('pointermove', 2, 280, 700 - 10 * i);}
  assert.equal(v.phi, m.PHI_MAX, 'and towards the horizon');
});

test('double tap zooms in at the finger; two-finger tap zooms out; a double tap held zooms as it drags', async () => {
  const {m} = await load();
  // Double tap: one level in (half the distance), the tapped ground staying under the finger.
  {
    const {v, tap, runFrames, clock, T} = await fakeView({phi: 0.7});
    const p = [126, 576], grabbed = groundUnder(v, T, m.rayGround, p, 150), d0 = v.distance;
    tap(1, 120, 580);clock.t += 150;tap(2, ...p);
    assert.ok(runFrames(16) > 5, 'the zoom eases');
    assert.ok(Math.abs(v.distance - d0 / 2) < 1e-6, `one level in (${d0} -> ${v.distance})`);
    assert.ok(off(screenOf(v, grabbed), p) < 0.5, `the ground under the second tap stayed under the finger (${fmt(screenOf(v, grabbed))})`);
  }
  // Too slow or too far apart: no zoom. A single tap does nothing.
  {
    const {v, tap, runFrames, clock} = await fakeView({});
    const d0 = v.distance;
    tap(1, 200, 400);runFrames();assert.equal(v.distance, d0, 'a single tap does nothing');
    clock.t += m.DOUBLE_TAP_MS + 50;tap(2, 200, 400);runFrames();assert.equal(v.distance, d0, 'a second tap too late');
    clock.t += 100;tap(3, 260, 400);runFrames();assert.equal(v.distance, d0, 'a second tap too far away');
  }
  // While following, the double tap zooms about the viewer and following goes on.
  {
    const {v, tap, runFrames, clock} = await fakeView({follow: 'follow'});
    const t0 = v.target.clone(), d0 = v.distance;
    tap(1, 100, 600);clock.t += 120;tap(2, 100, 600);runFrames();
    assert.ok(Math.abs(v.distance - d0 / 2) < 1e-6 && v.target.distanceTo(t0) === 0 && v.follow === 'follow', 'zoomed on the viewer, still following');
  }
  // Two-finger tap: one level out about the fingers' midpoint.
  {
    const {v, fire, runFrames, clock, T} = await fakeView({phi: 0.7});
    const grabbed = groundUnder(v, T, m.rayGround, [200, 500], 150), d0 = v.distance;
    fire('pointerdown', 1, 150, 500);clock.t += 20;fire('pointerdown', 2, 250, 500);fire('pointermove', 2, 251, 501);clock.t += 80;
    fire('pointerup', 1, 150, 500);clock.t += 20;fire('pointerup', 2, 251, 501);
    runFrames();
    assert.ok(Math.abs(v.distance - d0 * 2) < 1e-6, `one level out (${d0} -> ${v.distance})`);
    assert.ok(off(screenOf(v, grabbed), [200, 500]) < 0.5, 'about the fingers\' midpoint');
  }
  // A pinch is not a two-finger tap.
  {
    const {v, fire, runFrames, clock} = await fakeView({});
    fire('pointerdown', 1, 150, 500);fire('pointerdown', 2, 250, 500);
    fire('pointermove', 1, 130, 500);fire('pointermove', 2, 270, 500);const d = v.distance;clock.t += 100;
    fire('pointerup', 1, 130, 500);fire('pointerup', 2, 270, 500);runFrames();
    assert.equal(v.distance, d, 'no zoom out after a pinch');
  }
  // Double tap held and dragged: down zooms in (128 px a level), up zooms out, about the tap; following kept.
  {
    const {v, fire, tap, clock, T} = await fakeView({phi: 0.7});
    const p = [200, 450], grabbed = groundUnder(v, T, m.rayGround, p, 150), d0 = v.distance;
    tap(1, ...p);clock.t += 100;fire('pointerdown', 2, ...p);
    for (let i = 1; i <= 10; i++) fire('pointermove', 2, 200, 450 + 13.8 * i);
    const zoomedIn = v.distance;
    assert.ok(Math.abs(zoomedIn - d0 * 2 ** (-138 / 128)) < 1e-6, `dragging down 138 px zooms in 138/128 levels (${d0} -> ${zoomedIn.toFixed(1)})`);
    assert.ok(off(screenOf(v, grabbed), p) < 0.5, 'about the tapped point');
    for (let i = 1; i <= 10; i++) fire('pointermove', 2, 200, 588 - 25.6 * i);
    assert.ok(Math.abs(v.distance - zoomedIn * 4) < 1e-6, 'dragging up 256 px zooms out two levels');
    fire('pointerup', 2, 200, 332);
  }
});

test('scroll and trackpad pinch zoom at the cursor; mouse right- and Ctrl-drag turn and tilt', async () => {
  const {m} = await load();
  {
    const {v, wheel, T} = await fakeView({phi: 0.8, follow: 'idle'});
    const p = [300, 650], grabbed = groundUnder(v, T, m.rayGround, p, 150), d0 = v.distance;
    wheel(...p, {deltaY: -450});
    assert.ok(Math.abs(v.distance - d0 / 2) < 1e-6, `a 450 px scroll up zooms in one level (${v.distance})`);
    assert.ok(off(screenOf(v, grabbed), p) < 0.5, `about the cursor (${fmt(screenOf(v, grabbed))})`);
    wheel(...p, {deltaY: 100, ctrlKey: true, timeStamp: 5000});
    assert.ok(Math.abs(v.distance - d0) < 1e-6, 'a trackpad pinch (ctrlKey) of 100 px zooms out one level');
    assert.ok(off(screenOf(v, grabbed), p) < 0.5, 'also at the cursor');
  }
  {
    const {v, wheel} = await fakeView({follow: 'follow'});
    const t0 = v.target.clone();wheel(10, 10, {deltaY: -200});
    assert.equal(v.target.distanceTo(t0), 0);assert.equal(v.follow, 'follow', 'scrolling while following zooms on the viewer');
  }
  for (const extra of [{button: 2}, {ctrlKey: true}, {shiftKey: true}]) {
    const {v, fire} = await fakeView({follow: 'follow'});
    const theta0 = v.theta, phi0 = v.phi, t0 = v.target.clone();
    fire('pointerdown', 1, 200, 400, {pointerType: 'mouse', ...extra});fire('pointermove', 1, 240, 380, {pointerType: 'mouse', ...extra});
    assert.ok(Math.abs(v.theta - (theta0 + 40 * m.ORBIT_RAD_PER_PX)) < 1e-12, `${JSON.stringify(extra)}: dragging right turns by ORBIT_RAD_PER_PX a pixel`);
    assert.ok(Math.abs(v.phi - (phi0 + 20 * m.TILT_RAD_PER_PX)) < 1e-12, 'dragging up tilts by TILT_RAD_PER_PX a pixel');
    assert.equal(v.target.distanceTo(t0), 0);assert.equal(v.follow, 'idle', 'turning ends following');
  }
});

test('follow: panning, turning and tilting end it; zooming (pinch, double tap, scroll) keeps it', async () => {
  const cases = [
    ['one-finger pan', ({fire}) => {fire('pointerdown', 1, 200, 400);fire('pointermove', 1, 220, 380);}, 'idle'],
    ['two-finger slide', ({fire}) => {fire('pointerdown', 1, 150, 400);fire('pointerdown', 2, 250, 400);for (let i = 1; i <= 4; i++) {fire('pointermove', 1, 150 + 8 * i, 400);fire('pointermove', 2, 250 + 8 * i, 400);}}, 'idle'],
    ['twist', ({fire}) => {fire('pointerdown', 1, 100, 400);fire('pointerdown', 2, 300, 400);fire('pointermove', 1, 100, 440);fire('pointermove', 2, 300, 360);}, 'idle'],
    ['tilt', ({fire}) => {fire('pointerdown', 1, 150, 400);fire('pointerdown', 2, 250, 400);fire('pointermove', 1, 150, 380);fire('pointermove', 2, 250, 380);}, 'idle'],
    ['pinch', ({fire}) => {fire('pointerdown', 1, 150, 400);fire('pointerdown', 2, 250, 400);fire('pointermove', 1, 130, 400);fire('pointermove', 2, 270, 400);}, 'follow'],
    ['double tap', ({tap, clock, runFrames}) => {tap(1, 200, 400);clock.t += 100;tap(2, 200, 400);runFrames();}, 'follow'],
    ['scroll', ({wheel}) => wheel(200, 400, {deltaY: 120}), 'follow'],
    ['a tap', ({tap}) => tap(1, 200, 400), 'follow'],
  ];
  for (const [name, act, expected] of cases) {
    const f = await fakeView({follow: 'follow'});
    act(f);
    assert.equal(f.v.follow, expected, `${name}: follow ${expected === 'idle' ? 'ends' : 'goes on'}`);
  }
});

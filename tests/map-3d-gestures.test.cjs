// The 3D map's touch gestures (station_ui/rendering/three/map-3d.js):
// - grab-the-ground panning: the ground under the fingers stays under them (ray cast onto the
//   ground), so sliding up moves the view backwards; near the horizon the move is bounded;
// - a two-finger gesture is one of pan, zoom (pinch) or rotate (twist), decided from the fingers'
//   motion, so a pinch never drags the map and a pan never zooms;
// - panning and turning end following, zooming keeps it; the one-finger orbit is unchanged.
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

/** A view with the real camera maths and gesture handling, and no renderer or DOM. */
async function fakeView({heightAt = () => 150, theta, phi = 1.0, distance = 3000, follow = 'idle'} = {}) {
  const {m, T} = await load();
  const v = Object.create(m.Map3dView.prototype);
  const listeners = {};
  v.host = {addEventListener: (type, fn) => {listeners[type] = fn;}, setPointerCapture() {}, getBoundingClientRect: () => RECT};
  v.camera = new T.PerspectiveCamera(50, RECT.width / RECT.height, 5, 400000);v.camera.updateProjectionMatrix();
  v.theta = theta ?? m.thetaOfBearing(30);v.phi = phi;v.distance = distance;
  v.target = new T.Vector3(0, heightAt(0, 0), 0);v.heightAt = heightAt;v.follow = follow;
  v.setFollowMode = mode => {v.follow = mode;};v.invalidate = () => {};v.updateControls = () => {};
  v.controls();
  const fire = (type, id, x, y, extra = {}) => listeners[type]({pointerId: id, clientX: x, clientY: y, button: 0, shiftKey: false, preventDefault() {}, ...extra});
  return {v, fire, T, m};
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

test('sliding two fingers up moves the view backwards; down forwards; right moves it left', async () => {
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

test('classifyTwoFinger tells pan, pinch and twist apart', async () => {
  const {m} = await load();
  const A = [[100, 400], [300, 400]];
  const shift = (f, dx, dy) => f.map(p => [p[0] + dx, p[1] + dy]);
  assert.equal(m.classifyTwoFinger(A, shift(A, 3, -4)), null, 'under the threshold: undecided');
  assert.equal(m.classifyTwoFinger(A, shift(A, 0, -40)), 'pan', 'both fingers up: pan');
  assert.equal(m.classifyTwoFinger(A, [[70, 400], [330, 400]]), 'zoom', 'apart: pinch');
  assert.equal(m.classifyTwoFinger(A, [[130, 404], [270, 396]]), 'zoom', 'together, a little skewed: pinch');
  assert.equal(m.classifyTwoFinger(A, [[60, 395], [330, 395]]), 'zoom', 'a pinch with its midpoint drifting: still a pinch');
  assert.equal(m.classifyTwoFinger(A, [[103, 360], [303, 362]]), 'pan', 'a pan with the spacing barely changing: still a pan');
  const twist = a => [[200 - 100 * Math.cos(a), 400 - 100 * Math.sin(a)], [200 + 100 * Math.cos(a), 400 + 100 * Math.sin(a)]];
  assert.equal(m.classifyTwoFinger(A, twist(0.3)), 'rotate', 'a twist: rotate');
  assert.equal(m.classifyTwoFinger(A, twist(0.05)), null, 'a slight twist alone decides nothing');
  assert.equal(m.classifyTwoFinger(A, [[100, 400], [340, 400]]), 'zoom', 'one finger held, the other moving away: a pinch, not a pan');
  // Touch screens report one finger's move at a time: undecided until both moved, or one went far.
  assert.equal(m.gestureSettled(A, [[75, 400], [300, 400]]), false, 'only one finger reported a 25 px move: still waiting');
  assert.equal(m.gestureSettled(A, [[70, 400], [330, 400]]), true, 'both moved: decide');
  assert.equal(m.gestureSettled(A, [[100, 400], [335, 400]]), true, 'one finger alone well past the threshold: decide');
  const motion = m.twoFingerMotion(A, [[50, 400], [350, 400]]);
  assert.ok(Math.abs(motion.zoom - 2 / 3) < 1e-9 && motion.pan === 0, 'spreading to 1.5x the spacing zooms in to 2/3 the distance');
  assert.ok(m.twoFingerMotion(A, twist(0.2)).turn > 0, 'a clockwise twist (screen, y down) is a positive turn');
});

test('a pinch zooms and never pans; a pan never zooms; each releases follow as it should', async () => {
  // Pinch with a drifting midpoint: the distance changes, the target does not move, follow stays.
  {
    const {v, fire} = await fakeView({follow: 'follow'});
    const t0 = v.target.clone(), d0 = v.distance;
    fire('pointerdown', 1, 150, 400);fire('pointerdown', 2, 250, 400);
    for (let i = 1; i <= 8; i++) {fire('pointermove', 1, 150 - 8 * i, 400 + i);fire('pointermove', 2, 250 + 8 * i, 400 + 2 * i);}
    fire('pointerup', 1, 0, 0);fire('pointerup', 2, 0, 0);
    assert.ok(v.distance < d0 * 0.6, `pinched out: distance ${d0} -> ${v.distance}`);
    assert.ok(v.target.distanceTo(t0) === 0, 'a pinch does not drag the map');
    assert.equal(v.follow, 'follow', 'zooming keeps following');
  }
  // A pinch reported one finger at a time in large steps is still a pinch.
  {
    const {v, fire} = await fakeView({});
    const t0 = v.target.clone(), d0 = v.distance;
    fire('pointerdown', 1, 120, 300);fire('pointerdown', 2, 260, 300);
    fire('pointermove', 1, 90, 300);fire('pointermove', 2, 300, 300);
    assert.ok(Math.abs(v.distance - d0 * 140 / 210) < 1e-6, `zoomed by the spacing ratio (${v.distance})`);
    assert.equal(v.target.distanceTo(t0), 0, 'and did not pan');
  }
  // Two-finger pan with a slight spacing change: the target moves, the distance does not, follow ends.
  {
    const {v, fire} = await fakeView({follow: 'follow'});
    const t0 = v.target.clone(), d0 = v.distance;
    fire('pointerdown', 1, 150, 500);fire('pointerdown', 2, 250, 500);
    for (let i = 1; i <= 10; i++) {fire('pointermove', 1, 150, 500 - 12 * i);fire('pointermove', 2, 250 + (i % 2), 500 - 12 * i);}
    assert.equal(v.distance, d0, 'a pan does not zoom');
    assert.ok(v.target.distanceTo(t0) > 50, 'a pan moves the map');
    assert.equal(v.follow, 'idle', 'a two-finger pan ends following');
  }
  // The motion before the gesture was decided is not lost: the fingers' midpoint ground stays under them.
  {
    const {v, fire, T, m} = await fakeView({});
    const grabbed = groundUnder(v, T, m.rayGround, [200, 500], 150);
    fire('pointerdown', 1, 150, 500);fire('pointerdown', 2, 250, 500);
    fire('pointermove', 1, 150, 494);fire('pointermove', 2, 250, 494);
    fire('pointermove', 1, 150, 480);fire('pointermove', 2, 250, 480);
    fire('pointermove', 1, 150, 400);fire('pointermove', 2, 250, 400);
    const at = screenOf(v, grabbed);
    assert.ok(Math.hypot(at[0] - 200, at[1] - 400) < 0.5, `the ground under the fingers followed them (${at.map(n => n.toFixed(2))})`);
  }
  // A twist turns the map with the fingers and ends following; distance and target stay.
  {
    const {v, fire, T, m} = await fakeView({phi: 0.12, follow: 'user-up'});
    const d0 = v.distance, t0 = v.target.clone(), b0 = v.bearing;
    const at = a => [[200 - 120 * Math.cos(a), 400 - 120 * Math.sin(a)], [200 + 120 * Math.cos(a), 400 + 120 * Math.sin(a)]];
    const grabbed = groundUnder(v, T, m.rayGround, at(0)[0], 150);
    fire('pointerdown', 1, ...at(0)[0]);fire('pointerdown', 2, ...at(0)[1]);
    for (let i = 1; i <= 6; i++) {const f = at(i * 0.05);fire('pointermove', 1, ...f[0]);fire('pointermove', 2, ...f[1]);}
    assert.equal(v.distance, d0);assert.equal(v.target.distanceTo(t0), 0);
    assert.ok(Math.abs(((v.bearing - b0 + 540) % 360) - 180 + 17.19) < 0.1, `a 17.2 degree clockwise twist turns the bearing back by as much (${b0} -> ${v.bearing})`);
    const now = screenOf(v, grabbed), finger = at(0.3)[0];
    assert.ok(Math.hypot(now[0] - finger[0], now[1] - finger[1]) < 8, `the ground turned with the finger (${now.map(n => n.toFixed(1))} vs ${finger.map(n => n.toFixed(1))})`);
    assert.equal(v.follow, 'idle', 'turning ends following');
  }
});

test('one finger still orbits; a right-drag pans by grabbing the ground', async () => {
  const {m} = await load();
  {
    const {v, fire} = await fakeView({follow: 'follow'});
    const theta0 = v.theta, t0 = v.target.clone();
    fire('pointerdown', 1, 200, 400);fire('pointermove', 1, 240, 400);
    assert.ok(Math.abs(v.theta - (theta0 + 40 * m.ORBIT_RAD_PER_PX)) < 1e-12, 'dragging right turns by ORBIT_RAD_PER_PX a pixel');
    assert.equal(v.target.distanceTo(t0), 0);assert.equal(v.follow, 'idle');
  }
  {
    const {v, fire, T} = await fakeView({});
    const grabbed = groundUnder(v, T, m.rayGround, [200, 500], 150);
    fire('pointerdown', 1, 200, 500, {button: 2});fire('pointermove', 1, 230, 420);fire('pointermove', 1, 260, 380);
    const at = screenOf(v, grabbed);
    assert.ok(Math.hypot(at[0] - 260, at[1] - 380) < 0.5, `a right-drag keeps the ground under the cursor (${at.map(n => n.toFixed(2))})`);
  }
});

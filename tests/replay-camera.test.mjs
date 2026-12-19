// The replay views' camera (station_ui/rendering/three/replay-scene.js replayGestureView with the
// 3D map's attachMapGestures), without a browser: the real gesture code and camera maths against a
// Three.js camera, a rocket that moves and no renderer or DOM.
// - Follow is the default: the camera tracks the rocket; a pinch, double tap, two-finger tap or
//   scroll zooms and keeps following (about the rocket).
// - A pan, twist, two-finger tilt, right-drag or sideways scroll leaves following for a free view
//   from where the camera is (the picture does not jump); the free view then stays put while the
//   rocket flies (scrubbing, playback at any speed), and the gestures are the 3D map's: the point
//   under the finger stays under it (from below too), a pinch zooms about the fingers.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
const folder = new URL('../station_ui/rendering/three/', import.meta.url);
const load = name => import('data:text/javascript;base64,' + fs.readFileSync(new URL(name, folder)).toString('base64'));
const T = await load('three.core.js');
const scene = await load('replay-scene.js');
const RECT = {left: 0, top: 0, width: 390, height: 440};

/**
 * A replay camera as the flight scene keeps it: mode 'follow' (tracks h.rocket) or 'orbit' (the
 * free view about view.target), placed with cameraPose. Time is the test's (clock.t, ms).
 */
function harness({mode = 'follow', theta = 0.75, phi = 1.25, distance = 60, rocket = [0, 300, 0]} = {}) {
  const view = {mode, theta, phi, distance, target: new T.Vector3(...rocket)}, h = {view, rocket: rocket.slice(), releases: 0};
  const camera = new T.PerspectiveCamera(50, RECT.width / RECT.height, 0.05, 4e6);camera.updateProjectionMatrix();
  let lookAt = rocket.slice();
  const place = () => {
    const pose = scene.cameraPose(view.mode, {rocket: h.rocket, theta: view.theta, phi: view.phi, distance: view.distance, target: view.mode === 'orbit' ? view.target.toArray() : null});
    camera.position.set(...pose.position);camera.up.set(...pose.up);camera.lookAt(...pose.target);camera.updateMatrixWorld();lookAt = pose.target;
  };
  const enterFree = () => {
    h.releases++;place();const o = scene.orbitFromPose(camera.position.toArray(), lookAt);
    view.target.set(...lookAt);Object.assign(view, o, {mode: 'orbit'});
  };
  const listeners = {}, clock = {t: 1000}, frames = [];
  globalThis.requestAnimationFrame = fn => {frames.push(fn);return frames.length;};
  globalThis.cancelAnimationFrame = id => {frames[id - 1] = null;};
  const el = {addEventListener: (type, fn) => {listeners[type] = fn;}, setPointerCapture() {}, getBoundingClientRect: () => RECT};
  const gv = scene.replayGestureView(T, view, {camera, place, following: () => view.mode !== 'orbit', release: enterFree, phi: [0.08, Math.PI - 0.08], distance: [1, 2e5], invalidate() {}, clock: () => clock.t});
  const gestures = scene.attachMapGestures(el, gv);
  const fire = (type, id, x, y, extra = {}) => listeners[type]({pointerId: id, pointerType: 'touch', clientX: x, clientY: y, button: 0, shiftKey: false, ctrlKey: false, timeStamp: clock.t, preventDefault() {}, ...extra});
  const wheel = (x, y, extra = {}) => listeners.wheel({clientX: x, clientY: y, deltaX: 0, deltaY: 0, deltaMode: 0, ctrlKey: false, shiftKey: false, timeStamp: clock.t, preventDefault() {}, ...extra});
  const runFrames = (ms = 16, max = 1000) => {let n = 0;while (n < max) {const i = frames.findIndex(Boolean);if (i < 0) break;const fn = frames[i];frames[i] = null;clock.t += ms;fn(clock.t);n++;}return n;};
  const tap = (id, x, y) => {fire('pointerdown', id, x, y);clock.t += 60;fire('pointerup', id, x, y);};
  /** A one-finger drag through the points, 16 ms apart. */
  const drag = (points, extra = {}) => {fire('pointerdown', 1, ...points[0], extra);for (const p of points.slice(1)) {clock.t += 16;fire('pointermove', 1, ...p, extra);}clock.t += 200;fire('pointerup', 1, ...points.at(-1), extra);};
  /** Where a scene point is on screen with the camera placed. */
  const screenOf = point => {place();const p = new T.Vector3(...point).project(camera);return [(p.x + 1) / 2 * RECT.width, (1 - p.y) / 2 * RECT.height];};
  /** The point on the level through the free view's target under a screen point. */
  const planeUnder = p => {place();const o = camera.position, d = new T.Vector3(p[0] / RECT.width * 2 - 1, 1 - p[1] / RECT.height * 2, 0.5).unproject(camera).sub(o);const [x, z] = scene.rayGround([o.x, o.y, o.z], [d.x, d.y, d.z], view.target.y, 1e9, true);return [x, view.target.y, z];};
  const cameraAt = () => {place();return camera.position.toArray();};
  return Object.assign(h, {camera, place, fire, wheel, tap, drag, runFrames, clock, screenOf, planeUnder, cameraAt, gestures});
}
const off = (a, b) => Math.hypot(...a.map((v, i) => v - b[i]));

test('follow is the default and tracks the rocket; a pinch zooms about it and keeps following', () => {
  const h = harness();
  const before = h.cameraAt();h.rocket = [40, 900, -20];
  assert.ok(off(h.cameraAt(), before) > 500, 'the camera moves with the rocket');
  assert.ok(off(h.screenOf(h.rocket), [RECT.width / 2, RECT.height / 2]) < 1e-6, 'the rocket stays in the middle');
  const d0 = h.view.distance;
  h.fire('pointerdown', 1, 150, 220);h.fire('pointerdown', 2, 240, 220);
  for (let i = 1; i <= 6; i++) {h.clock.t += 16;h.fire('pointermove', 1, 150 - 8 * i, 220);h.fire('pointermove', 2, 240 + 8 * i, 220);}
  h.fire('pointerup', 1, 102, 220);h.fire('pointerup', 2, 288, 220);
  assert.ok(h.view.distance < d0 * 0.7, `a pinch zooms in (${d0} -> ${h.view.distance.toFixed(1)})`);
  assert.equal(h.view.mode, 'follow', 'a pinch keeps following');
  assert.equal(h.releases, 0);
  assert.ok(off(h.screenOf(h.rocket), [RECT.width / 2, RECT.height / 2]) < 1e-6, 'the rocket stays in the middle through the pinch');
});

test('double tap, a two-finger tap and scrolling zoom and keep following', () => {
  const h = harness(), d0 = h.view.distance;
  h.tap(1, 100, 300);h.clock.t += 100;h.tap(1, 104, 302);h.runFrames();
  assert.ok(Math.abs(h.view.distance - d0 / 2) < 1e-6, `double tap halves the distance (${h.view.distance})`);
  h.fire('pointerdown', 1, 150, 220);h.fire('pointerdown', 2, 240, 220);h.clock.t += 80;h.fire('pointerup', 2, 240, 220);h.fire('pointerup', 1, 150, 220);h.runFrames();
  assert.ok(Math.abs(h.view.distance - d0) < 1e-6, `a two-finger tap doubles it back (${h.view.distance})`);
  h.wheel(80, 80, {deltaY: -450});
  assert.ok(Math.abs(h.view.distance - d0 / 2) < 1e-6, 'a wheel notch of 450 px zooms in a level');
  assert.equal(h.view.mode, 'follow');assert.equal(h.releases, 0);
});

test('one finger leaves following for a free view without the picture jumping, then grabs the plane', () => {
  for (const [theta, phi] of [[0.75, 1.25], [2.5, 0.6], [-1, 1.9]]) {
    const h = harness({theta, phi}), start = h.cameraAt();
    const from = [190, 260];
    h.fire('pointerdown', 1, ...from);h.clock.t += 16;h.fire('pointermove', 1, from[0] + 0.5, from[1]);
    assert.equal(h.view.mode, 'orbit', 'a pan leaves following');
    assert.ok(off(h.cameraAt(), start) < 1, `the free view starts where the follow camera was (${off(h.cameraAt(), start).toFixed(3)} m)`);
    let at = [from[0] + 0.5, from[1]];
    const grabbed = h.planeUnder(at);
    for (let i = 1; i <= 10; i++) {at = [from[0] + 9 * i, from[1] - 7 * i];h.clock.t += 16;h.fire('pointermove', 1, ...at);}
    assert.ok(off(h.screenOf(grabbed), at) < 0.5, `theta ${theta} phi ${phi}: the grabbed point stays under the finger (${h.screenOf(grabbed).map(v => v.toFixed(2))} vs ${at})`);
    h.clock.t += 300;h.fire('pointerup', 1, ...at);
  }
});

test('the free view stays put while the rocket flies (scrubbing and any playback speed)', () => {
  const h = harness();
  h.drag([[200, 300], [180, 280], [150, 260]]);
  assert.equal(h.view.mode, 'orbit');
  const camera = h.cameraAt();
  for (const rocket of [[0, 3000, 100], [500, 10000, -200], [0, 0, 0], [800, 50, 400]]) {h.rocket = rocket;assert.ok(off(h.cameraAt(), camera) < 1e-9, 'the camera does not track the rocket');}
});

test('free view: a pinch zooms about the fingers, a twist turns about them, two fingers tilt, right-drag turns and tilts', () => {
  const h = harness({mode: 'orbit', rocket: [0, 400, 0]});
  // Pinch about (160, 250).
  let grabbed = h.planeUnder([160, 250]);
  h.fire('pointerdown', 1, 120, 250);h.fire('pointerdown', 2, 200, 250);
  for (let i = 1; i <= 8; i++) {h.clock.t += 16;h.fire('pointermove', 1, 120 - 6 * i, 250);h.fire('pointermove', 2, 200 + 6 * i, 250);}
  h.fire('pointerup', 1, 72, 250);h.fire('pointerup', 2, 248, 250);
  assert.ok(off(h.screenOf(grabbed), [160, 250]) < 0.5, `a pinch keeps the ground under the fingers' midpoint (${h.screenOf(grabbed).map(v => v.toFixed(2))})`);
  // Twist about (195, 250).
  const c = [195, 250], theta0 = h.view.theta, pair = a => [[c[0] - 80 * Math.cos(a), c[1] - 80 * Math.sin(a)], [c[0] + 80 * Math.cos(a), c[1] + 80 * Math.sin(a)]];
  grabbed = h.planeUnder(c);
  h.fire('pointerdown', 1, ...pair(0)[0]);h.fire('pointerdown', 2, ...pair(0)[1]);
  for (let i = 1; i <= 10; i++) {const p = pair(0.06 * i);h.clock.t += 16;h.fire('pointermove', 1, ...p[0]);h.fire('pointermove', 2, ...p[1]);}
  h.fire('pointerup', 1, 0, 0);h.fire('pointerup', 2, 0, 0);
  assert.ok(Math.abs(h.view.theta - theta0 - 0.6) < 1e-6, `a clockwise twist turns the scene clockwise (theta ${theta0} -> ${h.view.theta})`);
  assert.ok(off(h.screenOf(grabbed), c) < 0.5, 'the twist turns about the fingers');
  // Two fingers sliding up tilt towards the horizon (and from below with more).
  const phi0 = h.view.phi;
  h.fire('pointerdown', 1, 130, 350);h.fire('pointerdown', 2, 260, 350);
  for (let i = 1; i <= 8; i++) {h.clock.t += 16;h.fire('pointermove', 1, 130, 350 - 10 * i);h.fire('pointermove', 2, 260, 350 - 10 * i);}
  h.fire('pointerup', 1, 0, 0);h.fire('pointerup', 2, 0, 0);
  assert.ok(Math.abs(h.view.phi - (phi0 + 80 * scene.TILT_RAD_PER_PX)) < 1e-6, `sliding up 80 px tilts 40 degrees (${phi0} -> ${h.view.phi})`);
  // Right-drag: sideways turns (dragging right raises the bearing), up and down tilts.
  const b0 = scene.replayBearing(h.view.theta), p1 = h.view.phi;
  h.drag([[100, 200], [150, 210]], {pointerType: 'mouse', button: 2});
  assert.ok(Math.abs(((scene.replayBearing(h.view.theta) - b0 + 540) % 360) - 180 - 50 * 0.8) < 1e-6, 'a right-drag 50 px right raises the bearing 40 degrees');
  assert.ok(Math.abs(h.view.phi - (p1 - 10 * scene.TILT_RAD_PER_PX)) < 1e-6, 'and 10 px down tilts towards straight down');
});

test('a twist, a two-finger tilt and a right-drag each leave following too', () => {
  const twist = harness(), c = [195, 250], pair = a => [[c[0] - 80 * Math.cos(a), c[1] - 80 * Math.sin(a)], [c[0] + 80 * Math.cos(a), c[1] + 80 * Math.sin(a)]];
  twist.fire('pointerdown', 1, ...pair(0)[0]);twist.fire('pointerdown', 2, ...pair(0)[1]);
  for (let i = 1; i <= 10; i++) {const p = pair(0.06 * i);twist.clock.t += 16;twist.fire('pointermove', 1, ...p[0]);twist.fire('pointermove', 2, ...p[1]);}
  assert.equal(twist.view.mode, 'orbit', 'a twist');
  const tilt = harness();
  tilt.fire('pointerdown', 1, 130, 350);tilt.fire('pointerdown', 2, 260, 350);
  for (let i = 1; i <= 4; i++) {tilt.clock.t += 16;tilt.fire('pointermove', 1, 130, 350 - 10 * i);tilt.fire('pointermove', 2, 260, 350 - 10 * i);}
  assert.equal(tilt.view.mode, 'orbit', 'a two-finger tilt');
  const mouse = harness();mouse.drag([[100, 200], [140, 200]], {pointerType: 'mouse', button: 2});
  assert.equal(mouse.view.mode, 'orbit', 'a right-drag');
});

test('trackpad drift cannot turn or tilt the replay camera or interrupt following', () => {
  for (const mode of ['follow', 'orbit']) {
    const h = harness({mode});
    const {theta, phi, distance} = h.view;
    h.wheel(100, 100, {deltaX: 60});
    assert.equal(h.view.distance, distance, 'horizontal motion alone leaves zoom unchanged');
    h.wheel(100, 100, {deltaX: 60, deltaY: -450});
    assert.ok(Math.abs(h.view.distance - distance / 2) < 1e-6, 'vertical motion still zooms');
    assert.equal(h.view.theta, theta);
    assert.equal(h.view.phi, phi);
    assert.equal(h.view.mode, mode);
    assert.equal(h.releases, 0);
  }
});

test('from below the rocket the free view still grabs its level', () => {
  const h = harness({mode: 'orbit', phi: 2.4, rocket: [0, 2000, 0]});
  const from = [195, 120], grabbed = h.planeUnder(from);
  h.fire('pointerdown', 1, ...from);let at = from;
  for (let i = 1; i <= 8; i++) {at = [from[0] - 6 * i, from[1] + 5 * i];h.clock.t += 16;h.fire('pointermove', 1, ...at);}
  assert.ok(off(h.screenOf(grabbed), at) < 0.5, `looking up, the grabbed point stays under the finger (${h.screenOf(grabbed).map(v => v.toFixed(2))} vs ${at})`);
});

test('a quick release flings the free view on, slowing to a stop', () => {
  const h = harness();
  h.fire('pointerdown', 1, 100, 300);
  for (let i = 1; i <= 6; i++) {h.clock.t += 16;h.fire('pointermove', 1, 100 + 12 * i, 300);}
  const released = h.view.target.clone();h.fire('pointerup', 1, 172, 300);
  const frames = h.runFrames();
  assert.ok(frames > 5 && frames < 200, `the fling runs and ends (${frames} frames)`);
  assert.ok(h.view.target.distanceTo(released) > 1, 'the fling carries the view on');
});

test('orbitFromPose gives the pose back to cameraPose', () => {
  for (const [theta, phi, d] of [[0.3, 0.7, 40], [-2, 2.2, 900], [3, 1.4, 12]]) {
    const target = [5, 60, -9], pose = scene.cameraPose('orbit', {theta, phi, distance: d, target});
    const o = scene.orbitFromPose(pose.position, target);
    const back = scene.cameraPose('orbit', {...o, target});
    assert.ok(off(back.position, pose.position) < 1e-9, `${theta} ${phi} ${d}`);
  }
  assert.equal(scene.orbitFromPose([1, 2, 3], [1, 2, 3]), null);
  assert.equal(scene.replayBearing(0), 0);assert.equal(Math.round(scene.replayBearing(Math.PI / 2)), 270, 'a camera east of its target looks west');
  assert.equal(scene.CAMERA_LABELS.orbit, 'Free view');
  assert.match(scene.followLabel(true), /Following the rocket/);assert.match(scene.followLabel(false), /Free view/);
});

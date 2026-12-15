const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');

const map = vm.createContext({window: {}, CustomEvent: class {}});
vm.runInContext(fs.readFileSync('static/ground_map/15_user_motion.js', 'utf8'), map);
vm.runInContext(fs.readFileSync('static/ground_map/08_heading_and_gestures.js', 'utf8'), map);
const cameraStep = map.userCameraHeadingStep || map.userHeadingStep;

function turn(from, to) {
    return ((to - from + 540) % 360) - 180;
}

test('A stationary reader can hold the map still despite small compass noise', () => {
    let bearing = 37;
    for (const sample of [37.3, 36.4, 37.6, 36.8, 37.1]) {
        const step = cameraStep(bearing, sample, 40);
        assert.equal(step.deg, 37);
        assert.equal(step.settled, true);
        bearing = step.deg;
    }
});

test('Camera crosses north on the short arc in both directions', () => {
    for (const [from, target] of [[359, 1], [1, 359]]) {
        let bearing = from;
        for (let frame = 0; frame < 15; frame++) {
            const next = cameraStep(bearing, target, 25);
            assert(Math.abs(turn(bearing, next.deg)) <= 2);
            assert(Math.abs(turn(next.deg, target)) <= Math.abs(turn(bearing, target)) + 1e-8);
            bearing = next.deg;
        }
        assert(Math.abs(turn(bearing, target)) <= 1);
    }
});

test('The map follows a large turn with a bounded per-second rate', () => {
    for (const interval of [16, 40]) {
        let bearing = 20;
        for (let elapsed = 0; elapsed < 1100; elapsed += interval) {
            const step = cameraStep(bearing, 110, interval);
            const delta = turn(bearing, step.deg);
            assert(delta >= 0 && delta <= 180 * interval / 1000 + 1e-8);
            bearing = step.deg;
        }
        assert(Math.abs(turn(bearing, 110)) < 1);
    }
});

test('The 3D camera gets the same device-only sample filter', () => {
    map.window.dispatchEvent = () => {};
    map.publishUserHeading(12);
    assert.equal(map.window.__gs26_user_heading_deg, 12);
    assert.equal(typeof map.window.__gs26_user_camera_heading_step, 'function');
    assert.equal(map.window.__gs26_user_camera_heading_step, map.userCameraHeadingStep);
});

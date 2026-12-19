const assert = require('node:assert/strict');
const test = require('node:test');
const api = require('../assets/browser/graph_readout.js');

const box = {w: 600, h: 200};
const size = {w: 140, h: 60};
const overlaps = (at, p) => p.x >= at.left && p.x <= at.left + size.w && p.y >= at.top && p.y <= at.top + size.h;
const insideBox = (at, b = box, s = size) => at.left >= 0 && at.top >= 0 && at.left + s.w <= b.w && at.top + s.h <= b.h;

test('the pop-up sits beside the snapped samples, right first', () => {
    const points = [{x: 100, y: 50}, {x: 100, y: 150}];
    const at = api.place(box, size, points);
    assert.equal(at.side, 'right');
    assert.ok(points.every(p => !overlaps(at, p)));
    assert.ok(insideBox(at));
});

test('near the right edge it flips to the left of the samples', () => {
    const points = [{x: 560, y: 100}];
    const at = api.place(box, size, points);
    assert.equal(at.side, 'left');
    assert.ok(!overlaps(at, points[0]));
    assert.ok(insideBox(at));
});

test('on a narrow graph it goes above or below the samples, inside the graph', () => {
    const narrow = {w: 200, h: 200};
    for (const y of [40, 100, 170]) {
        const points = [{x: 100, y}];
        const at = api.place(narrow, size, points);
        assert.ok(['above', 'below'].includes(at.side), JSON.stringify(at));
        assert.ok(insideBox(at, narrow), JSON.stringify({y, at}));
        assert.ok(!overlaps(at, points[0]), JSON.stringify({y, at}));
    }
});

test('a graph too small for any free side gets the pop-up just above it, never over the sample', () => {
    const tiny = {w: 160, h: 60}, big = {w: 150, h: 80};
    for (const y of [5, 30, 55]) {
        const at = api.place(tiny, big, [{x: 80, y}], 200);
        assert.equal(at.side, 'outside');
        assert.ok(at.left >= 0 && at.left + big.w <= tiny.w, JSON.stringify(at));
        assert.ok(at.top + big.h <= 0, 'entirely above the graph: ' + JSON.stringify(at));
    }
});

test('without visible room above, a too-small graph keeps the pop-up inside at the larger margin', () => {
    const tiny = {w: 160, h: 60}, big = {w: 150, h: 50};
    const high = api.place(tiny, big, [{x: 80, y: 50}], 20);
    assert.equal(high.side, 'over');
    assert.equal(high.top, 4, 'the sample is low: the pop-up takes the top');
    const low = api.place(tiny, big, [{x: 80, y: 8}], 20);
    assert.equal(low.top, 6, 'the sample is high: the pop-up takes the bottom');
    for (const at of [high, low]) assert.ok(at.left >= 0 && at.left + big.w <= tiny.w && at.top >= 0);
});

test('the time axis zoom maps the plot onto the window', () => {
    const ticks = value => ({style: {getPropertyValue: name => value[name] ?? ''}});
    assert.deepEqual(api.windowOf(null), [0, 1]);
    assert.deepEqual(api.windowOf(ticks({})), [0, 1]);
    assert.deepEqual(api.windowOf(ticks({'--gs26-time-low': '0.25', '--gs26-time-high': '0.5'})), [0.25, 0.5]);
    assert.deepEqual(api.windowOf(ticks({'--gs26-time-low': '0.6', '--gs26-time-high': '0.5'})), [0, 1]);
});

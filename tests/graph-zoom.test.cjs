// Zoom and pan math of every graph (assets/browser/graph_zoom.js): clamping, linked graphs,
// a live view that stays put, and reset.
const assert = require('node:assert/strict');
const test = require('node:test');
const z = require('../assets/browser/graph_zoom.js');

const close = (actual, expected, eps = 1e-9) =>
    assert.ok(actual.every((v, i) => Math.abs(v - expected[i]) <= eps), JSON.stringify({actual, expected}));

test('the default view is null and zooming in starts from the whole range', () => {
    const view = z.zoomAt(null, [0, 10], 0.5, 0.5);
    close(view, [2.5, 7.5]);
    // At the pointer: the point under it stays under it.
    const atLeft = z.zoomAt(null, [0, 10], 0.2, 0.5);
    close(atLeft, [1, 6]);
    assert.ok(Math.abs((2 - atLeft[0]) / (atLeft[1] - atLeft[0]) - 0.2) < 1e-9);
});

test('zooming out to the whole range or past it returns to the default view', () => {
    assert.equal(z.zoomAt([2.5, 7.5], [0, 10], 0.5, 2), null);
    assert.equal(z.zoomAt([2.5, 7.5], [0, 10], 0.5, 10), null);
    assert.equal(z.normal([0, 10], [0, 10]), null);
});

test('a view stays inside the range and is never narrower than the deepest zoom', () => {
    close(z.normal([-3, 2], [0, 10]), [0, 5]);
    close(z.normal([8, 14], [0, 10]), [4, 10]);
    const deepest = z.normal([5, 5], [0, 10]);
    close([deepest[1] - deepest[0]], [10 * z.MIN_FRACTION]);
    let view = null;
    for (let i = 0; i < 40; i++) view = z.zoomAt(view, [0, 10], 0.5, 0.5);
    close([view[1] - view[0]], [10 * z.MIN_FRACTION]);
    assert.equal(z.normal([1, 2], [3, 3]), null, 'no range: default');
    assert.equal(z.normal([NaN, 2], [0, 10]), null);
});

test('panning moves a zoomed view and stops at the ends; the default view does not pan', () => {
    close(z.panBy([2, 4], [0, 10], 0.5), [3, 5]);
    close(z.panBy([2, 4], [0, 10], -5), [0, 2]);
    close(z.panBy([2, 4], [0, 10], 50), [8, 10]);
    assert.equal(z.panBy(null, [0, 10], 0.5), null);
});

test('a dragged range on a time axis becomes the view', () => {
    close(z.select(null, [0, 10], 0.6, 0.2), [2, 6]);
    close(z.select([2, 6], [0, 10], 0, 0.5), [2, 4]);
});

test('linked graphs share one view; a new member gets it; reset returns all to default', () => {
    const groups = z.createGroups();
    const seen = {a: [], b: [], c: []};
    const member = name => ({show: view => seen[name].push(view)});
    const [a, b, c] = [member('a'), member('b'), member('c')];
    groups.join('sim:time', a);
    groups.join('sim:time', b);
    groups.set('sim:time', [1, 2]);
    assert.deepEqual(seen.a.at(-1), [1, 2]);
    assert.deepEqual(seen.b.at(-1), [1, 2]);
    groups.join('sim:time', c);
    assert.deepEqual(seen.c.at(-1), [1, 2], 'a graph shown later joins at the shared view');
    const before = seen.a.length;
    groups.set('sim:time', [1, 2]);
    assert.equal(seen.a.length, before, 'the same view is not sent again');
    groups.set('sim:time', null);
    for (const name of ['a', 'b', 'c']) assert.equal(seen[name].at(-1), null);
    groups.leave('sim:time', a); groups.leave('sim:time', b); groups.leave('sim:time', c);
    assert.equal(groups.size('sim:time'), 0);
    assert.equal(groups.view('sim:time'), null, 'the group goes with its last graph');
});

test('graphs without a link zoom alone', () => {
    const groups = z.createGroups();
    const one = groups.key(''), two = groups.key('');
    assert.notEqual(one, two);
    const seen = [];
    groups.join(one, {show: v => seen.push(['one', v])});
    groups.join(two, {show: v => seen.push(['two', v])});
    groups.set(one, [3, 4]);
    assert.deepEqual(seen.at(-1), ['one', [3, 4]]);
    assert.equal(groups.view(two), null);
});

test('a live view stays on its times while the window moves, and follows again after reset', () => {
    // A 60 s window ending at network time 1 000 000 ms; zoomed to 10 s in its middle.
    const duration = 60000;
    const at = end => [end - duration, end];
    const view = z.zoomAt(null, at(1000000), 0.5, 1 / 6);
    close(view, [965000, 975000]);
    close(z.fractions(view, at(1000000)), [25 / 60, 35 / 60]);
    // Five seconds of samples later the same times sit further left: the view stays put.
    close(z.fractions(view, at(1005000)), [20 / 60, 30 / 60]);
    // When those times have left the kept window, the view stays at its oldest part.
    close(z.fractions(view, at(1100000)), [0, 10 / 60]);
    // Reset: the whole window again, following the newest samples.
    close(z.fractions(null, at(1100000)), [0, 1]);
});

test('linked live charts with different windows show the same times', () => {
    const view = [965000, 975000];
    close(z.fractions(view, [940000, 1000000]), [25 / 60, 35 / 60]);
    close(z.fractions(view, [950000, 1000000]), [15 / 50, 25 / 50]);
});

test('ctrl or cmd wheel zooms; a plain wheel scrolls the page; sideways pans only when zoomed', () => {
    const wheel = (o) => ({deltaX: 0, deltaY: 0, ctrlKey: false, metaKey: false, shiftKey: false, ...o});
    assert.equal(z.wheelIntent(wheel({deltaY: 100}), false), 'none');
    assert.equal(z.wheelIntent(wheel({deltaY: 100}), true), 'none', 'a plain wheel over a zoomed graph still scrolls');
    assert.equal(z.wheelIntent(wheel({deltaY: -3, ctrlKey: true}), false), 'zoom', 'a trackpad pinch');
    assert.equal(z.wheelIntent(wheel({deltaY: 100, metaKey: true}), false), 'zoom');
    assert.equal(z.wheelIntent(wheel({deltaX: 40, deltaY: 2}), false), 'none');
    assert.equal(z.wheelIntent(wheel({deltaX: 40, deltaY: 2}), true), 'pan');
    assert.equal(z.wheelIntent(wheel({deltaY: 100, shiftKey: true}), true), 'pan');
    assert.ok(z.wheelFactor(-100, 0) < 1 && z.wheelFactor(100, 0) > 1);
    assert.ok(Math.abs(z.wheelFactor(100, 0) * z.wheelFactor(-100, 0) - 1) < 1e-12);
    assert.equal(z.wheelFactor(3, 1), z.wheelFactor(48, 0), 'lines count as 16 px');
});

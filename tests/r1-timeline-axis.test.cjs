const {test} = require('node:test');
const assert = require('node:assert/strict');
const {ticks} = require('../assets/browser/time_axis.js');
const {axisTicks, fitLabel, networkTick, layoutLabels} = require('../src/telemetry_dashboard/replay/workspace/timeline/axis.js');

test('positions the existing elapsed ticks against actual network timestamps', () => {
    const start = 1750000000227;
    const end = start + 4750;
    const result = axisTicks(ticks, start, end, 430, 16);
    assert.equal(result[0], start);
    assert.equal(result.at(-1), end);
    assert.ok(result.every((stamp, i) => Number.isInteger(stamp) && (!i || stamp > result[i - 1])));
    assert.deepEqual(axisTicks(ticks, start, start, 320, 32), [start]);
    assert.deepEqual(axisTicks(ticks, end, start, 320, 32), []);
});

test('separates 12-hour and 24-hour labels at the recorded date, including sub-second ticks', () => {
    const at = new Date(2024, 8, 8, 15, 6, 5, 107).getTime();
    assert.equal(networkTick(at, false, true), '03:06:05.107 PM');
    assert.equal(networkTick(at, true, false), '15:06:05');
});

test('fits text by measured width and keeps crowded, coincident or oversized labels off the rail', () => {
    assert.equal(fitLabel(0, 48, 200, -8, 8), 0);
    assert.equal(fitLabel(0, 48, 200, 48, 8), null);
    assert.equal(fitLabel(200, 48, 200, 48, 8), 152);
    assert.equal(fitLabel(100, 201, 200, -8, 8), null);
});

test('ticks keep both edges readable while overlapping event captions leave their marks in place', () => {
    function label(text, width) {
        return {textContent: text, style: {}, getBoundingClientRect: () => ({width})};
    }
    const ticks = [0, 50, 100, 150, 200].map(x => [x, label('12:00:00 PM', 74)]);
    layoutLabels(ticks, 200, 6, true);
    assert.deepEqual(ticks.map(([, el]) => el.style.visibility), ['visible', 'hidden', 'hidden', 'hidden', 'visible']);
    assert.equal(ticks[0][1].style.left, '0px');
    assert.equal(ticks.at(-1)[1].style.left, '-74px');
    const marks = [[0, label('Book open', 65)], [1, label('Book closed', 80)], [200, label('End', 25)]];
    layoutLabels(marks, 200, 6);
    assert.deepEqual(marks.map(([x]) => x), [0, 1, 200]);
    assert.deepEqual(marks.map(([, el]) => el.style.visibility), ['visible', 'hidden', 'visible']);
    assert.equal(marks.at(-1)[1].style.left, '-25px');
});

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {ticks} = require('../assets/browser/time_axis.js');
const {axisTicks, fitLabel, networkTick} = require('../src/telemetry_dashboard/replay/workspace/timeline/axis.js');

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

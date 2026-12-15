const assert = require('node:assert/strict');
const test = require('node:test');
const fs = require('node:fs');
const path = require('node:path');
const file = path.join(__dirname, '../assets/browser/time_axis.js');
const api = fs.existsSync(file) ? require(file) : {};
const read = rel => fs.readFileSync(path.join(__dirname, '..', rel), 'utf8');

test('small elapsed spans use regular half seconds with units', () => {
    assert.equal(typeof api.ticks, 'function', 'A regular time axis is required');
    assert.deepEqual(api.ticks(0,2500,480,16).map(t=>t.label),
        ['0 s','0.5 s','1 s','1.5 s','2 s','2.5 s']);
});
test('the shared zero is labeled once across a signed range', () => {
    const ticks=api.ticks(-3000,9000,640,16);
    assert.ok(ticks.some(t=>t.label==='0 s'));
    assert.ok(ticks.some(t=>t.label.startsWith('−')));
    const step=ticks[1].ms-ticks[0].ms;
    assert.ok(ticks.slice(1).every((t,i)=>t.ms-ticks[i].ms===step));
});
test('time labels adapt to narrow and enlarged text', () => {
    const counts=[[960,16],[320,16],[320,32]].map(([px,font])=>api.ticks(-900000,0,px,font).length);
    assert.ok(counts[0]>counts[1] && counts[1]>counts[2] && counts[2]>=2,counts.join(', '));
    assert.ok(api.ticks(-900000,0,480,16).every(t=>t.label.endsWith(' min')));
});
test('missing timing produces no manufactured labels', () => {
    for(const [a,b] of [[0,0],[NaN,80],[30,0],[0,Infinity]]) assert.deepEqual(api.ticks(a,b,480,16),[]);
});
test('zoom preserves cursor anchor and clamps to original bounds', () => {
    assert.deepEqual(api.zoom([0,1],.25,.5,10000),[.125,.625]);
    assert.deepEqual(api.zoom([.125,.625],.25,10,10000),[0,1]);
    assert.ok(api.zoom([0,1],1,0,10000)[1]-api.zoom([0,1],1,0,10000)[0]>=.000099);
});
test('dragging either direction selects the same time interval', () => {
    assert.deepEqual(api.selection([.2,.8],.25,.75),api.selection([.2,.8],.75,.25));
    assert.ok(Math.abs(api.selection([.2,.8],.25,.75)[0]-.35)<1e-9);
});
test('coincident labels retain every original event in stable chronological order', () => {
    const events=[{ms:1000,label:'Shelf B'},{ms:0,label:'Opened'},{ms:1000,label:'Shelf A'}];
    assert.deepEqual(api.visibleEvents(events,-1,1000).map(x=>x.label),['Opened','Shelf B','Shelf A']);
    assert.deepEqual(api.visibleEvents(events,2000,2500),[]);
});
test('Data and network history mount the shared time axis', () => {
    for (const rel of ['data/data_tab/chart_group.rs','network/connection_status_tab.rs'])
        assert.match(read('src/telemetry_dashboard/'+rel),/TimeAxis \{/);
});

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const code = fs.readFileSync('static/ground_map/12_overlays.js', 'utf8');
const context = vm.createContext({});
vm.runInContext(code, context);
const view = {width: 320, height: 240};
for (const [name, x, y] of [
    ['left', 0, 120], ['right', 319, 120], ['top', 160, 0], ['bottom', 160, 239],
    ['top left', 0, 0], ['top right',319,0], ['bottom left',0,239], ['bottom right',319,239]
]) {
    test('Entire library marker label fits at '+name, () => {
        const item={x, y, w:148, h:34, kind:'marker', role:'place', priority:2};
        const [s]=context.layoutMapOverlayLabels([item], [], view);
        assert(s.visible);
        assert(x+s.dx >= 0 && x+s.dx+item.w <= view.width &&
               y+s.dy >= 0 && y+s.dy+item.h <= view.height, 'caption leaves the map');
    });
}
test('A distant marker stays with its real point outside the viewport', () => {
    const item={x:1000,y:120,w:148,h:34,kind:'marker',role:'place',priority:2};
    const [s]=context.layoutMapOverlayLabels([item],[],view);
    assert(item.x+s.dx>view.width);
});

test('A recorded search team name fits beside the corner marker', () => {
    const item = {x: 315, y: 236, w: 105, h: 35, kind: 'track', role: 'searcher', priority: 1};
    const [placement] = context.layoutMapOverlayLabels([item], [], view);
    assert(placement.visible);
    assert(item.x + placement.dx + item.w <= view.width);
    assert(item.y + placement.dy + item.h <= view.height);
});

test('The static preview wraps a long place name at word boundaries', () => {
    const words = 'Covered waiting area at the city library';
    const lines = Array.from(context.staticPlaceLabelLines(words, 144));
    assert(lines.length > 1);
    assert.equal(lines.join(' '), words);
    assert(lines.every(line => context.estimateMapOverlayLabelSize(line)[0] <= 144));
});

test('Large glyphs and long unbroken names use their measured width', () => {
    const text = 'WWWW North WéWéWé';
    const measured = value => [...value].reduce((width, ch) => width + (ch === 'W' ? 14 : 7), 14);
    const lines = Array.from(context.staticPlaceLabelLines(text, 50, measured));
    assert(lines.every(line => measured(line) <= 50));
    assert.equal(lines.join('').replaceAll(' ', ''), text.replaceAll(' ', ''));
});

test('an area caption stays readable at the right edge without moving its anchor', () => {
    const item = {x:319, y:60, w:181, h:32, kind:'area', role:'boundary', priority:1};
    const [position] = context.layoutMapOverlayLabels([item], [], view);
    assert(position.visible);
    assert(item.x + position.dx >= 0 && item.x + position.dx + item.w <= view.width);
});

test('a garden boundary caption stays clear of the floating zoom buttons', () => {
    const zoom = {x0:354, y0:203, x1:398, y1:291};
    const viewport = {width:410, height:788, controls:[zoom]};
    const garden = {x:405, y:275, w:176, h:19, kind:'area', role:'boundary', priority:1};
    const [placed] = context.layoutMapOverlayLabels([garden], [], viewport);
    assert(placed.visible);
    const x = garden.x + placed.dx, y = garden.y + placed.dy;
    assert(x >= 0 && x + garden.w <= viewport.width && y >= 0 && y + garden.h <= viewport.height);
    assert(x + garden.w <= zoom.x0 || x >= zoom.x1 || y + garden.h <= zoom.y0 || y >= zoom.y1,
        'floating map controls must leave the entire caption readable');
});

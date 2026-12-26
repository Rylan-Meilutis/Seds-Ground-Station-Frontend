// The phone apps' left-edge back swipe (assets/browser/edge_swipe.js): when a
// touch may start one, when it goes back, and that it never blocks scrolling.
const assert = require('node:assert/strict');
const test = require('node:test');
const fs = require('node:fs');
const path = require('node:path');
const file = path.join(__dirname, '../assets/browser/edge_swipe.js');
const api = require(file);
const source = fs.readFileSync(file, 'utf8');

test('only a touch in the narrow left edge zone may start a swipe', () => {
    assert.equal(api.EDGE_PX, 20);
    for (const x of [0, 1, 12, 20]) assert.equal(api.startsAtEdge(x), true, String(x));
    for (const x of [-1, 21, 40, 200, NaN, undefined]) assert.equal(api.startsAtEdge(x), false, String(x));
});

test('a quick, mostly sideways swipe to the right goes back', () => {
    assert.equal(api.decide(80, 5, 200, true), 'back');
    assert.equal(api.decide(api.MIN_DX, 0, 300, true), 'back');
    assert.equal(api.decide(120, 55, 400, true), 'back', 'sideways at least twice the vertical');
});

test('short, vertical, leftward or slow moves never go back', () => {
    assert.equal(api.decide(40, 0, 200, true), 'cancel', 'too short');
    assert.equal(api.decide(80, 50, 200, true), 'cancel', 'too steep');
    assert.equal(api.decide(5, 120, 200, false), 'cancel', 'a vertical scroll cancels at once');
    assert.equal(api.decide(-30, 0, 100, false), 'cancel', 'leftward');
    assert.equal(api.decide(80, 0, 2000, true), 'cancel', 'a slow drag');
    assert.equal(api.decide(20, 0, 2000, false), 'cancel', 'held still at the edge');
});

test('while moving, a sideways start keeps tracking', () => {
    assert.equal(api.decide(4, 4, 30, false), 'track', 'within the slop');
    assert.equal(api.decide(30, 8, 100, false), 'track');
    assert.equal(api.decide(30, 20, 100, false), 'cancel');
});

test('listeners are passive, cancel on touchcancel, and only call history.back', () => {
    assert.equal((source.match(/passive: true/g) || []).length, 4);
    assert(!source.includes('preventDefault'), 'never blocks scrolling');
    assert(source.includes("addEventListener('touchcancel', reset"));
    assert.match(source, /if \(verdict === 'back'\) win\.history\.back\(\);/);
    assert(!/dioxus\.send|fetch\(|WebSocket/.test(source), 'sends nothing');
    for (const own of ['canvas', '.maplibregl-map', 'input[type=range]']) assert(source.includes(own), own);
});

test('the install tracks one touch from the edge and goes back once', () => {
    const listeners = {};
    let backs = 0;
    const doc = {addEventListener: (type, fn) => { listeners[type] = fn; },
        createElement: () => ({style: {}, setAttribute() {}, remove() {}}), body: {appendChild() {}}};
    const win = {document: doc, history: {back: () => backs++}, getComputedStyle: () => ({overflowX: 'visible'})};
    api.install(win);
    api.install(win);
    const target = {nodeType: 1, closest: () => null, parentElement: null, scrollLeft: 0};
    const touch = (x, y) => ({clientX: x, clientY: y});
    const swipe = (x0, x1, y1, t1) => {
        listeners.touchstart({touches: [touch(x0, 300)], target, timeStamp: 0});
        listeners.touchmove({touches: [touch((x0 + x1) / 2, 300)], timeStamp: t1 / 2});
        listeners.touchend({changedTouches: [touch(x1, y1)], timeStamp: t1});
    };
    swipe(8, 120, 310, 250);
    assert.equal(backs, 1, 'edge swipe goes back');
    swipe(60, 200, 300, 250);
    assert.equal(backs, 1, 'not from the middle of the screen');
    swipe(8, 120, 420, 250);
    assert.equal(backs, 1, 'not a diagonal');
    listeners.touchstart({touches: [touch(8, 300)], target: {...target, closest: () => ({})}, timeStamp: 0});
    listeners.touchend({changedTouches: [touch(120, 300)], timeStamp: 200});
    assert.equal(backs, 1, 'not on a map, chart or slider');
    listeners.touchstart({touches: [touch(8, 300)], target, timeStamp: 0});
    listeners.touchcancel();
    listeners.touchend({changedTouches: [touch(120, 300)], timeStamp: 200});
    assert.equal(backs, 1, 'not after the system took the touch');
});

// A tiny element tree whose closest() understands the selectors edge_swipe.js uses.
function node(tag, attrs = {}, parent = null) {
    const el = {nodeType: 1, tagName: tag.toUpperCase(), attrs, parentElement: parent, scrollLeft: 0};
    el.matches = sel => sel.split(',').map(s => s.trim()).some(s => {
        const attr = s.match(/^\[([\w-]+)="([^"]*)"\]$/);
        if (attr) return el.attrs[attr[1]] === attr[2];
        const typed = s.match(/^(\w+)\[type=(\w+)\]$/);
        if (typed) return el.tagName === typed[1].toUpperCase() && el.attrs.type === typed[2];
        if (s.startsWith('.')) return (el.attrs.class || '').split(' ').includes(s.slice(1));
        return el.tagName === s.toUpperCase();
    });
    el.closest = sel => { for (let n = el; n; n = n.parentElement) if (n.matches(sel)) return n; return null; };
    return el;
}

test('drag rows of the layout editor and graph pan surfaces are left alone', () => {
    const listeners = {};
    let backs = 0;
    const doc = {addEventListener: (type, fn) => { listeners[type] = fn; },
        createElement: () => ({style: {}, setAttribute() {}, remove() {}}), body: {appendChild() {}}};
    const win = {document: doc, history: {back: () => backs++}, getComputedStyle: () => ({overflowX: 'visible'})};
    api.install(win);
    const swipeOn = target => {
        listeners.touchstart({touches: [{clientX: 6, clientY: 300}], target, timeStamp: 0});
        listeners.touchmove({touches: [{clientX: 70, clientY: 302}], timeStamp: 100});
        listeners.touchend({changedTouches: [{clientX: 140, clientY: 304}], timeStamp: 200});
    };
    const page = node('main');
    // The layout editor's list (layout_editor.rs) and a graph's host (graph_zoom.js) say "off".
    const list = node('div', {class: 'gs26-le-list', 'data-edge-swipe': 'off'}, page);
    const row = node('span', {}, node('div', {class: 'gs26-le-row'}, list));
    const host = node('div', {'data-edge-swipe': 'off'}, page);
    const line = node('path', {}, node('svg', {}, host));
    swipeOn(row);
    assert.equal(backs, 0, 'a drag row in the layout editor');
    swipeOn(line);
    assert.equal(backs, 0, 'a graph that pans');
    swipeOn(node('p', {}, page));
    assert.equal(backs, 1, 'plain page content still goes back');
    const rust = fs.readFileSync(path.join(__dirname, '../src/telemetry_dashboard/page_layout/layout_editor.rs'), 'utf8');
    assert.match(rust, /class: "gs26-le-list", "data-edge-swipe": "off"/, 'the editor list opts out');
    const zoom = fs.readFileSync(path.join(__dirname, '../assets/browser/graph_zoom.js'), 'utf8');
    assert.match(zoom, /host\.setAttribute\('data-edge-swipe', 'off'\)/, 'every zoomable graph opts out');
});

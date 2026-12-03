// The 2D map's raster fallback (no WebGL; static/ground_map/09_style_and_raster_fallback.js) moves
// as the MapLibre map does, with the real runtime against a minimal DOM:
// - one finger grabs the ground and pans (a quick release flings it on) and ends following;
// - a pinch zooms about the fingers with fractional zoom (the nearest tile level, scaled) and keeps
//   following with the viewer in the middle; a twist turns the map about the fingers and ends it;
// - double tap zooms in a level, a two-finger tap zooms out, a double tap held zooms as it drags;
// - scroll zooms at the cursor, sideways scrolling and right-drag turn; tilt is left out;
// - the locate, compass and zoom buttons are the 2D map's.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const source = (d => fs.readdirSync(d).sort().map(f => fs.readFileSync(path.join(d, f), 'utf8')).join(''))(path.join(__dirname, '../static/ground_map'));
const W = 400, H = 700;

function runtime() {
  const elements = [];
  function element(tag) {
    const node = {tagName: tag, style: {}, children: [], listeners: {}, clientWidth: W, clientHeight: H, attributes: {}, dataset: {}, parentNode: null,
      appendChild(child) {this.children.push(child);child.parentNode = this;},
      get lastChild() {return this.children.at(-1);}, get firstChild() {return this.children[0] || null;},
      remove() {if (this.parentNode) {this.parentNode.children = this.parentNode.children.filter(n => n !== this);this.parentNode = null;}},
      setAttribute(k, v) {this.attributes[k] = String(v);}, getAttribute(k) {return this.attributes[k] ?? null;},
      querySelector(sel) {const cls = sel.replace(/^\./, '');const walk = n => n.children.find(c => c.className === cls) || n.children.map(walk).find(Boolean);return walk(this) || null;},
      addEventListener(name, fn) {this.listeners[name] = fn;}, removeEventListener() {}, setPointerCapture() {}, focus() {},
      getBoundingClientRect() {return {left: 0, top: 0, width: W, height: H};},
      classList: {add() {}, remove() {}, toggle() {}},
    };
    elements.push(node);
    return node;
  }
  const container = element('div');
  const document = {getElementById: id => (id === 'ground-map' ? container : null), createElement: element, createElementNS: (ns, tag) => element(tag),
    head: element('head'), body: element('body'), documentElement: element('html'), addEventListener() {}, querySelector() {return null;}};
  const window = {__gs26_prefer_raster_map: true, __gs26_disable_compass: true, localStorage: {getItem() {return null;}, setItem() {}, removeItem() {}},
    addEventListener() {}, dispatchEvent() {}, matchMedia() {return {matches: false};}, location: {protocol: 'dioxus:'}};
  const clock = {t: 1000}, frames = [];
  const context = vm.createContext({window, document, navigator: {}, console, setTimeout() {return 1;}, clearTimeout() {}, setInterval() {return 1;}, clearInterval() {},
    requestAnimationFrame: fn => {frames.push(fn);return frames.length;}, cancelAnimationFrame: id => {frames[id - 1] = null;},
    CustomEvent: class {}, URL, performance: {now: () => clock.t}});
  vm.runInContext(source, context);
  vm.runInContext('initGroundMap("gs26://local/tiles/{z}/{x}/{y}.jpg", 43.0008, -78.789, 14, 19, "Rocket")', context);
  const run = code => vm.runInContext(code, context);
  /** Runs queued frames, 16 ms apart, until none is left. */
  const runFrames = (max = 2000) => {let n = 0;while (n < max) {const i = frames.findIndex(Boolean);if (i < 0) break;const fn = frames[i];frames[i] = null;clock.t += 16;fn(clock.t);n++;}return n;};
  const fire = (type, id, x, y, extra = {}) => {container.listeners[type]({pointerId: id, pointerType: 'touch', clientX: x, clientY: y, button: 0, timeStamp: clock.t, target: container, preventDefault() {}, stopPropagation() {}, ...extra});};
  const view = () => JSON.parse(run('JSON.stringify(rasterGestures.view(document.getElementById("ground-map")))'));
  /** Container pixels of a ground point with the current view, and the ground under pixels. */
  const project = ll => run(`rasterFallbackProject(rasterGestures.view(document.getElementById("ground-map")), ${ll[0]}, ${ll[1]})`);
  const unproject = p => run(`rasterFallbackUnproject(rasterGestures.view(document.getElementById("ground-map")), ${p[0]}, ${p[1]})`);
  const tap = (id, x, y) => {fire('pointerdown', id, x, y);clock.t += 60;fire('pointerup', id, x, y);};
  return {run, runFrames, fire, view, project, unproject, tap, clock, container, elements, window};
}
const off = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const follow = r => {
  r.run('lastUserLatLng=[42.9958,-78.789];userMarkerDisplayedLatLng=[42.9958,-78.789];setGroundMapFollowUser(true);renderRasterFallbackMap();');
  assert.ok(off(r.project([42.9958, -78.789]), [W / 2, H / 2]) < 1e-6, 'following puts the viewer in the middle');
};

test('projection: the ground under pixels round-trips at any zoom and bearing', () => {
  const r = runtime();
  for (const [zoom, bearing] of [[14, 0], [15.37, 30], [9.8, 250]]) {
    r.run(`rasterFallbackZoom=${zoom};mapBearingDeg=${bearing};`);
    for (const p of [[10, 20], [200, 350], [390, 690]]) assert.ok(off(r.project(r.unproject(p)), p) < 1e-6, `${zoom} ${bearing} ${p}`);
  }
  // Turned 90 degrees (east up): a point east of the centre is above it.
  r.run('rasterFallbackZoom=14;mapBearingDeg=90;');
  const c = r.view(), east = r.project([c.lat, c.lon + 0.01]);
  assert.ok(Math.abs(east[0] - W / 2) < 1e-6 && east[1] < H / 2 - 100, `east is up (${east})`);
});

test('fractional zoom draws the nearest tile level, scaled, turned with the map', () => {
  const r = runtime();
  r.run('rasterFallbackZoom=14.4;mapBearingDeg=20;renderRasterFallbackMap();');
  const layer = r.run('[...document.getElementById("ground-map").__gs26RasterLayers.levels.values()].map(l=>[l.z,l.el.style.transform,l.tiles.size])');
  assert.equal(layer[0][0], 14);
  assert.match(layer[0][1], /^rotate\(-20\.0000deg\) scale\(1\.3195\d+\)$/);
  assert.ok(layer[0][2] > 4, 'the turned view is covered');
  assert.ok(r.elements.filter(n => n.tagName === 'img').every(n => /^gs26:\/\/local\/tiles\/14\//.test(n.src)));
  r.run('rasterFallbackZoom=14.6;renderRasterFallbackMap();');
  const levels = r.run('[...document.getElementById("ground-map").__gs26RasterLayers.levels.keys()]');
  assert.ok(levels.includes(15), 'past half a level the next level is drawn');
  assert.ok(levels.includes(14), 'the last level stays under it until the new tiles load');
});

test('one finger grabs the ground (within 0.5 px), ends following and flings on', () => {
  const r = runtime();
  follow(r);
  const start = [190, 520], grabbed = r.unproject(start);
  r.fire('pointerdown', 1, ...start);
  let at = start;
  for (let i = 1; i <= 10; i++) {at = [190 + 7 * i, 520 - 15 * i];r.clock.t += 16;r.fire('pointermove', 1, ...at);}
  assert.ok(off(r.project(grabbed), at) < 0.5, `the ground stays under the finger (${r.project(grabbed)} vs ${at})`);
  assert.equal(r.run('followUserEnabled'), false, 'panning ends following');
  const released = r.view();
  r.fire('pointerup', 1, ...at);
  const n = r.runFrames();
  assert.ok(n > 5, `a quick release flings (${n} frames)`);
  const after = r.view();
  assert.ok(Math.abs(after.lat - released.lat) > 1e-6, 'the fling carries the map on');
});

test('a pinch zooms about the fingers (fractional), and while following keeps the viewer in the middle', () => {
  const r = runtime();
  r.run('rasterFallbackZoom=14;mapBearingDeg=0;');
  const mid = [160, 300], grabbed = r.unproject(mid), z0 = r.view().zoom;
  r.fire('pointerdown', 1, 120, 300);r.fire('pointerdown', 2, 200, 300);
  for (let i = 1; i <= 8; i++) {r.clock.t += 16;r.fire('pointermove', 1, 120 - 5 * i, 300);r.fire('pointermove', 2, 200 + 5 * i, 300);}
  const z1 = r.view().zoom;
  assert.ok(Math.abs(z1 - (z0 + Math.log2(160 / 80))) < 1e-6, `a pinch doubling the spread zooms in a level (${z0} -> ${z1})`);
  assert.ok(off(r.project(grabbed), mid) < 0.5, 'the ground under the midpoint stays under it');
  r.fire('pointerup', 1, 80, 300);r.fire('pointerup', 2, 240, 300);
  follow(r);
  const zf = r.view().zoom;
  r.fire('pointerdown', 1, 150, 420);r.fire('pointerdown', 2, 240, 420);
  for (let i = 1; i <= 8; i++) {r.clock.t += 16;r.fire('pointermove', 1, 150 - 6 * i, 420 + 2 * i);r.fire('pointermove', 2, 240 + 6 * i, 420 + 3 * i);}
  r.fire('pointerup', 1, 0, 0);r.fire('pointerup', 2, 0, 0);
  assert.ok(r.view().zoom > zf + 0.5, 'a pinch zooms in');
  assert.equal(r.run('followUserEnabled'), true, 'a pinch keeps following');
  assert.ok(off(r.project([42.9958, -78.789]), [W / 2, H / 2]) < 1e-6, 'the viewer stays in the middle');
});

test('a twist turns the map about the fingers and ends following; two fingers sliding up do nothing', () => {
  const r = runtime();
  follow(r);
  const c = [200, 350], pair = a => [[c[0] - 90 * Math.cos(a), c[1] - 90 * Math.sin(a)], [c[0] + 90 * Math.cos(a), c[1] + 90 * Math.sin(a)]];
  r.fire('pointerdown', 1, ...pair(0)[0]);r.fire('pointerdown', 2, ...pair(0)[1]);
  const grabbed = r.unproject(c);
  for (let i = 1; i <= 10; i++) {const p = pair(0.05 * i);r.clock.t += 16;r.fire('pointermove', 1, ...p[0]);r.fire('pointermove', 2, ...p[1]);}
  r.fire('pointerup', 1, 0, 0);r.fire('pointerup', 2, 0, 0);
  const v = r.view(), turned = ((v.bearing + 540) % 360) - 180;
  assert.ok(Math.abs(turned + 0.5 * 180 / Math.PI) < 1e-6, `a clockwise twist of 0.5 rad turns the map clockwise (bearing ${v.bearing})`);
  assert.ok(off(r.project(grabbed), c) < 0.5, 'about the fingers');
  assert.equal(r.run('followUserEnabled'), false, 'turning ends following');
  assert.equal(r.run('orientationMode'), 'manual');
  const before = r.view();
  r.fire('pointerdown', 1, 130, 500);r.fire('pointerdown', 2, 270, 500);
  for (let i = 1; i <= 8; i++) {r.clock.t += 16;r.fire('pointermove', 1, 130, 500 - 10 * i);r.fire('pointermove', 2, 270, 500 - 10 * i);}
  r.fire('pointerup', 1, 0, 0);r.fire('pointerup', 2, 0, 0);
  assert.deepEqual(r.view(), before, 'no tilt in the raster fallback: the slide changes nothing');
});

test('double tap zooms in a level at the finger, a two-finger tap zooms out, a double tap held zooms', () => {
  const r = runtime();
  r.run('rasterFallbackZoom=14;mapBearingDeg=0;');
  const p = [123, 202], grabbed = r.unproject(p);
  r.tap(1, 120, 200);r.clock.t += 120;r.tap(1, ...p);r.runFrames();
  assert.ok(Math.abs(r.view().zoom - 15) < 1e-6, `double tap: zoom 15 (${r.view().zoom})`);
  assert.ok(off(r.project(grabbed), p) < 0.5, 'at the finger');
  r.clock.t += 1000;
  r.fire('pointerdown', 1, 150, 300);r.fire('pointerdown', 2, 250, 300);r.clock.t += 80;r.fire('pointerup', 2, 250, 300);r.fire('pointerup', 1, 150, 300);r.runFrames();
  assert.ok(Math.abs(r.view().zoom - 14) < 1e-6, `two-finger tap: zoom 14 (${r.view().zoom})`);
  r.clock.t += 1000;
  r.tap(1, 200, 300);r.clock.t += 100;r.fire('pointerdown', 1, 200, 300);
  for (let i = 1; i <= 8; i++) {r.clock.t += 16;r.fire('pointermove', 1, 200, 300 + 16 * i);}
  r.fire('pointerup', 1, 200, 428);
  assert.ok(Math.abs(r.view().zoom - 15) < 1e-6, `a double tap held and dragged 128 px down zooms in a level (${r.view().zoom})`);
  follow(r);r.tap(1, 50, 50);
  assert.equal(r.run('followUserEnabled'), true, 'a tap alone keeps following');
});

test('scroll zooms at the cursor; sideways scroll and right-drag turn and end following', () => {
  const r = runtime();
  r.run('rasterFallbackZoom=14;mapBearingDeg=0;');
  const p = [300, 150], grabbed = r.unproject(p);
  r.container.listeners.wheel({clientX: p[0], clientY: p[1], deltaY: -225, deltaX: 0, deltaMode: 0, timeStamp: r.clock.t, preventDefault() {}});
  assert.ok(Math.abs(r.view().zoom - 14.5) < 1e-6, 'half a wheel level');
  assert.ok(off(r.project(grabbed), p) < 0.5, 'at the cursor');
  r.clock.t += 1000;
  r.container.listeners.wheel({clientX: p[0], clientY: p[1], deltaY: -50, deltaX: 0, ctrlKey: true, deltaMode: 0, timeStamp: r.clock.t, preventDefault() {}});
  assert.ok(Math.abs(r.view().zoom - 15) < 1e-6, 'a trackpad pinch: 100 px a level');
  follow(r);r.clock.t += 1000;
  r.container.listeners.wheel({clientX: p[0], clientY: p[1], deltaY: 0, deltaX: 100, deltaMode: 0, timeStamp: r.clock.t, preventDefault() {}});
  assert.ok(Math.abs(r.view().bearing - 18) < 1e-6, `sideways scroll turns 0.18 degrees a pixel (${r.view().bearing})`);
  assert.equal(r.run('followUserEnabled'), false);
  r.fire('pointerdown', 1, 100, 100, {pointerType: 'mouse', button: 2});r.clock.t += 16;r.fire('pointermove', 1, 125, 100, {pointerType: 'mouse', button: 2});r.fire('pointerup', 1, 125, 100, {pointerType: 'mouse', button: 2});
  assert.ok(Math.abs(r.view().bearing - 38) < 1e-6, `right-drag right raises the bearing 0.8 degrees a pixel (${r.view().bearing})`);
});

test('locate, compass and zoom buttons work as the 2D map\'s', () => {
  const r = runtime();
  r.run('lastUserLatLng=[42.9958,-78.789];userMarkerDisplayedLatLng=[42.9958,-78.789];rasterFallbackZoom=14;mapBearingDeg=40;orientationMode="manual";renderRasterFallbackMap();');
  const controls = r.run('document.getElementById("ground-map").__gs26RasterControls');
  const click = b => b.listeners.click({preventDefault() {}, stopPropagation() {}});
  assert.equal(controls.north.hidden, false, 'the compass shows when the map is turned');
  assert.equal(controls.locate.getAttribute('data-mode'), 'idle');
  click(controls.locate);
  assert.equal(r.run('followUserEnabled'), true);
  assert.equal(controls.locate.getAttribute('data-mode'), 'follow', 'the locate button shows following');
  assert.ok(off(r.project([42.9958, -78.789]), [W / 2, H / 2]) < 1e-6, 'the viewer is in the middle');
  click(controls.north);
  assert.equal(r.view().bearing, 0);assert.equal(controls.north.hidden, true, 'north up hides the compass');
  click(controls.zoomIn);r.runFrames();
  assert.ok(Math.abs(r.view().zoom - 15) < 1e-6 && r.run('followUserEnabled'), 'zoom in: a level, still following');
  click(controls.zoomOut);r.runFrames();
  assert.ok(Math.abs(r.view().zoom - 14) < 1e-6);
  r.run('rasterFallbackZoom=19;renderRasterFallbackMap();');
  assert.equal(controls.zoomIn.disabled, true, 'zoom in stops at the maximum');
  click(controls.locate);
  assert.equal(r.run('followUserEnabled'), false, 'without a compass, locate goes back off');
  assert.equal(controls.locate.getAttribute('data-mode'), 'idle');
});

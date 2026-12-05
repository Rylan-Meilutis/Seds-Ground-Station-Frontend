// replay-scene.js lifecycle helpers (docs/hidden-page.md, "Leaving the map"): framePacer draws on demand,
// at most one frame per minMs, none while the page is hidden (one when it shows), none after
// dispose; whenVisible waits for the page without timers. A fake clock, rAF and document.
import assert from 'node:assert/strict';

let now = 0, nextId = 1, visibility = 'visible';
const frames = new Map(), timers = new Map(), listeners = new Set();
globalThis.performance = {now: () => now};
globalThis.requestAnimationFrame = fn => {const id = nextId++;frames.set(id, fn);return id;};
globalThis.cancelAnimationFrame = id => frames.delete(id);
const realSetTimeout = setTimeout;
globalThis.setTimeout = (fn, ms) => {const id = nextId++;timers.set(id, {fn, at: now + ms});return id;};
globalThis.clearTimeout = id => timers.delete(id);
globalThis.document = {get visibilityState() {return visibility;},
  addEventListener: (type, fn) => {if (type === 'visibilitychange') listeners.add(fn);},
  removeEventListener: (type, fn) => {if (type === 'visibilitychange') listeners.delete(fn);}};
const {framePacer, whenVisible, pageHidden, PHONE_FRAME_MS} = await import('../station_ui/rendering/three/replay-scene.js');

/** Advances the clock by ms in display frames of 16 ms: due timers, then the frame callbacks. */
function advance(ms) {
  const end = now + ms;
  while (now < end) {
    now = Math.min(end, now + 16);
    for (const [id, t] of [...timers]) if (t.at <= now) {timers.delete(id);t.fn();}
    for (const [id, fn] of [...frames]) {frames.delete(id);fn(now);}
  }
}
const setVisibility = v => {visibility = v;for (const fn of [...listeners]) fn();};

// On demand: nothing is drawn until asked; many requests in a frame draw once.
let draws = 0, again = false;
const pacer = framePacer(() => {draws++;if (again) pacer.request();}, {minMs: PHONE_FRAME_MS});
advance(200);assert.equal(draws, 0, 'no request, no frame');
pacer.request();pacer.request();pacer.request();advance(16);
assert.equal(draws, 1, 'requests coalesce into one frame');
// Animating (each frame asks for the next): at most 30 a second on phones.
draws = 0;again = true;pacer.request();advance(1000);again = false;const animated = draws;advance(100);
assert(animated >= 28 && animated <= 31, `capped at 30 fps, not 20 (${animated} frames in a second at 60 Hz)`);
assert.equal(frames.size + timers.size, 0, 'idle: no frame or timer pending');

// Hidden: no frame and no timer; a request waits; showing the page draws it.
draws = 0;setVisibility('hidden');assert(pageHidden());
pacer.request();advance(500);
assert.equal(draws, 0, 'nothing is drawn while hidden');assert.equal(frames.size + timers.size, 0, 'no frame or timer while hidden');
assert.equal(pacer.pending, true, 'the request is kept');
let resumed = 0;
const p2 = framePacer(() => {}, {onVisible: () => resumed++, onHidden: () => resumed--});
setVisibility('visible');advance(16);
assert.equal(draws, 1, 'shown: the waiting frame is drawn');assert.equal(resumed, 1, 'onVisible runs');
// Shown again with nothing asked for, it still draws once (the browser may have dropped the canvas).
setVisibility('hidden');advance(100);setVisibility('visible');advance(16);
assert.equal(draws, 2, 'a frame on every show');

// Disposed: nothing more, listener removed.
pacer.dispose();p2.dispose();pacer.request();advance(200);setVisibility('hidden');setVisibility('visible');advance(50);
assert.equal(draws, 2, 'no frame after dispose');assert.equal(listeners.size, 0, 'visibility listeners removed');

// whenVisible: resolves at once when visible, on show when hidden, or on abort.
let order = [];
await whenVisible().then(() => order.push('visible'));
visibility = 'hidden';
const shown = whenVisible().then(() => order.push('shown'));
const life = new AbortController();
const aborted = whenVisible(life.signal).then(() => order.push('aborted'));
await new Promise(r => realSetTimeout(r, 5));
assert.deepEqual(order, ['visible'], 'still waiting while hidden');
life.abort();await aborted;
setVisibility('visible');await shown;
assert.deepEqual(order, ['visible', 'aborted', 'shown']);
assert.equal(listeners.size, 0, 'whenVisible leaves no listener behind');
console.log('PASS framePacer: on demand, 30 fps cap, nothing while hidden (one frame on show), nothing after dispose; whenVisible waits without timers');

// In-page counters for the performance smoke, installed before the app loads
// (Playwright addInitScript). Counts are what the app asks the browser to do,
// so they hold steady on a busy machine where wall-clock times do not:
//   raf        requestAnimationFrame callbacks run
//   timers     setTimeout/setInterval callbacks run (gloo timers included)
//   mutations  DOM mutation records (a re-render that changes nothing adds none)
//   gl         WebGL draw calls (three.js and MapLibre)
//   canvas2d   2D canvas draw calls (fill/stroke/text/image)
//   longTasks  main-thread tasks over 50 ms
// window.__perfProbe.setHidden(true) emulates a hidden page the way a
// backgrounded tab or app looks to page code: visibilityState "hidden", a
// visibilitychange event, and no animation frames until it is visible again.
// Headless Chrome keeps every page visible, so this is how hidden is tested.
export function installProbe() {
  if (window.__perfProbe) return;
  const c = {raf: 0, timers: 0, mutations: 0, gl: 0, canvas2d: 0, longTasks: 0, longTaskMs: 0};
  // Timer callbacks by kind and delay (t250 = setTimeout 250 ms), for --timers.
  const byDelay = {};
  const byTarget = {};
  const byCanvas = {};
  let hidden = false;
  const heldFrames = [];
  const nativeRaf = window.requestAnimationFrame.bind(window);
  const nativeCancel = window.cancelAnimationFrame.bind(window);
  const held = new Map();
  let heldId = -1;
  window.requestAnimationFrame = cb => {
    if (hidden) { const id = heldId--; held.set(id, cb); heldFrames.push(id); return id; }
    return nativeRaf(t => { c.raf++; cb(t); });
  };
  window.cancelAnimationFrame = id => { if (id < 0) held.delete(id); else nativeCancel(id); };
  for (const name of ['setTimeout', 'setInterval']) {
    const native = window[name].bind(window);
    const tag = name === 'setInterval' ? 'i' : 't';
    window[name] = (cb, ms, ...args) => {
      const key = tag + (Number(ms) || 0);
      return native(typeof cb === 'function' ? (...a) => { c.timers++; byDelay[key] = (byDelay[key] || 0) + 1; return cb(...a); } : cb, ms, ...args);
    };
  }
  const wrap = (proto, names, key) => {
    if (!proto) return;
    for (const name of names) {
      const fn = proto[name];
      if (typeof fn !== 'function') continue;
      proto[name] = function (...args) {
        c[key]++;
        // Which canvas drew, for --mutations: its class (or its parent's), else offscreen.
        const cv = this.canvas, el = cv && cv.nodeType === 1 ? cv : null;
        const where = el ? ((typeof el.className === 'string' && el.className.trim().split(/\s+/)[0]) || (el.parentElement && typeof el.parentElement.className === 'string' && el.parentElement.className.trim().split(/\s+/)[0]) || 'canvas') : 'offscreen';
        const k = key + ' ' + where;byCanvas[k] = (byCanvas[k] || 0) + 1;
        return fn.apply(this, args);
      };
    }
  };
  const glDraws = ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced', 'drawRangeElements', 'clear'];
  wrap(window.WebGLRenderingContext?.prototype, glDraws, 'gl');
  wrap(window.WebGL2RenderingContext?.prototype, glDraws, 'gl');
  wrap(window.CanvasRenderingContext2D?.prototype, ['fill', 'stroke', 'fillRect', 'strokeRect', 'clearRect', 'fillText', 'strokeText', 'drawImage', 'putImageData'], 'canvas2d');
  wrap(window.OffscreenCanvasRenderingContext2D?.prototype, ['fill', 'stroke', 'fillRect', 'clearRect', 'fillText', 'drawImage'], 'canvas2d');
  const observe = () => {
    new MutationObserver(records => {
      c.mutations += records.length;
      for (const r of records) {
        // Where the mutations land, for --mutations: the nearest element with an id or class.
        let el = r.target.nodeType === 1 ? r.target : r.target.parentElement;
        let key = '';
        for (let depth = 0; el && depth < 6 && !key; depth++, el = el.parentElement) {
          if (el.id) key = '#' + el.id; else if (typeof el.className === 'string' && el.className.trim()) key = el.tagName.toLowerCase() + '.' + el.className.trim().split(/\s+/)[0];
        }
        key = (key || '?') + ' ' + r.type[0] + (r.attributeName ? ':' + r.attributeName : '');
        byTarget[key] = (byTarget[key] || 0) + 1;
      }
    })
      .observe(document.documentElement, {subtree: true, childList: true, attributes: true, characterData: true});
  };
  if (document.documentElement) observe(); else document.addEventListener('DOMContentLoaded', observe, {once: true});
  try {
    new PerformanceObserver(list => { for (const e of list.getEntries()) { c.longTasks++; c.longTaskMs += e.duration; } }).observe({type: 'longtask', buffered: false});
  } catch {}
  const visibility = Object.getOwnPropertyDescriptor(Document.prototype, 'visibilityState');
  const hiddenDesc = Object.getOwnPropertyDescriptor(Document.prototype, 'hidden');
  Object.defineProperty(document, 'visibilityState', {configurable: true, get() { return hidden ? 'hidden' : visibility.get.call(this); }});
  Object.defineProperty(document, 'hidden', {configurable: true, get() { return hidden || hiddenDesc.get.call(this); }});
  window.__perfProbe = {
    counters: () => ({...c, byDelay: {...byDelay}, byTarget: {...byTarget}, byCanvas: {...byCanvas}}),
    setHidden(value) {
      if (hidden === !!value) return;
      hidden = !!value;
      document.dispatchEvent(new Event('visibilitychange'));
      if (!hidden) {
        const ids = heldFrames.splice(0);
        for (const id of ids) { const cb = held.get(id); held.delete(id); if (cb) nativeRaf(t => { c.raf++; cb(t); }); }
      }
    },
  };
}

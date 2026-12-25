// Scrolling on phones (docs/scroll-performance.md): Dioxus listens for every
// handled event type on its root element (#main) with no options. For
// touchstart, touchmove and wheel that makes the listener blocking: the
// browser holds every scroll in the app until the page's main thread has run
// it (in the iOS and Android apps a synchronous round trip to Rust). The app
// has such handlers on ABORT, Actions buttons and toasts, so every scroll
// start waited for the main thread. None of them prevents the default, so
// the root listens passively: scrolling starts at once, and the handlers
// still run exactly as before. Installed in the document head, before the
// app adds its listeners. Element listeners with their own options and
// listeners on other targets are untouched.
(() => {
  if (window.__gs26PassiveRootTouch) return;
  window.__gs26PassiveRootTouch = true;
  const original = EventTarget.prototype.addEventListener;
  const scrolling = new Set(['touchstart', 'touchmove', 'wheel', 'mousewheel']);
  EventTarget.prototype.addEventListener = function (type, listener, options) {
    if (options === undefined && scrolling.has(type) && this instanceof Element && this.id === 'main') {
      return original.call(this, type, listener, { passive: true });
    }
    return original.call(this, type, listener, options);
  };
})();

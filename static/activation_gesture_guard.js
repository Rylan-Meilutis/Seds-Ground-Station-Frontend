// Cancel a button activation when its press became a drag or scroll. Installed
// on Window in capture phase, before framework click delegation, in every shell.
// Tracking preserves scrolling and focus defaults. Only a cancelled legacy
// touchend has its activation default prevented. Keyboard/assistive clicks have
// no pointer gesture.
(() => {
  if (window.__gs26ActivationGestureGuard) return;
  window.__gs26ActivationGestureGuard = true;
  const activationSelector = 'button,[role="button"],input[type="button"],input[type="submit"],input[type="reset"],a[href],summary';
  const movementSquared = 8 * 8; // CSS pixels, independent of device scale.
  const abortSelector = '[data-abort-press]';
  let gesture = null;
  const activation = event => {
    for (const node of event.composedPath()) {
      if (node instanceof Element && node.matches(activationSelector)) return node;
    }
    return null;
  };
  const offsets = button => {
    const nodes = [];
    for (let node = button; node; node = node.parentElement) {
      nodes.push([node, node.scrollLeft, node.scrollTop]);
    }
    nodes.push([window, window.scrollX, window.scrollY]);
    return nodes;
  };
  const scrolled = current => current.offsets.some(([node, x, y]) =>
    node === window ? window.scrollX !== x || window.scrollY !== y : node.scrollLeft !== x || node.scrollTop !== y);
  const begin = (event, id, x, y) => {
    // A new physical gesture retires a cancelled one, including a browser which
    // omitted the cancelled gesture's compatibility click.
    const button = activation(event);
    if (button?.matches(abortSelector)) { gesture = null; return; } // ABORT has its own rules, below.
    gesture = button ? { button, command: button.dataset.dispatchCommand, id, x, y, cancelled: false, offsets: offsets(button) } : null;
  };
  const move = (id, x, y) => {
    if (!gesture || gesture.id !== id) return;
    if ((x - gesture.x) ** 2 + (y - gesture.y) ** 2 > movementSquared || scrolled(gesture)) gesture.cancelled = true;
  };
  const cancel = () => { if (gesture) gesture.cancelled = true; };
  const listen = (type, handler) => window.addEventListener(type, handler, { capture: true, passive: true });
  if (window.PointerEvent) {
    listen('pointerdown', event => {
      if (!event.isPrimary) { cancel(); return; }
      if (event.button === 0) begin(event, event.pointerId, event.clientX, event.clientY);
    });
    listen('pointermove', event => move(event.pointerId, event.clientX, event.clientY));
    listen('pointerup', event => move(event.pointerId, event.clientX, event.clientY));
    listen('pointercancel', event => { if (gesture?.id === event.pointerId) cancel(); });
  } else {
    // Legacy WebViews use Touch Events. Cancel activation at touchend itself
    // so compatibility mouse events cannot rearm a cancelled touch gesture.
    listen('touchstart', event => {
      if (event.touches.length !== 1) { cancel(); return; }
      const touch = event.changedTouches[0];
      if (touch) begin(event, touch.identifier, touch.clientX, touch.clientY);
    });
    const touchMove = event => {
      for (const touch of event.changedTouches) move(touch.identifier, touch.clientX, touch.clientY);
    };
    listen('touchmove', touchMove);
    // Cancel only the end's activation default, never touchmove or ongoing
    // native scrolling. Touch Events requires a cancelled touchend not to
    // generate click/compatibility mouse events. This removes the ambiguous
    // old-WebView ghost-mouse stream without withholding a fresh mouse press.
    window.addEventListener('touchend', event => {
      touchMove(event);
      if (gesture && typeof gesture.id === 'number' && gesture.cancelled) {
        if (event.cancelable) event.preventDefault();
        gesture = null;
      }
    }, { capture: true, passive: false });
    // touchcancel has no activation default; fresh physical input starts anew.
    listen('touchcancel', () => { gesture = null; });
    listen('mousedown', event => {
      if (event.button === 0 && !event.sourceCapabilities?.firesTouchEvents)
        begin(event, 'mouse', event.clientX, event.clientY);
    });
    listen('mousemove', event => move('mouse', event.clientX, event.clientY));
    listen('mouseup', event => move('mouse', event.clientX, event.clientY));
  }
  // ABORT: one press is one click, and no press is lost. It is sent on release,
  // or by itself after 0.5 s; every separate press sends again. Only a clear
  // slide or scroll in the first 0.5 s cancels it, and the button then says so.
  // It has exactly one end: sent, or reported as not sent by the app. Then it is
  // out of `presses`, and nothing that comes later can send it: its release may
  // be lost (another window), and the next click anywhere has the same pointer.
  // `held` only drops what still comes of it: key repeats and the browser's click.
  const abortHoldMs = 500, abortClickMs = 700, abortSlide = 24, abortNoteMs = 15000;
  const presses = new Map(), held = new Set();
  let abortSending = false, abortEnded = -Infinity, abortLast = false;
  let abortOther = null; // The latest press, if it began on anything but ABORT.
  const abortOf = event => event.composedPath().find(node => node instanceof Element && node.matches(abortSelector));
  // A page redrawn during the press (a reconnect, a new card in the list) has
  // another ABORT button, and the pressed element may now be another command:
  // only an element that is ABORT at this moment is ever clicked.
  const abortButton = press => {
    if (press.button.isConnected && press.button.matches(abortSelector)) return press.button;
    const all = [...document.querySelectorAll(abortSelector)];
    return all.find(node => node.getClientRects().length) || all[0];
  };
  // Only time on the screen counts: nobody read it on a hidden page.
  const abortSeen = (left, gone) => setTimeout(() => {
    if (!document.hidden) left -= 1000;
    if (left > 0) abortSeen(left, gone); else gone();
  }, 1000);
  let abortNote = 0;
  const abortNoteGone = () => {
    abortNote++;
    for (const node of document.querySelectorAll('[data-abort-note]')) delete node.dataset.abortNote;
    for (const node of document.querySelectorAll('.gs26-abort-gone')) node.remove();
  };
  window.__gs26AbortConfirmed = abortNoteGone; // The app: the station shows an Abort.
  const abortNoteLater = () => { const note = ++abortNote; abortSeen(abortNoteMs, () => { if (note === abortNote) abortNoteGone(); }); };
  const abortSend = press => {
    abortDone(press);
    const button = abortButton(press);
    if (!button) {
      const alert = document.createElement('div');
      alert.className = 'gs26-abort-gone';
      alert.setAttribute('role', 'alert');
      alert.textContent = 'ABORT not sent: this page no longer has the ABORT button';
      document.body.append(alert);
      abortNoteLater();
      return;
    }
    abortSending = true;
    try { button.click(); } finally { abortSending = false; }
  };
  const abortDone = press => { clearTimeout(press.timer); presses.delete(press.id); abortEnded = performance.now(); };
  const abortHold = press => { if (!press.taken && typeof press.id !== 'symbol') held.add(press.id); };
  const abortSlid = press => press.outside || (press.taken && (press.moved > 8 || scrolled(press))) || (press.moved > 8 && scrolled(press));
  const abortCancelled = press => {
    if (!abortSlid(press)) return false;
    abortHold(press);
    abortDone(press);
    const button = abortButton(press) || press.button;
    button.dataset.abortNote = 'ABORT not sent: slid off';
    abortNoteLater();
    return true;
  };
  const abortStart = (event, id, x = 0, y = 0) => {
    const button = abortOf(event);
    abortLast = Boolean(button);
    abortOther = button ? null : { id, ended: -Infinity };
    // The same pointer or key starts anew: its last release was lost. A press
    // whose 0.5 s are not over keeps its own end and has nothing to do with this
    // one; only another press on ABORT ends it now, to count as well.
    const lost = presses.get(id);
    if (lost && button && !abortCancelled(lost)) abortSend(lost);
    if (lost && !button) { presses.delete(id); lost.id = Symbol('lost'); presses.set(lost.id, lost); }
    held.delete(id);
    // A second finger beside one that is about to send is the same press.
    if (!button || presses.size) return null;
    abortNoteGone();
    const press = { button, id, x, y, box: button.getBoundingClientRect(), offsets: offsets(button), moved: 0, outside: false, taken: false };
    press.timer = setTimeout(() => {
      if (abortCancelled(press)) return;
      abortHold(press);
      abortSend(press);
    }, abortHoldMs);
    presses.set(id, press);
    return press;
  };
  const abortMove = (id, x, y) => {
    const press = presses.get(id);
    if (!press) return;
    press.moved = Math.max(press.moved, Math.hypot(x - press.x, y - press.y));
    const { left, right, top, bottom } = press.box;
    press.outside = press.moved > abortSlide && (x < left || x > right || y < top || y > bottom);
    abortCancelled(press);
  };
  const abortEnd = id => {
    const press = presses.get(id);
    if (press && !abortCancelled(press)) abortSend(press);
    if (held.delete(id)) abortEnded = performance.now();
    if (abortOther?.id === id) abortOther.ended = performance.now();
  };
  // The browser took the press (scroll, system gesture): without movement the
  // 0.5 s still run and send it.
  const abortTaken = id => {
    const press = presses.get(id);
    if (press) { press.taken = true; abortCancelled(press); }
    if (held.delete(id)) abortEnded = performance.now();
  };
  if (window.PointerEvent) {
    listen('pointerdown', event => { if (event.button === 0) abortStart(event, event.pointerId, event.clientX, event.clientY); });
    // A mouse or pen that moves with no button down was released where the page
    // did not see it: that is the release, not a slide off the button. A touch
    // moves only while the finger is down, whatever a WebView reports here.
    listen('pointermove', event => {
      if (event.pointerType !== 'touch' && event.buttons === 0) abortEnd(event.pointerId); else abortMove(event.pointerId, event.clientX, event.clientY);
    });
    listen('pointerup', event => { abortMove(event.pointerId, event.clientX, event.clientY); abortEnd(event.pointerId); });
    listen('pointercancel', event => abortTaken(event.pointerId));
  } else {
    const each = (type, handler) => listen(type, event => { for (const touch of event.changedTouches) handler(`touch${touch.identifier}`, touch, event); });
    const mouse = event => !event.sourceCapabilities?.firesTouchEvents && performance.now() - touched > abortClickMs;
    let touched = -Infinity;
    each('touchstart', (id, touch, event) => { touched = performance.now(); abortStart(event, id, touch.clientX, touch.clientY); });
    each('touchmove', (id, touch) => abortMove(id, touch.clientX, touch.clientY));
    each('touchend', (id, touch) => { touched = performance.now(); abortMove(id, touch.clientX, touch.clientY); abortEnd(id); });
    each('touchcancel', id => { touched = performance.now(); abortTaken(id); });
    listen('mousedown', event => { if (event.button === 0 && mouse(event)) abortStart(event, 'mouse', event.clientX, event.clientY); });
    listen('mousemove', event => { if (event.buttons === 0) abortEnd('mouse'); else abortMove('mouse', event.clientX, event.clientY); });
    listen('mouseup', event => { abortMove('mouse', event.clientX, event.clientY); abortEnd('mouse'); });
  }
  listen('scroll', () => presses.forEach(abortCancelled));
  const act = (type, handler) => window.addEventListener(type, handler, { capture: true, passive: false });
  // Enter sends on the key down, Space like a finger; a key repeat is the same press.
  act('keydown', event => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    const id = `key${event.key}`;
    if (event.repeat) {
      if (abortOf(event) || presses.has(id) || held.has(id)) event.preventDefault();
      return;
    }
    if (abortOf(event)) event.preventDefault();
    const press = abortStart(event, id);
    if (press && event.key === 'Enter') { held.add(id); abortSend(press); }
  });
  act('keyup', event => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    const id = `key${event.key}`;
    if (abortOf(event) || presses.has(id) || held.has(id)) event.preventDefault();
    abortEnd(id);
  });
  // No long-press menu and no drag may take the press.
  for (const type of ['contextmenu', 'dragstart']) act(type, event => { if (abortOf(event)) event.preventDefault(); });
  act('click', event => {
    // Whatever is under the finger by now: the click of an ABORT press goes to
    // nothing else. A fresh press elsewhere clears abortLast.
    if (abortSending || !(abortOf(event) || abortLast)) return;
    // Screen readers click without a press: that one counts.
    if (event.detail === 0 && !event.pointerType) return;
    if (presses.size || held.size || performance.now() - abortEnded < abortClickMs) {
      event.preventDefault();
      event.stopImmediatePropagation();
      return;
    }
    // A tap clicks what is under the finger on release. If the list shifted, that
    // can be ABORT although another button was pressed: never sent, and it says so.
    const abort = abortOf(event);
    if (abort && abortOther && performance.now() - abortOther.ended < abortClickMs) {
      event.preventDefault();
      event.stopImmediatePropagation();
      abort.dataset.abortNote = 'ABORT not sent: another button was pressed';
      abortNoteLater();
    }
  });
  listen('scroll', () => { if (gesture && scrolled(gesture)) cancel(); });
  // How the user last acted, for focus the app sets itself (opening and closing
  // the sidebar): a browser may outline it after a tap too. The header and the
  // sidebar show the outline only after a key (navigation_rail.css).
  const acted = kind => { if (document.documentElement.dataset.gsInput !== kind) document.documentElement.dataset.gsInput = kind; };
  for (const type of ['pointerdown', 'touchstart', 'mousedown']) listen(type, () => acted('pointer'));
  listen('keydown', event => { if (!['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) acted('keyboard'); });
  listen('blur', event => { if (event.target === window) cancel(); });
  listen('dragstart', cancel);
  // Keyboard activation has its own lifecycle, and must never inherit an old
  // drag cancellation (Space activates on keyup; Enter usually on keydown).
  listen('keydown', event => { if (event.key === 'Enter' || event.key === ' ') gesture = null; });
  window.addEventListener('click', event => {
    const current = gesture;
    // detail zero is a keyboard/assistive/programmatic click, not a pointer tap.
    if (!current || (event.detail === 0 && !event.pointerType && !event.sourceCapabilities?.firesTouchEvents)) return;
    const button = activation(event);
    if (button !== current.button) {
      // The list shifted under the finger: a tap never acts on another command's button.
      const command = button?.dataset.dispatchCommand;
      if (command && command !== current.command) {
        gesture = null;
        event.preventDefault();
        event.stopImmediatePropagation();
      }
      return;
    }
    gesture = null;
    if (current.cancelled || scrolled(current)) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }, { capture: true });
})();

// Swipe from the left edge to go back (iOS and Android apps; docs/edge-swipe-back.md).
// A swipe that starts within EDGE_PX of the left edge and moves mostly
// sideways, at least MIN_DX to the right, does what the system Back does:
// history.back(), so it closes Settings or the account page one level at a
// time and leaves a route the way the Back button does. Anything else is left
// alone: listeners are passive and never prevent scrolling, a vertical or
// leftward move cancels, and touches on maps, canvases (charts, 3D views)
// and sliders are never tracked. It never sends a command.
(function () {
    const EDGE_PX = 20;      // where the swipe must start, from the left edge
    const MIN_DX = 60;       // how far right it must travel to count
    const RATIO = 2;         // sideways at least twice the vertical travel
    const SLOP = 10;         // movement before a direction is decided
    const MAX_MS = 900;      // slower than this is a drag, not a swipe

    /** Whether a touch starting at clientX (in a viewport this wide) may start a swipe. */
    function startsAtEdge(x) {
        return Number.isFinite(x) && x >= 0 && x <= EDGE_PX;
    }

    /**
     * The state of a swipe from its start to (dx, dy) after ms:
     * 'track' (keep watching), 'cancel' (not a back swipe; stop watching)
     * or, with end = true, 'back' (go back) or 'cancel'.
     */
    function decide(dx, dy, ms, end) {
        const ady = Math.abs(dy);
        if (dx < -SLOP) return 'cancel';
        if (ady > SLOP && ady * RATIO > Math.max(dx, 0)) return 'cancel';
        if (!end) return ms > MAX_MS && dx < MIN_DX ? 'cancel' : 'track';
        return dx >= MIN_DX && dx >= ady * RATIO && ms <= MAX_MS ? 'back' : 'cancel';
    }

    // Targets that handle their own sideways gestures.
    const OWN_GESTURES = 'input[type=range],canvas,.maplibregl-map,[data-edge-swipe="off"]';

    function install(win) {
        const doc = win.document;
        if (win.__gs26EdgeSwipe) return;
        win.__gs26EdgeSwipe = true;
        let start = null, cue = null;
        const showCue = dx => {
            if (!cue) {
                cue = doc.createElement('div');
                cue.setAttribute('aria-hidden', 'true');
                cue.className = 'gs26-edge-back-cue';
                cue.style.cssText = 'position:fixed;left:0;top:50%;z-index:2147483000;width:36px;height:36px;margin:-18px 0 0 -40px;border-radius:50%;'
                    + 'display:flex;align-items:center;justify-content:center;pointer-events:none;will-change:transform,opacity;'
                    + 'background:var(--gs-surface-2,#142033);color:var(--gs-text,#edf3ff);border:1px solid var(--gs-line,#334155);font:700 20px/1 system-ui;';
                cue.textContent = '‹';
                doc.body.appendChild(cue);
            }
            const travel = Math.max(0, Math.min(dx, MIN_DX));
            cue.style.transform = 'translate3d(' + (travel * 0.9) + 'px,0,0)';
            cue.style.opacity = String(0.35 + 0.65 * travel / MIN_DX);
        };
        const reset = () => { start = null; if (cue) { cue.remove(); cue = null; } };
        doc.addEventListener('touchstart', e => {
            reset();
            if (e.touches.length !== 1) return;
            const t = e.touches[0];
            if (!startsAtEdge(t.clientX)) return;
            if (e.target && e.target.closest && e.target.closest(OWN_GESTURES)) return;
            // A sideways list scrolled away from its start scrolls back first.
            for (let n = e.target; n && n.nodeType === 1; n = n.parentElement) {
                if (n.scrollLeft > 0 && /(auto|scroll)/.test(win.getComputedStyle(n).overflowX)) return;
            }
            start = { x: t.clientX, y: t.clientY, at: e.timeStamp || Date.now() };
        }, { passive: true, capture: true });
        doc.addEventListener('touchmove', e => {
            if (!start) return;
            if (e.touches.length !== 1) { reset(); return; }
            const t = e.touches[0], dx = t.clientX - start.x, dy = t.clientY - start.y;
            if (decide(dx, dy, (e.timeStamp || Date.now()) - start.at, false) === 'cancel') { reset(); return; }
            if (dx > SLOP) showCue(dx);
        }, { passive: true, capture: true });
        doc.addEventListener('touchend', e => {
            if (!start) return;
            const t = e.changedTouches[0];
            const verdict = t ? decide(t.clientX - start.x, t.clientY - start.y, (e.timeStamp || Date.now()) - start.at, true) : 'cancel';
            reset();
            if (verdict === 'back') win.history.back();
        }, { passive: true, capture: true });
        // The system took the touch (Android's own back gesture) or it ended oddly.
        doc.addEventListener('touchcancel', reset, { passive: true, capture: true });
    }

    const api = { EDGE_PX, MIN_DX, RATIO, SLOP, MAX_MS, startsAtEdge, decide, install };
    if (typeof module === 'object' && module.exports) module.exports = api;
    if (typeof window !== 'undefined') install(window);
})();

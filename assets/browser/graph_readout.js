// The readout of one graph (src/telemetry_dashboard/graph_readout.rs). The values come from the
// graph's own samples in Rust; this script follows the pointer, asks for the sample under it and
// places the pop-up. It only listens: no default action is prevented, so the page still scrolls.
(() => {
    const clamp = (n, min, max) => Math.max(min, Math.min(n, max));
    // The pop-up beside the snapped samples (right, else left), else above or below them, inside
    // the graph box. A graph too small for any of those gets it just above the box when `above`
    // (the visible room over the box, in pixels) holds it; otherwise it stays inside at the
    // larger margin. `points` are the samples' marks in box pixels.
    function place(box, size, points, above = Infinity, gap = 12, pad = 4) {
        const marks = points.length ? points : [{x: box.w / 2, y: box.h / 2}];
        const xs = marks.map(p => p.x), ys = marks.map(p => p.y);
        const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
        const top = clamp((minY + maxY) / 2 - size.h / 2, pad, Math.max(pad, box.h - size.h - pad));
        if (maxX + gap + size.w <= box.w - pad) return {left: maxX + gap, top, side: 'right'};
        if (minX - gap - size.w >= pad) return {left: minX - gap - size.w, top, side: 'left'};
        const left = clamp((minX + maxX) / 2 - size.w / 2, pad, Math.max(pad, box.w - size.w - pad));
        if (minY - gap - size.h >= pad) return {left, top: minY - gap - size.h, side: 'above'};
        if (maxY + gap + size.h <= box.h - pad) return {left, top: maxY + gap, side: 'below'};
        // No free side inside a short, narrow graph: just above the graph, so the samples stay
        // readable, when that room is visible (not cut off by a scrolling or clipping parent).
        if (above >= gap + size.h) return {left, top: -gap - size.h, side: 'outside'};
        return minY > box.h - maxY ? {left, top: pad, side: 'over'}
            : {left, top: Math.max(pad, box.h - size.h - pad), side: 'over'};
    }
    // The zoomed part of a time plot's window ([0, 1] when not zoomed), from its time axis.
    function windowOf(ticks) {
        if (!ticks) return [0, 1];
        const low = parseFloat(ticks.style.getPropertyValue('--gs26-time-low'));
        const high = parseFloat(ticks.style.getPropertyValue('--gs26-time-high'));
        return Number.isFinite(low) && Number.isFinite(high) && high > low ? [low, high] : [0, 1];
    }
    const api = {place, windowOf, clamp};
    if (typeof module === 'object' && module.exports) module.exports = api;
    if (typeof window === 'undefined') return;
    window.gs26GraphReadout = api;
    if (window.gs26MountGraphReadout) return;
    const mounts = new Map();
    window.gs26DisposeGraphReadout = id => { mounts.get(id)?.(); mounts.delete(id); };
    window.gs26MountGraphReadout = function (id, ask) {
        const root = document.getElementById(id);
        if (!root || mounts.has(id)) return;
        const host = root.parentElement;
        const line = root.querySelector('[data-readout-line]');
        const dots = root.querySelector('[data-readout-dots]');
        const pop = root.querySelector('[data-readout-pop]');
        const timePlot = root.closest('[data-time-plot]');
        const ticks = () => timePlot?.querySelector('[data-time-ticks]');
        const live = root.dataset.readoutLive === 'true';
        const listeners = new AbortController();
        const on = (target, type, fn, opts = {}) => target.addEventListener(type, fn, {...opts, signal: listeners.signal});
        let shown = false, byTouch = false, wanted = null, busy = false, again = false, shownAt = null, tappedAt = null, down = null;
        const plot = () => host.querySelector('[data-readout-plot]');
        let refresh = 0;
        function keepFresh() {
            if (!live || refresh) return;
            refresh = setTimeout(() => {
                refresh = 0;
                if (!shown || wanted === null) return;
                want(wanted);
                keepFresh();
            }, 250);
        }
        // The window fraction under a pointer, or null outside the plot.
        function fractionAt(clientX) {
            const rect = plot()?.getBoundingClientRect();
            if (!rect || rect.width <= 0) return null;
            const f = (clientX - rect.left) / rect.width;
            if (f < -0.02 || f > 1.02) return null;
            const [low, high] = windowOf(ticks());
            return low + clamp(f, 0, 1) * (high - low);
        }
        // The visible room over the graph: up to the nearest parent that clips or scrolls, or
        // the top of the window.
        function roomAbove(box) {
            let top = 0;
            for (let el = host.parentElement; el && el !== document.body; el = el.parentElement) {
                const style = getComputedStyle(el);
                if (style.overflowY !== 'visible' || style.overflowX !== 'visible') top = Math.max(top, el.getBoundingClientRect().top);
            }
            return box.top - top;
        }
        function hide() {
            shown = false; byTouch = false; shownAt = null; tappedAt = null; wanted = null;
            line.hidden = true; pop.hidden = true; dots.replaceChildren();
            root.removeAttribute('data-readout-shown');
        }
        function render(hit) {
            if (!shown) return;
            if (!hit || !hit.rows || !hit.rows.length) { line.hidden = true; pop.hidden = true; dots.replaceChildren(); return; }
            const rect = plot()?.getBoundingClientRect(), box = host.getBoundingClientRect();
            if (!rect) return;
            const [low, high] = windowOf(ticks());
            const px = fx => rect.left - box.left + (fx - low) / (high - low) * rect.width;
            const py = fy => rect.top - box.top + fy * rect.height;
            const inside = fx => fx >= low - 1e-6 && fx <= high + 1e-6;
            const head = document.createElement('div');
            head.className = 'gs26-readout-x';
            const name = document.createElement('span'), value = document.createElement('strong');
            name.textContent = hit.x_label; value.textContent = hit.x;
            head.append(name, value);
            const rows = hit.rows.map(row => {
                const el = document.createElement('div'), swatch = document.createElement('span');
                const label = document.createElement('span'), amount = document.createElement('strong');
                el.className = 'gs26-readout-row'; swatch.className = 'gs26-readout-swatch';
                swatch.style.background = row.color;
                label.textContent = row.at ? row.label + ' (' + row.at + ')' : row.label;
                amount.textContent = row.value;
                el.append(swatch, label, amount);
                return el;
            });
            pop.replaceChildren(head, ...rows);
            const marks = hit.rows.filter(row => inside(row.fx)).map(row => ({x: px(row.fx), y: py(row.fy), color: row.color}));
            dots.replaceChildren(...marks.map(mark => {
                const dot = document.createElement('span');
                dot.className = 'gs26-readout-dot';
                dot.style.left = mark.x + 'px'; dot.style.top = mark.y + 'px'; dot.style.background = mark.color;
                return dot;
            }));
            line.hidden = !inside(hit.fx);
            if (!line.hidden) {
                line.style.left = px(hit.fx) + 'px';
                line.style.top = rect.top - box.top + 'px';
                line.style.height = rect.height + 'px';
            }
            shownAt = inside(hit.fx) ? box.left + px(hit.fx) : null;
            pop.hidden = false;
            const at = place({w: box.width, h: box.height}, {w: pop.offsetWidth, h: pop.offsetHeight}, marks, roomAbove(box));
            pop.style.left = at.left + 'px'; pop.style.top = at.top + 'px';
            pop.dataset.side = at.side;
            root.setAttribute('data-readout-shown', byTouch ? 'touch' : 'pointer');
            keepFresh();
        }
        // One question at a time; a pointer that moved meanwhile asks again with its newest place.
        function want(f) {
            wanted = f;
            if (busy) { again = true; return; }
            busy = true;
            Promise.resolve(ask(f)).then(hit => {
                busy = false;
                if (shown && wanted !== null) render(hit);
                if (again && wanted !== null) { again = false; want(wanted); }
            }, () => { busy = false; });
        }
        function show(clientX, touch) {
            const f = fractionAt(clientX);
            if (f === null) { if (!touch) hide(); return; }
            shown = true; byTouch = touch; want(f);
        }
        on(host, 'pointermove', e => {
            if (e.pointerType === 'touch' || byTouch) return;
            show(e.clientX, false);
        });
        on(host, 'pointerleave', e => { if (e.pointerType !== 'touch' && !byTouch) hide(); });
        on(host, 'pointerdown', e => {
            if (e.pointerType !== 'touch') return;
            down = {id: e.pointerId, x: e.clientX, y: e.clientY};
        });
        on(host, 'pointercancel', () => { down = null; });
        on(host, 'pointerup', e => {
            if (!down || e.pointerId !== down.id) return;
            const moved = Math.hypot(e.clientX - down.x, e.clientY - down.y) > 10;
            down = null;
            if (moved) return;
            // A second tap on the shown point, or where the last tap was (the snapped sample can be
            // away from it where samples are sparse), hides it; a tap elsewhere on the graph moves it.
            const near = x => x !== null && Math.abs(e.clientX - x) < 24;
            if (shown && byTouch && (near(shownAt) || near(tappedAt))) { hide(); return; }
            show(e.clientX, true);
            if (shown) tappedAt = e.clientX;
        });
        on(document, 'pointerdown', e => { if (shown && byTouch && !host.contains(e.target)) hide(); }, {capture: true});
        on(document, 'keydown', e => { if (e.key === 'Escape' && shown) hide(); });
        on(window, 'resize', () => { if (shown) hide(); });
        // A zoom moves the samples under a still pointer: ask again. A live chart's samples move
        // with every reading, so while its readout is shown it asks again four times a second.
        // Nothing runs while the readout is hidden.
        const zoomed = timePlot ? new MutationObserver(() => { if (shown && wanted !== null) want(wanted); }) : null;
        const t = ticks();
        if (zoomed && t) zoomed.observe(t, {attributes: true, attributeFilter: ['style']});
        mounts.set(id, () => { listeners.abort(); zoomed?.disconnect(); clearTimeout(refresh); });
    };
})();

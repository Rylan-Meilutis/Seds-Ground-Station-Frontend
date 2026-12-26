// Zoom and pan of every graph (src/telemetry_dashboard/graph_zoom.rs). One controller for all
// graphs: the gestures, the linked groups, the reset button and the keyboard live here; a graph
// only declares its x range and draws the view it is given.
//
// A view is the visible x range in the graph's own x units, or null for the graph's default
// range. Graphs with the same link share one view, so graphs on one time axis move together.
// A live time plot keeps a view in network time: while zoomed it stays on those times as samples
// arrive, and the default view (null) follows the newest samples again.
//
// Gestures, chosen so a graph never traps page scrolling:
// - ctrl or cmd + wheel zooms at the pointer (a trackpad pinch arrives as ctrl + wheel in
//   browsers; Safari's own pinch arrives as gesture events);
// - a plain vertical wheel scrolls the page, as everywhere else;
// - a horizontal wheel or shift + wheel pans a zoomed graph only;
// - dragging pans a zoomed graph; one-finger vertical drags scroll the page (touch-action:
//   pan-y), horizontal ones pan, two fingers pinch;
// - keyboard on a focused graph: + and − zoom, left and right arrows pan, 0 resets.
(() => {
    const clamp = (n, min, max) => Math.max(min, Math.min(n, max));
    // The deepest zoom: one five-hundredth of the graph's default range.
    const MIN_FRACTION = 1 / 500;
    const EPS = 1e-9;

    const valid = d => Array.isArray(d) && Number.isFinite(d[0]) && Number.isFinite(d[1]) && d[1] > d[0];

    // A view inside the domain, at least MIN_FRACTION of it wide; null when it is the whole domain.
    function normal(view, domain) {
        if (!view || !valid(domain)) return null;
        const span = domain[1] - domain[0];
        let [a, b] = view;
        if (!Number.isFinite(a) || !Number.isFinite(b)) return null;
        if (b < a) [a, b] = [b, a];
        const width = clamp(b - a, span * MIN_FRACTION, span);
        a = clamp(a, domain[0], domain[1] - width);
        b = a + width;
        if (Math.abs(a - domain[0]) <= span * EPS && Math.abs(b - domain[1]) <= span * EPS) return null;
        return [a, b];
    }

    const shown = (view, domain) => view || domain;

    // Zoom by `factor` (< 1 zooms in) around `anchor`, a fraction of the visible width.
    function zoomAt(view, domain, anchor, factor) {
        if (!valid(domain) || !(factor > 0)) return view;
        const [a, b] = shown(view, domain);
        const at = a + clamp(anchor, 0, 1) * (b - a);
        return normal([at - (at - a) * factor, at + (b - at) * factor], domain);
    }

    // Move the visible range by `delta` visible widths; a positive delta shows later x values.
    function panBy(view, domain, delta) {
        if (!view || !valid(domain) || !Number.isFinite(delta)) return view;
        const [a, b] = view;
        const width = b - a;
        const left = clamp(a + delta * width, domain[0], domain[1] - width);
        return normal([left, left + width], domain);
    }

    // Show the part between two fractions of the visible width (a range dragged on a time axis).
    function select(view, domain, from, to) {
        if (!valid(domain)) return view;
        const [a, b] = shown(view, domain);
        const [low, high] = [Math.min(from, to), Math.max(from, to)].map(f => a + clamp(f, 0, 1) * (b - a));
        return normal([low, high], domain);
    }

    // A view as fractions of a domain. A live view whose times have left the kept window stays
    // at the oldest kept part, as wide as it was.
    function fractions(view, domain) {
        if (!view || !valid(domain)) return [0, 1];
        const span = domain[1] - domain[0];
        let low = (view[0] - domain[0]) / span, high = (view[1] - domain[0]) / span;
        const width = clamp(high - low, MIN_FRACTION, 1);
        low = clamp(low, 0, 1 - width);
        return [low, low + width];
    }

    // A wheel step as a zoom factor: lines and pages count as pixels, one notch (100 px) ≈ 1.35×.
    function wheelFactor(deltaY, deltaMode, page = 800) {
        const px = deltaY * (deltaMode === 1 ? 16 : deltaMode === 2 ? page : 1);
        return Math.exp(clamp(px, -500, 500) * 0.003);
    }

    // What a wheel event over a graph does: zoom, pan, or nothing (the page scrolls).
    function wheelIntent(e, zoomed) {
        if (e.ctrlKey || e.metaKey) return e.deltaY ? 'zoom' : 'none';
        if (!zoomed) return 'none';
        if (e.shiftKey && e.deltaY) return 'pan';
        return Math.abs(e.deltaX) > Math.abs(e.deltaY) ? 'pan' : 'none';
    }

    // The linked views. Each member is told its group's view whenever it changes.
    function createGroups() {
        const groups = new Map();
        let solo = 0;
        const key = link => link || '\u0000solo' + (++solo);
        return {
            key,
            join(link, member) {
                if (!groups.has(link)) groups.set(link, {view: null, members: new Set()});
                const g = groups.get(link);
                g.members.add(member);
                member.show(g.view);
            },
            leave(link, member) {
                const g = groups.get(link);
                if (!g) return;
                g.members.delete(member);
                if (!g.members.size) groups.delete(link);
            },
            view(link) { return groups.get(link)?.view ?? null; },
            set(link, view) {
                const g = groups.get(link);
                if (!g) return;
                const same = (g.view === null && view === null) ||
                    (g.view && view && g.view[0] === view[0] && g.view[1] === view[1]);
                if (same) return;
                g.view = view;
                for (const m of g.members) m.show(view);
            },
            size(link) { return groups.get(link)?.members.size ?? 0; },
        };
    }

    const api = {normal, zoomAt, panBy, select, fractions, wheelFactor, wheelIntent, createGroups, MIN_FRACTION, clamp};
    if (typeof module === 'object' && module.exports) module.exports = api;
    if (typeof window === 'undefined') return;
    window.gs26GraphZoomMath = api;
    if (window.gs26MountGraphZoom) return;

    const groups = createGroups();
    const mounts = new Map();
    window.gs26DisposeGraphZoom = id => { mounts.get(id)?.(); mounts.delete(id); };

    // `send` gives a drawn graph its view (null: the default); a time plot gets it from its axis.
    window.gs26MountGraphZoom = function (id, send) {
        const root = document.getElementById(id);
        if (!root || mounts.has(id)) return;
        const host = root.parentElement;
        const reset = root.querySelector('[data-zoom-reset]');
        reset.remove();
        reset.hidden = false;
        const timePlot = root.dataset.zoomMode === 'time' ? root.closest('[data-time-plot]') : null;
        const axis = () => timePlot?.querySelector('.gs26-time-axis');
        const link = groups.key(root.dataset.zoomLink);
        const listeners = new AbortController();
        const on = (target, type, fn, opts = {}) => target.addEventListener(type, fn, {...opts, signal: listeners.signal});
        const plot = () => host.querySelector('[data-readout-plot]') || host;
        // A sideways drag here pans the graph: the phone apps' edge swipe leaves it alone
        // (edge_swipe.js, docs/edge-swipe-back.md).
        const edgeSwipeBefore = host.getAttribute('data-edge-swipe');
        host.setAttribute('data-edge-swipe', 'off');

        function domain() {
            if (timePlot) return axis()?.gs26TimeDomain?.() ?? null;
            const [a, b] = (root.dataset.zoomDomain || '').split(' ').map(Number);
            return valid([a, b]) ? [a, b] : null;
        }
        let sent;
        const member = {
            show(view) {
                const idle = view === null;
                // The button is in the document only while zoomed. Toggling `hidden` left Chrome
                // with a stale display:none on a graph that zoomed a second time; an inserted
                // node always gets its style.
                if (idle && reset.isConnected) reset.remove();
                else if (!idle && !reset.isConnected) root.prepend(reset);
                host.toggleAttribute('data-zoomed', !idle);
                if (timePlot) { axis()?.gs26SetZoom?.(view); return; }
                const key = view ? view[0] + ' ' + view[1] : '';
                if (key !== sent) { sent = key; send(view); }
            },
        };
        groups.join(link, member);

        const current = () => groups.view(link);
        const apply = next => groups.set(link, next);
        const fractionAt = clientX => {
            const rect = plot().getBoundingClientRect();
            return rect.width > 0 ? clamp((clientX - rect.left) / rect.width, 0, 1) : 0.5;
        };
        const plotWidth = () => Math.max(1, plot().getBoundingClientRect().width);
        // The controls the time axis (time_axis_view.js) and the keyboard use.
        const controls = {
            zoomAt: (anchor, factor) => apply(zoomAt(current(), domain(), anchor, factor)),
            panBy: delta => apply(panBy(current(), domain(), delta)),
            select: (from, to) => apply(select(current(), domain(), from, to)),
            reset: () => apply(null),
            zoomed: () => current() !== null,
            view: () => current(),
        };
        root.gs26Zoom = controls;
        if (timePlot) timePlot.gs26Zoom = controls;
        host.classList.add('gs26-zoom-host');

        on(reset, 'click', () => {
            const focused = reset === document.activeElement;
            controls.reset();
            // The button hides itself: keep the keyboard on the graph.
            if (focused) (timePlot ? axis()?.querySelector('[role=slider]') : host)?.focus({preventScroll: true});
        });

        // Wheel and trackpad. Pinch steps are combined into one view per frame.
        let pending = null, frame = 0;
        function queue(kind, anchor, amount) {
            if (!pending || pending.kind !== kind) { flush(); pending = {kind, anchor, amount: kind === 'zoom' ? 1 : 0}; }
            pending.anchor = anchor;
            pending.amount = kind === 'zoom' ? pending.amount * amount : pending.amount + amount;
            if (!frame) frame = requestAnimationFrame(flush);
        }
        function flush() {
            if (frame) { cancelAnimationFrame(frame); frame = 0; }
            const step = pending; pending = null;
            if (!step) return;
            if (step.kind === 'zoom') controls.zoomAt(step.anchor, step.amount);
            else controls.panBy(step.amount);
        }
        on(host, 'wheel', e => {
            const intent = wheelIntent(e, controls.zoomed());
            if (intent === 'none') return;
            e.preventDefault();
            if (intent === 'zoom') queue('zoom', fractionAt(e.clientX), wheelFactor(e.deltaY, e.deltaMode, plotWidth()));
            else {
                const delta = e.shiftKey && !e.deltaX ? e.deltaY : e.deltaX;
                queue('pan', 0, delta * (e.deltaMode === 1 ? 16 : 1) / plotWidth());
            }
        }, {passive: false});

        // Safari's trackpad pinch (no pointers down; a touch pinch is handled with pointers).
        let gestureScale = 1, gestureX = 0;
        on(host, 'gesturestart', e => { e.preventDefault(); gestureScale = 1; gestureX = e.clientX; });
        on(host, 'gesturechange', e => {
            e.preventDefault();
            if (touches.size >= 2 || !(e.scale > 0)) return;
            queue('zoom', fractionAt(gestureX || e.clientX), gestureScale / e.scale);
            gestureScale = e.scale;
        });
        on(host, 'gestureend', e => e.preventDefault());

        // Dragging and touch pinch.
        const touches = new Map();
        let drag = null, pinch = null, swallowClick = false;
        const inPlot = e => {
            const r = plot().getBoundingClientRect();
            return e.clientX >= r.left - 2 && e.clientX <= r.right + 2 && e.clientY >= r.top - 2 && e.clientY <= r.bottom + 2;
        };
        on(host, 'pointerdown', e => {
            if (e.target.closest('button, a, input, select, textarea, [role=slider]')) return;
            if (e.pointerType === 'mouse' && e.button !== 0) return;
            if (!inPlot(e)) return;
            if (e.pointerType === 'touch') touches.set(e.pointerId, {x: e.clientX, y: e.clientY});
            if (touches.size >= 2) {
                const [p, q] = [...touches.values()];
                drag = null;
                pinch = {distance: Math.max(1, Math.abs(p.x - q.x)), mid: (p.x + q.x) / 2};
                for (const pointer of touches.keys()) { try { host.setPointerCapture(pointer); } catch {} }
                return;
            }
            drag = {id: e.pointerId, x: e.clientX, y: e.clientY, moving: false};
        });
        on(host, 'pointermove', e => {
            if (touches.has(e.pointerId)) touches.set(e.pointerId, {x: e.clientX, y: e.clientY});
            if (pinch && touches.size >= 2) {
                const [p, q] = [...touches.values()];
                const distance = Math.max(1, Math.abs(p.x - q.x)), mid = (p.x + q.x) / 2;
                queue('zoom', fractionAt(mid), pinch.distance / distance);
                const before = pinch.mid;
                pinch = {distance, mid};
                if (mid !== before) { flush(); controls.panBy(-(mid - before) / plotWidth()); }
                return;
            }
            if (!drag || e.pointerId !== drag.id) return;
            const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
            if (!drag.moving) {
                // A drag pans only a zoomed graph, and only once it is clearly sideways.
                if (!controls.zoomed() || Math.abs(dx) < 6 || Math.abs(dx) < Math.abs(dy)) return;
                drag.moving = true;
                try { host.setPointerCapture(e.pointerId); } catch {}
                host.setAttribute('data-zoom-dragging', '');
            }
            drag.x = e.clientX; drag.y = e.clientY;
            queue('pan', 0, -dx / plotWidth());
        });
        function end(e) {
            // A pan or pinch is the graph's own gesture: a swipe handler around it (the Replay
            // panes' pager on phones) must not also act on it.
            if (pinch || (drag && e.pointerId === drag.id && drag.moving)) e.stopPropagation();
            touches.delete(e.pointerId);
            if (touches.size < 2) pinch = null;
            if (drag && e.pointerId === drag.id) {
                if (drag.moving) { swallowClick = e.type === 'pointerup'; flush(); }
                drag = null;
                host.removeAttribute('data-zoom-dragging');
            }
        }
        on(host, 'pointerup', end);
        on(host, 'pointercancel', end);
        on(host, 'lostpointercapture', end);
        // A pan does not also click what is under the pointer (a calibration point, for example).
        on(host, 'click', e => { if (swallowClick) { swallowClick = false; e.stopPropagation(); e.preventDefault(); } }, {capture: true});

        // Keyboard on a drawn graph (a time plot's axis slider forwards its own keys).
        if (!timePlot) {
            if (!host.hasAttribute('tabindex')) host.tabIndex = 0;
            host.setAttribute('role', 'group');
            host.setAttribute('aria-label', (root.dataset.zoomLabel || 'Graph') + ', zoomable');
            const help = root.querySelector('[data-zoom-help]');
            if (help?.id) host.setAttribute('aria-describedby', help.id);
            on(host, 'keydown', e => {
                if (e.target !== host || e.altKey || e.ctrlKey || e.metaKey) return;
                switch (e.key) {
                    case '+': case '=': controls.zoomAt(0.5, 0.5); break;
                    case '-': case '_': controls.zoomAt(0.5, 2); break;
                    case '0': controls.reset(); break;
                    case 'ArrowLeft': if (!controls.zoomed()) return; controls.panBy(-0.1); break;
                    case 'ArrowRight': if (!controls.zoomed()) return; controls.panBy(0.1); break;
                    default: return;
                }
                // The graph used the key: the Replay pager must not also page on an arrow.
                e.preventDefault();
                e.stopPropagation();
            });
        }

        mounts.set(id, () => {
            listeners.abort();
            if (frame) cancelAnimationFrame(frame);
            groups.leave(link, member);
            if (timePlot?.gs26Zoom === controls) delete timePlot.gs26Zoom;
            if (edgeSwipeBefore === null) host.removeAttribute('data-edge-swipe');
            else host.setAttribute('data-edge-swipe', edgeSwipeBefore);
        });
    };
})();

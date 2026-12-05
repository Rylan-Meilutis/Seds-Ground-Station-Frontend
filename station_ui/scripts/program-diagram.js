// Live diagrams for the audience programme (docs/live-diagrams.md).
// The same declarative topology and the same rules as the dashboard
// (src/telemetry_dashboard/live_diagrams/derive.rs), fed by the delayed
// programme snapshot (`telemetry.diagram`), so the diagram stays in step with
// the delayed video. Builds the SVG once per topology and then only changes
// classes and text. Read-only: nothing here sends a command. A full-screen
// button (shown only while the pointer moves, so a captured programme never
// shows it) uses the Fullscreen API, else covers the viewport; Esc leaves.
'use strict';
(function () {
  const NS = 'http://www.w3.org/2000/svg';
  const FLUIDS = ['#3987e5', '#d95926', '#199e70'];
  // Full screen's floor (render.rs FIT_MIN_SCALE): smaller, the diagram pans.
  const FIT_MIN_SCALE = 0.55;
  // Sizes, weights and stroke widths are the System overview's at broadcast
  // size (render.rs CSS): the placement (`place`) reserves room for them.
  const CSS = `
.gs-pd{width:100%;height:100%;display:grid;grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr) auto;column-gap:1.6vw;background:#0b1220;color:#e5ecf2;font-family:system-ui,sans-serif;box-sizing:border-box;padding:1.6vh 1.4vw}
.gs-pd[data-legend=side]{grid-template-columns:minmax(0,var(--pd-fit-w,1fr)) auto;grid-template-rows:auto minmax(0,1fr);justify-content:center}
.gs-pd-head{grid-column:1/-1;display:flex;gap:1.2vw;align-items:center;font-size:3.2vh;font-weight:700;white-space:nowrap;min-width:0}
.gs-pd-title{overflow:hidden;text-overflow:ellipsis;min-width:0}
.gs-pd-badge{font-size:1.7vh;letter-spacing:.06em;border:1px solid currentColor;border-radius:99px;padding:.2vh .8vw}
.gs-pd-badge[data-sim=true]{color:#ff6b6b}
.gs-pd-box{min-width:0;min-height:0;overflow:hidden}
.gs-pd-box>svg{display:block;width:100%;height:100%}
.gs-pd-full .gs-pd-box{overflow:auto;overscroll-behavior:contain}
.gs-pd-full .gs-pd-box>svg{width:max(100%,var(--pd-min-w,0px));height:max(100%,var(--pd-min-h,0px))}
.gs-pd svg text{fill:#e5ecf2}
.gs-pd .pid-frame{fill:none;stroke:#3a4a5c;stroke-dasharray:6 6}.gs-pd .pid-frame-label{font-size:13px;fill:#9fb0c0;text-transform:uppercase;letter-spacing:.04em}
.gs-pd .pid-edge{fill:none;stroke-width:6;stroke-linecap:round;stroke-linejoin:round;transition:opacity .3s}
.gs-pd .pid-edge.flow-blocked{opacity:.25}.gs-pd .pid-edge.flow-unknown{stroke:#7b8a99!important;stroke-dasharray:3 9;opacity:.7}.gs-pd .pid-edge.dashed{stroke-dasharray:12 6}
.gs-pd .pid-flow{fill:none;stroke:#0b1220;stroke-width:3;stroke-linecap:round;stroke-dasharray:4 18;opacity:0}.gs-pd .pid-flow.on{opacity:.95;animation:gspd .9s linear infinite}
.gs-pd .pid-link-flow{fill:none;stroke:#0ca30c;stroke-width:3;stroke-dasharray:3 21;opacity:0}.gs-pd .pid-link-flow.on{opacity:.9;animation:gspd 1.4s linear infinite}
@keyframes gspd{to{stroke-dashoffset:-22}}
.gs-pd .pid-vehicle-body{fill:#1c2b3d;stroke:#e5ecf2;stroke-width:1.2;stroke-linejoin:round}.gs-pd .pid-vehicle-fins{fill:#3a4a5c;stroke:#e5ecf2;stroke-width:1}.gs-pd .pid-vehicle-section{fill:#3987e5;fill-opacity:.55;stroke:#e5ecf2;stroke-width:1.2}
.gs-pd .pid-link{fill:none;stroke-width:3;stroke-linecap:round;stroke-linejoin:round}.gs-pd .pid-link.link-up{stroke:#e5ecf2}.gs-pd .pid-link.link-down{stroke:#d03b3b;stroke-dasharray:2 8}.gs-pd .pid-link.link-unknown{stroke:#7b8a99;stroke-dasharray:2 8;opacity:.6}
.gs-pd .pid-link.kind-can{stroke-width:5}.gs-pd .pid-link.kind-radio.link-up{stroke-dasharray:14 6}.gs-pd .pid-link.kind-mechanical{stroke:#7b8a99;stroke-width:8;opacity:.55;stroke-dasharray:none}
.gs-pd .pid-edge-label{font-size:11px;fill:#9fb0c0}
.gs-pd .pid-node>.pid-shape,.gs-pd .pid-node>path{fill:#152132;stroke:#8498a8;stroke-width:2}.gs-pd .pid-node.online-up>.pid-shape{stroke:#0ca30c}.gs-pd .pid-node.online-down>.pid-shape{stroke:#d03b3b;stroke-dasharray:6 4}.gs-pd .pid-node.online-unknown>.pid-shape{stroke:#7b8a99;stroke-dasharray:3 5}
.gs-pd .pid-node.kind-bus>.pid-shape,.gs-pd .pid-node.kind-junction>.pid-shape{fill:#e5ecf2;stroke:none}.gs-pd .pid-node.kind-atmosphere>.pid-shape{fill:none;stroke-dasharray:4 4}
.gs-pd .pid-node>.pid-decor{fill:none;stroke-dasharray:3 3}
.gs-pd .pid-level{fill:#3987e5;opacity:.55;transition:all .4s}
.gs-pd svg .pid-node-label{font-size:16px;font-weight:600}.gs-pd svg .pid-node-sub{font-size:11px;fill:#9fb0c0}.gs-pd svg .pid-node-age{font-size:11px;fill:#ff6b6b}
.gs-pd .pid-valve .pid-body{stroke-width:2.5;stroke:#e5ecf2;fill:#0b1220}.gs-pd .pid-valve.state-open .pid-body{fill:#0ca30c;stroke:#0ca30c}
.gs-pd .pid-valve.state-pending .pid-body{fill:none;stroke:#fab219;stroke-dasharray:4 3}.gs-pd .pid-valve.state-stale .pid-body,.gs-pd .pid-valve.state-unknown .pid-body,.gs-pd .pid-valve.state-manual .pid-body{fill:none;stroke:#7b8a99;stroke-dasharray:2 3}
.gs-pd svg .pid-valve-label{font-size:12px;font-weight:600}.gs-pd svg .pid-valve-state{font-size:11px;font-weight:700;letter-spacing:.03em}.gs-pd svg .state-open .pid-valve-state{fill:#3fd13f}.gs-pd svg .state-pending .pid-valve-state{fill:#fab219}
.gs-pd svg .state-stale .pid-valve-state,.gs-pd svg .state-unknown .pid-valve-state,.gs-pd svg .state-manual .pid-valve-state{fill:#9fb0c0;font-weight:500}
.gs-pd svg .pid-reading-label{font-size:11px;fill:#9fb0c0}.gs-pd svg .pid-reading-value{font-size:21px;font-weight:650;font-variant-numeric:tabular-nums}
.gs-pd svg .pid-reading.stale .pid-reading-value,.gs-pd svg .pid-reading.missing .pid-reading-value{fill:#7b8a99;font-weight:500}.gs-pd svg .pid-reading.warn .pid-reading-value{fill:#fab219}
.gs-pd svg .pid-reading.over-range .pid-reading-value,.gs-pd svg .pid-reading.lost .pid-reading-value{fill:#ff6b6b}
.gs-pd-fs{margin-left:auto;font:inherit;font-size:1.6vh;font-weight:600;padding:.6vh 1vw;border-radius:1vh;border:1px solid #3a4a5c;background:#152132;color:#e5ecf2;cursor:pointer;opacity:0;transition:opacity .3s}
.gs-pd.awake .gs-pd-fs,.gs-pd-fs:focus-visible{opacity:1}
.gs-pd-full{position:fixed!important;inset:0!important;z-index:2147483000;display:block!important}
.gs-pd-legend{display:flex;flex-wrap:wrap;gap:.6vh 1.6vw;font-size:1.6vh;color:#cbd5e1;padding-top:.6vh}
.gs-pd[data-legend=side] .gs-pd-legend{grid-column:2;grid-row:2;flex-direction:column;flex-wrap:nowrap;align-self:center;max-width:18vw;max-height:100%;overflow:hidden;padding-top:0}
.gs-pd-legend i{display:inline-block;width:2.4vw;height:.6vh;margin-right:.5vw;vertical-align:middle;border-radius:3px}
@media (prefers-reduced-motion: reduce){.gs-pd .pid-flow.on,.gs-pd .pid-link-flow.on{animation:none}}`;

  const el = (name, attrs, parent) => {
    const node = document.createElementNS(NS, name);
    for (const [k, v] of Object.entries(attrs || {})) node.setAttribute(k, v);
    if (parent) parent.appendChild(node);
    return node;
  };
  const visible = (when, igt) => !when || (when === 'igt' ? igt : !igt);
  const age = (ms) => { const s = Math.max(0, Math.floor(ms / 1000)); return s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min` : `${Math.floor(s / 3600)} h`; };

  // ---------------------------------------------------------------------
  // Text placement: a port of the System overview's
  // src/telemetry_dashboard/live_diagrams/place.rs and place/*.rs (docs/live-diagrams.md,
  // "Labels and layout"), with the same glyph width table and the same
  // order of decisions. Run once per topology and IGT flag (`build`), never
  // per value update. tests/station-program-diagram-place.test.mjs checks
  // that it places every bundled view exactly as the client's exported
  // model (tests/fixtures/live-diagrams/layout-model.json) says, so the two
  // renderers cannot drift: a change to place.rs fails that test until it
  // is made here too.
  const place = (() => {
    // Glyph advance widths (thousandths of an em) of Noto Sans for ASCII 32..126.
    const REGULAR = [
      260, 269, 408, 646, 572, 831, 732, 225, 300, 300, 551, 572, 268, 322, 268, 372, 572, 572, 572,
      572, 572, 572, 572, 572, 572, 572, 268, 268, 572, 572, 572, 434, 899, 639, 650, 632, 730, 556,
      519, 728, 741, 339, 273, 619, 524, 907, 760, 781, 605, 781, 622, 549, 536, 731, 600, 930, 586,
      566, 572, 329, 372, 329, 572, 444, 281, 561, 595, 460, 595, 524, 344, 615, 618, 258, 258, 534,
      258, 935, 618, 565, 595, 595, 413, 479, 361, 618, 508, 786, 529, 510, 470, 380, 551, 380, 572];
    const BOLD = [
      260, 282, 479, 646, 572, 902, 750, 266, 339, 339, 542, 572, 285, 320, 281, 415, 572, 572, 572,
      572, 572, 572, 572, 572, 572, 572, 281, 285, 572, 572, 572, 477, 898, 692, 665, 642, 732, 560,
      549, 724, 765, 389, 331, 664, 559, 943, 813, 791, 621, 791, 656, 551, 557, 756, 650, 967, 670,
      626, 579, 331, 415, 331, 572, 411, 365, 599, 612, 496, 612, 557, 387, 632, 650, 299, 298, 620,
      298, 975, 650, 585, 612, 612, 447, 502, 434, 650, 571, 856, 578, 571, 493, 394, 551, 394, 572];
    const OTHER = {'≈': 0.55, '·': 0.29, '°': 0.43, '×': 0.58, '−': 0.58, '±': 0.58, 'Δ': 0.68, '…': 0.86, 'µ': 0.66, '²': 0.4, '³': 0.4};
    const WIDTH_MARGIN = 1.09, ASCENT = 0.76, DESCENT = 0.24, GAP = 2, VALVE_HALF = 13, TEXT_VALUE_ROOM = 320;
    // The client computes in f32; where a text sits exactly on the edge of
    // its room, rounding as it does keeps the decision the same.
    const f = Math.fround, A = f(0.76), D = f(0.24);
    const glyph = (c, bold) => {
      const code = c.codePointAt(0);
      if (code >= 32 && code < 127) return f((bold ? BOLD : REGULAR)[code - 32] / 1000);
      return f(OTHER[c] ?? 1);
    };
    // The kinds of text: class, size (view-box units at broadcast or dashboard size), weight.
    const STYLE = {
      frame: {cls: 'pid-frame-label'}, node_label: {cls: 'pid-node-label', bold: true}, node_sub: {cls: 'pid-node-sub'},
      status: {cls: 'pid-node-age'}, valve_label: {cls: 'pid-valve-label', bold: true}, valve_state: {cls: 'pid-valve-state', bold: true},
      actuator: {cls: 'pid-node-sub'}, reading_label: {cls: 'pid-reading-label'}, reading_value: {cls: 'pid-reading-value', bold: true},
      edge_label: {cls: 'pid-edge-label'},
    };
    const size = (style, program) => style === 'frame' ? 13 : style === 'node_label' ? (program ? 16 : 14) : style === 'valve_label' ? 12
      : style === 'reading_value' ? (program ? 21 : 17) : 11;
    const minSize = (s) => Math.max(Math.fround(s * 0.75), 9);
    function textWidth(text, style, s) {
      const bold = !!STYLE[style].bold;
      let ems = 0;
      const spacing = f(style === 'frame' ? 0.04 : style === 'valve_state' ? 0.03 : 0);
      for (const c of [...(style === 'frame' ? text.toUpperCase() : text)]) ems = f(ems + f(glyph(c, bold) + spacing));
      return f(f(ems * s) * f(WIDTH_MARGIN));
    }
    const lineStep = (s) => Math.round(Math.fround(s * Math.fround(1.2)));
    const R = (x0, y0, x1, y1) => ({x0, y0, x1, y1});
    const grow = (r, d) => R(r.x0 - d, r.y0 - d, r.x1 + d, r.y1 + d);
    const hits = (a, b) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
    const contains = (r, p) => p[0] >= r.x0 && p[0] <= r.x1 && p[1] >= r.y0 && p[1] <= r.y1;
    const insideRect = (r, o) => r.x0 >= o.x0 && r.y0 >= o.y0 && r.x1 <= o.x1 && r.y1 <= o.y1;
    const sameRect = (a, b) => a.x0 === b.x0 && a.y0 === b.y0 && a.x1 === b.x1 && a.y1 === b.y1;
    const anchoredX0 = (x, w, anchor) => anchor === 'middle' ? f(x - f(w / 2)) : anchor === 'end' ? f(x - w) : x;
    function segHitsRect(a, b, r) {
      const dx = b[0] - a[0], dy = b[1] - a[1];
      let t0 = 0, t1 = 1;
      for (const [p, q] of [[-dx, a[0] - r.x0], [dx, r.x1 - a[0]], [-dy, a[1] - r.y0], [dy, r.y1 - a[1]]]) {
        if (p === 0) { if (q < 0) return false; continue; }
        const t = q / p;
        if (p < 0) t0 = Math.max(t0, t); else t1 = Math.min(t1, t);
        if (t0 > t1) return false;
      }
      return true;
    }
    function pointInPoly(p, poly) {
      let inside = false;
      for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
        const a = poly[i], b = poly[j];
        if ((a[1] > p[1]) !== (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]) inside = !inside;
      }
      return inside;
    }
    const polyEdges = (poly) => poly.map((p, i) => [p, poly[(i + 1) % poly.length]]);
    const polylineHits = (points, r) => { for (let i = 1; i < points.length; i++) if (segHitsRect(points[i - 1], points[i], r)) return true; return false; };
    const rectHitsPoly = (r, poly) => polyEdges(poly).some(([a, b]) => segHitsRect(a, b, r))
      || pointInPoly([(r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2], poly) || (poly.length > 0 && contains(r, poly[0]));
    function spanAt(poly, y, x) {
      const xs = polyEdges(poly).filter(([a, b]) => (a[1] > y) !== (b[1] > y)).map(([a, b]) => a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1])).sort((p, q) => p - q);
      for (let i = 0; i + 1 < xs.length; i += 2) if (xs[i] <= x && x <= xs[i + 1]) return [xs[i], xs[i + 1]];
      return null;
    }
    function halfRoom(poly, y0, y1, cx, pad) {
      let room = Infinity;
      for (let i = 0; i <= 4; i++) {
        const s = spanAt(poly, y0 + (y1 - y0) * i / 4, cx);
        if (!s) return 0;
        room = Math.min(room, cx - s[0], s[1] - cx);
      }
      return Math.max(room - pad, 0);
    }
    function roundedRect(x, y, w, h, r) {
      r = Math.max(Math.min(r, w / 2, h / 2), 0);
      if (r < 0.5) return [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
      const out = [];
      for (const [cx, cy, start] of [[x + w - r, y + r, -90], [x + w - r, y + h - r, 0], [x + r, y + h - r, 90], [x + r, y + r, 180]])
        for (let s = 0; s <= 6; s++) { const a = (start + 15 * s) * Math.PI / 180; out.push([cx + r * Math.cos(a), cy + r * Math.sin(a)]); }
      return out;
    }
    const ellipse = (cx, cy, rx, ry) => Array.from({length: 48}, (_, i) => { const a = i * 7.5 * Math.PI / 180; return [cx + rx * Math.cos(a), cy + ry * Math.sin(a)]; });
    function nodeOutline(n) {
      const {x, y, w, h} = n;
      switch (n.kind) {
        case 'bottle': return roundedRect(x, y, w, h, w / 2.6);
        case 'tank': return roundedRect(x, y, w, h, Math.min(w / 2, 40));
        case 'regulator': return ellipse(x + w / 2, y + h / 2, h / 2, h / 2);
        case 'junction': return ellipse(x + w / 2, y + h / 2, w / 2, w / 2);
        case 'atmosphere': return ellipse(x + w / 2, y + h / 2, w / 2, h / 2);
        case 'chamber': return [[x, y], [x + w * 0.62, y], [x + w * 0.74, y + h * 0.36], [x + w, y + h * 0.06], [x + w, y + h * 0.94], [x + w * 0.74, y + h * 0.64], [x + w * 0.62, y + h], [x, y + h]];
        case 'bus': return roundedRect(x, y, w, h, h / 2);
        case 'load_cell': return roundedRect(x, y, w, h, 4);
        default: return roundedRect(x, y, w, h, 8);
      }
    }
    const edgeHalfWidth = (e) => e.kind === 'pipe' ? 3 : e.kind === 'can' ? 2.5 : e.kind === 'mechanical' ? 4 : 1.5;

    const line = (text, x, y, anchor, style, s) => ({text, x, y, anchor, style, size: s, w: textWidth(text, style, s)});
    const lineRect = (l) => { const x0 = anchoredX0(l.x, l.w, l.anchor); return R(x0, f(l.y - f(A * l.size)), f(x0 + l.w), f(l.y + f(D * l.size))); };
    const slotRect = (s) => { const x0 = anchoredX0(s.x, s.w, s.anchor); return R(x0, f(s.y - f(A * s.size)), f(x0 + s.w), f(f(s.y + f(lineStep(s.size) * (Math.max(s.lines, 1) - 1))) + f(D * s.size))); };

    function wrap(text, style, s, w, maxLines) {
      const lines = [];
      for (const word of text.split(/\s+/).filter(Boolean)) {
        if (textWidth(word, style, s) > w) return null;
        const last = lines.length ? lines[lines.length - 1] : null;
        if (last != null && textWidth(`${last} ${word}`, style, s) <= w) lines[lines.length - 1] = `${last} ${word}`;
        else lines.push(word);
        if (lines.length > maxLines) return null;
      }
      return lines;
    }
    function shorten(text, style, s, w) {
      const chars = [...text];
      for (let keep = chars.length - 1; keep >= 0; keep--) {
        const candidate = chars.slice(0, keep).join('').trimEnd() + '…';
        if (textWidth(candidate, style, s) <= w) return candidate;
      }
      return '…';
    }
    // As it is, wrapped, smaller (down to three quarters), and only then shortened.
    function fitText(text, style, s0, w, maxLines) {
      maxLines = Math.max(maxLines, 1);
      if (textWidth(text, style, s0) <= w) return {lines: [text], size: s0, cut: false, changed: false};
      const min = minSize(s0);
      for (let s = s0; s >= min - 0.01; s -= 0.5) {
        if (textWidth(text, style, s) <= w) return {lines: [text], size: s, cut: false, changed: true};
        if (maxLines > 1) { const lines = wrap(text, style, s, w, maxLines); if (lines) return {lines, size: s, cut: false, changed: true}; }
      }
      return {lines: [shorten(text, style, min, w)], size: min, cut: true, changed: true};
    }
    const fit = (text, slot) => fitText(text, slot.style, slot.size, slot.w, slot.lines);

    function sweep(limit, step) {
      const out = [0];
      for (let d = step; d <= limit + 0.01; d += step) out.push(-d, d);
      return out;
    }
    const strokeHits = (s, r) => polylineHits(s.points, grow(r, s.half_width));
    class Scene {
      constructor(shapes, strokes, texts, bounds) { this.shapes = shapes; this.strokes = strokes; this.texts = texts; this.bounds = bounds; }
      clear(r, gap) {
        if (!insideRect(r, this.bounds)) return false;
        const g = grow(r, gap);
        if (this.texts.some((t) => hits(t.r, g))) return false;
        if (this.strokes.some((s) => polylineHits(s.points, grow(r, s.half_width + gap)))) return false;
        return !this.shapes.some((s) => rectHitsPoly(grow(r, s.stroke / 2 + gap), s.points));
      }
      allClear(rects, gap) { return rects.every((r, i) => this.clear(r, gap) && rects.slice(0, i).every((o) => !hits(grow(o, gap), r))); }
      add(r, owner) { this.texts.push({r, owner}); }
    }

    function nodeText(node, outline, strokes, program) {
      const {x, y, w, h} = node, cx = x + w / 2;
      const labelSize = size('node_label', program), subSize = size('node_sub', program);
      const out = {lines: [], full: null, status: null, decor: null};
      if (node.kind === 'junction') return out;
      if (node.kind === 'bus') {
        const f = fitText(node.label, 'node_sub', subSize, w, 1);
        if (f.cut) out.full = node.label;
        out.lines.push(line(f.lines[0], x, y - 6, 'start', 'node_sub', f.size));
        return out;
      }
      if (node.kind === 'regulator') {
        const room = Math.max(w * 2.4, 120);
        const label = fitText(node.label, 'node_label', labelSize, room, 1), sub = fitText(node.sublabel, 'node_sub', subSize, room, 1);
        if (label.cut || sub.cut) out.full = `${node.label} ${node.sublabel}`;
        if (node.sublabel) out.lines.push(line(sub.lines[0], cx, y - 7, 'middle', 'node_sub', sub.size));
        out.lines.push(line(label.lines[0], cx, node.sublabel ? y - 22 : y - 8, 'middle', 'node_label', label.size));
        return out;
      }
      const pad = 4, topAligned = node.kind === 'tank' || node.kind === 'bottle', loadCell = node.kind === 'load_cell';
      const attempt = (labelLines, subLines, shrink, shift) => {
        const ls = Math.max(f(labelSize * f(shrink)), size('node_label', false)), ss = Math.max(f(subSize * f(shrink)), minSize(subSize));
        const bandY = topAligned ? y + 14 : y + h / 2;
        const room = 2 * halfRoom(outline, bandY, bandY, cx, pad);
        const label = wrap(node.label, 'node_label', ls, room, labelLines);
        if (!label) return null;
        let sub = [];
        if (node.sublabel) { sub = wrap(node.sublabel, 'node_sub', ss, room, subLines); if (!sub) return null; }
        const lstep = lineStep(ls) + 1, sstep = lineStep(ss) + 1, split = loadCell && sub.length ? 7 : 0;
        const offsets = [];
        let b = 0;
        label.forEach((_, i) => { if (i > 0) b = f(b + lstep); offsets.push([b, 'node_label', ls]); });
        sub.forEach((_, i) => { b = f(b + (i === 0 ? f(f(f(f(ls * D) + f(ss * A)) + 4) + split) : sstep)); offsets.push([b, 'node_sub', ss]); });
        const top = f(-A * ls), bottom = f(b + f(D * (offsets.length ? offsets[offsets.length - 1][2] : ls)));
        const first = f(shift + (topAligned ? y + 22 : f(f(y + h / 2) - f(f(top + bottom) / 2))));
        const lines = [...label, ...sub].map((t, i) => line(t, cx, f(first + offsets[i][0]), 'middle', offsets[i][1], offsets[i][2]));
        const fits = lines.every((l) => {
          const r = lineRect(l);
          return r.y1 <= y + h - 2 && halfRoom(outline, r.y0, r.y1, cx, pad) * 2 >= l.w
            && !strokes.some((s) => polylineHits(s.points, grow(r, s.half_width + 1)));
        });
        return fits ? lines : null;
      };
      let chosen = null;
      const shifts = topAligned ? [0, 4, 8] : [0, 2, -2, 4, -4, 6, -6];
      search: for (const shrink of [1, 0.93, 0.86, 0.8])
        for (const [ll, sl] of [[1, 1], [1, 2], [2, 1], [2, 2]])
          for (const shift of shifts) { const lines = attempt(ll, sl, shrink, shift); if (lines) { chosen = lines; break search; } }
      if (!chosen) {
        // Shortened to one line each, the full text in the tooltip.
        out.full = `${node.label} ${node.sublabel}`.trim();
        const room = 2 * halfRoom(outline, y + h / 2 - 10, y + h / 2 + 16, cx, pad), ls = labelSize, ss = minSize(subSize);
        chosen = [line(shorten(node.label, 'node_label', ls, room), cx, y + h / 2 - 1, 'middle', 'node_label', ls)];
        if (node.sublabel) chosen.push(line(shorten(node.sublabel, 'node_sub', ss, room), cx, y + h / 2 + ss + 1, 'middle', 'node_sub', ss));
      }
      if (loadCell) {
        const labelBottom = chosen.filter((l) => l.style === 'node_label').reduce((m, l) => Math.max(m, lineRect(l).y1), y);
        const subTop = chosen.filter((l) => l.style === 'node_sub').reduce((m, l) => Math.min(m, lineRect(l).y0), Infinity);
        const mid = subTop < Infinity ? (labelBottom + subTop) / 2 : (labelBottom + y + h) / 2;
        out.decor = [x + 8, mid, x + w - 8, mid];
      }
      out.lines = chosen;
      return out;
    }

    function valueSamples(r) {
      const out = [r.missing_text ?? '—'];
      if (r.true_text != null) out.push(r.true_text);
      if (r.false_text != null) out.push(r.false_text);
      const unit = r.unit ? ` ${r.unit}` : '';
      if (r.format === 'number') out.push(`-8888.${'8'.repeat(r.precision)}${unit}`);
      else if (r.format === 'integer') out.push(`-8888${unit}`);
      else if (r.format === 'bool') out.push('true', 'false');
      return out;
    }
    function statusWidths(s) {
      const w = (t) => textWidth(t, 'status', s);
      return [[w('not heard for 59 min'), 1], [w('not heard for'), 2], [w('no report'), 2], [w('no report'), 1]];
    }
    const edgeStroke = (e, points) => ({id: `edge:${e.id}`, points: points.map((p) => p.slice()), half_width: edgeHalfWidth(e)});
    function arrow(e, points) {
      if (e.kind !== 'pipe' || points.length < 2) return null;
      const a = points[points.length - 2], b = points[points.length - 1], len = Math.sqrt((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2);
      if (len < 0.01) return null;
      const dx = (b[0] - a[0]) / len, dy = (b[1] - a[1]) / len, s = 4 * 2 * edgeHalfWidth(e);
      const tip = [b[0] + dx * s * 0.2, b[1] + dy * s * 0.2], base = [b[0] - dx * s * 0.8, b[1] - dy * s * 0.8], nx = -dy * s / 2, ny = dx * s / 2;
      return {id: `edge:${e.id}:arrow`, points: [tip, [base[0] + nx, base[1] + ny], [base[0] - nx, base[1] - ny]], stroke: 0};
    }
    // Moves a link's end segment along its node's side until it keeps `hw` clear of `avoid`.
    function slideEnd(points, start, node, avoid, hw) {
      const n = points.length, i0 = start ? 0 : n - 1, i1 = start ? 1 : n - 2, a = points[i0], b = points[i1];
      const vertical = Math.abs(a[0] - b[0]) < 0.01, horizontal = Math.abs(a[1] - b[1]) < 0.01;
      if (!(vertical || horizontal)) return;
      const hit = (pts) => { for (let i = 1; i < pts.length; i++) if (avoid.some((r) => segHitsRect(pts[i - 1], pts[i], grow(r, hw)))) return true; return false; };
      const local = (pts) => { const lo = start ? 0 : Math.max(n - 3, 0); return pts.slice(lo, Math.min(lo + 3, n)); };
      if (!hit(local(points))) return;
      const [lo, hi, at] = vertical ? [node.x + 8, node.x + node.w - 8, a[0]] : [node.y + 8, node.y + node.h - 8, a[1]];
      const other = n === 2;
      for (const d of sweep(Math.max(node.w, node.h), 2).slice(1)) {
        const c = at + d;
        if (c < lo || c > hi) continue;
        const trial = points.map((p) => p.slice());
        for (const i of [i0, i1]) trial[i][vertical ? 0 : 1] = c;
        // A straight link between two nodes stays where it is.
        if (other) return;
        if (!hit(local(trial))) { for (let i = 0; i < n; i++) points[i] = trial[i]; return; }
      }
    }
    function statusCandidates(n, options, s) {
      const out = [], cx = n.x + n.w / 2, step = lineStep(s);
      const slot = (x, y, anchor, [w, lines]) => ({x, y, anchor, style: 'status', size: s, w, lines});
      const clear = GAP + 1.5, below = n.y + n.h + clear + ASCENT * s;
      const above = (lines) => n.y - clear - DESCENT * s - step * (lines - 1);
      const height = (lines) => step * (lines - 1) + (ASCENT + DESCENT) * s;
      const under = (w) => Math.max(n.w / 2 - w / 2, 0), reach = (w) => n.w / 2 + w / 2;
      for (const o of options) for (const dy of [0, 3, 6]) for (const dx of sweep(under(o[0]), 3)) out.push(slot(cx + dx, below + dy, 'middle', o));
      for (const o of options) for (const dx of sweep(under(o[0]), 3)) out.push(slot(cx + dx, above(o[1]), 'middle', o));
      for (const o of options) {
        const mid = n.y + n.h / 2 - height(o[1]) / 2 + ASCENT * s;
        for (const dy of sweep(n.h / 2 + height(o[1]), 3)) { out.push(slot(n.x + n.w + clear + 1, mid + dy, 'start', o)); out.push(slot(n.x - clear - 1, mid + dy, 'end', o)); }
      }
      for (const o of options) for (const dx of sweep(reach(o[0]), 3)) { out.push(slot(cx + dx, below, 'middle', o)); out.push(slot(cx + dx, above(o[1]), 'middle', o)); }
      return out;
    }
    function overlapScore(scene, r) {
      let n = scene.texts.filter((t) => hits(t.r, r)).length;
      n += scene.strokes.filter((s) => strokeHits(s, r)).length;
      n += scene.shapes.filter((s) => rectHitsPoly(grow(r, s.stroke / 2), s.points)).length;
      return n + (insideRect(r, scene.bounds) ? 0 : 1);
    }
    const leastBad = (scene, candidates, rect) => {
      let best = null, score = Infinity;
      for (const c of candidates) { const v = overlapScore(scene, rect(c)); if (v < score) { best = c; score = v; } }
      return best;
    };
    function stateWidths(v, s) {
      const w = (t) => textWidth(t, 'valve_state', s);
      if (v.kind === 'manual') return [w('not monitored')];
      const open = v.open_text ?? 'OPEN', closed = v.closed_text ?? 'CLOSED';
      const common = Math.max(w(open), w(closed), w('unknown'));
      const pending = Math.max(common, w(`→ ${open} (pending)`), w(`→ ${closed} (pending)`));
      const stale = Math.max(pending, w(`stale 59 s (was ${closed.toLowerCase()})`));
      return [stale, pending, common];
    }
    const actuatorLetter = (v) => ({solenoid: 'S', servo: 'M', qd: 'QD', manual: 'H'})[v.kind] || 'H';
    function placeValve(v, scene, program) {
      const s = VALVE_HALF, {x, y} = v;
      const labelSize = size('valve_label', program), stateSize = size('valve_state', program), actSize = size('actuator', program), letter = actuatorLetter(v);
      const labelVariants = [[v.label]];
      const wrapped = wrap(v.label, 'valve_label', labelSize, textWidth(v.label, 'valve_label', labelSize) * 0.65, 2);
      if (wrapped && wrapped.length === 2) labelVariants.push(wrapped);
      const block = (labels, wState, bx, b, anchor) => {
        const lines = [];
        let at = b;
        labels.forEach((t, i) => { if (i > 0) at += lineStep(labelSize); lines.push(line(t, bx, at, anchor, 'valve_label', labelSize)); });
        return [lines, {x: bx, y: at + 14, anchor, style: 'valve_state', size: stateSize, w: wState, lines: 1}];
      };
      const blockHeight = (labels) => ASCENT * labelSize + lineStep(labelSize) * (labels - 1) + 14 + DESCENT * stateSize;
      const actuatorSpots = (lines) => {
        const first = lineRect(lines[0]), mk = (ax, ay, anchor) => line(letter, ax, ay, anchor, 'actuator', actSize);
        const clear = 2.5 / 2 + GAP + 0.5, above = y - s - clear - DESCENT * actSize, below = y + s + clear + ASCENT * actSize;
        const out = [0, -8, 8, -16, 16].map((dx) => mk(x + dx, above, 'middle'));
        out.push(mk(first.x0 - 4, lines[0].y, 'end'), mk(first.x1 + 4, lines[0].y, 'start'), mk(x, below, 'middle'),
          mk(x - s - clear, y + 4, 'end'), mk(x + s + clear, y + 4, 'start'), mk(x - s - clear, above + 4, 'end'), mk(x + s + clear, above + 4, 'start'),
          mk(x - s - clear, below - 4, 'end'), mk(x + s + clear, below - 4, 'start'));
        return out;
      };
      const tryBlock = (lines, state) => {
        const rects = [...lines.map(lineRect), slotRect(state)];
        if (!scene.allClear(rects, GAP)) return null;
        return actuatorSpots(lines).find((a) => { const r = lineRect(a); return scene.clear(r, GAP) && rects.every((o) => !hits(grow(o, GAP), r)); }) || null;
      };
      const positions = (labels, wState, reach) => {
        const h = blockHeight(labels.length), below = y + s + 6 + ASCENT * labelSize, above = y - s - 6 - h + ASCENT * labelSize, side = y - h / 2 + ASCENT * labelSize;
        const out = [];
        for (const dy of [0, 4, 8]) for (const dx of sweep(reach, 4)) out.push(block(labels, wState, x + dx, below + dy, 'middle'));
        for (const dx of sweep(reach, 4)) out.push(block(labels, wState, x + dx, above, 'middle'));
        for (const dy of sweep(reach / 2, 4)) { out.push(block(labels, wState, x + s + 6, side + dy, 'start')); out.push(block(labels, wState, x - s - 6, side + dy, 'end')); }
        return out;
      };
      const widths = stateWidths(v, stateSize);
      for (const reach of [16, 64]) for (const labels of labelVariants) for (const w of widths)
        for (const [lines, state] of positions(labels, w, reach)) { const actuator = tryBlock(lines, state); if (actuator) return {actuator, label: lines, state}; }
      // Nothing free: the default spot (the overlap check reports it).
      const [label, state] = block(labelVariants[0], widths.length ? widths[widths.length - 1] : 40, x, y + s + 6 + ASCENT * labelSize, 'middle');
      return {actuator: line(letter, x, y - s - 5, 'middle', 'actuator', actSize), label, state};
    }
    function edgeLabelCandidates(points, text, s, hw) {
      const segments = [];
      for (let i = 1; i < points.length; i++) segments.push([points[i - 1], points[i]]);
      const len = (g) => Math.abs(g[1][0] - g[0][0]) + Math.abs(g[1][1] - g[0][1]);
      segments.sort((p, q) => len(q) - len(p));
      const out = [], off = hw + GAP + 2;
      for (const [a, b] of segments) {
        const horizontal = Math.abs(a[1] - b[1]) <= Math.abs(a[0] - b[0]);
        for (const t of [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8, 0.1, 0.9]) {
          const px = a[0] + (b[0] - a[0]) * t, py = a[1] + (b[1] - a[1]) * t;
          if (horizontal) {
            out.push(line(text, px, py - off - DESCENT * s, 'middle', 'edge_label', s));
            out.push(line(text, px, py + off + ASCENT * s, 'middle', 'edge_label', s));
          } else {
            const by = py + (ASCENT - DESCENT) * s / 2;
            out.push(line(text, px + off, by, 'start', 'edge_label', s));
            out.push(line(text, px - off, by, 'end', 'edge_label', s));
          }
        }
      }
      return out;
    }
    const byId = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

    // The topology with the defaults the client's parser fills in.
    function normalize(t) {
      return {
        ...t, fluids: t.fluids || [], frames: t.frames || [], valves: (t.valves || []).map((v) => ({vertical: false, ...v})),
        nodes: (t.nodes || []).map((n) => ({sublabel: '', ...n, w: n.w ?? 90, h: n.h ?? 50})),
        edges: (t.edges || []).map((e) => ({...e, kind: e.kind || 'pipe', through: e.through || []})),
        readings: (t.readings || []).map((r) => ({unit: '', precision: 0, format: 'number', anchor: 'start', ...r})),
      };
    }

    // Places every text of the elements visible for `igt` (`Layout::new`).
    function layout(topology, igt, program) {
      const out = {frames: {}, nodes: {}, valves: {}, readings: {}, edges: {}, shapes: [], strokes: [], frameFull: {}};
      const [vx, vy, vw, vh] = topology.view_box;
      const shown = (list) => list.filter((x) => visible(x.when, igt));
      const frames = shown(topology.frames), nodes = shown(topology.nodes), valves = shown(topology.valves), edges = shown(topology.edges), readings = shown(topology.readings);
      const scene = new Scene([], [], [], R(vx, vy, vx + vw, vy + vh));
      for (const f of frames) {
        const x0 = f.x, y0 = f.y, x1 = f.x + f.w, y1 = f.y + f.h;
        scene.strokes.push({id: `frame:${f.id}`, points: [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]], half_width: 0.5});
        if (f.vehicle) { const v = f.vehicle; scene.shapes.push({id: `vehicle:${f.id}`, points: roundedRect(v.x, v.y, v.w, v.h, 0), stroke: 1.2}); }
      }
      const outlines = {};
      for (const n of nodes) {
        const outline = nodeOutline(n);
        scene.shapes.push({id: `node:${n.id}`, points: outline, stroke: n.kind === 'bus' || n.kind === 'junction' ? 0 : 2});
        outlines[n.id] = outline;
      }
      for (const v of valves) scene.shapes.push({id: `valve:${v.id}`, points: roundedRect(v.x - VALVE_HALF, v.y - VALVE_HALF, 2 * VALVE_HALF, 2 * VALVE_HALF, 0), stroke: 2.5});
      for (const f of frames) {
        const fitted = fitText(f.label, 'frame', size('frame', program), f.w - 28, 1);
        if (fitted.cut) out.frameFull[f.id] = f.label;
        const l = line(fitted.lines[0], f.x + 14, f.y + 20, 'start', 'frame', fitted.size);
        scene.add(lineRect(l), `frame:${f.id}`);
        out.frames[f.id] = l;
      }
      const edgeStrokes = edges.map((e) => edgeStroke(e, e.points));
      for (const n of nodes) {
        const p = nodeText(n, outlines[n.id], edgeStrokes, program);
        if (n.kind === 'regulator' || n.kind === 'bus') for (const l of p.lines) scene.add(lineRect(l), n.id);
        if (p.decor) { const [x1, y1, x2, y2] = p.decor; scene.strokes.push({id: `node:${n.id}:decor`, points: [[x1, y1], [x2, y2]], half_width: 1}); }
        out.nodes[n.id] = p;
      }
      // Readings stay where the topology puts them: the label fits the room
      // to its side, the value gets the free width.
      const valueSize = size('reading_value', program), labelSize = size('reading_label', program);
      const rows = readings.map((r) => ({r, label: line(r.label, r.x, r.y + 11, r.anchor, 'reading_label', labelSize), full: null,
        value: {x: r.x, y: r.y + 30, anchor: r.anchor, style: 'reading_value', size: valueSize, w: textWidth('—', 'reading_value', valueSize), lines: 1}}));
      const edgeArrows = edges.map((e) => arrow(e, e.points)).filter(Boolean);
      const probe = new Scene([...scene.shapes, ...edgeArrows], [...scene.strokes, ...edgeStrokes], scene.texts.slice(), scene.bounds);
      for (const row of rows) { probe.add(lineRect(row.label), ''); probe.add(slotRect(row.value), ''); }
      for (const row of rows) {
        const {r} = row, ownLabel = lineRect(row.label), ownValue = slotRect(row.value);
        probe.texts = probe.texts.filter((t) => !sameRect(t.r, ownLabel) && !sameRect(t.r, ownValue));
        const fits = (w) => probe.clear(lineRect({...row.label, w}), 0);
        if (!fits(row.label.w)) {
          let lo = 0, hi = row.label.w;
          for (let i = 0; i < 12; i++) { const mid = (lo + hi) / 2; if (fits(mid)) lo = mid; else hi = mid; }
          row.full = r.label;
          row.label = line(shorten(r.label, 'reading_label', labelSize, lo), r.x, r.y + 11, r.anchor, 'reading_label', labelSize);
        }
        const want = r.format === 'text' || r.value?.status != null ? TEXT_VALUE_ROOM
          : valueSamples(r).map((t) => textWidth(`${t} ▲ · 59 s ago`, 'reading_value', valueSize)).reduce((m, w) => Math.max(m, w), row.value.w);
        const grows = (w) => probe.clear(slotRect({...row.value, w}), GAP);
        if (grows(want)) row.value.w = want;
        else {
          let lo = row.value.w, hi = want;
          for (let i = 0; i < 12; i++) { const mid = (lo + hi) / 2; if (grows(mid)) lo = mid; else hi = mid; }
          row.value.w = lo;
        }
        probe.add(lineRect(row.label), ''); probe.add(slotRect(row.value), '');
      }
      for (const row of rows) {
        scene.add(lineRect(row.label), row.r.id); scene.add(slotRect(row.value), row.r.id);
        out.readings[row.r.id] = {label: row.label, full: row.full, value: row.value};
      }
      // Status lines where they would go by default, so links keep clear of them.
      const statusSize = size('status', program), widths = statusWidths(statusSize);
      const statusNodes = nodes.filter((n) => n.status != null);
      const defaultStatus = (n, [w, lines]) => ({x: n.x + n.w / 2, y: n.y + n.h + GAP + 1.5 + ASCENT * statusSize, anchor: 'middle', style: 'status', size: statusSize, w, lines});
      const tentative = statusNodes.map((n) => slotRect(defaultStatus(n, widths[2]))).filter((r) => scene.clear(r, GAP));
      const nodeById = Object.fromEntries(nodes.map((n) => [n.id, n]));
      for (const e of edges) {
        const points = e.points.map((p) => p.slice());
        if (e.kind !== 'pipe' && points.length >= 2) {
          const hw = edgeHalfWidth(e) + GAP, avoid = [...tentative, ...scene.texts.map((t) => t.r)];
          for (const start of [true, false]) { const node = nodeById[start ? e.from : e.to]; if (node) slideEnd(points, start, node, avoid, hw); }
        }
        out.edges[e.id] = {points, label: null};
      }
      for (const e of edges) {
        const points = out.edges[e.id].points;
        scene.strokes.push(edgeStroke(e, points));
        const a = arrow(e, points); if (a) scene.shapes.push(a);
      }
      // Status lines: nearest free spot, then as much room as it can have there.
      for (const n of statusNodes) {
        const candidates = statusCandidates(n, [widths[2], widths[3]], statusSize);
        let slot = candidates.find((c) => scene.clear(slotRect(c), GAP)) || leastBad(scene, candidates, slotRect);
        for (const [w, lines] of [widths[0], widths[1]]) {
          const bigger = {...slot, w: Math.max(slot.w, w), lines: Math.max(slot.lines, lines)};
          if (bigger.anchor !== 'middle' || bigger.y < n.y) bigger.lines = slot.lines;
          if (scene.clear(slotRect(bigger), GAP)) { slot = bigger; break; }
        }
        scene.add(slotRect(slot), n.id);
        out.nodes[n.id].status = slot;
      }
      for (const v of valves) {
        const p = placeValve(v, scene, program);
        scene.add(lineRect(p.actuator), v.id);
        for (const l of p.label) scene.add(lineRect(l), v.id);
        scene.add(slotRect(p.state), v.id);
        out.valves[v.id] = p;
      }
      for (const e of edges) {
        if (e.label == null) continue;
        const candidates = edgeLabelCandidates(out.edges[e.id].points, e.label, size('edge_label', program), edgeHalfWidth(e));
        const l = candidates.find((c) => scene.clear(lineRect(c), GAP)) || leastBad(scene, candidates, lineRect);
        scene.add(lineRect(l), e.id);
        out.edges[e.id].label = l;
      }
      out.shapes = scene.shapes; out.strokes = scene.strokes;
      return out;
    }

    // Every text box, with the shape it is drawn inside (`Layout::texts`).
    function texts(l) {
      const out = [], push = (id, text, r, inside) => out.push({id, text, ...r, ...(inside ? {inside} : {})});
      const sorted = (o) => Object.keys(o).sort(byId);
      for (const id of sorted(l.frames)) push(`frame:${id}:label`, l.frames[id].text, lineRect(l.frames[id]));
      for (const id of sorted(l.nodes)) {
        const n = l.nodes[id], shape = l.shapes.find((s) => s.id === `node:${id}`);
        const inside = !l.shapes.some((s) => s.id === `node:${id}` && s.stroke === 0);
        const top = shape ? shape.points.reduce((m, p) => Math.min(m, p[1]), Infinity) : -Infinity;
        n.lines.forEach((ln, i) => { const r = lineRect(ln); push(`node:${id}:text${i}`, ln.text, r, inside && !(r.y1 <= top) ? `node:${id}` : null); });
        if (n.status) push(`node:${id}:status`, '(status)', slotRect(n.status));
      }
      for (const id of sorted(l.valves)) {
        const v = l.valves[id];
        push(`valve:${id}:actuator`, v.actuator.text, lineRect(v.actuator));
        v.label.forEach((ln, i) => push(`valve:${id}:label${i}`, ln.text, lineRect(ln)));
        push(`valve:${id}:state`, '(state)', slotRect(v.state));
      }
      for (const id of sorted(l.readings)) {
        const r = l.readings[id];
        push(`reading:${id}:label`, r.label.text, lineRect(r.label));
        push(`reading:${id}:value`, '(value)', slotRect(r.value));
      }
      for (const id of sorted(l.edges)) { const e = l.edges[id]; if (e.label) push(`edge:${id}:label`, e.label.text, lineRect(e.label)); }
      return out;
    }

    // The part of the view box drawn (`render::content_box`, widened to every text by `Layout::content_box`).
    function contentBox(topology, igt, l) {
      const [vx, vy, vw, vh] = topology.view_box;
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
      const add = (x, y, w, h) => { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x + w); y1 = Math.max(y1, y + h); };
      const shown = (list) => list.filter((x) => visible(x.when, igt));
      for (const f of shown(topology.frames)) add(f.x, f.y, f.w, f.h);
      for (const n of shown(topology.nodes)) add(n.x, n.y - 24, n.w, n.h + 44);
      for (const v of shown(topology.valves)) add(v.x - 40, v.y - 32, 80, 78);
      for (const e of shown(topology.edges)) for (const [x, y] of e.points) add(x - 6, y - 6, 12, 12);
      for (const r of shown(topology.readings)) {
        const w = Math.max([...r.label].length * 6.5, 60);
        add(r.anchor === 'middle' ? r.x - w / 2 : r.anchor === 'end' ? r.x - w : r.x, r.y, w, 36);
      }
      let box = topology.view_box;
      if (!(x0 > x1 || y0 > y1)) {
        const PAD = 8, a = Math.max(x0 - PAD, vx), b = Math.max(y0 - PAD, vy), c = Math.min(x1 + PAD, vx + vw), d = Math.min(y1 + PAD, vy + vh);
        if (!(c - a < 1 || d - b < 1)) box = [a, b, c - a, d - b];
      }
      let [a, b, w, h] = box, c = a + w, d = b + h;
      for (const t of texts(l)) { a = Math.min(a, t.x0 - 8); b = Math.min(b, t.y0 - 8); c = Math.max(c, t.x1 + 8); d = Math.max(d, t.y1 + 8); }
      a = Math.max(a, vx); b = Math.max(b, vy); c = Math.min(c, vx + vw); d = Math.min(d, vy + vh);
      return [a, b, c - a, d - b];
    }

    // The model the overlap check reads (`Layout::model`).
    const model = (topology, igt, program, l) => ({id: topology.id, igt, program, view_box: contentBox(topology, igt, l), texts: texts(l), shapes: l.shapes, lines: l.strokes});

    return {STYLE, size, textWidth, fitText, fit, slotRect, lineRect, lineStep, normalize, layout, texts, contentBox, model, nodeOutline, VALVE_HALF};
  })();

  function resolve(b, input, staleMs) {
    let value = null, ageMs = null, ovr = null;
    staleMs = b.stale_ms || staleMs;
    if (b.telemetry) {
      const rows = (input.rows || []).filter((r) => r.t === b.telemetry && (!b.sender || r.s === b.sender));
      rows.sort((x, y) => (x.age_ms ?? 1e12) - (y.age_ms ?? 1e12));
      const row = rows[0], i = b.index || 0;
      const v = row?.v?.[i];
      // ADC over range (diagrams::program_inputs): never a number, OVR or −OVR.
      if (row && ((row.over_range || 0) >>> i) & 1) { ovr = ((row.over_range_low || 0) >>> i) & 1 ? '−OVR' : 'OVR'; ageMs = row.age_ms ?? null; }
      else if (typeof v === 'number' && Number.isFinite(v)) { value = v * (b.scale ?? 1); ageMs = row.age_ms ?? null; }
    } else if (typeof b.constant === 'number') value = b.constant;
    else if (b.board) { const s = (input.boards || []).find((x) => x.s === b.board); if (s) { value = s.seen; ageMs = s.age_ms ?? null; } }
    else if (b.control) { const c = (input.controls || []).find((x) => x.cmd === b.control); if (c && c.actuated != null) value = c.actuated; }
    else if (b.status) {
      // A link the station judged at the snapshot (diagrams::program_inputs):
      // its state is not re-judged against the binding's stale_ms.
      if (b.status.startsWith('link:')) { const l = input.status?.links?.[b.status.slice(5)]; if (l) { value = { health: l.state || 'unknown', summary: l.summary || '' }; ageMs = l.age_ms ?? null; } }
      else if (b.status.startsWith('topology:')) { const t = input.status?.topology?.[b.status.slice(9)]; if (t) { value = t.online; ageMs = t.age_ms ?? null; } }
      else { const s = input.status?.[b.status]; if (s != null && s !== '') value = s; }
    }
    const judged = value != null && typeof value === 'object';
    return { value, ageMs, ovr, stale: !judged && ageMs != null && ageMs > staleMs, assumed: !!b.assumed };
  }
  const truthy = (v) => (typeof v === 'boolean' ? v : typeof v === 'number' ? v >= 0.5
    : v && typeof v === 'object' ? (v.health === 'fresh' ? true : v.health === 'stale' || v.health === 'lost' ? false : null) : null);
  // Same text as the dashboard (derive.rs health_text).
  function healthText(state, summary) {
    const word = { fresh: 'Fresh', stale: 'Stale', lost: 'Lost' }[state] || '';
    summary = (summary || '').trim();
    return word && summary ? `${word} · ${summary}` : word || summary || 'Unknown';
  }

  function valveState(v, input, staleMs) {
    if (!v.state) return { s: 'manual' };
    const r = resolve(v.state, input, staleMs);
    let open = truthy(r.value);
    if (open != null && v.open_when === 'low') open = !open;
    const c = v.command ? (input.controls || []).find((x) => x.cmd === v.command) : null;
    let req = c?.requested ?? null;
    if (req != null && v.open_when === 'low') req = !req;
    const cur = r.stale ? null : open;
    if (req != null && cur !== req) return { s: 'pending', to: req, from: cur };
    if (c?.running && v.kind === 'qd') return { s: 'pending', to: false, from: cur };
    if (open == null) return { s: 'unknown' };
    if (r.stale) return { s: 'stale', was: open, age: r.ageMs };
    return { s: open ? 'open' : 'closed' };
  }
  const gate = (st) => st.s === 'open' || st.s === 'manual' ? 'open' : st.s === 'closed' || (st.s === 'pending' && st.from === false) ? 'closed' : 'unknown';
  const combine = (gates) => gates.includes('closed') ? 'closed' : gates.includes('unknown') ? 'unknown' : 'open';
  const rank = { flowing: 3, unknown: 2, static: 1, blocked: 0 };

  function derive(topo, input) {
    const staleMs = topo.stale_ms || 5000, igt = !!input.status?.igt;
    const valves = {}; for (const v of topo.valves || []) valves[v.id] = valveState(v, input, staleMs);
    const nodes = {};
    for (const n of topo.nodes || []) {
      let p = n.pressure ? resolve(n.pressure, input, staleMs) : { value: null };
      if ((p.value == null || p.stale) && typeof n.fallback_psi === 'number') p = { value: n.fallback_psi, assumed: true };
      const lv = n.level ? resolve(n.level, input, staleMs) : null;
      const st = n.status ? resolve(n.status, input, staleMs) : null;
      nodes[n.id] = {
        psi: p.value != null && !p.stale && typeof p.value === 'number' ? p.value : null,
        level: lv && !lv.stale && typeof lv.value === 'number' ? Math.min(100, Math.max(0, lv.value)) : null,
        online: st ? (truthy(st.value) == null ? 'unknown' : st.stale || !truthy(st.value) ? 'down' : 'up') : null,
        age: st?.ageMs ?? null,
      };
    }
    const kind = (id) => (topo.nodes || []).find((n) => n.id === id)?.kind;
    const gateOf = (through) => combine((through || []).map((id) => (valves[id] ? gate(valves[id]) : 'unknown')));
    const jout = {}; for (const e of topo.edges || []) if ((e.kind || 'pipe') === 'pipe' && kind(e.from) === 'junction') jout[e.from] = e;
    const edges = {};
    for (const e of topo.edges || []) {
      if (!visible(e.when, igt)) continue;
      const k = e.kind || 'pipe';
      if (k === 'pipe') {
        if (kind(e.from) === 'junction' || e.follows) continue;
        const out = jout[e.to];
        const g = out ? combine([gateOf(e.through), gateOf(out.through)]) : gateOf(e.through);
        const up = nodes[e.from]?.psi, down = nodes[out ? out.to : e.to]?.psi;
        const dp = up != null && down != null ? up - down : null;
        const flow = g === 'closed' ? 'blocked' : g === 'unknown' || dp == null ? 'unknown' : dp > (e.min_dp_psi ?? 5) ? 'flowing' : 'static';
        edges[e.id] = { flow, fluids: e.fluid ? [e.fluid] : [] };
      } else {
        const h = e.health ? resolve(e.health, input, staleMs) : null;
        const t = h ? truthy(h.value) : null;
        const link = t == null ? 'unknown' : h.stale || !t ? 'down' : 'up';
        edges[e.id] = { link, flow: link === 'up' ? 'flowing' : 'unknown', fluids: [] };
      }
    }
    for (const [j, out] of Object.entries(jout)) {
      const inc = (topo.edges || []).filter((e) => e.to === j).map((e) => edges[e.id]).filter(Boolean);
      const flow = inc.map((s) => s.flow).sort((a, b) => rank[b] - rank[a])[0] || 'unknown';
      const fluids = [...new Set(inc.filter((s) => s.flow === flow && flow !== 'blocked').flatMap((s) => s.fluids))].sort();
      edges[out.id] = { flow, fluids };
    }
    for (const e of topo.edges || []) {
      if (!e.follows || !visible(e.when, igt)) continue;
      const lead = edges[e.follows]?.flow || 'unknown', g = gateOf(e.through);
      edges[e.id] = { flow: g === 'closed' ? 'blocked' : lead === 'flowing' && g === 'unknown' ? 'unknown' : lead, fluids: e.fluid ? [e.fluid] : [] };
    }
    const readings = {};
    for (const r of topo.readings || []) {
      const res = resolve(r.value, input, r.stale_ms || staleMs);
      const ago = res.stale && res.ageMs != null ? ` · ${age(res.ageMs)} ago` : '';
      if (res.ovr) { readings[r.id] = { text: res.ovr + ago, stale: res.stale, ovr: true }; continue; }
      if (res.value == null) { readings[r.id] = { text: r.missing_text || '—', missing: true }; continue; }
      if (typeof res.value === 'object') {
        const h = res.value.health, late = (h === 'stale' || h === 'lost') && res.ageMs != null ? ` · ${age(res.ageMs)} ago` : '';
        readings[r.id] = { text: healthText(h, res.value.summary) + late, stale: h === 'stale', lost: h === 'lost' };
        continue;
      }
      let text;
      if (typeof res.value === 'string') text = res.value;
      else if (r.format === 'bool' || typeof res.value === 'boolean') text = truthy(res.value) ? (r.true_text || 'On') : (r.false_text || 'Off');
      else text = (r.format === 'integer' ? Math.round(res.value).toString() : res.value.toFixed(r.precision || 0)) + (r.unit ? ` ${r.unit}` : '');
      const n = typeof res.value === 'number' ? res.value : null;
      const warn = n != null && ((r.warn_above != null && n >= r.warn_above) || (r.warn_below != null && n <= r.warn_below));
      readings[r.id] = { text: (res.assumed ? '≈ ' : '') + text + (warn ? ' ▲' : '') + ago, stale: res.stale, warn };
    }
    return { igt, valves, nodes, edges, readings };
  }

  function valveText(v, st) {
    const word = (on) => (on ? v.open_text || 'OPEN' : v.closed_text || 'CLOSED');
    switch (st.s) {
      case 'open': return word(true);
      case 'closed': return word(false);
      case 'pending': return v.kind === 'qd' && !st.to ? 'RETRACTING / pending' : `→ ${word(st.to)} (pending)`;
      case 'stale': return `stale ${age(st.age)} (was ${word(st.was).toLowerCase()})`;
      case 'manual': return 'not monitored';
      default: return 'unknown';
    }
  }

  // Changing text in its reserved slot (`render::slot_text`): always
  // `slot.lines` text elements, fitted when the text changes (wrapped,
  // smaller, then shortened), so an update stays a text edit.
  function slotText(parent, slot, cls) {
    const base = place.size(slot.style, true), x = slot.x, nodes = [];
    for (let i = 0; i < Math.max(slot.lines, 1); i++) nodes.push(el('text', {class: cls, x, y: slot.y + place.lineStep(slot.size) * i, 'text-anchor': slot.anchor, 'data-slot': slot.w.toFixed(1)}, parent));
    let last = null;
    return (text) => {
      if (text === last) return;
      last = text;
      const fitted = place.fit(text, slot), step = place.lineStep(slot.size) * fitted.size / slot.size;
      const font = Math.abs(fitted.size - base) > 0.01 ? `font-size:${fitted.size.toFixed(1)}px` : '';
      nodes.forEach((n, i) => {
        n.textContent = fitted.lines[i] || '';
        n.setAttribute('y', slot.y + step * i);
        if (font) n.setAttribute('style', font); else n.removeAttribute('style');
      });
    };
  }
  // One placed line of fixed text (`render::line_text`).
  function lineText(parent, l, inside) {
    const attrs = {class: place.STYLE[l.style].cls, x: l.x, y: l.y, 'text-anchor': l.anchor};
    if (Math.abs(l.size - place.size(l.style, true)) > 0.01) attrs.style = `font-size:${l.size.toFixed(1)}px`;
    if (inside) attrs['data-inside'] = inside;
    el('text', attrs, parent).textContent = l.text;
  }
  const setClass = (node, value) => { if (node.__c !== value) { node.setAttribute('class', value); node.__c = value; } };

  // The diagram of the elements visible for `igt`, with every text where
  // `place` puts it (at the System overview's broadcast size). Built once per
  // topology and IGT flag; `update` then changes only classes and text.
  function build(holder, topology, igt) {
    holder.textContent = '';
    if (!document.getElementById('gs-pd-style')) { const s = document.createElement('style'); s.id = 'gs-pd-style'; s.textContent = CSS; document.head.appendChild(s); }
    const topo = place.normalize(topology), L = place.layout(topo, igt, true), shown = (list) => list.filter((x) => visible(x.when, igt));
    holder.dataset.diagram = topo.id + (igt ? ':igt' : '');
    const root = document.createElement('div'); root.className = 'gs-pd'; holder.appendChild(root);
    // Title and provenance (Live / SIMULATED…) only: the view's explanation
    // is the System overview's (i) text, not broadcast.
    const head = document.createElement('div'); head.className = 'gs-pd-head'; root.appendChild(head);
    const title = document.createElement('span'); title.className = 'gs-pd-title'; title.textContent = topo.title; head.appendChild(title);
    const badge = document.createElement('span'); badge.className = 'gs-pd-badge'; head.appendChild(badge);
    const fs = document.createElement('button'); fs.type = 'button'; fs.className = 'gs-pd-fs'; head.appendChild(fs);
    fs.addEventListener('click', () => (holder.classList.contains('gs-pd-full') ? leaveFull() : enterFull(holder)));
    full.label(holder, fs);
    let sleepTimer = 0;
    const wake = () => { root.classList.add('awake'); clearTimeout(sleepTimer); sleepTimer = setTimeout(() => root.classList.remove('awake'), 2500); };
    root.addEventListener('pointermove', wake); root.addEventListener('pointerdown', wake); fs.addEventListener('focus', wake);
    const [x, y, w, h] = place.contentBox(topo, igt, L);
    // The SVG fills its box at its aspect ratio; in full screen never below
    // FIT_MIN_SCALE (it pans instead), as the System overview's full screen.
    const box = document.createElement('div'); box.className = 'gs-pd-box'; root.appendChild(box);
    const svg = el('svg', {class: 'gs-pd-svg', viewBox: `${x} ${y} ${w} ${h}`, preserveAspectRatio: 'xMidYMid meet', role: 'img', 'aria-label': topo.title,
      style: `--pd-min-w:${Math.round(w * FIT_MIN_SCALE)}px;--pd-min-h:${Math.round(h * FIT_MIN_SCALE)}px`}, box);
    const marker = el('marker', {id: 'gs-pd-arrow', viewBox: '0 0 10 10', refX: 8, refY: 5, markerWidth: 4, markerHeight: 4, orient: 'auto-start-reverse'}, el('defs', {}, svg));
    el('path', {d: 'M0 0 L10 5 L0 10 z', style: 'fill:#7b8a99'}, marker);
    const refs = {topo, igt, root, badge, svg, edges: {}, nodes: {}, valves: {}, readings: {}};
    const pts = (points) => points.map((p) => p.join(',')).join(' ');
    for (const f of shown(topo.frames)) {
      const g = el('g', {}, svg);
      el('rect', {class: 'pid-frame', x: f.x, y: f.y, width: f.w, height: f.h, rx: 14}, g);
      lineText(g, L.frames[f.id]);
      if (f.vehicle) {
        const v = f.vehicle, sil = vehicleSilhouette(window.gsProgramVehicle, v.x, v.y, v.w, v.h, v.highlight), vg = el('g', {class: 'pid-vehicle', 'data-vehicle': f.id}, g);
        el('path', {class: 'pid-vehicle-fins', d: sil.fins}, vg); el('path', {class: 'pid-vehicle-body', d: sil.body}, vg);
        for (const s of sil.sections) el('path', {class: 'pid-vehicle-section', d: s.d, 'data-role': s.role}, vg);
      }
    }
    for (const e of shown(topo.edges)) {
      const p = L.edges[e.id], g = el('g', {'data-edge': e.id}, svg), line = pts(p.points);
      let base, second = null;
      if (e.kind === 'pipe') {
        base = el('polyline', {class: 'pid-edge', points: line, 'marker-end': 'url(#gs-pd-arrow)'}, g);
        second = el('polyline', {class: 'pid-edge dashed', points: line, style: 'display:none;stroke-width:3'}, g);
      } else base = el('polyline', {class: `pid-link kind-${e.kind}`, points: line}, g);
      const anim = el('polyline', {class: e.kind === 'pipe' ? 'pid-flow' : 'pid-link-flow', points: line}, g);
      if (p.label) lineText(g, p.label);
      refs.edges[e.id] = {g, base, second, anim};
    }
    for (const n of shown(topo.nodes)) {
      const p = L.nodes[n.id], g = el('g', {class: `pid-node kind-${n.kind}`, 'data-node': n.id}, svg);
      const cx = n.x + n.w / 2, cy = n.y + n.h / 2;
      let s;
      if (n.kind === 'junction') s = el('circle', {cx, cy, r: n.w / 2}, g);
      else if (n.kind === 'regulator') { s = el('circle', {cx, cy, r: n.h / 2}, g); el('path', {d: `M${cx - n.h / 3} ${n.y + n.h - 6} L${cx + n.h / 3} ${n.y + 6}`, style: 'fill:none'}, g); }
      else if (n.kind === 'atmosphere') s = el('ellipse', {cx, cy, rx: n.w / 2, ry: n.h / 2}, g);
      else if (n.kind === 'chamber') s = el('path', {d: 'M' + place.nodeOutline(n).map((q) => q.join(' ')).join(' L') + ' Z'}, g);
      else s = el('rect', {x: n.x, y: n.y, width: n.w, height: n.h, rx: n.kind === 'tank' ? Math.min(40, n.w / 2) : n.kind === 'bottle' ? n.w / 2.6 : n.kind === 'bus' ? n.h / 2 : n.kind === 'load_cell' ? 4 : 8}, g);
      s.setAttribute('class', 'pid-shape');
      const lv = n.level ? el('rect', {class: 'pid-level', x: n.x + 4, width: n.w - 8, rx: 6}, g) : null;
      if (p.decor) el('path', {class: 'pid-decor', d: `M${p.decor[0]} ${p.decor[1]} L${p.decor[2]} ${p.decor[3]}`}, g);
      // Text inside the outline is marked for the overlap check.
      const own = n.kind === 'regulator' || n.kind === 'bus' ? null : n.id;
      for (const l of p.lines) lineText(g, l, own);
      refs.nodes[n.id] = {g, lv, status: p.status ? slotText(g, p.status, 'pid-node-age') : null};
    }
    for (const v of shown(topo.valves)) {
      const p = L.valves[v.id], g = el('g', {class: 'pid-valve', 'data-valve': v.id}, svg), s = place.VALVE_HALF, {x: vx, y: vy} = v;
      const d = v.vertical
        ? `M${vx - s} ${vy - s}L${vx + s} ${vy - s}L${vx} ${vy}ZM${vx - s} ${vy + s}L${vx + s} ${vy + s}L${vx} ${vy}Z`
        : `M${vx - s} ${vy - s}L${vx - s} ${vy + s}L${vx} ${vy}ZM${vx + s} ${vy - s}L${vx + s} ${vy + s}L${vx} ${vy}Z`;
      el('path', {class: 'pid-body', d}, g);
      lineText(g, p.actuator);
      for (const l of p.label) lineText(g, l);
      refs.valves[v.id] = {g, state: slotText(g, p.state, 'pid-valve-state')};
    }
    for (const r of shown(topo.readings)) {
      const p = L.readings[r.id], g = el('g', {class: 'pid-reading', 'data-reading': r.id}, svg);
      lineText(g, p.label);
      refs.readings[r.id] = {g, value: slotText(g, p.value, 'pid-reading-value')};
    }
    const legend = document.createElement('div'); legend.className = 'gs-pd-legend'; root.appendChild(legend);
    for (const f of topo.fluids || []) { const s = document.createElement('span'); const i = document.createElement('i'); i.style.background = FLUIDS[f.slot - 1]; s.append(i, f.label + (f.dashed ? ' (dashed)' : '')); legend.appendChild(s); }
    if ((topo.valves || []).length) for (const t of ['Green: open', 'Hollow: closed', 'Amber dashed: commanded, pending', 'Grey dotted: stale or unknown', 'Moving dashes: flowing']) { const s = document.createElement('span'); s.textContent = t; legend.appendChild(s); }
    refs.fit = fitLegend(root, box, w, h);
    return refs;
  }

  // The legend below the diagram or, where the height limits the diagram and
  // a column beside it leaves the diagram larger, in that column. Decided by
  // a ResizeObserver on the diagram's root, once per size change (never per
  // redraw); returns its disconnect.
  function fitLegend(root, box, w, h) {
    if (typeof ResizeObserver === 'undefined') return () => {};
    let seen = '';
    const scale = () => Math.min(box.clientWidth / w, box.clientHeight / h);
    const ro = new ResizeObserver((entries) => {
      const r = entries[entries.length - 1].contentRect, size = r.width + 'x' + r.height;
      if (size === seen) return;
      seen = size;
      root.style.removeProperty('--pd-fit-w');
      root.dataset.legend = 'side'; const side = scale();
      root.dataset.legend = 'below'; const below = scale();
      if (side > below * 1.02) { root.style.setProperty('--pd-fit-w', Math.ceil(w * side) + 'px'); root.dataset.legend = 'side'; }
    });
    ro.observe(root);
    return () => ro.disconnect();
  }

  function update(refs, input) {
    const topo = refs.topo, st = derive(topo, input);
    const prov = input.status?.provenance || 'Live';
    if (refs.badge.textContent !== prov) { refs.badge.textContent = prov; refs.badge.dataset.sim = String(prov !== 'Live'); }
    for (const e of topo.edges) {
      const r = refs.edges[e.id]; if (!r) continue;
      const s = st.edges[e.id]; r.g.style.display = s ? '' : 'none'; if (!s) continue;
      if (e.kind === 'pipe') {
        const fl = topo.fluids.find((f) => f.id === (s.fluids[0] || (e.fluid !== 'inherit' ? e.fluid : null)));
        setClass(r.base, `pid-edge flow-${s.flow}${fl?.dashed ? ' dashed' : ''}`);
        r.base.style.stroke = fl ? FLUIDS[fl.slot - 1] : '#7b8a99';
        const second = topo.fluids.find((f) => f.id === s.fluids[1]);
        r.second.style.display = second ? '' : 'none'; if (second) r.second.style.stroke = FLUIDS[second.slot - 1];
        setClass(r.anim, s.flow === 'flowing' ? 'pid-flow on' : 'pid-flow');
      } else {
        setClass(r.base, `pid-link kind-${e.kind} link-${e.kind === 'mechanical' ? 'up' : s.link}`);
        setClass(r.anim, s.link === 'up' && ['can', 'radio', 'uart', 'spi', 'ethernet'].includes(e.kind) ? 'pid-link-flow on' : 'pid-link-flow');
      }
    }
    for (const n of topo.nodes) {
      const r = refs.nodes[n.id], s = st.nodes[n.id]; if (!r) continue;
      setClass(r.g, `pid-node kind-${n.kind}${s.online ? ' online-' + s.online : ''}`);
      if (r.lv) { const lh = s.level == null ? 0 : (n.h - 8) * s.level / 100; r.lv.setAttribute('height', lh); r.lv.setAttribute('y', n.y + n.h - 4 - lh); }
      if (r.status) r.status(s.online === 'down' ? (s.age != null ? `not heard for ${age(s.age)}` : 'no report') : s.online === 'unknown' ? 'no report' : '');
    }
    for (const v of topo.valves) {
      const r = refs.valves[v.id], s = st.valves[v.id]; if (!r) continue;
      setClass(r.g, `pid-valve state-${s.s}`); r.state(valveText(v, s));
    }
    for (const rd of topo.readings) {
      const r = refs.readings[rd.id], s = st.readings[rd.id]; if (!r) continue;
      setClass(r.g, `pid-reading${s.stale ? ' stale' : ''}${s.missing ? ' missing' : ''}${s.warn ? ' warn' : ''}${s.ovr ? ' over-range' : ''}${s.lost ? ' lost' : ''}`);
      r.value(s.text);
    }
  }

  // The station's vehicle (GET /api/media-assets/program/vehicle-geometry, the
  // same reply as /api/vehicle/geometry; docs/vehicle-geometry.md), drawn nose
  // up and true to scale in a box. A neutral generic rocket until it arrives.
  function validVehicle(g) {
    if (!g || g.schema !== 'gs26.vehicle_geometry' || g.version !== 1 || !(g.length_m > 0.1 && g.length_m < 200) || !(g.diameter_m > 0) || !Array.isArray(g.profile) || g.profile.length < 2 || g.profile.length > 4096) return false;
    return g.profile.every((p) => Array.isArray(p) && Number.isFinite(p[0]) && Number.isFinite(p[1]) && p[1] >= 0) && (g.fins || []).every((f) => f && f.count >= 1 && f.count <= 16 && Array.isArray(f.planform) && f.planform.every((p) => Number.isFinite(p[0]) && Number.isFinite(p[1])));
  }
  const GENERIC_VEHICLE = (() => {
    const len = 3, r = 0.075, nose = 0.6, rho = (r * r + nose * nose) / (2 * r), profile = [];
    for (let i = 0; i <= 16; i++) { const x = nose * i / 16; profile.push([x, Math.max(0, Math.sqrt(Math.max(0, rho * rho - (nose - x) ** 2)) + r - rho)]); }
    profile.push([len, r]);
    return { schema: 'gs26.vehicle_geometry', version: 1, source: { kind: 'generic' }, length_m: len, diameter_m: 2 * r, span_m: 2 * (r + 0.15), profile, sections: [], separations: [],
      fins: [{ count: 4, x_m: len - 0.32, root_radius_m: r, angle_offset_deg: 0, planform: [[0, 0], [0.15, 0.15], [0.27, 0.15], [0.3, 0]] }] };
  })();
  function vehicleSilhouette(geometry, bx, by, bw, bh, highlight) {
    const g = validVehicle(geometry) ? geometry : GENERIC_VEHICLE, span = Math.max(g.span_m || 0, g.diameter_m);
    const s = Math.max(0, Math.min(bh / g.length_m, bw / span)), cx = bx + bw / 2, top = by + (bh - g.length_m * s) / 2;
    const pt = (x, r) => `${(cx + r * s).toFixed(1)} ${(top + x * s).toFixed(1)}`;
    const outline = (pts) => 'M' + pts.map((p) => pt(p[0], p[1])).join('L') + 'L' + pts.slice().reverse().map((p) => pt(p[0], -p[1])).join('L') + 'Z';
    const at = (x) => { const p = g.profile; for (let i = 1; i < p.length; i++) if (x >= p[i - 1][0] && x <= p[i][0]) return p[i][0] - p[i - 1][0] > 1e-12 ? p[i - 1][1] + (p[i][1] - p[i - 1][1]) * (x - p[i - 1][0]) / (p[i][0] - p[i - 1][0]) : Math.max(p[i - 1][1], p[i][1]); return p[p.length - 1][1]; };
    const clip = (x0, x1) => [[x0, at(x0)], ...g.profile.filter((p) => p[0] > x0 && p[0] < x1), [x1, at(x1)]];
    let fins = '';
    for (const f of g.fins || []) for (let k = 0; k < f.count; k++) {
      const c = Math.cos((f.angle_offset_deg || 0) * Math.PI / 180 + 2 * Math.PI * k / f.count);
      if (Math.abs(c) < 1e-3) continue;
      fins += 'M' + f.planform.map((p) => pt(f.x_m + p[0], (f.root_radius_m + p[1]) * c)).join('L') + 'Z';
    }
    const sections = (g.sections || []).filter((x) => (highlight || []).includes(x.role) && x.x1_m > x.x0_m).map((x) => ({ role: x.role, name: x.name, d: outline(clip(x.x0_m, x.x1_m)) }));
    const tail = g.profile[g.profile.length - 1];
    return { geometry: g, body: outline(g.profile), fins, sections, scale: s, top, cx, tailY: top + tail[0] * s, tailHalf: tail[1] * s };
  }
  window.gsVehicleSilhouette = Object.assign(vehicleSilhouette, { valid: validVehicle, generic: GENERIC_VEHICLE });

  // Full screen: the Fullscreen API (prefixed on Safari) on the diagram's
  // holder, and in any case the holder covers the viewport (`gs-pd-full`),
  // which is what an iPhone gets. Esc, the platform's exit and the button leave.
  const fsElement = () => document.fullscreenElement || document.webkitFullscreenElement || null;
  const full = {
    holder: null,
    label(holder, button) { const on = holder.classList.contains('gs-pd-full'); button.textContent = on ? 'Exit full screen' : 'Full screen'; button.setAttribute('aria-pressed', String(on)); button.title = on ? 'Leave full screen (Esc)' : 'Show the diagram full screen (Esc leaves)'; },
    set(holder, on) { holder.classList.toggle('gs-pd-full', on); this.holder = on ? holder : null; const b = holder.querySelector('.gs-pd-fs'); if (b) this.label(holder, b); },
  };
  function enterFull(holder) {
    full.set(holder, true);
    const request = holder.requestFullscreen || holder.webkitRequestFullscreen;
    if (request) { try { request.call(holder)?.catch?.(() => {}); } catch (_) { /* overlay only */ } }
  }
  function leaveFull() {
    const holder = full.holder; if (!holder) return;
    if (fsElement()) { try { (document.exitFullscreen || document.webkitExitFullscreen).call(document)?.catch?.(() => {}); } catch (_) { /* already out */ } }
    full.set(holder, false);
  }
  if (typeof document !== 'undefined') {
    const changed = () => { if (!fsElement() && full.holder) leaveFull(); };
    document.addEventListener('fullscreenchange', changed);
    document.addEventListener('webkitfullscreenchange', changed);
    document.addEventListener('keydown', (e) => { if ((e.key === 'Escape' || e.key === 'Esc') && full.holder) { e.preventDefault(); leaveFull(); } });
  }

  let current = null;
  window.gsProgramDiagram = {
    derive,
    place,
    /** Show `topology` in `holder`, driven by the delayed snapshot `input`. */
    show(holder, topology, input) {
      if (!topology || !holder) return;
      // The IGT flag decides which elements exist, and so where text goes.
      const igt = !!input?.status?.igt;
      const key = JSON.stringify(topology) + '|' + (window.gsProgramVehicle?.source?.hash || '') + '|' + igt;
      if (!current || current.holder !== holder || current.key !== key) { current?.refs.fit(); current = { holder, key, refs: build(holder, topology, igt) }; }
      update(current.refs, input || {});
    },
    hide(holder) { if (full.holder === holder) leaveFull(); if (current && current.holder === holder) { current.refs.fit(); holder.textContent = ''; delete holder.dataset.diagram; current = null; } },
    enterFull, leaveFull,
  };
})();

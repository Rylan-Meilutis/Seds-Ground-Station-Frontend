// Overlap check for the System overview diagrams (docs/live-diagrams.md,
// "Labels and layout"). A model is {texts, shapes, lines} in view-box units:
//   texts:  {id, text, x0, y0, x1, y1, inside?}  (inside: the shape id the text is drawn in)
//   shapes: {id, points: [[x, y]…], stroke}       (a filled outline and its stroke width)
//   lines:  {id, points: [[x, y]…], half_width}   (a drawn polyline)
// A text must not meet another text, a shape or a line by more than
// `tolerance`; text drawn inside a shape must stay inside it, clear of its
// stroke. The node test reads the client's layout model
// (tests/fixtures/live-diagrams/layout-model.json); the browser test reads
// the rendered SVG with `readRenderedModel` (run in the page).

const grow = (r, d) => ({x0: r.x0 - d, y0: r.y0 - d, x1: r.x1 + d, y1: r.y1 + d});
const hits = (a, b) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
const valid = (r) => r.x1 > r.x0 && r.y1 > r.y0;

// Does segment a–b meet rectangle r? (Liang–Barsky)
export function segmentHitsRect(a, b, r) {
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

function pointInPolygon([x, y], poly) {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

const edges = (poly) => poly.map((p, i) => [p, poly[(i + 1) % poly.length]]);
const polylineHits = (points, r) => points.slice(1).some((p, i) => segmentHitsRect(points[i], p, r));

export function rectHitsPolygon(r, poly) {
  return edges(poly).some(([a, b]) => segmentHitsRect(a, b, r))
    || pointInPolygon([(r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2], poly)
    || (poly.length > 0 && poly[0][0] >= r.x0 && poly[0][0] <= r.x1 && poly[0][1] >= r.y0 && poly[0][1] <= r.y1);
}

export function rectInsidePolygon(r, poly) {
  return [[r.x0, r.y0], [r.x1, r.y0], [r.x0, r.y1], [r.x1, r.y1]].every((p) => pointInPolygon(p, poly))
    && !edges(poly).some(([a, b]) => segmentHitsRect(a, b, r));
}

// Every offending pair, as readable messages.
export function overlaps(model, {tolerance = 0.25} = {}) {
  const out = [];
  const texts = model.texts.map((t) => ({...t, r: grow(t, -tolerance)}));
  const name = (t) => `text ${t.id} "${t.text}"`;
  texts.forEach((t, i) => {
    if (!valid(t.r)) return;
    for (const u of texts.slice(i + 1)) if (valid(u.r) && hits(t.r, u.r)) out.push(`${name(t)} overlaps ${name(u)}`);
    for (const s of model.shapes) {
      const r = grow(t.r, s.stroke / 2);
      if (t.inside === s.id) { if (!rectInsidePolygon(r, s.points)) out.push(`${name(t)} leaves its shape ${s.id}`); }
      else if (rectHitsPolygon(r, s.points)) out.push(`${name(t)} overlaps shape ${s.id}`);
    }
    for (const l of model.lines) if (polylineHits(l.points, grow(t.r, l.half_width))) out.push(`${name(t)} overlaps line ${l.id}`);
  });
  return out;
}

// Run in the page (it is serialized): the rendered diagram as a model, from
// the real text extents (getBBox), shapes, link and pipe polylines and
// stroke widths. Text boxes span the ink of the font (0.76 em above the
// baseline, 0.24 below), like the client's layout model.
export function readRenderedModel(selector) {
  const svg = document.querySelector(selector || 'svg.gs26-pid');
  const num = (el, a) => Number(el.getAttribute(a) || 0);
  const strokeHalf = (el) => (parseFloat(getComputedStyle(el).strokeWidth) || 0) / 2;
  const rounded = (x, y, w, h, r) => {
    r = Math.max(0, Math.min(r, w / 2, h / 2));
    if (r < 0.5) return [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    const out = [];
    for (const [cx, cy, start] of [[x + w - r, y + r, -90], [x + w - r, y + h - r, 0], [x + r, y + h - r, 90], [x + r, y + r, 180]])
      for (let s = 0; s <= 6; s++) { const a = ((start + 15 * s) * Math.PI) / 180; out.push([cx + r * Math.cos(a), cy + r * Math.sin(a)]); }
    return out;
  };
  const ellipse = (cx, cy, rx, ry) => Array.from({length: 48}, (_, i) => { const a = (i * 7.5 * Math.PI) / 180; return [cx + rx * Math.cos(a), cy + ry * Math.sin(a)]; });
  const pathPoints = (d) => { const n = (d.match(/-?\d*\.?\d+(?:e-?\d+)?/gi) || []).map(Number); const out = []; for (let i = 0; i + 1 < n.length; i += 2) out.push([n[i], n[i + 1]]); return out; };
  const pts = (el) => el.getAttribute('points').trim().split(/\s+/).map((p) => p.split(',').map(Number));
  const owner = (el) => {
    const g = el.closest('[data-node],[data-valve],[data-reading],[data-edge],[data-vehicle]') || el.parentElement;
    for (const k of ['node', 'valve', 'reading', 'edge']) if (g?.dataset?.[k]) return `${k}:${g.dataset[k]}`;
    return 'frame';
  };
  const texts = [], shapes = [], lines = [];
  let n = 0;
  for (const t of svg.querySelectorAll('text')) {
    if (!t.textContent.trim()) continue;
    const b = t.getBBox(), size = parseFloat(getComputedStyle(t).fontSize), y = num(t, 'y');
    texts.push({id: `${owner(t)}:${t.getAttribute('class')}#${n++}`, text: t.textContent, x0: b.x, x1: b.x + b.width, y0: y - 0.76 * size, y1: y + 0.24 * size,
      ...(t.dataset.inside ? {inside: `node:${t.dataset.inside}`} : {})});
  }
  for (const s of svg.querySelectorAll('.pid-node > .pid-shape')) {
    const id = owner(s), half = strokeHalf(s);
    let points;
    if (s.tagName === 'rect') points = rounded(num(s, 'x'), num(s, 'y'), num(s, 'width'), num(s, 'height'), num(s, 'rx'));
    else if (s.tagName === 'circle') points = ellipse(num(s, 'cx'), num(s, 'cy'), num(s, 'r'), num(s, 'r'));
    else if (s.tagName === 'ellipse') points = ellipse(num(s, 'cx'), num(s, 'cy'), num(s, 'rx'), num(s, 'ry'));
    else points = pathPoints(s.getAttribute('d'));
    shapes.push({id, points, stroke: getComputedStyle(s).stroke === 'none' ? 0 : half * 2});
  }
  for (const s of svg.querySelectorAll('.pid-valve > .pid-body')) {
    const b = s.getBBox();
    shapes.push({id: owner(s), points: [[b.x, b.y], [b.x + b.width, b.y], [b.x + b.width, b.y + b.height], [b.x, b.y + b.height]], stroke: strokeHalf(s) * 2});
  }
  for (const v of svg.querySelectorAll('.pid-vehicle')) {
    const b = v.getBBox();
    shapes.push({id: `vehicle:${v.dataset.vehicle}`, points: [[b.x, b.y], [b.x + b.width, b.y], [b.x + b.width, b.y + b.height], [b.x, b.y + b.height]], stroke: 1.2});
  }
  for (const l of svg.querySelectorAll('polyline.pid-link, polyline.pid-edge')) {
    const p = pts(l), half = strokeHalf(l), id = owner(l);
    lines.push({id, points: p, half_width: half});
    // A pipe's arrow head (#pid-arrow: 4 stroke widths, its tip 0.2 of that past the end).
    if (l.getAttribute('marker-end') && p.length >= 2) {
      const [a, b] = [p[p.length - 2], p[p.length - 1]], len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      if (len > 0) {
        const dx = (b[0] - a[0]) / len, dy = (b[1] - a[1]) / len, size = 4 * half * 2;
        const tip = [b[0] + dx * size * 0.2, b[1] + dy * size * 0.2], base = [b[0] - dx * size * 0.8, b[1] - dy * size * 0.8];
        shapes.push({id: `${id}:arrow`, points: [tip, [base[0] - dy * size / 2, base[1] + dx * size / 2], [base[0] + dy * size / 2, base[1] - dx * size / 2]], stroke: 0});
      }
    }
  }
  for (const d of svg.querySelectorAll('.pid-decor')) lines.push({id: `${owner(d)}:decor`, points: pathPoints(d.getAttribute('d')), half_width: strokeHalf(d)});
  for (const f of svg.querySelectorAll('rect.pid-frame')) {
    const x = num(f, 'x'), y = num(f, 'y'), w = num(f, 'width'), h = num(f, 'height');
    lines.push({id: `frame@${x},${y}`, points: [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]], half_width: strokeHalf(f)});
  }
  const vb = svg.viewBox.baseVal, scale = svg.getScreenCTM().a;
  return {texts, shapes, lines, scale, view_box: [vb.x, vb.y, vb.width, vb.height]};
}

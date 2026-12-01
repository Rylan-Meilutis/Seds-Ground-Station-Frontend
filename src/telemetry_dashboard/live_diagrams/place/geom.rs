//! Geometry of what text keeps clear of: rectangles, segments, polygons
//! and the outlines and stroke widths `render.rs` draws.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub(super) fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Rect { x0, y0, x1, y1 }
    }
    pub(super) fn grow(self, d: f32) -> Rect {
        Rect::new(self.x0 - d, self.y0 - d, self.x1 + d, self.y1 + d)
    }
    pub(super) fn hits(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    pub(super) fn contains(&self, p: P) -> bool {
        p[0] >= self.x0 && p[0] <= self.x1 && p[1] >= self.y0 && p[1] <= self.y1
    }
    pub(super) fn inside(&self, o: &Rect) -> bool {
        self.x0 >= o.x0 && self.y0 >= o.y0 && self.x1 <= o.x1 && self.y1 <= o.y1
    }
    #[cfg(test)]
    pub(super) fn valid(&self) -> bool {
        self.x1 > self.x0 && self.y1 > self.y0
    }
}

pub(super) fn anchored_x0(x: f32, w: f32, anchor: Anchor) -> f32 {
    match anchor {
        Anchor::Start => x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    }
}

/// Whether segment a–b meets the rectangle (Liang–Barsky).
pub(super) fn seg_hits_rect(a: P, b: P, r: &Rect) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-dx, a[0] - r.x0),
        (dx, r.x1 - a[0]),
        (-dy, a[1] - r.y0),
        (dy, r.y1 - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

pub(super) fn point_in_poly(p: P, poly: &[P]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub(super) fn poly_edges(poly: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    (0..poly.len()).map(move |i| (poly[i], poly[(i + 1) % poly.len()]))
}

pub(super) fn rect_hits_poly(r: &Rect, poly: &[P]) -> bool {
    poly_edges(poly).any(|(a, b)| seg_hits_rect(a, b, r))
        || point_in_poly([(r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0], poly)
        || poly.first().is_some_and(|p| r.contains(*p))
}

#[cfg(test)]
pub(super) fn rect_inside_poly(r: &Rect, poly: &[P]) -> bool {
    [[r.x0, r.y0], [r.x1, r.y0], [r.x0, r.y1], [r.x1, r.y1]]
        .iter()
        .all(|p| point_in_poly(*p, poly))
        && !poly_edges(poly).any(|(a, b)| seg_hits_rect(a, b, r))
}

/// The interval of the polygon's inside on the horizontal line `y` that holds `x`.
pub(super) fn span_at(poly: &[P], y: f32, x: f32) -> Option<(f32, f32)> {
    let mut xs: Vec<f32> = poly_edges(poly)
        .filter(|(a, b)| (a[1] > y) != (b[1] > y))
        .map(|(a, b)| a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]))
        .collect();
    xs.sort_by(f32::total_cmp);
    xs.chunks(2)
        .filter(|c| c.len() == 2)
        .find(|c| c[0] <= x && x <= c[1])
        .map(|c| (c[0], c[1]))
}

/// Half the width a centred text at `cx` can take between `y0` and `y1` inside the polygon.
pub(super) fn half_room(poly: &[P], y0: f32, y1: f32, cx: f32, pad: f32) -> f32 {
    let mut room = f32::MAX;
    for i in 0..=4 {
        let y = y0 + (y1 - y0) * i as f32 / 4.0;
        match span_at(poly, y, cx) {
            Some((l, r)) => room = room.min(cx - l).min(r - cx),
            None => return 0.0,
        }
    }
    (room - pad).max(0.0)
}

pub(super) fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<P> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 0.5 {
        return vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    }
    let mut out = Vec::new();
    let corners = [
        (x + w - r, y + r, -90.0_f32),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
        (x + r, y + r, 180.0),
    ];
    for (cx, cy, start) in corners {
        for step in 0..=6 {
            let a = (start + 15.0 * step as f32).to_radians();
            out.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    out
}

pub(super) fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<P> {
    (0..48)
        .map(|i| {
            let a = (i as f32 * 7.5).to_radians();
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect()
}

/// A node's outline as `render::node_shape` draws it.
pub(crate) fn node_outline(node: &Node) -> Vec<P> {
    let (x, y, w, h) = (node.x, node.y, node.w, node.h);
    match node.kind {
        NodeKind::Bottle => rounded_rect(x, y, w, h, w / 2.6),
        NodeKind::Tank => rounded_rect(x, y, w, h, (w / 2.0).min(40.0)),
        NodeKind::Regulator => ellipse(x + w / 2.0, y + h / 2.0, h / 2.0, h / 2.0),
        NodeKind::Junction => ellipse(x + w / 2.0, y + h / 2.0, w / 2.0, w / 2.0),
        NodeKind::Atmosphere => ellipse(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0),
        NodeKind::Chamber => vec![
            [x, y],
            [x + w * 0.62, y],
            [x + w * 0.74, y + h * 0.36],
            [x + w, y + h * 0.06],
            [x + w, y + h * 0.94],
            [x + w * 0.74, y + h * 0.64],
            [x + w * 0.62, y + h],
            [x, y + h],
        ],
        NodeKind::Bus => rounded_rect(x, y, w, h, h / 2.0),
        NodeKind::LoadCell => rounded_rect(x, y, w, h, 4.0),
        _ => rounded_rect(x, y, w, h, 8.0),
    }
}

/// Half the drawn width of a pipe or link (`render::CSS`).
pub(super) fn edge_half_width(edge: &Edge) -> f32 {
    match edge.kind {
        EdgeKind::Pipe => 3.0,
        EdgeKind::Can => 2.5,
        EdgeKind::Mechanical => 4.0,
        _ => 1.5,
    }
}

/// Valve body half size (`render::ValveView`).
pub(crate) const VALVE_HALF: f32 = 13.0;

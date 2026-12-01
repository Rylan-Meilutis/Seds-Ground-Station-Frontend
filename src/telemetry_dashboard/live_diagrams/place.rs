//! Where every piece of text in a diagram goes (docs/live-diagrams.md,
//! "Labels and layout"). Computed once per topology, IGT flag and text size
//! (`DiagramSvg`), never per value update.
//!
//! The topology fixes shapes, pipes, links and readings. Everything else is
//! placed here so that no text sits on a line, a shape or another text:
//! - a node's own text is fitted inside its shape (wrapped, then smaller,
//!   then shortened with the full text in a tooltip);
//! - a reading keeps its position; its value gets the free width to its
//!   side, and a longer value is drawn smaller or shortened at run time
//!   ([`fit`]);
//! - a link leaving a node is moved along the node's side when it would cross
//!   the node's status line;
//! - node status lines, valve labels and link labels go to the nearest free
//!   spot (below, above, beside), reserving room for their longest text.
//!
//! [`Layout::model`] exports the result (text boxes, shapes, lines) for the
//! overlap check (`tests/lib/diagram-overlap.mjs`), and [`Layout::conflicts`]
//! applies the same rules here.
use super::derive::visible;
use super::topology::{
    Anchor, Edge, EdgeKind, Format, Node, NodeKind, Reading, Topology, Valve, ValveKind,
};
use serde::Serialize;
use std::collections::BTreeMap;

type P = [f32; 2];

/// Glyph advance widths (thousandths of an em) of the widest common UI face
/// (Noto Sans, measured in Chromium) for ASCII 32..=126, regular and bold.
const REGULAR: [u16; 95] = [
    260, 269, 408, 646, 572, 831, 732, 225, 300, 300, 551, 572, 268, 322, 268, 372, 572, 572, 572,
    572, 572, 572, 572, 572, 572, 572, 268, 268, 572, 572, 572, 434, 899, 639, 650, 632, 730, 556,
    519, 728, 741, 339, 273, 619, 524, 907, 760, 781, 605, 781, 622, 549, 536, 731, 600, 930, 586,
    566, 572, 329, 372, 329, 572, 444, 281, 561, 595, 460, 595, 524, 344, 615, 618, 258, 258, 534,
    258, 935, 618, 565, 595, 595, 413, 479, 361, 618, 508, 786, 529, 510, 470, 380, 551, 380, 572,
];
const BOLD: [u16; 95] = [
    260, 282, 479, 646, 572, 902, 750, 266, 339, 339, 542, 572, 285, 320, 281, 415, 572, 572, 572,
    572, 572, 572, 572, 572, 572, 572, 281, 285, 572, 572, 572, 477, 898, 692, 665, 642, 732, 560,
    549, 724, 765, 389, 331, 664, 559, 943, 813, 791, 621, 791, 656, 551, 557, 756, 650, 967, 670,
    626, 579, 331, 415, 331, 572, 411, 365, 599, 612, 496, 612, 557, 387, 632, 650, 299, 298, 620,
    298, 975, 650, 585, 612, 612, 447, 502, 434, 650, 571, 856, 578, 571, 493, 394, 551, 394, 572,
];
/// Head room over the table for other faces (San Francisco, Segoe UI, Roboto
/// are narrower) and for glyph advances rounded up to whole device pixels
/// when a phone draws the diagram small.
pub(crate) const WIDTH_MARGIN: f32 = 1.09;
/// Ink above and below the baseline, in ems (accented capitals, descenders).
pub(crate) const ASCENT: f32 = 0.76;
pub(crate) const DESCENT: f32 = 0.24;
/// Clear space the placement keeps around text.
const GAP: f32 = 2.0;

fn glyph(c: char, bold: bool) -> f32 {
    let code = c as u32;
    if (32..127).contains(&code) {
        let table = if bold { &BOLD } else { &REGULAR };
        return f32::from(table[(code - 32) as usize]) / 1000.0;
    }
    match c {
        '≈' => 0.55,
        '·' => 0.29,
        '°' => 0.43,
        '×' | '−' | '±' => 0.58,
        'Δ' => 0.68,
        '…' => 0.86,
        'µ' => 0.66,
        '²' | '³' => 0.4,
        _ => 1.0,
    }
}

/// The kinds of text a diagram draws: CSS class, size and weight (`render::CSS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Style {
    Frame,
    NodeLabel,
    NodeSub,
    Status,
    ValveLabel,
    ValveState,
    Actuator,
    ReadingLabel,
    ReadingValue,
    EdgeLabel,
}

impl Style {
    pub(crate) fn class(self) -> &'static str {
        match self {
            Style::Frame => "pid-frame-label",
            Style::NodeLabel => "pid-node-label",
            Style::NodeSub | Style::Actuator => "pid-node-sub",
            Style::Status => "pid-node-age",
            Style::ValveLabel => "pid-valve-label",
            Style::ValveState => "pid-valve-state",
            Style::ReadingLabel => "pid-reading-label",
            Style::ReadingValue => "pid-reading-value",
            Style::EdgeLabel => "pid-edge-label",
        }
    }
    /// Size in view-box units; broadcast size draws names and values larger.
    pub(crate) fn size(self, program: bool) -> f32 {
        match (self, program) {
            (Style::Frame, _) => 13.0,
            (Style::NodeLabel, false) => 14.0,
            (Style::NodeLabel, true) => 16.0,
            (Style::ValveLabel, _) => 12.0,
            (Style::ReadingValue, false) => 17.0,
            (Style::ReadingValue, true) => 21.0,
            _ => 11.0,
        }
    }
    fn bold(self) -> bool {
        matches!(
            self,
            Style::NodeLabel | Style::ValveLabel | Style::ValveState | Style::ReadingValue
        )
    }
    /// The smallest size [`fit`] draws this text at.
    fn min_size(self, size: f32) -> f32 {
        (size * 0.75).max(9.0)
    }
}

/// Estimated advance width of `text` (never below what the widest common face draws).
pub(crate) fn text_width(text: &str, style: Style, size: f32) -> f32 {
    let bold = style.bold();
    let ems: f32 = if style == Style::Frame {
        // Upper case with .04em letter spacing.
        text.chars()
            .flat_map(char::to_uppercase)
            .map(|c| glyph(c, bold) + 0.04)
            .sum()
    } else {
        // Valve states: .03em letter spacing.
        let spacing = if style == Style::ValveState {
            0.03
        } else {
            0.0
        };
        text.chars().map(|c| glyph(c, bold) + spacing).sum()
    };
    ems * size * WIDTH_MARGIN
}

fn line_step(size: f32) -> f32 {
    (size * 1.2).round()
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Rect { x0, y0, x1, y1 }
    }
    fn grow(self, d: f32) -> Rect {
        Rect::new(self.x0 - d, self.y0 - d, self.x1 + d, self.y1 + d)
    }
    fn hits(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    fn contains(&self, p: P) -> bool {
        p[0] >= self.x0 && p[0] <= self.x1 && p[1] >= self.y0 && p[1] <= self.y1
    }
    fn inside(&self, o: &Rect) -> bool {
        self.x0 >= o.x0 && self.y0 >= o.y0 && self.x1 <= o.x1 && self.y1 <= o.y1
    }
    #[cfg(test)]
    fn valid(&self) -> bool {
        self.x1 > self.x0 && self.y1 > self.y0
    }
}

fn anchored_x0(x: f32, w: f32, anchor: Anchor) -> f32 {
    match anchor {
        Anchor::Start => x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    }
}

/// Whether segment a–b meets the rectangle (Liang–Barsky).
fn seg_hits_rect(a: P, b: P, r: &Rect) -> bool {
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

fn point_in_poly(p: P, poly: &[P]) -> bool {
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

fn poly_edges(poly: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    (0..poly.len()).map(move |i| (poly[i], poly[(i + 1) % poly.len()]))
}

fn rect_hits_poly(r: &Rect, poly: &[P]) -> bool {
    poly_edges(poly).any(|(a, b)| seg_hits_rect(a, b, r))
        || point_in_poly([(r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0], poly)
        || poly.first().is_some_and(|p| r.contains(*p))
}

#[cfg(test)]
fn rect_inside_poly(r: &Rect, poly: &[P]) -> bool {
    [[r.x0, r.y0], [r.x1, r.y0], [r.x0, r.y1], [r.x1, r.y1]]
        .iter()
        .all(|p| point_in_poly(*p, poly))
        && !poly_edges(poly).any(|(a, b)| seg_hits_rect(a, b, r))
}

/// The interval of the polygon's inside on the horizontal line `y` that holds `x`.
fn span_at(poly: &[P], y: f32, x: f32) -> Option<(f32, f32)> {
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
fn half_room(poly: &[P], y0: f32, y1: f32, cx: f32, pad: f32) -> f32 {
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

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<P> {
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

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<P> {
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
fn edge_half_width(edge: &Edge) -> f32 {
    match edge.kind {
        EdgeKind::Pipe => 3.0,
        EdgeKind::Can => 2.5,
        EdgeKind::Mechanical => 4.0,
        _ => 1.5,
    }
}

/// Valve body half size (`render::ValveView`).
pub(crate) const VALVE_HALF: f32 = 13.0;

/// One line of fixed text.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub anchor: Anchor,
    pub style: Style,
    pub size: f32,
    pub w: f32,
}

impl Line {
    fn new(text: &str, x: f32, y: f32, anchor: Anchor, style: Style, size: f32) -> Self {
        Line {
            text: text.to_string(),
            x,
            y,
            anchor,
            style,
            size,
            w: text_width(text, style, size),
        }
    }
    pub(crate) fn rect(&self) -> Rect {
        let x0 = anchored_x0(self.x, self.w, self.anchor);
        Rect::new(
            x0,
            self.y - ASCENT * self.size,
            x0 + self.w,
            self.y + DESCENT * self.size,
        )
    }
}

/// Room reserved for text that changes (a value, a valve state, a node
/// status): `lines` lines of at most `w` from the baseline `y`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Slot {
    pub x: f32,
    pub y: f32,
    pub anchor: Anchor,
    pub style: Style,
    pub size: f32,
    pub w: f32,
    pub lines: usize,
}

impl Slot {
    pub(crate) fn rect(&self) -> Rect {
        let x0 = anchored_x0(self.x, self.w, self.anchor);
        Rect::new(
            x0,
            self.y - ASCENT * self.size,
            x0 + self.w,
            self.y + line_step(self.size) * (self.lines.max(1) - 1) as f32 + DESCENT * self.size,
        )
    }
    pub(crate) fn step(&self) -> f32 {
        line_step(self.size)
    }
}

/// A text fitted to its room.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fitted {
    pub lines: Vec<String>,
    pub size: f32,
    /// Shortened: the full text belongs in a tooltip.
    pub cut: bool,
    /// Drawn smaller or wrapped (not shortened).
    pub changed: bool,
}

fn wrap(text: &str, style: Style, size: f32, w: f32, max_lines: usize) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if text_width(word, style, size) > w {
            return None;
        }
        match lines.last_mut() {
            Some(last) if text_width(&format!("{last} {word}"), style, size) <= w => {
                last.push(' ');
                last.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
        if lines.len() > max_lines {
            return None;
        }
    }
    Some(lines)
}

fn shorten(text: &str, style: Style, size: f32, w: f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    for keep in (0..chars.len()).rev() {
        let head: String = chars[..keep].iter().collect();
        let candidate = format!("{}…", head.trim_end());
        if text_width(&candidate, style, size) <= w {
            return candidate;
        }
    }
    "…".into()
}

/// Fits `text` into `max_lines` lines of `w`: as it is, wrapped, smaller
/// (down to three quarters, wrapped if need be), and only then shortened.
pub(crate) fn fit_text(text: &str, style: Style, size: f32, w: f32, max_lines: usize) -> Fitted {
    let max_lines = max_lines.max(1);
    if text_width(text, style, size) <= w {
        return Fitted {
            lines: vec![text.to_string()],
            size,
            cut: false,
            changed: false,
        };
    }
    let min = style.min_size(size);
    let mut s = size;
    while s >= min - 0.01 {
        if text_width(text, style, s) <= w {
            return Fitted {
                lines: vec![text.to_string()],
                size: s,
                cut: false,
                changed: true,
            };
        }
        if max_lines > 1
            && let Some(lines) = wrap(text, style, s, w, max_lines)
        {
            return Fitted {
                lines,
                size: s,
                cut: false,
                changed: true,
            };
        }
        s -= 0.5;
    }
    Fitted {
        lines: vec![shorten(text, style, min, w)],
        size: min,
        cut: true,
        changed: true,
    }
}

/// Fits a changing text into its slot (run when the text changes).
pub(crate) fn fit(text: &str, slot: &Slot) -> Fitted {
    fit_text(text, slot.style, slot.size, slot.w, slot.lines)
}

#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct NodePlace {
    pub lines: Vec<Line>,
    /// The full name and sublabel when a line was shortened.
    pub full: Option<String>,
    pub status: Option<Slot>,
    /// The load cell's dashed mid line, kept clear of its text.
    pub decor: Option<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ValvePlace {
    pub actuator: Line,
    pub label: Vec<Line>,
    pub state: Slot,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReadingPlace {
    pub label: Line,
    pub full: Option<String>,
    pub value: Slot,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EdgePlace {
    pub points: Vec<P>,
    pub label: Option<Line>,
}

/// A filled outline text must keep off (or, for its own node's text, stay inside).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Shape {
    pub id: String,
    pub points: Vec<P>,
    pub stroke: f32,
}

/// A drawn line text must keep off.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Stroke {
    pub id: String,
    pub points: Vec<P>,
    pub half_width: f32,
}

/// A text box in the exported model.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct TextBox {
    pub id: String,
    pub text: String,
    #[serde(flatten)]
    pub rect: Rect,
    /// The shape this text is drawn inside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<String>,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Model {
    pub id: String,
    pub igt: bool,
    pub program: bool,
    pub view_box: [f32; 4],
    pub texts: Vec<TextBox>,
    pub shapes: Vec<Shape>,
    pub lines: Vec<Stroke>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Layout {
    pub frames: BTreeMap<String, Line>,
    pub nodes: BTreeMap<String, NodePlace>,
    pub valves: BTreeMap<String, ValvePlace>,
    pub readings: BTreeMap<String, ReadingPlace>,
    pub edges: BTreeMap<String, EdgePlace>,
    pub shapes: Vec<Shape>,
    pub strokes: Vec<Stroke>,
    /// Full frame-label texts that were shortened.
    pub frame_full: BTreeMap<String, String>,
}

/// What text keeps clear of while it is being placed.
struct Scene {
    shapes: Vec<Shape>,
    strokes: Vec<Stroke>,
    texts: Vec<(Rect, String)>,
    bounds: Rect,
}

impl Scene {
    fn clear(&self, r: &Rect, gap: f32) -> bool {
        r.inside(&self.bounds)
            && !self.texts.iter().any(|(t, _)| t.hits(&r.grow(gap)))
            && !self.strokes.iter().any(|s| {
                let g = r.grow(s.half_width + gap);
                s.points.windows(2).any(|p| seg_hits_rect(p[0], p[1], &g))
            })
            && !self
                .shapes
                .iter()
                .any(|s| rect_hits_poly(&r.grow(s.stroke / 2.0 + gap), &s.points))
    }
    fn all_clear(&self, rects: &[Rect], gap: f32) -> bool {
        rects
            .iter()
            .enumerate()
            .all(|(i, r)| self.clear(r, gap) && rects[..i].iter().all(|o| !o.grow(gap).hits(r)))
    }
    fn add(&mut self, r: Rect, owner: &str) {
        self.texts.push((r, owner.to_string()));
    }
}

/// Offsets tried around a preferred position, nearest first.
fn sweep(limit: f32, step: f32) -> Vec<f32> {
    let mut out = vec![0.0];
    let mut d = step;
    while d <= limit + 0.01 {
        out.push(-d);
        out.push(d);
        d += step;
    }
    out
}

/// A node's own text inside (or, for regulators and buses, at) its shape.
fn node_text(node: &Node, outline: &[P], strokes: &[Stroke], program: bool) -> NodePlace {
    let (x, y, w, h) = (node.x, node.y, node.w, node.h);
    let cx = x + w / 2.0;
    let label_size = Style::NodeLabel.size(program);
    let sub_size = Style::NodeSub.size(program);
    let mut place = NodePlace::default();
    match node.kind {
        NodeKind::Junction => return place,
        NodeKind::Bus => {
            let f = fit_text(&node.label, Style::NodeSub, sub_size, w, 1);
            place.full = f.cut.then(|| node.label.clone());
            place.lines.push(Line::new(
                &f.lines[0],
                x,
                y - 6.0,
                Anchor::Start,
                Style::NodeSub,
                f.size,
            ));
            return place;
        }
        NodeKind::Regulator => {
            // Above the circle, as wide as two of them.
            let room = (w * 2.4).max(120.0);
            let label = fit_text(&node.label, Style::NodeLabel, label_size, room, 1);
            let sub = fit_text(&node.sublabel, Style::NodeSub, sub_size, room, 1);
            place.full =
                (label.cut || sub.cut).then(|| format!("{} {}", node.label, node.sublabel));
            if !node.sublabel.is_empty() {
                place.lines.push(Line::new(
                    &sub.lines[0],
                    cx,
                    y - 7.0,
                    Anchor::Middle,
                    Style::NodeSub,
                    sub.size,
                ));
            }
            let label_y = if node.sublabel.is_empty() {
                y - 8.0
            } else {
                y - 22.0
            };
            place.lines.push(Line::new(
                &label.lines[0],
                cx,
                label_y,
                Anchor::Middle,
                Style::NodeLabel,
                label.size,
            ));
            return place;
        }
        _ => {}
    }
    let pad = 4.0;
    let top_aligned = matches!(node.kind, NodeKind::Tank | NodeKind::Bottle);
    let load_cell = node.kind == NodeKind::LoadCell;
    // Lay the block out at a size, wrapping to the room at the middle (top for
    // tanks), then check each line against its own height.
    // A name keeps the dashboard's size (the readable floor is set by it;
    // broadcast size may come down to it); a sublabel may be drawn smaller. The block may sit a little off centre where the
    // outline is wider (an ellipse).
    let attempt =
        |label_lines: usize, sub_lines: usize, shrink: f32, shift: f32| -> Option<Vec<Line>> {
            let ls = (label_size * shrink).max(Style::NodeLabel.size(false));
            let ss = (sub_size * shrink).max(Style::NodeSub.min_size(sub_size));
            let band_y = if top_aligned { y + 14.0 } else { y + h / 2.0 };
            let room = 2.0 * half_room(outline, band_y, band_y, cx, pad);
            let label = wrap(&node.label, Style::NodeLabel, ls, room, label_lines)?;
            let sub = if node.sublabel.is_empty() {
                Vec::new()
            } else {
                wrap(&node.sublabel, Style::NodeSub, ss, room, sub_lines)?
            };
            let (lstep, sstep) = (line_step(ls) + 1.0, line_step(ss) + 1.0);
            let split = if load_cell && !sub.is_empty() {
                7.0
            } else {
                0.0
            };
            let mut offsets = Vec::new();
            let mut b = 0.0;
            for (i, _) in label.iter().enumerate() {
                if i > 0 {
                    b += lstep;
                }
                offsets.push((b, Style::NodeLabel, ls));
            }
            for (i, _) in sub.iter().enumerate() {
                b += if i == 0 {
                    ls * 0.24 + ss * 0.76 + 4.0 + split
                } else {
                    sstep
                };
                offsets.push((b, Style::NodeSub, ss));
            }
            let top = -ASCENT * ls;
            let bottom = b + DESCENT * offsets.last().map(|o| o.2).unwrap_or(ls);
            let first = shift
                + if top_aligned {
                    y + 22.0
                } else {
                    y + h / 2.0 - (top + bottom) / 2.0
                };
            let texts: Vec<&String> = label.iter().chain(sub.iter()).collect();
            let lines: Vec<Line> = texts
                .iter()
                .zip(&offsets)
                .map(|(t, (o, style, size))| {
                    Line::new(t, cx, first + o, Anchor::Middle, *style, *size)
                })
                .collect();
            // Inside the outline, and clear of the pipes and links that end on it.
            let fits = lines.iter().all(|l| {
                let r = l.rect();
                r.y1 <= y + h - 2.0
                    && half_room(outline, r.y0, r.y1, cx, pad) * 2.0 >= l.w
                    && !strokes.iter().any(|s| {
                        let g = r.grow(s.half_width + 1.0);
                        s.points.windows(2).any(|p| seg_hits_rect(p[0], p[1], &g))
                    })
            });
            fits.then_some(lines)
        };
    let mut chosen = None;
    let shifts: &[f32] = if top_aligned {
        &[0.0, 4.0, 8.0]
    } else {
        &[0.0, 2.0, -2.0, 4.0, -4.0, 6.0, -6.0]
    };
    'search: for shrink in [1.0, 0.93, 0.86, 0.8] {
        for (ll, sl) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
            for &shift in shifts {
                if let Some(lines) = attempt(ll, sl, shrink, shift) {
                    chosen = Some(lines);
                    break 'search;
                }
            }
        }
    }
    let lines = chosen.unwrap_or_else(|| {
        // Shortened to one line each, the full text in the tooltip.
        place.full = Some(
            format!("{} {}", node.label, node.sublabel)
                .trim()
                .to_string(),
        );
        let room = 2.0 * half_room(outline, y + h / 2.0 - 10.0, y + h / 2.0 + 16.0, cx, pad);
        let ls = label_size;
        let ss = Style::NodeSub.min_size(sub_size);
        let mut out = vec![Line::new(
            &shorten(&node.label, Style::NodeLabel, ls, room),
            cx,
            y + h / 2.0 - 1.0,
            Anchor::Middle,
            Style::NodeLabel,
            ls,
        )];
        if !node.sublabel.is_empty() {
            out.push(Line::new(
                &shorten(&node.sublabel, Style::NodeSub, ss, room),
                cx,
                y + h / 2.0 + ss + 1.0,
                Anchor::Middle,
                Style::NodeSub,
                ss,
            ));
        }
        out
    });
    if load_cell {
        let labels = lines.iter().filter(|l| l.style == Style::NodeLabel);
        let label_bottom = labels.map(|l| l.rect().y1).fold(y, f32::max);
        let sub_top = lines
            .iter()
            .filter(|l| l.style == Style::NodeSub)
            .map(|l| l.rect().y0)
            .fold(f32::MAX, f32::min);
        let mid = if sub_top < f32::MAX {
            (label_bottom + sub_top) / 2.0
        } else {
            (label_bottom + y + h) / 2.0
        };
        place.decor = Some([x + 8.0, mid, x + w - 8.0, mid]);
    }
    place.lines = lines;
    place
}

/// Texts a reading's value may show, for the room it reserves.
fn value_samples(r: &Reading) -> Vec<String> {
    let mut out = vec![r.missing_text.clone().unwrap_or_else(|| "—".into())];
    out.extend(r.true_text.clone());
    out.extend(r.false_text.clone());
    let unit = if r.unit.is_empty() {
        String::new()
    } else {
        format!(" {}", r.unit)
    };
    match r.format {
        Format::Number => out.push(format!("-8888.{}{unit}", "8".repeat(r.precision))),
        Format::Integer => out.push(format!("-8888{unit}")),
        Format::Bool => out.extend(["true".to_string(), "false".to_string()]),
        Format::Text => {}
    }
    out
}

/// The widest room a reading's value can use: every text a station status
/// or a text reading may send.
const TEXT_VALUE_ROOM: f32 = 320.0;

fn status_widths(size: f32) -> [(f32, usize); 4] {
    let w = |t: &str| text_width(t, Style::Status, size);
    [
        (w("not heard for 59 min"), 1),
        (w("not heard for"), 2),
        (w("no report"), 2),
        (w("no report"), 1),
    ]
}

impl Layout {
    /// Places every text of the elements visible for `igt`.
    pub(crate) fn new(topology: &Topology, igt: bool, program: bool) -> Self {
        let mut layout = Layout::default();
        let [vx, vy, vw, vh] = topology.view_box;
        let frames: Vec<_> = topology
            .frames
            .iter()
            .filter(|f| visible(f.when, igt))
            .collect();
        let nodes: Vec<&Node> = topology
            .nodes
            .iter()
            .filter(|n| visible(n.when, igt))
            .collect();
        let valves: Vec<&Valve> = topology
            .valves
            .iter()
            .filter(|v| visible(v.when, igt))
            .collect();
        let edges: Vec<&Edge> = topology
            .edges
            .iter()
            .filter(|e| visible(e.when, igt))
            .collect();
        let readings: Vec<&Reading> = topology
            .readings
            .iter()
            .filter(|r| visible(r.when, igt))
            .collect();

        // Shapes and frame borders.
        let mut scene = Scene {
            shapes: Vec::new(),
            strokes: Vec::new(),
            texts: Vec::new(),
            bounds: Rect::new(vx, vy, vx + vw, vy + vh),
        };
        for f in &frames {
            let (x0, y0, x1, y1) = (f.x, f.y, f.x + f.w, f.y + f.h);
            scene.strokes.push(Stroke {
                id: format!("frame:{}", f.id),
                points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]],
                half_width: 0.5,
            });
            if let Some(v) = &f.vehicle {
                scene.shapes.push(Shape {
                    id: format!("vehicle:{}", f.id),
                    points: rounded_rect(v.x, v.y, v.w, v.h, 0.0),
                    stroke: 1.2,
                });
            }
        }
        let mut outlines = BTreeMap::new();
        for n in &nodes {
            let outline = node_outline(n);
            scene.shapes.push(Shape {
                id: format!("node:{}", n.id),
                points: outline.clone(),
                stroke: if n.kind == NodeKind::Bus || n.kind == NodeKind::Junction {
                    0.0
                } else {
                    2.0
                },
            });
            outlines.insert(n.id.clone(), outline);
        }
        for v in &valves {
            let s = VALVE_HALF;
            scene.shapes.push(Shape {
                id: format!("valve:{}", v.id),
                points: rounded_rect(v.x - s, v.y - s, 2.0 * s, 2.0 * s, 0.0),
                stroke: 2.5,
            });
        }

        // Frame labels.
        for f in &frames {
            let size = Style::Frame.size(program);
            let fitted = fit_text(&f.label, Style::Frame, size, f.w - 28.0, 1);
            if fitted.cut {
                layout.frame_full.insert(f.id.clone(), f.label.clone());
            }
            let line = Line::new(
                &fitted.lines[0],
                f.x + 14.0,
                f.y + 20.0,
                Anchor::Start,
                Style::Frame,
                fitted.size,
            );
            scene.add(line.rect(), &format!("frame:{}", f.id));
            layout.frames.insert(f.id.clone(), line);
        }
        // Node text (inside, or at the shape for regulators and buses).
        let edge_strokes: Vec<Stroke> = edges.iter().map(|e| edge_stroke(e, &e.points)).collect();
        for n in &nodes {
            let place = node_text(n, &outlines[&n.id], &edge_strokes, program);
            for l in &place.lines {
                // Text inside its own shape is checked for staying inside.
                if !matches!(n.kind, NodeKind::Regulator | NodeKind::Bus) {
                    continue;
                }
                scene.add(l.rect(), &n.id);
            }
            if let Some([x1, y1, x2, y2]) = place.decor {
                scene.strokes.push(Stroke {
                    id: format!("node:{}:decor", n.id),
                    points: vec![[x1, y1], [x2, y2]],
                    half_width: 1.0,
                });
            }
            layout.nodes.insert(n.id.clone(), place);
        }

        // Readings stay where the topology puts them: the label fits the room
        // to its side, the value gets the free width.
        let value_size = Style::ReadingValue.size(program);
        let label_size = Style::ReadingLabel.size(program);
        let mut reading_rows: Vec<(&Reading, Line, Option<String>, Slot)> = Vec::new();
        for r in &readings {
            let label = Line::new(
                &r.label,
                r.x,
                r.y + 11.0,
                r.anchor,
                Style::ReadingLabel,
                label_size,
            );
            // At least a dash; it grows below.
            let value = Slot {
                x: r.x,
                y: r.y + 30.0,
                anchor: r.anchor,
                style: Style::ReadingValue,
                size: value_size,
                w: text_width("—", Style::ReadingValue, value_size),
                lines: 1,
            };
            reading_rows.push((r, label, None, value));
        }
        // Shapes and frame lines first, then each other: a label too long for
        // its room is shortened; a value grows into the free room.
        let edge_arrows: Vec<Shape> = edges.iter().filter_map(|e| arrow(e, &e.points)).collect();
        {
            let mut probe = Scene {
                shapes: scene
                    .shapes
                    .iter()
                    .chain(edge_arrows.iter())
                    .cloned()
                    .collect(),
                strokes: scene
                    .strokes
                    .iter()
                    .chain(edge_strokes.iter())
                    .cloned()
                    .collect(),
                texts: scene.texts.clone(),
                bounds: scene.bounds,
            };
            for (_, label, _, value) in &reading_rows {
                probe.add(label.rect(), "");
                probe.add(value.rect(), "");
            }
            for i in 0..reading_rows.len() {
                let (r, label, full, value) = &mut reading_rows[i];
                let own_label = label.rect();
                let own_value = value.rect();
                probe
                    .texts
                    .retain(|(t, _)| *t != own_label && *t != own_value);
                // Label: as long as the room allows.
                let fits = |w: f32, probe: &Scene| {
                    let mut l = label.clone();
                    l.w = w;
                    probe.clear(&l.rect(), 0.0)
                };
                if !fits(label.w, &probe) {
                    let mut lo = 0.0_f32;
                    let mut hi = label.w;
                    for _ in 0..12 {
                        let mid = (lo + hi) / 2.0;
                        if fits(mid, &probe) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    let short = shorten(&r.label, Style::ReadingLabel, label_size, lo);
                    *full = Some(r.label.clone());
                    *label = Line::new(
                        &short,
                        r.x,
                        r.y + 11.0,
                        r.anchor,
                        Style::ReadingLabel,
                        label_size,
                    );
                }
                // Value: up to its widest text, as the room allows.
                let want = if r.format == Format::Text || r.value.status.is_some() {
                    TEXT_VALUE_ROOM
                } else {
                    value_samples(r)
                        .iter()
                        .map(|t| {
                            text_width(
                                &format!("{t} ▲ · 59 s ago"),
                                Style::ReadingValue,
                                value_size,
                            )
                        })
                        .fold(value.w, f32::max)
                };
                let grows = |w: f32, probe: &Scene| {
                    let mut v = value.clone();
                    v.w = w;
                    probe.clear(&v.rect(), GAP)
                };
                if grows(want, &probe) {
                    value.w = want;
                } else {
                    let mut lo = value.w;
                    let mut hi = want;
                    for _ in 0..12 {
                        let mid = (lo + hi) / 2.0;
                        if grows(mid, &probe) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    value.w = lo;
                }
                probe.add(label.rect(), "");
                probe.add(value.rect(), "");
            }
        }
        for (r, label, full, value) in reading_rows {
            scene.add(label.rect(), &r.id);
            scene.add(value.rect(), &r.id);
            layout
                .readings
                .insert(r.id.clone(), ReadingPlace { label, full, value });
        }

        // Node status lines: where they would go by default, so links can
        // keep clear of them.
        let status_size = Style::Status.size(program);
        let widths = status_widths(status_size);
        let status_nodes: Vec<&&Node> = nodes.iter().filter(|n| n.status.is_some()).collect();
        let default_status = |n: &Node, (w, lines): (f32, usize)| Slot {
            x: n.x + n.w / 2.0,
            y: n.y + n.h + GAP + 1.5 + ASCENT * status_size,
            anchor: Anchor::Middle,
            style: Style::Status,
            size: status_size,
            w,
            lines,
        };
        // Only where that spot is free of everything but the links.
        let tentative: Vec<Rect> = status_nodes
            .iter()
            .map(|n| default_status(n, widths[2]).rect())
            .filter(|r| scene.clear(r, GAP))
            .collect();

        // Links (and pipes) keep clear of those and of the fixed text: an
        // end leaving a node slides along the node's side.
        let node_by_id: BTreeMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), *n)).collect();
        for e in &edges {
            let mut points = e.points.clone();
            if e.kind != EdgeKind::Pipe && points.len() >= 2 {
                let hw = edge_half_width(e) + GAP;
                let avoid: Vec<Rect> = tentative
                    .iter()
                    .copied()
                    .chain(scene.texts.iter().map(|(r, _)| *r))
                    .collect();
                for start in [true, false] {
                    let node = node_by_id.get(if start {
                        e.from.as_str()
                    } else {
                        e.to.as_str()
                    });
                    if let Some(node) = node {
                        slide_end(&mut points, start, node, &avoid, hw);
                    }
                }
            }
            layout.edges.insert(
                e.id.clone(),
                EdgePlace {
                    points,
                    label: None,
                },
            );
        }
        for e in &edges {
            let points = &layout.edges[&e.id].points;
            scene.strokes.push(edge_stroke(e, points));
            scene.shapes.extend(arrow(e, points));
        }

        // Status lines: nearest free spot, then as much room as it can have there.
        for n in &status_nodes {
            let [_, _, small, smallest] = widths;
            let candidates = status_candidates(n, &[small, smallest], status_size);
            let mut slot = candidates
                .iter()
                .find(|slot| scene.clear(&slot.rect(), GAP))
                .cloned()
                .unwrap_or_else(|| least_bad(&scene, candidates));
            // Grow in place (keeping the side it is on).
            for (w, lines) in [widths[0], widths[1]] {
                let mut bigger = slot.clone();
                bigger.w = bigger.w.max(w);
                bigger.lines = bigger.lines.max(lines);
                if bigger.anchor != Anchor::Middle || bigger.y < n.y {
                    // Above or beside: grow only sideways.
                    bigger.lines = slot.lines;
                }
                if scene.clear(&bigger.rect(), GAP) {
                    slot = bigger;
                    break;
                }
            }
            scene.add(slot.rect(), &n.id);
            if let Some(place) = layout.nodes.get_mut(&n.id) {
                place.status = Some(slot);
            }
        }

        // Valves: name and state together, the actuator letter near the body.
        for v in &valves {
            let place = place_valve(v, &scene, program);
            scene.add(place.actuator.rect(), &v.id);
            for l in &place.label {
                scene.add(l.rect(), &v.id);
            }
            scene.add(place.state.rect(), &v.id);
            layout.valves.insert(v.id.clone(), place);
        }

        // Link labels: beside the link, on its longest free stretch.
        for e in &edges {
            let Some(text) = e.label.as_deref() else {
                continue;
            };
            let points = layout.edges[&e.id].points.clone();
            let size = Style::EdgeLabel.size(program);
            let candidates = edge_label_candidates(&points, text, size, edge_half_width(e));
            let line = candidates
                .iter()
                .find(|l| scene.clear(&l.rect(), GAP))
                .cloned()
                .unwrap_or_else(|| least_bad_line(&scene, &candidates));
            scene.add(line.rect(), &e.id);
            if let Some(place) = layout.edges.get_mut(&e.id) {
                place.label = Some(line);
            }
        }
        layout.shapes = scene.shapes;
        layout.strokes = scene.strokes;
        layout
    }

    /// Every text box, with the shape it is drawn inside.
    pub(crate) fn texts(&self) -> Vec<TextBox> {
        let mut out = Vec::new();
        let mut push = |id: String, text: &str, rect: Rect, inside: Option<String>| {
            out.push(TextBox {
                id,
                text: text.to_string(),
                rect,
                inside,
            })
        };
        for (id, l) in &self.frames {
            push(format!("frame:{id}:label"), &l.text, l.rect(), None);
        }
        for (id, n) in &self.nodes {
            let inside = !self
                .shapes
                .iter()
                .any(|s| s.id == format!("node:{id}") && s.stroke == 0.0);
            for (i, l) in n.lines.iter().enumerate() {
                // Regulator names sit above the circle, bus names above the bar.
                let above = l.rect().y1 <= self.node_top(id);
                push(
                    format!("node:{id}:text{i}"),
                    &l.text,
                    l.rect(),
                    (inside && !above).then(|| format!("node:{id}")),
                );
            }
            if let Some(s) = &n.status {
                push(format!("node:{id}:status"), "(status)", s.rect(), None);
            }
        }
        for (id, v) in &self.valves {
            push(
                format!("valve:{id}:actuator"),
                &v.actuator.text,
                v.actuator.rect(),
                None,
            );
            for (i, l) in v.label.iter().enumerate() {
                push(format!("valve:{id}:label{i}"), &l.text, l.rect(), None);
            }
            push(format!("valve:{id}:state"), "(state)", v.state.rect(), None);
        }
        for (id, r) in &self.readings {
            push(
                format!("reading:{id}:label"),
                &r.label.text,
                r.label.rect(),
                None,
            );
            push(
                format!("reading:{id}:value"),
                "(value)",
                r.value.rect(),
                None,
            );
        }
        for (id, e) in &self.edges {
            if let Some(l) = &e.label {
                push(format!("edge:{id}:label"), &l.text, l.rect(), None);
            }
        }
        out
    }

    fn node_top(&self, id: &str) -> f32 {
        self.shapes
            .iter()
            .find(|s| s.id == format!("node:{id}"))
            .map(|s| s.points.iter().map(|p| p[1]).fold(f32::MAX, f32::min))
            .unwrap_or(f32::MIN)
    }

    #[cfg(test)]
    /// The model the overlap check reads.
    pub(crate) fn model(&self, topology: &Topology, igt: bool, program: bool) -> Model {
        Model {
            id: topology.id.clone(),
            igt,
            program,
            view_box: self.content_box(topology, igt),
            texts: self.texts(),
            shapes: self.shapes.clone(),
            lines: self.strokes.clone(),
        }
    }

    /// The part of the view box drawn: every shape, line and text, padded.
    pub(crate) fn content_box(&self, topology: &Topology, igt: bool) -> [f32; 4] {
        let [vx, vy, vw, vh] = super::render::content_box(topology, igt);
        let (mut x0, mut y0, mut x1, mut y1) = (vx, vy, vx + vw, vy + vh);
        let [tx, ty, tw, th] = topology.view_box;
        for t in self.texts() {
            x0 = x0.min(t.rect.x0 - 8.0);
            y0 = y0.min(t.rect.y0 - 8.0);
            x1 = x1.max(t.rect.x1 + 8.0);
            y1 = y1.max(t.rect.y1 + 8.0);
        }
        let (x0, y0) = (x0.max(tx), y0.max(ty));
        let (x1, y1) = (x1.min(tx + tw), y1.min(ty + th));
        [x0, y0, x1 - x0, y1 - y0]
    }

    #[cfg(test)]
    /// Every text that meets a line, a shape or another text (beyond
    /// `tolerance`), or leaves the shape it is drawn inside.
    pub(crate) fn conflicts(&self, tolerance: f32) -> Vec<String> {
        conflicts(&self.texts(), &self.shapes, &self.strokes, tolerance)
    }
}

#[cfg(test)]
/// The overlap rules (the same as `tests/lib/diagram-overlap.mjs`).
pub(crate) fn conflicts(
    texts: &[TextBox],
    shapes: &[Shape],
    lines: &[Stroke],
    tolerance: f32,
) -> Vec<String> {
    let mut out = Vec::new();
    let shrunk: Vec<Rect> = texts.iter().map(|t| t.rect.grow(-tolerance)).collect();
    for (i, t) in texts.iter().enumerate() {
        let r = shrunk[i];
        if !r.valid() {
            continue;
        }
        for (j, u) in texts.iter().enumerate().skip(i + 1) {
            if r.hits(&shrunk[j]) {
                out.push(format!(
                    "text {} \"{}\" overlaps text {} \"{}\"",
                    t.id, t.text, u.id, u.text
                ));
            }
        }
        for s in shapes {
            if t.inside.as_deref() == Some(s.id.as_str()) {
                if !rect_inside_poly(&r.grow(s.stroke / 2.0), &s.points) {
                    out.push(format!(
                        "text {} \"{}\" leaves its shape {}",
                        t.id, t.text, s.id
                    ));
                }
            } else if rect_hits_poly(&r.grow(s.stroke / 2.0), &s.points) {
                out.push(format!(
                    "text {} \"{}\" overlaps shape {}",
                    t.id, t.text, s.id
                ));
            }
        }
        for l in lines {
            let g = r.grow(l.half_width);
            if l.points.windows(2).any(|p| seg_hits_rect(p[0], p[1], &g)) {
                out.push(format!(
                    "text {} \"{}\" overlaps line {}",
                    t.id, t.text, l.id
                ));
            }
        }
    }
    out
}

fn edge_stroke(e: &Edge, points: &[P]) -> Stroke {
    Stroke {
        id: format!("edge:{}", e.id),
        points: points.to_vec(),
        half_width: edge_half_width(e),
    }
}

/// A pipe's arrow head (`#pid-arrow`: 4 stroke widths, tip 0.8 past the end).
fn arrow(e: &Edge, points: &[P]) -> Option<Shape> {
    if e.kind != EdgeKind::Pipe || points.len() < 2 {
        return None;
    }
    let (a, b) = (points[points.len() - 2], points[points.len() - 1]);
    let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    if len < 0.01 {
        return None;
    }
    let (dx, dy) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
    let size = 4.0 * 2.0 * edge_half_width(e);
    let tip = [b[0] + dx * size * 0.2, b[1] + dy * size * 0.2];
    let base = [b[0] - dx * size * 0.8, b[1] - dy * size * 0.8];
    let (nx, ny) = (-dy * size / 2.0, dx * size / 2.0);
    Some(Shape {
        id: format!("edge:{}:arrow", e.id),
        points: vec![
            tip,
            [base[0] + nx, base[1] + ny],
            [base[0] - nx, base[1] - ny],
        ],
        stroke: 0.0,
    })
}

/// Moves a link's end segment along its node's side until it keeps `hw`
/// clear of every box in `avoid`; the bend after it moves with it.
fn slide_end(points: &mut [P], start: bool, node: &Node, avoid: &[Rect], hw: f32) {
    let n = points.len();
    let (i0, i1) = if start { (0, 1) } else { (n - 1, n - 2) };
    let (a, b) = (points[i0], points[i1]);
    let vertical = (a[0] - b[0]).abs() < 0.01;
    let horizontal = (a[1] - b[1]).abs() < 0.01;
    if !(vertical || horizontal) {
        return;
    }
    let hits = |pts: &[P]| {
        pts.windows(2)
            .any(|s| avoid.iter().any(|r| seg_hits_rect(s[0], s[1], &r.grow(hw))))
    };
    // Only the end segment and the one after it change.
    let local = |pts: &[P]| -> Vec<P> {
        let lo = if start { 0 } else { n.saturating_sub(3) };
        pts[lo..(lo + 3).min(n)].to_vec()
    };
    if !hits(&local(points)) {
        return;
    }
    let (lo, hi, at) = if vertical {
        (node.x + 8.0, node.x + node.w - 8.0, a[0])
    } else {
        (node.y + 8.0, node.y + node.h - 8.0, a[1])
    };
    // The far end of a two-point link is on another node: it must stay on it.
    let other = (n == 2).then(|| points[i1]);
    for d in sweep(node.w.max(node.h), 2.0).into_iter().skip(1) {
        let c = at + d;
        if c < lo || c > hi {
            continue;
        }
        let mut trial = points.to_vec();
        for i in [i0, i1] {
            if vertical {
                trial[i][0] = c;
            } else {
                trial[i][1] = c;
            }
        }
        if other.is_some() {
            // A straight link between two nodes: leave it (moving it would
            // move its other end off the far node's side in general).
            return;
        }
        if !hits(&local(&trial)) {
            points.copy_from_slice(&trial);
            return;
        }
    }
}

/// Where a status line may go, nearest first, each spot with every room
/// option in turn: below the node, above it, beside it, then below or above
/// but slid past its edges.
fn status_candidates(n: &Node, options: &[(f32, usize)], size: f32) -> Vec<Slot> {
    let mut out = Vec::new();
    let cx = n.x + n.w / 2.0;
    let step = line_step(size);
    let slot = |x: f32, y: f32, anchor: Anchor, (w, lines): (f32, usize)| Slot {
        x,
        y,
        anchor,
        style: Style::Status,
        size,
        w,
        lines,
    };
    // Clear of the node's stroke by the gap.
    let clear = GAP + 1.5;
    let below = n.y + n.h + clear + ASCENT * size;
    let above = |lines: usize| n.y - clear - DESCENT * size - step * (lines - 1) as f32;
    let height = |lines: usize| step * (lines - 1) as f32 + (ASCENT + DESCENT) * size;
    let under = |w: f32| (n.w / 2.0 - w / 2.0).max(0.0);
    let reach = |w: f32| n.w / 2.0 + w / 2.0;
    for &o in options {
        for dy in [0.0, 3.0, 6.0] {
            for dx in sweep(under(o.0), 3.0) {
                out.push(slot(cx + dx, below + dy, Anchor::Middle, o));
            }
        }
    }
    for &o in options {
        for dx in sweep(under(o.0), 3.0) {
            out.push(slot(cx + dx, above(o.1), Anchor::Middle, o));
        }
    }
    for &o in options {
        let mid = n.y + n.h / 2.0 - height(o.1) / 2.0 + ASCENT * size;
        for dy in sweep(n.h / 2.0 + height(o.1), 3.0) {
            out.push(slot(n.x + n.w + clear + 1.0, mid + dy, Anchor::Start, o));
            out.push(slot(n.x - clear - 1.0, mid + dy, Anchor::End, o));
        }
    }
    for &o in options {
        for dx in sweep(reach(o.0), 3.0) {
            out.push(slot(cx + dx, below, Anchor::Middle, o));
            out.push(slot(cx + dx, above(o.1), Anchor::Middle, o));
        }
    }
    out
}

fn overlap_score(scene: &Scene, r: &Rect) -> usize {
    let mut n = scene.texts.iter().filter(|(t, _)| t.hits(r)).count();
    n += scene
        .strokes
        .iter()
        .filter(|s| {
            let g = r.grow(s.half_width);
            s.points.windows(2).any(|p| seg_hits_rect(p[0], p[1], &g))
        })
        .count();
    n += scene
        .shapes
        .iter()
        .filter(|s| rect_hits_poly(&r.grow(s.stroke / 2.0), &s.points))
        .count();
    n + usize::from(!r.inside(&scene.bounds))
}

fn least_bad(scene: &Scene, candidates: Vec<Slot>) -> Slot {
    candidates
        .into_iter()
        .enumerate()
        .min_by_key(|(i, s)| (overlap_score(scene, &s.rect()), *i))
        .map(|(_, s)| s)
        .expect("candidates")
}

fn least_bad_line(scene: &Scene, candidates: &[Line]) -> Line {
    candidates
        .iter()
        .enumerate()
        .min_by_key(|(i, l)| (overlap_score(scene, &l.rect()), *i))
        .map(|(_, l)| l.clone())
        .expect("candidates")
}

/// State texts a valve shows, for the room it reserves (`render::valve_state_text`).
fn state_widths(v: &Valve, size: f32) -> Vec<f32> {
    let w = |t: &str| text_width(t, Style::ValveState, size);
    if v.kind == ValveKind::Manual {
        return vec![w("not monitored")];
    }
    let open = v.open_text.clone().unwrap_or_else(|| "OPEN".into());
    let closed = v.closed_text.clone().unwrap_or_else(|| "CLOSED".into());
    let common = w(&open).max(w(&closed)).max(w("unknown"));
    let pending = common
        .max(w(&format!("→ {open} (pending)")))
        .max(w(&format!("→ {closed} (pending)")));
    let stale = pending.max(w(&format!("stale 59 s (was {})", closed.to_lowercase())));
    vec![stale, pending, common]
}

fn actuator_letter(v: &Valve) -> &'static str {
    match v.kind {
        ValveKind::Solenoid => "S",
        ValveKind::Servo => "M",
        ValveKind::Qd => "QD",
        ValveKind::Manual => "H",
    }
}

/// The valve's name and state as a block, and its actuator letter, at the
/// nearest free spot.
fn place_valve(v: &Valve, scene: &Scene, program: bool) -> ValvePlace {
    let s = VALVE_HALF;
    let (x, y) = (v.x, v.y);
    let label_size = Style::ValveLabel.size(program);
    let state_size = Style::ValveState.size(program);
    let act_size = Style::Actuator.size(program);
    let letter = actuator_letter(v);
    let label_variants: Vec<Vec<String>> = {
        let mut out = vec![vec![v.label.clone()]];
        if let Some(w) = wrap(
            &v.label,
            Style::ValveLabel,
            label_size,
            text_width(&v.label, Style::ValveLabel, label_size) * 0.65,
            2,
        ) && w.len() == 2
        {
            out.push(w);
        }
        out
    };
    // A block: label lines then the state line, first baseline at `b`.
    let block = |labels: &[String], w_state: f32, bx: f32, b: f32, anchor: Anchor| {
        let mut lines = Vec::new();
        let mut at = b;
        for (i, t) in labels.iter().enumerate() {
            if i > 0 {
                at += line_step(label_size);
            }
            lines.push(Line::new(t, bx, at, anchor, Style::ValveLabel, label_size));
        }
        let state = Slot {
            x: bx,
            y: at + 14.0,
            anchor,
            style: Style::ValveState,
            size: state_size,
            w: w_state,
            lines: 1,
        };
        (lines, state)
    };
    let block_height = |labels: usize| {
        ASCENT * label_size
            + line_step(label_size) * (labels - 1) as f32
            + 14.0
            + DESCENT * state_size
    };
    let actuator_spots = |lines: &[Line]| -> Vec<Line> {
        let first = lines[0].rect();
        let mk = |ax: f32, ay: f32, anchor: Anchor| {
            Line::new(letter, ax, ay, anchor, Style::Actuator, act_size)
        };
        let mut out = Vec::new();
        // Clear of the body's stroke by the gap.
        let clear = 2.5 / 2.0 + GAP + 0.5;
        let above = y - s - clear - DESCENT * act_size;
        let below = y + s + clear + ASCENT * act_size;
        for dx in [0.0, -8.0, 8.0, -16.0, 16.0] {
            out.push(mk(x + dx, above, Anchor::Middle));
        }
        out.push(mk(first.x0 - 4.0, lines[0].y, Anchor::End));
        out.push(mk(first.x1 + 4.0, lines[0].y, Anchor::Start));
        out.push(mk(x, below, Anchor::Middle));
        out.push(mk(x - s - clear, y + 4.0, Anchor::End));
        out.push(mk(x + s + clear, y + 4.0, Anchor::Start));
        out.push(mk(x - s - clear, above + 4.0, Anchor::End));
        out.push(mk(x + s + clear, above + 4.0, Anchor::Start));
        out.push(mk(x - s - clear, below - 4.0, Anchor::End));
        out.push(mk(x + s + clear, below - 4.0, Anchor::Start));
        out
    };
    let try_block = |lines: &[Line], state: &Slot| -> Option<Line> {
        let mut rects: Vec<Rect> = lines.iter().map(Line::rect).collect();
        rects.push(state.rect());
        if !scene.all_clear(&rects, GAP) {
            return None;
        }
        actuator_spots(lines).into_iter().find(|a| {
            let r = a.rect();
            scene.clear(&r, GAP) && rects.iter().all(|o| !o.grow(GAP).hits(&r))
        })
    };
    let positions = |labels: &[String], w_state: f32, reach: f32| {
        let n = labels.len();
        let h = block_height(n);
        let below = y + s + 6.0 + ASCENT * label_size;
        let above = y - s - 6.0 - h + ASCENT * label_size;
        let side = y - h / 2.0 + ASCENT * label_size;
        let mut out = Vec::new();
        for dy in [0.0, 4.0, 8.0] {
            for dx in sweep(reach, 4.0) {
                out.push(block(labels, w_state, x + dx, below + dy, Anchor::Middle));
            }
        }
        for dx in sweep(reach, 4.0) {
            out.push(block(labels, w_state, x + dx, above, Anchor::Middle));
        }
        for dy in sweep(reach / 2.0, 4.0) {
            out.push(block(
                labels,
                w_state,
                x + s + 6.0,
                side + dy,
                Anchor::Start,
            ));
            out.push(block(labels, w_state, x - s - 6.0, side + dy, Anchor::End));
        }
        out
    };
    let widths = state_widths(v, state_size);
    for reach in [16.0, 64.0] {
        for labels in &label_variants {
            for w in &widths {
                for (lines, state) in positions(labels, *w, reach) {
                    if let Some(actuator) = try_block(&lines, &state) {
                        return ValvePlace {
                            actuator,
                            label: lines,
                            state,
                        };
                    }
                }
            }
        }
    }
    // Nothing free: the default spot (the overlap check reports it).
    let (label, state) = block(
        &label_variants[0],
        *widths.last().unwrap_or(&40.0),
        x,
        y + s + 6.0 + ASCENT * label_size,
        Anchor::Middle,
    );
    ValvePlace {
        actuator: Line::new(
            letter,
            x,
            y - s - 5.0,
            Anchor::Middle,
            Style::Actuator,
            act_size,
        ),
        label,
        state,
    }
}

/// Spots beside a link for its label: on each stretch, longest first, at
/// the middle then towards the ends, on either side.
fn edge_label_candidates(points: &[P], text: &str, size: f32, hw: f32) -> Vec<Line> {
    let mut segments: Vec<(P, P)> = points.windows(2).map(|s| (s[0], s[1])).collect();
    let len = |s: &(P, P)| (s.1[0] - s.0[0]).abs() + (s.1[1] - s.0[1]).abs();
    segments.sort_by(|a, b| len(b).total_cmp(&len(a)));
    let mut out = Vec::new();
    let off = hw + GAP + 2.0;
    for (a, b) in segments {
        let horizontal = (a[1] - b[1]).abs() <= (a[0] - b[0]).abs();
        for t in [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8, 0.1, 0.9] {
            let px = a[0] + (b[0] - a[0]) * t;
            let py = a[1] + (b[1] - a[1]) * t;
            if horizontal {
                out.push(Line::new(
                    text,
                    px,
                    py - off - DESCENT * size,
                    Anchor::Middle,
                    Style::EdgeLabel,
                    size,
                ));
                out.push(Line::new(
                    text,
                    px,
                    py + off + ASCENT * size,
                    Anchor::Middle,
                    Style::EdgeLabel,
                    size,
                ));
            } else {
                let by = py + (ASCENT - DESCENT) * size / 2.0;
                out.push(Line::new(
                    text,
                    px + off,
                    by,
                    Anchor::Start,
                    Style::EdgeLabel,
                    size,
                ));
                out.push(Line::new(
                    text,
                    px - off,
                    by,
                    Anchor::End,
                    Style::EdgeLabel,
                    size,
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;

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

mod candidates;
mod geom;
mod text;
use candidates::*;
use geom::*;
use text::*;
pub(crate) use text::{Line, Slot, fit};

type P = [f32; 2];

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

#[cfg(test)]
mod tests;

//! Where movable text may go and how a link end moves: status, valve and
//! link-label candidates, nearest first, and the link and arrow strokes.
use super::*;

pub(super) fn edge_stroke(e: &Edge, points: &[P]) -> Stroke {
    Stroke {
        id: format!("edge:{}", e.id),
        points: points.to_vec(),
        half_width: edge_half_width(e),
    }
}

/// A pipe's arrow head (`#pid-arrow`: 4 stroke widths, tip 0.8 past the end).
pub(super) fn arrow(e: &Edge, points: &[P]) -> Option<Shape> {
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
pub(super) fn slide_end(points: &mut [P], start: bool, node: &Node, avoid: &[Rect], hw: f32) {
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
pub(super) fn status_candidates(n: &Node, options: &[(f32, usize)], size: f32) -> Vec<Slot> {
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

pub(super) fn overlap_score(scene: &Scene, r: &Rect) -> usize {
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

pub(super) fn least_bad(scene: &Scene, candidates: Vec<Slot>) -> Slot {
    candidates
        .into_iter()
        .enumerate()
        .min_by_key(|(i, s)| (overlap_score(scene, &s.rect()), *i))
        .map(|(_, s)| s)
        .expect("candidates")
}

pub(super) fn least_bad_line(scene: &Scene, candidates: &[Line]) -> Line {
    candidates
        .iter()
        .enumerate()
        .min_by_key(|(i, l)| (overlap_score(scene, &l.rect()), *i))
        .map(|(_, l)| l.clone())
        .expect("candidates")
}

/// State texts a valve shows, for the room it reserves (`render::valve_state_text`).
pub(super) fn state_widths(v: &Valve, size: f32) -> Vec<f32> {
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

pub(super) fn actuator_letter(v: &Valve) -> &'static str {
    match v.kind {
        ValveKind::Solenoid => "S",
        ValveKind::Servo => "M",
        ValveKind::Qd => "QD",
        ValveKind::Manual => "H",
    }
}

/// The valve's name and state as a block, and its actuator letter, at the
/// nearest free spot.
pub(super) fn place_valve(v: &Valve, scene: &Scene, program: bool) -> ValvePlace {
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
pub(super) fn edge_label_candidates(points: &[P], text: &str, size: f32, hw: f32) -> Vec<Line> {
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

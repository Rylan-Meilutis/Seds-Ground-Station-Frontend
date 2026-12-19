//! A flat list of rectangles lets each visible pane keep the same DOM identity
//! when its sibling is split or removed. Dimensions are in local font units.
use super::View;
use super::model::{Axis, Node};
use std::collections::BTreeMap;

pub(super) const GUTTER: f64 = 0.85;

#[derive(Clone, Copy, Default)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// The measured rectangle belongs to the canvas. An individual pane can
    /// have a different text size without moving its neighbours or dividers.
    pub(super) fn css(self, width: f64, height: f64) -> String {
        let horizontal = 100. / width;
        let vertical = 100. / height;
        format!(
            "left:{}%;top:{}%;width:{}%;height:{}%",
            self.x * horizontal,
            self.y * vertical,
            self.w * horizontal,
            self.h * vertical
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Divider {
    pub first_pane: u64,
    pub id: u64,
    pub axis: Axis,
    pub rect: Rect,
    pub start: f64,
    pub span: f64,
    pub percent: u8,
    pub min: u8,
    pub max: u8,
}

pub(super) fn minimum(node: &Node, terrain_heights: &BTreeMap<u64, f64>) -> (f64, f64) {
    match node {
        Node::Pane {
            id,
            view: View::Flight,
        } => (
            15.,
            terrain_heights
                .get(id)
                .copied()
                .unwrap_or_default()
                .max(10.),
        ),
        Node::Pane { .. } => (15., 10.),
        Node::Split {
            axis,
            first,
            second,
            ..
        } => {
            let (a, b) = minimum(first, terrain_heights);
            let (c, d) = minimum(second, terrain_heights);
            match axis {
                Axis::Across => (a + c + GUTTER, b.max(d)),
                Axis::Down => (a.max(c), b + d + GUTTER),
            }
        }
    }
}

pub(super) fn place(
    node: &Node,
    terrain_heights: &BTreeMap<u64, f64>,
    rect: Rect,
    leaves: &mut Vec<(u64, Rect)>,
    bars: &mut Vec<Divider>,
) {
    let Node::Split {
        id,
        axis,
        percent,
        first,
        second,
    } = node
    else {
        leaves.push((node.id(), rect));
        return;
    };
    let across = *axis == Axis::Across;
    let span = if across { rect.w } else { rect.h } - GUTTER;
    let dim = |n: &Node| {
        let (w, h) = minimum(n, terrain_heights);
        if across { w } else { h }
    };
    let a = dim(first);
    let b = dim(second);
    let actual =
        (f64::from(*percent) * span / 100.).clamp(a.min(span), (span - b).max(a.min(span)));
    let applied = (actual / span * 100.).round() as u8;
    let min = ((a / span * 100.).ceil() as u8).clamp(5, 95).min(applied);
    let max = (((span - b) / span * 100.).floor() as u8)
        .clamp(5, 95)
        .max(applied);
    let (first_rect, second_rect, handle) = if across {
        (
            Rect { w: actual, ..rect },
            Rect {
                x: rect.x + actual + GUTTER,
                w: span - actual,
                ..rect
            },
            Rect {
                x: rect.x + actual,
                w: GUTTER,
                ..rect
            },
        )
    } else {
        (
            Rect { h: actual, ..rect },
            Rect {
                y: rect.y + actual + GUTTER,
                h: span - actual,
                ..rect
            },
            Rect {
                y: rect.y + actual,
                h: GUTTER,
                ..rect
            },
        )
    };
    let mut primary = first.as_ref();
    while let Node::Split { first, .. } = primary {
        primary = first;
    }
    bars.push(Divider {
        first_pane: primary.id(),
        id: *id,
        axis: *axis,
        rect: handle,
        start: if across { rect.x } else { rect.y },
        span,
        percent: applied,
        min,
        max,
    });
    place(first, terrain_heights, first_rect, leaves, bars);
    place(second, terrain_heights, second_rect, leaves, bars);
}

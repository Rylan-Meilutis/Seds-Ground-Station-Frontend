//! Subset caches, anchored ranges, curve segments and series colours.
use super::*;

#[derive(Clone)]
pub(super) struct CachedSubset {
    pub(super) chunks: ChartChunkList,
    pub(super) y_min: f32,
    pub(super) y_max: f32,
    pub(super) span_min: f32,
}

#[derive(Clone)]
pub(super) struct CachedSubsetPerSeries {
    pub(super) chunks: ChartChunkList,
    pub(super) series_scales: SeriesScaleList,
    pub(super) span_min: f32,
}

#[derive(Clone, Eq, PartialEq, Hash)]
pub(super) struct SubsetCacheKey {
    pub(super) channels: Vec<usize>,
    pub(super) width_px: u32,
    pub(super) height_px: u32,
    pub(super) grid_left_px: u32,
    pub(super) grid_right_pad_px: u32,
    pub(super) grid_top_px: u32,
    pub(super) grid_bottom_pad_px: u32,
}

impl SubsetCacheKey {
    pub(super) fn new(channels: &[usize], width: f32, height: f32) -> Self {
        Self::new_with_grid(
            channels,
            width,
            height,
            CHART_GRID_LEFT as f32,
            CHART_GRID_RIGHT_PAD as f32,
            CHART_GRID_TOP as f32,
            CHART_GRID_BOTTOM_PAD as f32,
        )
    }

    pub(super) fn new_with_grid(
        channels: &[usize],
        width: f32,
        height: f32,
        grid_left: f32,
        grid_right_pad: f32,
        grid_top: f32,
        grid_bottom_pad: f32,
    ) -> Self {
        Self {
            channels: channels.to_vec(),
            width_px: width.max(0.0).round() as u32,
            height_px: height.max(0.0).round() as u32,
            grid_left_px: grid_left.max(0.0).round() as u32,
            grid_right_pad_px: grid_right_pad.max(0.0).round() as u32,
            grid_top_px: grid_top.max(0.0).round() as u32,
            grid_bottom_pad_px: grid_bottom_pad.max(0.0).round() as u32,
        }
    }
}

pub(crate) fn zero_anchor_ratio(min: f32, max: f32) -> f32 {
    let neg = (-min).max(0.0);
    let pos = max.max(0.0);
    let total = neg + pos;
    if total <= 1e-6 {
        0.5
    } else {
        (neg / total).clamp(0.0, 1.0)
    }
}

pub(crate) fn anchored_series_range(min: f32, max: f32, zero_ratio: f32) -> (f32, f32) {
    let neg_needed = (-min).max(0.0);
    let pos_needed = max.max(0.0);
    let ratio = zero_ratio.clamp(0.05, 0.95);
    let span_from_neg = if ratio > 1e-6 {
        neg_needed / ratio
    } else {
        0.0
    };
    let span_from_pos = if (1.0 - ratio) > 1e-6 {
        pos_needed / (1.0 - ratio)
    } else {
        0.0
    };
    let mut span = span_from_neg.max(span_from_pos).max(1.0);
    if !span.is_finite() {
        span = 1.0;
    }
    let padded_span = span * 1.06_f32;
    (-padded_span * ratio, padded_span * (1.0 - ratio))
}

pub(crate) fn push_curve_point_with_delta(
    points: &mut Vec<(f32, f32)>,
    x: f32,
    y: f32,
    min_delta_px: f32,
) {
    if let Some((px, py)) = points.last().copied()
        && (px - x).abs() < min_delta_px
        && (py - y).abs() < min_delta_px
    {
        return;
    }
    points.push((x, y));
}

pub(crate) fn flush_curve_segment_with_limit(
    path: &mut String,
    points: &[(f32, f32)],
    smooth: bool,
    max_smoothing_points: usize,
) {
    if points.is_empty() {
        return;
    }

    let (x0, y0) = points[0];
    path.push_str(&format!("M {:.2} {:.2} ", x0, y0));

    if points.len() == 1 {
        // The canvas path renderer will not visibly stroke a lone move command.
        // Emit a tiny horizontal segment so single-sample charts still show up.
        path.push_str(&format!("L {:.2} {:.2} ", x0 + 0.75, y0));
        return;
    }

    if points.len() == 2 || !smooth || points.len() > max_smoothing_points {
        for &(x, y) in &points[1..] {
            path.push_str(&format!("L {:.2} {:.2} ", x, y));
        }
        return;
    }

    for i in 1..(points.len() - 1) {
        let (cx, cy) = points[i];
        let (nx, ny) = points[i + 1];
        let mx = (cx + nx) * 0.5;
        let my = (cy + ny) * 0.5;
        path.push_str(&format!("Q {:.2} {:.2} {:.2} {:.2} ", cx, cy, mx, my));
    }

    let (xl, yl) = points[points.len() - 1];
    path.push_str(&format!("L {:.2} {:.2} ", xl, yl));
}

// ============================================================
// Labels / colors
// ============================================================

pub fn series_color(i: usize) -> &'static str {
    [
        "#f97316", "#22d3ee", "#a3e635", "#f43f5e", "#8b5cf6", "#e879f9", "#10b981", "#fbbf24",
    ]
    .get(i)
    .copied()
    .unwrap_or("#9ca3af")
}

#[component]
pub fn SeriesSwatch(index: usize) -> Element {
    let color = series_color(index);
    rsx! {
        svg { width:"26", height:"8", view_box:"0 0 26 8",
            line {
                x1:"1",
                y1:"4",
                x2:"25",
                y2:"4",
                stroke:"rgba(15, 23, 42, 0.9)",
                stroke_width:"3.4",
                stroke_linecap:"round"
            }
            line {
                x1:"1",
                y1:"4",
                x2:"25",
                y2:"4",
                stroke:"rgba(248, 250, 252, 0.78)",
                stroke_width:"2.45",
                stroke_linecap:"round"
            }
            line {
                x1:"1",
                y1:"4",
                x2:"25",
                y2:"4",
                stroke:"{color}",
                stroke_width:"1.8",
                stroke_linecap:"round"
            }
        }
    }
}

//! How the live apogee converged (GroundStation26
//! `flight_review::accuracy::ApogeeConvergence`): every in-flight update's
//! predicted apogee and its 90 % band against the actual apogee, the error at
//! the flight's milestones, from when it stayed within 5 % and 1 %, and how
//! often the band held the actual. The station computes every value; this
//! view draws them as sent.
use super::layout::ThemeConfig;
use super::motor_prediction_view::value_text;
use crate::telemetry_dashboard::review_details;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ConvergencePoint {
    pub seq: u64,
    pub t_s: f64,
    pub apogee_m: f64,
    pub low_m: f64,
    pub high_m: f64,
    pub basis: String,
    pub error_m: Option<f64>,
    pub error_pct: Option<f64>,
    pub band_held: Option<bool>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ConvergenceMark {
    pub id: String,
    pub label: String,
    pub t_s: f64,
    pub apogee_m: f64,
    pub low_m: f64,
    pub high_m: f64,
    pub error_m: Option<f64>,
    pub error_pct: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ApogeeConvergence {
    pub title: String,
    pub unit: String,
    pub x_label: String,
    pub confidence: f64,
    pub points: Vec<ConvergencePoint>,
    pub actual: Option<f64>,
    pub actual_label: String,
    pub marks: Vec<ConvergenceMark>,
    pub within_5pct_from_s: Option<f64>,
    pub within_1pct_from_s: Option<f64>,
    pub band_held_share: Option<f64>,
    pub updates: usize,
}

/// The chart in SVG units: the band as one polygon, the prediction as a
/// line, the actual as a level, and the y range.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ConvergenceGeometry {
    pub band: String,
    pub line: String,
    pub actual_y: Option<f64>,
    pub y: (f64, f64),
    pub x: (f64, f64),
}

pub(crate) fn convergence_geometry(c: &ApogeeConvergence, w: f64, h: f64) -> ConvergenceGeometry {
    let pts: Vec<&ConvergencePoint> = c
        .points
        .iter()
        .filter(|p| p.apogee_m.is_finite() && p.low_m.is_finite() && p.high_m.is_finite())
        .collect();
    // The y range: the predictions and the actual, the band clipped to twice
    // that so one wide early band does not flatten the convergence.
    let core = pts.iter().map(|p| p.apogee_m).chain(c.actual);
    let (mut y0, mut y1) = core.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if y0 > y1 {
        (y0, y1) = (0.0, 1.0);
    }
    let span = (y1 - y0).max(20.0);
    let lo = pts
        .iter()
        .map(|p| p.low_m)
        .fold(y0, f64::min)
        .max(y0 - span);
    let hi = pts
        .iter()
        .map(|p| p.high_m)
        .fold(y1, f64::max)
        .min(y1 + span);
    let pad = ((hi - lo) * 0.05).max(5.0);
    let (y0, y1) = (lo - pad, hi + pad);
    let x0 = pts.first().map_or(0.0, |p| p.t_s);
    let x1 = pts.last().map_or(1.0, |p| p.t_s).max(x0 + 1.0);
    let xy = |t: f64, v: f64| {
        let v = v.clamp(y0, y1);
        ((t - x0) / (x1 - x0) * w, h - (v - y0) / (y1 - y0) * h)
    };
    let fmt = |(x, y): (f64, f64)| format!("{x:.1},{y:.1}");
    let upper = pts.iter().map(|p| fmt(xy(p.t_s, p.high_m)));
    let lower = pts.iter().rev().map(|p| fmt(xy(p.t_s, p.low_m)));
    ConvergenceGeometry {
        band: upper.chain(lower).collect::<Vec<_>>().join(" "),
        line: pts
            .iter()
            .map(|p| fmt(xy(p.t_s, p.apogee_m)))
            .collect::<Vec<_>>()
            .join(" "),
        actual_y: c.actual.map(|a| xy(x0, a).1),
        y: (y0, y1),
        x: (x0, x1),
    }
}

fn pct(v: Option<f64>) -> String {
    v.map(|p| {
        format!(
            "{} %",
            crate::telemetry_dashboard::number_text::signed(p, 1)
        )
    })
    .unwrap_or_default()
}

/// The milestones and the summary as label/value rows.
pub(crate) fn convergence_rows(c: &ApogeeConvergence) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for m in &c.marks {
        let mut v = format!(
            "{} ({}–{}) at {} s",
            value_text(Some(m.apogee_m), &c.unit),
            crate::telemetry_dashboard::number_text::grouped(m.low_m, 0),
            value_text(Some(m.high_m), &c.unit),
            crate::telemetry_dashboard::number_text::signed(m.t_s, 1)
        );
        if let Some(e) = m.error_m {
            v.push_str(&format!(
                ", error {} ({})",
                value_text(Some(e), &c.unit),
                pct(m.error_pct)
            ));
        }
        rows.push((m.label.clone(), v));
    }
    for (label, at) in [
        ("Within 5 % from", c.within_5pct_from_s),
        ("Within 1 % from", c.within_1pct_from_s),
    ] {
        if let Some(t) = at {
            rows.push((
                label.to_owned(),
                format!(
                    "{} s",
                    crate::telemetry_dashboard::number_text::signed(t, 1)
                ),
            ));
        }
    }
    if let Some(s) = c.band_held_share {
        rows.push((
            format!("{:.0} % band held the actual", c.confidence * 100.0),
            format!("{:.0} % of {} updates", s * 100.0, c.updates),
        ));
    }
    rows
}

#[component]
pub(crate) fn ApogeeConvergenceView(convergence: ApogeeConvergence, theme: ThemeConfig) -> Element {
    let c = convergence;
    if c.points.is_empty() {
        return rsx! {};
    }
    let (w, h) = (600.0, 200.0);
    let g = convergence_geometry(&c, w, h);
    let rows = convergence_rows(&c);
    rsx! {
        figure { "data-apogee-convergence": "{c.points.len()}", style: "margin:0;display:grid;gap:4px;min-width:0;",
            figcaption { style: "font-weight:700;font-size:13px;", "{c.title}" }
            svg { view_box: "-8 -8 {w + 16.0} {h + 30.0}", width: "100%", role: "img",
                "aria-label": "{c.title}, {c.updates} updates",
                style: "display:block;width:100%;min-width:0;background:{theme.panel_background};",
                line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                polygon { "data-convergence-band": "", points: "{g.band}", fill: "{theme.success_text}", fill_opacity: "0.18", stroke: "none" }
                if let Some(y) = g.actual_y {
                    line { "data-convergence-actual": "", x1: "0", y1: "{y:.1}", x2: "{w}", y2: "{y:.1}", stroke: "{theme.text_primary}", stroke_width: "1.5", stroke_dasharray: "6 4" }
                }
                polyline { "data-convergence-line": "", points: "{g.line}", fill: "none", stroke: "{theme.success_text}", stroke_width: "1.5" }
                text { x: "0", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", "{g.x.0:.0} s" }
                text { x: "{w}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{g.x.1:.0} s" }
                // Inside the plot, so no text size pushes them past its edge.
                text { "data-convergence-y": "top", x: "4", y: "12", fill: "{theme.text_muted}", font_size: "11",
                    stroke: "{theme.panel_background}", stroke_width: "3", style: "paint-order:stroke;", "{g.y.1:.0} {c.unit}" }
                text { "data-convergence-y": "bottom", x: "4", y: "{h - 4.0}", fill: "{theme.text_muted}", font_size: "11",
                    stroke: "{theme.panel_background}", stroke_width: "3", style: "paint-order:stroke;", "{g.y.0:.0} {c.unit}" }
            }
            p { "data-convergence-x-label": "", style: "margin:0;text-align:center;font-size:12px;color:{theme.text_muted};overflow-wrap:anywhere;", "{c.x_label}" }
            ul { style: "display:flex;flex-wrap:wrap;gap:4px 12px;margin:0;padding:0;list-style:none;font-size:12px;",
                li { span { style: "display:inline-block;width:18px;border-top:2px solid {theme.success_text};margin-right:4px;vertical-align:middle;" } "predicted apogee" }
                li { span { style: "display:inline-block;width:12px;height:8px;background:{theme.success_text};opacity:0.18;margin-right:4px;" } "{c.confidence * 100.0:.0} % band" }
                if g.actual_y.is_some() {
                    li { span { style: "display:inline-block;width:18px;border-top:2px dashed {theme.text_primary};margin-right:4px;vertical-align:middle;" } "{c.actual_label}" }
                }
            }
            {review_details::section("Live apogee convergence", rows, vec![])}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convergence() -> ApogeeConvergence {
        let review = crate::backend_contract::fixture("flight-review/prediction-accuracy");
        serde_json::from_value(review["prediction_accuracy"]["apogee_convergence"].clone()).unwrap()
    }

    #[test]
    fn decodes_the_station_convergence_and_draws_band_line_and_actual() {
        let c = convergence();
        assert!(c.points.len() >= 10, "{c:?}");
        assert!(c.actual.is_some(), "{c:?}");
        let g = convergence_geometry(&c, 600.0, 200.0);
        assert_eq!(g.line.split(' ').count(), c.points.len());
        assert_eq!(g.band.split(' ').count(), 2 * c.points.len());
        let y = g.actual_y.unwrap();
        assert!((0.0..=200.0).contains(&y));
        // Every coordinate inside the drawing.
        for xy in g.band.split(' ').chain(g.line.split(' ')) {
            let (x, y) = xy.split_once(',').unwrap();
            let (x, y): (f64, f64) = (x.parse().unwrap(), y.parse().unwrap());
            assert!(
                (-0.1..=600.1).contains(&x) && (-0.1..=200.1).contains(&y),
                "{xy}"
            );
        }
    }

    #[test]
    fn the_rows_name_the_milestones_and_the_summary() {
        let c = convergence();
        let rows = convergence_rows(&c);
        let labels: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert!(labels.contains(&"First update"), "{labels:?}");
        assert!(labels.contains(&"Within 5 % from"), "{labels:?}");
        assert!(
            labels.iter().any(|l| l.ends_with("band held the actual")),
            "{labels:?}"
        );
        let first = &rows[0].1;
        assert!(first.contains(" m (") && first.contains("error"), "{first}");
        // Nothing to show without points.
        let empty = ApogeeConvergence::default();
        assert!(convergence_rows(&empty).is_empty());
    }

    #[test]
    fn negative_times_and_errors_use_a_real_minus() {
        assert_eq!(pct(Some(-2.04)), "−2.0 %");
        assert_eq!(pct(Some(3.0)), "+3.0 %");
        let mut c = convergence();
        c.marks.truncate(1);
        c.marks[0].t_s = -1.5;
        c.marks[0].error_pct = Some(-4.0);
        c.within_5pct_from_s = Some(-0.5);
        let rows = convergence_rows(&c);
        let ascii_minus = |v: &str| {
            v.as_bytes()
                .windows(2)
                .any(|w| w[0] == b'-' && w[1].is_ascii_digit())
        };
        assert!(rows.iter().all(|r| !ascii_minus(&r.1)), "{rows:?}");
        assert!(
            rows[0].1.contains("at −1.5 s") && rows[0].1.contains("−4.0 %"),
            "{rows:?}"
        );
        assert!(rows.iter().any(|r| r.1 == "−0.5 s"), "{rows:?}");
    }
}

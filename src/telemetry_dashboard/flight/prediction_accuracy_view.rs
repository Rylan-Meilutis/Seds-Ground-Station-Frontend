//! Prediction accuracy in the flight review (GroundStation26
//! `backend/src/flight_review/accuracy.rs`): the live predictor's recorded
//! stages against what the reviewed flight did, or in a test fire the motor
//! prediction against the measured burn.
//!
//! The station matches the history, computes every error and labels every
//! value; this view renders `RecordingReview.prediction_accuracy` as sent. An
//! actual the station does not have arrives as `null` with its note ("not
//! recorded") and is shown that way, never filled in here.
use super::layout::ThemeConfig;
use super::motor_prediction_view::{ComparisonRow, ComparisonTable, value_text};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Column {
    pub id: String,
    pub label: String,
    pub unit: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Actuals {
    pub apogee_m: Option<f64>,
    pub apogee_source: String,
    pub max_speed_mps: Option<f64>,
    pub max_speed_source: String,
    pub landing_lat_deg: Option<f64>,
    pub landing_lon_deg: Option<f64>,
    pub landing_source: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Metric {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub predicted: Option<f64>,
    pub actual: Option<f64>,
    pub error: Option<f64>,
    pub error_pct: Option<f64>,
    pub note: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LandingError {
    pub predicted_lat_deg: Option<f64>,
    pub predicted_lon_deg: Option<f64>,
    pub distance_m: Option<f64>,
    pub bearing_deg: Option<f64>,
    pub note: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct StageRow {
    pub record_id: String,
    pub stage: String,
    pub label: String,
    pub seq: Option<u64>,
    pub created_ms: i64,
    pub t_s: Option<f64>,
    pub detail: String,
    pub metrics: Vec<Metric>,
    pub landing: LandingError,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ChartPoint {
    pub t_s: f64,
    pub value: f64,
    pub stage: String,
    pub label: String,
    pub before_launch: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ApogeeChart {
    pub title: String,
    pub unit: String,
    pub x_label: String,
    pub points: Vec<ChartPoint>,
    pub actual: Option<f64>,
    pub actual_label: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PlotPoint {
    pub label: String,
    pub stage: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub east_m: f64,
    pub north_m: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LandingPlot {
    pub title: String,
    pub reference: String,
    pub actual: Option<PlotPoint>,
    pub pad: Option<PlotPoint>,
    pub predicted: Vec<PlotPoint>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct MotorAccuracy {
    pub prediction_label: String,
    pub measured_label: String,
    pub rows: Vec<ComparisonRow>,
}

/// GroundStation26 `flight_review::accuracy::PredictionAccuracy`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PredictionAccuracy {
    pub kind: String,
    pub title: String,
    pub status: String,
    pub status_label: String,
    pub flight_ids: Vec<String>,
    pub records_matched: usize,
    pub time_zero_ms: Option<i64>,
    pub time_zero_label: String,
    pub actual: Actuals,
    pub columns: Vec<Column>,
    pub stages: Vec<StageRow>,
    pub refinements: Vec<StageRow>,
    pub apogee_chart: ApogeeChart,
    pub landing_plot: LandingPlot,
    pub motor: Option<MotorAccuracy>,
    pub notes: Vec<String>,
}

const NOT_RECORDED: &str = "not recorded";

/// One compared quantity: "predicted → actual (error, %)", or the station's
/// note where there is no error.
pub(crate) fn metric_text(m: &Metric) -> String {
    let note = m.note.as_deref().unwrap_or(NOT_RECORDED);
    match (m.predicted, m.actual, m.error) {
        (Some(_), Some(_), Some(e)) => format!(
            "{} → {} ({}{}{})",
            value_text(m.predicted, &m.unit),
            value_text(m.actual, &m.unit),
            if e >= 0.0 { "+" } else { "" },
            value_text(Some(e), &m.unit),
            m.error_pct
                .map(|p| format!(", {p:+.1} %"))
                .unwrap_or_default()
        ),
        (Some(_), _, _) => format!("{}; actual {note}", value_text(m.predicted, &m.unit)),
        _ => note.to_owned(),
    }
}

/// The landing miss: "1112 m, bearing 0°", or the station's note.
pub(crate) fn landing_text(l: &LandingError) -> String {
    match (l.distance_m, l.bearing_deg) {
        (Some(d), Some(b)) => format!("{d:.0} m, bearing {b:.0}°"),
        _ => l.note.clone().unwrap_or_else(|| "—".into()),
    }
}

fn actual_text(value: Option<f64>, unit: &str, source: &str) -> String {
    match value {
        Some(_) if source.is_empty() => value_text(value, unit),
        Some(_) => format!("{} ({source})", value_text(value, unit)),
        None => NOT_RECORDED.into(),
    }
}

fn stage_color(theme: &ThemeConfig, stage: &str) -> String {
    match stage {
        "pre_fill_targets" => theme.warning_text.clone(),
        "post_fill_estimate" => theme.info_accent.clone(),
        "in_flight" => theme.success_text.clone(),
        "post_landing" => theme.error_text.clone(),
        _ => theme.text_muted.clone(),
    }
}

#[component]
fn RowsTable(
    title: String,
    rows: Vec<StageRow>,
    columns: Vec<Column>,
    zero_label: String,
    table: String,
    theme: ThemeConfig,
) -> Element {
    if rows.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { style: "display:grid;gap:4px;min-width:0;overflow-x:auto;",
            strong { "{title}" }
            table { "data-accuracy-table": "{table}", style: "border-collapse:collapse;font-size:13px;width:100%;",
                thead { tr {
                    th { style: "text-align:left;padding:2px 8px 2px 0;", "Stage" }
                    th { style: "text-align:left;padding:2px 8px;", "Recorded (UTC)" }
                    th { style: "text-align:right;padding:2px 8px;", "s from {zero_label}" }
                    for c in columns.iter() {
                        th { key: "{c.id}", style: "text-align:right;padding:2px 8px;", "{c.label} (predicted → actual)" }
                    }
                    th { style: "text-align:right;padding:2px 0;", "Landing miss" }
                } }
                tbody {
                    for r in rows.iter() {
                        tr { key: "{r.record_id}", "data-accuracy-stage": "{r.stage}",
                            td { style: "padding:2px 8px 2px 0;",
                                span { style: "display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:6px;background:{stage_color(&theme, &r.stage)};" }
                                "{r.label}"
                                if !r.detail.is_empty() {
                                    br {}
                                    span { style: "color:{theme.text_muted};font-size:12px;", "{r.detail}" }
                                }
                            }
                            td { style: "padding:2px 8px;", {super::recording_store_view::utc_label(r.created_ms)} }
                            td { style: "text-align:right;padding:2px 8px;", {r.t_s.map_or_else(|| "—".to_owned(), |t| format!("{t:+.1}"))} }
                            for c in columns.iter() {
                                td { key: "{c.id}", style: "text-align:right;padding:2px 8px;",
                                    {r.metrics.iter().find(|m| m.id == c.id).map(metric_text).unwrap_or_else(|| "—".to_owned())}
                                }
                            }
                            td { style: "text-align:right;padding:2px 0;", {landing_text(&r.landing)} }
                        }
                    }
                }
            }
        }
    }
}

/// The apogee chart's geometry: the points before the launch in a left
/// panel (minutes), the rest in a right panel (seconds), one y axis.
pub(crate) struct ApogeeGeometry {
    pub y: (f64, f64),
    /// (x, y, point) in SVG units.
    pub points: Vec<(f64, f64, ChartPoint)>,
    pub actual_y: Option<f64>,
    /// (x from, x to, axis text from, axis text to) of each panel shown.
    pub panels: Vec<(f64, f64, String, String)>,
}

pub(crate) fn apogee_geometry(chart: &ApogeeChart, w: f64, h: f64) -> ApogeeGeometry {
    let values = chart
        .points
        .iter()
        .map(|p| p.value)
        .chain(chart.actual)
        .filter(|v| v.is_finite());
    let (mut y0, mut y1) = values.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if y0 > y1 {
        (y0, y1) = (0.0, 1.0);
    }
    let pad = ((y1 - y0) * 0.1).max(10.0);
    (y0, y1) = (y0 - pad, y1 + pad);
    let y_of = |v: f64| h - (v - y0) / (y1 - y0) * h;
    let before: Vec<&ChartPoint> = chart.points.iter().filter(|p| p.before_launch).collect();
    let after: Vec<&ChartPoint> = chart.points.iter().filter(|p| !p.before_launch).collect();
    let gap = 20.0;
    let split = match (before.is_empty(), after.is_empty()) {
        (false, false) => w * 0.35,
        (false, true) => w,
        _ => 0.0,
    };
    let range = |list: &[&ChartPoint]| {
        let a = list.iter().map(|p| p.t_s).fold(f64::MAX, f64::min);
        let b = list.iter().map(|p| p.t_s).fold(f64::MIN, f64::max);
        if b - a < 1e-9 {
            (a - 1.0, b + 1.0)
        } else {
            (a, b)
        }
    };
    let mut out = ApogeeGeometry {
        y: (y0, y1),
        points: Vec::new(),
        actual_y: chart.actual.map(y_of),
        panels: Vec::new(),
    };
    let mut place = |list: &[&ChartPoint], from: f64, to: f64, minutes: bool| {
        let (a, b) = range(list);
        for p in list {
            let x = from + (p.t_s - a) / (b - a) * (to - from);
            out.points.push((x, y_of(p.value), (*p).clone()));
        }
        let text = |t: f64| {
            if minutes {
                format!("{:.0} min", t / 60.0)
            } else {
                format!("{t:.0} s")
            }
        };
        out.panels.push((from, to, text(a), text(b)));
    };
    if !before.is_empty() {
        place(
            &before,
            0.0,
            if after.is_empty() { w } else { split - gap },
            true,
        );
    }
    if !after.is_empty() {
        place(&after, split, w, false);
    }
    out
}

#[component]
fn ApogeeChartView(chart: ApogeeChart, theme: ThemeConfig) -> Element {
    let (w, h) = (600.0, 200.0);
    let g = apogee_geometry(&chart, w, h);
    let line: String = g
        .points
        .iter()
        .filter(|(_, _, p)| p.stage == "in_flight")
        .map(|(x, y, _)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ");
    let legend = [
        ("pre_fill_targets", "pre-fill targets"),
        ("post_fill_estimate", "post-fill estimate"),
        ("in_flight", "in-flight refinements"),
    ];
    rsx! {
        figure { "data-apogee-chart": "", style: "margin:0;display:grid;gap:4px;min-width:0;",
            figcaption { style: "font-weight:700;font-size:13px;", "{chart.title}" }
            if chart.points.is_empty() {
                p { style: "margin:0;color:{theme.text_muted};font-size:12px;", "No predicted apogee recorded for this flight." }
            } else {
                svg { view_box: "-56 -8 {w + 64.0} {h + 34.0}", width: "100%", role: "img",
                    "aria-label": "{chart.title}: {chart.points.len()} predictions; {chart.actual_label}",
                    style: "max-width:720px;background:{theme.panel_background};",
                    for (i, (x0, x1, a, b)) in g.panels.iter().enumerate() {
                        g { key: "p{i}",
                            line { x1: "{x0:.1}", y1: "{h}", x2: "{x1:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                            line { x1: "{x0:.1}", y1: "0", x2: "{x0:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                            text { x: "{x0:.1}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", "{a}" }
                            text { x: "{x1:.1}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{b}" }
                        }
                    }
                    if let Some(y) = g.actual_y {
                        line { "data-apogee-actual": "", x1: "0", y1: "{y:.1}", x2: "{w}", y2: "{y:.1}", stroke: "{theme.text_primary}", stroke_width: "1.5", stroke_dasharray: "6 4" }
                    }
                    if !line.is_empty() {
                        polyline { points: "{line}", fill: "none", stroke: "{theme.success_text}", stroke_width: "1.5" }
                    }
                    for (i, (x, y, p)) in g.points.iter().enumerate() {
                        circle { key: "c{i}", "data-apogee-point": "{p.stage}", cx: "{x:.1}", cy: "{y:.1}", r: "4", fill: "{stage_color(&theme, &p.stage)}",
                            title { "{p.label}: {p.value:.0} {chart.unit} at {p.t_s:+.1} s" }
                        }
                    }
                    text { x: "{w / 2.0}", y: "{h + 28.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "middle", "{chart.x_label} (before launch: minutes)" }
                    text { x: "-6", y: "10", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{g.y.1:.0} {chart.unit}" }
                    text { x: "-6", y: "{h}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{g.y.0:.0}" }
                }
                ul { style: "display:flex;flex-wrap:wrap;gap:4px 12px;margin:0;padding:0;list-style:none;font-size:12px;",
                    for (stage, label) in legend {
                        li { key: "{stage}", span { style: "display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:4px;background:{stage_color(&theme, stage)};" } "{label}" }
                    }
                    li { span { style: "display:inline-block;width:18px;border-top:2px dashed {theme.text_primary};margin-right:4px;vertical-align:middle;" } "{chart.actual_label}" }
                }
            }
        }
    }
}

/// The landing plot's scale: metres per SVG unit for a plot of half-size `half`.
pub(crate) fn landing_scale(plot: &LandingPlot, half: f64) -> f64 {
    let extent = plot
        .predicted
        .iter()
        .chain(plot.actual.iter())
        .chain(plot.pad.iter())
        .map(|p| p.east_m.abs().max(p.north_m.abs()))
        .fold(10.0_f64, f64::max);
    extent * 1.15 / half
}

#[component]
fn LandingPlotView(plot: LandingPlot, theme: ThemeConfig) -> Element {
    let half = 120.0;
    let scale = landing_scale(&plot, half);
    let at = |p: &PlotPoint| (half + p.east_m / scale, half - p.north_m / scale);
    if plot.reference.is_empty() {
        return rsx! {
            p { "data-landing-plot": "", style: "margin:0;color:{theme.text_muted};font-size:12px;", "No landing point or pad position: nothing to plot." }
        };
    }
    rsx! {
        figure { "data-landing-plot": "{plot.reference}", style: "margin:0;display:grid;gap:4px;min-width:0;",
            figcaption { style: "font-weight:700;font-size:13px;", "{plot.title} (around the {plot.reference}, north up)" }
            svg { view_box: "0 0 {2.0 * half} {2.0 * half}", width: "100%", role: "img",
                "aria-label": "{plot.title}: {plot.predicted.len()} predicted points around the {plot.reference}",
                style: "max-width:280px;background:{theme.panel_background};",
                line { x1: "{half}", y1: "0", x2: "{half}", y2: "{2.0 * half}", stroke: "{theme.border_soft}", stroke_width: "1" }
                line { x1: "0", y1: "{half}", x2: "{2.0 * half}", y2: "{half}", stroke: "{theme.border_soft}", stroke_width: "1" }
                text { x: "{half + 3.0}", y: "11", fill: "{theme.text_muted}", font_size: "10", "N" }
                text { x: "4", y: "{2.0 * half - 4.0}", fill: "{theme.text_muted}", font_size: "10", "{scale * half:.0} m to the edge" }
                if let Some(p) = plot.pad.as_ref() {
                    rect { "data-landing-point": "pad", x: "{at(p).0 - 4.0:.1}", y: "{at(p).1 - 4.0:.1}", width: "8", height: "8", fill: "none", stroke: "{theme.text_muted}", stroke_width: "1.5",
                        title { "pad" }
                    }
                }
                for (i, p) in plot.predicted.iter().enumerate() {
                    circle { key: "{i}", "data-landing-point": "{p.stage}", cx: "{at(p).0:.1}", cy: "{at(p).1:.1}", r: "4", fill: "{stage_color(&theme, &p.stage)}",
                        title { "{p.label}: {p.east_m:.0} m east, {p.north_m:.0} m north" }
                    }
                }
                if let Some(p) = plot.actual.as_ref() {
                    g { "data-landing-point": "actual",
                        line { x1: "{at(p).0 - 6.0:.1}", y1: "{at(p).1 - 6.0:.1}", x2: "{at(p).0 + 6.0:.1}", y2: "{at(p).1 + 6.0:.1}", stroke: "{theme.text_primary}", stroke_width: "2" }
                        line { x1: "{at(p).0 - 6.0:.1}", y1: "{at(p).1 + 6.0:.1}", x2: "{at(p).0 + 6.0:.1}", y2: "{at(p).1 - 6.0:.1}", stroke: "{theme.text_primary}", stroke_width: "2" }
                        title { "actual landing" }
                    }
                }
            }
            p { style: "margin:0;color:{theme.text_muted};font-size:12px;",
                "× actual landing · □ pad · dots: predicted landing points, coloured by stage"
            }
        }
    }
}

/// The section under the review's motor and flight sections.
#[component]
pub(crate) fn PredictionAccuracySection(
    accuracy: PredictionAccuracy,
    theme: ThemeConfig,
) -> Element {
    let a = accuracy;
    let compared = a.status == "compared";
    rsx! {
        section { "data-prediction-accuracy": "{a.kind}", "data-accuracy-status": "{a.status}",
            style: "display:grid;gap:8px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            h3 { style: "margin:0;", "{a.title}" }
            p { role: "status", style: if compared { "margin:0;" } else { "margin:0;color:{theme.text_muted};" }, "{a.status_label}" }
            if a.kind == "flight" {
                dl { "data-accuracy-actual": "", style: "display:grid;grid-template-columns:max-content minmax(0,1fr);gap:4px 12px;margin:0;",
                    dt { style: "font-weight:700;", "Actual apogee" }
                    dd { style: "margin:0;", {actual_text(a.actual.apogee_m, "m", &a.actual.apogee_source)} }
                    dt { style: "font-weight:700;", "Actual max speed" }
                    dd { style: "margin:0;", {actual_text(a.actual.max_speed_mps, "m/s", &a.actual.max_speed_source)} }
                    dt { style: "font-weight:700;", "Actual landing" }
                    dd { style: "margin:0;",
                        match (a.actual.landing_lat_deg, a.actual.landing_lon_deg) {
                            (Some(lat), Some(lon)) => rsx! { "{crate::geo_position::format_lat_lon(Some((lat, lon)), 5)} ({a.actual.landing_source})" },
                            _ => rsx! { "{NOT_RECORDED}" },
                        }
                    }
                }
                if compared {
                    RowsTable { title: "Per stage".to_owned(), rows: a.stages.clone(), columns: a.columns.clone(), zero_label: a.time_zero_label.clone(), table: "stages".to_owned(), theme: theme.clone() }
                    RowsTable { title: "In-flight refinements (by seq)".to_owned(), rows: a.refinements.clone(), columns: a.columns.clone(), zero_label: a.time_zero_label.clone(), table: "refinements".to_owned(), theme: theme.clone() }
                    div { style: "display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:8px;align-items:start;",
                        ApogeeChartView { chart: a.apogee_chart.clone(), theme: theme.clone() }
                        LandingPlotView { plot: a.landing_plot.clone(), theme: theme.clone() }
                    }
                }
            }
            if let Some(m) = a.motor.as_ref() {
                if !m.prediction_label.is_empty() {
                    p { style: "margin:0;color:{theme.text_muted};", "Prediction: {m.prediction_label}" }
                }
                ComparisonTable { rows: m.rows.clone(), label: m.measured_label.clone(), theme: theme.clone() }
            }
            for (i, note) in a.notes.iter().enumerate() {
                p { key: "n{i}", style: "margin:0;color:{theme.text_muted};font-size:12px;", "{note}" }
            }
        }
    }
}

#[cfg(test)]
#[path = "prediction_accuracy_view_tests.rs"]
mod tests;

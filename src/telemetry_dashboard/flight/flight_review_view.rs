//! Motor & flight review (GroundStation26 `backend/src/flight_review.rs`):
//! the computed motor values of a burn (test fire, HITL, integrated ground
//! test) and the flight summary (normal, HITL, integrated ground test,
//! firmware simulation), live from `/api/flight_review/live` and for any
//! recording from `/api/flight_review/recording/{id}`, with the motor and
//! flight export bundles.
//!
//! A whole-recording review also renders the station's prediction accuracy
//! (`prediction_accuracy_view`): its recorded prediction stages against the
//! flight, or the motor prediction against a test fire's burn.
//!
//! The station decides what is SIMULATED (`simulated`, `motor_simulated`,
//! `flight_simulated`), the notice text (`simulated_notice`) and the mode's
//! name (`mode_label`); this view renders them as given and never decides
//! from a mode id (HITL on hardware is real data; a simulated source or the
//! integrated ground test's replayed flight is not). In an integrated ground
//! test the stand's real motor and the FC's replayed flight are shown in individually labelled sections.
use super::burn_report_view::{Flag, Report, encode_segment, severity_class};
use super::layout::ThemeConfig;
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutSeries, ReadoutSource, StaticReadout, XFormat, plot_rect,
};
use crate::telemetry_dashboard::graph_zoom::{GraphZoom, use_zoom_view};
use crate::telemetry_dashboard::{list_keys, review_details};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

pub(crate) const LIVE_PATH: &str = "/api/flight_review/live";

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Predicted {
    pub model: String,
    pub label: String,
    pub total_impulse_ns: Option<f64>,
    pub impulse_sigma_ns: Option<f64>,
    pub burn_time_s: Option<f64>,
    pub peak_thrust_n: Option<f64>,
    pub curve: Vec<[f64; 2]>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Series {
    pub kg1000_kg: Vec<[f64; 2]>,
    pub kg50_kg: Vec<[f64; 2]>,
    pub chamber_psi: Vec<[f64; 2]>,
    pub tank_psi: Vec<[f64; 2]>,
    pub sources: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct MotorView {
    pub report: Option<Report>,
    pub report_origin: String,
    pub reason: Option<String>,
    pub simulated: bool,
    pub ignition_ms: Option<i64>,
    pub window_from_ms: Option<i64>,
    pub window_to_ms: Option<i64>,
    pub series: Series,
    pub predicted: Option<Predicted>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Point {
    pub t_ms: Option<i64>,
    pub value: Option<f64>,
    pub source: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Deployment {
    pub t_ms: Option<i64>,
    pub altitude_m: Option<f64>,
    pub altitude_source: String,
    pub evidence: String,
    pub dry_run: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Event {
    pub name: String,
    pub t_ms: Option<i64>,
    pub t_plus_s: Option<f64>,
    pub t_launch_s: Option<f64>,
    pub altitude_m: Option<f64>,
    pub source: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Position {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_msl_m: Option<f64>,
    pub source: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct FlightSummary {
    pub simulated: bool,
    pub data_label: String,
    pub launch_accepted_ms: Option<i64>,
    pub t0_ms: Option<i64>,
    pub liftoff_ms: Option<i64>,
    pub apogee: Option<Point>,
    pub altitude_maxima: Vec<Point>,
    pub fc_reported_apogee_m: Option<f64>,
    pub fc_reported_max_velocity_mps: Option<f64>,
    pub time_to_apogee_s: Option<f64>,
    pub time_to_apogee_from: String,
    pub drogue: Option<Deployment>,
    pub main: Option<Deployment>,
    pub landed_ms: Option<i64>,
    pub landed_source: String,
    pub flight_time_s: Option<f64>,
    pub max_velocity: Option<Point>,
    pub max_mach: Option<f64>,
    pub max_acceleration: Option<Point>,
    pub max_acceleration_g: Option<f64>,
    pub descent_rate_drogue_mps: Option<f64>,
    pub descent_rate_main_mps: Option<f64>,
    pub pad: Option<Position>,
    pub landing: Option<Position>,
    pub landing_distance_m: Option<f64>,
    pub landing_bearing_deg: Option<f64>,
    pub latest_phase: Option<String>,
    pub events: Vec<Event>,
    pub notes: Vec<String>,
    pub altitude_curve: Vec<[f64; 2]>,
    pub altitude_source: String,
    pub velocity_curve: Vec<[f64; 2]>,
    pub velocity_source: String,
    pub curve_zero_ms: Option<i64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LiveCapture {
    pub label: String,
    pub kind: String,
    pub open: bool,
    pub window_start_ms: i64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LiveReview {
    pub mode: String,
    pub mode_label: String,
    pub igt_active: bool,
    pub firmware_sim: bool,
    pub simulated: bool,
    pub motor_simulated: bool,
    pub flight_simulated: bool,
    pub simulated_notice: Option<String>,
    pub show_motor: bool,
    pub show_flight: bool,
    pub capture: Option<LiveCapture>,
    pub motor: Option<MotorView>,
    pub flight: Option<FlightSummary>,
    pub latest_capture_id: Option<String>,
    pub latest_capture_label: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct RecordingReview {
    pub id: String,
    pub source_kind: String,
    pub label: String,
    pub mode: Option<String>,
    pub provenance: Option<String>,
    pub mode_label: String,
    pub integrated_ground_test: bool,
    pub simulated: bool,
    pub motor_simulated: bool,
    pub flight_simulated: bool,
    pub simulated_notice: Option<String>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub data_from_ms: Option<i64>,
    pub data_to_ms: Option<i64>,
    pub motor: Option<MotorView>,
    pub flight: Option<FlightSummary>,
    /// Whole-recording reviews only (the station leaves it out of a custom window).
    pub prediction_accuracy: Option<super::prediction_accuracy_view::PredictionAccuracy>,
}

pub(crate) fn recording_path(id: &str) -> String {
    format!("/api/flight_review/recording/{}", encode_segment(id))
}

/// The export URL of one bundle (`motor_export` / `flight_export`).
pub(crate) fn export_path(id: &str, kind: &str, range: Option<(i64, i64)>) -> String {
    let base = format!("{}/{kind}", recording_path(id));
    match range {
        Some((from, to)) => format!("{base}?from_ms={from}&to_ms={to}"),
        None => base,
    }
}

#[path = "flight_review_view/details.rs"]
mod details;
use details::{flight_details, recording_caption, review_mode};

// ------------------------------------------------------------------ charts

#[derive(Clone, PartialEq)]
pub(crate) struct ChartLine {
    pub label: String,
    pub points: Vec<[f64; 2]>,
    pub color: String,
    pub dashed: bool,
}

/// The chart's axis ranges: the lines' x extent, and 0 or below up to their highest value.
pub(crate) fn chart_bounds(lines: &[ChartLine]) -> (f64, f64, f64, f64) {
    let pts = lines
        .iter()
        .flat_map(|l| l.points.iter())
        .filter(|p| p[0].is_finite() && p[1].is_finite());
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in pts {
        x0 = x0.min(p[0]);
        x1 = x1.max(p[0]);
        y0 = y0.min(p[1]);
        y1 = y1.max(p[1]);
    }
    if x0 > x1 {
        (x0, x1, y0, y1) = (0.0, 1.0, 0.0, 1.0);
    }
    y0 = y0.min(0.0);
    if x1 - x0 < 1e-9 {
        x1 = x0 + 1.0;
    }
    if y1 - y0 < 1e-9 {
        y1 = y0 + 1.0;
    }
    (x0, x1, y0, y1)
}

/// The SVG points of each line, with `x0..x1` across the chart (the zoomed part, when zoomed).
pub(crate) fn chart_paths(
    lines: &[ChartLine],
    (x0, x1, y0, y1): (f64, f64, f64, f64),
    w: f64,
    h: f64,
) -> Vec<String> {
    lines
        .iter()
        .map(|l| {
            l.points
                .iter()
                .filter(|p| p[0].is_finite() && p[1].is_finite())
                .map(|p| {
                    format!(
                        "{:.1},{:.1}",
                        (p[0] - x0) / (x1 - x0) * w,
                        h - (p[1] - y0) / (y1 - y0) * h
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// An axis value with the digits its span needs (an O/F of 5 or a flow of
/// 0.9 kg/s keeps its decimals; thousands of newtons do not).
pub(crate) fn axis_text(v: f64, span: f64) -> String {
    let digits = if span.abs() < 2.0 {
        2
    } else if span.abs() < 20.0 {
        1
    } else {
        0
    };
    // No "-0": a value that rounds to zero is zero.
    let v = if v.abs() < 0.5 * 10f64.powi(-(digits as i32)) {
        0.0
    } else {
        v
    };
    format!("{v:.digits$}")
}

/// The readout's name for a review chart's time axis ("s from ignition"
/// reads "Time from ignition", as the axis title).
pub(crate) fn review_time_label(x_label: &str) -> String {
    match x_label.strip_prefix("s ") {
        Some(rest) => format!("Time {rest}"),
        None => "Time".to_string(),
    }
}

#[component]
pub(crate) fn ReviewChart(
    title: String,
    unit: String,
    x_label: String,
    lines: Vec<ChartLine>,
    markers: Vec<(f64, String)>,
    theme: ThemeConfig,
) -> Element {
    let (w, h) = (600.0, 200.0);
    let (d0, d1, y0, y1) = chart_bounds(&lines);
    let zoom = use_zoom_view();
    let (x0, x1) = zoom.visible((d0, d1));
    let paths = chart_paths(&lines, (x0, x1, y0, y1), w, h);
    let tick = |v: f64| {
        crate::telemetry_dashboard::graph_zoom::x_label_text(v, (x0, x1), (d0, d1), |v| {
            format!("{v:.1}")
        })
    };
    let has_data = lines.iter().any(|l| !l.points.is_empty());
    let legend: Vec<(String, String)> = lines
        .iter()
        .filter(|l| !l.points.is_empty())
        .map(|l| {
            let dash = if l.dashed { "dashed" } else { "solid" };
            (l.label.clone(), format!("display:inline-block;width:18px;border-top:3px {dash} {};margin-right:4px;vertical-align:middle;", l.color))
        })
        .collect();
    let marks = review_details::markers::layout(markers, x0, x1, w);
    let zoom_link = format!("review:{x_label}");
    let horizontal_axis = match x_label.strip_prefix("s from ") {
        Some(reference) => format!("Time from {reference} (s)"),
        None => "Time (s)".into(),
    };
    let vertical_axis = if unit.is_empty() {
        title.clone()
    } else {
        format!("{title} ({unit})")
    };
    let readout = ReadoutSource::of(StaticReadout {
        x_label: review_time_label(&x_label),
        x_format: XFormat::Seconds,
        series: lines
            .iter()
            .map(|l| {
                ReadoutSeries::new(l.label.clone(), &unit, &l.color)
                    .with_linear(l.points.iter().map(|p| (p[0], p[1])), (x0, x1, y0, y1))
            })
            .collect(),
    });
    rsx! {
        figure { "data-review-chart": "{title}", style: "margin:0;display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-1);min-width:0;",
            figcaption { strong { span { "{vertical_axis}" } } }
            if has_data {
                div { class: "gs26-readout-host",
                svg { view_box: "-64 -8 {w + 72.0} {h + 34.0}", width: "100%", role: "img",
                    "aria-label": "{title}: {y0:.0} to {y1:.0} {unit} over {x0:.1} to {x1:.1} s",
                    style: "display:block;width:100%;min-width:0;background:{theme.panel_background};",
                    {plot_rect(PlotBox::new(0.0, 0.0, w, h))}
                    {zoom.clip(PlotBox::new(0.0, 0.0, w, h))}
                    line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                    line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                    for (marker_key, mark) in crate::telemetry_dashboard::list_keys::keyed(&marks, |m| m.number.to_string()) {
                        g { key: "{marker_key}", "data-review-marker": "{mark.label}",
                            line { x1: "{mark.x:.1}", y1: "0", x2: "{mark.x:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", stroke_dasharray: "3 3" }
                            if let Some(y) = mark.number_y {
                                text { x: "{mark.number_x:.1}", y: "{y}", fill: "{theme.text_muted}", font_size: "var(--gs-text-sm)", text_anchor: "middle", "{mark.number}" }
                            }
                        }
                    }
                    g { clip_path: "{zoom.clip_url()}",
                    for (i, (line, points)) in lines.iter().zip(paths.iter()).enumerate() {
                        polyline { key: "l{i}", points: "{points}", fill: "none", stroke: "{line.color}", stroke_width: "2",
                            stroke_dasharray: if line.dashed { "6 4" } else { "none" } }
                    }
                    }
                    text { x: "0", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", "{tick(x0)} s" }
                    text { x: "{w}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{tick(x1)} s" }
                    text { x: "-6", y: "10", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{axis_text(y1, y1 - y0)}" }
                    text { x: "-6", y: "{h}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{axis_text(y0, y1 - y0)}" }
                }
                GraphReadout { source: readout }
                // The review's charts share the time from their reference: they zoom together.
                GraphZoom { link: zoom_link, label: vertical_axis.clone(), view: zoom, domain: (d0, d1) }
                }
                div { style: "text-align:center;", "{horizontal_axis}" }
                {review_details::markers::captions(&marks)}
                ul { style: "display:flex;flex-wrap:wrap;gap:var(--gs-space-1) var(--gs-space-3);margin:0;padding:0;list-style:none;font-size:var(--gs-text-sm);",
                    for (i, (label, swatch)) in legend.iter().enumerate() {
                        li { key: "k{i}", span { style: "{swatch}" } "{label}" }
                    }
                }
            } else {
                p { style: "margin:0;color:{theme.text_muted};font-size:12px;", "No data in the burn window." }
            }
        }
    }
}

fn sim_badge(theme: &ThemeConfig) -> Element {
    rsx! { span { "data-review-simulated": "", style: "font-weight:800;padding:1px 6px;border-radius:6px;border:1px solid {theme.warning_border};color:{theme.warning_text};margin-left:6px;", "SIMULATED" } }
}

// ------------------------------------------------------------------ sections

#[component]
pub(crate) fn MotorSection(
    theme: ThemeConfig,
    motor: Option<MotorView>,
    simulated: bool,
    heading: String,
) -> Element {
    let simulated = simulated || motor.as_ref().is_some_and(|m| m.simulated);
    rsx! {
        section { "data-review-section": "motor", style: "display:grid;gap:8px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            h3 { style: "margin:0;", "{heading}" if simulated { {sim_badge(&theme)} } }
            if simulated {
                p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "Simulated data source: not a measurement of the motor." }
            }
            match motor {
                None => rsx! { p { role: "status", style: "margin:0;color:{theme.text_muted};", "No load-cell, chamber or tank data yet." } },
                Some(m) if details::empty_motor(&m) => rsx! { p { role: "status", class: "gs-empty", "No measurements recorded." } },
                Some(m) if m.report.as_ref().is_some_and(|r| r.summary.burn_detected == Some(false)) => rsx! {
                    p { role: "status", "No burn detected" }
                },
                Some(m) => {

                    let status = m.report.as_ref().and_then(|r| super::burn_report_view::status_badge(&r.summary.status));
                    let origin = match m.report_origin.as_str() {
                        "live" => "live, from the station's telemetry",
                        "saved" => "saved burn report",
                        "computed" => "computed from this recording and range",
                        _ => "",
                    };
                    let curve = m.report.as_ref().map(|r| r.curve.clone()).unwrap_or_default();
                    let predicted = m.predicted.clone();
                    let flags: Vec<Flag> = m.report.as_ref().map(|r| r.quality_flags.clone()).unwrap_or_default();
                    let mut markers = vec![(0.0, "ignition".to_owned())];
                    if let Some(end) = m.report.as_ref().and_then(|r| r.burn_end_s) {
                        markers.push((end, "burn end".to_owned()));
                    }
                    // The station's burn phase markers, drawn as given.
                    markers.extend(super::burn_report_view::phase_markers(m.report.as_ref().and_then(|r| r.phases.as_ref())));
                    let x_label = "s from the ignition reference".to_owned();
                    let mut thrust = vec![ChartLine { label: "measured thrust (KG1000 + KG50 unloading)".into(), points: curve, color: theme.info_accent.clone(), dashed: false }];
                    if let Some(p) = predicted.as_ref().filter(|p| !p.curve.is_empty()) {
                        thrust.push(ChartLine { label: format!("predicted: {}", p.label), points: p.curve.clone(), color: theme.warning_text.clone(), dashed: true });
                    }
                    let series_title = |title: &str, key: &str| match m.series.sources.get(key).filter(|s| !s.trim().is_empty()) {
                        Some(source) => details::chart_title(title, source),
                        None => title.to_owned(),
                    };
                    rsx! {
                        if status.is_some() || !origin.is_empty() {
                            p { style: "margin:0;",
                                if let Some(label) = status {
                                    span { "data-burn-status": "{label}", style: "font-weight:800;padding:1px 6px;border-radius:6px;border:1px solid currentColor;margin-right:6px;", "{label}" }
                                }
                                "{origin}"
                            }
                        }
                        if let Some(p) = predicted.as_ref().filter(|p| !p.label.trim().is_empty() && p.curve.is_empty() && p.total_impulse_ns.is_none()) {
                            p { style: "margin:0;color:{theme.text_muted};", "Prediction: {p.label}" }
                        }
                        if let Some(report) = m.report.as_ref().filter(|r| **r != Report::default()) {
                            {review_details::metrics(super::burn_report_view::summary_metrics(report))}
                            {super::burn_report_view::report_sections(report)}
                            {details::prediction_details(&m)}
                        } else if let Some(reason) = m.reason.as_ref().filter(|s| !s.trim().is_empty()) {
                            {review_details::section("Review", vec![], vec![reason.clone()])}
                        } else {
                            p { role: "status", class: "gs-empty", "No measurements recorded." }
                        }
                        if let Some(label) = m.report.as_ref().and_then(super::burn_report_view::distinct_caption) {
                            p { "data-measured-label": "", style: "margin:0;font-weight:700;", "{label}" }
                        }
                        if thrust.iter().any(|line| !line.points.is_empty()) {
                            ReviewChart { title: "Thrust".to_owned(), unit: "N".to_owned(), x_label: x_label.clone(), lines: thrust, markers: markers.clone(), theme: theme.clone() }
                        }
                        super::motor_prediction_view::ComparisonTable { rows: m.report.as_ref().map(|r| r.comparison.clone()).unwrap_or_default(), label: String::new(), theme: theme.clone() }
                        div { style: "display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-3);",
                            if !m.series.chamber_psi.is_empty() {
                                ReviewChart { title: series_title("Chamber PT", "chamber"), unit: "psi".to_owned(), x_label: x_label.clone(), lines: vec![ChartLine { label: "chamber pressure".into(), points: m.series.chamber_psi.clone(), color: theme.error_text.clone(), dashed: false }], markers: markers.clone(), theme: theme.clone() }
                            }
                            if !m.series.tank_psi.is_empty() {
                                ReviewChart { title: series_title("Tank PT", "tank"), unit: "psi".to_owned(), x_label: x_label.clone(), lines: vec![ChartLine { label: "ox tank pressure".into(), points: m.series.tank_psi.clone(), color: theme.success_text.clone(), dashed: false }], markers: markers.clone(), theme: theme.clone() }
                            }
                            if !m.series.kg1000_kg.is_empty() || !m.series.kg50_kg.is_empty() {
                                ReviewChart { title: "Load cells".to_owned(), unit: "kg".to_owned(), x_label: x_label.clone(), lines: vec![
                                ChartLine { label: series_title("KG1000", "kg1000"), points: m.series.kg1000_kg.clone(), color: theme.info_accent.clone(), dashed: false },
                                ChartLine { label: series_title("KG50", "kg50"), points: m.series.kg50_kg.clone(), color: theme.warning_text.clone(), dashed: true },
                            ], markers, theme: theme.clone() }
                            }
                        }
                        if !flags.is_empty() {
                            ul { "data-review-flags": "",
                                for (flag_key, f) in crate::telemetry_dashboard::list_keys::keyed(flags, |f| f.code.clone()) {
                                    li { key: "{flag_key}", class: severity_class(&f.severity), "data-flag": "{f.code}", "{f.message}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn FlightSection(
    theme: ThemeConfig,
    flight: Option<FlightSummary>,
    simulated: bool,
    heading: String,
) -> Element {
    let simulated = simulated || flight.as_ref().is_some_and(|f| f.simulated);
    rsx! {
        section { "data-review-section": "flight", style: "display:grid;gap:8px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            h3 { style: "margin:0;", "{heading}" if simulated { {sim_badge(&theme)} } }
            match flight {
                None => rsx! { p { role: "status", style: "margin:0;color:{theme.text_muted};", "No flight yet: the summary fills in from FC telemetry after Launch." } },
                Some(f) if details::empty_flight(&f) => rsx! { p { role: "status", class: "gs-empty", "No measurements recorded." } },
                Some(f) => {

                    let markers: Vec<(f64, String)> = f.events.iter().filter_map(|e| {
                        if e.name.starts_with("Max velocity") {
                            return None;
                        }
                        let elapsed = i128::from(e.t_ms?) - i128::from(f.curve_zero_ms?);
                        Some((elapsed as f64 / 1000.0, e.name.clone()))
                    }).collect();
                    let x_label = if f.curve_zero_ms.is_some() && f.curve_zero_ms == f.t0_ms { "s from T-0".to_owned() } else { "s".to_owned() };
                    rsx! {
                        if !f.data_label.trim().is_empty() {
                            p { class: if simulated { "gs-notice gs-notice--warn" } else { "" }, style: "margin:0;", "{f.data_label}" }
                        }
                        if let Some(phase) = f.latest_phase.as_ref().filter(|phase| !phase.trim().is_empty()) {
                            p { style: "margin:0;color:{theme.text_muted};", "Latest FC phase: {phase}" }
                        }
                        {flight_details(&f)}
                        if !f.events.is_empty() {
                            div { "data-review-events": "",
                                for (event_key, event) in list_keys::keyed(&f.events, |event| format!("{:?}:{}", event.t_ms, event.name)) {
                                    div { key: "{event_key}", {details::event_details(event)} }
                                }
                            }
                        }
                        div { style: "display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-3);",
                            if !f.altitude_curve.is_empty() {
                                ReviewChart { title: details::chart_title("Altitude", &f.altitude_source), unit: "m".to_owned(), x_label: x_label.clone(), lines: vec![ChartLine { label: f.altitude_source.clone(), points: f.altitude_curve.clone(), color: theme.info_accent.clone(), dashed: false }], markers: markers.clone(), theme: theme.clone() }
                            }
                            if !f.velocity_curve.is_empty() {
                                ReviewChart { title: details::chart_title("Velocity", &f.velocity_source), unit: "m/s".to_owned(), x_label, lines: vec![ChartLine { label: f.velocity_source.clone(), points: f.velocity_curve.clone(), color: theme.success_text.clone(), dashed: false }], markers, theme: theme.clone() }
                            }
                        }
                        {review_details::section("Notes", vec![], f.notes.clone())}
                    }
                }
            }
        }
    }
}

/// The motor and/or flight sections; in an integrated ground test, separately
/// labelled as the two bodies they are (the stand's real motor, the FC's
/// replayed flight).
#[component]
pub(crate) fn ReviewSections(
    theme: ThemeConfig,
    show_motor: bool,
    show_flight: bool,
    igt: bool,
    motor_simulated: bool,
    flight_simulated: bool,
    motor: Option<MotorView>,
    flight: Option<FlightSummary>,
) -> Element {
    let (motor_heading, flight_heading) = if igt {
        (
            "Stand: motor burn (real)".to_owned(),
            "Rocket: SIMULATED replayed flight".to_owned(),
        )
    } else {
        ("Motor".to_owned(), "Flight summary".to_owned())
    };
    if show_motor
        && show_flight
        && motor.as_ref().is_some_and(details::empty_motor)
        && flight.as_ref().is_some_and(details::empty_flight)
    {
        return rsx! { p { role: "status", class: "gs-empty", "No measurements recorded." } };
    }
    // The station's per-section flags: in an integrated ground test the motor
    // is real even though the flight is not.
    rsx! {
        div { "data-review-layout": if igt { "two-body" } else { "single" },
            style: "display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-3);min-width:0;",
            if show_motor {
                MotorSection { theme: theme.clone(), motor, simulated: motor_simulated, heading: motor_heading }
            }
            if show_flight {
                FlightSection { theme: theme.clone(), flight, simulated: flight_simulated, heading: flight_heading }
            }
        }
    }
}

// ------------------------------------------------------------------ export

/// "YYYY-MM-DDTHH:MM:SS" (UTC, the datetime-local input's format) <-> ms.
pub(crate) fn utc_input(ms: i64) -> String {
    super::recording_store_view::utc_label(ms)
        .trim_end_matches(" UTC")
        .replace(' ', "T")
}

pub(crate) fn parse_utc_input(text: &str) -> Option<i64> {
    let text = text.trim().replace(' ', "T");
    let (date, clock) = text.split_once('T')?;
    let d: Vec<i64> = date
        .split('-')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    let mut c: Vec<f64> = clock
        .trim_end_matches('Z')
        .split(':')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    c.resize(3, 0.0);
    if d.len() != 3 {
        return None;
    }
    let month = time::Month::try_from(u8::try_from(d[1]).ok()?).ok()?;
    let date =
        time::Date::from_calendar_date(i32::try_from(d[0]).ok()?, month, u8::try_from(d[2]).ok()?)
            .ok()?;
    let secs =
        date.midnight().assume_utc().unix_timestamp() as f64 + c[0] * 3600.0 + c[1] * 60.0 + c[2];
    Some((secs * 1000.0).round() as i64)
}

#[component]
pub(crate) fn ExportControls(
    theme: ThemeConfig,
    recording: String,
    default_from_ms: Option<i64>,
    default_to_ms: Option<i64>,
    motor: bool,
    flight: bool,
) -> Element {
    let mut from = use_signal(|| default_from_ms.map(utc_input).unwrap_or_default());
    // Whole seconds: the end rounds up so the range still holds the window.
    let mut to = use_signal(|| {
        default_to_ms
            .map(|t| utc_input(t + 999))
            .unwrap_or_default()
    });
    let mut whole = use_signal(|| default_from_ms.is_none());
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let range = move || -> Result<Option<(i64, i64)>, String> {
        if whole() {
            return Ok(None);
        }
        match (parse_utc_input(&from()), parse_utc_input(&to())) {
            (Some(a), Some(b)) if b > a => Ok(Some((a, b))),
            (Some(_), Some(_)) => Err("The range must end after it starts.".into()),
            _ => Err("Enter both times as YYYY-MM-DDTHH:MM:SS (UTC).".into()),
        }
    };
    let rec = use_signal(|| recording.clone());
    let mut start = move |kind: &'static str| {
        let rec = rec.peek().clone();
        let range = match range() {
            Ok(range) => range,
            Err(e) => {
                message.set(e);
                return;
            }
        };
        let owner = match super::recording_download::ExportOwner::capture() {
            Ok(owner) => owner,
            Err(e) => {
                message.set(e);
                return;
            }
        };
        let path = export_path(&rec, kind, range);
        let file = format!(
            "{}-{}.zip",
            if kind == "motor_export" {
                "motor"
            } else {
                "flight"
            },
            rec.trim_end_matches(".db").replace(['.', '/'], "_")
        );
        busy.set(true);
        message.set("Preparing the export…".into());
        spawn(async move {
            let result =
                super::recording_download::download_csv_path_owned(&path, &file, owner).await;
            busy.set(false);
            message.set(result.unwrap_or_else(|e| e));
        });
    };
    rsx! {
        div { "data-review-export": "{recording}", style: "display:grid;gap:6px;border-top:1px solid {theme.border_soft};padding-top:8px;",
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title: "Export".to_owned(), level: 4,
                info: "The motor download includes the thrust curve, raw and calibrated load readings, pressures, temperatures, valve events and merged SD data. It also includes charts, calculated values and the report.\n\nThe flight download includes events, altitude, velocity, GPS readings and plots. The default range includes prediction accuracy when available. Times use UTC.".to_owned()
            }
            label { style: "display:flex;gap:6px;align-items:center;",
                input { r#type: "checkbox", checked: whole(), onchange: move |e| whole.set(e.checked()) }
                if default_from_ms.is_some() { "Default range (burn or launch to touchdown)" } else { "Whole recording" }
            }
            if !whole() {
                div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                    label { "From (UTC) " input { r#type: "datetime-local", step: "1", "aria-label": "Export from (UTC)", value: "{from}", oninput: move |e| from.set(e.value()) } }
                    label { "To (UTC) " input { r#type: "datetime-local", step: "1", "aria-label": "Export to (UTC)", value: "{to}", oninput: move |e| to.set(e.value()) } }
                }
            }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                if motor {
                    button { r#type: "button", class: "gs-btn", "data-export-kind": "motor", disabled: busy(), onclick: move |_| start("motor_export"), "Export motor data (.zip)" }
                }
                if flight {
                    button { r#type: "button", class: "gs-btn", "data-export-kind": "flight", disabled: busy(), onclick: move |_| start("flight_export"), "Export flight summary (.zip)" }
                }
            }
            if !message().is_empty() { p { role: "status", style: "margin:0;", "{message}" } }
        }
    }
}

// ------------------------------------------------------------------ views

#[component]
pub(crate) fn RecordingReviewView(
    theme: ThemeConfig,
    review: Option<Result<RecordingReview, String>>,
    on_close: Option<EventHandler<()>>,
    /// Show the load-cell oscillation review (station-backed reviews only:
    /// the station computes it).
    #[props(default)]
    oscillation: bool,
) -> Element {
    rsx! {
        section { "data-recording-review": "", style: "display:grid;gap:8px;border:1px solid {theme.border};border-radius:10px;padding:10px;min-width:0;",
            div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                h3 { style: "margin:0;flex:1 1 16ch;min-width:0;", "Motor & flight summary" }
                if let Some(close) = on_close {
                    button { r#type: "button", class: "gs-btn", onclick: move |_| close.call(()), "Close" }
                }
            }
            match review {
                None => rsx! { p { role: "status", "Computing the summary…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "Cannot review this recording: {crate::telemetry_dashboard::review_details::read_problem(&e)}" } },
                Some(Ok(r)) => {
                    let caption = recording_caption(&r);
                    let default_from = r.motor.as_ref().and_then(|m| m.window_from_ms);
                    let default_to = r.motor.as_ref().and_then(|m| m.window_to_ms);
                    rsx! {
                        p { style: "margin:0;color:{theme.text_muted};", "{caption}" if r.simulated { {sim_badge(&theme)} } }
                        if let Some(notice) = &r.simulated_notice {
                            p { role: "status", "data-review-notice": "", class: "gs-notice gs-notice--warn", style: "margin:0;", "{notice}" }
                        }
                        if r.motor.is_none() && r.flight.is_none() {
                            p { role: "status", "No motor or flight data in this recording." }
                        }
                        ReviewSections { theme: theme.clone(), show_motor: r.motor.is_some(), show_flight: r.flight.is_some(), igt: r.integrated_ground_test, motor_simulated: r.motor_simulated, flight_simulated: r.flight_simulated, motor: r.motor.clone(), flight: r.flight.clone() }
                        if oscillation && details::has_burn(&r) {
                            super::oscillation_view::OscillationSection { theme: theme.clone(), recording: r.id.clone() }
                        }
                        if let Some(a) = r.prediction_accuracy.clone().filter(|a| {
                            a.kind != "motor" || !r.motor.as_ref().and_then(|m| m.report.as_ref()).is_some_and(|m| m.summary.burn_detected == Some(false))
                        }) {
                            super::prediction_accuracy_view::PredictionAccuracySection { accuracy: a, theme: theme.clone() }
                        }
                        if r.motor.is_some() || r.flight.is_some() {
                            ExportControls { key: "{r.id}", theme: theme.clone(), recording: r.id.clone(), default_from_ms: default_from, default_to_ms: default_to, motor: r.motor.is_some(), flight: r.flight.is_some() }
                        }
                    }
                }
            }
        }
    }
}

/// The review of one recording (any replay id: a capture, a rolling range,
/// `merge-sd.*`, `fire.*`).
#[component]
pub(crate) fn RecordingReviewPanel(
    theme: ThemeConfig,
    recording: String,
    on_close: Option<EventHandler<()>>,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut review = use_signal(|| None::<Result<RecordingReview, String>>);
    let id = recording.clone();
    use_effect(use_reactive!(|id| {
        review.set(None);
        let request = factory.get::<RecordingReview>(&recording_path(&id));
        spawn(async move { review.set(Some(request.await)) });
    }));
    rsx! { RecordingReviewView { theme, review: review(), on_close, oscillation: true } }
}

#[component]
pub(crate) fn LiveReviewView(
    theme: ThemeConfig,
    live: Option<Result<LiveReview, String>>,
) -> Element {
    rsx! {
        section { "data-flight-review": "", style: "display:grid;gap:10px;min-width:0;",
            h2 { style: "margin:0;", "Motor & flight" }
            match live {
                None => rsx! { p { role: "status", "Reading the station…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "Cannot read the motor and flight summary: {crate::telemetry_dashboard::review_details::read_problem(&e)}" } },
                Some(Ok(l)) => {
                    let mode = review_mode(&l.mode_label, Some(&l.mode));
                    rsx! {
                        p { style: "margin:0;color:{theme.text_muted};",
                            "{mode}" if l.firmware_sim { " · simulated firmware" }
                            if l.simulated { {sim_badge(&theme)} }
                        }
                        if let Some(notice) = &l.simulated_notice {
                            p { role: "status", "data-review-notice": "", class: "gs-notice gs-notice--warn", style: "margin:0;", "{notice}" }
                        }
                        match &l.capture {
                            Some(c) => rsx! { p { style: "margin:0;", strong { "Live: " } "{c.label}" if c.open { " (recording)" } else { " (closing)" } } },
                            None => rsx! { p { style: "margin:0;color:{theme.text_muted};", "No launch capture open. The live summary starts at Launch." } },
                        }
                        if l.capture.is_some() {
                            ReviewSections { theme: theme.clone(), show_motor: l.show_motor, show_flight: l.show_flight, igt: l.igt_active, motor_simulated: l.motor_simulated, flight_simulated: l.flight_simulated, motor: l.motor.clone(), flight: l.flight.clone() }
                        }
                        if !l.show_motor && !l.show_flight {
                            p { "This mode shows neither section." }
                        }
                    }
                }
            }
        }
    }
}

/// A saved run opens on the same read-only Replay page as a recording.
#[component]
pub(crate) fn FlightReviewTab(theme: ThemeConfig) -> Element {
    use crate::telemetry_dashboard::{
        neutral_request_owner,
        recording::recording_picker::{Choice, RecordingPicker},
        replay::vehicle_replay::Recording,
    };
    let replay_page = use_context::<crate::telemetry_dashboard::replay::workspace::Navigation>();
    let authority = neutral_request_owner::use_factory();
    let listed = use_resource(move || authority.get::<Vec<Recording>>("/api/recordings"));
    if !authority.current() {
        return neutral_request_owner::retired_notice();
    }
    let catalog = listed.read();
    let rows = catalog
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let titles = rows.clone();
    let choose = rsx! {
        RecordingPicker {
            id:"saved-run-picker", label:"Choose run", runs_only:true, recordings: rows,
            selected:String::new(), loading:catalog.is_none(),
            unavailable:catalog.as_ref().is_some_and(Result::is_err),
            onchoice:move |choice| if let Choice::Recording(id)=choice && authority.current() {
                let label = titles.iter().find(|row|row.id==id).and_then(|row|row.label.clone()).unwrap_or_else(||id.clone());
                replay_page.open(id,label);
            },
        }
    };
    rsx! {
        div { "data-saved-run-view":"", class:"gs26-page", style:"height:100%;width:100%;overflow:auto;box-sizing:border-box;display:grid;grid-template-columns:minmax(0,1fr);gap:12px;align-content:start;min-width:0;color:{theme.text_primary};",
            {choose}
            LiveFlightReview {theme:theme.clone()}
        }
    }
}

#[component]
fn LiveFlightReview(theme: ThemeConfig) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut live = use_signal(|| None::<Result<LiveReview, String>>);
    let mut review_latest = use_signal(|| false);
    use_future(move || async move {
        loop {
            live.set(Some(factory.get::<LiveReview>(LIVE_PATH).await));
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(2_000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    let latest = live().and_then(|l| l.ok()).and_then(|l| {
        l.latest_capture_id
            .clone()
            .zip(l.latest_capture_label.clone())
    });
    rsx! {
        div { style: "display:grid;gap:12px;min-width:0;",
            super::burn_report_view::BurnReportsPanel { theme: theme.clone() }
            LiveReviewView { theme: theme.clone(), live: live() }
            if let Some((id, label)) = latest {
                div { style: "display:grid;gap:8px;",
                    div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                        span { "Newest saved launch capture: " strong { "{label}" } }
                        button { r#type: "button", class: "gs-btn", "aria-expanded": review_latest(), onclick: move |_| review_latest.set(!review_latest()),
                            if review_latest() { "Hide its summary" } else { "Review and export it" } }
                    }
                    if review_latest() {
                        RecordingReviewPanel { key: "{id}", theme: theme.clone(), recording: id.clone(), on_close: move |_| review_latest.set(false) }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

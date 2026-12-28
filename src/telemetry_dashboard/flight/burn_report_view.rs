//! Burn reports (GroundStation26 `docs/apogee-planner.md` section 8): after
//! every burn the station measures the thrust from the stand load cells, first
//! provisionally from its own telemetry and then finally once the DAQ SD
//! launch file is merged. Reports the station marks simulated (a simulated
//! data source; never the mode alone: HITL on hardware is real) are marked
//! and stay out of the motor fit.
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutSeries, ReadoutSource, StaticReadout, XFormat, plot_rect,
};
use crate::telemetry_dashboard::review_details;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

mod presentation;
pub(crate) use presentation::{
    environment_notes, environment_rows, phase_notes, phase_rows, report_sections, summary_metrics,
};
mod catalog;
pub(crate) mod channels;
mod reader;
pub(in crate::telemetry_dashboard) use reader::forget_deleted_reports;

pub(crate) const LIST_PATH: &str = "/api/burn_reports";

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Summary {
    pub id: String,
    /// None for a live provisional report (no saved capture yet).
    pub capture_id: Option<String>,
    pub capture_label: String,
    pub status: String,
    pub simulated: bool,
    pub mode: String,
    pub created_ms: i64,
    pub burn_detected: Option<bool>,
    pub total_impulse_ns: Option<f64>,
    pub burn_time_s: Option<f64>,
    pub peak_thrust_n: Option<f64>,
    pub flags: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct List {
    pub reports: Vec<catalog::Card>,
    /// Burns the station could make no report of, each with its reason.
    pub missing: Vec<Missing>,
}

/// A burn without a report (GroundStation26 `burn_report/missing.rs`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Missing {
    pub id: String,
    pub capture_label: String,
    pub simulated: bool,
    /// The station's sentence, shown as it is.
    pub text: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Chamber {
    pub valid: bool,
    pub peak_psi: Option<f64>,
    pub mean_psi: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Coverage {
    pub daq_sd: Option<bool>,
    pub gs_telemetry: Option<bool>,
    pub daq_rows: Option<u64>,
    pub gs_rows: Option<u64>,
    /// An HTFP SD launch file is merged.
    pub htfp_sd: Option<bool>,
    pub htfp_rows: Option<u64>,
    /// The HTFP live stream supplied samples (no HTFP SD file merged yet).
    pub htfp_live: Option<bool>,
    pub htfp_live_rows: Option<u64>,
}

/// Where each trace came from (`trace_sources`): source codes in the
/// station's order (`daq_sd`, `htfp_sd`, `daq_telemetry`,
/// `valve_board_telemetry`, `htfp_live`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct TraceSources {
    pub kg1000: Vec<String>,
    pub kg50: Vec<String>,
    pub tank: Vec<String>,
    pub chamber: Vec<String>,
}

/// A `trace_sources` code as a name.
pub(crate) fn trace_source_name(source: &str) -> &str {
    match source {
        "daq_sd" => "DAQ SD file",
        "htfp_sd" => "HTFP SD file",
        "daq_telemetry" => "DAQ telemetry",
        "valve_board_telemetry" => "Valve Board telemetry",
        "htfp_live" => "HTFP live stream",
        other => other,
    }
}

/// The fire's one tank PT (`tank_pressure_source`, the station's
/// `tank_source.rs` rule, the same live and after the fire): which and why.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct TankSource {
    /// `valve_board`, `htfp` or `none`.
    pub source: String,
    pub reason: String,
    pub valve_board: String,
    pub htfp: String,
    pub secondary: Option<String>,
    /// A Valve Board PT that is not healthy is used: its readings are suspect.
    pub tank_pt_suspect: bool,
}

/// The fire's one combustion chamber PT (`chamber_pressure_source`, the
/// station's `chamber_source.rs` rule, the same live and after the fire):
/// which and why.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ChamberSource {
    /// `daq`, `htfp` or `none`.
    pub source: String,
    pub reason: String,
    pub daq: String,
    pub htfp: String,
    pub secondary: Option<String>,
    /// A DAQ chamber PT that is not healthy is used: its readings are suspect.
    pub chamber_pt_suspect: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Flag {
    pub code: String,
    pub severity: String,
    pub message: String,
}

/// A time the station marks on a burn's charts (GroundStation26
/// `burn_report/phases.rs` `Marker`); drawn as given.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PhaseMarker {
    pub t_s: Option<f64>,
    pub label: String,
    pub kind: String,
}

/// One channel's change point (GroundStation26 `phases::Evidence`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PhaseEvidence {
    pub channel: String,
    pub knee_s: f64,
    pub slope_before: f64,
    pub slope_after: f64,
    pub fit_gain: f64,
    pub used: bool,
    pub note: String,
}

/// The burn's phases as the station detected them (GroundStation26
/// `burn_report/phases.rs` `BurnPhases`; docs/apogee-planner.md 8.1).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Phases {
    pub detector_version: u32,
    pub ignition_s: Option<f64>,
    pub liquid_start_s: Option<f64>,
    pub transition_s: Option<f64>,
    pub transition_sigma_s: Option<f64>,
    pub burnout_s: Option<f64>,
    pub tank_empty_s: Option<f64>,
    pub total_burn_s: Option<f64>,
    pub liquid_burn_s: Option<f64>,
    pub vapor_burn_s: Option<f64>,
    pub liquid_impulse_ns: Option<f64>,
    pub vapor_impulse_ns: Option<f64>,
    pub liquid_impulse_fraction: Option<f64>,
    pub liquid_avg_thrust_n: Option<f64>,
    pub vapor_avg_thrust_n: Option<f64>,
    pub tank_psi_at_transition: Option<f64>,
    pub confidence: f64,
    pub confidence_label: String,
    pub channels: Vec<String>,
    pub evidence: Vec<PhaseEvidence>,
    pub notes: Vec<String>,
    pub markers: Vec<PhaseMarker>,
}

/// The conditions at the fire (GroundStation26 `burn_report::Environment`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Environment {
    pub fill_kg: Option<f64>,
    pub tank_psi_at_ignition: Option<f64>,
    pub n2o_temp_c: Option<f64>,
    pub n2o_temp_source: Option<String>,
    pub ambient_c: Option<f64>,
    pub ambient_pa: Option<f64>,
    pub ambient_source: Option<String>,
}

/// The station's phase markers as (t, label) chart markers.
pub(crate) fn phase_markers(phases: Option<&Phases>) -> Vec<(f64, String)> {
    phases
        .map(|p| {
            p.markers
                .iter()
                .filter_map(|m| {
                    m.t_s
                        .filter(|v| v.is_finite())
                        .map(|t| (t, m.label.clone()))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Report {
    #[serde(flatten)]
    pub summary: Summary,
    pub curve: Vec<[f64; 2]>,
    pub average_thrust_n: Option<f64>,
    pub impulse_sigma_ns: Option<f64>,
    pub propellant_consumed_kg: Option<f64>,
    pub isp_s: Option<f64>,
    pub fill_at_ignition_kg: Option<f64>,
    pub fill_after_kg: Option<f64>,
    pub ignition_ms: i64,
    pub ignition_source: String,
    pub tank_psi_at_ignition: Option<f64>,
    pub tank_psi_end: Option<f64>,
    pub burn_end_s: Option<f64>,
    pub oxidizer_kg: Option<f64>,
    pub fuel_kg: Option<f64>,
    pub of_ratio: Option<f64>,
    pub kg1000_impulse_ns: f64,
    pub kg50_term_ns: f64,
    pub chamber: Option<Chamber>,
    pub coverage: Coverage,
    pub quality_flags: Vec<Flag>,
    pub archive_id: Option<String>,
    /// A thrust load cell was over range for longer than the curve bridges:
    /// the impulse is a lower bound.
    pub impulse_lower_bound: bool,
    /// Unbridged over-range time of the thrust load cells in the window, s.
    pub over_range_gap_s: f64,
    /// Why the recording lacks a part of the burn (the station's sentence):
    /// total impulse, burn time and peak thrust are then lower bounds.
    pub incomplete: Option<String>,
    /// Highest ox tank pressure around the burn, psig.
    pub tank_psi_max: Option<f64>,
    pub phases: Option<Phases>,
    pub environment: Environment,
    pub tank_pressure_source: Option<TankSource>,
    /// The other tank PT, shown beside the chosen one (never combined).
    pub tank_secondary_curve: Vec<[f64; 2]>,
    pub chamber_pressure_source: Option<ChamberSource>,
    /// The other chamber PT, shown beside the chosen one (never combined).
    pub chamber_secondary_curve: Vec<[f64; 2]>,
    /// No KG50 data (an HTFP without a calibrated 50 kg cell): thrust from
    /// KG1000 alone, no fill reading or masses derived from it.
    pub kg50_absent: bool,
    pub trace_sources: TraceSources,
    /// Where the measured thrust comes from and its label, and the model
    /// prediction against the measured burn (GroundStation26 `comparison`).
    pub measured_thrust_source: String,
    pub measured_thrust_label: String,
    pub comparison: Vec<super::motor_prediction_view::ComparisonRow>,
    /// Per channel: sources, rates and the gaps no source covers.
    pub channels: Vec<channels::ChannelRecord>,
}

pub(crate) fn impulse_text(r: &Report) -> String {
    let Some(impulse) = r.summary.total_impulse_ns else {
        return String::new();
    };
    let bound = if r.impulse_lower_bound { "≥ " } else { "" };
    let uncertainty = r
        .impulse_sigma_ns
        .map(|sigma| format!(" ± {sigma:.0}"))
        .unwrap_or_default();
    format!("{bound}{impulse:.0}{uncertainty} N·s")
}

pub(crate) fn over_range_row(r: &Report) -> Option<(String, String)> {
    (r.over_range_gap_s > 0.0).then(|| {
        (
            "Thrust data gap".into(),
            format!("{:.3} s", r.over_range_gap_s),
        )
    })
}

pub(crate) fn detail_path(id: &str) -> String {
    format!("{LIST_PATH}/{}", encode_segment(id))
}

/// Percent-encode a path segment (ids are station-made but may hold spaces).
pub(crate) fn encode_segment(id: &str) -> String {
    id.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn status_badge(status: &str) -> Option<&'static str> {
    match status {
        "final" => Some("FINAL"),
        "provisional" => Some("PROVISIONAL"),
        _ => None,
    }
}

/// Keep the flag and its severity when the source caption repeats it verbatim.
pub(super) fn distinct_caption(report: &Report) -> Option<&str> {
    let label = report.measured_thrust_label.trim();
    (!label.is_empty()
        && !report
            .quality_flags
            .iter()
            .any(|flag| flag.message.trim() == label))
    .then_some(label)
}

pub(crate) fn severity_class(severity: &str) -> &'static str {
    match severity {
        "bad" => "gs-notice gs-notice--danger",
        "warn" => "gs-notice gs-notice--warn",
        _ => "gs-notice",
    }
}

/// SVG polyline points for a thrust curve in a `w` x `h` box (y up), plus the axis maxima.
pub(crate) fn polyline(curve: &[[f64; 2]], w: f64, h: f64) -> (String, f64, f64) {
    let t_max = curve.iter().map(|p| p[0]).fold(0.0_f64, f64::max).max(1e-6);
    let f_max = curve.iter().map(|p| p[1]).fold(0.0_f64, f64::max).max(1e-6);
    (polyline_in(curve, (0.0, t_max), f_max, w, h), t_max, f_max)
}

/// The curve's points with `t0..t1` across the plot (the zoomed part, when zoomed).
pub(crate) fn polyline_in(
    curve: &[[f64; 2]],
    (t0, t1): (f64, f64),
    f_max: f64,
    w: f64,
    h: f64,
) -> String {
    let span = (t1 - t0).max(1e-9);
    curve
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| {
            format!(
                "{:.1},{:.1}",
                (p[0] - t0) / span * w,
                h - p[1].max(0.0) / f_max * h
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The station's PT source codes (`tank_pressure_source` /
/// `chamber_pressure_source` `source` and `secondary`) as names.
pub(crate) fn pt_source_name(source: &str) -> &str {
    match source {
        "valve_board" => "Valve Board PT",
        "daq" => "DAQ PT",
        "htfp" => "HTFP PT",
        "none" => "none",
        other => other,
    }
}

fn selected_detail(id: &str, report: Report) -> Result<Report, String> {
    if report.summary.id == id {
        Ok(report)
    } else {
        Err("This report belongs to another selection.".to_owned())
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn BurnReportsPanel(
    theme: super::layout::ThemeConfig,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut reader = reader::use_reader(factory);
    use_future(move || async move {
        loop {
            let revision = reader.peek().index_revision;
            let reply = factory.get_archive::<List>(LIST_PATH).await;
            reader.write().receive_list(revision, reply);
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(10_000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    });
    let mut open = move |id: String| {
        let revision = reader.write().open(id.clone());
        let request = factory.get_archive::<Report>(&detail_path(&id));
        spawn(async move {
            let reply = request.await;
            reader.write().receive_detail(revision, &id, reply);
        });
    };
    let current = reader.read();
    rsx! {
        BurnReportsView { theme, list: current.list.clone(), detail: current.detail.clone(),
            selected: current.selected.clone(), on_open: move |id: String| open(id),
            on_back: move |_| reader.write().close() }
    }
}

const REPORT_CHOICE_CSS: &str = include_str!("burn_report_view/catalog.css");

#[component]
pub(super) fn BurnReportsView(
    theme: super::layout::ThemeConfig,
    list: Option<Result<List, String>>,
    detail: Option<Result<Report, String>>,
    selected: Option<String>,
    on_open: EventHandler<String>,
    on_back: Option<EventHandler<()>>,
) -> Element {
    // Older detail responses can omit a status already supplied by the index.
    let detail = detail.map(|result| {
        result.map(|mut report| {
            if report.summary.burn_detected.is_none() {
                report.summary.burn_detected = list
                    .as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .and_then(|l| l.reports.iter().find(|s| s.id == report.summary.id))
                    .and_then(|s| s.burn_detected);
            }
            report
        })
    });
    rsx! {
        section { class: "gs26-burn-reports", "data-burn-reports": "", style: "display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-2);min-width:0;",
            style { {REPORT_CHOICE_CSS} }
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title:"Saved reports".to_string(),
                info:"Choose a report to see its saved measurements. A provisional report may change when the station receives the board data.".to_string(),
            }
            if selected.is_none() {
                if let Some(Ok(l)) = &list {
                    for (missing_key, m) in crate::telemetry_dashboard::list_keys::keyed(l.missing.iter(), |m| m.id.clone()) {
                        p { key: "{missing_key}", role: "status", class: "gs-notice gs-notice--warn", "data-burn-missing": "{m.id}", style: "margin:0;",
                            if m.simulated { "SIMULATED " }
                            "{m.capture_label}: {m.text}"
                        }
                    }
                }
                match list {
                    None => rsx! { p { role:"status", "Reading saved reports…" } },
                    Some(Err(e)) => rsx! { p { role:"status", class:"gs-notice gs-notice--warn", "{e}" } },
                    Some(Ok(l)) if l.reports.is_empty() && !l.missing.is_empty() => rsx! {},
                    Some(Ok(l)) if l.reports.is_empty() => rsx! { p { role:"status", "No saved reports yet." } },
                    Some(Ok(l)) => rsx! { catalog::Catalog { cards:l.reports, on_open } },
                }
            } else {
                if let Some(back)=on_back {
                    button { r#type:"button", class:"gs-btn gs-btn--ghost", style:"justify-self:start;", "data-archive-back":"",
                        onclick:move |_|back.call(()), "All reports" }
                }
                match detail {
                    None => rsx! { p { role: "status", "Reading the report…" } },
                    Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "{e}" } },
                    Some(Ok(report)) => rsx! { BurnReportDetail { theme: theme.clone(), report } },
                }
            }
        }
    }
}

#[component]
fn Badges(status: String, simulated: bool) -> Element {
    let label = status_badge(&status);
    rsx! {
        if let Some(label) = label {
            span { "data-burn-status": "{label}", class: "gs-badge", "{label}" }
        }
        if simulated {
            span { "data-burn-simulated": "", class: "gs-badge gs-badge--warn", "SIMULATED" }
        }
    }
}

/// A thrust curve, with the station's markers (t s, label) as dashed lines.
#[component]
pub(super) fn ThrustPlot(
    curve: Vec<[f64; 2]>,
    theme: super::layout::ThemeConfig,
    #[props(default)] markers: Vec<(f64, String)>,
) -> Element {
    let (w, h) = (600.0, 220.0);
    let (_, t_max, f_max) = polyline(&curve, w, h);
    let zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    let (t0, t1) = zoom.visible((0.0, t_max));
    let points = polyline_in(&curve, (t0, t1), f_max, w, h);
    let tick = |v: f64| {
        crate::telemetry_dashboard::graph_zoom::x_label_text(v, (t0, t1), (0.0, t_max), |v| {
            if v == 0.0 {
                "0".to_string()
            } else {
                format!("{v:.1}")
            }
        })
    };
    let marks = review_details::markers::layout(markers, t0, t1, w);
    let readout = ReadoutSource::of(StaticReadout {
        x_label: "Time".to_string(),
        x_format: XFormat::Seconds,
        series: vec![
            ReadoutSeries::new("Thrust", "N", &theme.info_accent).with_linear(
                curve
                    .iter()
                    .filter(|p| p[0].is_finite() && p[1].is_finite())
                    .map(|p| (p[0], p[1])),
                (t0, t1, 0.0, f_max),
            ),
        ],
    });
    rsx! {
        figure { style: "margin:0;min-width:0;width:100%;",
            figcaption { "Thrust (N)" }
            // The SVG draws only lines, stretched to the plot's box (the readout and zoom
            // measure that box on screen). Its numbers are page text beside and over it,
            // so they keep the reader's text size at any width.
            div { "data-thrust-axes": "", style: "display:grid;grid-template-columns:auto minmax(0,1fr);column-gap:var(--gs-space-1);font-size:var(--gs-text-sm);line-height:1.2;color:{theme.text_muted};font-variant-numeric:tabular-nums;",
                span { style: "align-self:start;white-space:nowrap;", "{f_max:.0} N" }
                div { class: "gs26-readout-host", style: "position:relative;min-width:0;",
                    svg { "data-thrust-plot": "", view_box: "0 0 {w} {h}", preserve_aspect_ratio: "none", width: "100%", role: "img",
                        "aria-label": "Thrust curve, peak {f_max:.0} N over {t_max:.1} s",
                        style: "display:block;width:100%;height:auto;aspect-ratio:{w}/{h};overflow:visible;background:{theme.panel_background};",
                        {plot_rect(PlotBox::new(0.0, 0.0, w, h))}
                        {zoom.clip(PlotBox::new(0.0, 0.0, w, h))}
                        line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", vector_effect: "non-scaling-stroke" }
                        line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", vector_effect: "non-scaling-stroke" }
                        for (marker_key, mark) in crate::telemetry_dashboard::list_keys::keyed(&marks, |m| m.number.to_string()) {
                            line { key: "{marker_key}", "data-thrust-marker": "{mark.label}", x1: "{mark.x:.1}", y1: "0", x2: "{mark.x:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", stroke_dasharray: "3 3", vector_effect: "non-scaling-stroke" }
                        }
                        polyline { points: "{points}", fill: "none", stroke: "{theme.info_accent}", stroke_width: "2", vector_effect: "non-scaling-stroke", clip_path: "{zoom.clip_url()}" }
                    }
                    for (marker_key, mark) in crate::telemetry_dashboard::list_keys::keyed(&marks, |m| m.number.to_string()) {
                        if let Some(y) = mark.number_y {
                            span { key: "{marker_key}", "data-thrust-marker-number": "{mark.number}", "aria-hidden": "true",
                                style: "position:absolute;left:{mark.number_x / w * 100.0:.2}%;top:calc({(y - 15) / 18} * 1.2em);transform:translateX(-50%);pointer-events:none;",
                                "{mark.number}"
                            }
                        }
                    }
                    GraphReadout { source: readout }
                    crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "", label: "Thrust curve", view: zoom, domain: (0.0, t_max) }
                }
                span {}
                div { style: "display:flex;justify-content:space-between;gap:var(--gs-space-2);",
                    span { "{tick(t0)} s" }
                    span { "{tick(t1)} s" }
                }
            }
            div { style: "text-align:center;", "Time (s)" }
            {review_details::markers::captions(&marks)}
        }
    }
}

#[component]
fn BurnReportDetail(theme: super::layout::ThemeConfig, report: Report) -> Element {
    let s = &report.summary;
    if s.burn_detected == Some(false) {
        return rsx! { article { "data-burn-report": "{s.id}", p { "No burn detected" } } };
    }
    let metrics = summary_metrics(&report);
    let sections = presentation::sections(&report);
    let has_flags = report.quality_flags.iter().any(|f| {
        !f.message.trim().is_empty() && report.incomplete.as_deref() != Some(f.message.as_str())
    });
    if metrics.is_empty()
        && sections.is_empty()
        && report.curve.is_empty()
        && !has_flags
        && !report
            .comparison
            .iter()
            .any(|r| !super::motor_prediction_view::comparison_readings(r).is_empty())
    {
        // Opening a report replaces the card grid. Keep the selection's own
        // metadata visible even if the saved report contains no measurements.
        return rsx! {
            if !s.capture_label.trim().is_empty() || status_badge(&s.status).is_some() || s.simulated {
                div { class: "gs26-saved-report", "data-report-selection": "{s.id}",
                    if !s.capture_label.trim().is_empty() { strong { "{s.capture_label}" } }
                    Badges { status: s.status.clone(), simulated: s.simulated }
                }
            }
            article { "data-burn-report": "{s.id}", p { "No measurements were saved in this report." } }
        };
    }
    let mode = s.mode.replace('_', " ");
    rsx! {
        article { "data-burn-report": "{s.id}", class: "gs26-saved-report",
            h4 { style: "margin:0;",
                Badges { status: s.status.clone(), simulated: s.simulated }
                " {s.capture_label}"
                if !mode.trim().is_empty() { " ({mode})" }
            }
            // The station's sentence when the recording ends in the burn:
            // first, since it decides how every value below is read.
            if let Some(why) = report.incomplete.as_ref().filter(|w| !w.trim().is_empty()) {
                p { role: "status", class: "gs-notice gs-notice--danger", "data-burn-incomplete": "", style: "margin:0;max-width:80ch;", "{why}" }
            }
            {review_details::metrics(metrics)}
            {presentation::render_sections(sections)}
            if let Some(label) = distinct_caption(&report) {
                p { "data-measured-label": "", style: "margin:0;max-width:80ch;", "{label}" }
            }
            if !report.curve.is_empty() {
                ThrustPlot { curve: report.curve.clone(), theme: theme.clone(), markers: phase_markers(report.phases.as_ref()) }
            }
            super::motor_prediction_view::ComparisonTable { rows: report.comparison.clone(), label: String::new(), theme: theme.clone() }
            {review_details::section("Review", Vec::new(), presentation::review_notes(&report))}
            if has_flags {
                ul { "data-burn-flags": "",
                    for (flag_key, f) in crate::telemetry_dashboard::list_keys::keyed(report.quality_flags.iter().filter(|f| !f.message.trim().is_empty() && report.incomplete.as_deref() != Some(f.message.as_str())), |f| f.code.clone()) {
                        li { key: "{flag_key}", class: severity_class(&f.severity), "data-flag": "{f.code}", "{f.message}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(status: &str, simulated: bool) -> Report {
        serde_json::from_value(json!({
            "id": "burn-1", "capture_id": "launch/2026-11-16", "capture_label": "Test fire 2026-11-16",
            "status": status, "simulated": simulated, "mode": "test_fire", "created_ms": 1,
            "total_impulse_ns": 9192.0, "burn_time_s": 5.65, "peak_thrust_n": 3295.0, "flags": ["kg1000_open_lead"],
            "curve": [[0.0, 0.0], [0.8, 3295.0], [5.0, 400.0], [7.5, 0.0]],
            "average_thrust_n": 1627.0, "impulse_sigma_ns": 900.0, "propellant_consumed_kg": null, "isp_s": 140.0,
            "fill_at_ignition_kg": 5.65, "chamber": {"valid": false},
            "coverage": {"daq_sd": status == "final", "gs_telemetry": true, "daq_rows": 1000, "gs_rows": 400},
            "quality_flags": [{"code": "kg1000_open_lead", "severity": "bad", "message": "KG1000 open lead 0-0.65 s"},
                              {"code": "gap_closing", "severity": "info", "message": "Gap-closing transient bridged"}],
            "archive_id": "2026-11-16_static"
        }))
        .unwrap()
    }

    #[test]
    fn decodes_flattened_summary_and_formats() {
        let r = report("final", false);
        assert_eq!(r.summary.total_impulse_ns, Some(9192.0));
        assert_eq!(r.curve.len(), 4);
        assert_eq!(impulse_text(&r), "9192 ± 900 N·s");
        assert!(over_range_row(&r).is_none());
        let page = render(List::default(), Some(r.clone()));
        assert!(!page.contains("Propellant consumed") && !page.contains("not valid"));
        let mut over = r.clone();
        over.impulse_lower_bound = true;
        over.over_range_gap_s = 0.125;
        assert_eq!(impulse_text(&over), "≥ 9192 ± 900 N·s");
        assert_eq!(
            over_range_row(&over),
            Some(("Thrust data gap".into(), "0.125 s".into()))
        );
        let page = render(List::default(), Some(over));
        assert!(page.contains("a lower bound because a thrust load cell exceeded its range"));
        // A recording that ends in the burn: the station's sentence first,
        // once, and peak thrust and burn time as lower bounds.
        let mut cut = r.clone();
        cut.impulse_lower_bound = true;
        let why = "Not the whole burn was recorded: the last reading of the 1000 kg cell is at T+2.00 s with 700 kg still on it. Total impulse, burn time and peak thrust are at least the values shown.";
        cut.incomplete = Some(why.into());
        cut.quality_flags.insert(
            0,
            serde_json::from_value(
                json!({"code": "burn_not_fully_recorded", "severity": "bad", "message": why}),
            )
            .unwrap(),
        );
        let page = render(List::default(), Some(cut));
        assert_eq!(page.matches(why).count(), 1, "{page}");
        assert!(page.contains("data-burn-incomplete"), "{page}");
        assert!(
            page.contains("≥ 3295 N") && page.contains("≥ 5.65 s"),
            "{page}"
        );
        assert!(page.contains("notes on this report say why"), "{page}");
        let empty: Report = serde_json::from_value(json!({})).unwrap();
        // A live provisional report has no capture yet: the list still decodes.
        let live: List = serde_json::from_value(
            json!({"reports": [{"id": "live-3", "capture_id": null, "status": "provisional"}]}),
        )
        .unwrap();
        assert_eq!(live.reports[0].capture_id, None);
        assert!(empty.curve.is_empty());
        let (points, t, f) = polyline(&r.curve, 100.0, 50.0);
        assert_eq!((t, f), (7.5, 3295.0));
        assert!(
            points.starts_with("0.0,50.0 ") && points.ends_with("100.0,50.0"),
            "{points}"
        );
        assert_eq!(detail_path("a b/c"), "/api/burn_reports/a%20b%2Fc");
        assert_eq!(status_badge("final"), Some("FINAL"));
        assert_eq!(status_badge("provisional"), Some("PROVISIONAL"));
        assert_eq!(status_badge(""), None);
        assert_eq!(status_badge("unknown"), None);
    }

    /// An HTFP-only fire without a KG50: the report says where each trace
    /// came from and that there is no fill reading.
    #[test]
    fn htfp_only_reports_name_their_trace_sources() {
        let r: Report = serde_json::from_value(json!({
            "id": "live-1", "status": "provisional", "total_impulse_ns": 10780.0,
            "kg50_absent": true,
            "coverage": {"htfp_live": true, "htfp_live_rows": 5000},
            "trace_sources": {"kg1000": ["htfp_live"], "kg50": [],
                "tank": ["valve_board_telemetry"], "chamber": ["htfp_live"]}
        }))
        .unwrap();
        let page = render(List::default(), Some(r));
        for text in [
            "No KG50 reading",
            "HTFP live stream",
            "5000 rows",
            "KG1000 source",
            "Valve Board telemetry",
            "Chamber trace source",
        ] {
            assert!(page.contains(text), "{text} missing: {page}");
        }
        assert!(!page.contains("KG50 source") && !page.contains("Fill at ignition"));
        let old: Report = serde_json::from_value(json!({"id": "x"})).unwrap();
        assert!(!render(List::default(), Some(old)).contains("Measurement sources"));
    }

    #[test]
    fn sparse_coverage_preserves_counts_without_assuming_availability() {
        let report: Report = serde_json::from_value(json!({"coverage": {
            "daq_rows": 0,
            "gs_rows": 1,
            "htfp_sd": false, "htfp_rows": 12,
            "htfp_live": true
        }}))
        .unwrap();
        let sections = presentation::sections(&report);
        let (_, rows, _) = sections
            .iter()
            .find(|(title, _, _)| *title == "Measurement sources")
            .unwrap();
        assert_eq!(
            rows,
            &[
                ("DAQ SD file".into(), "0 rows".into()),
                ("Station telemetry".into(), "1 row".into()),
                ("HTFP live stream".into(), "Available".into()),
            ]
        );

        let sparse: Report =
            serde_json::from_value(json!({"coverage": {"htfp_rows": 12}})).unwrap();
        let page = render(List::default(), Some(sparse));
        assert!(page.contains("HTFP SD file") && page.contains("12 rows"));
        for absent in [
            "Station telemetry",
            "DAQ SD file",
            "HTFP live stream",
            "Available",
        ] {
            assert!(!page.contains(absent), "{absent} in {page}");
        }
        let empty: Report = serde_json::from_value(json!({"coverage": {}})).unwrap();
        assert!(!render(List::default(), Some(empty)).contains("Measurement sources"));
    }

    fn listed_card(summary: &Summary) -> catalog::Card {
        serde_json::from_value(serde_json::to_value(summary).unwrap()).unwrap()
    }

    fn render(list: List, detail: Option<Report>) -> String {
        let selected = detail.as_ref().map(|d| d.summary.id.clone());
        let mut dom = VirtualDom::new_with_props(
            |(list, detail, selected): (List, Option<Report>, Option<String>)| {
                rsx! {
                    BurnReportsView { theme: super::super::layout::ThemeConfig::default(), list: Some(Ok(list)), detail: detail.map(Ok), selected, on_open: |_| {} }
                }
            },
            (list, detail, selected),
        );
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn provisional_and_final_badges_and_simulated() {
        let prov = report("provisional", true);
        let page = render(
            List {
                reports: vec![listed_card(&prov.summary)],
                ..List::default()
            },
            Some(prov),
        );
        assert!(
            page.contains("PROVISIONAL") && page.contains("SIMULATED"),
            "{page}"
        );
        assert!(page.contains("Provisional: computed from the station"));
        assert!(page.contains("data-thrust-plot"));
        assert!(page.contains("KG1000 open lead 0-0.65 s"));
        let fin = report("final", false);
        let page = render(
            List {
                reports: vec![listed_card(&fin.summary)],
                ..List::default()
            },
            Some(fin),
        );
        assert!(
            page.contains("FINAL") && !page.contains("SIMULATED") && !page.contains("Provisional:"),
            "{page}"
        );
        assert!(render(List::default(), None).contains("No saved reports yet."));
        // A burn without a report: the station's sentence, not "no reports".
        let list: List = serde_json::from_value(json!({"reports": [], "missing": [{
            "id": "launch.x", "capture_id": "x", "capture_label": "Fire 3", "simulated": false,
            "reason": "r", "text": "No burn report: r. The recording and its raw data are kept."}]}))
        .unwrap();
        let page = render(list, None);
        assert!(
            page.contains("Fire 3: No burn report: r. The recording and its raw data are kept."),
            "{page}"
        );
        assert!(page.contains("data-burn-missing"), "{page}");
        assert!(!page.contains("No saved reports yet."));
    }

    /// The fire's tank and chamber PT sources: which the station used, why,
    /// and which it shows as the secondary trace, as it says.
    #[test]
    fn tank_and_chamber_pt_sources_are_shown_as_the_station_chose_them() {
        let mut v = serde_json::to_value(report("final", false)).unwrap();
        v["tank_pressure_source"] = json!({"source": "valve_board", "reason": "Valve Board PT present and healthy",
            "valve_board": "healthy", "htfp": "disabled_at_source", "secondary": null, "tank_pt_suspect": false});
        v["chamber_pressure_source"] = json!({"source": "htfp",
            "reason": "DAQ chamber PT no signal (no pressure rise in the burn); using the HTFP chamber PT",
            "daq": "no_signal", "htfp": "healthy", "secondary": "daq", "chamber_pt_suspect": false});
        v["chamber_secondary_curve"] = json!([[0.0, 1.0], [0.1, 1.2]]);
        let r: Report = serde_json::from_value(v).unwrap();
        assert_eq!(r.chamber_secondary_curve.len(), 2);
        let page = render(List::default(), Some(r));
        for text in [
            "Tank pressure source",
            "Valve Board PT",
            "Chamber pressure source",
            "HTFP PT",
            "Chamber secondary source",
            "DAQ PT",
        ] {
            assert!(page.contains(text), "{text} missing");
        }
        for note in [
            "Valve Board PT present and healthy",
            "DAQ chamber PT no signal (no pressure rise in the burn); using the HTFP chamber PT",
        ] {
            let (before, after) = page.split_once(note).expect("station reason");
            assert!(
                before.rfind("<p").unwrap() > before.rfind("<dd").unwrap()
                    && after.starts_with("</p>")
            );
        }
        let old = render(List::default(), Some(report("final", false)));
        assert!(!old.contains("Tank pressure source") && !old.contains("Chamber pressure source"));
    }

    /// The station's burn phases: rows from its fields, its markers drawn on
    /// the thrust curve as given; a report without phases shows neither.
    #[test]
    fn phases_environment_and_markers_come_from_the_station() {
        let mut v = serde_json::to_value(report("final", false)).unwrap();
        v["tank_psi_max"] = json!(404.8);
        v["tank_psi_at_ignition"] = json!(404.1);
        v["environment"] = json!({"fill_kg": 5.65, "tank_psi_at_ignition": 404.1, "n2o_temp_c": -3.1,
            "n2o_temp_source": "saturation", "ambient_c": 12.0, "ambient_pa": 98000.0, "ambient_source": "applied plan weather"});
        v["phases"] = json!({"detector_version": 1, "ignition_s": 0.15, "transition_s": 2.83, "transition_sigma_s": 0.1,
            "burnout_s": 5.9, "tank_empty_s": 7.15, "total_burn_s": 5.75, "liquid_burn_s": 2.68, "vapor_burn_s": 3.07,
            "liquid_impulse_ns": 6531.3, "vapor_impulse_ns": 2567.7, "liquid_impulse_fraction": 0.718,
            "liquid_avg_thrust_n": 2437.0, "vapor_avg_thrust_n": 836.4, "tank_psi_at_transition": 308.8,
            "confidence": 0.65, "confidence_label": "medium", "channels": ["tank", "thrust"],
            "evidence": [{"channel": "tank", "knee_s": 2.83, "used": true}, {"channel": "thrust", "knee_s": 1.24, "used": false, "note": "no clear knee"}],
            "notes": ["no chamber pressure"],
            "markers": [{"t_s": 2.83, "label": "liquid → vapour", "kind": "transition"}, {"t_s": 5.9, "label": "burnout", "kind": "burnout"}]});
        let r: Report = serde_json::from_value(v).unwrap();
        let rows = phase_rows(r.phases.as_ref());
        for (label, value) in [
            ("Liquid to vapour", "T+2.83 s ± 0.10 s"),
            ("Transition confidence", "medium"),
            ("Tank pressure at transition", "309 psi"),
            ("Total burn time", "5.75 s"),
            ("Liquid burn time", "2.68 s"),
            ("Vapour burn time", "3.07 s"),
            ("Liquid impulse", "6531 N·s"),
            ("Vapour impulse", "2568 N·s"),
            ("Liquid share of impulse", "72 %"),
            ("Average liquid thrust", "2437 N"),
            ("Average vapour thrust", "836 N"),
        ] {
            assert!(rows.contains(&(label.into(), value.into())), "{label}");
        }
        assert_eq!(
            phase_notes(r.phases.as_ref()),
            vec!["no chamber pressure", "Transition based on tank."]
        );
        assert_eq!(
            environment_rows(&r.environment),
            vec![
                ("Nitrous oxide at ignition".into(), "-3.1 °C".into()),
                ("Ambient temperature".into(), "12.0 °C".into()),
                ("Ambient pressure".into(), "98.0 kPa".into()),
            ]
        );
        assert_eq!(
            environment_notes(&r.environment),
            vec![
                "Nitrous oxide temperature source: saturation.",
                "Ambient conditions source: applied plan weather."
            ]
        );
        let page = render(
            List {
                reports: vec![listed_card(&r.summary)],
                ..List::default()
            },
            Some(r.clone()),
        );
        assert!(
            page.contains("data-thrust-marker=\"liquid → vapour\"")
                && page.contains("data-thrust-marker=\"burnout\""),
            "{page}"
        );
        // An older report (no phases): no phase rows, no markers.
        let old = report("final", false);
        assert!(phase_rows(old.phases.as_ref()).is_empty());
        assert!(
            !render(
                List {
                    reports: vec![listed_card(&old.summary)],
                    ..List::default()
                },
                Some(old)
            )
            .contains("data-thrust-marker")
        );
        // A missing transition does not erase other supplied phase readings or notes.
        let mut none = r.clone();
        none.phases.as_mut().unwrap().transition_s = None;
        let rows = phase_rows(none.phases.as_ref());
        assert!(!rows.iter().any(|(k, _)| k == "Liquid to vapour"));
        assert!(rows.iter().any(|(k, _)| k == "Liquid burn time"));
        assert_eq!(
            phase_notes(none.phases.as_ref()),
            vec!["no chamber pressure"]
        );
    }

    #[test]
    fn explicit_no_burn_suppresses_all_detail_even_if_values_are_present() {
        let mut r = report("final", true);
        r.summary.burn_detected = Some(false);
        assert!(summary_metrics(&r).is_empty());
        let page = render(
            List {
                reports: vec![listed_card(&r.summary)],
                ..List::default()
            },
            Some(r),
        );
        let detail = page
            .split_once("data-burn-report=")
            .unwrap()
            .1
            .split_once("</article>")
            .unwrap()
            .0;
        assert!(detail.contains("No burn detected"));
        for forbidden in [
            "N·s",
            "kgf",
            "Thrust",
            "data-thrust-plot",
            "data-burn-flags",
            "SIMULATED",
            "<dl",
            "<h4",
        ] {
            assert!(!detail.contains(forbidden), "{detail}");
        }
        assert!(
            !page.contains("9192"),
            "the list must also omit stale metrics"
        );
    }

    #[test]
    fn a_detail_for_another_selection_never_replaces_the_selected_report() {
        let sample = report("final", false);
        assert!(selected_detail("burn-1", sample.clone()).is_ok());
        assert!(selected_detail("another-id", sample).is_err());
    }

    #[test]
    fn report_picker_allows_a_long_title_and_independent_wrapping_readings() {
        let mut s = report("provisional", true).summary;
        s.capture_label = "Saved sample with a long title for the narrow report list".into();
        s.burn_detected = Some(true);
        let page = render(
            List {
                reports: vec![listed_card(&s)],
                ..List::default()
            },
            None,
        );
        let button = page
            .split_once("data-burn-report-choice=\"burn-1\"")
            .unwrap()
            .1
            .split_once("</button>")
            .unwrap()
            .0;
        assert!(button.contains("Saved sample with a long title"));
        assert!(button.contains("data-burn-choice-group=\"status\""));
        assert!(button.contains("data-burn-choice-group=\"readings\""));
        for reading in [
            "Impulse 9192 N·s",
            "Burn time 5.65 s",
            "Reported peak 3295 N",
        ] {
            assert_eq!(button.matches(reading).count(), 1, "{reading}");
        }
        for rule in [
            "height:auto!important",
            "font-size:inherit!important",
            "line-height:1.4!important",
            "white-space:normal",
            "flex-wrap:wrap",
        ] {
            assert!(REPORT_CHOICE_CSS.contains(rule), "{rule}");
        }
    }

    #[test]
    fn a_listed_no_burn_status_applies_to_the_same_older_detail() {
        let report = report("final", false);
        let mut listed = report.summary.clone();
        listed.burn_detected = Some(false);
        let page = render(
            List {
                reports: vec![listed_card(&listed)],
                ..List::default()
            },
            Some(report.clone()),
        );
        assert!(page.contains("No burn detected") && !page.contains("data-thrust-plot"));
        listed.id = "different".into();
        let page = render(
            List {
                reports: vec![listed_card(&listed)],
                ..List::default()
            },
            Some(report),
        );
        assert!(page.contains("data-thrust-plot"));
    }

    #[test]
    fn repeated_caption_keeps_one_flag_and_its_severity() {
        let mut sample = report("final", false);
        sample.measured_thrust_label = "  One saved note. ".into();
        sample.quality_flags[0].message = "One saved note.".into();
        let page = render(List::default(), Some(sample.clone()));
        assert_eq!(page.matches("One saved note.").count(), 1);
        assert!(page.contains("gs-notice--danger") && page.contains("data-flag="));
        assert!(!page.contains("data-measured-label"));
        sample.measured_thrust_label = "A different source.".into();
        let page = render(List::default(), Some(sample));
        assert!(page.contains("A different source.") && page.contains("One saved note."));
    }

    #[test]
    fn sparse_and_measured_zero_reports_are_distinct() {
        let sparse: Report = serde_json::from_value(
            json!({"capture_label":"Sparse","tank_psi_max":0,"chamber":{"valid":true}}),
        )
        .unwrap();
        assert!(summary_metrics(&sparse).is_empty());
        let page = render(List::default(), Some(sparse));
        assert!(page.contains("Peak tank pressure") && page.contains("0 psi"));
        for absent in [
            "Peak thrust",
            "Total impulse",
            "Peak chamber pressure",
            "Burn time",
            "data-thrust-plot",
            " ()",
            "not measured",
            "—",
        ] {
            assert!(!page.contains(absent), "{absent} in {page}");
        }
        let zero: Report = serde_json::from_value(
            json!({"total_impulse_ns":0, "burn_time_s":0, "peak_thrust_n":0}),
        )
        .unwrap();
        assert_eq!(
            summary_metrics(&zero),
            vec![
                ("Peak thrust".into(), "0 N (0.0 kgf)".into()),
                ("Total impulse".into(), "0 N·s".into()),
                ("Burn time".into(), "0.00 s".into()),
            ]
        );
    }

    #[test]
    fn empty_detail_keeps_its_selection_name_and_supplied_badges_outside_the_measurement_area() {
        let empty: Report = serde_json::from_value(json!({
            "id":"empty", "status":"final", "simulated":true, "capture_label":"Sample record",
        }))
        .unwrap();
        let page = render(
            List {
                reports: vec![listed_card(&empty.summary)],
                ..List::default()
            },
            Some(empty),
        );
        let (selection, report) = page.split_once("data-burn-report=\"empty\"").unwrap();
        assert!(selection.contains("data-report-selection=\"empty\""));
        assert!(selection.contains("Sample record"));
        assert!(selection.contains("data-burn-status=\"FINAL\""));
        assert!(selection.contains("data-burn-simulated"));
        assert!(!selection.contains("data-archive-report-id"));
        assert_eq!(page.matches("data-burn-status=").count(), 1);
        assert!(report.contains("No measurements were saved in this report."));
        assert!(!report.contains("data-thrust-plot"));
    }

    #[test]
    fn an_empty_or_unrecognised_status_never_invents_a_provisional_report() {
        for status in ["", "unrecognised", "final", "provisional"] {
            let empty: Report = serde_json::from_value(
                json!({"id":"empty","status":status,"comparison":[{"id":"blank"}]}),
            )
            .unwrap();
            let page = render(
                List {
                    reports: vec![listed_card(&empty.summary)],
                    ..List::default()
                },
                Some(empty),
            );
            let article = page
                .split_once("data-burn-report=\"empty\"")
                .unwrap()
                .1
                .split_once("</article>")
                .unwrap()
                .0;
            assert_eq!(article.matches("<p>").count(), 1);
            assert!(article.contains("No measurements were saved in this report."));
            assert_eq!(
                page.contains("data-burn-status="),
                status_badge(status).is_some()
            );
            assert!(
                !article.contains("data-burn-status=") && !article.contains("data-review-metrics=")
            );
            assert!(!article.contains("<h4") && !article.contains("data-thrust-plot"));
        }
    }

    #[test]
    fn saved_summary_precedes_details_and_existing_chart_has_visible_axis_labels() {
        let r = report("final", false);
        let page = render(List::default(), Some(r));
        let tile = page.find("Peak thrust").unwrap();
        let section = page.find("Burn time is measured at").unwrap();
        let chart = page.find("data-thrust-plot").unwrap();
        assert!(tile < section && section < chart);
        assert!(page.contains("kgf") && page.contains("Specific impulse (Isp)"));
        assert!(page.contains("Thrust (N)") && page.contains("Time (s)"));
        // One title: the y axis caption, not a second "Thrust over time".
        assert_eq!(page.matches("Thrust (N)").count(), 1);
        assert!(!page.contains("Thrust over time"));
        assert!(
            !page.contains("max-width:720px")
                && !page.contains("grid-template-columns:max-content")
        );
    }

    // Text inside the SVG shrinks with the drawing on a phone; the numbers are page text.
    #[test]
    fn thrust_plot_numbers_are_page_text_outside_the_scaled_drawing() {
        let r = report("final", false);
        let page = render(List::default(), Some(r));
        let axes = page.split_once("data-thrust-axes").unwrap().1;
        let (before_svg, svg) = axes.split_once("<svg").unwrap();
        let svg = svg.split_once("</svg>").unwrap().0;
        assert!(!svg.contains("<text"), "{svg}");
        assert!(before_svg.contains(" N</span>"), "{before_svg}");
        assert!(axes.contains(">0 s</span>"));
        assert_eq!(page.matches("Thrust (N)").count(), 1);
    }
}

//! Burn reports (GroundStation26 `docs/apogee-planner.md` section 8): after
//! every burn the station measures the thrust from the stand load cells, first
//! provisionally from its own telemetry and then finally once the DAQ SD
//! launch file is merged. Reports the station marks simulated (a simulated
//! data source; never the mode alone: HITL on hardware is real) are marked
//! and stay out of the motor fit.
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

mod catalog;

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
    pub total_impulse_ns: f64,
    pub burn_time_s: f64,
    pub peak_thrust_n: f64,
    pub flags: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct List {
    pub reports: Vec<catalog::Card>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Chamber {
    pub valid: bool,
    pub peak_psi: f64,
    pub mean_psi: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Coverage {
    pub daq_sd: bool,
    pub gs_telemetry: bool,
    pub daq_rows: u64,
    pub gs_rows: u64,
    /// An HTFP SD launch file is merged.
    pub htfp_sd: bool,
    pub htfp_rows: u64,
    /// The HTFP live stream supplied samples (no HTFP SD file merged yet).
    pub htfp_live: bool,
    pub htfp_live_rows: u64,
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

/// "KG1000 HTFP live stream; KG50 none; ..." (None when the station sent no
/// trace sources).
pub(crate) fn trace_sources_text(t: &TraceSources) -> Option<String> {
    if *t == TraceSources::default() {
        return None;
    }
    let names = |list: &[String]| {
        if list.is_empty() {
            "none".to_owned()
        } else {
            list.iter()
                .map(|s| trace_source_name(s))
                .collect::<Vec<_>>()
                .join(" + ")
        }
    };
    Some(format!(
        "KG1000 {}; KG50 {}; tank {}; chamber {}",
        names(&t.kg1000),
        names(&t.kg50),
        names(&t.tank),
        names(&t.chamber)
    ))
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
    pub t_s: f64,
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

fn opt(v: Option<f64>, digits: usize, unit: &str) -> String {
    v.map_or_else(
        || "—".to_owned(),
        |v| format!("{v:.digits$} {unit}").trim_end().to_owned(),
    )
}

fn source(s: &Option<String>) -> String {
    s.as_deref().map_or_else(String::new, |s| format!(" ({s})"))
}

/// The phase rows: the station's detected burn phases, as label/value rows.
pub(crate) fn phase_rows(phases: Option<&Phases>) -> Vec<(String, String)> {
    let Some(p) = phases else {
        return Vec::new();
    };
    let Some(tr) = p.transition_s else {
        let why = if p.notes.is_empty() {
            String::new()
        } else {
            format!(" ({})", p.notes.join("; "))
        };
        return vec![("Liquid → vapour".to_owned(), format!("not found{why}"))];
    };
    let used: Vec<&str> = p
        .evidence
        .iter()
        .filter(|e| e.used)
        .map(|e| e.channel.as_str())
        .collect();
    let mut rows = vec![
        (
            "Liquid → vapour".to_owned(),
            format!(
                "T{tr:+.2} s ± {:.2} s, {} confidence{}{}",
                p.transition_sigma_s.unwrap_or_default(),
                p.confidence_label,
                if used.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", used.join(" + "))
                },
                p.tank_psi_at_transition
                    .map_or_else(String::new, |v| format!(", tank {v:.0} psi"))
            ),
        ),
        (
            "Burn time total / liquid / vapour".to_owned(),
            format!(
                "{} / {} / {}",
                opt(p.total_burn_s, 2, "s"),
                opt(p.liquid_burn_s, 2, "s"),
                opt(p.vapor_burn_s, 2, "s")
            ),
        ),
    ];
    if p.liquid_impulse_ns.is_some() {
        rows.push((
            "Impulse liquid / vapour".to_owned(),
            format!(
                "{} / {}{}",
                opt(p.liquid_impulse_ns, 0, "N·s"),
                opt(p.vapor_impulse_ns, 0, "N·s"),
                p.liquid_impulse_fraction
                    .map_or_else(String::new, |f| format!(" ({:.0} % liquid)", f * 100.0))
            ),
        ));
        rows.push((
            "Average thrust liquid / vapour".to_owned(),
            format!(
                "{} / {}",
                opt(p.liquid_avg_thrust_n, 0, "N"),
                opt(p.vapor_avg_thrust_n, 0, "N")
            ),
        ));
    }
    if let Some(t) = p.tank_empty_s {
        rows.push(("Tank empty".to_owned(), format!("T{t:+.2} s")));
    }
    if !p.notes.is_empty() {
        rows.push(("Phase notes".to_owned(), p.notes.join("; ")));
    }
    rows
}

/// The environment rows: the conditions at the fire.
pub(crate) fn environment_rows(e: &Environment) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if e.n2o_temp_c.is_some() {
        rows.push((
            "N2O at ignition".to_owned(),
            format!(
                "{}{}",
                opt(e.n2o_temp_c, 1, "°C"),
                source(&e.n2o_temp_source)
            ),
        ));
    }
    rows.push((
        "Ambient".to_owned(),
        if e.ambient_c.is_none() && e.ambient_pa.is_none() {
            "not recorded".to_owned()
        } else {
            format!(
                "{}, {}{}",
                opt(e.ambient_c, 1, "°C"),
                opt(e.ambient_pa.map(|p| p / 1000.0), 1, "kPa"),
                source(&e.ambient_source)
            )
        },
    ));
    rows
}

/// The station's phase markers as (t, label) chart markers.
pub(crate) fn phase_markers(phases: Option<&Phases>) -> Vec<(f64, String)> {
    phases
        .map(|p| {
            p.markers
                .iter()
                .filter(|m| m.t_s.is_finite())
                .map(|m| (m.t_s, m.label.clone()))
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
    pub average_thrust_n: f64,
    pub impulse_sigma_ns: f64,
    pub propellant_consumed_kg: Option<f64>,
    pub isp_s: Option<f64>,
    pub fill_at_ignition_kg: Option<f64>,
    pub fill_after_kg: Option<f64>,
    pub ignition_ms: i64,
    pub ignition_source: String,
    pub tank_psi_at_ignition: Option<f64>,
    pub tank_psi_end: Option<f64>,
    pub burn_end_s: f64,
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
}

/// "Total impulse" text: a lower bound ("≥") when a thrust load cell was
/// over range above full scale.
pub(crate) fn impulse_text(r: &Report) -> String {
    let value = format!(
        "{:.0} ± {:.0} N·s",
        r.summary.total_impulse_ns, r.impulse_sigma_ns
    );
    if r.impulse_lower_bound {
        format!("≥ {value} (lower bound: thrust load cell over range)")
    } else {
        value
    }
}

/// The "ADC over range" row, when the thrust load cells left a gap.
pub(crate) fn over_range_row(r: &Report) -> Option<(String, String)> {
    (r.over_range_gap_s > 0.0).then(|| {
        (
            "ADC over range".to_owned(),
            format!(
                "{:.3} s with no thrust data (load cell beyond full scale)",
                r.over_range_gap_s
            ),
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

pub(crate) fn status_badge(status: &str) -> &'static str {
    if status == "final" {
        "FINAL"
    } else {
        "PROVISIONAL"
    }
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
    let points = curve
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| {
            format!(
                "{:.1},{:.1}",
                p[0] / t_max * w,
                h - p[1].max(0.0) / f_max * h
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    (points, t_max, f_max)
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

/// "<used> (<reason>); <other> shown as secondary".
fn source_text(source: &str, reason: &str, secondary: Option<&str>) -> String {
    match secondary {
        Some(other) => format!(
            "{} ({reason}); {} shown as secondary",
            pt_source_name(source),
            pt_source_name(other)
        ),
        None => format!("{} ({reason})", pt_source_name(source)),
    }
}

const DATA_ROW_LABEL: &str = "Data";

pub(crate) fn report_rows(r: &Report) -> Vec<(String, String)> {
    let s = &r.summary;
    let mut rows = vec![
        ("Total impulse".to_owned(), impulse_text(r)),
        (
            "Burn time (5% of peak)".to_owned(),
            format!("{:.2} s", s.burn_time_s),
        ),
        (
            "Peak / average thrust".to_owned(),
            format!("{:.0} N / {:.0} N", s.peak_thrust_n, r.average_thrust_n),
        ),
    ];
    rows.extend(over_range_row(r));
    if let Some(m) = r.fill_at_ignition_kg {
        rows.push(("Fill at ignition".to_owned(), format!("{m:.2} kg")));
    } else if r.kg50_absent {
        rows.push((
            "Fill at ignition".to_owned(),
            "no KG50 (thrust from KG1000 alone)".to_owned(),
        ));
    }
    rows.push((
        "Propellant consumed".to_owned(),
        r.propellant_consumed_kg
            .map_or_else(|| "not measured".to_owned(), |m| format!("{m:.2} kg")),
    ));
    rows.push((
        "Effective Isp".to_owned(),
        r.isp_s
            .map_or_else(|| "—".to_owned(), |v| format!("{v:.0} s")),
    ));
    rows.push((
        "Chamber pressure".to_owned(),
        match &r.chamber {
            Some(c) if c.valid => format!("peak {:.0} psi, mean {:.0} psi", c.peak_psi, c.mean_psi),
            _ => "not valid".to_owned(),
        },
    ));
    if r.tank_psi_max.is_some() || r.tank_psi_at_ignition.is_some() {
        rows.push((
            "Tank pressure start / max".to_owned(),
            format!(
                "{} / {}",
                opt(r.tank_psi_at_ignition, 0, "psi"),
                opt(r.tank_psi_max, 0, "psi")
            ),
        ));
    }
    if let Some(t) = &r.tank_pressure_source {
        rows.push((
            "Tank pressure source".to_owned(),
            source_text(&t.source, &t.reason, t.secondary.as_deref()),
        ));
    }
    if let Some(c) = &r.chamber_pressure_source {
        rows.push((
            "Chamber pressure source".to_owned(),
            source_text(&c.source, &c.reason, c.secondary.as_deref()),
        ));
    }
    rows.extend(phase_rows(r.phases.as_ref()));
    rows.extend(environment_rows(&r.environment));
    let c = &r.coverage;
    rows.push((
        DATA_ROW_LABEL.to_owned(),
        format!(
            "DAQ SD {} ({} rows), GS telemetry {} ({} rows){}",
            if c.daq_sd { "yes" } else { "no" },
            c.daq_rows,
            if c.gs_telemetry { "yes" } else { "no" },
            c.gs_rows,
            if c.htfp_sd {
                format!(", HTFP SD yes ({} rows)", c.htfp_rows)
            } else {
                String::new()
            }
        ) + &if c.htfp_live {
            format!(", HTFP live yes ({} rows)", c.htfp_live_rows)
        } else {
            String::new()
        },
    ));
    if let Some(text) = trace_sources_text(&r.trace_sources) {
        rows.push(("Trace sources".to_owned(), text));
    }
    rows
}

#[component]
pub(in crate::telemetry_dashboard) fn BurnReportsPanel(
    theme: super::layout::ThemeConfig,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut list = use_signal(|| None::<Result<List, String>>);
    let mut selected = use_signal(|| None::<String>);
    let mut detail = use_signal(|| None::<Result<Report, String>>);
    use_future(move || async move {
        loop {
            list.set(Some(factory.get_archive::<List>(LIST_PATH).await));
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(10_000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    });
    let mut open = move |id: String| {
        selected.set(Some(id.clone()));
        detail.set(None);
        let request = factory.get_archive::<Report>(&detail_path(&id));
        spawn(async move {
            let reply = request.await;
            if selected.peek().as_deref() == Some(id.as_str()) {
                detail.set(Some(reply));
            }
        });
    };
    rsx! {
        BurnReportsView { theme, list: list(), detail: detail(), selected: selected(), on_open: move |id: String| open(id),
            on_back: move |_| { selected.set(None); detail.set(None); } }
    }
}

#[component]
pub(super) fn BurnReportsView(
    theme: super::layout::ThemeConfig,
    list: Option<Result<List, String>>,
    detail: Option<Result<Report, String>>,
    selected: Option<String>,
    on_open: EventHandler<String>,
    on_back: Option<EventHandler<()>>,
) -> Element {
    rsx! {
        section { class: "gs26-burn-reports", "data-burn-reports": "", style: "display:grid;gap:8px;min-width:0;",
            style { {include_str!("burn_report_view/catalog.css")} }
            h3 { style:"margin:0;", "Saved reports" }
            if selected.is_none() {
                match list {
                    None => rsx! { p { role:"status", "Reading saved reports…" } },
                    Some(Err(e)) => rsx! { p { role:"status", class:"gs-notice gs-notice--warn", "{e}" } },
                    Some(Ok(l)) if l.reports.is_empty() => rsx! { p { role:"status", "No saved reports yet." } },
                    Some(Ok(l)) => rsx! { catalog::Catalog { cards:l.reports, on_open } },
                }
            } else {
                if let Some(back)=on_back {
                    button { r#type:"button", class:"gs-btn gs-btn--ghost", style:"justify-self:start;", "data-archive-back":"",
                        onclick:move |_|back.call(()), "Back to saved reports" }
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
        span { "data-burn-status": "{label}", style: "font-weight:800;padding:1px 6px;border-radius:6px;border:1px solid currentColor;margin-right:4px;", "{label}" }
        if simulated {
            span { "data-burn-simulated": "", style: "font-weight:800;padding:1px 6px;border-radius:6px;border:1px dashed currentColor;margin-right:4px;", "SIMULATED" }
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
    let (points, t_max, f_max) = polyline(&curve, w, h);
    let marks: Vec<(f64, String)> = markers
        .into_iter()
        .filter(|(t, _)| *t >= 0.0 && *t <= t_max)
        .map(|(t, label)| (t / t_max * w, label))
        .collect();
    rsx! {
        svg { "data-thrust-plot": "", view_box: "-50 -10 {w + 60.0} {h + 40.0}", width: "100%", role: "img",
            "aria-label": "Thrust curve, peak {f_max:.0} N over {t_max:.1} s",
            style: "max-width:720px;background:{theme.panel_background};",
            line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
            line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
            for (i, (x, label)) in marks.iter().enumerate() {
                g { key: "m{i}", "data-thrust-marker": "{label}",
                    line { x1: "{x:.1}", y1: "0", x2: "{x:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", stroke_dasharray: "3 3" }
                    text { x: "{x + 3.0:.1}", y: "{10.0 + (i % 4) as f64 * 12.0}", fill: "{theme.text_muted}", font_size: "11", "{label}" }
                }
            }
            polyline { points: "{points}", fill: "none", stroke: "{theme.info_accent}", stroke_width: "2" }
            text { x: "0", y: "{h + 18.0}", fill: "{theme.text_muted}", font_size: "12", "0 s" }
            text { x: "{w}", y: "{h + 18.0}", fill: "{theme.text_muted}", font_size: "12", text_anchor: "end", "{t_max:.1} s" }
            text { x: "-6", y: "10", fill: "{theme.text_muted}", font_size: "12", text_anchor: "end", "{f_max:.0} N" }
        }
    }
}

#[component]
fn BurnReportDetail(theme: super::layout::ThemeConfig, report: Report) -> Element {
    let rows = report_rows(&report);
    let s = report.summary.clone();
    let mode = s.mode.trim();
    rsx! {
        article { "data-burn-report": "{s.id}", style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            h4 { style: "margin:0;",
                Badges { status: s.status.clone(), simulated: s.simulated }
                " {s.capture_label}"
                if !mode.is_empty() { " ({mode})" }
            }
            if s.status != "final" {
                p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "Provisional: computed from the station's telemetry only. It is recomputed when the DAQ SD launch file arrives." }
            }
            if s.simulated {
                p { role: "status", class: "gs-notice", style: "margin:0;", "Simulated data: excluded from the motor fit by default." }
            }
            if !report.measured_thrust_label.is_empty() {
                p { "data-measured-label": "", style: "margin:0;font-weight:700;", "{report.measured_thrust_label}" }
            }
            ThrustPlot { curve: report.curve.clone(), theme: theme.clone(), markers: phase_markers(report.phases.as_ref()) }
            super::motor_prediction_view::ComparisonTable { rows: report.comparison.clone(), label: String::new(), theme: theme.clone() }
            dl { class: "gs26-report-readings",
                for (label, value) in rows {
                    div { key: "{label}",
                        dt { "{label}" }
                        dd {
                            if label == DATA_ROW_LABEL {
                                ul { class: "gs26-report-sources", role: "list",
                                    for source in value.split(", ") {
                                        li { "{source}" }
                                    }
                                }
                            } else {
                                "{value}"
                            }
                        }
                    }
                }
            }
            if !report.quality_flags.is_empty() {
                ul { "data-burn-flags": "", style: "margin:0;display:grid;gap:4px;",
                    for (i, f) in report.quality_flags.iter().enumerate() {
                        li { key: "{i}", class: severity_class(&f.severity), "data-flag": "{f.code}", "{f.message}" }
                    }
                }
            }
            if let Some(id) = report.archive_id.clone() {
                p { style: "margin:0;color:{theme.text_muted};", "Fire archive record: {id} (review it under Recordings → Fire archive)." }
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
        assert_eq!(r.summary.total_impulse_ns, 9192.0);
        assert_eq!(r.curve.len(), 4);
        let rows = report_rows(&r);
        assert_eq!(rows[0].1, "9192 ± 900 N·s");
        assert!(
            rows.iter()
                .any(|(k, v)| k == "Propellant consumed" && v == "not measured")
        );
        assert!(
            !rows.iter().any(|(k, _)| k == "ADC over range"),
            "older reports: no over-range row"
        );
        let mut over = r.clone();
        over.impulse_lower_bound = true;
        over.over_range_gap_s = 0.125;
        let rows = report_rows(&over);
        assert_eq!(
            rows[0].1,
            "≥ 9192 ± 900 N·s (lower bound: thrust load cell over range)"
        );
        assert!(rows.iter().any(|(k, v)| k == "ADC over range"
            && v == "0.125 s with no thrust data (load cell beyond full scale)"));
        assert!(
            rows.iter()
                .any(|(k, v)| k == "Chamber pressure" && v == "not valid")
        );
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
        assert_eq!(status_badge("final"), "FINAL");
        assert_eq!(status_badge("provisional"), "PROVISIONAL");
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
        let rows = report_rows(&r);
        let row = |key: &str| {
            rows.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(
            row("Fill at ignition"),
            "no KG50 (thrust from KG1000 alone)"
        );
        assert!(
            row("Data").ends_with(", HTFP live yes (5000 rows)"),
            "{}",
            row("Data")
        );
        assert_eq!(
            row("Trace sources"),
            "KG1000 HTFP live stream; KG50 none; tank Valve Board telemetry; chamber HTFP live stream"
        );
        // Older reports carry no trace sources: no row.
        let old: Report = serde_json::from_value(json!({"id": "x"})).unwrap();
        assert!(!report_rows(&old).iter().any(|(k, _)| k == "Trace sources"));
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
                reports: vec![
                    serde_json::from_value(serde_json::to_value(&prov.summary).unwrap()).unwrap(),
                ],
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
                reports: vec![
                    serde_json::from_value(serde_json::to_value(&fin.summary).unwrap()).unwrap(),
                ],
            },
            Some(fin),
        );
        assert!(
            page.contains("FINAL") && !page.contains("SIMULATED") && !page.contains("Provisional:"),
            "{page}"
        );
        assert!(render(List::default(), None).contains("No saved reports yet."));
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
        let rows = report_rows(&r);
        let get = |k: &str| rows.iter().find(|(l, _)| l == k).map(|(_, v)| v.clone());
        assert_eq!(
            get("Tank pressure source").as_deref(),
            Some("Valve Board PT (Valve Board PT present and healthy)")
        );
        assert_eq!(
            get("Chamber pressure source").as_deref(),
            Some(
                "HTFP PT (DAQ chamber PT no signal (no pressure rise in the burn); using the HTFP chamber PT); DAQ PT shown as secondary"
            )
        );
        // Older reports carry neither.
        let rows = report_rows(&report("final", false));
        assert!(!rows.iter().any(|(k, _)| k.ends_with("pressure source")));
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
        let rows = report_rows(&r);
        let get = |k: &str| {
            rows.iter()
                .find(|(l, _)| l == k)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(
            get("Liquid → vapour"),
            "T+2.83 s ± 0.10 s, medium confidence (tank), tank 309 psi"
        );
        assert_eq!(
            get("Burn time total / liquid / vapour"),
            "5.75 s / 2.68 s / 3.07 s"
        );
        assert_eq!(
            get("Impulse liquid / vapour"),
            "6531 N·s / 2568 N·s (72 % liquid)"
        );
        assert_eq!(get("Average thrust liquid / vapour"), "2437 N / 836 N");
        assert_eq!(get("Tank pressure start / max"), "404 psi / 405 psi");
        assert_eq!(get("N2O at ignition"), "-3.1 °C (saturation)");
        assert_eq!(get("Ambient"), "12.0 °C, 98.0 kPa (applied plan weather)");
        assert_eq!(get("Phase notes"), "no chamber pressure");
        let page = render(
            List {
                reports: vec![
                    serde_json::from_value(serde_json::to_value(&r.summary).unwrap()).unwrap(),
                ],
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
        assert!(!report_rows(&old).iter().any(|(k, _)| k.contains("vapour")));
        assert!(
            !render(
                List {
                    reports: vec![
                        serde_json::from_value(serde_json::to_value(&old.summary).unwrap())
                            .unwrap()
                    ]
                },
                Some(old)
            )
            .contains("data-thrust-marker")
        );
        // No transition found: one row that says why.
        let mut none = r.clone();
        none.phases.as_mut().unwrap().transition_s = None;
        assert_eq!(
            phase_rows(none.phases.as_ref()),
            vec![(
                "Liquid → vapour".to_owned(),
                "not found (no chamber pressure)".to_owned()
            )]
        );
    }
}

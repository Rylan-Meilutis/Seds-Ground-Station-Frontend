//! Full fill and dump test (GroundStation26 `docs/backend/fill-dump-test.md`):
//! the live card from `/api/gse/status` `fill_dump_test`, and the saved
//! results in the Sequence history tab (`/api/gse/fill-dump-tests`). The
//! station serves every value, label and prompt; this module only shows
//! them. Observation only: it never sends a command (the three test controls
//! are ordinary Actions buttons with the station's confirmations).
use dioxus::prelude::*;
use serde::Deserialize;

pub(crate) const LIST_PATH: &str = "/api/gse/fill-dump-tests";

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Times {
    pub closed: Option<i64>,
    pub fill_started: Option<i64>,
    pub full: Option<i64>,
    pub dump: Option<i64>,
    pub abort: Option<i64>,
    pub ended: Option<i64>,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Durations {
    pub fill: Option<f64>,
    pub hold: Option<f64>,
    pub dump: Option<f64>,
    pub total: Option<f64>,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Masses {
    pub at_fill_start: Option<f64>,
    pub at_full: Option<f64>,
    pub at_dump: Option<f64>,
    pub peak: Option<f64>,
    #[serde(rename = "final")]
    pub last: Option<f64>,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Pressures {
    pub at_full: Option<f64>,
    pub peak: Option<f64>,
    #[serde(rename = "final")]
    pub last: Option<f64>,
}

/// One saved test without its series (`GET /api/gse/fill-dump-tests`).
#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Summary {
    pub id: String,
    pub started_utc_ms: i64,
    pub operator: Option<String>,
    pub station_mode: String,
    pub target_kg: Option<f64>,
    pub state: String,
    pub state_label: String,
    pub terminal: bool,
    pub reason: Option<String>,
    pub dump_by: Option<String>,
    pub times_utc_ms: Times,
    pub durations_s: Durations,
    pub mass_kg: Masses,
    pub pressure_psi: Pressures,
    pub fill_rate_kg_s: Option<f64>,
    pub dump_rate_kg_s: Option<f64>,
    pub warnings: Vec<String>,
    /// `[t_s, mass_kg]`, at most 60 points, for the card's small chart.
    pub preview: Vec<[f64; 2]>,
    pub daq_file: String,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct List {
    pub tests: Vec<Summary>,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Point {
    pub t_s: f64,
    pub mass_kg: Option<f64>,
    pub pressure_psi: Option<f64>,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct BoardFile {
    pub board: String,
    pub file: String,
    pub rows: Option<u64>,
    pub bytes: Option<u64>,
    pub url: String,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct DaqJob {
    pub phase: String,
    pub message: String,
    pub done: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Links {
    pub recording_id: Option<String>,
    pub recording_url: Option<String>,
    pub capture_status: String,
    pub board_files: Vec<BoardFile>,
    pub daq: Option<DaqJob>,
}

/// One saved test with its plot series and data links
/// (`GET /api/gse/fill-dump-tests/{id}`).
#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Detail {
    #[serde(flatten)]
    pub summary: Summary,
    pub series: Vec<Point>,
    pub links: Links,
}

pub(crate) fn detail_path(id: &str) -> String {
    format!(
        "{LIST_PATH}/{}",
        crate::telemetry_dashboard::flight::burn_report_view::encode_segment(id)
    )
}

/// "45 s", "4 min 05 s", "1 h 02 min"; a dash when not reached.
pub(crate) fn duration_text(seconds: Option<f64>) -> String {
    let Some(s) = seconds.filter(|s| s.is_finite() && *s >= 0.0) else {
        return "—".into();
    };
    let s = s.round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, (s % 3600) / 60),
    }
}

fn number(value: Option<f64>, digits: usize, unit: &str) -> String {
    value
        .filter(|v| v.is_finite())
        .map_or_else(|| "—".into(), |v| format!("{v:.digits$} {unit}"))
}

/// The badge class for a station state id.
pub(crate) fn state_badge(state: &str, terminal: bool) -> &'static str {
    match state {
        "empty" => "gs-badge gs-badge--ok",
        "failed" | "timed_out" | "interrupted" | "aborted_recording" => "gs-badge gs-badge--danger",
        "ended" | "cancelled" => "gs-badge gs-badge--warn",
        _ if !terminal => "gs-badge gs-badge--info",
        _ => "gs-badge",
    }
}

/// The key numbers each result card shows.
pub(crate) fn card_rows(s: &Summary) -> Vec<(&'static str, String)> {
    vec![
        ("Fill", duration_text(s.durations_s.fill)),
        ("Hold", duration_text(s.durations_s.hold)),
        ("Dump", duration_text(s.durations_s.dump)),
        ("Fill rate", number(s.fill_rate_kg_s, 3, "kg/s")),
        ("Mass at full", number(s.mass_kg.at_full, 2, "kg")),
        ("Peak pressure", number(s.pressure_psi.peak, 0, "psi")),
    ]
}

/// Every value of one result, for its detail.
pub(crate) fn detail_rows(s: &Summary) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Target", number(s.target_kg, 2, "kg")),
        ("Fill time", duration_text(s.durations_s.fill)),
        ("Hold time", duration_text(s.durations_s.hold)),
        ("Dump time", duration_text(s.durations_s.dump)),
        ("Total", duration_text(s.durations_s.total)),
        ("Fill rate", number(s.fill_rate_kg_s, 3, "kg/s")),
        ("Dump rate", number(s.dump_rate_kg_s, 3, "kg/s")),
        (
            "Mass at fill start",
            number(s.mass_kg.at_fill_start, 2, "kg"),
        ),
        ("Mass at full", number(s.mass_kg.at_full, 2, "kg")),
        ("Mass at dump", number(s.mass_kg.at_dump, 2, "kg")),
        ("Peak mass", number(s.mass_kg.peak, 2, "kg")),
        ("Final mass", number(s.mass_kg.last, 2, "kg")),
        ("Pressure at full", number(s.pressure_psi.at_full, 0, "psi")),
        ("Peak pressure", number(s.pressure_psi.peak, 0, "psi")),
        ("Final pressure", number(s.pressure_psi.last, 0, "psi")),
    ];
    if let Some(by) = s.dump_by.as_deref() {
        rows.push((
            "Dump opened by",
            match by {
                "operator" => "Open Dump and Vent",
                "cancel" => "Cancel fill",
                "manual_dump" => "Manual Dump press",
                "fill_fault" => "Fill fault relief",
                other => other,
            }
            .to_owned(),
        ));
    }
    if let Some(operator) = s.operator.as_deref() {
        rows.push(("Operator", operator.to_owned()));
    }
    rows
}

/// Polyline points of `[t, v]` in a `w` x `h` box (y up, from 0), plus the
/// axis maxima.
pub(crate) fn polyline(points: &[[f64; 2]], w: f64, h: f64) -> (String, f64, f64) {
    let finite = || {
        points
            .iter()
            .filter(|p| p[0].is_finite() && p[1].is_finite())
    };
    let t_max = finite().map(|p| p[0]).fold(0.0_f64, f64::max).max(1e-6);
    let v_max = finite().map(|p| p[1]).fold(0.0_f64, f64::max).max(1e-6);
    let line = finite()
        .map(|p| {
            format!(
                "{:.1},{:.1}",
                p[0] / t_max * w,
                h - p[1].max(0.0) / v_max * h
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    (line, t_max, v_max)
}

/// One series of a result (mass or pressure) as `[t_s, value]`.
pub(crate) fn series(points: &[Point], pressure: bool) -> Vec<[f64; 2]> {
    points
        .iter()
        .filter_map(|p| {
            let v = if pressure { p.pressure_psi } else { p.mass_kg };
            v.map(|v| [p.t_s, v])
        })
        .collect()
}

/// The full and dump times as chart markers (s from the start).
fn markers(s: &Summary) -> Vec<(f64, &'static str)> {
    let at = |t: Option<i64>| t.map(|t| (t - s.started_utc_ms) as f64 / 1000.0);
    [
        (at(s.times_utc_ms.full), "Full"),
        (at(s.times_utc_ms.dump), "Dump"),
    ]
    .into_iter()
    .filter_map(|(t, label)| t.map(|t| (t, label)))
    .collect()
}

/// The card's small chart: mass over time, no axes.
#[component]
fn Spark(points: Vec<[f64; 2]>) -> Element {
    if points.len() < 2 {
        return rsx! {};
    }
    let (line, _, _) = polyline(&points, 200.0, 40.0);
    rsx! {
        svg { "data-fill-dump-spark": "", view_box: "0 0 200 40", width: "100%", height: "40", role: "img", "aria-label": "Mass over the test", preserve_aspect_ratio: "none",
            polyline { points: "{line}", fill: "none", style: "stroke:var(--gs-accent);stroke-width:1.5;", vector_effect: "non-scaling-stroke" }
        }
    }
}

/// A result plot (mass or pressure over time) with Full and Dump marked.
#[component]
fn Plot(
    points: Vec<[f64; 2]>,
    unit: &'static str,
    title: &'static str,
    marks: Vec<(f64, &'static str)>,
) -> Element {
    let (w, h) = (600.0, 160.0);
    let (line, t_max, v_max) = polyline(&points, w, h);
    let marks: Vec<(f64, &'static str)> = marks
        .into_iter()
        .filter(|(t, _)| *t >= 0.0 && *t <= t_max)
        .map(|(t, label)| (t / t_max * w, label))
        .collect();
    let digits = if unit == "kg" { 1 } else { 0 };
    rsx! {
        figure { style: "margin:0;display:grid;gap:4px;min-width:0;",
            figcaption { style: "font-weight:700;", "{title}" }
            if points.len() < 2 {
                p { class: "gs-empty", "No samples." }
            } else {
                svg { "data-fill-dump-plot": "{unit}", view_box: "-50 -10 {w + 60.0} {h + 30.0}", width: "100%", role: "img",
                    "aria-label": "{title}, peak {v_max:.digits$} {unit} over {duration_text(Some(t_max))}",
                    style: "max-width:720px;",
                    line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", style: "stroke:var(--gs-text-muted);stroke-width:1;" }
                    line { x1: "0", y1: "0", x2: "0", y2: "{h}", style: "stroke:var(--gs-text-muted);stroke-width:1;" }
                    for (mark_key, (x, label)) in crate::telemetry_dashboard::list_keys::keyed(marks.iter(), |(_, label)| label.to_string()) {
                        g { key: "{mark_key}", "data-fill-dump-marker": "{label}",
                            line { x1: "{x:.1}", y1: "0", x2: "{x:.1}", y2: "{h}", style: "stroke:var(--gs-text-muted);stroke-width:1;", stroke_dasharray: "3 3" }
                            text { x: "{x + 3.0:.1}", y: "10", font_size: "11", style: "fill:var(--gs-text-muted);", "{label}" }
                        }
                    }
                    polyline { points: "{line}", fill: "none", style: "stroke:var(--gs-accent);stroke-width:2;" }
                    text { x: "0", y: "{h + 18.0}", font_size: "12", style: "fill:var(--gs-text-muted);", "0" }
                    text { x: "{w}", y: "{h + 18.0}", font_size: "12", text_anchor: "end", style: "fill:var(--gs-text-muted);", "{duration_text(Some(t_max))}" }
                    text { x: "-6", y: "10", font_size: "12", text_anchor: "end", style: "fill:var(--gs-text-muted);", "{v_max:.digits$} {unit}" }
                }
            }
        }
    }
}

fn started_text(utc_ms: i64) -> String {
    crate::telemetry_dashboard::format_timestamp_ms_local_datetime(utc_ms)
}

/// The live test from `/api/gse/status` (`fill_dump_test`), shown in the
/// Actions tab's GSE sequence panel while the station holds a run.
#[component]
pub(in crate::telemetry_dashboard) fn FillDumpLive(status: Signal<serde_json::Value>) -> Element {
    let value = status.read()["fill_dump_test"].clone();
    live_card(&value)
}

pub(crate) fn live_card(value: &serde_json::Value) -> Element {
    if value["version"].as_u64() != Some(1) || !value["id"].is_string() {
        return rsx! {};
    }
    let Ok(s) = serde_json::from_value::<Summary>(value.clone()) else {
        return rsx! {};
    };
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    let prompt = text("prompt");
    let warning = text("warning");
    let mass_now = if value["mass_available"].as_bool() == Some(false) {
        "unavailable".to_owned()
    } else {
        number(value["mass_now_kg"].as_f64(), 2, "kg")
    };
    let pressure_now = if value["pressure_available"].as_bool() == Some(false) {
        "unavailable".to_owned()
    } else {
        number(value["pressure_now_psi"].as_f64(), 0, "psi")
    };
    let valve = |key: &str| match value[key].as_bool() {
        Some(true) => "open",
        Some(false) => "closed",
        None => "unknown",
    };
    let rows: Vec<(&'static str, String)> = vec![
        (
            "Mass",
            format!("{mass_now} of {}", number(s.target_kg, 2, "kg")),
        ),
        ("Tank pressure", pressure_now),
        (
            "In this state",
            duration_text(value["state_elapsed_s"].as_f64()),
        ),
        (
            "Dump / Vent",
            format!("{} / {}", valve("dump_open"), valve("vent_open")),
        ),
        ("Fill time", duration_text(s.durations_s.fill)),
        ("Hold time", duration_text(s.durations_s.hold)),
        ("Dump time", duration_text(s.durations_s.dump)),
    ];
    rsx! {
        section { "aria-label": "Fill and dump test", "data-fill-dump-live": "{s.state}",
            style: "padding:12px;border:1px solid #526579;border-radius:10px;display:grid;gap:8px;",
            div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:center;",
                strong { "Fill and dump test" }
                span { class: state_badge(&s.state, s.terminal), "{s.state_label}" }
            }
            if let Some(prompt) = prompt {
                p { role: "status", style: "margin:0;", "{prompt}" }
            }
            if let Some(warning) = warning {
                p { role: "status", class: "gs-notice gs-notice--warn", "{warning}" }
            }
            dl { class: "gs26-fill-dump-values",
                for (row_key, (label, v)) in crate::telemetry_dashboard::list_keys::keyed(rows, |(label, _)| label.to_string()) {
                    div { key: "{row_key}", style: "display:contents;",
                        dt { "{label}" }
                        dd { "{v}" }
                    }
                }
            }
        }
    }
}

/// The saved results in the Sequence history tab: newest first, a grid of
/// cards; the opened one shows its plots and data links below.
#[component]
pub(in crate::telemetry_dashboard) fn FillDumpTestsPanel() -> Element {
    let factory = crate::telemetry_dashboard::station_settings_request::use_factory();
    let mut list = use_signal(|| None::<Result<List, String>>);
    let mut selected = use_signal(|| None::<String>);
    let mut detail = use_signal(|| None::<Result<Detail, String>>);
    use_future(move || async move {
        loop {
            list.set(Some(factory.get::<List>(LIST_PATH).await));
            crate::telemetry_dashboard::sequence_progress_host::delay(10_000).await;
        }
    });
    let mut open = move |id: String| {
        selected.set(Some(id.clone()));
        detail.set(None);
        let request = factory.get::<Detail>(&detail_path(&id));
        spawn(async move {
            let reply = request.await;
            if selected.peek().as_deref() == Some(id.as_str()) {
                detail.set(Some(reply));
            }
        });
    };
    rsx! {
        FillDumpTestsView { list: list(), detail: detail(), selected: selected(), on_open: move |id: String| open(id) }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn FillDumpTestsView(
    list: Option<Result<List, String>>,
    detail: Option<Result<Detail, String>>,
    selected: Option<String>,
    on_open: EventHandler<String>,
) -> Element {
    rsx! {
        section { class: "gs26-fill-dump-tests", "aria-label": "Fill and dump tests",
            header { class: "gs-section-header", h2 { "Fill and dump tests" } }
            match list {
                None => rsx! { p { role: "status", class: "gs-empty", "Reading saved tests…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "Cannot read saved tests: {e}" } },
                Some(Ok(l)) if l.tests.is_empty() => rsx! { p { class: "gs-empty", "No fill and dump tests saved yet." } },
                Some(Ok(l)) => rsx! {
                    div { class: "gs26-fill-dump-grid",
                        for (test_key, s) in crate::telemetry_dashboard::list_keys::keyed(l.tests.iter().cloned(), |s| s.id.clone()) {
                            article { key: "{test_key}", class: "gs-card gs26-fill-dump-card", "data-fill-dump-test": "{s.id}",
                                div { class: "gs26-sequence-history-meta", style: "margin-top:0;",
                                    strong { style: "color:var(--gs-text);", "{started_text(s.started_utc_ms)}" }
                                    span { class: state_badge(&s.state, s.terminal), "{s.state_label}" }
                                }
                                Spark { points: s.preview.clone() }
                                dl { class: "gs26-fill-dump-values",
                                    for (row_key, (label, v)) in crate::telemetry_dashboard::list_keys::keyed(card_rows(&s), |(label, _)| label.to_string()) {
                                        div { key: "{row_key}", style: "display:contents;",
                                            dt { "{label}" }
                                            dd { "{v}" }
                                        }
                                    }
                                }
                                button { r#type: "button", class: "gs-btn", "aria-pressed": selected.as_deref() == Some(s.id.as_str()),
                                    onclick: { let id = s.id.clone(); move |_| on_open.call(id.clone()) },
                                    "Open result"
                                }
                            }
                        }
                    }
                },
            }
            if selected.is_some() {
                match detail {
                    None => rsx! { p { role: "status", class: "gs-empty", "Reading the result…" } },
                    Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "Cannot read the result: {e}" } },
                    Some(Ok(d)) => rsx! { FillDumpDetail { detail: d } },
                }
            }
        }
    }
}

#[component]
fn FillDumpDetail(detail: Detail) -> Element {
    let s = detail.summary.clone();
    let marks = markers(&s);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut download = move |path: String, save_as: String| {
        let owner = match crate::telemetry_dashboard::recording_download::ExportOwner::capture() {
            Ok(owner) => owner,
            Err(error) => {
                message.set(error);
                return;
            }
        };
        busy.set(true);
        spawn(async move {
            let result = crate::telemetry_dashboard::recording_download::download_csv_path_owned(
                &path,
                &save_as,
                owner.clone(),
            )
            .await;
            if owner.is_current() {
                message.set(result.unwrap_or_else(|error| format!("Download failed: {error}")));
            }
            busy.set(false);
        });
    };
    let links = detail.links.clone();
    rsx! {
        article { class: "gs-card", "data-fill-dump-detail": "{s.id}",
            div { class: "gs26-sequence-history-meta", style: "margin-top:0;",
                strong { style: "color:var(--gs-text);", "{started_text(s.started_utc_ms)}" }
                span { class: state_badge(&s.state, s.terminal), "{s.state_label}" }
            }
            if let Some(reason) = s.reason.clone() {
                p { class: "gs-notice", "{reason}" }
            }
            for (warning_key, w) in crate::telemetry_dashboard::list_keys::keyed(s.warnings.iter(), |w| w.to_string()) {
                p { key: "{warning_key}", class: "gs-notice gs-notice--warn", "{w}" }
            }
            div { class: "gs26-fill-dump-plots",
                Plot { points: series(&detail.series, false), unit: "kg", title: "Mass", marks: marks.clone() }
                Plot { points: series(&detail.series, true), unit: "psi", title: "Tank pressure", marks }
            }
            dl { class: "gs26-fill-dump-values",
                for (row_key, (label, v)) in crate::telemetry_dashboard::list_keys::keyed(detail_rows(&s), |(label, _)| label.to_string()) {
                    div { key: "{row_key}", style: "display:contents;",
                        dt { "{label}" }
                        dd { "{v}" }
                    }
                }
            }
            div { "data-fill-dump-links": "", style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center;",
                if let (Some(id), Some(url)) = (links.recording_id.clone(), links.recording_url.clone()) {
                    button { r#type: "button", class: "gs-btn", disabled: busy(), "data-fill-dump-capture": "{id}",
                        onclick: move |_| download(url.clone(), id.clone()),
                        "Download GS capture"
                    }
                } else {
                    span { class: "gs-empty", "GS capture: {links.capture_status}" }
                }
            }
            for (file_key, f) in crate::telemetry_dashboard::list_keys::keyed(links.board_files.iter().cloned(), |f| format!("{}-{}", f.board, f.file)) {
                div { key: "{file_key}", style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center;",
                    span { style: "overflow-wrap:anywhere;", "{f.board} SD file {f.file}" }
                    button { r#type: "button", class: "gs-btn", disabled: busy(), "data-fill-dump-board-file": "{f.board}",
                        onclick: { let (url, name) = (f.url.clone(), format!("{}-{}", f.board, f.file)); move |_| download(url.clone(), name.clone()) },
                        "Download"
                    }
                }
            }
            if let Some(daq) = links.daq.as_ref().filter(|d| !d.done) {
                p { class: "gs-empty", "DAQ file {s.daq_file}: {daq.message}" }
            } else if links.board_files.iter().all(|f| f.board != "DAQ") && !s.daq_file.is_empty() {
                p { class: "gs-empty", "DAQ file {s.daq_file}: not downloaded yet." }
            }
            if !message().is_empty() {
                p { role: "status", "{message}" }
            }
        }
    }
}

#[cfg(test)]
#[path = "fill_dump_view_tests.rs"]
mod tests;

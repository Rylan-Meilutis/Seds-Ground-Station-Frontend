//! Archived context, bounded sample windows and read-only historical details.
//! The workspace owns recording selection, the clock and playback.
use super::layout::LayoutConfig;
use super::recording_download::{ExportOwner, saved_response_captured};
use super::recording_store_view::{duration_label, utc_label};
use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// The window API's limits (backend `recording_replay`): 30 s and 32 types.
pub(super) const WINDOW_MS: i64 = 29_999;
const TYPES_PER_REQUEST: usize = 32;
/// Tabs of a view the station describes none for.
const DEFAULT_TABS: [&str; 6] = ["overview", "data", "map", "estimator", "recovery", "alerts"];
const ROCKET_SENDERS: [&str; 4] = ["FC", "RF", "PB", "FC_SD"];

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct ModeSpan {
    pub from_ms: i64,
    pub mode: String,
    pub igt_active: bool,
    pub hitl_replay: bool,
    pub mock_wet_dress: bool,
    pub provenance: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Body {
    pub key: String,
    pub label: String,
    pub senders: Vec<String>,
    pub simulated_types: Vec<String>,
    pub note: String,
}

/// One replay view as the station describes it (`view_profiles`): the view
/// id is an opaque key; its label, tabs and body split come from here.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct ViewProfile {
    pub id: String,
    pub label: String,
    pub tabs: Vec<String>,
    /// Series are labelled per body (stand real, rocket replayed).
    pub split_bodies: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct SeriesInfo {
    pub data_type: String,
    pub sender_id: String,
    pub rows: i64,
}

/// `GET /api/recordings/{id}/replay/context`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct ReplayContext {
    pub replay: bool,
    pub read_only: bool,
    pub recording: String,
    pub source_kind: String,
    pub capture_id: Option<String>,
    pub recorded_mode: String,
    /// Optional identity recorded with this source, supplied by the archive producer.
    pub configuration_id: Option<String>,
    pub mode_source: String,
    pub mode_timeline: Vec<ModeSpan>,
    pub provenance: String,
    pub simulated: bool,
    pub firmware_sim: bool,
    pub hitl: bool,
    pub hitl_replay: bool,
    pub igt: bool,
    pub test_fire: bool,
    pub default_view: String,
    pub view_options: Vec<String>,
    pub view_profiles: Vec<ViewProfile>,
    pub bodies: Vec<Body>,
    pub series: Vec<SeriesInfo>,
    pub sim_sample_rows: i64,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub upper_id: i64,
    pub compatibility: Value,
    pub board_sd: Vec<Value>,
    pub burn_report: Option<Value>,
    /// The data this replay reads and the station's label for it.
    pub data_source: super::vehicle_replay::DataSource,
    pub live_station_mode: String,
    pub diagram_catalog: Option<super::diagrams::Catalog>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct Sample {
    #[serde(default)]
    pub id: i64,
    pub timestamp_ms: i64,
    pub sender_id: String,
    pub data_type: String,
    pub values: Vec<Option<f32>>,
    #[serde(default)]
    pub decoded: Option<Value>,
    #[serde(default)]
    pub valid_until_ms: Option<i64>,
    #[serde(default)]
    pub diagnostic: Option<Value>,
    #[serde(default)]
    pub over_range: u32,
    #[serde(default)]
    pub over_range_low: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Page {
    next_id: i64,
    has_more: bool,
    rows: Vec<Sample>,
    #[serde(default)]
    seeds: Vec<Sample>,
}

impl ReplayContext {
    fn view(&self, view: &str) -> Option<&ViewProfile> {
        self.view_profiles.iter().find(|v| v.id == view)
    }
    /// The station's name for a view (or recorded mode).
    pub(super) fn view_label(&self, view: &str) -> String {
        self.view(view)
            .map(|v| v.label.clone())
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| "Unknown mode".into())
    }
    /// Series are labelled per body in this view.
    pub(super) fn splits_bodies(&self, view: &str) -> bool {
        self.view(view).is_some_and(|v| v.split_bodies)
    }
    #[cfg(test)]
    fn span_ms(&self) -> i64 {
        match (self.start_ms, self.end_ms) {
            (Some(a), Some(b)) => b.saturating_sub(a).max(0),
            _ => 0,
        }
    }

    // A role change can reconnect the socket while a recording remains open.
    // Keep only presentation choices still offered by the new response.
    #[cfg(test)]
    fn restore_cursor(&self, position: i64, view: &str, tab: &str) -> (i64, String, String) {
        let view = self
            .view_ids()
            .into_iter()
            .find(|v| v == view)
            .unwrap_or_else(|| self.default_view.clone());
        let tabs = self.tabs_for(&view);
        let tab = tabs
            .iter()
            .find(|(id, _)| id == tab)
            .or_else(|| tabs.iter().find(|(id, _)| id == "overview"))
            .or_else(|| tabs.first())
            .map_or_else(|| "overview".to_owned(), |(id, _)| id.clone());
        (position.clamp(0, self.span_ms()), view, tab)
    }

    /// The views the picker offers: the served options, else every described view.
    pub(super) fn view_ids(&self) -> Vec<String> {
        if self.view_options.is_empty() {
            self.view_profiles.iter().map(|v| v.id.clone()).collect()
        } else {
            self.view_options.clone()
        }
    }
    /// The tabs a replay in `view` shows, as the station lists them.
    pub(super) fn tabs_for(&self, view: &str) -> Vec<(String, &'static str)> {
        match self.view(view) {
            Some(v) if !v.tabs.is_empty() => v.tabs.clone(),
            _ => DEFAULT_TABS.iter().map(|t| (*t).to_owned()).collect(),
        }
        .into_iter()
        .map(|k| {
            let label = tab_label(&k);
            (k, label)
        })
        .collect()
    }
}

fn provenance_label(p: &str) -> &'static str {
    match p {
        "firmware_sim" => "simulated firmware",
        "internal_flight_sim" => "station flight simulator",
        "simulated" => "simulated",
        "hardware" => "hardware",
        _ => "not recorded",
    }
}

/// Replay ids for the composed sources the backend serves.
pub(in crate::telemetry_dashboard) fn range_id(start_ms: i64, end_ms: i64) -> String {
    format!("range.{}.{}", start_ms.max(0), end_ms.max(0))
}
pub(in crate::telemetry_dashboard) fn merge_sd_id(capture: &str) -> String {
    format!("merge-sd.{capture}")
}
pub(in crate::telemetry_dashboard) fn sd_only_id(capture: &str) -> String {
    format!("sd-only.{capture}")
}
pub(in crate::telemetry_dashboard) fn fire_id(fire: &str) -> String {
    format!("fire.{fire}")
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Banner {
    pub kind: &'static str,
    pub text: String,
}

fn mode_evidence(source: &str) -> &'static str {
    match source {
        "recording_rows" => "recorded station mode",
        "manifest" => "capture manifest",
        "inferred" => "inferred from the contents",
        _ => "source unknown",
    }
}

/// Mode and provenance notices specific to this view. The player shell owns the replay banner.
pub(super) fn banners(ctx: &ReplayContext, view: &str) -> Vec<Banner> {
    let recorded = ctx.view_label(&ctx.recorded_mode);
    let mut out = Vec::new();
    if ctx.igt || ctx.splits_bodies(view) {
        out.push(Banner { kind: "igt", text: "INTEGRATED GROUND TEST — SIMULATED FLIGHT DATA (replayed). Stand (real) and Rocket flight (replayed) are shown separately.".into() });
    }
    if ctx.hitl {
        out.push(Banner {
            kind: "hitl",
            text: format!(
                "HITL — hardware in the loop{}.",
                // Real hardware data unless the FC flew the ground-test
                // replay (or the provenance banner below says simulated).
                if ctx.hitl_replay {
                    ": the FC flew the ground-test replay (SIMULATED flight data)"
                } else {
                    ""
                }
            ),
        });
    }
    match ctx.provenance.as_str() {
        "firmware_sim" => out.push(Banner { kind: "firmware_sim", text: "SIMULATED FIRMWARE — every board's real firmware ran on the station machine against a simulated plant. Not hardware data.".into() }),
        "internal_flight_sim" => out.push(Banner { kind: "flight_sim", text: "SIMULATED — recorded from the station's flight simulator. Not hardware data.".into() }),
        "simulated" => out.push(Banner { kind: "simulated", text: "SIMULATED — this fire archive entry is marked simulated.".into() }),
        _ => {}
    }
    if !view.is_empty() && view != ctx.recorded_mode && ctx.recorded_mode != "unknown" {
        out.push(Banner {
            kind: "view",
            text: format!(
                "Shown in the {} view; recorded in {recorded} mode.",
                ctx.view_label(view)
            ),
        });
    }
    if ctx.mode_timeline.len() > 1 {
        let changes: Vec<String> = ctx
            .mode_timeline
            .iter()
            .map(|s| format!("{} from {}", ctx.view_label(&s.mode), utc_label(s.from_ms)))
            .collect();
        out.push(Banner {
            kind: "mode_change",
            text: format!(
                "The station mode changed during this recording: {}.",
                changes.join(", ")
            ),
        });
    }
    out
}

fn tab_label(key: &str) -> &'static str {
    match key {
        "overview" => "Overview",
        "system-overview" => "System overview",
        "data" => "Data",
        "gse" => "Test stand (GSE)",
        "thrust" => "Thrust",
        "stand" => "Stand (real)",
        "rocket" => "Rocket flight (replayed)",
        "map" => "Map / GPS",
        "estimator" => "Estimator",
        "recovery" => "Recovery events",
        "hitl" => "HITL",
        "alerts" => "Recorded alerts",
        _ => "Other",
    }
}

fn canonical_sender(sender: &str) -> &str {
    sender.trim()
}
fn rocket_sender(sender: &str) -> bool {
    ROCKET_SENDERS.contains(&canonical_sender(sender))
}

/// How a series is labelled in the replay: which body it belongs to in an
/// integrated ground test, and whether it is simulated, from the board's SD
/// card or from simulated firmware.
pub(super) fn origin_label(
    ctx: &ReplayContext,
    view: &str,
    sender: &str,
    data_type: &str,
) -> String {
    let simulated_type = data_type.starts_with("SIM_")
        || ctx
            .bodies
            .iter()
            .any(|b| b.simulated_types.iter().any(|t| t == data_type));
    let mut parts: Vec<&str> = Vec::new();
    let split = ctx.splits_bodies(view);
    if split {
        if rocket_sender(sender) {
            parts.push(if simulated_type {
                "Rocket flight (replayed) · SIMULATED"
            } else {
                "Rocket (real)"
            });
        } else {
            parts.push("Stand (real)");
        }
    } else if simulated_type {
        parts.push("SIMULATED");
    }
    if ctx.firmware_sim {
        parts.push("SIMULATED FIRMWARE");
    } else if ctx.provenance == "internal_flight_sim" {
        parts.push("SIMULATED");
    } else if ctx.hitl && rocket_sender(sender) && !split {
        parts.push("HITL");
    }
    if sender.ends_with("_SD") {
        parts.push("board SD");
    }
    parts.dedup();
    parts.join(" · ")
}

fn is_gse(t: &str) -> bool {
    [
        "LOADCELL",
        "KG1000",
        "KG50",
        "PRESSURE",
        "COMBUSTION",
        "VALVE",
        "IGNITER",
        "FUEL",
        "UMBILICAL",
        "FILL",
        "DAQ_SD_",
    ]
    .iter()
    .any(|k| t.contains(k))
        || t == "BURN_REPORT_THRUST"
}
fn is_estimator(t: &str) -> bool {
    [
        "BAROMETER",
        "ASCENT",
        "DESCENT",
        "ESTIMATOR",
        "EULER",
        "IMU",
        "ACCEL",
        "GYRO",
    ]
    .iter()
    .any(|k| t.contains(k))
}
fn is_recovery(t: &str) -> bool {
    !t.starts_with("BOARD_RECOVERY")
        && ([
            "FLIGHT_STATE",
            "ASCENT_STATE",
            "DESCENT_STATE",
            "LAUNCH_SITE",
            "ABORT",
        ]
        .contains(&t)
            || ["RECOVERY", "PYRO", "DEPLOY", "DROGUE", "MAIN_CHUTE"]
                .iter()
                .any(|k| t.contains(k)))
}
fn is_thrust(t: &str) -> bool {
    [
        "LOADCELL_WEIGHT_KG",
        "KG1000",
        "COMBUSTION_CHAMBER_PRESSURE",
        "BURN_REPORT_THRUST",
    ]
    .contains(&t)
}

/// The recorded series a tab shows.
pub(super) fn tab_series(ctx: &ReplayContext, tab: &str) -> Vec<(String, String)> {
    let stand = |s: &SeriesInfo| !rocket_sender(&s.sender_id);
    ctx.series
        .iter()
        .filter(|s| match tab {
            "data" => true,
            "gse" => is_gse(&s.data_type),
            "thrust" => is_thrust(&s.data_type),
            "stand" => stand(s) && s.data_type != "GS_STATION_MODE",
            "rocket" => rocket_sender(&s.sender_id),
            "map" => s.data_type.starts_with("GPS") || s.data_type == "LAUNCH_SITE",
            "estimator" => is_estimator(&s.data_type) || s.data_type == "SIM_SAMPLE",
            "recovery" => is_recovery(&s.data_type),
            "hitl" => s.data_type.starts_with("SIM_") || s.data_type.starts_with("GS_"),
            "overview" => s.data_type == "FLIGHT_STATE" || s.data_type.starts_with("GS_"),
            _ => false,
        })
        .map(|s| (s.data_type.clone(), s.sender_id.clone()))
        .collect()
}

/// Data types to fetch for `tab`, in window-API sized groups.
pub(super) fn fetch_groups(ctx: &ReplayContext, tab: &str) -> Vec<Vec<String>> {
    let mut types: Vec<String> = if tab == "system-overview" {
        let catalog = super::diagrams::saved_catalog(ctx);
        let wanted = catalog.sample_types();
        ctx.series
            .iter()
            .filter(|s| wanted.contains(s.data_type.as_str()))
            .map(|s| s.data_type.clone())
            .collect()
    } else {
        tab_series(ctx, tab).into_iter().map(|(t, _)| t).collect()
    };
    types.sort();
    types.dedup();
    types
        .chunks(TYPES_PER_REQUEST)
        .map(<[String]>::to_vec)
        .collect()
}

/// Channel labels from the replay layout's data tabs: data type -> (tab
/// label, channel labels). The layout is the recorded mode's (or the picked
/// view's), so its labels are the ones that mode shows.
pub(super) fn layout_labels(layout: &LayoutConfig) -> BTreeMap<String, (String, Vec<String>)> {
    let mut out = BTreeMap::new();
    for tab in &layout.data_tab.tabs {
        out.insert(tab.id.clone(), (tab.label.clone(), tab.channels.clone()));
        for sub in tab.subtabs.iter().flatten() {
            if let (Some(ty), Some(channels)) = (&sub.data_type, &sub.channels) {
                out.entry(ty.clone())
                    .or_insert_with(|| (sub.label.clone(), channels.clone()));
            }
        }
    }
    out
}

/// The latest sample of each series at `at_ms`, from a window's seeds and rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Frame {
    pub at_ms: i64,
    pub latest: BTreeMap<(String, String), Sample>,
    pub ambiguous_types: std::collections::BTreeSet<String>,
}
// Reference scan used to verify the indexed reader on arbitrary seeks.
#[cfg(test)]
pub(super) fn frame_at(seeds: &[Sample], rows: &[Sample], at_ms: i64) -> Frame {
    let mut latest: BTreeMap<(String, String), Sample> = BTreeMap::new();
    for s in seeds
        .iter()
        .chain(rows.iter())
        .filter(|s| s.timestamp_ms <= at_ms)
    {
        let key = (s.data_type.clone(), s.sender_id.clone());
        if latest
            .get(&key)
            .is_none_or(|old| (old.timestamp_ms, old.id) <= (s.timestamp_ms, s.id))
        {
            latest.insert(key, s.clone());
        }
    }
    Frame {
        at_ms,
        latest,
        ..Default::default()
    }
}

fn value_text(v: &Option<f32>) -> String {
    match v {
        Some(v) if !v.is_finite() => "No value".into(),
        Some(v) if v.abs() >= 1000.0 => format!("{v:.1}"),
        Some(v) => format!("{v:.3}"),
        None => "No value".into(),
    }
}

/// One line per series: label, values with channel labels, age.
fn series_lines(
    ctx: &ReplayContext,
    view: &str,
    series: &[(String, String)],
    frame: &Frame,
    labels: &BTreeMap<String, (String, Vec<String>)>,
) -> Vec<(String, String, String, String)> {
    series
        .iter()
        .map(|(ty, sender)| {
            let title = labels
                .get(ty)
                .map(|(l, _)| l.clone())
                .unwrap_or_else(|| ty.clone());
            let origin = origin_label(ctx, view, sender, ty);
            let value = match frame.latest.get(&(ty.clone(), sender.clone())) {
                Some(s) if s.timestamp_ms > frame.at_ms => "No sample at this time".into(),
                Some(s) if s.valid_until_ms.is_some_and(|end| end < frame.at_ms) => {
                    "Sample expired".into()
                }
                Some(s) => {
                    let channels = labels.get(ty).map(|(_, c)| c.as_slice()).unwrap_or(&[]);
                    let mut text: Vec<String> = s
                        .values
                        .iter()
                        .enumerate()
                        .take(12)
                        .map(|(i, v)| {
                            let value =
                                crate::telemetry_dashboard::over_range::OverRange::from_bits(
                                    s.over_range,
                                    s.over_range_low,
                                    i,
                                )
                                .map_or_else(|| value_text(v), |range| range.text().into());
                            channels
                                .get(i)
                                .map_or_else(|| value.clone(), |c| format!("{c} {value}"))
                        })
                        .collect();
                    if let Some(d) = &s.decoded {
                        text.push(format!("decoded v{}", d["version"]));
                    }
                    let age = frame.at_ms.saturating_sub(s.timestamp_ms);
                    format!("{} · {} ago", text.join(", "), duration_label(age))
                }
                None => "No sample at this time".into(),
            };
            (format!("{title} [{sender}]"), origin, value, ty.clone())
        })
        .collect()
}

#[derive(Clone, PartialEq)]
struct Details {
    ctx: ReplayContext,
    view: String,
    frame: Frame,
    labels: BTreeMap<String, (String, Vec<String>)>,
    overlay: Value,
    alerts: Vec<Value>,
}

/// All sections belong to one already-loaded recording and one cursor.
/// Presentation takes no owners, requests, clocks, or callbacks.
#[component]
pub(super) fn RecordedDetails(
    ctx: ReplayContext,
    view: String,
    frame: Frame,
    labels: BTreeMap<String, (String, Vec<String>)>,
    overlay: Value,
    alerts: Vec<Value>,
) -> Element {
    let mut seen = BTreeSet::new();
    // A recorder can offer drawing profiles without one named for the
    // actual mode. Keep its default section list without relabelling samples.
    let sections = if ctx.view(&view).is_some() {
        &view
    } else {
        &ctx.default_view
    };
    let mut tabs = ctx.tabs_for(sections);
    tabs.retain(|(id, _)| !id.trim().is_empty() && seen.insert(id.clone()));
    // Both test-stand sections can describe the same report.
    let graph_tab = if tabs.iter().any(|(id, _)| id == "thrust") {
        "thrust"
    } else {
        "gse"
    };
    let notices = banners(&ctx, &view);
    let data = Rc::new(Details {
        ctx,
        view,
        frame,
        labels,
        overlay,
        alerts,
    });
    rsx! {
        div {"data-replay-details":"","data-replay-stage":"{data.view}","data-recorded-mode":"{data.ctx.recorded_mode}",
            style {{crate::telemetry_dashboard::live_diagrams::render::CSS}}
            for (banner_key, b) in crate::telemetry_dashboard::list_keys::keyed(notices, |b| b.kind.to_owned()) {
                p {key:"{banner_key}",class:"gs-notice gs-notice--warn","data-replay-context":b.kind,"{b.text}"}
            }
            for (section_key, (id,title)) in crate::telemetry_dashboard::list_keys::keyed(tabs, |(id,_)|id.clone()) {
                section {key:"{section_key}","data-replay-tab":"{id}",
                    h4 {"{title}"}
                    ReplayStage {data:data.clone(),show_graph:id==graph_tab,tab:id.clone()}
                }
            }
        }
    }
}

#[component]
fn ReplayStage(data: Rc<Details>, tab: String, show_graph: bool) -> Element {
    let Details {
        ctx,
        view,
        frame,
        labels,
        overlay,
        alerts,
    } = data.as_ref();
    let series = tab_series(ctx, &tab);
    let lines = series_lines(ctx, view, &series, frame, labels);
    let reports = alerts.iter().filter_map(|a| {
        let at = a.get("timestamp_ms")?.as_i64()?;
        let message = a.get("message")?.as_str()?.trim();
        (at <= frame.at_ms
            && ctx.start_ms.is_none_or(|s| at >= s)
            && ctx.end_ms.is_none_or(|e| at <= e)
            && !message.is_empty())
        .then_some((at, a["severity"].as_str().unwrap_or(""), message))
    });
    rsx! {
        if tab=="system-overview" {
            super::diagrams::SavedDiagram { context:ctx.clone(),frame:frame.clone(),theme:crate::telemetry_dashboard::app_shell_theme() }
        }
        if tab=="overview" {
            dl {class:"gs26-recorded-values","data-replay-overview":"true",
                div {dt{"Recording"} dd{"{ctx.recording} ({ctx.source_kind})"}}
                div {dt{"Recorded mode"} dd{"{ctx.view_label(&ctx.recorded_mode)} · {mode_evidence(&ctx.mode_source)}"}}
                div {dt{"Data source"} dd{"{provenance_label(&ctx.provenance)}"}}
                div {dt{"Run configuration"} dd{"data-recorded-configuration":"",{ctx.configuration_id.as_deref().map(str::trim)
                    .filter(|v|!v.is_empty()).unwrap_or("Not recorded")}}}
                if !ctx.data_source.label.is_empty(){div {dt{"Replayed from"} dd{"data-replay-source":"{ctx.data_source.kind}","{ctx.data_source.label}"}}}
                if let (Some(start),Some(end))=(ctx.start_ms,ctx.end_ms) {
                    if start<=end {div {dt{"Span"} dd{"{utc_label(start)} · {duration_label(end.saturating_sub(start))}"}}}
                }
                if !ctx.board_sd.is_empty(){div {dt{"Board SD files"} dd{"{ctx.board_sd.len()} attached"}}}
                if let Some(units)=ctx.compatibility.get("loadcell_units").and_then(Value::as_str){div{dt{"Load cells"} dd{"{units}"}}}
            }
        }
        if (tab=="stand" || tab=="rocket") && let Some(b)=ctx.bodies.iter().find(|b|b.key==tab){
            div {"data-replay-body":"{b.key}",strong{"{b.label}"} if !b.note.is_empty(){p{"{b.note}"}}}
        }
        if show_graph {
            if let Some(trace)=overlay.get("thrust").filter(|t|t["points"].as_array().is_some_and(|points|points.iter().any(|p|
                p.get(0).and_then(Value::as_i64).is_some_and(|at|ctx.start_ms.is_none_or(|s|at>=s) && ctx.end_ms.is_none_or(|e|at<=e))
                && p.get(1).and_then(Value::as_f64).is_some_and(f64::is_finite)))) {
                p {"data-thrust-overlay":trace["source"].as_str().unwrap_or(""),"Saved report graph"
                    if let Some(source)=trace["source"].as_str().filter(|s|!s.is_empty()) {" · {source}"}
                    if trace["simulated"].as_bool()==Some(true) {" · SIMULATED"}
                }
            }else{p {"data-thrust-overlay":"none","No saved report graph for this recording."}}
        }
        if tab=="hitl" {
            ul {"data-replay-hitl":"true",
                for (span_key, span) in crate::telemetry_dashboard::list_keys::keyed(ctx.mode_timeline.iter().filter(|s|s.from_ms<=frame.at_ms),|s|s.from_ms.to_string()) {
                    li {key:"{span_key}","{ctx.view_label(&span.mode)} from {utc_label(span.from_ms)}"
                        if span.hitl_replay {" · ground-test replay on"}
                        if span.mock_wet_dress {" · mock wet dress"}
                    }
                }
            }
        }
        if tab=="alerts" {
            if reports.clone().next().is_none(){p{"No recorded alerts by this time."}}
            ul {"data-replay-alerts":"true",
                for (alert_key, (at,severity,message)) in crate::telemetry_dashboard::list_keys::keyed(reports,|(t,_,m)|format!("{t}-{m}")){
                    li {key:"{alert_key}","data-recorded-alert":"true","RECORDED ({severity}, {utc_label(at)}): {message}"}
                }
            }
        } else if !lines.is_empty(){
            dl {class:"gs26-recorded-values","data-replay-series":"{tab}",
                for (row_key, (title,origin,value,ty)) in crate::telemetry_dashboard::list_keys::keyed(lines,|(t,_,_,_)|t.clone()){
                    div {key:"{row_key}","data-series-type":"{ty}","data-origin":"{origin}",
                        dt {"{title}" if !origin.is_empty() {" · {origin}"}}
                        dd {"{value}"}
                    }
                }
            }
        } else if !matches!(tab.as_str(),"system-overview"|"overview"|"hitl"){
            p {"No recorded series for this view."}
        }
    }
}

pub(super) fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WindowError {
    Access(u16),
    Unavailable,
}

fn window_page(status: u16, text: &str) -> Result<Page, WindowError> {
    match status {
        401 | 403 => Err(WindowError::Access(status)),
        200..300 => serde_json::from_str(text).map_err(|_| WindowError::Unavailable),
        _ => Err(WindowError::Unavailable),
    }
}

pub(super) async fn load_window(
    owner: std::rc::Rc<ExportOwner>,
    id: String,
    upper: i64,
    groups: Vec<Vec<String>>,
    from: i64,
    to: i64,
) -> Result<(Vec<Sample>, Vec<Sample>), WindowError> {
    let (mut rows, mut seeds) = (Vec::new(), Vec::new());
    for types in groups {
        let types = encoded(&serde_json::to_string(&types).map_err(|_| WindowError::Unavailable)?);
        let mut after = 0;
        loop {
            let path = format!(
                "/api/recordings/{}/replay/window?upper_id={upper}&after_id={after}&start_ms={from}&end_ms={to}&types={types}",
                encoded(&id)
            );
            let context =
                super::incoming_epoch::context_for_path(&path, owner.has_ordinary_policy());
            let reply = saved_response_captured(&path, owner.clone(), context)
                .await
                .map_err(|_| WindowError::Unavailable)?;
            let page = window_page(reply.status, &reply.text)?;
            if after == 0 {
                seeds.extend(page.seeds);
            }
            if page.has_more && (page.next_id <= after || page.rows.is_empty()) {
                return Err(WindowError::Unavailable);
            }
            rows.extend(page.rows);
            if !page.has_more {
                break;
            }
            after = page.next_id;
        }
    }
    Ok((rows, seeds))
}

#[cfg(test)]
mod tests;

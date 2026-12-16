//! Saved-data replay, presented in the station mode the data was recorded in.
//!
//! The view reads only the recording's own replay endpoints
//! (`/api/recordings/{id}/replay/...`): its recorded context (GS_STATION_MODE
//! rows / capture manifest), the recorded mode's layout with no actions, the
//! bounded sample windows, the recorded alerts and the burn-report thrust
//! overlay. Its samples live in this component only: they never reach the
//! live telemetry stores, charts, alerts, notifications or safety logic, and
//! it has no way to send a command. The live station mode is shown for
//! information and never changed; the HITL view picker changes only how the
//! replay is drawn. Each view's name, tabs and body split come from the
//! station's `view_profiles`; a view id is only an opaque key.
use super::layout::{LayoutConfig, ThemeConfig};
use super::recording_download::{ExportOwner, ReadFailureText, saved_json, saved_json_classified};
use super::recording_store_view::{duration_label, utc_label};
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The window API's limits (backend `recording_replay`): 30 s and 32 types.
const WINDOW_MS: i64 = 29_999;
const TYPES_PER_REQUEST: usize = 32;
const TICK_MS: u32 = 250;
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
    fn span_ms(&self) -> i64 {
        match (self.start_ms, self.end_ms) {
            (Some(a), Some(b)) => b.saturating_sub(a).max(0),
            _ => 0,
        }
    }

    // A role change can reconnect the socket while a recording remains open.
    // Keep only presentation choices still offered by the new response.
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
    if view != ctx.recorded_mode && ctx.recorded_mode != "unknown" {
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
        Some(v) if v.abs() >= 1000.0 => format!("{v:.1}"),
        Some(v) => format!("{v:.3}"),
        None => "—".into(),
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
                Some(s) => {
                    let channels = labels.get(ty).map(|(_, c)| c.as_slice()).unwrap_or(&[]);
                    let mut text: Vec<String> = s
                        .values
                        .iter()
                        .enumerate()
                        .take(12)
                        .map(|(i, v)| match channels.get(i) {
                            Some(c) => format!("{c} {}", value_text(v)),
                            None => value_text(v),
                        })
                        .collect();
                    if let Some(d) = &s.decoded {
                        text.push(format!("decoded v{}", d["version"]));
                    }
                    let age = frame.at_ms.saturating_sub(s.timestamp_ms);
                    format!("{} · {} ago", text.join(", "), duration_label(age))
                }
                None => "no sample yet".into(),
            };
            (format!("{title} [{sender}]"), origin, value, ty.clone())
        })
        .collect()
}

#[derive(Props, Clone, PartialEq)]
pub(super) struct StageProps {
    pub ctx: ReplayContext,
    pub view: String,
    pub tab: String,
    pub frame: Frame,
    #[props(default)]
    pub labels: BTreeMap<String, (String, Vec<String>)>,
    #[props(default)]
    pub overlay: Value,
    #[props(default)]
    pub alerts: Vec<Value>,
    pub theme: ThemeConfig,
}

/// The replay's banners, tab bar and the selected tab at the frame's time.
/// Pure: every value comes from props.
#[component]
pub(super) fn ReplayStage(props: StageProps) -> Element {
    let StageProps {
        ctx,
        view,
        tab,
        frame,
        labels,
        overlay,
        alerts,
        theme,
    } = props;
    let banners = banners(&ctx, &view);
    let tabs = ctx.tabs_for(&view);
    let series = tab_series(&ctx, &tab);
    let lines = series_lines(&ctx, &view, &series, &frame, &labels);
    let body = |key: &str| ctx.bodies.iter().find(|b| b.key == key).cloned();
    rsx! {
        div { "data-replay-stage": "{view}", "data-recorded-mode": "{ctx.recorded_mode}",
            for b in banners.iter() {
                div { key: "{b.kind}", class: "gs-notice gs-notice--warn", "data-replay-context": "{b.kind}", role: "status",
                    "{b.text}"
                }
            }
            nav { role: "tablist", "aria-label": "Replay views", style: "display:flex;gap:6px;flex-wrap:wrap;margin:8px 0;",
                for (key, label) in tabs.iter() {
                    span { key: "{key}", role: "tab", "data-replay-tab": "{key}", "aria-selected": if *key == tab { "true" } else { "false" },
                        style: "padding:4px 8px;border:1px solid {theme.border};border-radius:6px;", "{label}" }
                }
            }
            if tab == "system-overview" {
                super::diagrams::SavedDiagram { context: ctx.clone(), frame: frame.clone(), theme: theme.clone() }
            }
            if tab == "overview" {
                dl { "data-replay-overview": "true",
                    dt { "Recording" } dd { "{ctx.recording} ({ctx.source_kind})" }
                    dt { "Recorded mode" } dd { "{ctx.view_label(&ctx.recorded_mode)} · {mode_evidence(&ctx.mode_source)}" }
                    dt { "Data source" } dd { "{provenance_label(&ctx.provenance)}" }
                    dt { "Run configuration" }
                    dd { "data-recorded-configuration":"", {ctx.configuration_id.as_deref().map(str::trim).filter(|value|!value.is_empty()).unwrap_or("Not recorded")} }
                    if !ctx.data_source.label.is_empty() { dt { "Replayed from" } dd { "data-replay-source": "{ctx.data_source.kind}", "{ctx.data_source.label}" } }
                    if let (Some(a), Some(b)) = (ctx.start_ms, ctx.end_ms) { dt { "Span" } dd { "{utc_label(a)} · {duration_label(b - a)}" } }
                    dt { "Live station" } dd { "{ctx.view_label(&ctx.live_station_mode)} — unchanged by this replay" }
                    if !ctx.board_sd.is_empty() { dt { "Board SD files" } dd { "{ctx.board_sd.len()} attached (replay with the merged or SD-only source)" } }
                    if let Some(c) = ctx.compatibility.get("loadcell_units").and_then(|v| v.as_str()) { dt { "Load cells" } dd { "{c}" } }
                }
            }
            if tab == "stand" || tab == "rocket" {
                if let Some(b) = body(&tab) {
                    section { "data-replay-body": "{b.key}",
                        h4 { "{b.label}" }
                        p { style: "color:{theme.text_muted};", "{b.note}" }
                    }
                }
            }
            if tab == "thrust" || tab == "gse" {
                ThrustOverlay { overlay: overlay.clone(), at_ms: frame.at_ms }
            }
            if tab == "hitl" {
                ul { "data-replay-hitl": "true",
                    for span in ctx.mode_timeline.iter() {
                        li { key: "{span.from_ms}", "{ctx.view_label(&span.mode)} from {utc_label(span.from_ms)}"
                            if span.hitl_replay { " · ground-test replay on" }
                            if span.mock_wet_dress { " · mock wet dress" } }
                    }
                }
            }
            if tab == "alerts" {
                if alerts.is_empty() { p { "No alerts were recorded." } }
                ul { "data-replay-alerts": "true",
                    for (a_key, a) in crate::telemetry_dashboard::list_keys::keyed(alerts.iter(), |a| format!("{}-{}", a["timestamp_ms"], a["message"])) {
                        li { key: "{a_key}", "data-recorded-alert": "true",
                            "RECORDED ({a[\"severity\"].as_str().unwrap_or(\"\")}, {utc_label(a[\"timestamp_ms\"].as_i64().unwrap_or(0))}): {a[\"message\"].as_str().unwrap_or(\"\")}" }
                    }
                }
            } else if tab != "system-overview" {
                table { "data-replay-series": "{tab}", style: "width:100%;border-collapse:collapse;",
                    for (title_key, (title, origin, value, ty)) in crate::telemetry_dashboard::list_keys::keyed(lines.iter(), |(title, _, _, _)| title.clone()) {
                        tr { key: "{title_key}", "data-series-type": "{ty}", "data-origin": "{origin}",
                            td { style: "padding:2px 6px;", "{title}" }
                            td { style: "padding:2px 6px;color:#e879f9;font-weight:700;", "{origin}" }
                            td { style: "padding:2px 6px;font-variant-numeric:tabular-nums;", "{value}" }
                        }
                    }
                }
                if lines.is_empty() { p { "No recorded series for this view." } }
            }
        }
    }
}

/// The burn report (or fire archive) thrust curve with the replay position.
#[component]
fn ThrustOverlay(overlay: Value, at_ms: i64) -> Element {
    let thrust = &overlay["thrust"];
    let points: Vec<(i64, f64)> = thrust["points"]
        .as_array()
        .map(|p| {
            p.iter()
                .filter_map(|x| Some((x[0].as_i64()?, x[1].as_f64()?)))
                .collect()
        })
        .unwrap_or_default();
    if points.len() < 2 {
        return rsx! { p { "data-thrust-overlay": "none", "No burn report thrust curve for this recording." } };
    }
    let (t0, t1) = (points[0].0, points[points.len() - 1].0.max(points[0].0 + 1));
    let peak = points.iter().map(|p| p.1).fold(1.0_f64, f64::max);
    let x = |t: i64| ((t - t0) as f64 / (t1 - t0) as f64 * 600.0).clamp(0.0, 600.0);
    let line: Vec<String> = points
        .iter()
        .map(|(t, f)| format!("{:.1},{:.1}", x(*t), 150.0 - f / peak * 140.0))
        .collect();
    let cursor = x(at_ms);
    let source = thrust["source"].as_str().unwrap_or("").replace('_', " ");
    let simulated = thrust["simulated"].as_bool() == Some(true);
    rsx! {
        figure { "data-thrust-overlay": "{thrust[\"source\"].as_str().unwrap_or(\"\")}", style: "margin:8px 0;",
            svg { view_box: "0 0 600 150", width: "100%", height: "150", role: "img", "aria-label": "Thrust curve overlay",
                polyline { points: "{line.join(\" \")}", fill: "none", stroke: "#f59e0b", stroke_width: "2" }
                line { x1: "{cursor:.1}", x2: "{cursor:.1}", y1: "0", y2: "150", stroke: "#e2e8f0", stroke_dasharray: "4 3" }
            }
            figcaption { "Thrust from the {source}: peak {peak:.0} N" if simulated { " · SIMULATED" } " (overlay on the stand load cells; never part of the rocket's flight views)" }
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

#[derive(Clone, Debug, Default, PartialEq)]
struct Buffer {
    tab: String,
    from_ms: i64,
    to_ms: i64,
    rows: Vec<Sample>,
    seeds: Vec<Sample>,
}

async fn load_window(
    owner: std::rc::Rc<ExportOwner>,
    id: String,
    upper: i64,
    groups: Vec<Vec<String>>,
    from: i64,
    to: i64,
) -> Result<(Vec<Sample>, Vec<Sample>), String> {
    let (mut rows, mut seeds) = (Vec::new(), Vec::new());
    for types in groups {
        let types = encoded(&serde_json::to_string(&types).map_err(|e| e.to_string())?);
        let mut after = 0;
        loop {
            let page: Page = saved_json(
                &format!("/api/recordings/{}/replay/window?upper_id={upper}&after_id={after}&start_ms={from}&end_ms={to}&types={types}", encoded(&id)),
                owner.clone(),
            )
            .await?;
            if after == 0 {
                seeds.extend(page.seeds);
            }
            rows.extend(page.rows);
            if !page.has_more || page.next_id <= after {
                break;
            }
            after = page.next_id;
        }
    }
    Ok((rows, seeds))
}

/// The file player's header continues to identify the replay when a saved recording
/// is selected inside its dashboard. Demo and live dashboards do not own a replay banner.
#[component]
fn SavedReplayHeader(recording: String, inside_file: bool, on_close: EventHandler<()>) -> Element {
    rsx! {
        header { class:"gs-section-header", "data-replay-header":"",
            "data-replay-banner":(!inside_file).then_some("replay"),
            style:"position:sticky;top:0;z-index:1;flex-wrap:wrap;background:var(--gs-surface);",
            div { style:"min-width:0;overflow-wrap:anywhere;",
                if !inside_file { strong { class:"gs-section-label","Replay · Read-only" } }
                h3 {style:"margin:0;","{recording}"}
            }
            button {r#type:"button",class:"gs-btn gs-btn--ghost",onclick:move |_|on_close.call(()),"Close replay"}
        }
    }
}

/// The replay player: loads the recorded context, offers the view picker,
/// plays, pauses, seeks and changes speed. Never mounts live data.
#[component]
pub(in crate::telemetry_dashboard) fn SavedReplayView(
    recording: String,
    theme: ThemeConfig,
    on_close: EventHandler<()>,
    header_action: Option<Element>,
) -> Element {
    let mut ctx = use_signal(|| None::<Result<ReplayContext, String>>);
    let mut view = use_signal(String::new);
    let mut labels = use_signal(BTreeMap::<String, (String, Vec<String>)>::new);
    let mut overlay = use_signal(|| Value::Null);
    let mut alerts = use_signal(Vec::<Value>::new);
    let mut tab = use_signal(|| "overview".to_string());
    let mut position = use_signal(|| 0i64);
    let mut playing = use_signal(|| false);
    let mut speed = use_signal(|| 1.0f64);
    let mut buffer = use_signal(|| None::<Buffer>);
    let mut loading = use_signal(|| false);
    let mut failed_window = use_signal(|| None::<(String, String, i64)>);
    let mut message = use_signal(String::new);
    let mut show_review = use_signal(|| false);
    let id = use_signal(|| recording.clone());
    if *id.peek() != recording {
        let mut id = id;
        id.set(recording.clone());
        position.set(0);
        tab.set("overview".into());
        view.set(String::new());
        show_review.set(false);
    }

    // Recorded context, overlay and alerts for this recording.
    use_effect(move || {
        let rec = id();
        // These values were read under the previous session. Never show them
        // while waiting for the refreshed recording or after a refusal.
        ctx.set(None);
        buffer.set(None);
        labels.set(BTreeMap::new());
        overlay.set(Value::Null);
        alerts.set(Vec::new());
        message.set(String::new());
        loading.set(false);
        playing.set(false);
        let owner =
            match ExportOwner::capture_selected(move || id.try_peek().is_ok_and(|r| *r == rec)) {
                Ok(owner) => owner,
                Err(e) => {
                    ctx.set(Some(Err(e)));
                    return;
                }
            };
        let rec = id.peek().clone();
        spawn(async move {
            let result = saved_json_classified::<ReplayContext>(
                &format!("/api/recordings/{}/replay/context", encoded(&rec)),
                owner.clone(),
                Some(ReadFailureText {
                    http: super::station_settings_request::archive_read_error,
                    invalid_json: Some("Cannot read this recording."),
                }),
            )
            .await
            .map_err(|error| error.message);
            if !owner.is_current() {
                return;
            }
            if result
                .as_ref()
                .is_ok_and(|c| c.recording != rec || !c.replay || !c.read_only)
            {
                ctx.set(Some(Err("Wrong recording or playback status.".into())));
                return;
            }
            let c = match result {
                Ok(c) => c,
                Err(reason) => {
                    ctx.set(Some(Err(reason)));
                    return;
                }
            };
            let (restored, chosen, shown) =
                c.restore_cursor(*position.peek(), &view.peek(), &tab.peek());
            position.set(restored);
            view.set(chosen);
            tab.set(shown);
            ctx.set(Some(Ok(c)));
            if let Ok(v) = saved_json::<Value>(
                &format!("/api/recordings/{}/replay/overlays", encoded(&rec)),
                owner.clone(),
            )
            .await
                && owner.is_current()
            {
                overlay.set(v);
            }
            if let Ok(v) = saved_json::<Value>(
                &format!("/api/recordings/{}/replay/alerts", encoded(&rec)),
                owner.clone(),
            )
            .await
                && owner.is_current()
            {
                alerts.set(v["alerts"].as_array().cloned().unwrap_or_default());
            }
        });
    });

    // The layout of the chosen view (the recorded mode unless picked).
    use_effect(move || {
        let v = view();
        if v.is_empty() || !matches!(&*ctx.read(), Some(Ok(_))) {
            return;
        }
        let rec = id.peek().clone();
        let selected = rec.clone();
        let Ok(owner) = ExportOwner::capture_selected(move || {
            id.try_peek().is_ok_and(|now| *now == selected)
                && view.try_peek().is_ok_and(|now| *now == v)
        }) else {
            return;
        };
        let v = view.peek().clone();
        spawn(async move {
            match saved_json::<LayoutConfig>(
                &format!("/api/recordings/{}/replay/layout?view={v}", encoded(&rec)),
                owner.clone(),
            )
            .await
            {
                Ok(layout) if owner.is_current() => labels.set(layout_labels(&layout)),
                Err(e) if owner.is_current() => {
                    message.set(format!("Layout unavailable for this view: {e}"))
                }
                _ => {}
            }
        });
    });

    // Playback clock.
    use_future(move || async move {
        loop {
            sleep_ms(u64::from(TICK_MS)).await;
            if !*playing.peek() {
                continue;
            }
            let span = match ctx.peek().as_ref() {
                Some(Ok(c)) => match (c.start_ms, c.end_ms) {
                    (Some(a), Some(b)) => b - a,
                    _ => continue,
                },
                _ => continue,
            };
            let next = *position.peek() + (f64::from(TICK_MS) * *speed.peek()) as i64;
            if next >= span {
                position.set(span);
                playing.set(false);
            } else {
                position.set(next);
            }
        }
    });

    // Keep the sample window around the play position for the shown tab.
    use_effect(move || {
        let pos = position();
        let shown = tab();
        let Some(Ok(c)) = ctx.read().clone() else {
            return;
        };
        let (Some(start), Some(end)) = (c.start_ms, c.end_ms) else {
            return;
        };
        let at = start.saturating_add(pos);
        let covered = buffer
            .read()
            .as_ref()
            .is_some_and(|b| b.tab == shown && at >= b.from_ms && at <= b.to_ms);
        if covered
            || loading()
            || shown == "alerts"
            || failed_window.read().as_ref() == Some(&(id(), shown.clone(), at))
        {
            return;
        }
        let from = at.saturating_sub(2_000).max(start);
        let to = from.saturating_add(WINDOW_MS).min(end);
        let groups = fetch_groups(&c, &shown);
        let rec = id.peek().clone();
        let tab_now = shown.clone();
        let selected = rec.clone();
        let Ok(owner) = ExportOwner::capture_selected(move || {
            id.try_peek().is_ok_and(|now| *now == selected)
                && tab.try_peek().is_ok_and(|t| *t == tab_now)
        }) else {
            return;
        };
        loading.set(true);
        spawn(async move {
            let result = load_window(owner.clone(), rec, c.upper_id, groups, from, to).await;
            loading.set(false);
            if !owner.is_current() {
                return;
            }
            match result {
                Ok((rows, seeds)) => buffer.set(Some(Buffer {
                    tab: shown,
                    from_ms: from,
                    to_ms: to,
                    rows,
                    seeds,
                })),
                Err(e) => {
                    playing.set(false);
                    failed_window.set(Some((id.peek().clone(), shown, at)));
                    message.set(format!("Replay samples unavailable: {e}"));
                }
            }
        });
    });

    let inside_file = super::station_link::local().is_some_and(|s| !s.session.is_demo());
    let state = ctx.read().clone();
    let content = match state {
        None => rsx! { p { role: "status", "Loading the recorded context…" } },
        Some(Err(e)) => rsx! { p { role: "status", class:"gs-notice gs-notice--warn", "{e}" } },
        Some(Ok(c)) => {
            let span = c.span_ms();
            let at = c.start_ms.unwrap_or(0) + position();
            let mut frame = buffer
                .read()
                .as_ref()
                .filter(|b| b.tab == tab() && (b.from_ms..=b.to_ms).contains(&at))
                .map(|b| frame_at(&b.seeds, &b.rows, at))
                .unwrap_or(Frame {
                    at_ms: at,
                    ..Frame::default()
                });
            if tab() == "system-overview" {
                frame.ambiguous_types = super::diagrams::ambiguous_senders(
                    c.series.iter().map(|s| (&s.data_type, &s.sender_id)),
                );
            }
            let current_view = view();
            let options: Vec<String> = c.view_ids();
            let offered = options.clone();
            rsx! {
                div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:center;margin:6px 0;", role: "group", "aria-label": "Replay controls",
                    button { disabled: span == 0, onclick: move |_| playing.set(!playing()), if playing() { "Pause" } else { "Play" } }
                    button { onclick: move |_| { playing.set(false); position.set(0); }, "Rewind" }
                    label { "Speed "
                        select { value: "{speed}", onchange: move |e| if let Ok(v) = e.value().parse::<f64>() { speed.set(v.clamp(0.25, 8.0)); },
                            for s in ["0.25", "0.5", "1", "2", "4", "8"] { option { key: "{s}", value: "{s}", "{s}×" } }
                        }
                    }
                    label { style:"min-width:0;max-width:100%;", if c.hitl { "HITL view " } else { "View " }
                        select { style:"max-width:100%;box-sizing:border-box;", "aria-label": "Replay view (changes only this replay, never the station mode)", value: "{current_view}",
                            onchange: move |e| { let v = e.value(); if offered.contains(&v) { view.set(v); tab.set("overview".into()); buffer.set(None); } },
                            for v in options.iter() { option { key: "{v}", value: "{v}", "{c.view_label(v)}" if *v == c.default_view { " (recorded)" } } }
                        }
                    }
                    span { style: "font-variant-numeric:tabular-nums;", "{utc_label(at)} · {duration_label(position())} / {duration_label(span)}" }
                    if loading() { span { role: "status", "Loading samples…" } }
                }
                input { r#type: "range", "aria-label": "Replay position", min: "0", max: "{span}", step: "100", value: "{position()}", style: "width:100%;",
                    oninput: move |e| if let Ok(v) = e.value().parse::<f64>() { position.set((v as i64).clamp(0, span)); } }
                nav { style: "display:flex;gap:6px;flex-wrap:wrap;margin:6px 0;",
                    button { r#type:"button", class:if tab()=="system-overview" {"gs-btn gs-btn--primary"}else{"gs-btn gs-btn--ghost"}, "aria-pressed": if tab() == "system-overview" { "true" } else { "false" }, onclick: move |_| tab.set("system-overview".into()), "System overview" }
                    for (key, label) in c.tabs_for(&current_view).into_iter().filter(|(k, _)| k != "system-overview") {
                        button { key: "{key}", "aria-pressed": if tab() == key { "true" } else { "false" }, onclick: { let key = key.clone(); move |_| { tab.set(key.clone()); } }, "{label}" }
                    }
                }
                ReplayStage { ctx: c.clone(), view: current_view.clone(), tab: tab(), frame, labels: labels(), overlay: overlay(), alerts: alerts(), theme: theme.clone() }
                if super::station_link::local().is_none_or(|station| station.session.is_demo()) {
                    for (recording_key, recording) in super::list_keys::keyed([recording.clone()], String::clone) {
                        super::saved_video::VideoPanel {
                            key: "{recording_key}",
                            recording: if c.source_kind == "attachment" { recording } else { c.capture_id.clone().unwrap_or(recording) },
                            at_ms: at, playing: playing(), speed: speed()
                        }
                    }
                }
            }
        }
    };
    rsx! {
        section { class: "gs26-saved-replay", "data-replay": "true", "aria-label": "Saved-data replay (not live)",
            style: "min-width:0;max-width:100%;box-sizing:border-box;overflow-wrap:anywhere;border:1px solid var(--gs-line);border-radius:var(--gs-radius);padding:var(--gs-space-3);margin:var(--gs-space-2) 0;background:{theme.panel_background};color:{theme.text_primary};",
            SavedReplayHeader {recording:recording.clone(),inside_file,on_close}
            if let Some(action)=header_action { {action} }
            {content}
            if !message.read().is_empty() { p { role: "status", "{message}" } }
            // The recording's computed motor values and flight summary (any
            // recorded mode), with its motor / flight exports.
            button { r#type: "button", class: "gs-btn gs-btn--ghost", style:"max-width:100%;height:auto;line-height:1.3;white-space:normal;", "data-replay-review": "", "aria-expanded": show_review(), onclick: move |_| show_review.set(!show_review()),
                if show_review() { "Hide the motor & flight summary" } else { "Motor & flight summary / export" } }
            if show_review() {
                super::flight_review_view::RecordingReviewPanel { key: "{recording}", theme: theme.clone(), recording: recording.clone(), on_close: move |_| show_review.set(false) }
            }
        }
    }
}

#[cfg(test)]
mod tests;

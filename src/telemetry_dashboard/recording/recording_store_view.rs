//! Always-on recording: the status indicator, the rolling ring, and the
//! protected event captures (launch, each sequence run, aborts, snapshots).
use super::layout::ThemeConfig;
use super::neutral_request_owner;
use crate::telemetry_dashboard::{
    review_details,
    saved_data_delete::{self as deletion, Kind},
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Keep the shared control appearance while allowing captions to occupy two lines.
const RECORDING_STORE_CSS: &str = "
.gs26-recording-store [data-section-id='recording.store.legacy'] > ul > li {
    overflow-wrap: anywhere;
}
.gs26-dashboard-shell .gs26-recording-store button:not(.gs26-info-button) {
    max-inline-size:100%; height:auto!important; line-height:1.4!important; white-space:normal;
}
.gs26-recording-store button.gs26-info-button.gs26-info-button {
    width:max(28px,1.75em)!important; min-width:max(28px,1.75em)!important;
    height:max(28px,1.75em)!important; min-height:max(28px,1.75em)!important;
    line-height:1.1!important; box-sizing:border-box;
}
";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct RingStatus {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub segments: usize,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub budget_bytes: u64,
    /// The budget applied now: the ceiling, limited by free disk above the reserve.
    #[serde(default)]
    pub effective_budget_bytes: u64,
    #[serde(default)]
    pub oldest_ms: Option<i64>,
    #[serde(default)]
    pub newest_ms: Option<i64>,
    #[serde(default)]
    pub free_bytes: Option<u64>,
    #[serde(default)]
    pub disk: String,
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub deleted_segments: u64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct Manifest {
    pub label: String,
    pub event_start_ms: i64,
    pub event_end_ms: i64,
    pub window_start_ms: i64,
    pub window_end_ms: i64,
    #[serde(default)]
    pub station_mode: String,
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub pre_roll_truncated: bool,
    #[serde(default)]
    pub rows: BTreeMap<String, i64>,
    #[serde(default)]
    pub board_sd: Vec<BoardSdEntry>,
    /// `tank_pressure_source` / `chamber_pressure_source`: the fire's one tank
    /// and chamber PT (as in its burn report).
    #[serde(default)]
    pub details: serde_json::Value,
}

/// "Tank pressure: Valve Board PT — reason" for a capture whose burn report
/// chose its tank PT source.
pub(super) fn tank_source_line(details: &serde_json::Value) -> Option<String> {
    pt_source_line(details, "tank_pressure_source", "Tank pressure")
}

/// "Chamber pressure: DAQ PT — reason" for a capture whose burn report chose
/// its chamber PT source.
pub(super) fn chamber_source_line(details: &serde_json::Value) -> Option<String> {
    pt_source_line(details, "chamber_pressure_source", "Chamber pressure")
}

fn pt_source_line(details: &serde_json::Value, key: &str, label: &str) -> Option<String> {
    let source = details.get(key)?;
    let used = crate::telemetry_dashboard::flight::burn_report_view::pt_source_name(
        source.get("source")?.as_str()?,
    );
    let reason = source.get("reason").and_then(|r| r.as_str()).unwrap_or("");
    Some(format!("{label}: {used} — {reason}"))
}

/// A board SD launch file attached automatically to a launch capture.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct BoardSdEntry {
    pub board: String,
    pub file: String,
    pub bytes: u64,
    pub data_from_ms: i64,
    pub data_to_ms: i64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub lead_up_file: Option<String>,
    #[serde(default)]
    pub lead_up_rows: u64,
    /// `radio` or `wired` for network downloads.
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub relay: Option<RelayProvenance>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct RelayProvenance {
    #[serde(default)]
    pub via: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct Attachment {
    pub id: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct CaptureEntry {
    pub id: String,
    pub event_type: String,
    pub title: String,
    pub label: String,
    pub bytes: u64,
    pub manifest: Manifest,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

fn capture_details(capture: &CaptureEntry) -> (Vec<(String, String)>, Vec<String>) {
    let manifest = &capture.manifest;
    let mut rows = vec![("Recorded at".into(), utc_label(manifest.event_start_ms))];
    if let Some(duration) = manifest
        .window_end_ms
        .checked_sub(manifest.window_start_ms)
        .filter(|duration| *duration >= 0)
    {
        rows.push(("Recording duration".into(), duration_label(duration)));
    }
    rows.push(("File size".into(), size_label(capture.bytes)));
    let mode = manifest.station_mode.trim();
    if !mode.is_empty() {
        let mode = match mode {
            "hitl" => "HITL".to_string(),
            "test_fire" => "Test fire".to_string(),
            "normal" => "Normal".to_string(),
            other => other.replace('_', " "),
        };
        rows.push(("Recorded mode".into(), mode));
    }
    if let Some(operator) = manifest
        .operator
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        rows.push(("Recorded by".into(), operator.to_string()));
    }
    let mut notes = Vec::new();
    if let Some(result) = manifest
        .result
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        notes.push(result.to_string());
    }
    if manifest.pre_roll_truncated {
        notes.push(
            "The recording starts later than requested because older data had rolled off.".into(),
        );
    }
    (rows, notes)
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct Group {
    pub event_type: String,
    pub title: String,
    pub captures: Vec<CaptureEntry>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct LegacyEntry {
    pub id: String,
    pub bytes: u64,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct EventPolicy {
    pub auto: bool,
    pub pre_roll_s: u32,
    pub post_roll_s: u32,
    pub max_duration_s: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Settings {
    pub ring_budget_mb: u64,
    pub segment_mb: u64,
    pub warn_free_mb: u64,
    pub critical_free_mb: u64,
    #[serde(default)]
    pub reserve_free_mb: u64,
    pub events: BTreeMap<String, EventPolicy>,
    /// Collect the FC SD launch file automatically after landing.
    #[serde(default = "default_true")]
    pub fc_sd_auto_collect: bool,
    /// Also fetch the FC's 60 s lead-up.
    #[serde(default = "default_true")]
    pub fc_sd_leadup: bool,
}

fn default_true() -> bool {
    true
}

/// The automatic FC SD collection's active job.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct FcActive {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub bytes_done: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub bytes_per_second: u64,
    #[serde(default)]
    pub paused_reason: Option<String>,
    #[serde(default)]
    pub eta_seconds: Option<u64>,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub crc_errors: u64,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct FcJobBrief {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct PowerOff {
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub message: String,
}

/// `fc_sd_collect` in the store listing (older stations omit it).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct FcCollect {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub stopped: bool,
    #[serde(default)]
    pub stopped_by: Option<String>,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub rate_bytes_per_sec: u64,
    #[serde(default)]
    pub active: Option<FcActive>,
    #[serde(default)]
    pub jobs: Vec<FcJobBrief>,
    #[serde(default)]
    pub power_off: PowerOff,
    /// RRLS -> GS forward: (file, bytes done, total).
    #[serde(default)]
    pub forward: Option<(String, u64, u64)>,
    #[serde(default)]
    pub forward_message: String,
}

/// One status line for the FC collection's active job.
pub(super) fn fc_progress_text(active: &FcActive) -> String {
    let file = active.file.clone().unwrap_or_else(|| "FC SD card".into());
    let mut text = format!(
        "FC SD {file}: {}",
        if active.state.is_empty() {
            "waiting"
        } else {
            active.state.as_str()
        }
    );
    if active.total_bytes > 0 {
        let pct = (active.bytes_done as f64 * 100.0 / active.total_bytes as f64).min(100.0);
        text.push_str(&format!(
            " · {} of {} ({pct:.0} %)",
            super::sd_board_download::human_bytes(active.bytes_done),
            super::sd_board_download::human_bytes(active.total_bytes)
        ));
    }
    if active.bytes_per_second > 0 {
        text.push_str(&format!(
            " · {}/s",
            super::sd_board_download::human_bytes(active.bytes_per_second)
        ));
    }
    if let Some(eta) = active.eta_seconds {
        text.push_str(&format!(
            " · about {} left",
            duration_label(eta as i64 * 1000)
        ));
    }
    if !active.link.is_empty() {
        text.push_str(&format!(" · {} link", active.link));
    }
    if let Some(reason) = &active.paused_reason {
        text.push_str(&format!(" · paused: {reason}"));
    }
    if active.crc_errors > 0 {
        text.push_str(&format!(
            " · {} blocks re-read after a CRC error",
            active.crc_errors
        ));
    }
    text
}

/// A background DAQ lead-up fetch for an attached launch file.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct LeadUpFetch {
    pub launch_file: String,
    #[serde(default)]
    pub capture: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub fetched: u64,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct StoreView {
    #[serde(default)]
    pub always_on: bool,
    #[serde(default)]
    pub ring: RingStatus,
    #[serde(default)]
    pub in_progress: Vec<super::CaptureBriefMsg>,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub captures_bytes: u64,
    #[serde(default)]
    pub legacy: Vec<LegacyEntry>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub is_admin: bool,
    #[serde(default)]
    pub board_sd_fetch: Vec<LeadUpFetch>,
    #[serde(default)]
    pub fc_sd_collect: Option<FcCollect>,
}

fn rolling_status(always_on: bool, ring: &RingStatus, budget: u64) -> Element {
    let span = match (ring.oldest_ms, ring.newest_ms) {
        (Some(start), Some(end)) => duration_label(end.saturating_sub(start)),
        _ => "No data yet".to_owned(),
    };
    rsx! {
        p { class: "gs26-recording-always-on", role: "status",
            if always_on { "● Always recording" } else { "Recording is off" }
        }
        {review_details::metrics(vec![
            ("Recorded span".into(), span),
            ("Storage used".into(), size_label(ring.bytes)),
            ("Storage limit".into(), size_label(budget)),
        ])}
    }
}

/// The rolling store's details, shown behind the Recordings (i) so the
/// page keeps one status line.
fn rolling_store_info(ring: &RingStatus, budget_now: u64, reserve_free_mb: u64) -> String {
    let since = match (ring.oldest_ms, ring.newest_ms) {
        (Some(a), Some(b)) => format!("{} ({} → now)", duration_label(b - a), utc_label(a)),
        _ => "no data yet".to_owned(),
    };
    let free = ring
        .free_bytes
        .map(|free| format!(", {} free on disk", size_label(free)))
        .unwrap_or_default();
    format!(
        "Rolling store: {since}, {} of {} in {} segments (up to {}, keeping {reserve_free_mb} MB free for captures){free}.\n\nWhen full, the oldest rolling data is overwritten; event captures are kept until an administrator deletes them.",
        size_label(ring.bytes),
        size_label(budget_now),
        ring.segments,
        size_label(ring.budget_bytes),
    )
}

pub(super) fn size_label(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    let mib = bytes as f64 / MIB;
    if mib >= 1024.0 {
        format!("{:.1} GB", mib / 1024.0)
    } else {
        format!("{mib:.0} MB")
    }
}

pub(in crate::telemetry_dashboard) fn duration_label(ms: i64) -> String {
    let s = (ms.max(0) / 1000) as u64;
    match s {
        0..=119 => format!("{s} s"),
        120..=7199 => format!("{} min", s / 60),
        _ => format!("{:.1} h", s as f64 / 3600.0),
    }
}

pub(in crate::telemetry_dashboard) fn utc_label(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let day = seconds.div_euclid(86_400);
    let tod = seconds.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        tod / 3600,
        tod % 3600 / 60,
        tod % 60
    )
}

/// One line for the header/Actions: always on, and what is being captured.
pub(in crate::telemetry_dashboard) fn indicator_text(
    status: &super::RecordingStatusMsg,
) -> (bool, String) {
    let recording = status.mode == "recording";
    let mut text = if recording && status.always_on {
        "Recording · always on".to_owned()
    } else if recording {
        "Recording".to_owned()
    } else {
        "Not recording — check the station disk".to_owned()
    };
    for capture in &status.captures {
        let what = if capture.label.is_empty() || capture.label == capture.title {
            capture.title.clone()
        } else {
            format!("{} ({})", capture.title, capture.label)
        };
        if capture.event_end_ms.is_some() {
            text.push_str(&format!(" · saving {what}"));
        } else {
            text.push_str(&format!(" · capturing {what}"));
        }
    }
    (recording, text)
}

#[component]
pub(in crate::telemetry_dashboard) fn RecordingIndicator(
    status: Signal<super::RecordingStatusMsg>,
) -> Element {
    let (ok, text) = indicator_text(&status.read());
    let capturing = !status.read().captures.is_empty();
    rsx! {
        p {
            class: "gs26-recording-indicator",
            role: "status",
            "data-recording": if ok { "on" } else { "off" },
            "data-capturing": if capturing { "true" } else { "false" },
            style: "margin:0;display:flex;align-items:center;gap:0.5rem;flex-wrap:wrap;font-weight:700;",
            span { "aria-hidden": "true", style: if ok { "color:#ef4444;" } else { "color:#f59e0b;" }, "●" }
            "{text}"
        }
    }
}

/// Closing a removed capture also retires its local attachment views.
/// These extra IDs are for the local reader only and never enter a request.
fn removed_views(store: &StoreView, deleted: Vec<String>) -> Vec<String> {
    let mut closed = deleted
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
    for capture in store.groups.iter().flat_map(|group| &group.captures) {
        if closed.contains(&capture.id) {
            closed.extend(capture.attachments.iter().map(|row| row.id.clone()));
        }
    }
    closed.into_iter().collect()
}

fn removable_ids(store: &StoreView) -> std::collections::BTreeSet<String> {
    let mut ids = std::collections::BTreeSet::new();
    for group in &store.groups {
        for entry in &group.captures {
            ids.insert(entry.id.clone());
            ids.extend(entry.attachments.iter().map(|a| a.id.clone()));
        }
    }
    ids.extend(
        store
            .legacy
            .iter()
            .filter(|row| !row.active && row.id.starts_with("groundstation_recording_"))
            .map(|row| row.id.clone()),
    );
    ids
}

/// Recordings page: ring status, captures grouped by event type, snapshot,
/// and (administrators) settings and deletion.
#[component]
pub(super) fn RecordingStorePanel(
    theme: ThemeConfig,
    on_select: EventHandler<String>,
    #[props(default)] on_deleted: Option<EventHandler<Vec<String>>>,
    /// Opens the saved-data replay of a recording id (see `saved_replay`).
    #[props(default)]
    on_replay: Option<EventHandler<String>>,
    /// Opens the motor & flight summary of a recording id (see `flight_review_view`).
    #[props(default)]
    on_review: Option<EventHandler<String>>,
) -> Element {
    let review = move |id: String| {
        if let Some(handler) = on_review {
            handler.call(id);
        }
    };
    let replay = move |id: String| {
        on_select.call(id.clone());
        if let Some(handler) = on_replay {
            handler.call(id);
        }
    };
    let mut range_from = use_signal(String::new);
    let mut range_to = use_signal(String::new);
    let authority = neutral_request_owner::use_factory();
    let mut view = use_signal(|| None::<StoreView>);
    let mut message = use_signal(String::new);
    let mut refresh = use_signal(|| 0u32);
    let mut busy = use_signal(|| false);
    let mut label = use_signal(String::new);
    let mut minutes = use_signal(|| "2".to_string());
    let removal = deletion::use_controls(Kind::Recording);
    let bundle_media = use_signal(super::bundle_media_options::BundleMedia::default);
    // Replay bundles optionally carry the station's Excel/PDF reports (`?reports=true`).
    let mut bundle_reports = use_signal(|| false);
    let mut draft = use_signal(|| None::<Settings>);
    use_effect(move || {
        let revision = refresh();
        authority.spawn(async move {
            let reply = authority.get::<StoreView>("/api/recordings/store").await;
            if *refresh.peek() != revision {
                return;
            }
            match reply {
                Ok(next) => view.set(Some(next)),
                Err(error) => message.set(format!("Could not load recordings: {error}")),
            }
        });
    });
    let Some(current) = view.read().clone() else {
        return rsx! { section { class: "gs26-recording-store", h3 { "Recordings" } p { role: "status", "Loading recordings…{message}" } } };
    };
    let ring = current.ring.clone();
    // Older stations report only the ceiling.
    let budget_now = if ring.effective_budget_bytes > 0 {
        ring.effective_budget_bytes
    } else {
        ring.budget_bytes
    };
    let minutes_rule =
        crate::telemetry_dashboard::settings::numeric_draft::NumberRule::from_attributes(
            Some("1"),
            Some("240"),
            true,
            false,
        );
    let minutes_checked =
        crate::telemetry_dashboard::settings::numeric_draft::validate(&minutes(), &minutes_rule);
    let minutes_problem = minutes_checked.clone().err();
    let snapshot = move |_| {
        let Ok(Some(minutes_value)) = minutes_checked.clone() else {
            return;
        };
        let minutes_value = minutes_value as u32;
        let body = serde_json::json!({"label": label(), "before_s": minutes_value * 60});
        busy.set(true);
        authority.spawn(async move {
            match authority
                .post::<_, serde_json::Value>("/api/recordings/snapshot", &body)
                .await
            {
                Ok(_) => {
                    message.set(
                        "Protected capture requested. It appears below once saved (a few seconds)."
                            .into(),
                    );
                    label.set(String::new());
                }
                Err(error) => message.set(format!("Snapshot failed: {error}")),
            }
            busy.set(false);
            refresh += 1;
        });
    };
    rsx! {
        section { class: "gs26-recording-store", style: "display:flex;flex-direction:column;gap:8px;min-width:0;",
            style { {RECORDING_STORE_CSS} }
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title: "Recordings".to_string(),
                info: rolling_store_info(&ring, budget_now, current.settings.reserve_free_mb),
            }
            {rolling_status(current.always_on, &ring, budget_now)}
            if let Some(warning) = ring.warning.clone() {
                p { role: "alert", style: "color:{theme.warning_text};background:{theme.warning_background};border:1px solid {theme.warning_border};padding:6px;border-radius:6px;", "{warning}" }
            }
            if !current.in_progress.is_empty() {
                ul { "aria-label": "Captures in progress",
                    for c in current.in_progress.iter() {
                        li { key: "{c.kind}-{c.event_start_ms}",
                            if c.event_end_ms.is_some() { "Saving " } else { "Capturing " }
                            "{c.title}"
                            if !c.label.is_empty() && c.label != c.title { " — {c.label}" }
                            " (since {utc_label(c.event_start_ms)})"
                        }
                    }
                }
            }
            crate::telemetry_dashboard::RememberedDetails { section_id: "recording.store.save_capture_help", class: "gs-info", summary: rsx! { "Save a protected capture now" },
                p { "Copies the last minutes of the rolling store into a protected capture (events/manual) that is never overwritten." }
                div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
                    label { "Label " input { r#type: "text", maxlength: "80", value: "{label}", placeholder: "e.g. Leak check", oninput: move |e| label.set(e.value()) } }
                    label { "Minutes before now " crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "1", max: "240", integer: true, value: "{minutes}", oninput: move |raw: String| minutes.set(raw) } }
                    button { disabled: busy() || !current.always_on || minutes_problem.is_some(), onclick: snapshot, "Save protected capture" }
                    if let Some(problem) = minutes_problem.clone() { span { role: "status", "Minutes before now: {problem}" } }
                }
            }
            if current.board_sd_fetch.iter().any(|f| !f.done) {
                ul { "aria-label": "Board SD lead-up fetches", class: "gs26-leadup-fetch",
                    for fetch in current.board_sd_fetch.iter().filter(|f| !f.done) {
                        li { key: "{fetch.launch_file}", role: "status",
                            "DAQ lead-up for {fetch.launch_file} ({fetch.phase}): {fetch.message}"
                        }
                    }
                }
            }
            if crate::auth::can_upload_board_data() {
                super::board_sd_upload::BoardSdUpload { on_change: move |_| refresh += 1 }
            }
            if on_replay.is_some() {
                crate::telemetry_dashboard::RememberedDetails { section_id: "recording.store.replay_range", class: "gs-info", "data-replay-range": "true", summary: rsx! { "Replay a time range of the rolling store" },
                    p { "Replays every rolling segment the range touches as one recording (up to 6 hours), in the station mode recorded at the time." }
                    div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
                        label { "From (UTC) " input { r#type: "datetime-local", value: "{range_from}", oninput: move |e| range_from.set(e.value()) } }
                        label { "To (UTC) " input { r#type: "datetime-local", value: "{range_to}", oninput: move |e| range_to.set(e.value()) } }
                        button { onclick: move |_| {
                            match (super::recording_download::input_utc_ms(&range_from()), super::recording_download::input_utc_ms(&range_to())) {
                                (Ok(a), Ok(b)) if b > a => replay(super::saved_replay::range_id(a, b)),
                                (Ok(_), Ok(_)) => message.set("The range must end after it starts.".into()),
                                (Err(e), _) | (_, Err(e)) => message.set(e),
                            }
                        }, "Replay range" }
                        if on_review.is_some() {
                            button { "data-review-range": "", onclick: move |_| {
                                match (super::recording_download::input_utc_ms(&range_from()), super::recording_download::input_utc_ms(&range_to())) {
                                    (Ok(a), Ok(b)) if b > a => review(super::saved_replay::range_id(a, b)),
                                    (Ok(_), Ok(_)) => message.set("The range must end after it starts.".into()),
                                    (Err(e), _) | (_, Err(e)) => message.set(e),
                                }
                            }, "Motor & flight summary of the range" }
                        }
                    }
                }
            }
            if let Some(fc) = current.fc_sd_collect.clone() {
                FcCollectPanel { fc, busy: busy(), on_action: move |path: &'static str| {
                    busy.set(true);
                    authority.spawn(async move {
                        match authority.post::<_, serde_json::Value>(path, &serde_json::json!({})).await {
                            Ok(_) => message.set(if path.ends_with("stop") { "FC SD collection stopped; it stays stopped until resumed.".into() } else { "FC SD collection resumed.".into() }),
                            Err(error) => message.set(format!("FC SD collection: {error}")),
                        }
                        busy.set(false);
                        refresh += 1;
                    });
                } }
            }
            div { class: "gs26-info-heading",
                h4 { style: "margin:0;", "Event captures ({size_label(current.captures_bytes)})" }
                crate::telemetry_dashboard::settings::info_modal::InfoButton {
                    title: "Event captures".to_string(),
                    body: "Launches, aborts and every station sequence are captured automatically. Captures are kept until an administrator deletes them.".to_string(),
                }
            }
            super::bundle_media_options::BundleMediaToggles { choice: bundle_media }
            label { title: "Adds the station's Excel and PDF reports of the whole recording (up to 16 MB) to each replay bundle you download. Without them the offline app builds the same reports itself.",
                input { r#type: "checkbox", "data-bundle-reports": "", checked: bundle_reports(), onchange: move |e| bundle_reports.set(e.checked()) }
                " Include the Excel and PDF reports in replay bundles"
            }
            if removal.allowed() {
                {removal.toolbar(removable_ids(&current),busy())}
            }
            deletion::ReviewDialog { controls:removal, on_finished:move |ids:Vec<String>|{
                if let Some(notify)=on_deleted {
                    let closed=if let Some(store)=view.peek().as_ref(){removed_views(store,ids)}else{ids};
                    notify.call(closed);
                }
                refresh += 1;
            } }
            if current.groups.is_empty() { p { class: "gs-empty", "No event captures yet." } }
            for group in current.groups.iter() {
                crate::telemetry_dashboard::RememberedDetails { section_id: "recording.store.group.{group.event_type}", key: "{group.event_type}", default_open: true, summary: rsx! { "{group.title} ({group.captures.len()})" },
                    ul { style: "list-style:none;padding:0;margin:0;display:flex;flex-direction:column;gap:6px;",
                        for capture in group.captures.iter() {
                            li { key: "{capture.id}", class: "gs26-capture", style: "border:1px solid {theme.border};border-radius:8px;padding:6px;min-width:0;overflow-wrap:anywhere;",
                                strong { "{capture.label}" }
                                {let (rows, notes) = capture_details(capture);
                                    review_details::section("Capture details", rows, notes)}
                                div { style: "display:flex;gap:6px;flex-wrap:wrap;margin-top:4px;",
                                    button { onclick: { let id = capture.id.clone(); move |_| on_select.call(id.clone()) }, "Select for CSV / report / replay" }
                                    button { "data-replay-open": "{capture.id}", onclick: { let id = capture.id.clone(); move |_| replay(id.clone()) }, "Replay" }
                                    if !capture.manifest.board_sd.is_empty() {
                                        button { onclick: { let id = super::saved_replay::merge_sd_id(&capture.id); move |_| replay(id.clone()) }, "Replay with board SD" }
                                        button { onclick: { let id = super::saved_replay::sd_only_id(&capture.id); move |_| replay(id.clone()) }, "Replay board SD only" }
                                    }
                                    if on_review.is_some() {
                                        button { "data-review-open": "{capture.id}", onclick: { let id = capture.id.clone(); move |_| review(id.clone()) }, "Motor & flight summary / export" }
                                    }
                                    button { disabled: busy(), onclick: {
                                        let id = capture.id.clone();
                                        move |_| {
                                            let id = id.clone();
                                            let owner = match super::recording_download::ExportOwner::capture() { Ok(owner) => owner, Err(error) => { message.set(error); return; } };
                                            busy.set(true);
                                            spawn(async move {
                                                let result = super::recording_download::download_csv_path_owned(&format!("/api/recordings/{id}/file"), &id, owner.clone()).await;
                                                if owner.is_current() { message.set(result.unwrap_or_else(|error| format!("Download failed: {error}"))); }
                                                busy.set(false);
                                            });
                                        }
                                    }, "Download database" }
                                    button { disabled: busy(), title: "Everything needed to replay this recording with no station: rows, layout, calibration, diagrams, vehicle geometry, summaries and the CSV. Open it with Open replay file on the connection screen.", onclick: {
                                        let id = capture.id.clone();
                                        move |_| {
                                            let id = id.clone();
                                            let owner = match super::recording_download::ExportOwner::capture() { Ok(owner) => owner, Err(error) => { message.set(error); return; } };
                                            busy.set(true);
                                            spawn(async move {
                                                let name = format!("{}.gsreplay", id.trim_end_matches(".db"));
                                                let media = bundle_media.peek().query();
                                                let query = match (media.is_empty(), bundle_reports()) {
                                                    (true, true) => "?reports=true".to_string(),
                                                    (false, true) => format!("{media}&reports=true"),
                                                    _ => media,
                                                };
                                                let result = super::recording_download::download_csv_path_owned(&format!("/api/recordings/{id}/bundle{query}"), &name, owner.clone()).await;
                                                if owner.is_current() { message.set(result.unwrap_or_else(|error| format!("Download failed: {error}"))); }
                                                busy.set(false);
                                            });
                                        }
                                    }, "Download replay bundle" }
                                }
                                {removal.row(&capture.id,&capture.label,busy())}
                                if let Some(line) = tank_source_line(&capture.manifest.details) {
                                    div { class: "gs26-tank-source", "{line}" }
                                }
                                if let Some(line) = chamber_source_line(&capture.manifest.details) {
                                    div { class: "gs26-chamber-source", "{line}" }
                                }
                                for entry in capture.manifest.board_sd.iter() {
                                    div { key: "{entry.board}-{entry.file}", class: "gs26-board-sd",
                                        "{entry.board} SD launch file {entry.file} · {size_label(entry.bytes)} · {duration_label(entry.data_to_ms - entry.data_from_ms)}"
                                        if entry.lead_up_file.is_some() { " · with {entry.lead_up_rows} lead-up rows" }
                                        if let Some(link) = entry.link.clone() { " · {link} link" }
                                        if let Some(relay) = entry.relay.clone() { " · via {relay.via}" }
                                        " "
                                        for file in std::iter::once(entry.file.clone()).chain(entry.lead_up_file.clone()) {
                                            button { key: "{file}", disabled: busy(), onclick: {
                                                let path = format!("/api/recordings/{}/board_sd/{}/{}", capture.id, entry.board, file);
                                                let save_as = format!("{}-{}", entry.board, file);
                                                move |_| {
                                                    let (path, save_as) = (path.clone(), save_as.clone());
                                                    let owner = match super::recording_download::ExportOwner::capture() { Ok(owner) => owner, Err(error) => { message.set(error); return; } };
                                                    busy.set(true);
                                                    spawn(async move {
                                                        let result = super::recording_download::download_csv_path_owned(&path, &save_as, owner.clone()).await;
                                                        if owner.is_current() { message.set(result.unwrap_or_else(|error| format!("Download failed: {error}"))); }
                                                        busy.set(false);
                                                    });
                                                }
                                            }, if file.ends_with(".leadup.csv") { "Download lead-up" } else { "Download" } }
                                        }
                                    }
                                }
                                for attachment in capture.attachments.iter() {
                                    div { key: "{attachment.id}",
                                        "Attached board SD import · {size_label(attachment.bytes)} "
                                        button { onclick: { let id = attachment.id.clone(); move |_| on_select.call(id.clone()) }, "Select" }
                                        button { onclick: { let id = attachment.id.clone(); move |_| replay(id.clone()) }, "Replay" }
                                        {removal.row(&attachment.id,&attachment.id,busy())}
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !current.legacy.is_empty() {
                crate::telemetry_dashboard::RememberedDetails {
                    section_id: "recording.store.legacy",
                    summary: rsx! { "Other saved recordings ({current.legacy.len()})" },
                    p { "Session files recorded before the rolling store. They stay readable and exportable." }
                    ul {
                        for entry in current.legacy.iter() {
                            li { key: "{entry.id}", "{entry.id} · {size_label(entry.bytes)} "
                                button { onclick: { let id = entry.id.clone(); move |_| on_select.call(id.clone()) }, "Select" }
                                button { onclick: { let id = entry.id.clone(); move |_| replay(id.clone()) }, "Replay" }
                                if !entry.active && entry.id.starts_with("groundstation_recording_") {
                                    {removal.row(&entry.id,&entry.id,busy())}
                                }
                            }
                        }
                    }
                }
            }
            if current.is_admin {
                crate::telemetry_dashboard::RememberedDetails { section_id: "recording.store.settings", class: "gs26-recording-settings", summary: rsx! { "Recording settings (administrators)" },
                    {
                        let settings = draft.read().clone().unwrap_or_else(|| current.settings.clone());
                        rsx! { RecordingSettingsForm { settings, busy: busy(), on_change: move |next| draft.set(Some(next)), on_save: move |next: Settings| {
                            busy.set(true);
                            authority.spawn(async move {
                                match authority.post::<_, Settings>("/api/recordings/settings", &next).await {
                                    Ok(saved) => { draft.set(Some(saved)); message.set("Recording settings saved.".into()); }
                                    Err(error) => message.set(format!("Saving settings failed: {error}")),
                                }
                                busy.set(false);
                                refresh += 1;
                            });
                        } } }
                    }
                }
            }
            div { style: "display:flex;gap:8px;", button { disabled: busy(), onclick: move |_| refresh += 1, "Refresh" } }
            p { role: "status", style: "overflow-wrap:anywhere;", "{message}" }
        }
    }
}

/// Recordings panel: the automatic FC SD collection after landing, the
/// "AV bay can be powered off" readiness, RRLS forward progress, Stop/Resume.
#[component]
fn FcCollectPanel(fc: FcCollect, busy: bool, on_action: EventHandler<&'static str>) -> Element {
    let who = fc
        .stopped_by
        .clone()
        .unwrap_or_else(|| "an operator".into());
    let idle = fc.active.is_none() && !fc.stopped && !fc.power_off.ready && fc.jobs.is_empty();
    if idle && fc.forward.is_none() {
        return rsx! { p { class: "gs26-fc-sd", style: "margin:0;", if fc.enabled { "FC SD: auto-collected after landing ({fc.link} link)" } else { "FC SD: auto-collection off (Recording settings)" } } };
    }
    rsx! {
        div { class: "gs26-fc-sd", role: "status", style: "display:flex;flex-direction:column;gap:4px;",
            p { style: "margin:0;font-weight:700;", "data-ready": if fc.power_off.ready { "true" } else { "false" },
                if fc.power_off.ready { "✔ " } else { "" }
                "{fc.power_off.message}"
            }
            if let Some(active) = fc.active.clone() {
                p { style: "margin:0;", "{fc_progress_text(&active)}" }
            } else if let Some(last) = fc.jobs.first() {
                p { style: "margin:0;", "FC SD: {last.message}" }
            }
            if let Some((file, done, total)) = fc.forward.clone() {
                p { style: "margin:0;", "RRLS → GS forward: {file} · {super::sd_board_download::human_bytes(done)} of {super::sd_board_download::human_bytes(total)}" }
            } else if !fc.forward_message.is_empty() {
                p { style: "margin:0;", "RRLS → GS: {fc.forward_message}" }
            }
            if fc.stopped {
                p { style: "margin:0;", "Stopped by {who}; it stays stopped until resumed." }
            }
            div { style: "display:flex;gap:6px;flex-wrap:wrap;",
                if fc.stopped {
                    button { disabled: busy, onclick: move |_| on_action.call("/api/sd_download/fc/resume"), "Resume FC SD collection" }
                } else {
                    button { disabled: busy, onclick: move |_| on_action.call("/api/sd_download/fc/stop"), "Stop FC SD collection" }
                }
            }
        }
    }
}

/// A whole-number setting, applied on blur or Enter once valid; while its
/// text is unusable `errors` holds it and Save waits.
fn number_input(
    name: String,
    value: u64,
    errors: Signal<crate::telemetry_dashboard::settings::numeric_draft::NumberFormErrors>,
    on: impl Fn(u64) + 'static,
) -> Element {
    rsx! {
        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
            aria_label: name, min: "0", integer: true, value: "{value}", input_style: "width:7em;", form: errors,
            oncommit: move |v: Option<f64>| if let Some(v) = v { on(v as u64) },
        }
    }
}

#[component]
fn RecordingSettingsForm(
    settings: Settings,
    busy: bool,
    on_change: EventHandler<Settings>,
    on_save: EventHandler<Settings>,
) -> Element {
    let s = settings.clone();
    let errors =
        use_signal(crate::telemetry_dashboard::settings::numeric_draft::NumberFormErrors::new);
    let problem = crate::telemetry_dashboard::settings::numeric_draft::form_problem(&errors.read());
    rsx! {
        div { style: "display:flex;flex-direction:column;gap:6px;",
            div { style: "display:flex;gap:10px;flex-wrap:wrap;",
                label { "Rolling store size (MB) " {number_input("Rolling store size (MB)".to_string(), s.ring_budget_mb, errors, { let s = s.clone(); move |v| { let mut n = s.clone(); n.ring_budget_mb = v; on_change.call(n); } })} }
                label { "Segment size (MB) " {number_input("Segment size (MB)".to_string(), s.segment_mb, errors, { let s = s.clone(); move |v| { let mut n = s.clone(); n.segment_mb = v; on_change.call(n); } })} }
                label { "Warn below free (MB) " {number_input("Warn below free (MB)".to_string(), s.warn_free_mb, errors, { let s = s.clone(); move |v| { let mut n = s.clone(); n.warn_free_mb = v; on_change.call(n); } })} }
                label { "Keep free for captures and the OS (MB) " {number_input("Keep free for captures and the OS (MB)".to_string(), s.reserve_free_mb, errors, { let s = s.clone(); move |v| { let mut n = s.clone(); n.reserve_free_mb = v; on_change.call(n); } })} }
                label { "Shrink ring below free (MB) " {number_input("Shrink ring below free (MB)".to_string(), s.critical_free_mb, errors, { let s = s.clone(); move |v| { let mut n = s.clone(); n.critical_free_mb = v; on_change.call(n); } })} }
            }
            table { class: "gs26-capture-policies",
                thead { tr { th { "Event" } th { "Auto-capture" } th { "Pre-roll (s)" } th { "Post-roll (s)" } th { "Max length (s)" } } }
                tbody {
                    for (kind, policy) in s.events.clone().into_iter() {
                        tr { key: "{kind}",
                            td { "{kind}" }
                            td { input { r#type: "checkbox", checked: policy.auto, disabled: kind == "manual", onchange: { let s = s.clone(); let kind = kind.clone(); move |e: Event<FormData>| { let mut n = s.clone(); if let Some(p) = n.events.get_mut(&kind) { p.auto = e.checked(); } on_change.call(n); } } } }
                            td { {number_input(format!("{kind} pre-roll (s)"), policy.pre_roll_s.into(), errors, { let s = s.clone(); let kind = kind.clone(); move |v| { let mut n = s.clone(); if let Some(p) = n.events.get_mut(&kind) { p.pre_roll_s = v.min(u32::MAX.into()) as u32; } on_change.call(n); } })} }
                            td { {number_input(format!("{kind} post-roll (s)"), policy.post_roll_s.into(), errors, { let s = s.clone(); let kind = kind.clone(); move |v| { let mut n = s.clone(); if let Some(p) = n.events.get_mut(&kind) { p.post_roll_s = v.min(u32::MAX.into()) as u32; } on_change.call(n); } })} }
                            td { {number_input(format!("{kind} max length (s)"), policy.max_duration_s.into(), errors, { let s = s.clone(); let kind = kind.clone(); move |v| { let mut n = s.clone(); if let Some(p) = n.events.get_mut(&kind) { p.max_duration_s = v.min(u32::MAX.into()) as u32; } on_change.call(n); } })} }
                        }
                    }
                }
            }
            div { style: "display:flex;gap:10px;flex-wrap:wrap;",
                label { input { r#type: "checkbox", checked: s.fc_sd_auto_collect, onchange: { let s = s.clone(); move |e: Event<FormData>| { let mut n = s.clone(); n.fc_sd_auto_collect = e.checked(); on_change.call(n); } } } " Collect the FC SD launch file automatically after landing" }
                label { input { r#type: "checkbox", checked: s.fc_sd_leadup, disabled: !s.fc_sd_auto_collect, onchange: { let s = s.clone(); move |e: Event<FormData>| { let mut n = s.clone(); n.fc_sd_leadup = e.checked(); on_change.call(n); } } } " Also fetch the FC's 60 s lead-up" }
            }
            p { "Values are clamped by the station (ring at least 256 MB; pre/post-roll at most 4 h)." }
            if let Some(problem) = problem.clone() { p { role: "alert", "Save unavailable: {problem}" } }
            button { disabled: busy || problem.is_some(), onclick: { let s = s.clone(); move |_| on_save.call(s.clone()) }, "Save recording settings" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_fixture() -> StoreView {
        let mut value = store_fixture_base();
        value["groups"][0]["captures"][0]["manifest"]["board_sd"] = serde_json::json!([{
            "board": "DAQ", "file": "DAQ_LAUNCH_0007.CSV", "bytes": 4096, "sha256": "ab",
            "data_from_ms": 1_800_000_000_000i64, "data_to_ms": 1_800_000_020_000i64, "rows": 100,
            "matched_by": "utc_window", "source": "network_download",
            "lead_up_file": "DAQ_LAUNCH_0007.leadup.csv", "lead_up_from_ms": 1_799_999_940_000i64, "lead_up_rows": 40}]);
        serde_json::from_value(value).unwrap()
    }

    fn store_fixture_base() -> serde_json::Value {
        serde_json::json!({
            "always_on": true,
            "ring": {"enabled": true, "segments": 3, "bytes": 200u64 * 1024 * 1024, "budget_bytes": 51200u64 * 1024 * 1024, "effective_budget_bytes": 9000u64 * 1024 * 1024,
                     "segment_bytes": 64u64 * 1024 * 1024, "oldest_ms": 1_800_000_000_000i64, "newest_ms": 1_800_003_600_000i64,
                     "active_segment": "rolling.segment_x.db", "free_bytes": 1500u64 * 1024 * 1024, "disk": "low",
                     "deleted_segments": 0, "pinned_from_ms": null, "warning": "Station disk is low (1500 MB free)."},
            "in_progress": [{"kind": "fill", "title": "Fill", "label": "Fill", "event_start_ms": 1_800_003_000_000i64, "event_end_ms": null}],
            "groups": [{"event_type": "nitrogen_test", "title": "Nitrogen pressure test", "captures": [{
                "id": "event.nitrogen_test.2027-01-15_08-00-00_000_n2.db", "event_type": "nitrogen_test", "title": "Nitrogen pressure test",
                "label": "N2 test", "bytes": 1024u64 * 1024,
                "manifest": {"format": "seds-gs-event-capture", "label": "N2 test", "event_start_ms": 1_800_000_000_000i64, "event_end_ms": 1_800_000_600_000i64,
                    "window_start_ms": 1_799_999_880_000i64, "window_end_ms": 1_800_000_720_000i64, "station_mode": "normal",
                    "operator": "alice", "result": "Passed: holds", "pre_roll_truncated": false, "rows": {"telemetry": 10},},
                "attachments": [{"id": "event.nitrogen_test.2027-01-15_08-00-00_000_n2.groundstation_recording_1.db", "bytes": 10}]}]}],
            "captures_bytes": 2u64 * 1024 * 1024,
            "legacy": [{"id": "groundstation_recording_2026-11-09_06-26-25_821.db", "bytes": 195252224u64, "active": false, "kind": "legacy"}],
            "settings": {"ring_budget_mb": 51200, "segment_mb": 64, "warn_free_mb": 2048, "critical_free_mb": 512, "reserve_free_mb": 8192,
                         "events": {"fill": {"auto": true, "pre_roll_s": 120, "post_roll_s": 120, "max_duration_s": 21600}}},
            "is_admin": true,
            "board_sd_fetch": [{"capture": "recordings/events/launch/x", "launch_file": "DAQ_LAUNCH_0007.CSV", "from_ms": 1, "to_ms": 2,
                                "source": "DAQ_1_000.CSV", "fetched": 2048, "phase": "fetching", "message": "2048 of about 6600000 bytes", "done": false}]
        })
    }

    #[test]
    fn rolling_status_keeps_the_recording_state_and_each_storage_reading_separate() {
        let mut dom = VirtualDom::new(|| rolling_status(false, &RingStatus::default(), 0));
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains("Recording is off"));
        for text in [
            "Recorded span",
            "No data yet",
            "Storage used",
            "Storage limit",
        ] {
            assert!(html.contains(text), "{html}");
        }
        assert_eq!(html.matches("0 MB").count(), 2, "{html}");
        assert!(!html.contains("0 MB of 0 MB"));
        let mut dom = VirtualDom::new(|| {
            let ring = RingStatus {
                oldest_ms: Some(1000),
                newest_ms: Some(61000),
                bytes: 1048576,
                ..Default::default()
            };
            rolling_status(true, &ring, 3 * 1048576)
        });
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        for text in ["Always recording", "60 s", "1 MB", "3 MB"] {
            assert!(html.contains(text), "{html}");
        }
    }

    #[test]
    fn capture_details_keep_file_facts_separate_from_recorded_notes() {
        let capture = CaptureEntry {
            id: "internal-library-entry".into(),
            event_type: "manual".into(),
            title: "Desk notes".into(),
            label: "Reading room".into(),
            bytes: 3 * 1024 * 1024,
            attachments: vec![],
            manifest: Manifest {
                event_start_ms: 1_800_000_000_000,
                window_start_ms: 1_799_999_999_000,
                window_end_ms: 1_800_000_004_000,
                station_mode: "reading_room".into(),
                operator: Some("   ".into()),
                result: Some("Older notes were archived.".into()),
                pre_roll_truncated: true,
                ..Default::default()
            },
        };
        let (rows, notes) = capture_details(&capture);
        assert_eq!(
            rows,
            [
                (
                    "Recorded at".to_string(),
                    "2027-01-15 08:00:00 UTC".to_string()
                ),
                ("Recording duration".to_string(), "5 s".to_string()),
                ("File size".to_string(), "3 MB".to_string()),
                ("Recorded mode".to_string(), "reading room".to_string()),
            ]
        );
        assert!(
            notes
                .iter()
                .any(|note| note == "Older notes were archived.")
        );
        assert_eq!(notes.len(), 2);
        let mut capture = capture;
        capture.manifest.window_end_ms = capture.manifest.window_start_ms - 1;
        capture.manifest.result = None;
        capture.manifest.pre_roll_truncated = false;
        let (rows, notes) = capture_details(&capture);
        assert!(notes.is_empty());
        assert!(!rows.iter().any(|(label, _)| label == "Recording duration"));
    }

    #[test]
    fn removing_a_capture_also_closes_its_attached_recording_only() {
        let store = store_fixture();
        let parent = &store.groups[0].captures[0];
        let attachment = &parent.attachments[0].id;
        let unrelated = &store.legacy[0].id;
        let closed = removed_views(&store, vec![parent.id.clone()]);
        assert!(closed.contains(attachment));
        assert!(closed.contains(&parent.id));
        assert!(!closed.contains(unrelated));
        assert_eq!(
            removed_views(&store, vec![attachment.clone()]),
            vec![attachment.clone()]
        );
        assert_eq!(
            removed_views(&store, vec![unrelated.clone()]),
            vec![unrelated.clone()]
        );
        assert!(removed_views(&store, vec![]).is_empty());
    }

    #[test]
    fn delete_selection_covers_saved_ids_and_excludes_rolling_and_active_files() {
        let mut store = store_fixture();
        let capture = &store.groups[0].captures[0];
        let expected = std::collections::BTreeSet::from([
            capture.id.clone(),
            capture.attachments[0].id.clone(),
            store.legacy[0].id.clone(),
        ]);
        store.legacy.push(LegacyEntry {
            id: "rolling.pending.db".into(),
            bytes: 8,
            active: false,
        });
        store.legacy.push(LegacyEntry {
            id: "groundstation_recording_now.db".into(),
            bytes: 2,
            active: true,
        });
        assert_eq!(removable_ids(&store), expected);
    }

    #[test]
    fn store_listing_decodes_ring_groups_legacy_and_settings() {
        let view = store_fixture();
        assert!(view.always_on);
        assert_eq!(view.ring.segments, 3);
        assert_eq!(
            view.groups[0].captures[0].manifest.result.as_deref(),
            Some("Passed: holds")
        );
        assert_eq!(view.groups[0].captures[0].attachments.len(), 1);
        assert_eq!(
            view.legacy[0].id,
            "groundstation_recording_2026-11-09_06-26-25_821.db"
        );
        assert_eq!(view.settings.events["fill"].pre_roll_s, 120);
        assert_eq!(view.settings.reserve_free_mb, 8192);
        assert_eq!(view.board_sd_fetch[0].phase, "fetching");
        assert_eq!(view.board_sd_fetch[0].fetched, 2048);
        assert_eq!(view.ring.effective_budget_bytes, 9000 * 1024 * 1024);
        assert!(
            view.settings.fc_sd_auto_collect && view.settings.fc_sd_leadup,
            "older stations: on"
        );
        assert!(view.fc_sd_collect.is_none());
        let board = &view.groups[0].captures[0].manifest.board_sd[0];
        assert_eq!((board.board.as_str(), board.lead_up_rows), ("DAQ", 40));
        assert_eq!(
            board.lead_up_file.as_deref(),
            Some("DAQ_LAUNCH_0007.leadup.csv")
        );
        let round = serde_json::to_value(&view.settings).unwrap();
        assert_eq!(round["events"]["fill"]["max_duration_s"], 21600);
    }

    #[test]
    fn recordings_page_renders_ring_captures_legacy_and_admin_controls() {
        #[component]
        fn Harness() -> Element {
            let view = store_fixture();
            rsx! { RecordingSettingsForm { settings: view.settings.clone(), busy: false, on_change: |_| {}, on_save: |_| {} } }
        }
        let mut dom = VirtualDom::new(Harness);
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains("Rolling store size (MB)"), "{html}");
        assert!(html.contains("Keep free for captures and the OS (MB)"));
        assert!(html.contains("8192"));
        assert!(html.contains("Pre-roll (s)"));
        assert!(html.contains("21600"));
    }

    #[test]
    fn fc_collection_decodes_and_renders_progress_power_off_and_stop() {
        let fc: FcCollect = serde_json::from_value(serde_json::json!({
            "enabled": true, "lead_up_enabled": true, "stopped": false, "stopped_by": null, "link": "radio", "rate_bytes_per_sec": 512,
            "active": {"id": 1, "state": "paused", "file": "irec_LAUNCH-1799999990-000.csv", "bytes_done": 1024 * 1024, "total_bytes": 2 * 1024 * 1024,
                       "bytes_per_second": 512, "paused_reason": "commands were sent recently", "eta_seconds": 2048, "link": "radio", "crc_errors": 2, "message": ""},
            "jobs": [{"id": 1, "phase": "paused", "message": "paused", "done": false}],
            "power_off": {"ready": false, "at": null, "message": "FC SD not yet collected: keep the AV bay powered"},
            "forward": ["irec_LAUNCH-1799999990-000.csv", 512, 4096], "forward_message": "", "rrls_outbox": []
        })).unwrap();
        let text = fc_progress_text(fc.active.as_ref().unwrap());
        assert!(
            text.contains("50 %")
                && text.contains("paused: commands were sent recently")
                && text.contains("radio link"),
            "{text}"
        );
        #[component]
        fn Harness(fc: FcCollect) -> Element {
            rsx! { FcCollectPanel { fc, busy: false, on_action: |_| {} } }
        }
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { fc: fc.clone() });
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(
            html.contains("keep the AV bay powered")
                && html.contains("Stop FC SD collection")
                && html.contains("RRLS → GS forward"),
            "{html}"
        );
        let ready = FcCollect {
            stopped: true,
            power_off: PowerOff {
                ready: true,
                at: Some("RRLS".into()),
                message:
                    "FC SD fully received by RRLS, checksums verified: AV bay can be powered off"
                        .into(),
            },
            ..fc
        };
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { fc: ready });
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(
            html.contains("AV bay can be powered off") && html.contains("Resume FC SD collection"),
            "{html}"
        );
        let settings: Settings = serde_json::from_value(serde_json::json!({"ring_budget_mb": 1, "segment_mb": 1, "warn_free_mb": 1, "critical_free_mb": 1, "events": {}, "fc_sd_auto_collect": false})).unwrap();
        assert!(!settings.fc_sd_auto_collect && settings.fc_sd_leadup);
        assert_eq!(
            serde_json::to_value(&settings).unwrap()["fc_sd_auto_collect"],
            false,
            "round-trips to the station"
        );
    }

    #[test]
    fn indicator_says_always_on_and_names_captures() {
        let status: super::super::RecordingStatusMsg = serde_json::from_value(serde_json::json!({
            "mode": "recording", "db_path": "x", "always_on": true,
            "captures": [{"kind": "launch", "title": "Launch", "label": "Launch", "event_start_ms": 1, "event_end_ms": null},
                         {"kind": "fill", "title": "Fill", "label": "Top-off", "event_start_ms": 1, "event_end_ms": 2}]
        }))
        .unwrap();
        let (on, text) = indicator_text(&status);
        assert!(on);
        assert_eq!(
            text,
            "Recording · always on · capturing Launch · saving Fill (Top-off)"
        );
        let old: super::super::RecordingStatusMsg =
            serde_json::from_value(serde_json::json!({"mode": "idle", "db_path": null})).unwrap();
        assert!(
            !indicator_text(&old).0,
            "an older station without the ring still decodes"
        );
    }

    #[test]
    fn labels_are_readable() {
        assert_eq!(size_label(64 * 1024 * 1024), "64 MB");
        assert_eq!(size_label(4096 * 1024 * 1024), "4.0 GB");
        assert_eq!(duration_label(90_000), "90 s");
        assert_eq!(duration_label(3_600_000), "60 min");
        assert_eq!(utc_label(1_800_000_000_000), "2027-01-15 08:00:00 UTC");
    }
}

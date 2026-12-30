//! Messages the station sends over the WebSocket, and their decoding.
use super::*;

#[derive(Deserialize, Debug)]
#[serde(tag = "ty", content = "data")]
pub(super) enum WsInMsg {
    DashboardReset,
    CalibrationChanged,
    Telemetry(TelemetryRow),
    TelemetryBatch(Vec<TelemetryRow>),
    FlightState(FlightStateMsg),
    MissionPhase(mission_phase::MissionPhaseView),
    FlightMaxima(mission_phase::FlightMaximaView),
    FcEstimator(fc_estimator_notice::FcEstimatorView),
    IgtStatus(igt::IgtStatus),
    ProximityLock(proximity_lock::Status),
    LaunchClock(LaunchClockMsg),
    Warning(AlertMsg),
    Error(AlertMsg),
    AlertAckState(AlertAckStateMsg),
    DisconnectionNotesChanged,
    AlertReviewsChanged,
    SessionChanged,
    AlertConditions(alert_conditions::Snapshot),
    BoardStatus(BoardStatusMsg),
    BoardAbort(BoardAbortSnapshot),
    NetworkTopology(NetworkTopologyMsg),
    Notifications(Vec<PersistentNotification>),
    Notification(PersistentNotification),
    Messages(Vec<PersistentNotification>),
    ActionPolicy(ActionPolicyMsg),
    FillTargets(FillTargetsConfig),
    RecordingStatus(RecordingStatusMsg),
    NetworkTime(NetworkTimeMsg),
    StationModeChanged(StationModeChangedMsg),
}

/// The backend switched operating mode inside its running process. A fresh
/// `ActionPolicy` frame follows; the layout and mode status are re-read.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub(super) struct StationModeChangedMsg {
    #[serde(default)]
    pub(super) mode: Option<String>,
    #[serde(default)]
    pub(super) label: Option<String>,
    #[serde(default)]
    pub(super) policy_epoch: Option<String>,
    #[serde(default)]
    pub(super) layout_revision: Option<u64>,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "ty", content = "data")]
pub(super) enum WsTelemetryIngressMsg {
    Telemetry(TelemetryRow),
    TelemetryBatch(Vec<TelemetryRow>),
}

#[derive(Deserialize, Debug, Clone)]
pub(super) struct FlightStateMsg {
    pub(super) state: FlightState,
    /// Fill sub-phase and FC phase beside the network state.
    #[serde(default, flatten)]
    pub(super) detail: mission_phase::StateDetail,
}

#[derive(Deserialize, Debug, Clone)]
pub struct AlertMsg {
    pub timestamp_ms: i64,
    pub message: String,
    #[serde(default, flatten)]
    pub condition: Option<alert_conditions::ConditionLink>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct AlertAckStateMsg {
    pub warning_ack_timestamp_ms: i64,
    pub error_ack_timestamp_ms: i64,
    /// Station-wide history clear: events at or before this time are gone.
    #[serde(default)]
    pub history_cleared_through_ms: i64,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlinkMode {
    None,
    Slow,
    Fast,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EpochFence {
    #[default]
    Ordinary,
    EmergencyStop,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ActionControl {
    #[serde(default)]
    pub epoch_fence: EpochFence,
    /// Opaque backend producer identity; echo original bytes, never reconstruct.
    #[serde(default)]
    pub control_origin: Option<String>,
    #[serde(default)]
    pub disabled_reason: Option<String>,
    /// The station's short line for an attempt on a control that only a
    /// show-on-attempt reason disables (the proximity lock):
    /// "Refused: proximity lock (…)". Shown at the control when it is tried,
    /// never beforehand; `disabled_reason` is the detail.
    #[serde(default)]
    pub attempt_message: Option<String>,
    pub cmd: String,
    pub enabled: bool,
    pub blink: BlinkMode,
    pub actuated: Option<bool>,
    /// Requested setting, separate from the confirmed state.
    #[serde(default)]
    pub requested: Option<bool>,
    /// Network-variable outputs (underglow, buzzer): "Waiting for network
    /// confirmation" while the GS has seen no network value at all.
    #[serde(default)]
    pub network_note: Option<String>,
    /// A timed physical operation behind this control (the QD retraction).
    #[serde(default)]
    pub progress: Option<ControlProgress>,
    /// This press needs the operator's confirmation now (GroundStation
    /// `sequences::CommandConfirm`): the app shows this dialog and sends the
    /// command with `id`; the station refuses the plain press while it is set.
    /// A malformed one reads as absent: the policy itself must still parse.
    #[serde(default, deserialize_with = "lenient_confirm")]
    pub confirm: Option<CommandConfirm>,
}

/// The station's confirmation dialog for one control press, sent back by `id`.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CommandConfirm {
    pub id: String,
    pub title: String,
    pub message: String,
    pub button: String,
}

fn lenient_confirm<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<CommandConfirm>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value
        .and_then(|value| serde_json::from_value::<CommandConfirm>(value).ok())
        .filter(|confirm| !confirm.id.is_empty()))
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ControlProgressState {
    Starting,
    Running,
    Completed,
    Failed,
    Unconfirmed,
    /// A state this UI does not know yet.
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ControlProgress {
    pub state: ControlProgressState,
    /// The owning board reported this state; false for the station's estimate.
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub remaining_ms: Option<u32>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ActionPolicyMsg {
    pub key_enabled: bool,
    #[serde(default = "default_software_buttons_enabled")]
    pub software_buttons_enabled: bool,
    #[serde(default = "default_interlock_satisfied")]
    pub hitl_button_interlock_satisfied: bool,
    #[serde(default = "default_interlock_satisfied")]
    pub hitl_launch_interlock_satisfied: bool,
    #[serde(default)]
    pub local_phase_controls: bool,
    /// A Launch press held behind the opt-in loadcell zero.
    #[serde(default)]
    pub launch_zero: Option<LaunchZeroStatus>,
    /// Recover station, present only while the station's own Abort latch is
    /// set (GroundStation `StationRecoveryView`).
    #[serde(default)]
    pub station_recovery: Option<station_recover::StationRecoveryPolicy>,
    /// HITL: a Launch was sent and Reset all boards has not completed since
    /// (GroundStation `hitl_launch_watch::Warning`). A warning only.
    #[serde(default)]
    pub hitl_launch_reset: Option<HitlLaunchResetWarning>,
    pub controls: Vec<ActionControl>,
    /// The station's per-command flags (`crate::control_flags`); absent from
    /// a station that does not declare them, and a malformed declaration
    /// reads as absent rather than rejecting the policy.
    #[serde(default, deserialize_with = "crate::control_flags::lenient")]
    pub command_flags: Option<crate::control_flags::CommandFlags>,
}

/// The station's HITL valve-press warning (to-do 413).
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct HitlLaunchResetWarning {
    pub message: String,
    #[serde(default)]
    pub launch_seen_utc_ms: i64,
    /// Commands whose press shows the warning (the manual valves).
    #[serde(default)]
    pub commands: Vec<String>,
}

/// Progress of the opt-in "Zero loadcell before Launch" capture.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct LaunchZeroStatus {
    pub remaining_s: u64,
    #[serde(default)]
    pub samples: u32,
    /// The zero is finished and Launch is being sent; Cancel no longer applies.
    #[serde(default)]
    pub sending: bool,
}

impl ActionPolicyMsg {
    /// Returns the startup action policy before the backend publishes a real one.
    pub(super) fn default_locked() -> Self {
        Self {
            key_enabled: false,
            software_buttons_enabled: true,
            hitl_button_interlock_satisfied: true,
            hitl_launch_interlock_satisfied: true,
            local_phase_controls: false,
            launch_zero: None,
            station_recovery: None,
            hitl_launch_reset: None,
            controls: Vec::new(),
            command_flags: None,
        }
    }
    /// The emergency stop's control (ABORT) is always enabled, whatever the
    /// station's `enabled` says: it is never greyed out. A station's
    /// `disabled_reason` for it stays as information only.
    pub(crate) fn keep_emergency_enabled(&mut self) {
        let declared = self.command_flags.clone();
        for control in &mut self.controls {
            if crate::control_flags::resolve_in(declared.as_ref(), &control.cmd).emergency {
                control.enabled = true;
            }
        }
    }
    /// `cmd`'s flags under this policy's declaration.
    pub(crate) fn command_flags(&self, cmd: &str) -> crate::control_flags::ControlFlags {
        crate::control_flags::resolve_in(self.command_flags.as_ref(), cmd)
    }
}

/// Provides the serde default for software action buttons.
pub(super) fn default_software_buttons_enabled() -> bool {
    true
}

pub(super) fn default_interlock_satisfied() -> bool {
    true
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PersistentNotification {
    pub id: u64,
    pub timestamp_ms: i64,
    pub message: String,
    #[serde(default = "default_notification_persistent")]
    pub persistent: bool,
    #[serde(default)]
    pub action_label: Option<String>,
    #[serde(default)]
    pub action_cmd: Option<String>,
}

/// Provides the serde default for notification persistence.
pub(super) fn default_notification_persistent() -> bool {
    true
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct DismissedNotification {
    pub(super) id: u64,
    pub(super) timestamp_ms: i64,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct NetworkTimeMsg {
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct FluidFillTarget {
    pub target_mass_kg: f32,
    pub target_pressure_psi: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct FillTargetsConfig {
    #[serde(default = "default_fill_source")]
    pub fill_source: String,
    pub version: u32,
    pub nitrogen: FluidFillTarget,
    pub nitrous: FluidFillTarget,
}

impl FillTargetsConfig {
    /// The targets of fluid `id` (a layout `fill_target_fluids` id).
    pub(crate) fn fluid(&self, id: &str) -> Option<&FluidFillTarget> {
        match id {
            "nitrogen" => Some(&self.nitrogen),
            "nitrous" => Some(&self.nitrous),
            _ => None,
        }
    }

    pub(crate) fn fluid_mut(&mut self, id: &str) -> Option<&mut FluidFillTarget> {
        match id {
            "nitrogen" => Some(&mut self.nitrogen),
            "nitrous" => Some(&mut self.nitrous),
            _ => None,
        }
    }
}

pub(super) fn default_fill_source() -> String {
    "kg50".into()
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum LaunchClockKind {
    Idle,
    TMinus,
    TPlus,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub(super) struct LaunchClockMsg {
    pub(super) kind: LaunchClockKind,
    pub(super) anchor_timestamp_ms: Option<i64>,
    pub(super) duration_ms: Option<i64>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordingStatusMsg {
    pub(super) mode: String,
    pub(super) db_path: Option<String>,
    /// The station records into its rolling ring at all times.
    #[serde(default)]
    pub(super) always_on: bool,
    /// Event captures in progress (launch, fill, abort, ...).
    #[serde(default)]
    pub(super) captures: Vec<CaptureBriefMsg>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub(crate) struct CaptureBriefMsg {
    pub(super) kind: String,
    pub(super) title: String,
    #[serde(default)]
    pub(super) label: String,
    pub(super) event_start_ms: i64,
    #[serde(default)]
    pub(super) event_end_ms: Option<i64>,
}

impl RecordingStatusMsg {
    pub(crate) fn idle() -> Self {
        Self {
            mode: "idle".into(),
            db_path: None,
            always_on: false,
            captures: Vec::new(),
        }
    }
}

#[derive(Deserialize, Debug, Clone, Default)]
pub(super) struct TranslationCatalogResponse {
    pub(super) lang: String,
    pub(super) translations: HashMap<String, String>,
}

#[derive(Serialize, Debug, Clone, Default)]
pub(super) struct TranslationRequest {
    pub(super) target_lang: String,
    pub(super) texts: Vec<String>,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub(super) struct TranslationResponse {
    pub(super) lang: String,
    pub(super) translations: HashMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct NetworkTimeSync {
    pub(super) network_ms: i64,
    pub(super) received_mono_ms: f64,
}

#[cfg(target_arch = "wasm32")]
/// Browser render and freshness deadlines must survive wall-clock corrections.
pub(super) fn monotonic_now_ms() -> f64 {
    use wasm_bindgen::JsCast;
    let performance = js_sys::Reflect::get(&js_sys::global(), &"performance".into())
        .expect("browser performance clock must be available");
    let now = js_sys::Reflect::get(&performance, &"now".into())
        .expect("browser performance.now must be available")
        .unchecked_into::<js_sys::Function>();
    now.call0(&performance)
        .expect("browser performance.now must succeed")
        .as_f64()
        .expect("browser performance.now must return milliseconds")
}

/// The time a render or effect judges freshness with: the monotonic clock,
/// read now. `tick` is the periodic signal value the caller read only to be
/// redrawn on schedule; it is never used as the time. A value stamped since
/// the last tick (a response, a pushed status, a board receipt) would look
/// received in the future against the tick's stored time and read as expired
/// until the next tick: the "Current" / "Last reported (unverified)" and live
/// / last-value flashes. Every freshness judgement made while drawing goes
/// through here.
pub(crate) fn judged_now_ms<T>(_tick: T) -> f64 {
    monotonic_now_ms()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// A test's simulated monotonic clock (this thread only); `None` reads the
    /// real one. Lets a test run minutes of observer timing in milliseconds.
    pub(super) static SIMULATED_MONOTONIC_MS: std::cell::Cell<Option<f64>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(not(target_arch = "wasm32"))]
/// Returns a monotonic timestamp source for rate calculations on native builds.
pub(super) fn monotonic_now_ms() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;

    #[cfg(test)]
    if let Some(simulated) = SIMULATED_MONOTONIC_MS.with(std::cell::Cell::get) {
        return simulated;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// The station's UTC clock as this client estimates it: this client's wall
/// clock less the offset measured from the station's `NetworkTime` frames
/// (this client's clock when none has arrived yet). Compare station-stamped
/// times with this, never with this client's own clock, which can be off the
/// station's by any amount.
pub(crate) fn station_now_estimate_ms() -> i64 {
    current_wallclock_ms()
        .saturating_sub(GRAPH_CLOCK_OFFSET_MS.load(std::sync::atomic::Ordering::Relaxed))
}

#[inline]
/// Projects the last synced network time forward using monotonic elapsed time.
pub(super) fn compensated_network_time_ms(sync: NetworkTimeSync) -> i64 {
    let elapsed_ms = (monotonic_now_ms() - sync.received_mono_ms)
        .max(0.0)
        .round() as i64;
    sync.network_ms.saturating_add(elapsed_ms)
}

/// A wall-clock time of day as every page shows it, to the second:
/// `15:09:49` (24-hour) or `03:09:49 PM` (12-hour).
pub(crate) fn format_clock_time(h24: u32, minute: u32, second: u32, clock_24h: bool) -> String {
    if clock_24h {
        return format!("{h24:02}:{minute:02}:{second:02}");
    }
    let (h, am_pm) = match h24 {
        0 => (12, "AM"),
        1..=11 => (h24, "AM"),
        12 => (12, "PM"),
        _ => (h24 - 12, "PM"),
    };
    format!("{h:02}:{minute:02}:{second:02} {am_pm}")
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn format_timestamp_ms_clock(ms_epoch: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms_epoch as f64));
    if d.get_time().is_nan() {
        return "--:--:--".to_string();
    }
    format_clock_time(
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds(),
        *PREFERRED_CLOCK_24H.read(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn format_timestamp_ms_clock(ms_epoch: i64) -> String {
    use chrono::{Local, TimeZone, Timelike};
    let Some(dt) = Local.timestamp_millis_opt(ms_epoch).single() else {
        return "--:--:--".to_string();
    };
    format_clock_time(
        dt.hour(),
        dt.minute(),
        dt.second(),
        *PREFERRED_CLOCK_24H.read(),
    )
}

/// Formats the network-synchronized wall clock for dashboard display, to the
/// second like every other time of day. Hundredths are reserved for the
/// launch clock.
pub(super) fn format_network_time(ms_epoch: i64) -> String {
    format_timestamp_ms_clock(ms_epoch)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn format_timestamp_ms_local_datetime(ms_epoch: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms_epoch as f64));
    let year = d.get_full_year();
    let month = d.get_month() + 1;
    let day = d.get_date();
    format!(
        "{year:04}-{month:02}-{day:02} {}",
        format_timestamp_ms_clock(ms_epoch)
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn format_timestamp_ms_local_datetime(ms_epoch: i64) -> String {
    use chrono::{Local, TimeZone};
    let Some(dt) = Local.timestamp_millis_opt(ms_epoch).single() else {
        return "--".to_string();
    };
    format!(
        "{} {}",
        dt.format("%Y-%m-%d"),
        format_timestamp_ms_clock(ms_epoch)
    )
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn device_timezone_label() -> String {
    js_eval(
        r#"
        (function() {
          try {
            const tz = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
            const mins = -new Date().getTimezoneOffset();
            const sign = mins >= 0 ? "+" : "-";
            const abs = Math.abs(mins);
            const hh = String(Math.floor(abs / 60)).padStart(2, "0");
            const mm = String(abs % 60).padStart(2, "0");
            window.__gs26_tmp_timezone = tz ? `${tz} (UTC${sign}${hh}:${mm})` : `UTC${sign}${hh}:${mm}`;
          } catch (_) {
            window.__gs26_tmp_timezone = "Local device time";
          }
        })();
        "#,
    );
    js_read_window_string("__gs26_tmp_timezone").unwrap_or_else(|| "Local device time".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn device_timezone_label() -> String {
    use chrono::Local;
    Local::now().format("%Z (UTC%:z)").to_string()
}

// --------------------------
// DB alert DTO (/api/alerts)
// --------------------------
#[derive(Deserialize, Debug, Clone)]
pub(super) struct AlertDto {
    pub timestamp_ms: i64,
    pub severity: String, // "warning" | "error"
    pub message: String,
    #[serde(default, flatten)]
    pub condition: Option<alert_conditions::ConditionLink>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MainTab {
    Checklists,
    State,
    ConnectionStatus,
    Detailed,
    NetworkTopology,
    Map,
    Actions,
    FirmwareUpdate,
    Calibration,
    Mission,
    VoiceChat,
    StreamManager,
    Media,
    Vehicle,
    Messages,
    Notifications,
    Warnings,
    Errors,
    Data,
    DataExport,
    SequenceHistory,
    LiveDiagrams,
    RawStreams,
    FlightReview,
    Simulator,
    FlightForge,
}

/// Active lifecycle errors are server-authoritative and separate from acknowledged history.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub(super) struct BoardAbortSnapshot {
    pub(super) version: u64,
    #[serde(default)]
    pub(super) active_errors: Vec<BoardAbortError>,
    #[serde(default)]
    pub(super) required_boards: Vec<String>,
    #[serde(default)]
    pub(super) missing_required_state: Option<Vec<String>>,
    #[serde(default)]
    pub(super) history_error: HistoryErrorReport,
    #[serde(default)]
    pub(super) history_unknown_boards: Vec<String>,
    #[serde(default)]
    pub(super) retraction: Option<RetractionInterlock>,
    /// Server verdict: HITL reports unreadable Abort history without blocking.
    #[serde(default = "server_launch_gate_default")]
    pub(super) history_blocks_launch: bool,
    /// The latest operator Abort's per-board progress while the station is
    /// Aborted (sent, acknowledged, confirmed); absent otherwise.
    #[serde(default)]
    pub(super) abort_progress: Option<AbortProgress>,
    #[serde(skip)]
    pub(super) source_epoch: Option<u64>,
    #[serde(skip)]
    pub(super) local_revision: u64,
}

/// Missing is not a report that a previously active persistence fault cleared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum HistoryErrorReport {
    #[default]
    Unreported,
    Reported(Option<String>),
}

impl<'de> serde::Deserialize<'de> for HistoryErrorReport {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<String>::deserialize(deserializer).map(Self::Reported)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(super) struct RetractionInterlock {
    pub(super) configured: bool,
    pub(super) enforced: bool,
    pub(super) allowed: bool,
    pub(super) phase: String,
    pub(super) remaining_ms: Option<u32>,
    pub(super) message: String,
}

/// The station's progress of the latest operator Abort (`abort_progress`).
/// Only the station's `confirmed` stage means the board itself reported this
/// Abort: the UI never derives a confirmation from anything else.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub(super) struct AbortProgress {
    #[serde(default)]
    pub(super) epoch: u64,
    #[serde(default)]
    pub(super) sent_ms: u64,
    #[serde(default)]
    pub(super) boards: Vec<BoardAbortProgress>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub(super) struct BoardAbortProgress {
    pub(super) board: String,
    #[serde(default)]
    pub(super) board_label: String,
    /// "not_sent", "sent", "acknowledged" or "confirmed"; anything else is unknown.
    #[serde(default)]
    pub(super) stage: String,
    #[serde(default)]
    pub(super) acknowledged_ms: Option<u64>,
    #[serde(default)]
    pub(super) confirmed_ms: Option<u64>,
    /// "board_report" or "readback".
    #[serde(default)]
    pub(super) confirmed_by: Option<String>,
}

impl BoardAbortProgress {
    /// The stage line: "Confirmed 1.2 s (board report)", "Acknowledged 0.4 s,
    /// not yet confirmed" or "Sent, not yet acknowledged". A confirmed stage
    /// without its time is shown as acknowledged at most.
    pub(super) fn stage_text(&self) -> String {
        let secs = |ms: u64| format!("{:.1} s", ms as f64 / 1000.0);
        match (self.stage.as_str(), self.confirmed_ms, self.acknowledged_ms) {
            ("confirmed", Some(at), _) => {
                let source = match self.confirmed_by.as_deref() {
                    Some("board_report") => " (board report)",
                    Some("readback") => " (readback)",
                    _ => "",
                };
                format!("Confirmed {}{source}", secs(at))
            }
            ("confirmed" | "acknowledged", _, Some(at)) => {
                format!("Acknowledged {}, not yet confirmed", secs(at))
            }
            ("not_sent", _, _) => "Not sent: no adapter on this link".to_string(),
            ("sent" | "acknowledged" | "confirmed", _, _) => {
                "Sent, not yet acknowledged".to_string()
            }
            _ => "Unknown state".to_string(),
        }
    }
    /// Whether the station says that it could not send the Abort to this board.
    pub(super) fn not_sent(&self) -> bool {
        self.stage == "not_sent"
    }
    /// A stage that this app does not know: it claims nothing about it.
    pub(super) fn unknown(&self) -> bool {
        !matches!(
            self.stage.as_str(),
            "not_sent" | "sent" | "acknowledged" | "confirmed"
        )
    }
    /// Whether the station reported this board's confirmation.
    pub(super) fn confirmed(&self) -> bool {
        self.stage == "confirmed" && self.confirmed_ms.is_some()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(super) struct BoardAbortError {
    pub(super) source: String,
    pub(super) board: String,
    pub(super) board_label: String,
    pub(super) timestamp_ms: u64,
    pub(super) message: String,
    /// Server verdict: false when the aborted board is no longer on the network.
    #[serde(default = "server_launch_gate_default")]
    pub(super) launch_blocking: bool,
    /// Server verdict: the operator may dismiss it from the list (HITL).
    #[serde(default)]
    pub(super) dismissible: bool,
}

pub(super) fn server_launch_gate_default() -> bool {
    true
}

impl BoardAbortError {
    pub(super) fn dismissal_key(&self) -> (String, u64) {
        (self.board.clone(), self.timestamp_ms)
    }
}

/// Dismissals survive a reload: one abort occurrence stays dismissed until the
/// board aborts again (a new abort time).
pub(super) const DISMISSED_BOARD_ABORTS_STORAGE_KEY: &str = "gs_dismissed_board_aborts";

pub(super) const DISMISSED_BOARD_ABORTS_KEPT: usize = 64;

pub(super) fn load_dismissed_board_aborts() -> std::collections::BTreeSet<(String, u64)> {
    persist::get_string(DISMISSED_BOARD_ABORTS_STORAGE_KEY)
        .and_then(|text| serde_json::from_str::<Vec<(String, u64)>>(&text).ok())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

pub(super) fn dismiss_board_abort(key: (String, u64)) {
    let mut dismissed = DISMISSED_BOARD_ABORTS.write();
    dismissed.insert(key);
    // Keep the newest abort times only.
    let mut entries: Vec<_> = dismissed.iter().cloned().collect();
    entries.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    entries.truncate(DISMISSED_BOARD_ABORTS_KEPT);
    *dismissed = entries.iter().cloned().collect();
    if let Ok(text) = serde_json::to_string(&entries) {
        persist::set_string(DISMISSED_BOARD_ABORTS_STORAGE_KEY, &text);
    }
}

impl BoardAbortSnapshot {
    /// The station's Abort push for this board is still active.
    pub(crate) fn board_aborted(&self, board: &str) -> bool {
        self.active_errors.iter().any(|error| error.board == board)
    }
    pub(super) fn launch_blocking_errors(&self) -> impl Iterator<Item = &BoardAbortError> {
        self.active_errors
            .iter()
            .filter(|error| error.launch_blocking)
    }
    pub(super) fn launch_blocking_history_error(&self) -> Option<&str> {
        self.history_error_message()
            .filter(|_| self.history_blocks_launch)
    }
    pub(super) fn reconciled(mut self, previous: &Self, source_epoch: u64) -> Self {
        if previous.source_epoch == Some(source_epoch) && self.version < previous.version {
            return previous.clone();
        }
        if matches!(self.history_error, HistoryErrorReport::Unreported) {
            self.history_error = previous.history_error.clone();
        }
        if self.missing_required_state.is_none() {
            self.missing_required_state = previous.missing_required_state.clone();
        }
        self.source_epoch = Some(source_epoch);
        self.local_revision = previous.local_revision.saturating_add(1);
        self
    }
    pub(super) fn history_error_message(&self) -> Option<&str> {
        match &self.history_error {
            HistoryErrorReport::Reported(Some(message)) => Some(if message.trim().is_empty() {
                "The station cannot verify saved Abort history."
            } else {
                message
            }),
            _ => None,
        }
    }
    #[cfg(test)]
    pub(super) fn active_error_count(&self) -> usize {
        self.active_error_count_visible(&Default::default())
    }
    /// Active errors still shown: dismissed AV-bay aborts are left out.
    pub(super) fn visible_active_errors(
        &self,
        dismissed: &std::collections::BTreeSet<(String, u64)>,
    ) -> Vec<BoardAbortError> {
        self.active_errors
            .iter()
            .filter(|error| !dismissed.contains(&error.dismissal_key()))
            .cloned()
            .collect()
    }
    pub(super) fn active_error_count_visible(
        &self,
        dismissed: &std::collections::BTreeSet<(String, u64)>,
    ) -> usize {
        self.visible_active_errors(dismissed).len()
            + usize::from(self.history_error_message().is_some())
    }
    pub(super) fn missing_required_state(&self) -> &[String] {
        self.missing_required_state.as_deref().unwrap_or_default()
    }
    pub(super) fn constrain_launch_policy(&self, policy: &mut ActionPolicyMsg) {
        policy.keep_emergency_enabled();
        if self.launch_blocking_errors().next().is_none()
            && self.launch_blocking_history_error().is_none()
            && self.missing_required_state().is_empty()
            && !self
                .retraction
                .as_ref()
                .is_some_and(|gate| gate.configured && !gate.allowed)
        {
            return;
        }
        let declared = policy.command_flags.clone();
        for control in &mut policy.controls {
            let flags = crate::control_flags::resolve_in(declared.as_ref(), &control.cmd);
            if policy.local_phase_controls && flags.phase_step {
                continue;
            }
            if flags.blocked_by_board_abort && !flags.emergency {
                control.enabled = false;
                control.blink = BlinkMode::None;
            }
        }
    }
    pub(super) fn launch_message(&self) -> Option<String> {
        if let Some(message) = self.launch_blocking_history_error() {
            return Some(format!(
                "Launch disabled: Abort history unavailable: {message}"
            ));
        }
        if self.launch_blocking_errors().next().is_some() {
            return Some(format!(
                "Launch disabled: {} report Abort.",
                self.launch_blocking_errors()
                    .map(|e| e.board_label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        (!self.missing_required_state().is_empty()).then(|| {
            format!(
                "Launch disabled: fresh required board state is missing for {}.",
                self.missing_required_state().join(", ")
            )
        })
    }
}

#[cfg(test)]
mod board_abort_message_tests;

#[cfg(test)]
mod clock_time_format_tests {
    use super::format_clock_time;

    #[test]
    fn times_of_day_read_hours_minutes_seconds_without_hundredths() {
        // The audit's malformed "03:37:42:20 AM" and "03:09:49:09 PM".
        assert_eq!(format_clock_time(3, 37, 42, false), "03:37:42 AM");
        assert_eq!(format_clock_time(15, 9, 49, false), "03:09:49 PM");
        assert_eq!(format_clock_time(15, 9, 49, true), "15:09:49");
        assert_eq!(format_clock_time(0, 0, 0, false), "12:00:00 AM");
        assert_eq!(format_clock_time(12, 0, 5, false), "12:00:05 PM");
        assert_eq!(format_clock_time(23, 59, 59, false), "11:59:59 PM");
        assert_eq!(format_clock_time(0, 0, 0, true), "00:00:00");
        for h in 0..24 {
            for clock_24h in [false, true] {
                let text = format_clock_time(h, 1, 2, clock_24h);
                assert_eq!(text.matches(':').count(), 2, "{text}: H:M:S only");
                assert_eq!(text.ends_with('M'), !clock_24h, "{text}");
            }
        }
    }
}

#[cfg(test)]
mod cosmetic_requested_decode_tests {
    #[test]
    fn requested_field_is_optional_and_does_not_become_actuation() {
        let legacy: super::ActionControl = serde_json::from_str(
            r#"{"cmd":"ToggleAvBayUnderglow","enabled":true,"blink":"none","actuated":true}"#,
        )
        .unwrap();
        assert_eq!(legacy.requested, None);
        let current: super::ActionControl = serde_json::from_str(
            r#"{"cmd":"ToggleAvBayUnderglow","enabled":true,"blink":"none","actuated":null,"requested":false}"#,
        ).unwrap();
        assert_eq!(current.requested, Some(false));
        assert_eq!(current.actuated, None);
    }
}

#[cfg(test)]
mod session_notice_tests {
    use super::WsInMsg;

    #[test]
    fn a_session_change_is_an_invalidation_without_account_data() {
        assert!(matches!(
            serde_json::from_str::<WsInMsg>(r#"{"ty":"SessionChanged"}"#),
            Ok(WsInMsg::SessionChanged)
        ));
        assert!(
            serde_json::from_str::<WsInMsg>(r#"{"ty":"SessionChanged","data":{"permissions":{}}}"#)
                .is_err()
        );
    }
}

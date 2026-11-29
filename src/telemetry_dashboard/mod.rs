#![allow(clippy::redundant_locals)]

// frontend/src/telemetry_dashboard/mod.rs

mod accel_display_filter;
mod action_sections;
mod actions_tab;
mod admin_console;
mod alert_condition_panel;
mod alert_conditions;
mod board_abort_readiness;
mod board_readback_display;
mod board_recovery_guard;
mod board_recovery_model;
mod board_recovery_panel;
mod calibration_tab;
mod checklists;
mod command_confirmation;
mod command_owner;
mod neutral_request_owner;
mod self_test_confirmation;
use command_owner::{CommandOwner, QueuedCommand};
use mission_phase::{FLIGHT_MAXIMA, FLIGHT_STATE_DETAIL, MISSION_PHASE};
mod about_safety;
mod apogee_planner;
mod auto_vent_notice;
#[cfg(test)]
mod backend_contract_tests;
#[cfg(test)]
mod board_abort_dismissal_tests;
mod board_config_sync;
mod bundle_media_options;
mod burn_report_view;
mod cold_flow;
mod connection_status_tab;
mod connectivity_health;
mod control_progress;
mod custom_dashboard;
mod dac_sim_patch;
mod daq_dac_model;
mod daq_dac_panel;
mod daq_dac_preview;
mod dashboard_history;
pub mod data_chart;
mod data_groups;
pub mod data_tab;
mod detailed_tab;
mod disabled_reason;
pub mod errors_tab;
mod fc_estimator_notice;
mod fire_archive_view;
mod firmware_recorded;
mod firmware_sim_panel;
mod firmware_update_tab;
mod flight_plans;
mod flight_plans_view;
mod flight_replay_panel;
mod flight_review_view;
mod gps;
pub(crate) mod gps_android;
#[cfg(target_os = "linux")]
mod gps_linux;
mod gps_webview;
#[cfg(target_os = "windows")]
mod gps_windows;
mod gse_panel;
mod host_power_admin;
mod igniter_sense_model;
mod igniter_sense_panel;
pub(crate) mod igt;
mod igt_view;
mod incoming_epoch;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod incoming_epoch_native_tests;
mod info_modal;
mod info_panels;
mod launch_site;
mod launch_zero_notice;
pub mod layout;
mod layout_editor;
mod layout_settings_tab;
mod layout_targets;
mod live_activity;
pub(crate) mod live_diagrams;
mod live_stream_tab;
pub(crate) mod local_station;
mod los_prediction;
#[cfg(test)]
mod media_pages_reachability_tests;
mod media_tool_tab;
mod messages_tab;
pub(crate) mod mission_phase;
mod mode_live_view;
mod navigation_rail;
mod network_health;
mod network_topology_tab;
mod notifications_tab;
pub(crate) mod offline_preview;
pub(crate) mod over_range;
mod paired_settings;
mod physical_panel_admin;
mod plumbing_drive;
pub(crate) mod prelude;
pub(crate) mod proximity_lock;
mod proximity_lock_view;
pub(crate) mod proximity_native;
mod radio_modem_health;
mod radio_reject_test;
mod raw_streams_tab;
mod recorded_media_view;
mod recorded_replay_controls;
mod recording_download;
mod recording_store_view;
mod recovery_marker;
pub(crate) mod recovery_search;
mod recovery_search_native;
mod recovery_search_view;
mod recovery_status;
mod report_studio;
mod reseed_buffer;
mod saved_replay;
mod sd_board_download;
mod sd_recording_import;
mod sequence_access_admin;
mod sequence_indicator;
mod sequence_progress_host;
mod sequence_progress_model;
mod sequence_progress_view;
mod settings_navigation;
pub(crate) mod station_link;
mod station_mode;
mod station_mode_contract;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod station_mode_layout_native_tests;
mod station_mode_observer;
mod station_mode_settings;
mod station_mode_transport;
mod station_pairing_admin;
mod station_policy_context;
mod station_policy_model;
mod station_positions_admin;
mod station_recover;
mod station_settings;
mod station_settings_request;
pub(crate) mod status_push;
mod stream_rundown;
mod stream_studio;
mod stream_switcher;
pub(crate) mod studio_model;
pub(crate) mod tclock;
mod telemetry_reseed_continuity;
pub mod types;
pub(crate) mod vehicle_bindings;
pub(crate) mod vehicle_geometry;
mod vehicle_replay;
mod vehicle_tab;
pub mod version_page;
mod workspace;

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod gps_apple;

mod antenna_aiming;
mod antenna_math;
mod map_3d;
mod map_overlays;
mod map_stations;
pub mod map_tab;
mod replay_terrain;
mod station_fix;
pub mod warnings_tab;
mod watch_companion;
pub(crate) use watch_companion::{
    PhonePhase as WatchPhonePhase, set_phone_phase as set_watch_phone_phase,
    use_status_publisher as use_watch_status_publisher,
};

use crate::app::Route;
use crate::auth;
use crate::debug_log;
use data_chart::charts_cache_request_refit;
use data_chart::{
    charts_cache_begin_reseed_build, charts_cache_cancel_reseed_build, charts_cache_clear_active,
    charts_cache_finish_reseed_build, charts_cache_ingest_row, configure_sender_split_data_types,
};

use crate::telemetry_dashboard::actions_tab::ActionsTab;
use calibration_tab::{CalibrationTab, CalibrationTabLayout};
use connection_status_tab::ConnectionStatusTab;
use data_tab::DataTab;
use detailed_tab::DetailedTab;
use dioxus::prelude::*;
use dioxus_signals::Signal;
use errors_tab::ErrorsTab;
use firmware_update_tab::FirmwareUpdateTab;
use layout::LayoutConfig;
use layout_settings_tab::{DataFilterSettingsRow, SettingsPage};
use live_stream_tab::LiveStreamTab;
use map_tab::MapTab;
use messages_tab::MessagesTab;
use network_topology_tab::NetworkTopologyTab;
use notifications_tab::NotificationsTab;
use serde::{Deserialize, Serialize};
use types::{
    BoardStatusEntry, BoardStatusMsg, FlightState, NetworkTopologyMsg, TelemetryRow,
    TelemetryTextId, intern_telemetry_text, resolve_telemetry_text,
};
use vehicle_tab::VehicleTab;
use version_page::VersionTab;
use warnings_tab::WarningsTab;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU64, Ordering},
};

use once_cell::sync::Lazy;

// ============================================================================
// Telemetry queue: decouple high-rate telemetry ingest from UI re-render cadence.
// - WS ingest becomes O(1) and never does large Vec rebuilds.
// - UI flush loop drains at ~120Hz (or as fast as runtime allows).
// ============================================================================
static TELEMETRY_QUEUE: Lazy<Mutex<incoming_epoch::TelemetryQueue>> =
    Lazy::new(|| Mutex::new(incoming_epoch::TelemetryQueue::default()));
static RESEED_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static RESEED_LIVE_BUFFER: Lazy<Mutex<reseed_buffer::ReseedBuffer>> =
    Lazy::new(|| Mutex::new(reseed_buffer::ReseedBuffer::default()));
static RESEED_HISTORY_BRIDGE: Lazy<Mutex<Vec<TelemetryRow>>> = Lazy::new(|| Mutex::new(Vec::new()));
static RESEED_STATUS: AtomicU8 = AtomicU8::new(0);
static RESEED_STATUS_TOKEN: AtomicU64 = AtomicU64::new(0);
static RESEED_STATUS_DETAIL: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));
static LAST_TELEMETRY_QUEUE_DRAIN_MS: AtomicI64 = AtomicI64::new(0);
static DASHBOARD_HAS_CONNECTED: AtomicBool = AtomicBool::new(false);
static LAST_WS_CONNECT_WARNING: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));
static FRONTEND_NETWORK_METRICS_STATE: Lazy<Mutex<FrontendNetworkMetrics>> =
    Lazy::new(|| Mutex::new(FrontendNetworkMetrics::default()));
static TRANSLATION_MISS_QUEUE: Lazy<Mutex<HashSet<String>>> =
    Lazy::new(|| Mutex::new(HashSet::new()));
static TRANSLATION_REQUEST_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_COMMAND_ACTIVATION: Lazy<Mutex<Option<(CommandOwner, f64)>>> =
    Lazy::new(|| Mutex::new(None));
static PENDING_COMMAND_PRESS: Lazy<Mutex<Option<command_owner::PendingCommandPress>>> =
    Lazy::new(|| Mutex::new(None));
static COMMAND_KEYBOARD_SOURCES: Lazy<Mutex<command_owner::KeyboardSources>> =
    Lazy::new(|| Mutex::new(command_owner::KeyboardSources::default()));
#[cfg(target_arch = "wasm32")]
static PAGE_VISIBILITY_BRIDGE_INSTALLED: AtomicBool = AtomicBool::new(false);
#[cfg(target_arch = "wasm32")]
static PAGE_VISIBILITY_LAST_POLL_MS: AtomicI64 = AtomicI64::new(0);
#[cfg(target_arch = "wasm32")]
static PAGE_VISIBILITY_CACHED: AtomicBool = AtomicBool::new(true);

/// Start over after the webview reloaded its document (see `webview_recovery`):
/// helpers installed into the old page are gone, and a latch whose task died
/// with the old virtual dom must not block the new one.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reset_document_scoped_state() {
    data_chart::reset_for_new_document();
    TRANSLATION_REQUEST_ACTIVE.store(false, Ordering::Release);
    DASHBOARD_RUNTIME_PUMP_SCHEDULED.store(false, Ordering::Release);
    DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED.store(false, Ordering::Release);
}

const COMMAND_ACTIVATION_DEDUP_MS: f64 = 450.0;
const COMMAND_MAX_PRESS_RELEASE_MS: f64 = 650.0;
const COMMAND_VISUAL_FEEDBACK_MS: f64 = 700.0;
#[cfg(target_arch = "wasm32")]
const PAGE_VISIBILITY_POLL_INTERVAL_MS: i64 = 750;

// ============================================================================
// Dashboard lifetime: STATIC + ALWAYS PRESENT (never Option)
// - Solves: Inner reads before Outer writes -> false Arc -> tasks early-exit
//
// CHANGE: we make "unmount" idempotent (swap) and we also let the CONNECT button
//         explicitly flip alive=false *before* bumping WS_EPOCH, so the WS
//         supervisor won't spawn a new epoch while we're leaving the dashboard.
// ============================================================================
#[derive(Clone)]
struct DashboardLife {
    alive: Arc<AtomicBool>,
    // bumps on every REAL mount of outer dashboard
    r#gen: u64,
}

impl DashboardLife {
    /// Creates a dashboard lifetime marker that is already considered torn down.
    fn _new_dead() -> Self {
        Self {
            alive: Arc::new(AtomicBool::new(false)),
            r#gen: 0,
        }
    }
    /// Creates a dashboard lifetime marker for a freshly mounted dashboard.
    fn new_alive() -> Self {
        Self {
            alive: Arc::new(AtomicBool::new(true)),
            r#gen: 0,
        }
    }
}

static DASHBOARD_LIFE: GlobalSignal<DashboardLife> = Signal::global(DashboardLife::new_alive);

#[inline]
/// Returns the current shared dashboard-alive flag.
fn dashboard_alive() -> Arc<AtomicBool> {
    DASHBOARD_LIFE.read().alive.clone()
}

#[inline]
/// Replaces the dashboard lifetime flag and bumps the mount generation.
fn _set_dashboard_alive(alive: bool) {
    let alive = Arc::new(AtomicBool::new(alive));
    *DASHBOARD_LIFE.write() = DashboardLife {
        alive,
        r#gen: dashboard_gen() + 1,
    };
}

#[inline]
/// Returns the current dashboard mount generation.
fn dashboard_gen() -> u64 {
    DASHBOARD_LIFE.read().r#gen
}

mod blink;
mod network_metrics;

// ----------------------------
// Cross-platform persistence
// ----------------------------
mod persist;

include!("dashboard_messages.rs");

const LAUNCH_TMINUS_ZERO_SNAP_MS: i64 = tclock::COUNTDOWN_ZERO_SNAP_MS;
const LAUNCH_TMINUS_RESET_ZERO_LATCH_MS: i64 = 250;
const NETWORK_TIME_BADGE_REFRESH_MS: u32 = 1_000;
const ACTIVE_LAUNCH_CLOCK_REFRESH_MS: u32 = 100;
const WALL_CLOCK_TICK_MS: u32 = 250;
// 20 Hz for numbers and 30 Hz for charts: smooth to read, and a fraction of
// the main-thread work of rendering every display frame on a Raspberry Pi.
const TELEMETRY_RENDER_MIN_INTERVAL_MS: i64 = 50;
const CHART_RENDER_MIN_INTERVAL_MS: i64 = 33;
const WS_STALE_RECONNECT_MS: i64 = 8_000;
/// Fill-side (valve/actuator/DAQ boards behind the gateway) data stays shown as
/// current for this long before the UI calls it stale or unconfirmed. The
/// gateway drops frames under load while board transmit rates stay unchanged,
/// so this matches the backend's 5 s valve-confirmation and board-offline window.
/// RF / AV-bay radio thresholds are separate and unchanged.
const FILL_DATA_STALE_MS: u64 = 5_000;
const LIVE_TELEMETRY_MAX_AGE_MS: i64 = 20 * 60 * 1000;
const LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS: i64 = 60_000;

pub(crate) use network_metrics::FrontendNetworkMetrics;
use network_metrics::{
    clear_ws_connection_notification, frontend_network_metrics_snapshot, note_http_rtt_ms,
    note_incoming_telemetry_rows, note_incoming_ws_message, note_ws_connection_notification,
    note_ws_connection_state, reset_frontend_network_metrics_state,
};

/// Returns the current wall-clock time in milliseconds since the Unix epoch.
pub(crate) fn current_wallclock_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

fn live_telemetry_row_is_fresh(row: &TelemetryRow, now_ms: i64) -> bool {
    let age_ms = now_ms.saturating_sub(row.timestamp_ms);
    (-LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS..=LIVE_TELEMETRY_MAX_AGE_MS).contains(&age_ms)
}

pub(crate) fn telemetry_row_received_ms(row: &TelemetryRow) -> i64 {
    if row.received_timestamp_ms > 0 {
        row.received_timestamp_ms
    } else {
        row.timestamp_ms
    }
}

fn normalize_live_telemetry_row_for_client_clock(
    mut row: TelemetryRow,
    now_ms: i64,
) -> Option<TelemetryRow> {
    observe_display_wall_clock(now_ms);
    if !graph_row_allowed(row.timestamp_ms) {
        return None;
    }
    row.received_timestamp_ms = now_ms;
    row.refresh_interned_ids();
    if live_telemetry_row_is_fresh(&row, now_ms) {
        return Some(row);
    }

    // Remote backends can have wall-clock skew relative to the client.
    // Preserve live telemetry instead of dropping it entirely when the row
    // is otherwise current but timestamped against a skewed host clock.
    row.timestamp_ms = now_ms;
    row.refresh_interned_ids();
    Some(row)
}

/// Parses a layout saved on this client (the offline layout cache), renaming
/// legacy telemetry type names first.
fn layout_from_saved_json(raw: &str) -> Result<LayoutConfig, serde_json::Error> {
    let mut value: serde_json::Value = serde_json::from_str(raw)?;
    types::canonicalize_legacy_type_names(&mut value);
    serde_json::from_value(value)
}

fn normalize_telemetry_rows_for_runtime(rows: &mut [TelemetryRow]) {
    for row in rows {
        if row.received_timestamp_ms == 0 {
            row.received_timestamp_ms = row.timestamp_ms;
        }
        row.refresh_interned_ids();
    }
}

fn action_control<'a>(policy: &'a ActionPolicyMsg, cmd: &str) -> Option<&'a ActionControl> {
    policy.controls.iter().find(|control| control.cmd == cmd)
}

pub(crate) fn action_policy_control_enabled(policy: &ActionPolicyMsg, cmd: &str) -> bool {
    let local_rrls = auth::current_status().station_role.as_deref() == Some("rrls")
        && auth::is_local_station_command(cmd);
    // A supported, explicit server Stop classification bypasses only ordinary
    // software closure. The gesture still needs its original applied seal.
    let explicit_emergency = station_policy_context::epoch_fencing_required()
        && action_control(policy, cmd).is_some_and(|control| {
            control.epoch_fence == EpochFence::EmergencyStop && control.enabled
        });
    if !policy.software_buttons_enabled && !local_rrls && !explicit_emergency {
        return false;
    }

    let Some(control) = action_control(policy, cmd) else {
        return cmd == "Abort";
    };
    control.enabled
}

pub(crate) fn action_buttons_disabled_message(policy: &ActionPolicyMsg) -> &'static str {
    if !policy.hitl_button_interlock_satisfied || !policy.hitl_launch_interlock_satisfied {
        "Actions disabled until the hardware interlock is pressed."
    } else {
        "Actions are currently disabled by the ground station."
    }
}

/// Whether the page is on screen. Rendering and UI loops slow down or skip
/// while it is not; data keeps flowing (see `page_visibility_changed`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn dashboard_page_visible() -> bool {
    let now_ms = current_wallclock_ms();
    let last_poll_ms = PAGE_VISIBILITY_LAST_POLL_MS.load(Ordering::Relaxed);
    if last_poll_ms > 0 && now_ms.saturating_sub(last_poll_ms) < PAGE_VISIBILITY_POLL_INTERVAL_MS {
        return PAGE_VISIBILITY_CACHED.load(Ordering::Relaxed);
    }

    if PAGE_VISIBILITY_BRIDGE_INSTALLED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        js_eval(
            r#"
            (function() {
              try {
                if (window.__gs26_page_visibility_hook_installed) return;
                const update = () => {
                  try {
                    const visible = !(document && document.visibilityState === "hidden");
                    window.__gs26_page_visible_state = visible ? "true" : "false";
                  } catch (e) {
                    window.__gs26_page_visible_state = "true";
                  }
                };
                window.__gs26_page_visibility_hook_installed = true;
                window.__gs26_page_visible_state = "true";
                if (typeof document !== "undefined" && document && typeof document.addEventListener === "function") {
                  document.addEventListener("visibilitychange", update, { passive: true });
                }
                if (typeof window !== "undefined" && window && typeof window.addEventListener === "function") {
                  window.addEventListener("pageshow", update, { passive: true });
                  window.addEventListener("pagehide", update, { passive: true });
                  window.addEventListener("focus", update, { passive: true });
                  window.addEventListener("blur", update, { passive: true });
                }
                update();
              } catch (e) {
                window.__gs26_page_visible_state = "true";
              }
            })();
            "#,
        );
    }

    js_eval(
        r#"
        (function() {
          try {
            window.__gs26_tmp_page_visible = String(window.__gs26_page_visible_state || "true");
          } catch (e) {
            window.__gs26_tmp_page_visible = "true";
          }
        })();
        "#,
    );

    let visible = js_read_window_string("__gs26_tmp_page_visible")
        .unwrap_or_else(|| "true".to_string())
        .eq_ignore_ascii_case("true");
    PAGE_VISIBILITY_CACHED.store(visible, Ordering::Relaxed);
    PAGE_VISIBILITY_LAST_POLL_MS.store(now_ms, Ordering::Relaxed);
    visible
}

/// Native apps: the app's lifecycle, the window and the webview together
/// (`app_visibility`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dashboard_page_visible() -> bool {
    crate::app_visibility::page_visible()
}

/// While the page is hidden, live telemetry is still ingested this often so
/// the data model (latest readings for the watch, Live Activity and
/// notifications) stays current; nothing is redrawn.
const HIDDEN_TELEMETRY_INGEST_INTERVAL_MS: u32 = 1_000;

static LAST_HIDDEN_TELEMETRY_INGEST_MS: AtomicI64 = AtomicI64::new(i64::MIN);

/// Telemetry arrived while the page is hidden: ingest it on the slow cadence.
/// Runs from the socket's message handler, outside the UI runtime, so it only
/// wakes the dashboard's pump (no task of its own); rows arriving between two
/// wake-ups are ingested on the next one, or when the page shows.
fn schedule_hidden_telemetry_ingest() {
    let now_ms = monotonic_now_ms() as i64;
    if hidden_telemetry_ingest_due(&LAST_HIDDEN_TELEMETRY_INGEST_MS, now_ms) {
        schedule_dashboard_runtime_pump();
    }
}

/// Whether a hidden-page ingest is due at `now_ms`; records it when it is.
fn hidden_telemetry_ingest_due(last_ms: &AtomicI64, now_ms: i64) -> bool {
    let last = last_ms.load(Ordering::Relaxed);
    if last != i64::MIN
        && now_ms.saturating_sub(last) < i64::from(HIDDEN_TELEMETRY_INGEST_INTERVAL_MS)
    {
        return false;
    }
    last_ms
        .compare_exchange(last, now_ms, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(test)]
mod hidden_telemetry_ingest_tests {
    use super::*;

    #[test]
    fn ingests_at_most_once_a_second_while_hidden() {
        let last = AtomicI64::new(i64::MIN);
        assert!(
            hidden_telemetry_ingest_due(&last, 10_000),
            "the first batch wakes the pump"
        );
        assert!(!hidden_telemetry_ingest_due(&last, 10_050));
        assert!(!hidden_telemetry_ingest_due(&last, 10_999));
        assert!(hidden_telemetry_ingest_due(&last, 11_000));
        assert!(!hidden_telemetry_ingest_due(&last, 11_400));
        assert!(
            hidden_telemetry_ingest_due(&last, 15_000),
            "after a quiet spell, at once"
        );
    }

    /// Only bulk telemetry takes the throttled hidden-page path. Flight state,
    /// aborts, alerts, notifications, the action policy and the T-clock never
    /// parse as telemetry ingress, so they reach `handle_ws_message` and are
    /// applied as they arrive, hidden or not.
    #[test]
    fn safety_frames_bypass_the_hidden_telemetry_throttle() {
        for ty in [
            "FlightState",
            "BoardAbort",
            "Warning",
            "Error",
            "AlertAckState",
            "AlertConditions",
            "Notification",
            "Notifications",
            "ActionPolicy",
            "LaunchClock",
            "StationModeChanged",
        ] {
            let frame = format!(r#"{{"ty":"{ty}","data":{{}}}}"#);
            assert!(
                serde_json::from_str::<WsTelemetryIngressMsg>(&frame).is_err(),
                "{ty} must not be routed through the throttled telemetry path"
            );
        }

        let examples: Vec<serde_json::Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/docs/api-examples/websocket-messages.json"
        )))
        .expect("websocket examples parse");
        let mut checked = 0;
        for example in examples {
            let ty = example["ty"].as_str().unwrap_or_default().to_string();
            let raw = example.to_string();
            let throttled = serde_json::from_str::<WsTelemetryIngressMsg>(&raw).is_ok();
            assert_eq!(
                throttled,
                matches!(ty.as_str(), "Telemetry" | "TelemetryBatch"),
                "{ty}: only telemetry is throttled while hidden"
            );
            if matches!(
                ty.as_str(),
                "FlightState" | "Warning" | "Error" | "Notifications" | "ActionPolicy"
            ) {
                assert!(
                    serde_json::from_str::<WsInMsg>(&raw).is_ok(),
                    "{ty} is handled by handle_ws_message"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 5, "the examples cover the safety frames");
    }
}

/// The native page was shown or hidden (`app_visibility`). Showing it redraws
/// at once with what arrived meanwhile instead of on the next slow tick.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn page_visibility_changed(visible: bool) {
    if visible {
        mark_live_dashboard_data_dirty();
    }
}

macro_rules! log {
    ($($t:tt)*) => {{
        let s = format!($($t)*);
        crate::telemetry_dashboard::log(&s);
    }}
}

// Live telemetry stores, queue budgeting, cache persistence, and tests.
include!("telemetry_runtime.rs");

// Persisted dashboard settings, cache maintenance, and local clear/reseed actions.
include!("dashboard_storage.rs");

static WS_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);
pub(crate) static WS_CONNECTED_SIGNAL: GlobalSignal<bool> = Signal::global(|| false);
static SOFTWARE_BUTTONS_ENABLED_SIGNAL: GlobalSignal<bool> = Signal::global(|| false);
static ACTION_POLICY_SIGNAL: GlobalSignal<ActionPolicyMsg> =
    Signal::global(ActionPolicyMsg::default_locked);
static ALERT_CONDITION_VIEW: GlobalSignal<alert_conditions::View> =
    Signal::global(alert_conditions::View::default);

static BOARD_ABORT_SIGNAL: GlobalSignal<BoardAbortSnapshot> =
    Signal::global(BoardAbortSnapshot::default);
/// Abort errors the operator dismissed (HITL), by board and abort time.
/// Display only: Launch still follows the server. A later Abort shows again.
static DISMISSED_BOARD_ABORTS: GlobalSignal<std::collections::BTreeSet<(String, u64)>> =
    Signal::global(load_dismissed_board_aborts);
static ACTION_POLICY_RESYNC_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);
static TELEMETRY_RENDER_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);
pub(crate) static CHART_RENDER_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);
static HEADER_CLOCK_TICK: GlobalSignal<u64> = Signal::global(|| 0);
static TELEMETRY_RENDER_DIRTY: AtomicBool = AtomicBool::new(false);
static CHART_RENDER_DIRTY: AtomicBool = AtomicBool::new(false);
static DASHBOARD_RUNTIME_PUMP_SCHEDULED: AtomicBool = AtomicBool::new(false);
static DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED: AtomicBool = AtomicBool::new(false);
#[derive(Clone)]
struct DashboardRuntimePump {
    generation: u64,
    sender: futures_channel::mpsc::UnboundedSender<DashboardRuntimeEvent>,
}
static NEXT_DASHBOARD_RUNTIME_GENERATION: AtomicU64 = AtomicU64::new(0);
static DASHBOARD_RUNTIME_TX: Lazy<Mutex<Option<DashboardRuntimePump>>> =
    Lazy::new(|| Mutex::new(None));

fn retire_dashboard_runtime_pump(slot: &mut Option<DashboardRuntimePump>, generation: u64) -> bool {
    if slot
        .as_ref()
        .is_some_and(|pump| pump.generation == generation)
    {
        slot.take();
        true
    } else {
        false
    }
}

#[test]
fn old_connection_cleanup_cannot_remove_restarted_dashboard_pump() {
    let (old_tx, mut old_rx) = futures_channel::mpsc::unbounded();
    let (new_tx, mut new_rx) = futures_channel::mpsc::unbounded();
    let mut slot = Some(DashboardRuntimePump {
        generation: 1,
        sender: old_tx,
    });
    // Installing the replacement drops the old sender and wakes the retiring
    // receiver. Its cleanup runs after the new channel has been installed.
    slot.replace(DashboardRuntimePump {
        generation: 2,
        sender: new_tx,
    });
    assert!(matches!(
        old_rx.try_recv(),
        Err(futures_channel::mpsc::TryRecvError::Closed)
    ));
    assert!(!retire_dashboard_runtime_pump(&mut slot, 1));
    slot.as_ref()
        .unwrap()
        .sender
        .unbounded_send(DashboardRuntimeEvent::Pump)
        .unwrap();
    assert!(matches!(new_rx.try_recv(), Ok(DashboardRuntimeEvent::Pump)));
    assert!(retire_dashboard_runtime_pump(&mut slot, 2));
    assert!(slot.is_none());
}
static PENDING_WS_OPEN_EVENTS: Lazy<Mutex<VecDeque<(u64, String)>>> =
    Lazy::new(|| Mutex::new(VecDeque::new()));
type PendingWsMessage = (u64, u64, String, incoming_epoch::PacketPermit);
static PENDING_WS_MESSAGE_EVENTS: Lazy<Mutex<VecDeque<PendingWsMessage>>> =
    Lazy::new(|| Mutex::new(VecDeque::new()));
static SEED_WATCHER_TX: Lazy<Mutex<Option<futures_channel::mpsc::UnboundedSender<()>>>> =
    Lazy::new(|| Mutex::new(None));
static SEED_WATCHER_PENDING: AtomicBool = AtomicBool::new(false);
static PREFERRED_LANGUAGE: GlobalSignal<String> = Signal::global(|| "en".to_string());
static PREFERRED_CLOCK_24H: GlobalSignal<bool> = Signal::global(|| false);
static TRANSLATION_CATALOG: GlobalSignal<HashMap<String, String>> = Signal::global(HashMap::new);
pub(crate) static APP_THEME_CONFIG: GlobalSignal<layout::ThemeConfig> = Signal::global(|| {
    let stored = persist::get_or(THEME_PRESET_STORAGE_KEY, "default");
    let preset = if stored == "layout" {
        "backend"
    } else {
        &stored
    };
    localized_theme(&layout::ThemeConfig::default(), preset)
});
static BUILTIN_THEME_CATALOG: Lazy<layout::ThemePresetCatalog> = Lazy::new(|| {
    serde_json::from_str(include_str!(concat!(
        env!("OUT_DIR"),
        "/theme_presets.json"
    )))
    .expect("compiled theme preset catalog must be valid JSON")
});

#[cfg(target_arch = "wasm32")]
static WS_RAW: GlobalSignal<Option<web_sys::WebSocket>> = Signal::global(|| None);
// Force re-seed of graphs/history from backend.
static SEED_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);
static LAST_DISPLAY_WALL_MS: AtomicI64 = AtomicI64::new(0);
static DISPLAY_CLOCK_RESET_PENDING: AtomicBool = AtomicBool::new(false);
static GRAPH_HISTORY_GENERATION: AtomicU64 = AtomicU64::new(0);
static GRAPH_SERVER_FLOOR_MS: AtomicI64 = AtomicI64::new(0);
static GRAPH_CLIENT_FLOOR_MS: AtomicI64 = AtomicI64::new(0);
static GRAPH_CLOCK_OFFSET_MS: AtomicI64 = AtomicI64::new(0);
static FRONTEND_DATA_CLEAR_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);
static LAUNCH_TMINUS_DISPLAY_MIN_MS: AtomicI64 = AtomicI64::new(i64::MAX);
static LAUNCH_TMINUS_ZERO_LATCHED: AtomicBool = AtomicBool::new(false);
static LAST_TELEMETRY_RENDER_FLUSH_MS: AtomicI64 = AtomicI64::new(0);
static LAST_CHART_RENDER_FLUSH_MS: AtomicI64 = AtomicI64::new(0);
static HIDDEN_PENDING_WS_STATE: Lazy<Mutex<HiddenPendingWsState>> =
    Lazy::new(|| Mutex::new(HiddenPendingWsState::default()));

#[derive(Default, Clone)]
struct HiddenPendingWsState {
    flight_state: Option<FlightState>,
    launch_clock: Option<LaunchClockMsg>,
    board_status: Option<Vec<BoardStatusEntry>>,
    network_topology: Option<NetworkTopologyMsg>,
    notifications: Option<Vec<PersistentNotification>>,
    messages: Option<Vec<PersistentNotification>>,
    action_policy: Option<ActionPolicyMsg>,
    fill_targets: Option<FillTargetsConfig>,
    recording_status: Option<RecordingStatusMsg>,
    network_time: Option<NetworkTimeMsg>,
}

#[derive(Clone, Copy)]
enum DashboardRuntimeEvent {
    Pump,
}

fn bump_telemetry_render_epoch() {
    let mut render_epoch = TELEMETRY_RENDER_EPOCH.write();
    *render_epoch = render_epoch.wrapping_add(1);
}

fn bump_frontend_data_clear_epoch() {
    let mut epoch = FRONTEND_DATA_CLEAR_EPOCH.write();
    *epoch = epoch.wrapping_add(1);
}

pub(crate) fn frontend_data_clear_epoch() -> u64 {
    *FRONTEND_DATA_CLEAR_EPOCH.read()
}

fn mark_live_dashboard_data_dirty() {
    TELEMETRY_RENDER_DIRTY.store(true, Ordering::Release);
    CHART_RENDER_DIRTY.store(true, Ordering::Release);
    schedule_dashboard_runtime_pump();
}

fn telemetry_queue_has_rows() -> bool {
    TELEMETRY_QUEUE
        .lock()
        .map(|q| !q.is_empty())
        .unwrap_or(false)
}

fn telemetry_queue_capacity_for_rows_per_sec(rows_per_sec: f64) -> usize {
    let rows_per_sec = rows_per_sec.max(1.0);
    ((rows_per_sec * MAX_TELEMETRY_QUEUE_LATENCY_MS / 1000.0).ceil() as usize)
        .clamp(MIN_TELEMETRY_QUEUE, MAX_TELEMETRY_QUEUE)
}

fn telemetry_queue_capacity() -> usize {
    let metrics = frontend_network_metrics_snapshot();
    telemetry_queue_capacity_for_rows_per_sec(metrics.rows_per_sec)
}

fn trim_telemetry_queue_to_live_window(q: &mut VecDeque<TelemetryRow>) {
    let overflow = q.len().saturating_sub(telemetry_queue_capacity());
    if overflow > 0 {
        q.drain(0..overflow);
    }
}

fn telemetry_rows_per_drain_budget_for(
    rows_per_sec: f64,
    queue_len: usize,
    elapsed_ms: i64,
) -> usize {
    if queue_len == 0 {
        return 0;
    }

    let rows_per_sec = rows_per_sec.max(1.0);
    let elapsed_ms = elapsed_ms.clamp(TELEMETRY_RENDER_MIN_INTERVAL_MS, 1_000) as f64;
    let baseline = (rows_per_sec * elapsed_ms / 1000.0).ceil() as usize;
    let target_backlog =
        (rows_per_sec * TELEMETRY_QUEUE_TARGET_LATENCY_MS / 1000.0).ceil() as usize;
    let catch_up = queue_len.saturating_sub(target_backlog).saturating_add(3) / 4;

    baseline
        .saturating_add(catch_up)
        .clamp(1, MAX_TELEMETRY_DRAIN_ROWS)
        .min(queue_len)
}

fn telemetry_rows_per_drain_budget(queue_len: usize, now_ms: i64) -> usize {
    let last = LAST_TELEMETRY_QUEUE_DRAIN_MS.swap(now_ms, Ordering::Relaxed);
    let elapsed_ms = if last > 0 {
        now_ms.saturating_sub(last)
    } else {
        TELEMETRY_RENDER_MIN_INTERVAL_MS
    };
    let metrics = frontend_network_metrics_snapshot();
    telemetry_rows_per_drain_budget_for(metrics.rows_per_sec, queue_len, elapsed_ms)
}

fn drain_telemetry_queue_for_frame() -> Vec<TelemetryRow> {
    if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
        if !q.current() {
            q.clear();
            return Vec::new();
        }
        if q.is_empty() {
            return Vec::new();
        }
        trim_telemetry_queue_to_live_window(&mut q);
        let take = telemetry_rows_per_drain_budget(q.len(), monotonic_now_ms() as i64);
        q.drain(0..take).collect()
    } else {
        Vec::new()
    }
}

fn hidden_pending_ws_state_exists() -> bool {
    HIDDEN_PENDING_WS_STATE
        .lock()
        .map(|pending| {
            pending.flight_state.is_some()
                || pending.launch_clock.is_some()
                || pending.board_status.is_some()
                || pending.network_topology.is_some()
                || pending.notifications.is_some()
                || pending.messages.is_some()
                || pending.action_policy.is_some()
                || pending.fill_targets.is_some()
                || pending.recording_status.is_some()
                || pending.network_time.is_some()
        })
        .unwrap_or(false)
}

fn telemetry_render_flush_due(now_ms: i64) -> bool {
    now_ms.saturating_sub(LAST_TELEMETRY_RENDER_FLUSH_MS.load(Ordering::Relaxed))
        >= TELEMETRY_RENDER_MIN_INTERVAL_MS
}

fn chart_render_flush_due(now_ms: i64) -> bool {
    now_ms.saturating_sub(LAST_CHART_RENDER_FLUSH_MS.load(Ordering::Relaxed))
        >= CHART_RENDER_MIN_INTERVAL_MS
}

#[allow(clippy::too_many_arguments)]
fn flush_hidden_pending_ws_state(
    flight_state: &mut Signal<FlightState>,
    launch_clock: &mut Signal<Option<LaunchClockMsg>>,
    board_status: &mut Signal<Vec<BoardStatusEntry>>,
    network_topology: &mut Signal<NetworkTopologyMsg>,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    message_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
    action_policy: &mut Signal<ActionPolicyMsg>,
    fill_targets: &mut Signal<Option<FillTargetsConfig>>,
    recording_status: &mut Signal<RecordingStatusMsg>,
    network_time: &mut Signal<Option<NetworkTimeSync>>,
) {
    let pending = if let Ok(mut slot) = HIDDEN_PENDING_WS_STATE.lock() {
        std::mem::take(&mut *slot)
    } else {
        HiddenPendingWsState::default()
    };

    if let Some(next) = pending.flight_state {
        set_signal_if_changed(flight_state, next);
    }
    if let Some(next) = pending.launch_clock {
        set_signal_if_changed(launch_clock, Some(next));
    }
    if let Some(next) = pending.board_status {
        set_signal_if_changed(board_status, next);
    }
    if let Some(next) = pending.network_topology {
        note_network_topology_received();
        set_signal_if_changed(network_topology, next);
    }
    if let Some(next) = pending.notifications {
        apply_notifications_snapshot(
            next,
            notifications,
            notification_history,
            dismissed_notifications,
            unread_notification_ids,
            false,
        );
    }
    if let Some(next) = pending.messages {
        apply_messages_snapshot(next, message_history);
    }
    if let Some(mut next) = pending.action_policy {
        clear_command_feedback_latches();
        BOARD_ABORT_SIGNAL.read().constrain_launch_policy(&mut next);
        set_signal_if_changed(action_policy, next);
    }
    if let Some(next) = pending.fill_targets {
        set_signal_if_changed(fill_targets, Some(next));
    }
    if let Some(next) = pending.recording_status {
        set_signal_if_changed(recording_status, next);
    }
    if let Some(next) = pending.network_time {
        let next_sync = NetworkTimeSync {
            network_ms: next.timestamp_ms,
            received_mono_ms: monotonic_now_ms(),
        };
        let changed = {
            let current = network_time.read();
            current
                .as_ref()
                .is_none_or(|value| value.network_ms != next_sync.network_ms)
        };
        if changed {
            network_time.set(Some(next_sync));
        }
    }
}

fn set_signal_if_changed<T>(signal: &mut Signal<T>, next: T)
where
    T: PartialEq + 'static,
{
    let changed = {
        let current = signal.read();
        *current != next
    };
    if changed {
        signal.set(next);
    }
}

fn bump_chart_render_epoch() {
    let mut render_epoch = CHART_RENDER_EPOCH.write();
    *render_epoch = render_epoch.wrapping_add(1);
}

fn bump_render_epoch() {
    bump_telemetry_render_epoch();
    bump_chart_render_epoch();
}

fn schedule_dashboard_runtime_pump() {
    if DASHBOARD_RUNTIME_PUMP_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let sent = DASHBOARD_RUNTIME_TX
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned())
        .is_some_and(|pump| {
            pump.sender
                .unbounded_send(DashboardRuntimeEvent::Pump)
                .is_ok()
        });

    if !sent {
        DASHBOARD_RUNTIME_PUMP_SCHEDULED.store(false, Ordering::Release);
    }
}

fn schedule_dashboard_runtime_pump_after(delay_ms: u32) {
    if delay_ms == 0 {
        schedule_dashboard_runtime_pump();
        return;
    }
    if DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    spawn(async move {
        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(delay_ms).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_millis(delay_ms as u64)).await;

        DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED.store(false, Ordering::Release);
        schedule_dashboard_runtime_pump();
    });
}

fn pending_ws_open_events_exist() -> bool {
    PENDING_WS_OPEN_EVENTS
        .lock()
        .map(|q| !q.is_empty())
        .unwrap_or(false)
}

fn pending_ws_message_events_exist() -> bool {
    PENDING_WS_MESSAGE_EVENTS
        .lock()
        .map(|q| !q.is_empty())
        .unwrap_or(false)
}

#[cfg(target_arch = "wasm32")]
fn queue_ws_open_event(epoch: u64, ws_url: String) {
    if let Ok(mut q) = PENDING_WS_OPEN_EVENTS.lock() {
        q.push_back((epoch, ws_url));
        while q.len() > 8 {
            q.pop_front();
        }
    }
    schedule_dashboard_runtime_pump();
}

#[cfg(target_arch = "wasm32")]
fn queue_ws_message_event(epoch: u64, condition_connection: u64, payload: String) {
    let Ok(permit) = incoming_epoch::PacketPermit::capture(&payload) else {
        return;
    };
    if let Ok(mut q) = PENDING_WS_MESSAGE_EVENTS.lock() {
        q.push_back((epoch, condition_connection, payload, permit));
        while q.len() > 512 {
            q.pop_front();
        }
    }
    schedule_dashboard_runtime_pump();
}

#[cfg(target_arch = "wasm32")]
fn queue_live_telemetry_from_ws_message(payload: &str) -> bool {
    let Ok(msg) = serde_json::from_str::<WsTelemetryIngressMsg>(payload) else {
        return false;
    };

    let Ok(permit) = incoming_epoch::PacketPermit::capture(payload) else {
        return true;
    };

    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_incoming_ws_message(payload.len());
    telemetry_reseed_continuity::synchronize();

    let page_visible = dashboard_page_visible();
    let now_ms = current_wallclock_ms();

    match msg {
        WsTelemetryIngressMsg::Telemetry(row) => {
            let Some(row) = normalize_live_telemetry_row_for_client_clock(row, now_ms) else {
                return true;
            };
            note_incoming_telemetry_rows(1, 0);
            if RESEED_IN_PROGRESS.load(Ordering::Relaxed)
                && let Ok(mut v) = RESEED_LIVE_BUFFER.lock()
            {
                v.push(row.clone());
            }
            if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
                if !q.bind(&permit) {
                    return true;
                }
                q.push_back(row);
                trim_telemetry_queue_to_live_window(&mut q);
            }
        }
        WsTelemetryIngressMsg::TelemetryBatch(batch) => {
            if batch.is_empty() {
                return true;
            }
            let batch: Vec<TelemetryRow> = batch
                .into_iter()
                .filter_map(|row| normalize_live_telemetry_row_for_client_clock(row, now_ms))
                .collect();
            if batch.is_empty() {
                return true;
            }
            note_incoming_telemetry_rows(batch.len(), 1);
            let reseed_active = RESEED_IN_PROGRESS.load(Ordering::Relaxed);
            let mut reseed_live = if reseed_active {
                RESEED_LIVE_BUFFER.lock().ok()
            } else {
                None
            };
            if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
                if !q.bind(&permit) {
                    return true;
                }
                if let Some(v) = reseed_live.as_mut() {
                    q.reserve(batch.len());
                    for row in batch {
                        v.push(row.clone());
                        q.push_back(row);
                    }
                } else {
                    q.extend(batch);
                }
                trim_telemetry_queue_to_live_window(&mut q);
            }
        }
    }

    if page_visible {
        mark_live_dashboard_data_dirty();
    } else {
        schedule_hidden_telemetry_ingest();
    }
    true
}

fn schedule_seed_watcher() {
    SEED_WATCHER_PENDING.store(true, Ordering::Release);
    let _ = SEED_WATCHER_TX
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned())
        .map(|sender| sender.unbounded_send(()));
}

fn set_reseed_status(status: u8, detail: Option<String>) {
    RESEED_STATUS_TOKEN.fetch_add(1, Ordering::Relaxed);
    RESEED_STATUS.store(status, Ordering::Relaxed);
    if let Ok(mut slot) = RESEED_STATUS_DETAIL.lock() {
        *slot = detail;
    }
    bump_render_epoch();
}

fn set_reseed_status_running() {
    set_reseed_status(
        1,
        Some("Getting past data from the Ground Station...".to_string()),
    );
}

fn set_reseed_status_ok(_rows: usize) {
    let dropped = RESEED_LIVE_BUFFER
        .lock()
        .map(|buffer| buffer.dropped())
        .unwrap_or(0);
    let detail = if dropped == 0 {
        "Past data loaded.".to_string()
    } else {
        format!(
            "Past data loaded; {dropped} live display rows omitted during slow reload. Recordings are unchanged."
        )
    };
    set_reseed_status(2, Some(detail));
    let token = RESEED_STATUS_TOKEN.load(Ordering::Relaxed);
    spawn(async move {
        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(5_000).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        if RESEED_STATUS.load(Ordering::Relaxed) == 2
            && RESEED_STATUS_TOKEN.load(Ordering::Relaxed) == token
        {
            set_reseed_status(0, None);
        }
    });
}

fn set_reseed_status_failed(message: impl Into<String>) {
    set_reseed_status(3, Some(message.into()));
}

fn user_friendly_http_error(err: &str) -> String {
    let lower = err.to_ascii_lowercase();
    if lower.contains("http 502") || lower.contains("502 bad gateway") {
        return "The Ground Station service is temporarily unavailable. Check that the Ground Station is running and try reconnecting.".to_string();
    }
    if lower.contains("http 503") || lower.contains("503 service unavailable") {
        return "The Ground Station service is starting up or overloaded. Wait a moment, then try again.".to_string();
    }
    if lower.contains("http 504") || lower.contains("504 gateway timeout") {
        return "The Ground Station did not respond in time. Check the connection and try again."
            .to_string();
    }
    if lower.contains("http 401") || lower.contains("unauthorized") {
        return "Your session expired. Sign in again to continue.".to_string();
    }
    if lower.contains("http 403") || lower.contains("forbidden") {
        return "You do not have permission to perform this action.".to_string();
    }
    if lower.contains("http 404") || lower.contains("not found") {
        return "The Ground Station is missing a required API endpoint. Check that the backend version matches the frontend.".to_string();
    }
    if lower.contains("http 500") || lower.contains("internal server error") {
        return "The Ground Station backend reported an internal problem. Check the backend logs."
            .to_string();
    }
    if lower.contains("request send failed")
        || lower.contains("failed to fetch")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("dns")
        || lower.contains("timed out")
        || lower.contains("timeout")
    {
        return "Could not reach the Ground Station backend. Check the network connection and backend address.".to_string();
    }
    if lower.contains("retired") || lower.contains("verified original applied station domain") {
        return "The connection changed while loading. It will load again once the connection settles.".to_string();
    }
    if lower.contains("error decoding response body")
        || lower.contains("unknown variant")
        || lower.contains("missing field")
    {
        return "The Ground Station sent data this frontend could not read. Check that the frontend and backend versions match.".to_string();
    }
    if lower.contains("invalid json") || lower.contains("expected value") {
        return "The Ground Station sent data this frontend could not read. Check that the frontend and backend versions match.".to_string();
    }
    "The Ground Station request failed. Check the connection and try again.".to_string()
}

fn layout_load_error_message(err: &str) -> String {
    format!(
        "Could not load the dashboard layout. {}",
        user_friendly_http_error(err)
    )
}

fn reseed_error_message(refresh: bool, err: &str) -> String {
    let detail = user_friendly_http_error(err);
    if refresh {
        format!("Could not refresh past telemetry. Keeping the data already shown. {detail}")
    } else {
        format!("Could not load past telemetry. {detail}")
    }
}

pub(crate) fn reseed_status_note() -> Option<(&'static str, String)> {
    let kind = match RESEED_STATUS.load(Ordering::Relaxed) {
        1 => "info",
        2 => "success",
        3 => "error",
        _ => return None,
    };
    let text = RESEED_STATUS_DETAIL
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(|| match kind {
            "info" => "Getting past data from the Ground Station...".to_string(),
            "success" => "Past data loaded.".to_string(),
            "error" => "Could not get past data from the Ground Station.".to_string(),
            _ => String::new(),
        });
    Some((kind, text))
}

pub(crate) fn reseed_note_banner(
    kind: &'static str,
    note: &str,
    theme: &layout::ThemeConfig,
    margin_bottom: bool,
) -> Element {
    let (background, border, text) = match kind {
        "error" => (
            &theme.error_background,
            &theme.error_border,
            &theme.error_text,
        ),
        "success" => (
            &theme.notification_background,
            &theme.notification_border,
            &theme.notification_text,
        ),
        _ => (&theme.info_background, &theme.info_accent, &theme.info_text),
    };
    let margin = if margin_bottom {
        "margin-bottom:8px;"
    } else {
        ""
    };
    rsx! {
        div { style: "{margin} padding:6px 8px; border-radius:8px; border:1px solid {border}; background:{background}; color:{text}; font-size:11px; line-height:1.35;",
            "{translate_text(note)}"
        }
    }
}

/// Normalizes a stored base URL down to `scheme://host[:port]`.
fn normalize_base_url(mut url: String) -> String {
    if let Some(idx) = url.find('#') {
        url.truncate(idx);
    }
    if let Some(scheme_end) = url.find("://") {
        let rest = &url[scheme_end + 3..];
        if let Some(slash) = rest.find('/') {
            url.truncate(scheme_end + 3 + slash);
        }
    }
    url.trim_end_matches('/').trim().to_ascii_lowercase()
}

fn layout_cache_key_for_base(base: &str) -> String {
    let normalized = normalize_base_url(base.to_string());
    if normalized.is_empty() {
        return format!("{LAYOUT_CACHE_KEY_PREFIX}default");
    }

    let mut key = String::with_capacity(LAYOUT_CACHE_KEY_PREFIX.len() + normalized.len());
    key.push_str(LAYOUT_CACHE_KEY_PREFIX);
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() {
            key.push(ch);
        } else {
            key.push('_');
        }
    }
    key
}

fn calibration_visibility_cache_key_for_base(base: &str) -> String {
    let normalized = normalize_base_url(base.to_string());
    if normalized.is_empty() {
        return format!("{CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX}default");
    }

    let mut key =
        String::with_capacity(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX.len() + normalized.len());
    key.push_str(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX);
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() {
            key.push(ch);
        } else {
            key.push('_');
        }
    }
    key
}

#[cfg(target_arch = "wasm32")]
/// Builds an absolute HTTP path for the web build using the active backend base URL.
pub fn abs_http(path: &str) -> String {
    let base = UrlConfig::base_http();
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };

    if base.is_empty() {
        path
    } else {
        format!("{base}{path}")
    }
}

/// Returns the tile URL template appropriate for the current platform.
pub fn map_tiles_url() -> String {
    #[cfg(target_os = "windows")]
    {
        // WebView2 cannot always resolve custom subresource schemes directly.
        // WRY maps the custom `gs26://` protocol to this host form on Windows.
        "http://gs26.localhost/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(target_os = "android")]
    {
        // Android WebView raster loads work more reliably through WRY's host-mapped
        // alias while still routing into the same native protocol handler.
        "https://gs26.local/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(target_os = "ios")]
    {
        // iOS uses the same JS-side MapLibre loader path as Android, so route tiles
        // straight through the custom protocol handler here as well.
        "gs26://local/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(all(
        not(target_arch = "wasm32"),
        not(target_os = "windows"),
        not(target_os = "android"),
        not(target_os = "ios")
    ))]
    {
        // Native WebViews can block plain-http tile fetches; always proxy through
        // our native protocol handler, which performs the upstream HTTP(S) request.
        "gs26://local/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(target_arch = "wasm32")]
    {
        abs_http("/tiles/{z}/{x}/{y}.jpg")
    }
}

/// Tests: open client Settings on a section (as if the viewer left it there).
#[cfg(test)]
pub(crate) fn test_open_settings_section(section: &str) {
    persist::set_string(layout_settings_tab::SETTINGS_SECTION_KEY, section);
}

#[cfg(not(target_arch = "wasm32"))]
/// Reads the persisted backend base URL for native blocking I/O paths.
pub(crate) fn persisted_base_http_for_native_io() -> String {
    persist::get_string(BASE_URL_STORAGE_KEY)
        .map(normalize_base_url)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://localhost:3000".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
/// Reads the persisted TLS-skip flag for the supplied native base URL.
pub(crate) fn persisted_skip_tls_for_base_for_native_io(base: &str) -> bool {
    persist::get_string(&_tls_skip_key(base))
        .map(|v| v == "true")
        .unwrap_or(false)
}

/// Forces all WebSocket-backed tasks to tear down and reconnect on the next render tick.
fn bump_ws_epoch() {
    *WS_SENDER.write() = None;
    reset_tminus_display_latch();
    if let Ok(mut activity) = TELEMETRY_ACTIVITY_BY_SENDER.lock() {
        activity.clear();
    }

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(ws) = WS_RAW.write().take() {
            let _ = ws.close();
        }
    }

    *WS_EPOCH.write() += 1;
    status_push::note_epoch(*WS_EPOCH.peek());
}

/// Requests a fresh telemetry reseed from the backend.
fn bump_seed_epoch() {
    let mut epoch = SEED_EPOCH.write();
    *epoch += 1;
    log!("[seed] bump_seed_epoch -> {}", *epoch);
    schedule_seed_watcher();
}

fn note_ws_connected_and_restore_data_flow(
    ws_url: String,
    epoch: u64,
    notifications: &mut Signal<Vec<PersistentNotification>>,
    notification_history: &mut Signal<Vec<PersistentNotification>>,
    unread_notification_ids: &mut Signal<Vec<u64>>,
) {
    load_graph_history_floor();
    let was_connected = frontend_network_metrics_snapshot().ws_connected;
    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_ws_connection_state(true, ws_url, None, epoch);
    clear_ws_connection_notification(notifications, notification_history, unread_notification_ids);
    bump_render_epoch();
    set_reseed_status_running();
    bump_seed_epoch();
    if !was_connected {
        charts_cache_request_refit();
    }
}

fn refresh_flight_state_after_ws_reconnect(mut flight_state: Signal<FlightState>, epoch: u64) {
    spawn(async move {
        match http_get_json::<mission_phase::FlightStateReply>("/flightstate").await {
            Ok(reply) => {
                if *WS_EPOCH.read() == epoch {
                    let (state, detail) = reply.into_parts();
                    mission_phase::apply_state_detail(detail);
                    set_signal_if_changed(&mut flight_state, state);
                }
            }
            Err(err) => {
                log!("[flightstate] reconnect refresh failed: {err}");
            }
        }
    });
}

fn note_ws_connected_from_live_message(
    epoch: u64,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
) {
    if frontend_network_metrics_snapshot().ws_connected {
        return;
    }
    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_ws_connection_state(true, auth_ws_url(&UrlConfig::base_ws()), None, epoch);
    let mut notifications = notifications;
    let mut notification_history = notification_history;
    let mut unread_notification_ids = unread_notification_ids;
    clear_ws_connection_notification(
        &mut notifications,
        &mut notification_history,
        &mut unread_notification_ids,
    );
    bump_render_epoch();
}

fn note_local_ws_disconnect(reason: impl Into<String>) {
    if !frontend_network_metrics_snapshot().ws_connected {
        return;
    }
    let reason = reason.into();
    LAST_WS_ACTIVITY_MONO_MS.store(0, Ordering::Relaxed);
    LAST_TOPOLOGY_ACTIVITY_MONO_MS.store(0, Ordering::Relaxed);
    note_ws_connection_state(
        false,
        auth_ws_url(&UrlConfig::base_ws()),
        Some(reason),
        *WS_EPOCH.read(),
    );
}

#[cfg(target_arch = "wasm32")]
fn platform_network_available() -> bool {
    web_sys::window()
        .map(|window| window.navigator().on_line())
        .unwrap_or(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn platform_network_available() -> bool {
    true
}

pub(crate) fn note_network_topology_received() {
    LAST_TOPOLOGY_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
}

pub(crate) fn frontend_topology_message_age_ms() -> Option<i64> {
    let last_mono_ms = LAST_TOPOLOGY_ACTIVITY_MONO_MS.load(Ordering::Relaxed);
    if last_mono_ms <= 0 {
        return None;
    }
    Some((monotonic_now_ms() as i64).saturating_sub(last_mono_ms))
}

/// Delay before asking for the layout again after `err`, or None when the
/// error is final. Only a request that outlived its connection state (the
/// owner check) is asked again, at most five times, 250 ms to 2 s apart.
fn layout_refresh_retry_delay_ms(attempt: u32, err: &str) -> Option<u32> {
    (err == recording_download::STALE_OWNER_ERROR && attempt < 5)
        .then(|| (250u32 << attempt).min(2_000))
}

async fn layout_refresh_sleep_ms(ms: u32) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(ms).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(u64::from(ms))).await;
}

#[test]
fn layout_refresh_asks_again_only_after_a_stale_owner() {
    let stale = recording_download::STALE_OWNER_ERROR;
    assert_eq!(
        (0..6)
            .map(|attempt| layout_refresh_retry_delay_ms(attempt, stale))
            .collect::<Vec<_>>(),
        vec![
            Some(250),
            Some(500),
            Some(1_000),
            Some(2_000),
            Some(2_000),
            None
        ]
    );
    assert_eq!(
        layout_refresh_retry_delay_ms(0, "HTTP GET /api/layout timed out"),
        None
    );
    assert_eq!(layout_refresh_retry_delay_ms(0, "HTTP 401"), None);
}

#[allow(clippy::too_many_arguments)]
fn refresh_layout_after_ws_reconnect(
    layout_config: Signal<Option<LayoutConfig>>,
    layout_loading: Signal<bool>,
    layout_error: Signal<Option<String>>,
    layout_error_dismissed: Signal<Option<String>>,
    layout_request_base: Signal<String>,
    calibration_has_sensors: Signal<Option<bool>>,
    calibration_request_base: Signal<String>,
    action_policy: Signal<ActionPolicyMsg>,
) {
    let base = UrlConfig::base_http();
    let cache_key = layout_cache_key_for_base(&base);
    let calibration_cache_key = calibration_visibility_cache_key_for_base(&base);
    let mut layout_config = layout_config;
    let mut layout_loading = layout_loading;
    let mut layout_error = layout_error;
    let mut layout_error_dismissed = layout_error_dismissed;
    let mut layout_request_base = layout_request_base;
    let mut calibration_has_sensors = calibration_has_sensors;
    let mut calibration_request_base = calibration_request_base;
    let mut action_policy = action_policy;

    layout_error.set(None);
    layout_error_dismissed.set(None);
    let generation = next_layout_generation();

    spawn(async move {
        let mut attempt = 0;
        let result = loop {
            let result = http_get_json::<LayoutConfig>("/api/layout").await;
            if !layout_generation_current(generation) {
                return;
            }
            // The request outlived the state it was made for (the reseed right
            // after a connect bumps the data epoch). This refresh is still the
            // latest one, so ask again rather than leave "Loading layout..."
            // up until the next reconnect.
            match result
                .as_ref()
                .err()
                .and_then(|err| layout_refresh_retry_delay_ms(attempt, err))
            {
                Some(delay) => {
                    attempt += 1;
                    log!(
                        "[layout] reconnect refresh outlived its connection state; asking again in {delay} ms"
                    );
                    layout_refresh_sleep_ms(delay).await;
                    if !layout_generation_current(generation) {
                        return;
                    }
                }
                None => break result,
            }
        };
        match result {
            Ok(layout) => {
                if let Err(err) = layout.validate() {
                    log!("[layout] reconnect validation failed: {err}");
                    layout_error.set(Some(
                        "Could not load the dashboard layout. The layout file is not valid for this frontend version.".to_string(),
                    ));
                    return;
                }

                let changed = layout_config
                    .read()
                    .as_ref()
                    .map(|current| current != &layout)
                    .unwrap_or(true);

                layout_request_base.set(base.clone());
                layout_error.set(None);
                layout_error_dismissed.set(None);

                if let Ok(mut policy) = http_get_json::<ActionPolicyMsg>("/api/action_policy").await
                {
                    BOARD_ABORT_SIGNAL
                        .read()
                        .constrain_launch_policy(&mut policy);
                    set_signal_if_changed(&mut action_policy, policy);
                }

                if !changed {
                    return;
                }

                configure_sender_split_data_types(&layout.data_tab.sender_split_data_types);
                vehicle_bindings::configure(&layout);
                rebuild_chart_cache_from_visible_rows();
                RESTORED_TELEMETRY_CACHE_NEEDS_CHART_REBUILD.store(false, Ordering::Relaxed);
                layout_config.set(Some(layout.clone()));
                layout_loading.set(false);
                calibration_has_sensors.set(None);
                calibration_request_base.set(String::new());
                persist::_remove(&calibration_cache_key);
                if let Ok(raw) = serde_json::to_string(&layout) {
                    persist::set_string(&cache_key, &raw);
                }
            }
            Err(err) => {
                log!("[layout] reconnect refresh failed: {err}");
                layout_error.set(Some(layout_load_error_message(&err)));
            }
        }
    });
}

include!("station_mode_layout.rs");
include!("dashboard_settings.rs");
include!("dashboard_connection.rs");
include!("dashboard_component.rs");
include!("dashboard_transport.rs");

// The observer calls this after policy/proof installation and before its banner.
fn synchronize_mode_ingress_context() {
    mode_live_view::synchronize();
}

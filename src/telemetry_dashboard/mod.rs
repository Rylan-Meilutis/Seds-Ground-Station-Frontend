#![allow(clippy::redundant_locals)]

mod actions;
mod admin;
mod alerts;
mod boards;
mod calibration;
mod data;
mod firmware;
mod flight;
// Its standalone browser preview and unit tests use an invented peer. The app
// itself does not mount it (the station names its simulator), so only its tests
// use most of it.
#[cfg(test)]
#[allow(dead_code)]
mod flightforge;
pub(crate) mod graph_readout;
pub(crate) mod graph_zoom;
mod location;
mod map;
mod media;
mod mode;
mod network;
mod page_layout;
mod recording;
mod recovery;
mod replay;
mod review_details;
mod safety;
mod sequence;
mod settings;
mod time_axis;
mod transport;
use actions::{
    abort_press, action_sections, actions_tab, auto_vent_notice, command_confirmation,
    command_owner, disabled_reason, fill_mass_limit_notice, gse_panel, hitl_launch_notice,
    launch_zero_notice, neutral_request_owner, tile_style,
};
use admin::{
    admin_console, host_power_admin, physical_panel_admin, sequence_access_admin,
    station_pairing_admin, station_positions_admin, station_recover,
};
use alerts::{alert_conditions, messages_tab, notifications_tab, occurrence_reviews};
pub use alerts::{errors_tab, warnings_tab};
#[cfg(test)]
use boards::board_recovery_model;
use boards::{
    board_abort_readiness, board_config_sync, board_recovery_guard, board_recovery_panel,
    daq_dac_panel, igniter_sense_panel, sd_board_download,
};
use calibration::calibration_tab;
pub(crate) use data::display_filter;
pub(crate) use data::over_range;
pub(crate) use data::sensor_freshness;
use data::{custom_dashboard, data_groups, detailed_tab, raw_streams_tab};
pub use data::{data_chart, data_tab};
use firmware::{dac_sim_patch, firmware_sim_panel, firmware_update_tab};
use flight::{
    apogee_planner, fc_estimator_notice, fire_archive_view, flight_plans, flight_plans_view,
    flight_review_view, igt_view, launch_site, live_apogee_view, los_prediction,
    motor_prediction_view, recovery_view, sim_run_view, sim_weather_settings, simulator_page,
    vehicle_tab,
};
pub(crate) use flight::{igt, mission_phase, vehicle_bindings, vehicle_geometry};
use location::gps;
#[cfg(target_os = "android")]
pub(crate) use location::gps_android;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use location::gps_apple;
#[cfg(target_os = "linux")]
use location::gps_linux;
#[cfg(target_os = "windows")]
use location::gps_windows;
use map::map_3d;
pub use map::map_tab;
use map::{antenna_aiming, map_overlays, replay_terrain, station_fix};
use media::{live_stream_tab, media_tool_tab, mic_controls};
#[cfg(test)]
use mode::station_mode_contract;
#[cfg(test)]
use mode::station_mode_transport;
use mode::{
    mode_live_view, mode_profile, station_mode, station_mode_observer, station_mode_settings,
    station_policy_context,
};
#[cfg(test)]
use network::radio_link_stats;
#[cfg(test)]
use network::radio_modem_health;
use network::{connection_status_tab, network_health, network_topology_tab, radio_reject_test};
pub use page_layout::layout;
use page_layout::{
    info_panels, layout_editor, layout_targets, navigation_rail, tools_menu, workspace,
};
use recording::{recording_download, recording_store_view};
pub(crate) use recovery::recovery_search;
use recovery::{recovery_marker, recovery_search_view, recovery_status, searched_area_view};
pub(crate) use replay::offline_preview;
#[cfg(test)]
use replay::vehicle_replay;
use replay::{bundle_media_options, recorded_media_view, recorded_replay_controls, saved_replay};
use safety::{about_safety, proximity_lock_view};
pub(crate) use safety::{proximity_lock, proximity_native};
use sequence::{
    cold_flow, fill_dump_view, sequence_indicator, sequence_progress_host, sequence_progress_model,
};
use settings::{
    info_modal, layout_settings_tab, setting_confirm, settings_access, settings_navigation,
    station_settings, station_settings_request,
};
#[cfg(all(test, not(target_arch = "wasm32")))]
use transport::incoming_epoch_native_tests;
use transport::{
    dashboard_history, incoming_epoch, link_resilience, network_metrics, reseed_buffer,
    telemetry_reseed_continuity,
};
pub(crate) use transport::{station_link, status_push};
mod checklists;
use command_owner::{CommandOwner, QueuedCommand};
use mission_phase::{FLIGHT_MAXIMA, FLIGHT_STATE_DETAIL, MISSION_PHASE};
#[cfg(test)]
mod backend_contract_tests;
pub(crate) mod list_keys;
mod live_activity;
pub(crate) mod live_diagrams;
pub(crate) mod local_station;
pub(crate) mod number_text;
pub(crate) mod prelude;
mod saved_data_delete;
pub(crate) mod tclock;
pub mod types;
pub mod version_page;

mod watch_companion;
pub(crate) use watch_companion::{
    PhonePhase as WatchPhonePhase, set_phone_phase as set_watch_phone_phase,
    use_status_publisher as use_watch_status_publisher,
};

#[cfg(not(target_arch = "wasm32"))]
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

macro_rules! log {
    ($($t:tt)*) => {{
        let s = format!($($t)*);
        crate::telemetry_dashboard::log(&s);
    }}
}

mod runtime_state;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use runtime_state::reset_document_scoped_state;
use runtime_state::*;
mod clock;
pub(crate) use clock::*;
mod signals;
pub(crate) use signals::*;
mod runtime_pump;
pub(crate) use runtime_pump::*;
mod connection_state;
pub use connection_state::*;

pub(crate) mod key_value_tiles;
mod persist;
pub(crate) use key_value_tiles::{KeyValueTiles, KvTile};
#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "windows", target_os = "linux")
))]
pub(crate) use persist::{get_device_string, set_device_string};
pub(crate) mod remembered_details;
pub(crate) use remembered_details::RememberedDetails;

mod dashboard_messages;
pub use dashboard_messages::*;
#[cfg(test)]
mod control_flag_table_tests;
#[cfg(test)]
mod policy_write_guard_tests;
pub(crate) use actions::control_flag_fallback::fallback as control_flag_fallback;
pub(crate) fn control_flag_known_commands() -> &'static [&'static str] {
    actions::control_flag_fallback::KNOWN_COMMANDS
}

pub(crate) use network_metrics::FrontendNetworkMetrics;
use network_metrics::{
    clear_ws_connection_notification, frontend_network_metrics_snapshot, note_http_rtt_ms,
    note_incoming_telemetry_rows, note_incoming_ws_message, note_ws_connection_notification,
    note_ws_connection_state, reset_frontend_network_metrics_state,
};

mod telemetry_runtime;
pub use telemetry_runtime::*;

mod dashboard_storage;
pub(crate) use dashboard_storage::*;

mod station_mode_layout;
use station_mode_layout::*;
mod app_reload;
mod dashboard_settings;
pub(crate) mod definitions_version;
pub use dashboard_settings::*;
mod dashboard_connection;
pub use dashboard_connection::*;
mod dashboard_component;
pub(crate) mod dismiss;
pub(crate) mod floating_notice;
pub(crate) mod toast;
pub use dashboard_component::*;
mod dashboard_transport;
#[path = "native_session.rs"]
mod native_session;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "native_session_channel_tests.rs"]
mod native_session_channel_tests;
pub(crate) use dashboard_transport::*;

// The observer calls this after policy/proof installation and before its banner.
fn synchronize_mode_ingress_context() {
    mode_live_view::synchronize();
}

//! Deterministic browser preview of the real health cards, with no hardware actions.
#![allow(dead_code)]
use dioxus::prelude::*;
#[path = "../src/geo_position.rs"]
#[allow(dead_code)]
mod geo_position;
/// The app's remembered-section mechanism, with a preview store.
#[path = "preview_support/persist.rs"]
mod persist;
#[path = "../src/telemetry_dashboard/remembered_details.rs"]
mod remembered_details;
use remembered_details::RememberedDetails;
#[path = "../src/telemetry_dashboard/page_layout/layout.rs"]
mod layout;
#[path = "../src/telemetry_dashboard/list_keys.rs"]
mod list_keys;
#[path = "../src/telemetry_dashboard/network/network_health.rs"]
mod network_health;
#[path = "../src/telemetry_dashboard/data/over_range.rs"]
mod over_range;
#[path = "../src/telemetry_dashboard/types.rs"]
mod types;
/// The shared modules' tests name these through the dashboard module path.
#[cfg(test)]
mod telemetry_dashboard {
    pub(crate) use super::{over_range, types};
}
fn current_wallclock_ms() -> i64 {
    monotonic_now_ms() as i64
}
/// Preview stand-ins: no station settings, and no network requests.
mod station_settings {
    use dioxus::prelude::*;
    pub static STATION_MCP_VREF_V: GlobalSignal<Option<f32>> = Signal::global(|| None);
    pub fn mcp_vref_from_calibration(_raw: &serde_json::Value) -> Option<f32> {
        None
    }
}
mod station_settings_request {
    #[derive(Clone, Copy)]
    pub struct Factory;
    impl Factory {
        pub async fn get<T>(&self, _path: &str) -> Result<T, String> {
            Err("preview: no station".into())
        }
    }
    pub fn use_factory() -> Factory {
        Factory
    }
}
fn monotonic_now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}
mod connection_status_tab {
    use dioxus::prelude::*;
    pub fn use_board_age_clock() -> i64 {
        let mut now = use_signal(|| super::monotonic_now_ms() as i64);
        use_future(move || async move {
            loop {
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(100).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                now.set(super::monotonic_now_ms() as i64);
            }
        });
        *now.read()
    }
}
#[component]
fn App() -> Element {
    let mut flags = use_signal(|| 3u32);
    let mut write_age = use_signal(|| Some(200u32));
    let mut message = use_signal(String::new);
    let mut launch_mode = use_signal(|| 0u8);
    let report = types::BoardDiagnostics {
        launch_log: Some(types::LaunchLogStatus {
            session: 42,
            deadline_utc_ms: 1_800_000_020_000,
            revision: 123,
            flags: if launch_mode() == 3 {
                1 | 2 | 4 | 8
            } else {
                1 | 2 | 4 | 16 | 32
            },
            received_age_ms: if launch_mode() == 2 { 20_000 } else { 0 },
            matches_expected: Some(launch_mode() != 1),
            expected_session: Some(42),
            ..Default::default()
        }),
        sd_flags: Some(flags()),
        sd_status_received_age_ms: Some(0),
        sd_last_write_age_ms: write_age(),
        sd_last_flush_age_ms: Some(1000),
        sd_accepted_records: Some(120),
        sd_processed_records: Some(110),
        sd_flushed_records: Some(100),
        sd_write_errors: Some(0),
        sd_init_failures: Some(if flags() & 2 == 0 { 1 } else { 0 }),
        sd_retry_count: Some(1),
        ..Default::default()
    };
    rsx! {
        div { style:"padding:12px; background:#060b13; font:16px system-ui,sans-serif; min-height:100vh; box-sizing:border-box;",
            button { onclick:move |_| {flags.set(1);write_age.set(Some(20_000));}, "Fail SD" }
            button { onclick:move |_| {flags.set(3);write_age.set(Some(20_000));}, "Stall SD" }
            button { onclick:move |_| launch_mode.set(0), "Accept launch" }
            button { onclick:move |_| launch_mode.set(1), "Different launch" }
            button { onclick:move |_| launch_mode.set(2), "Stale launch" }
            button { onclick:move |_| launch_mode.set(3), "Close launch window" }
            network_health::NetworkHealthSection {
                rows:vec![types::NetworkBoardHealthEntry {
                    sender_id:"DAQ".into(), healthy:true, diagnostics:Some(report), ..Default::default()
                }], ws_connected:true, generated_ms:0, simulated:true,
                theme:layout::ThemeConfig::default(), sd_retry_allowed:true,
                sd_retry_message:message(), on_sd_retry:move |_| {
                    flags.set(9); message.set("Retry command queued; waiting for DAQ diagnostics.".into());
                }
            }
        }
    }
}
fn main() {
    dioxus::launch(App);
}

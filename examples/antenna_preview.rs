//! Deterministic preview of the real antenna component; no hardware commands.
//! Build with `dx build --example antenna_preview --platform web`.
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
use serde::de::DeserializeOwned;
// The shared numeric field, at the path the dashboard code names it by.
#[allow(dead_code)]
#[path = "../src/telemetry_dashboard"]
mod telemetry_dashboard {
    pub(crate) mod settings {
        pub(crate) mod number_field;
        pub(crate) mod numeric_draft;
    }
}
#[path = "../src/telemetry_dashboard/map/antenna_aiming.rs"]
mod antenna_aiming;
#[path = "../src/telemetry_dashboard/map/antenna_math.rs"]
mod antenna_math;
#[path = "../src/telemetry_dashboard/map/antenna_smoothing.rs"]
mod antenna_smoothing;
#[path = "../src/telemetry_dashboard/map/declination.rs"]
mod declination;
fn monotonic_now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
            * 1000.0
    }
}
async fn http_get_json<T: DeserializeOwned>(_: &str) -> Result<T, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let response = gloo_net::http::Request::get("/__antenna_fixture")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.ok() {
            return Err("Fixture disconnected".into());
        }
        response.json().await.map_err(|e| e.to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Err("Serve the browser preview with a deterministic /__antenna_fixture".into())
    }
}
#[component]
fn App() -> Element {
    let mut open = use_signal(|| true);
    rsx! {if *open.read(){antenna_aiming::AntennaAiming{on_exit:move |_|open.set(false)}}else{main {h1 {"Aiming closed"} button {onclick:move |_|open.set(true),"Reopen aiming"}}}}
}
fn main() {
    dioxus::launch(App);
}

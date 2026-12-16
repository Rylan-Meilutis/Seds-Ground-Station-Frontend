//! Local browser fixture: real paired settings component, synthetic HTTP peer only.
#![allow(dead_code)]
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
#[path = "../src/geo_position.rs"]
#[allow(dead_code)]
mod geo_position;
#[path = "../src/telemetry_dashboard/page_layout/layout.rs"]
mod layout;
#[path = "../src/telemetry_dashboard/list_keys.rs"]
mod list_keys;
#[path = "../src/telemetry_dashboard/settings/paired_settings.rs"]
mod paired_settings;
#[path = "../src/telemetry_dashboard/review_details/rows.rs"]
mod review_details;
pub(crate) mod setting_confirm {
    //! The preview has no station to audit: every change counts as confirmed.
    pub(crate) struct Confirmed;
    impl Confirmed {
        pub(crate) fn record(self) {}
    }
    pub(crate) async fn ask(
        _setting: &str,
        _from: impl Into<String>,
        _to: impl Into<String>,
    ) -> Option<Confirmed> {
        Some(Confirmed)
    }
    #[allow(dead_code)]
    pub(crate) fn confirmed_elsewhere(
        _setting: &str,
        _from: impl Into<String>,
        _to: impl Into<String>,
    ) -> Confirmed {
        Confirmed
    }
    #[allow(dead_code)]
    pub(crate) fn json_diff(
        _old: &impl serde::Serialize,
        new: &impl serde::Serialize,
    ) -> (String, String) {
        (
            String::new(),
            serde_json::to_string(new).unwrap_or_default(),
        )
    }
}
mod auth {
    fn flag(name: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            web_sys::window()
                .unwrap()
                .location()
                .search()
                .unwrap_or_default()
                .contains(name)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = name;
            false
        }
    }
    pub fn can_view_data() -> bool {
        true
    }
    pub fn is_admin() -> bool {
        flag("admin=1") && !flag("readonly=1")
    }
    pub fn can_view_actions() -> bool {
        !flag("readonly=1") && !flag("calibration_only=1")
    }

    pub fn can_view_calibration() -> bool {
        !flag("mission_only=1")
    }
    pub fn can_edit_calibration() -> bool {
        !flag("readonly=1") && !flag("mission_only=1")
    }
}
async fn http_get_json<T: for<'de> Deserialize<'de>>(path: &str) -> Result<T, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let response = gloo_net::http::Request::get(path)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.ok() {
            return Err(response.status().to_string());
        }
        response.json().await.map_err(|e| e.to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = path;
        Err("browser fixture only".into())
    }
}
async fn http_post_json<B: Serialize, T: for<'de> Deserialize<'de>>(
    path: &str,
    body: &B,
) -> Result<T, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let response = gloo_net::http::Request::post(path)
            .json(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.ok() {
            return Err(response.status().to_string());
        }
        response.json().await.map_err(|e| e.to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (path, body);
        Err("browser fixture only".into())
    }
}
// Preview-only transport shim: this example intentionally supplies synthetic
// auth/HTTP above. Actual original-owner behavior is tested in the main app.
mod station_settings_request {
    use serde::{Serialize, de::DeserializeOwned};
    #[derive(Clone, Copy)]
    pub struct Factory;
    pub fn use_factory() -> Factory {
        Factory
    }
    impl Factory {
        pub fn current(self) -> bool {
            true
        }
        pub fn get<T: DeserializeOwned + 'static>(
            self,
            path: &str,
        ) -> impl std::future::Future<Output = Result<T, String>> + 'static {
            let path = path.to_owned();
            async move { super::http_get_json(&path).await }
        }
        pub fn post<B: Serialize, T: DeserializeOwned + 'static>(
            self,
            path: &str,
            body: &B,
        ) -> impl std::future::Future<Output = Result<T, String>> + 'static {
            let path = path.to_owned();
            let body = serde_json::to_value(body).map_err(|e| e.to_string());
            async move { super::http_post_json(&path, &body?).await }
        }
    }
}
#[component]
fn App() -> Element {
    rsx! {style {{include_str!("../src/design_system.css")}} main {style:"padding:12px; font-family:system-ui;background:#060b12;min-height:100vh;box-sizing:border-box",
    paired_settings::PairedSettings {theme:layout::ThemeConfig::default()}}}
}
fn main() {
    dioxus::launch(App);
}

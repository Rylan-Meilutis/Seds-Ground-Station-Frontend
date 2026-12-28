//! Draws the station's FlightForge page against a local browser-test peer.
#![allow(dead_code)]

use std::{future::Future, pin::Pin};

use dioxus::prelude::*;
use serde_json::Value;

#[path = "../src/geo_position.rs"]
mod geo_position;
#[path = "preview_support/place_services.rs"]
mod place_services;
use place_services::auth;

#[path = "../src/telemetry_dashboard"]
mod telemetry_dashboard {
    use crate::place_services::{dashboard_connection, station_settings_request};
    use serde::{Deserialize, Serialize};
    use std::{collections::HashMap, sync::LazyLock};

    #[path = "page_layout/layout/theme.rs"]
    pub(crate) mod layout;
    #[path = "dashboard_settings/theme.rs"]
    mod theme;
    static BUILTIN_THEME_CATALOG: LazyLock<layout::ThemePresetCatalog> = LazyLock::new(|| {
        serde_json::from_str(include_str!(concat!(
            env!("OUT_DIR"),
            "/theme_presets.json"
        )))
        .expect("compiled theme preset catalog must be valid JSON")
    });

    fn js_eval(script: &str) {
        dioxus::document::eval(script);
    }

    pub(crate) fn use_default_dashboard_theme() -> String {
        let selected = theme::builtin_theme_presets()
            .iter()
            .find(|preset| preset.id == "default")
            .map(|preset| preset.theme.clone())
            .unwrap_or_default();
        let theme = theme::normalize_theme_for_contrast(&selected);
        let controls = format!(
            "--gs-control-bg:{};--gs-control-border:{};--gs-control-text:{};--gs-field-bg:{};--gs-field-text:{};",
            theme.button_background,
            theme.button_border,
            theme.button_text,
            theme.panel_background_alt,
            theme.text_primary,
        );
        dioxus::prelude::use_effect(move || theme::apply_window_theme(&theme));
        controls
    }

    #[path = "flightforge/mod.rs"]
    pub(crate) mod flightforge;
    pub(crate) mod graph_readout;
    pub(crate) mod graph_zoom;
    pub(crate) mod key_value_tiles;
    pub(crate) use key_value_tiles::{KeyValueTiles, KvTile};
    /// The preview has no live data charts; the readout's live source is never built here.
    pub(crate) mod data {
        pub(crate) mod data_chart {
            #[derive(Debug, PartialEq)]
            pub(crate) struct LiveReadout;
            impl LiveReadout {
                pub(crate) fn hit(
                    &self,
                    _fx: f64,
                ) -> Option<super::super::graph_readout::ReadoutHit> {
                    None
                }
            }
        }
    }
    #[path = "settings/info_modal.rs"]
    pub(crate) mod info_modal;
    pub(crate) mod list_keys;
    mod flight {
        pub(super) use crate::place_services::sim_charts;
    }
    mod map {
        // This isolated example has no device location service.
        pub(super) async fn foreground_map_location() -> Result<((f64, f64), u64), String> {
            Err("Device location is unavailable in this example.".into())
        }

        pub(super) mod place_preview {
            mod editor;
            mod model;
            mod saved_site;
            mod surface;
            pub(in crate::telemetry_dashboard) use editor::PlaceEditor;
            use saved_site::STYLE;
            pub(in crate::telemetry_dashboard) use saved_site::{SavedSite, now_rfc3339};
        }
        pub(super) mod station_fix;
    }
    #[path = "../../examples/preview_support/persist.rs"]
    pub(crate) mod persist;
    pub(crate) mod remembered_details;
    pub(crate) mod settings {
        pub(crate) mod number_field;
        pub(crate) mod numeric_draft;
    }
}
use telemetry_dashboard::flightforge;

fn exchange(request: Value) -> Pin<Box<dyn Future<Output = Result<Value, String>>>> {
    Box::pin(async move {
        #[cfg(target_arch = "wasm32")]
        {
            let response = gloo_net::http::Request::post("/preview/reply")
                .json(&request)
                .map_err(|error| error.to_string())?
                .send()
                .await
                .map_err(|error| error.to_string())?;
            if !response.ok() {
                return Err(format!("Preview returned HTTP {}.", response.status()));
            }
            response.json().await.map_err(|error| error.to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = request;
            Err("Open the browser preview.".into())
        }
    })
}

fn denied(permission: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let query = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .unwrap_or_default();
        query.trim_start_matches('?').split('&').any(|parameter| {
            parameter
                .strip_prefix("deny=")
                .is_some_and(|value| value == permission)
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = permission;
        false
    }
}

#[component]
fn App() -> Element {
    use_context_provider(|| flightforge::Bridge(exchange));
    let control_theme = telemetry_dashboard::use_default_dashboard_theme();
    rsx! {
        style { {include_str!("../src/design_system.css")} }
        style { {include_str!("../src/telemetry_dashboard/controls.css")} }
        main { class: "gs26-dashboard-shell", style: control_theme,
            flightforge::FlightForgeTab {
                view_data: !denied("view_data"),
                run_simulations: !denied("run_simulations"),
                simulator_settings: !denied("simulator_settings"),
                metric: true,
            }
        }
    }
}

fn main() {
    dioxus::launch(App);
}

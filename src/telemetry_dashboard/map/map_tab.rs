// frontend/src/telemetry_dashboard/map_tab.rs

#[cfg(target_os = "android")]
use crate::telemetry_dashboard::gps_android;
#[cfg(target_os = "ios")]
use crate::telemetry_dashboard::gps_apple;
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
use crate::telemetry_dashboard::js_read_window_string;
use crate::telemetry_dashboard::{
    http_get_json, js_eval, layout::ThemeConfig, map_tiles_url, persist, translate_text,
};
use dioxus::prelude::*;
use dioxus_signals::{ReadableExt, Signal, WritableExt};
use serde::{Deserialize, Serialize};

mod format;
pub(crate) use format::*;
mod header;
use header::*;
mod js_bridge;
pub(crate) use js_bridge::*;
mod js_setup;
use js_setup::*;
mod config;
use config::*;

const RESIZE_DEBOUNCE_MS: u64 = 250;
const FULLSCREEN_REINIT_DELAY_MS: u64 = 0;
const DEFAULT_MAX_NATIVE_ZOOM: u32 = 12;
const DEFAULT_MAP_CENTER_LAT: f64 = 31.0;
const DEFAULT_MAP_CENTER_LON: f64 = -99.0;
const DEFAULT_MAP_ZOOM: f64 = 7.0;
const DEFAULT_MAP_TITLE: &str = "Map";
const DEFAULT_TRACKED_ASSET_LABEL: &str = "Tracked Asset";
const MAP_STATE_STORAGE_KEY: &str = "gs26_ground_map_state_v3";
const MAP_MAX_ZOOM_STORAGE_KEY: &str = "gs26_ground_map_max_zoom_v1";
const MAP_CONFIG_CACHE_STORAGE_KEY: &str = "gs26_ground_map_config_v1";
#[cfg(target_arch = "wasm32")]
const WEB_GEO_SYNC_INTERVAL_MS: u32 = 500;
#[cfg(any(target_os = "ios", target_os = "android"))]
const NATIVE_GEO_SYNC_INTERVAL_MS: u64 = 500;
#[cfg(any(target_os = "ios", target_os = "android"))]
const NATIVE_HEADING_SYNC_INTERVAL_ACTIVE_MS: u64 = 100;
#[cfg(any(target_os = "ios", target_os = "android"))]
const NATIVE_HEADING_SYNC_INTERVAL_SETTLED_MS: u64 = 250;
#[cfg(any(target_os = "ios", target_os = "android"))]
const NATIVE_HEADING_SYNC_IDLE_MS: u64 = 500;
#[cfg(any(target_os = "ios", target_os = "android"))]
const NATIVE_HEADING_ACTIVE_GRACE_MS: i64 = 2_000;

#[component]
pub fn MapTab(
    rocket_gps: Signal<Option<(f64, f64)>>,
    user_gps: Signal<Option<(f64, f64)>>,
    #[props(default = false)] user_location_manual: bool,
    #[props(default = false)] user_heading_manual: bool,
    #[props(default)] rocket_altitude_m: Option<Signal<Option<f64>>>,
    #[props(default)] user_altitude_m: Option<Signal<Option<f64>>>,
    #[props(default = true)] show_header_distance: bool,
    #[props(default = false)] show_header_altitude: bool,
    #[props(default = false)] distance_units_metric: bool,
    #[props(default)] theme: Option<ThemeConfig>,
    #[props(default)] title: Option<String>,
) -> Element {
    let _ = *rocket_gps.read();
    let _ = *user_gps.read();
    let mut is_fullscreen = use_signal(|| false);
    #[cfg(target_os = "ios")]
    let mut show_enable_compass = use_signal(|| false);
    #[cfg(not(target_os = "ios"))]
    let show_enable_compass = use_signal(|| false);

    #[cfg(target_arch = "wasm32")]
    let browser_user_gps = use_signal(|| None::<(f64, f64)>);
    let initial_map_config = load_cached_map_config().unwrap_or_default();
    let map_config = use_signal(|| initial_map_config.clone());
    let theme = theme.unwrap_or_default();
    let warning_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-size:0.85rem; cursor:pointer;",
        theme.warning_border, theme.warning_background, theme.warning_text
    );
    let neutral_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-size:0.85rem; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    );
    let resolved_title = if title.as_deref().unwrap_or_default().trim().is_empty() {
        map_config.read().map_title.clone()
    } else {
        title.clone().unwrap_or_default()
    };
    let did_install_map_js = use_signal(|| false);
    let map_config_ready = use_signal(|| load_cached_map_config().is_some());
    let map_runtime_error = use_signal(|| None::<String>);
    let map_runtime_error_token = use_signal(String::new);
    let dismissed_map_runtime_error_token = use_signal(String::new);

    use_effect(move || {
        js_set_ground_map_runtime_active(true);
    });
    use_drop(|| {
        js_set_ground_map_runtime_active(false);
    });

    {
        let mut map_config = map_config;
        let mut map_config_ready = map_config_ready;
        use_future(move || async move {
            if let Ok(cfg) = http_get_json::<MapConfig>("/api/map_config").await {
                let sanitized = cfg.sanitized();
                store_cached_map_config(&sanitized);
                map_config.set(sanitized);
            }
            map_config_ready.set(true);
        });
    }

    // --- 0) One-time JS setup (iOS/native safe: JS owns resize/orientation detection) ---
    {
        let tiles = tiles_url();
        let map_config = map_config;
        let mut did_install_map_js = did_install_map_js;
        let map_config_ready = map_config_ready;
        use_effect(move || {
            let already_installed = *did_install_map_js.read();
            let config_ready = *map_config_ready.read();
            let config = map_config.read().clone();
            if !config_ready {
                return;
            }
            #[cfg(target_os = "ios")]
            {
                *show_enable_compass.write() = js_is_compass_denied();
            }

            if !already_installed {
                did_install_map_js.set(true);
                js_setup_map_touch_guard();
                js_setup_map_size_guard();
                js_hydrate_persisted_map_state();
                js_hydrate_persisted_map_max_zoom();
                js_setup_js_init_retry(&tiles, &config);
                #[cfg(target_arch = "wasm32")]
                _js_setup_js_geolocation_watch();

                // Debounced resize/orientation/visualViewport reinit path
                js_setup_js_resize_reinit(&tiles, &config, RESIZE_DEBOUNCE_MS);

                // Fullscreen enter/exit explicit reinit hook (independent of rotation)
                js_setup_js_fullscreen_reinit(&tiles, &config);
            }
        });
    }

    // --- 1) Fullscreen enter/exit ALWAYS forces a reinit + invalidate (independent of rotation) ---
    {
        let tiles = tiles_url();
        let map_config = map_config;
        let is_fullscreen_sig = is_fullscreen;
        let mut last_applied_fullscreen = use_signal(|| None::<bool>);
        let map_config_ready = map_config_ready;
        use_effect(move || {
            if !*map_config_ready.read() {
                return;
            }
            let config = map_config.read().clone();
            let fs = *is_fullscreen_sig.read();
            let previous_fullscreen = *last_applied_fullscreen.read();
            if previous_fullscreen.is_none() {
                last_applied_fullscreen.set(Some(fs));
                return;
            }
            if previous_fullscreen == Some(fs) {
                return;
            }
            last_applied_fullscreen.set(Some(fs));
            js_force_map_reinit_now(&tiles, &config, fs, FULLSCREEN_REINIT_DELAY_MS);
        });
    }

    // --- 1b) Map config changes must reapply live map zoom/tile config, not just window vars ---
    {
        let tiles = tiles_url();
        let map_config = map_config;
        let is_fullscreen_sig = is_fullscreen;
        let mut last_applied_map_config = use_signal(|| None::<(String, u32, u32)>);
        let map_config_ready = map_config_ready;
        use_effect(move || {
            if !*map_config_ready.read() {
                return;
            }
            let config = map_config.read().clone();
            let fs = *is_fullscreen_sig.read();
            let next_key = (
                tiles.clone(),
                config.max_native_zoom,
                config.max_display_zoom,
            );
            let previous_map_config = last_applied_map_config.read().clone();
            if previous_map_config.is_none() {
                last_applied_map_config.set(Some(next_key));
                return;
            }
            if previous_map_config == Some(next_key.clone()) {
                return;
            }
            last_applied_map_config.set(Some(next_key));
            js_force_map_reinit_now(&tiles, &config, fs, 0);
        });
    }

    // --- 2) Hydrate browser_user_gps once from JS cache/window vars ---
    #[cfg(target_arch = "wasm32")]
    {
        let mut browser_user_gps = browser_user_gps;
        use_effect(move || {
            if let Some((lat, lon)) = js_read_user_latlon_from_window() {
                browser_user_gps.set(Some((lat, lon)));
            }
        });
    }

    // --- 2b) Keep browser geolocation in sync (watchPosition updates window vars asynchronously) ---
    #[cfg(target_arch = "wasm32")]
    {
        let mut browser_user_gps = browser_user_gps;
        use_future(move || async move {
            loop {
                if crate::telemetry_dashboard::dashboard_page_visible()
                    && let Some((lat, lon)) = js_read_user_latlon_from_window()
                {
                    let current_browser_gps = *browser_user_gps.read();
                    if current_browser_gps != Some((lat, lon)) {
                        browser_user_gps.set(Some((lat, lon)));
                    }
                }

                let sleep_ms = if crate::telemetry_dashboard::dashboard_page_visible() {
                    WEB_GEO_SYNC_INTERVAL_MS
                } else {
                    2_000
                };
                gloo_timers::future::TimeoutFuture::new(sleep_ms).await;
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let mut native_user_gps = user_gps;
        use_future(move || async move {
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let mut last_location = None::<(f64, f64)>;
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let mut last_heading = None::<f64>;
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let mut last_heading_change_ms = 0_i64;
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let mut last_location_poll_ms = 0_i64;
            loop {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let page_visible = crate::telemetry_dashboard::dashboard_page_visible();
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let now_ms = crate::telemetry_dashboard::current_wallclock_ms();

                #[cfg(target_os = "ios")]
                if page_visible
                    && now_ms - last_location_poll_ms >= NATIVE_GEO_SYNC_INTERVAL_MS as i64
                    && let Some((lat, lon)) = gps_apple::latest_location()
                {
                    last_location_poll_ms = now_ms;
                    let changed = last_location
                        .map(|(prev_lat, prev_lon)| {
                            haversine_meters(prev_lat, prev_lon, lat, lon) >= 0.02
                        })
                        .unwrap_or(true);
                    if changed {
                        last_location = Some((lat, lon));
                        native_user_gps.set(Some((lat, lon)));
                    }
                }

                #[cfg(target_os = "android")]
                if page_visible
                    && now_ms - last_location_poll_ms >= NATIVE_GEO_SYNC_INTERVAL_MS as i64
                    && let Some((lat, lon)) = gps_android::latest_location()
                {
                    last_location_poll_ms = now_ms;
                    let changed = last_location
                        .map(|(prev_lat, prev_lon)| {
                            haversine_meters(prev_lat, prev_lon, lat, lon) >= 0.02
                        })
                        .unwrap_or(true);
                    if changed {
                        last_location = Some((lat, lon));
                        native_user_gps.set(Some((lat, lon)));
                    }
                }

                #[cfg(target_os = "ios")]
                if !user_heading_manual
                    && page_visible
                    && let Some(deg) = gps_apple::latest_heading_deg()
                {
                    let changed = last_heading
                        .map(|prev| heading_delta_degrees(prev, deg) >= 1.0)
                        .unwrap_or(true);
                    if changed {
                        last_heading = Some(deg);
                        last_heading_change_ms = now_ms;
                        js_set_user_heading(deg);
                    }
                }

                #[cfg(target_os = "android")]
                if !user_heading_manual
                    && page_visible
                    && let Some(deg) = gps_android::latest_heading_deg()
                {
                    let changed = last_heading
                        .map(|prev| heading_delta_degrees(prev, deg) >= 1.0)
                        .unwrap_or(true);
                    if changed {
                        last_heading = Some(deg);
                        last_heading_change_ms = now_ms;
                        js_set_user_heading(deg);
                    }
                }

                #[cfg(any(target_os = "ios", target_os = "android"))]
                tokio::time::sleep(std::time::Duration::from_millis(if !page_visible {
                    2_000
                } else if last_heading.is_some()
                    && now_ms - last_heading_change_ms <= NATIVE_HEADING_ACTIVE_GRACE_MS
                {
                    NATIVE_HEADING_SYNC_INTERVAL_ACTIVE_MS
                } else if last_heading.is_some() {
                    NATIVE_HEADING_SYNC_INTERVAL_SETTLED_MS
                } else {
                    NATIVE_HEADING_SYNC_IDLE_MS
                }))
                .await;

                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    {
        let mut map_runtime_error = map_runtime_error;
        let mut map_runtime_error_token = map_runtime_error_token;
        use_future(move || async move {
            loop {
                let token =
                    js_read_window_string("__gs26_map_runtime_error_token").unwrap_or_default();
                let message = js_read_window_string("__gs26_map_runtime_error")
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty());
                super::set_signal_if_changed(&mut map_runtime_error_token, token);
                super::set_signal_if_changed(&mut map_runtime_error, message);
                gloo_timers::future::TimeoutFuture::new(500).await;
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut map_runtime_error = map_runtime_error;
        let mut map_runtime_error_token = map_runtime_error_token;
        use_future(move || async move {
            loop {
                let token = read_window_string_native("__gs26_map_runtime_error_token")
                    .await
                    .unwrap_or_default();
                let message = read_window_string_native("__gs26_map_runtime_error")
                    .await
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty());
                super::set_signal_if_changed(&mut map_runtime_error_token, token);
                super::set_signal_if_changed(&mut map_runtime_error, message);
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        });
    }

    let visible_map_runtime_error = {
        let token = map_runtime_error_token.read().clone();
        let dismissed_token = dismissed_map_runtime_error_token.read().clone();
        if token.is_empty() || token == dismissed_token {
            None
        } else {
            map_runtime_error.read().clone()
        }
    };

    // Effective user GPS:
    // native prefers the parent/native GPS signal, web prefers browser geolocation.
    #[cfg(not(target_arch = "wasm32"))]
    let effective_user = move || -> Option<(f64, f64)> { *user_gps.read() };
    #[cfg(target_arch = "wasm32")]
    let effective_user = move || -> Option<(f64, f64)> { *browser_user_gps.read() };
    let rendered_user_coords = effective_user();
    let distance_text = format_distance_label(
        *rocket_gps.read(),
        rendered_user_coords,
        distance_units_metric,
    );
    let rocket_altitude_value =
        sanitize_altitude_m(rocket_altitude_m.as_ref().and_then(|signal| *signal.read()));
    let user_altitude_value =
        sanitize_altitude_m(user_altitude_m.as_ref().and_then(|signal| *signal.read()));
    let rocket_elevation_text = format_elevation(rocket_altitude_value, distance_units_metric);
    let user_elevation_text = format_elevation(user_altitude_value, distance_units_metric);
    #[cfg(any(target_os = "ios", target_os = "macos", target_os = "android"))]
    let native_location_warning = if !user_location_manual && rendered_user_coords.is_none() {
        Some(translate_text(
            "User location unavailable. Native GPS has not provided coordinates yet.",
        ))
    } else {
        None
    };
    #[cfg(not(any(target_os = "ios", target_os = "macos", target_os = "android")))]
    let native_location_warning = None::<String>;
    #[cfg(target_os = "ios")]
    let native_compass_warning = if !user_heading_manual
        && gps_apple::latest_heading_deg().is_none()
        && *show_enable_compass.read()
    {
        Some(translate_text(
            "Compass unavailable. Orientation permission was denied or has not initialized.",
        ))
    } else {
        None
    };
    #[cfg(not(target_os = "ios"))]
    let native_compass_warning = None::<String>;
    let diagnostics_warning = native_location_warning
        .clone()
        .or_else(|| native_compass_warning.clone());

    // --- 3) Update markers whenever rocket/user changes ---
    {
        // Read the location signal inside the effect: a value captured from
        // the first render would never update, so the viewer's own position
        // would not reach the map.
        use_effect(move || {
            let r = *rocket_gps.read();
            let u = effective_user();

            let (r_lat, r_lon) = r.unwrap_or((f64::NAN, f64::NAN));
            let (u_lat, u_lon) = u.unwrap_or((f64::NAN, f64::NAN));

            js_update_markers(r_lat, r_lon, u_lat, u_lon);
        });
    }

    let on_toggle_fullscreen = move |_| {
        let next = !*is_fullscreen.read();
        is_fullscreen.set(next);
        // use_effect will fire -> js_force_map_reinit_now(...)
    };

    let on_enable_compass = move |_| {
        #[cfg(target_os = "ios")]
        {
            js_eval(
                r#"
                (function() {
                  try {
                    window.__gs26_compass_permission_request_allowed = true;
                    window.__gs26_disable_compass = false;
                    if (typeof window.initCompassOnce === "function") {
                      window.initCompassOnce();
                    }
                  } catch (e) {
                    console.warn("Enable compass failed:", e);
                  }
                })();
                "#,
            );
            *show_enable_compass.write() = js_is_compass_denied();
        }

        #[cfg(not(target_os = "ios"))]
        {
            // no-op on non-iOS
        }
    };

    rsx! {
        style { "{MAP_HEADER_CSS}" }
        if *is_fullscreen.read() {
            div { style: "position:fixed; inset:0; z-index:9999; padding:10px; background:{theme.app_background}; display:flex; flex-direction:column; gap:8px;",
                {map_header_row(
                    &theme,
                    &resolved_title,
                    if show_header_distance { distance_text.clone() } else { None },
                    &rocket_elevation_text,
                    &user_elevation_text,
                    rocket_altitude_value,
                    user_altitude_value,
                    show_header_distance,
                    show_header_altitude,
                    cfg!(target_os = "ios") && *show_enable_compass.read(),
                    Some((warning_button_style.clone(), EventHandler::new(on_enable_compass))),
                    (neutral_button_style.clone(), EventHandler::new(on_toggle_fullscreen)),
                    true,
                )}
                if let Some(warning_text) = diagnostics_warning.clone() {
                    div { style: "padding:6px 8px; border-radius:10px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:0.82rem; font-weight:700; line-height:1.15;",
                        "{warning_text}"
                    }
                }
                if let Some(map_error_text) = visible_map_runtime_error.clone() {
                    div { style: "display:flex; align-items:flex-start; justify-content:space-between; gap:8px; padding:8px 10px; border-radius:10px; border:1px solid {theme.error_border}; background:{theme.error_background}; color:{theme.error_text}; font-size:0.82rem; font-weight:700; line-height:1.2;",
                        span { style: "flex:1 1 auto; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{map_error_text}" }
                        button {
                            style: "padding:0.2rem 0.55rem; border-radius:999px; border:1px solid {theme.button_border}; background:{theme.button_background}; color:{theme.button_text}; font-size:0.75rem; font-family:var(--gs-font); cursor:pointer; flex:0 0 auto;",
                            onclick: {
                                let mut dismissed_map_runtime_error_token = dismissed_map_runtime_error_token;
                                let token = map_runtime_error_token.read().clone();
                                move |_| dismissed_map_runtime_error_token.set(token.clone())
                            },
                            "{translate_text(\"Dismiss\")}"
                        }
                    }
                }
                super::map_stations::MapStations { theme: theme.clone() }
                super::igt_view::IgtMapTrack { theme: theme.clone() }
                super::flight_plans_view::PlanMapLegend { theme: theme.clone() }
                super::los_prediction::LosMapCard { theme: theme.clone(), viewer: rendered_user_coords, metric: distance_units_metric }
                super::map_3d::Map3dPanel { theme: theme.clone() }
                super::recovery_search_view::RecoverySearchPanel { theme: theme.clone() }
                div { style: "flex:1; min-height:0; width:100%; position:relative;",
                    {map_canvas(&theme)}
                    {super::map_3d::map3d_layer()}
                }
            }
        } else {
            div {
                id: "map-card",
                style: "display:flex; flex:1 1 auto; flex-direction:column; gap:8px; width:100%; height:100%; max-height:100%; min-height:0; \
                        border-radius:12px; background:{theme.tab_shell_background}; border:1px solid {theme.border_strong}; \
                        box-shadow:0 10px 25px rgba(0,0,0,0.45); box-sizing:border-box; overflow:hidden;",
                {map_header_row(
                    &theme,
                    &resolved_title,
                    if show_header_distance { distance_text } else { None },
                    &rocket_elevation_text,
                    &user_elevation_text,
                    rocket_altitude_value,
                    user_altitude_value,
                    show_header_distance,
                    show_header_altitude,
                    cfg!(target_os = "ios") && *show_enable_compass.read(),
                    Some((warning_button_style.clone(), EventHandler::new(on_enable_compass))),
                    (neutral_button_style.clone(), EventHandler::new(on_toggle_fullscreen)),
                    false,
                )}
                if let Some(warning_text) = diagnostics_warning {
                    div { style: "margin:0 8px; padding:6px 8px; border-radius:10px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:0.82rem; font-weight:700; line-height:1.15;",
                        "{warning_text}"
                    }
                }
                if let Some(map_error_text) = visible_map_runtime_error {
                    div { style: "margin:0 8px; display:flex; align-items:flex-start; justify-content:space-between; gap:8px; padding:8px 10px; border-radius:10px; border:1px solid {theme.error_border}; background:{theme.error_background}; color:{theme.error_text}; font-size:0.82rem; font-weight:700; line-height:1.2;",
                        span { style: "flex:1 1 auto; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{map_error_text}" }
                        button {
                            style: "padding:0.2rem 0.55rem; border-radius:999px; border:1px solid {theme.button_border}; background:{theme.button_background}; color:{theme.button_text}; font-size:0.75rem; font-family:var(--gs-font); cursor:pointer; flex:0 0 auto;",
                            onclick: {
                                let mut dismissed_map_runtime_error_token = dismissed_map_runtime_error_token;
                                let token = map_runtime_error_token.read().clone();
                                move |_| dismissed_map_runtime_error_token.set(token.clone())
                            },
                            "{translate_text(\"Dismiss\")}"
                        }
                    }
                }

                super::map_stations::MapStations { theme: theme.clone() }
                super::igt_view::IgtMapTrack { theme: theme.clone() }
                super::flight_plans_view::PlanMapLegend { theme: theme.clone() }
                super::los_prediction::LosMapCard { theme: theme.clone(), viewer: rendered_user_coords, metric: distance_units_metric }
                super::map_3d::Map3dPanel { theme: theme.clone() }
                super::recovery_search_view::RecoverySearchPanel { theme: theme.clone() }
                div { style: "flex:1 1 auto; min-height:0; width:100%; overflow:hidden; position:relative;",
                    {map_canvas(&theme)}
                    {super::map_3d::map3d_layer()}
                }
            }
        }
    }
}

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
mod layers_sheet;
use layers_sheet::*;
mod tiles_notice;
use tiles_notice::*;
mod layer_icons;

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
    /// The 3D replay page (replay/replay_view.rs): the live flight's own feeds (the IGT track, the
    /// signal-loss card) stay off; the track comes from the replay (map_3d::REPLAY_TRACK).
    #[props(default = false)]
    replay: bool,
    /// More chips in the map's top-left chip column, after its own (the replay's readouts).
    #[props(default)]
    chips: Option<Element>,
    /// Under the map, inside its card (full screen too): the replay's controls and timeline.
    #[props(default)]
    footer: Option<Element>,
) -> Element {
    let _ = *rocket_gps.read();
    let _ = *user_gps.read();
    let mut is_fullscreen = use_signal(|| false);
    let mut layers_open = use_signal(|| false);
    // The recovery search sheet (opened from its map button or the running search's chip).
    let mut search_open = use_signal(|| false);
    // Both maps draw only the layers this device shows (map_layers.rs).
    super::map_layers::use_map_layers_sync();
    // The device location's faster modes and heading while the map is on
    // screen (docs/native-map-and-gse.md "Location modes").
    crate::telemetry_dashboard::gps::use_location_view();
    // "No map tiles from the station" over the map when the station has none (tiles_notice.rs).
    let no_tiles = use_no_tiles_notice();
    #[cfg(target_os = "ios")]
    let mut show_enable_compass = use_signal(|| false);
    #[cfg(not(target_os = "ios"))]
    let show_enable_compass = use_signal(|| false);

    #[cfg(target_arch = "wasm32")]
    let browser_user_gps = use_signal(|| None::<(f64, f64)>);
    let initial_map_config = load_cached_map_config().unwrap_or_default();
    let map_config = use_signal(|| initial_map_config.clone());
    let theme = theme.unwrap_or_default();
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
        js_eval(js_bridge::RELEASE_GROUND_MAP_JS);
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
                if crate::telemetry_dashboard::dashboard_page_visible() {
                    // The watch's fix, or none once it went away (permission
                    // denied): the dot and the distance follow it.
                    let next = js_read_user_latlon_from_window();
                    if *browser_user_gps.peek() != next {
                        browser_user_gps.set(next);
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
                        // Before the position: the map reads the fix's speed and course when the
                        // position reaches it (static/ground_map/07_follow_camera.js).
                        js_eval(&native_device_fix_js(
                            lat,
                            lon,
                            crate::telemetry_dashboard::gps::latest_device_motion(),
                        ));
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
                        // Before the position: the map reads the fix's speed and course when the
                        // position reaches it (static/ground_map/07_follow_camera.js).
                        js_eval(&native_device_fix_js(
                            lat,
                            lon,
                            crate::telemetry_dashboard::gps::latest_device_motion(),
                        ));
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
    let effective_user =
        move || -> Option<(f64, f64)> { crate::geo_position::valid_position(*user_gps.read()) };
    #[cfg(target_arch = "wasm32")]
    let effective_user = move || -> Option<(f64, f64)> {
        crate::geo_position::valid_position(*browser_user_gps.read())
    };
    // The explicitly requested device reading belongs to this map mount only.
    // The normal listener takes over as soon as it has a position.
    let mut foreground_fix = use_signal(|| None::<(f64, f64)>);
    let mut requesting_location = use_signal(|| false);
    let mut request_id = use_signal(|| 0_u64);
    let mut request_failure = use_signal(|| None::<String>);
    let live_position = effective_user();
    let discard_requested = replay || user_location_manual || live_position.is_some();
    use_effect(use_reactive!(|discard_requested| {
        if discard_requested {
            request_id += 1;
            requesting_location.set(false);
            foreground_fix.set(None);
            request_failure.set(None);
        }
    }));
    let effective_user = move || {
        effective_user().or_else(|| {
            (!replay && !user_location_manual)
                .then(|| *foreground_fix.read())
                .flatten()
        })
    };
    let request_location = move |_: MouseEvent| {
        if replay || user_location_manual || *requesting_location.peek() {
            return;
        }
        request_id += 1;
        let generation = *request_id.peek();
        requesting_location.set(true);
        request_failure.set(None);
        spawn(async move {
            let result = super::station_positions_admin::foreground_map_location().await;
            if *request_id.peek() != generation {
                return;
            }
            match result {
                Ok((point, age_ms)) if age_ms < 30_000 => {
                    foreground_fix.set(Some(point));
                    requesting_location.set(false);
                    // Discard the one-shot copy if the normal provider never delivers a fix.
                    let remaining_ms = 30_000 - age_ms;
                    #[cfg(target_arch = "wasm32")]
                    gloo_timers::future::TimeoutFuture::new(remaining_ms as u32).await;
                    #[cfg(not(target_arch = "wasm32"))]
                    tokio::time::sleep(std::time::Duration::from_millis(remaining_ms)).await;
                    if *request_id.peek() == generation {
                        foreground_fix.set(None);
                    }
                    return;
                }
                Ok(_) => {
                    request_failure.set(Some(translate_text("The last device fix is too old.")))
                }
                Err(reason) => request_failure.set(Some(reason)),
            }
            requesting_location.set(false);
        });
    };
    // No fix is no position: no marker, guide line, distance or altitude from it.
    let rocket_fix = move || crate::geo_position::valid_position(*rocket_gps.read());
    let rendered_user_coords = effective_user();
    let distance_text =
        format_distance_label(rocket_fix(), rendered_user_coords, distance_units_metric);
    let rocket_altitude_value = rocket_fix().and_then(|_| {
        sanitize_altitude_m(rocket_altitude_m.as_ref().and_then(|signal| *signal.read()))
    });
    let user_altitude_value =
        sanitize_altitude_m(user_altitude_m.as_ref().and_then(|signal| *signal.read()));
    let rocket_elevation_text = format_elevation(rocket_altitude_value, distance_units_metric);
    let user_elevation_text = format_elevation(user_altitude_value, distance_units_metric);
    let needs_location = !replay && !user_location_manual && rendered_user_coords.is_none();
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
    // Which source the map's viewer position comes from, and whether it has
    // one, for the app's log (the banner above says the same on screen).
    use_effect(move || {
        let available = effective_user().is_some();
        let source = if user_location_manual {
            "manual position"
        } else if cfg!(target_arch = "wasm32") {
            "browser geolocation"
        } else {
            "native GPS"
        };
        crate::telemetry_dashboard::location::location_diag::note_source("map", source, available);
    });

    // --- 3) Update markers whenever rocket/user changes ---
    {
        // Read the location signal inside the effect: a value captured from
        // the first render would never update, so the viewer's own position
        // would not reach the map.
        use_effect(move || {
            let r = rocket_fix();
            let u = effective_user();

            let (r_lat, r_lon) = r.unwrap_or((f64::NAN, f64::NAN));
            let (u_lat, u_lon) = u.unwrap_or((f64::NAN, f64::NAN));

            js_update_markers(r_lat, r_lon, u_lat, u_lon);
        });
        // Their altitudes, for the 3D view only (markers at their real height).
        use_effect(move || {
            #[cfg(target_os = "android")]
            let user_altitude = {
                let _ = effective_user();
                gps_android::latest_gps_altitude_m()
            };
            #[cfg(not(target_os = "android"))]
            let user_altitude =
                sanitize_altitude_m(user_altitude_m.as_ref().and_then(|signal| *signal.read()));
            let user_altitude = user_altitude.filter(|_| !user_location_manual);
            let rocket_altitude = rocket_fix().and_then(|_| {
                sanitize_altitude_m(rocket_altitude_m.as_ref().and_then(|signal| *signal.read()))
            });
            js_eval(&marker_altitudes_js(
                user_altitude,
                user_altitude_reference(),
                rocket_altitude,
            ));
        });
    }

    // The browser compass is magnetic (webkitCompassHeading, absolute orientation); the map's
    // heading cone and compass bearing are true: the map adds this declination (WMM2025 at the
    // viewer, whole tenths of a degree so a walk does not re-send it on every fix).
    let declination_tenths = rendered_user_coords.and_then(|(lat, lon)| {
        super::declination::declination_deg(lat, lon, 0.0, super::declination::current_year())
            .map(|d| (d * 10.0).round() as i64)
    });
    use_effect(use_reactive!(|declination_tenths| {
        if let Some(tenths) = declination_tenths {
            js_eval(&format!(
                "window.__gs26_declination_deg={};",
                tenths as f64 / 10.0
            ));
        }
    }));

    // The scale bar under the plain grid (static/ground_map/16_plain_base.js) in the app's units.
    use_effect(use_reactive!(|distance_units_metric| {
        js_eval(&format!(
            "window.__gs26_distance_metric={distance_units_metric};try{{window.GS26&&window.GS26.setGroundMapDistanceUnits&&window.GS26.setGroundMapDistanceUnits({distance_units_metric});}}catch(e){{}}"
        ));
    }));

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

    let three_d = super::map_3d::view_is_3d();
    let fullscreen = *is_fullscreen.read();
    let overlay = super::floating_notice::MapOverlay {
        mounted: true,
        fullscreen,
    };
    use_effect(use_reactive!(|overlay| {
        if *super::floating_notice::MAP_OVERLAY.peek() != overlay {
            *super::floating_notice::MAP_OVERLAY.write() = overlay;
        }
    }));
    use_drop(|| {
        *super::floating_notice::MAP_OVERLAY.write() = Default::default();
    });
    let layers_shown = *layers_open.read();
    let search_shown = *search_open.read();
    let search = super::recovery_search_view::Summary::read();
    // One sheet at a time: opening one closes the other.
    let toggle_search = move |_: MouseEvent| {
        layers_open.set(false);
        search_open.set(!search_shown);
    };
    let open_search = move |_: MouseEvent| {
        layers_open.set(false);
        search_open.set(true);
    };
    let control_offset = map_control_offset_px(MAP_VIEW_BUTTONS);
    let meta_chip = map_meta_chip(
        if show_header_distance {
            distance_text
        } else {
            None
        },
        &rocket_elevation_text,
        &user_elevation_text,
        rocket_altitude_value,
        user_altitude_value,
        show_header_distance,
        show_header_altitude,
    );
    let show_compass_chip = cfg!(target_os = "ios") && *show_enable_compass.read();
    let no_tiles_text = *no_tiles.read();
    // The card's look is in classes (MAP_CHROME_CSS); the style holds only the theme's colours,
    // the same properties in and out of full screen. Dioxus keeps an inline property the new style
    // string leaves out (so a script's `--gs26-map-max` survives a re-render), so toggling a
    // `position:fixed; inset:0` string left the map fixed over the page after leaving full screen.
    let outer_style = format!(
        "--gs26-map-card-bg:{}; --gs26-map-fullscreen-bg:{}; --gs26-map-card-border:{};",
        theme.tab_shell_background, theme.app_background, theme.border_strong
    );
    let card_class = if fullscreen {
        "gs26-map-card gs26-map-card-fullscreen"
    } else {
        "gs26-map-card"
    };
    let notice_margin = if fullscreen { "0" } else { "0 8px" };

    rsx! {
        style { "{MAP_CHROME_CSS}" }
        style { "{LAYERS_SHEET_CSS}" }
        div {
            id: if fullscreen { "map-card-fullscreen" } else { "map-card" },
            class: "{card_class}",
            "data-map-fullscreen-card": "{fullscreen}",
            style: "{outer_style}",
            if let Some(map_error_text) = visible_map_runtime_error {
                div { style: "margin:{notice_margin}; display:flex; align-items:flex-start; justify-content:space-between; gap:8px; padding:8px 10px; border-radius:10px; border:1px solid {theme.error_border}; background:{theme.error_background}; color:{theme.error_text}; font-size:0.82rem; font-weight:700; line-height:1.2;",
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
            // Feeds only (no rows): station markers and the flight track/terrain for both views.
            super::map_stations::MapStations {}
            super::map_3d::Map3dPanel {}
            if !replay {
                super::igt_view::IgtMapTrack { theme: theme.clone() }
            }
            super::flight_plans_view::PlanMapLegend { theme: theme.clone() }
            if !replay {
                super::los_prediction::LosMapCard { theme: theme.clone(), viewer: rendered_user_coords, metric: distance_units_metric }
            }
            div { class: "gs26-map-stage", role: "region", "aria-label": "{resolved_title}",
                style: "flex:1 1 auto; min-height:0; width:100%; overflow:hidden; position:relative; --gs26-map-ctrl-top:{control_offset}px;",
                {map_canvas(&theme)}
                {super::map_3d::map3d_layer()}
                if needs_location || (!replay && native_compass_warning.is_some()) || meta_chip.is_some() || show_compass_chip || search.chip_text().is_some() || no_tiles_text.is_some() || chips.is_some() {
                    div { class: "gs26-map-chips",
                        if let Some(text) = no_tiles_text {
                            {no_tiles_chip(text, &theme)}
                        }
                        if let Some(text) = meta_chip.clone() {
                            span { class: "gs26-map-chip", "data-map-distance": "", "{text}" }
                        }
                        if !replay && needs_location {
                            super::floating_notice::LocationNotice {
                                label:translate_text("No location"),
                                message:if *requesting_location.read() {Some(translate_text("Waiting for this device…"))} else {request_failure.read().clone()},
                                pending:*requesting_location.read(), on_request:EventHandler::new(request_location)
                            }
                        }
                        if !replay && let Some(message) = native_compass_warning {
                            super::floating_notice::LocationNotice { label:translate_text("No compass"), message }
                        }
                        if show_compass_chip {
                            button { r#type: "button", class: "gs26-map-chip", style: "color:{theme.warning_text}; border-color:{theme.warning_border}; background:{theme.warning_background};",
                                onclick: on_enable_compass,
                                "{translate_text(\"Enable Compass\")}"
                            }
                        }
                        {search_chip(&search, EventHandler::new(open_search))}
                        {chips}
                    }
                }
                {map_view_buttons(three_d, layers_shown, EventHandler::new(move |_| { search_open.set(false); layers_open.set(!layers_shown); }),
                    SearchButton { open: search_shown, summary: search.clone(), on_click: EventHandler::new(toggle_search) },
                    fullscreen, EventHandler::new(on_toggle_fullscreen))}
                if layers_shown {
                    MapLayersSheet { on_close: move |_| layers_open.set(false) }
                }
                // Recovery search: its controls live in this sheet, not in a card above the map.
                super::recovery_search_view::RecoverySearchPanel { theme: theme.clone(), open: search_shown, on_close: move |_| search_open.set(false) }
            }
            {footer}
        }
    }
}

/// The native fix as `window.__gs26_device_fix`, the same object the browser
/// writes from `GeolocationPosition` (map_tab/js_setup.rs), with the speed and
/// course for the map's smoothing (docs/native-map-and-gse.md "Location
/// modes"). `lat`/`lon` are exactly the numbers the map draws (it matches the
/// fix by them); unknown fields are `null`.
#[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
fn native_device_fix_js(
    lat: f64,
    lon: f64,
    motion: Option<crate::telemetry_dashboard::gps::DeviceMotion>,
) -> String {
    let num = |v: Option<f64>| {
        v.filter(|v| v.is_finite())
            .map_or_else(|| "null".to_owned(), |v| format!("{v:?}"))
    };
    let at = motion.map_or_else(|| "Date.now()".to_owned(), |m| m.at_ms.to_string());
    format!(
        "window.__gs26_device_fix={{latitude:{},longitude:{},altitude_m:null,accuracy_m:{},speed_mps:{},course_deg:{},at:{at}}};",
        num(Some(lat)),
        num(Some(lon)),
        num(motion.and_then(|m| m.accuracy_m)),
        num(motion.and_then(|m| m.speed_mps)),
        num(motion.and_then(|m| m.course_deg)),
    )
}

#[cfg(test)]
mod native_device_fix_tests {
    use super::native_device_fix_js;
    use crate::telemetry_dashboard::gps::DeviceMotion;

    #[test]
    fn the_native_fix_carries_exact_coordinates_and_its_motion() {
        let js = native_device_fix_js(
            42.9999829,
            -78.7915133,
            DeviceMotion::from_raw(1.25, 90.0, 4.0, 1_800_000_000_000),
        );
        assert_eq!(
            js,
            "window.__gs26_device_fix={latitude:42.9999829,longitude:-78.7915133,altitude_m:null,accuracy_m:4.0,speed_mps:1.25,course_deg:90.0,at:1800000000000};"
        );
        let none = native_device_fix_js(
            43.0,
            -78.8,
            DeviceMotion::from_raw(f64::NAN, -1.0, f64::NAN, 5),
        );
        assert!(
            none.contains("accuracy_m:null,speed_mps:null,course_deg:null,at:5"),
            "{none}"
        );
        assert!(native_device_fix_js(43.0, -78.8, None).contains("at:Date.now()"));
    }
}

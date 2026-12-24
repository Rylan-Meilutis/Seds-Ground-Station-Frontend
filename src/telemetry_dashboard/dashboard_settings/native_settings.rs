//! The native settings page.
use super::*;

/// Returns the app-shell theme derived from the persisted preset.
///
/// Outside the live dashboard we do not have a backend-provided theme available, so
/// the "backend" preset falls back to the default theme config for shell styling.
pub fn app_shell_theme() -> layout::ThemeConfig {
    APP_THEME_CONFIG.read().clone()
}

#[cfg(not(target_arch = "wasm32"))]
#[component]
pub fn NativeSettingsPage() -> Element {
    // Connect's Settings route is outside TelemetryDashboardInner. Give its
    // pin editor the same persisted card model without requiring a dashboard.
    let cards = use_signal(custom_dashboard::load_cards);
    use_context_provider(|| cards);
    // Leaving this page closes Settings: the next open starts at the root.
    use_drop(settings_navigation::forget_place);
    let distance_units_metric = use_signal(|| {
        persist::get_string(MAP_DISTANCE_UNITS_STORAGE_KEY)
            .map(|v| v == "metric")
            .unwrap_or(false)
    });
    let map_header_distance_visible =
        use_signal(|| persist::get_or(MAP_HEADER_DISTANCE_VISIBLE_STORAGE_KEY, "on") != "off");
    let map_header_altitude_visible =
        use_signal(|| persist::get_or(MAP_HEADER_ALTITUDE_VISIBLE_STORAGE_KEY, "off") != "off");
    let user_location_manual =
        use_signal(|| persist::get_or(USER_LOCATION_SOURCE_STORAGE_KEY, "sensor") == "manual");
    let manual_user_lat = use_signal(|| persist::get_or(USER_MANUAL_LAT_STORAGE_KEY, ""));
    let manual_user_lon = use_signal(|| persist::get_or(USER_MANUAL_LON_STORAGE_KEY, ""));
    let user_heading_manual =
        use_signal(|| persist::get_or(USER_HEADING_SOURCE_STORAGE_KEY, "sensor") == "manual");
    let manual_user_heading = use_signal(|| persist::get_or(USER_MANUAL_HEADING_STORAGE_KEY, ""));
    let theme_preset = use_signal(|| {
        let stored = persist::get_or(THEME_PRESET_STORAGE_KEY, "default");
        if stored == "layout" {
            "backend".to_string()
        } else {
            stored
        }
    });
    let language_code = use_signal(|| persist::get_or(LANGUAGE_STORAGE_KEY, "en"));
    let clock_24h = use_signal(|| persist::get_or(CLOCK_24H_STORAGE_KEY, "off") == "on");
    let network_flow_animation_enabled =
        use_signal(|| persist::get_or(NETWORK_FLOW_ANIMATION_STORAGE_KEY, "on") != "off");
    let remote_alert_acks_enabled =
        use_signal(|| persist::get_or(REMOTE_ALERT_ACKS_ENABLED_STORAGE_KEY, "on") != "off");
    let network_topology_vertical =
        use_signal(|| persist::get_or(NETWORK_TOPOLOGY_VERTICAL_STORAGE_KEY, "off") == "on");
    let state_chart_labels_vertical =
        use_signal(|| persist::get_or(STATE_CHART_LABELS_VERTICAL_STORAGE_KEY, "off") == "on");
    let chart_interpolated_gap_ms = use_signal(|| {
        let stored = persist::get_or(CHART_INTERPOLATED_GAP_MS_STORAGE_KEY, "1200000");
        let parsed = stored.parse::<u64>().ok().unwrap_or(HISTORY_MS as u64);
        if matches!(stored.trim(), "5000" | "15000") {
            HISTORY_MS as u64
        } else {
            parsed.clamp(0, HISTORY_MS as u64)
        }
    });
    let data_filter_overrides = use_signal(HashMap::<String, String>::new);
    let telemetry_retention_ms = use_signal(stored_telemetry_retention_ms);
    let telemetry_view_window_ms = use_signal(stored_telemetry_view_window_ms);
    let data_cache_enabled =
        use_signal(|| persist::get_or(DATA_CACHE_ENABLED_STORAGE_KEY, "on") != "off");
    let map_tile_cache_enabled =
        use_signal(|| persist::get_or(MAP_TILE_CACHE_ENABLED_STORAGE_KEY, "on") != "off");
    let cache_budget_mb = use_signal(stored_cache_budget_mb);
    let map_prefetch_enabled =
        use_signal(|| persist::get_or(MAP_PREFETCH_ENABLED_STORAGE_KEY, "on") != "off");
    let map_prefetch_user_radius_m =
        use_signal(|| stored_prefetch_radius_m(MAP_PREFETCH_USER_RADIUS_STORAGE_KEY));
    let map_prefetch_rocket_radius_m =
        use_signal(|| stored_prefetch_radius_m(MAP_PREFETCH_ROCKET_RADIUS_STORAGE_KEY));
    let calibration_capture_sample_count = use_signal(|| {
        persist::get_or(CALIBRATION_CAPTURE_SAMPLE_COUNT_STORAGE_KEY, "200")
            .parse::<usize>()
            .ok()
            .unwrap_or(200)
            .clamp(1, 5_000)
    });
    let streamer_mode = use_signal(|| persist::get_or(&streamer_mode_key(), "off") == "on");
    let ground_station_view =
        use_signal(|| persist::get_or(&ground_station_view_key(), "off") == "on");

    {
        let streamer_mode = streamer_mode;
        use_effect(move || {
            persist::set_string(
                &streamer_mode_key(),
                if *streamer_mode.read() { "on" } else { "off" },
            );
        });
    }

    {
        let distance_units_metric = distance_units_metric;
        use_effect(move || {
            let value = if *distance_units_metric.read() {
                "metric"
            } else {
                "imperial"
            };
            persist::set_string(MAP_DISTANCE_UNITS_STORAGE_KEY, value);
        });
    }
    {
        let map_header_distance_visible = map_header_distance_visible;
        use_effect(move || {
            persist::set_string(
                MAP_HEADER_DISTANCE_VISIBLE_STORAGE_KEY,
                if *map_header_distance_visible.read() {
                    "on"
                } else {
                    "off"
                },
            );
        });
    }
    {
        let map_header_altitude_visible = map_header_altitude_visible;
        use_effect(move || {
            persist::set_string(
                MAP_HEADER_ALTITUDE_VISIBLE_STORAGE_KEY,
                if *map_header_altitude_visible.read() {
                    "on"
                } else {
                    "off"
                },
            );
        });
    }
    {
        let user_location_manual = user_location_manual;
        use_effect(move || {
            persist::set_string(
                USER_LOCATION_SOURCE_STORAGE_KEY,
                if *user_location_manual.read() {
                    "manual"
                } else {
                    "sensor"
                },
            );
        });
    }
    {
        let manual_user_lat = manual_user_lat;
        use_effect(move || {
            persist::set_string(USER_MANUAL_LAT_STORAGE_KEY, manual_user_lat.read().as_str());
        });
    }
    {
        let manual_user_lon = manual_user_lon;
        use_effect(move || {
            persist::set_string(USER_MANUAL_LON_STORAGE_KEY, manual_user_lon.read().as_str());
        });
    }
    {
        let user_heading_manual = user_heading_manual;
        use_effect(move || {
            persist::set_string(
                USER_HEADING_SOURCE_STORAGE_KEY,
                if *user_heading_manual.read() {
                    "manual"
                } else {
                    "sensor"
                },
            );
        });
    }
    {
        let manual_user_heading = manual_user_heading;
        use_effect(move || {
            persist::set_string(
                USER_MANUAL_HEADING_STORAGE_KEY,
                manual_user_heading.read().as_str(),
            );
        });
    }
    {
        let theme_preset = theme_preset;
        use_effect(move || {
            let value = theme_preset.read().clone();
            persist::set_string(THEME_PRESET_STORAGE_KEY, &value);
        });
    }
    {
        let language_code = language_code;
        use_effect(move || {
            let value = language_code.read().clone();
            *PREFERRED_LANGUAGE.write() = value.clone();
            persist::set_string(LANGUAGE_STORAGE_KEY, &value);
        });
    }
    {
        let clock_24h = clock_24h;
        use_effect(move || {
            let enabled = *clock_24h.read();
            *PREFERRED_CLOCK_24H.write() = enabled;
            persist::set_string(CLOCK_24H_STORAGE_KEY, if enabled { "on" } else { "off" });
        });
    }
    {
        let network_flow_animation_enabled = network_flow_animation_enabled;
        use_effect(move || {
            let value = if *network_flow_animation_enabled.read() {
                "on"
            } else {
                "off"
            };
            persist::set_string(NETWORK_FLOW_ANIMATION_STORAGE_KEY, value);
        });
    }
    {
        let remote_alert_acks_enabled = remote_alert_acks_enabled;
        use_effect(move || {
            let value = if *remote_alert_acks_enabled.read() {
                "on"
            } else {
                "off"
            };
            persist::set_string(REMOTE_ALERT_ACKS_ENABLED_STORAGE_KEY, value);
        });
    }
    {
        let network_topology_vertical = network_topology_vertical;
        use_effect(move || {
            let value = if *network_topology_vertical.read() {
                "on"
            } else {
                "off"
            };
            persist::set_string(NETWORK_TOPOLOGY_VERTICAL_STORAGE_KEY, value);
        });
    }
    {
        let state_chart_labels_vertical = state_chart_labels_vertical;
        use_effect(move || {
            let value = if *state_chart_labels_vertical.read() {
                "on"
            } else {
                "off"
            };
            persist::set_string(STATE_CHART_LABELS_VERTICAL_STORAGE_KEY, value);
        });
    }
    {
        let chart_interpolated_gap_ms = chart_interpolated_gap_ms;
        use_effect(move || {
            let value = (*chart_interpolated_gap_ms.read()).clamp(0, 60_000);
            persist::set_string(CHART_INTERPOLATED_GAP_MS_STORAGE_KEY, &value.to_string());
            data_chart::set_interpolated_gap_threshold_ms(value);
        });
    }
    {
        let telemetry_retention_ms = telemetry_retention_ms;
        let mut telemetry_view_window_ms = telemetry_view_window_ms;
        use_effect(move || {
            let retention_ms = clamp_telemetry_history_ms(*telemetry_retention_ms.read());
            let view_window_ms =
                clamp_telemetry_history_ms(*telemetry_view_window_ms.read()).min(retention_ms);
            if *telemetry_view_window_ms.read() != view_window_ms {
                telemetry_view_window_ms.set(view_window_ms);
            }
            persist::set_string(
                TELEMETRY_RETENTION_MS_STORAGE_KEY,
                &retention_ms.to_string(),
            );
            persist::set_string(
                TELEMETRY_VIEW_WINDOW_MS_STORAGE_KEY,
                &view_window_ms.to_string(),
            );
            apply_telemetry_history_settings(retention_ms, view_window_ms);
        });
    }
    {
        let data_cache_enabled = data_cache_enabled;
        use_effect(move || {
            let enabled = *data_cache_enabled.read();
            persist::set_string(
                DATA_CACHE_ENABLED_STORAGE_KEY,
                if enabled { "on" } else { "off" },
            );
            if !enabled {
                persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
                LAST_TELEMETRY_CACHE_PERSIST_MS.store(0, Ordering::Relaxed);
            }
        });
    }
    {
        let map_tile_cache_enabled = map_tile_cache_enabled;
        use_effect(move || {
            let enabled = *map_tile_cache_enabled.read();
            persist::set_string(
                MAP_TILE_CACHE_ENABLED_STORAGE_KEY,
                if enabled { "on" } else { "off" },
            );
            js_eval(&format!(
                r#"
                (function() {{
                  try {{
                    window.__gs26_tile_cache_enabled = {enabled};
                    window.__gs26_tile_cache_disabled = !{enabled};
                    if (window.localStorage) {{
                      window.localStorage.setItem("gs26_tile_cache_enabled", {enabled} ? "on" : "off");
                    }}
                    const api = window.GS26 || window;
                    if (typeof api.setTileCacheEnabled === "function") {{
                      api.setTileCacheEnabled({enabled});
                    }}
                  }} catch (e) {{
                    console.warn("GS26 tile cache toggle sync failed:", e);
                  }}
                }})();
                "#
            ));
        });
    }
    {
        let cache_budget_mb = cache_budget_mb;
        use_effect(move || {
            let budget_mb = (*cache_budget_mb.read()).clamp(1, 100_000);
            let budget_bytes = cache_budget_bytes_from_mb(budget_mb);
            persist::set_string(CACHE_BUDGET_MB_STORAGE_KEY, &budget_mb.to_string());
            js_eval(&format!(
                r#"
                (function() {{
                  try {{
                    window.__gs26_cache_budget_bytes = {budget_bytes};
                    if (window.localStorage) {{
                      window.localStorage.setItem("gs_cache_budget_mb", "{budget_mb}");
                    }}
                    const api = window.GS26 || window;
                    if (typeof api.setCacheBudgetBytes === "function") {{
                      api.setCacheBudgetBytes({budget_bytes});
                    }}
                  }} catch (e) {{
                    console.warn("GS26 cache budget sync failed:", e);
                  }}
                }})();
                "#
            ));
        });
    }
    {
        let map_prefetch_enabled = map_prefetch_enabled;
        use_effect(move || {
            let enabled = *map_prefetch_enabled.read();
            persist::set_string(
                MAP_PREFETCH_ENABLED_STORAGE_KEY,
                if enabled { "on" } else { "off" },
            );
            js_eval(&format!(
                r#"
                (function() {{
                  try {{
                    window.__gs26_prefetch_enabled = {enabled};
                    if ({enabled}) {{
                      if (typeof window.scheduleHighResTilePrefetch === "function") {{
                        window.scheduleHighResTilePrefetch();
                      }}
                    }} else {{
                      window.__gs26_ground_map_cache_state = {{ key: "", state: "idle", pending: 0, completed: 0, failed: 0, lastStartedAt: 0, lastCompletedAt: 0 }};
                      window.__gs26_ground_map_cache_ready = false;
                    }}
                  }} catch (e) {{
                    console.warn("GS26 prefetch toggle sync failed:", e);
                  }}
                }})();
                "#
            ));
        });
    }
    {
        let map_prefetch_user_radius_m = map_prefetch_user_radius_m;
        let map_prefetch_rocket_radius_m = map_prefetch_rocket_radius_m;
        use_effect(move || {
            let user_radius = clamp_prefetch_radius_m(*map_prefetch_user_radius_m.read());
            let rocket_radius = clamp_prefetch_radius_m(*map_prefetch_rocket_radius_m.read());
            let force = prefetch_radii_changed(user_radius, rocket_radius);
            persist::set_string(
                MAP_PREFETCH_USER_RADIUS_STORAGE_KEY,
                &user_radius.to_string(),
            );
            persist::set_string(
                MAP_PREFETCH_ROCKET_RADIUS_STORAGE_KEY,
                &rocket_radius.to_string(),
            );
            js_eval(&format!(
                r#"
                (function() {{
                  try {{
                    window.__gs26_prefetch_user_radius_m = {user_radius};
                    window.__gs26_prefetch_rocket_radius_m = {rocket_radius};
                    if ({force} && typeof window.scheduleHighResTilePrefetch === "function") {{
                      window.scheduleHighResTilePrefetch({{ force: true }});
                    }}
                  }} catch (e) {{
                    console.warn("GS26 prefetch radius sync failed:", e);
                  }}
                }})();
                "#
            ));
        });
    }
    {
        let calibration_capture_sample_count = calibration_capture_sample_count;
        use_effect(move || {
            let count = (*calibration_capture_sample_count.read()).clamp(1, 5_000);
            persist::set_string(
                CALIBRATION_CAPTURE_SAMPLE_COUNT_STORAGE_KEY,
                &count.to_string(),
            );
        });
    }
    {
        let theme_preset = theme_preset;
        use_effect(move || {
            let theme = localized_theme(
                &layout::ThemeConfig::default(),
                theme_preset.read().as_str(),
            );
            *APP_THEME_CONFIG.write() = theme.clone();
            apply_window_theme(&theme);
        });
    }

    let theme = app_shell_theme();
    let title = localized_copy(
        &language_code.read().clone(),
        "Settings",
        "Ajustes",
        "Parametres",
    );
    let on_reset_app_data = {
        let mut distance_units_metric = distance_units_metric;
        let mut map_header_distance_visible = map_header_distance_visible;
        let mut map_header_altitude_visible = map_header_altitude_visible;
        let mut user_location_manual = user_location_manual;
        let mut manual_user_lat = manual_user_lat;
        let mut manual_user_lon = manual_user_lon;
        let mut user_heading_manual = user_heading_manual;
        let mut manual_user_heading = manual_user_heading;
        let mut theme_preset = theme_preset;
        let mut language_code = language_code;
        let mut clock_24h = clock_24h;
        let mut network_flow_animation_enabled = network_flow_animation_enabled;
        let mut remote_alert_acks_enabled = remote_alert_acks_enabled;
        let mut network_topology_vertical = network_topology_vertical;
        let mut state_chart_labels_vertical = state_chart_labels_vertical;
        let mut chart_interpolated_gap_ms = chart_interpolated_gap_ms;
        let mut telemetry_retention_ms = telemetry_retention_ms;
        let mut telemetry_view_window_ms = telemetry_view_window_ms;
        let mut data_cache_enabled = data_cache_enabled;
        let mut map_tile_cache_enabled = map_tile_cache_enabled;
        let mut cache_budget_mb = cache_budget_mb;
        let mut map_prefetch_enabled = map_prefetch_enabled;
        let mut map_prefetch_user_radius_m = map_prefetch_user_radius_m;
        let mut map_prefetch_rocket_radius_m = map_prefetch_rocket_radius_m;
        let mut calibration_capture_sample_count = calibration_capture_sample_count;
        let mut streamer_mode = streamer_mode;
        move |_| {
            reset_local_app_data();
            distance_units_metric.set(false);
            map_header_distance_visible.set(true);
            map_header_altitude_visible.set(false);
            user_location_manual.set(false);
            manual_user_lat.set(String::new());
            manual_user_lon.set(String::new());
            user_heading_manual.set(false);
            manual_user_heading.set(String::new());
            theme_preset.set("default".to_string());
            language_code.set("en".to_string());
            clock_24h.set(false);
            network_flow_animation_enabled.set(true);
            remote_alert_acks_enabled.set(true);
            network_topology_vertical.set(false);
            state_chart_labels_vertical.set(false);
            chart_interpolated_gap_ms.set(HISTORY_MS as u64);
            telemetry_retention_ms.set(DEFAULT_TELEMETRY_RETENTION_MS);
            telemetry_view_window_ms.set(DEFAULT_TELEMETRY_VIEW_WINDOW_MS);
            data_cache_enabled.set(true);
            map_tile_cache_enabled.set(true);
            cache_budget_mb.set(DEFAULT_CACHE_BUDGET_MB);
            map_prefetch_enabled.set(true);
            map_prefetch_user_radius_m.set(DEFAULT_PREFETCH_RADIUS_M);
            map_prefetch_rocket_radius_m.set(DEFAULT_PREFETCH_RADIUS_M);
            calibration_capture_sample_count.set(200);
            streamer_mode.set(false);
        }
    };

    rsx! {
        SettingsPage {
            station_chooser: Some(rsx! {
                button {
                    r#type: "button", class: "gs-btn gs-btn--ghost",
                    onclick: move |_| { let _ = dioxus_router::navigator().replace(Route::Connect {}); },
                    {translate_text("Change station")}
                }
            }),
            distance_units_metric,
            map_header_distance_visible,
            map_header_altitude_visible,
            user_location_manual,
            manual_user_lat,
            manual_user_lon,
            user_heading_manual,
            manual_user_heading,
            theme_preset,
            language_code,
            clock_24h,
            network_flow_animation_enabled,
            remote_alert_acks_enabled,
            network_topology_vertical,
            state_chart_labels_vertical,
            chart_interpolated_gap_ms,
            data_filter_rows: Vec::new(),
            data_filter_overrides,
            telemetry_retention_ms,
            telemetry_view_window_ms,
            data_cache_enabled,
            map_tile_cache_enabled,
            cache_budget_mb,
            map_prefetch_enabled,
            map_prefetch_user_radius_m,
            map_prefetch_rocket_radius_m,
            calibration_capture_sample_count,
            streamer_mode,
            ground_station_view,
            storage_breakdown: cache_storage_stats_rows(),
            measured_cache_bytes: cache_storage_measured_bytes(),
            theme,
            on_clear_data_cache: move |_| {
                clear_data_caches_and_reseed();
            },
            on_clear_current_data: move |_| {
                clear_current_dashboard_data_without_reseed();
            },
            on_clear_data_and_map_cache: move |_| {
                clear_data_and_map_tile_caches_and_reseed();
            },
            on_clear_all_caches: move |_| {
                clear_all_frontend_caches_and_reseed();
            },
            on_prefetch_map_tiles: move |_| {
                trigger_map_prefetch_now();
            },
            on_reset_app_data,
            title,
            // Close returns to the station chooser this page was opened from.
            on_close: move |_| { let _ = dioxus_router::navigator().push(Route::Connect {}); },
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod native_settings_mount_tests;

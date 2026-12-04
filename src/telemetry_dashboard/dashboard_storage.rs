//! Dashboard storage and cache maintenance.
//!
//! These keys and helpers coordinate browser/native persistence, tile/data cache
//! clearing, and reseed triggers. They are kept together because most callers
//! need to reason about what survives reconnects and explicit data clears.
use super::*;

pub(super) const WARNING_ACK_STORAGE_KEY: &str = "gs_last_warning_ack_ts";

pub(super) const ERROR_ACK_STORAGE_KEY: &str = "gs_last_error_ack_ts";

/// Header badge only: resolved error history this viewer has dismissed.
pub(super) const ERROR_DISMISS_STORAGE_KEY: &str = "gs_error_badge_dismissed_ts";

pub(super) const MAIN_TAB_STORAGE_KEY: &str = "gs_main_tab";

pub(super) const DATA_TAB_STORAGE_KEY: &str = "gs_data_tab";

pub(super) const BASE_URL_STORAGE_KEY: &str = "gs_base_url";

pub(super) const MAP_DISTANCE_UNITS_STORAGE_KEY: &str = "gs_map_distance_units";

pub(super) const MAP_HEADER_DISTANCE_VISIBLE_STORAGE_KEY: &str = "gs_map_header_distance_visible";

pub(super) const MAP_HEADER_ALTITUDE_VISIBLE_STORAGE_KEY: &str = "gs_map_header_altitude_visible";

pub(crate) const MAP_AFTER_LANDING_STORAGE_KEY: &str = "gs_map_after_landing";

pub(super) const LANDING_MAP_SWITCH_STORAGE_KEY: &str = "gs_landing_map_switched_since";

pub(super) const THEME_PRESET_STORAGE_KEY: &str = "gs_theme_preset";

pub(super) const LANGUAGE_STORAGE_KEY: &str = "gs_language";

pub(super) const CLOCK_24H_STORAGE_KEY: &str = "gs_clock_24h";

pub(super) const NETWORK_FLOW_ANIMATION_STORAGE_KEY: &str = "gs_network_flow_animation";

pub(super) const REMOTE_ALERT_ACKS_ENABLED_STORAGE_KEY: &str = "gs_remote_alert_acks_enabled";

pub(super) const NETWORK_TOPOLOGY_VERTICAL_STORAGE_KEY: &str = "gs_network_topology_vertical";

pub(super) const STATE_CHART_LABELS_VERTICAL_STORAGE_KEY: &str = "gs_state_chart_labels_vertical";

pub(super) const CHART_INTERPOLATED_GAP_MS_STORAGE_KEY: &str = "gs_chart_interpolated_gap_ms";

pub(super) const TELEMETRY_RETENTION_MS_STORAGE_KEY: &str = "gs_telemetry_retention_ms";

pub(super) const TELEMETRY_VIEW_WINDOW_MS_STORAGE_KEY: &str = "gs_telemetry_view_window_ms";

pub(super) const DATA_CACHE_ENABLED_STORAGE_KEY: &str = "gs_data_cache_enabled";

pub(super) const MAP_TILE_CACHE_ENABLED_STORAGE_KEY: &str = "gs26_tile_cache_enabled";

pub(super) const CACHE_BUDGET_MB_STORAGE_KEY: &str = "gs_cache_budget_mb";

pub(super) const MAP_PREFETCH_ENABLED_STORAGE_KEY: &str = "gs_map_prefetch_enabled";

pub(super) const MAP_PREFETCH_USER_RADIUS_STORAGE_KEY: &str = "gs_map_prefetch_user_radius_m";

pub(super) const MAP_PREFETCH_ROCKET_RADIUS_STORAGE_KEY: &str = "gs_map_prefetch_rocket_radius_m";

pub(super) const USER_LOCATION_SOURCE_STORAGE_KEY: &str = "gs_user_location_source";

pub(super) const USER_MANUAL_LAT_STORAGE_KEY: &str = "gs_user_manual_lat";

pub(super) const USER_MANUAL_LON_STORAGE_KEY: &str = "gs_user_manual_lon";

pub(super) const USER_HEADING_SOURCE_STORAGE_KEY: &str = "gs_user_heading_source";

pub(super) const USER_MANUAL_HEADING_STORAGE_KEY: &str = "gs_user_manual_heading";

pub(super) const CALIBRATION_CAPTURE_SAMPLE_COUNT_STORAGE_KEY: &str =
    "gs_calibration_capture_sample_count";

pub(super) const LAYOUT_CACHE_KEY_PREFIX: &str = "gs_layout_cache_v10_";

pub(super) const CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX: &str = "gs_calibration_visibility_v1_";

pub(super) const DATA_SUBTAB_STORAGE_KEY_PREFIX: &str = "gs26_active_data_subtab::";

pub(super) const NOTIFICATION_DISMISSED_STORAGE_KEY: &str = "gs_notification_dismissed_ids_v1";

pub(super) const SKIP_TLS_VERIFY_KEY_PREFIX: &str = "gs_skip_tls_verify_";

pub(super) const TELEMETRY_CACHE_STORAGE_KEY: &str = "gs_telemetry_rows_cache_v1";

pub(super) const TELEMETRY_CACHE_MAX_ROWS: usize = 5_000;

pub(super) const TELEMETRY_CACHE_WRITE_INTERVAL_MS: i64 = 2_500;

pub(super) const NOTIFICATION_AUTO_DISMISS_MS: u32 = 5_000;

pub(super) const MAX_ACTIVE_NOTIFICATIONS: usize = 2;

pub(super) const MAX_NOTIFICATION_HISTORY: usize = 500;

pub(super) const MAX_MESSAGE_HISTORY: usize = 2_000;

pub(super) const MAP_MAX_ZOOM_STORAGE_KEY: &str = "gs26_ground_map_max_zoom_v1";

#[cfg(target_arch = "wasm32")]
pub(super) const MAP_TILE_CACHE_USAGE_BYTES_STORAGE_KEY: &str = "gs26_tile_cache_usage_bytes";

#[cfg(not(target_arch = "wasm32"))]
pub(super) const TILE_CACHE_STATS_TTL_MS: i64 = 5_000;

pub(super) const DEFAULT_CACHE_BUDGET_MB: u32 = 500;

pub(super) const DEFAULT_PREFETCH_RADIUS_M: u32 = 1_609;

pub(super) const MIN_PREFETCH_RADIUS_M: u32 = 100;

pub(super) const MAX_PREFETCH_RADIUS_M: u32 = 20_000;

pub(super) fn data_cache_enabled() -> bool {
    persist::get_or(DATA_CACHE_ENABLED_STORAGE_KEY, "on") != "off"
}

pub(super) fn stored_cache_budget_mb() -> u32 {
    persist::get_or(
        CACHE_BUDGET_MB_STORAGE_KEY,
        &DEFAULT_CACHE_BUDGET_MB.to_string(),
    )
    .parse::<u32>()
    .ok()
    .unwrap_or(DEFAULT_CACHE_BUDGET_MB)
    .clamp(1, 100_000)
}

pub(super) fn clamp_telemetry_history_ms(value_ms: u64) -> u64 {
    value_ms.clamp(MIN_TELEMETRY_HISTORY_MS, MAX_TELEMETRY_HISTORY_MS)
}

pub(super) fn stored_telemetry_retention_ms() -> u64 {
    persist::get_or(
        TELEMETRY_RETENTION_MS_STORAGE_KEY,
        &DEFAULT_TELEMETRY_RETENTION_MS.to_string(),
    )
    .parse::<u64>()
    .ok()
    .map(clamp_telemetry_history_ms)
    .unwrap_or(DEFAULT_TELEMETRY_RETENTION_MS)
}

pub(super) fn stored_telemetry_view_window_ms() -> u64 {
    let retention_ms = stored_telemetry_retention_ms();
    persist::get_or(
        TELEMETRY_VIEW_WINDOW_MS_STORAGE_KEY,
        &DEFAULT_TELEMETRY_VIEW_WINDOW_MS.to_string(),
    )
    .parse::<u64>()
    .ok()
    .map(clamp_telemetry_history_ms)
    .unwrap_or(DEFAULT_TELEMETRY_VIEW_WINDOW_MS)
    .min(retention_ms)
}

pub(super) fn cache_budget_bytes_from_mb(mb: u32) -> u64 {
    (mb as u64).saturating_mul(1024 * 1024)
}

pub(super) fn stored_cache_budget_bytes() -> u64 {
    cache_budget_bytes_from_mb(stored_cache_budget_mb())
}

pub(super) fn clamp_prefetch_radius_m(value: u32) -> u32 {
    value.clamp(MIN_PREFETCH_RADIUS_M, MAX_PREFETCH_RADIUS_M)
}

/// The prefetch radii the map was last given, as `user << 32 | rocket`.
pub(super) static APPLIED_PREFETCH_RADII: AtomicU64 = AtomicU64::new(u64::MAX);

/// Records the radii handed to the map. True only when they changed from
/// radii applied before: the operator changed a radius, so the whole radius
/// is downloaded again. Mounting the dashboard or Settings applies the stored
/// radii without starting a download (the automatic pre-cache is bounded).
pub(super) fn prefetch_radii_changed(user_radius_m: u32, rocket_radius_m: u32) -> bool {
    let next = (u64::from(user_radius_m) << 32) | u64::from(rocket_radius_m);
    let previous = APPLIED_PREFETCH_RADII.swap(next, Ordering::AcqRel);
    previous != u64::MAX && previous != next
}

pub(super) fn stored_prefetch_radius_m(key: &str) -> u32 {
    persist::get_or(key, &DEFAULT_PREFETCH_RADIUS_M.to_string())
        .parse::<u32>()
        .ok()
        .map(clamp_prefetch_radius_m)
        .unwrap_or(DEFAULT_PREFETCH_RADIUS_M)
}

pub(super) fn parse_manual_user_coords_strings(lat: &str, lon: &str) -> Option<(f64, f64)> {
    let lat = lat.trim().parse::<f64>().ok()?;
    let lon = lon.trim().parse::<f64>().ok()?;
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some((lat, lon))
}

pub(super) fn parse_manual_heading_string(value: &str) -> Option<f64> {
    let heading = value.trim().parse::<f64>().ok()?;
    if !heading.is_finite() {
        return None;
    }
    Some(heading.rem_euclid(360.0))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn browser_tile_cache_measured_bytes() -> u64 {
    persist::get_or(MAP_TILE_CACHE_USAGE_BYTES_STORAGE_KEY, "0")
        .parse::<u64>()
        .ok()
        .unwrap_or(0)
}

pub(super) fn cache_storage_measured_bytes() -> u64 {
    let telemetry_bytes = persist::byte_len(TELEMETRY_CACHE_STORAGE_KEY) as u64;
    let layout_bytes = persist::byte_len_prefix(LAYOUT_CACHE_KEY_PREFIX) as u64;
    let calibration_layout_bytes =
        persist::byte_len_prefix(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX) as u64;
    let map_metadata_bytes = persist::byte_len(MAP_MAX_ZOOM_STORAGE_KEY) as u64;
    let notification_bytes = persist::byte_len(NOTIFICATION_DISMISSED_STORAGE_KEY) as u64;
    let preference_bytes = [
        WARNING_ACK_STORAGE_KEY,
        ERROR_ACK_STORAGE_KEY,
        ERROR_DISMISS_STORAGE_KEY,
        MAIN_TAB_STORAGE_KEY,
        DATA_TAB_STORAGE_KEY,
        BASE_URL_STORAGE_KEY,
        MAP_DISTANCE_UNITS_STORAGE_KEY,
        THEME_PRESET_STORAGE_KEY,
        LANGUAGE_STORAGE_KEY,
        NETWORK_FLOW_ANIMATION_STORAGE_KEY,
        REMOTE_ALERT_ACKS_ENABLED_STORAGE_KEY,
        NETWORK_TOPOLOGY_VERTICAL_STORAGE_KEY,
        STATE_CHART_LABELS_VERTICAL_STORAGE_KEY,
        DATA_CACHE_ENABLED_STORAGE_KEY,
        MAP_TILE_CACHE_ENABLED_STORAGE_KEY,
        MAP_PREFETCH_ENABLED_STORAGE_KEY,
        MAP_PREFETCH_USER_RADIUS_STORAGE_KEY,
        MAP_PREFETCH_ROCKET_RADIUS_STORAGE_KEY,
        USER_LOCATION_SOURCE_STORAGE_KEY,
        USER_MANUAL_LAT_STORAGE_KEY,
        USER_MANUAL_LON_STORAGE_KEY,
        USER_HEADING_SOURCE_STORAGE_KEY,
        USER_MANUAL_HEADING_STORAGE_KEY,
        CALIBRATION_CAPTURE_SAMPLE_COUNT_STORAGE_KEY,
    ]
    .iter()
    .map(|key| persist::byte_len(key) as u64)
    .sum::<u64>();
    #[cfg(not(target_arch = "wasm32"))]
    let tile_bytes = native_tile_cache_stats().0;
    #[cfg(target_arch = "wasm32")]
    let tile_bytes = browser_tile_cache_measured_bytes();

    telemetry_bytes
        .saturating_add(layout_bytes)
        .saturating_add(calibration_layout_bytes)
        .saturating_add(map_metadata_bytes)
        .saturating_add(notification_bytes)
        .saturating_add(preference_bytes)
        .saturating_add(tile_bytes)
}

pub(super) fn cache_storage_stats_rows() -> Vec<(String, String)> {
    let telemetry_bytes = persist::byte_len(TELEMETRY_CACHE_STORAGE_KEY) as u64;
    let layout_bytes = persist::byte_len_prefix(LAYOUT_CACHE_KEY_PREFIX) as u64;
    let calibration_layout_bytes =
        persist::byte_len_prefix(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX) as u64;
    let map_metadata_bytes = persist::byte_len(MAP_MAX_ZOOM_STORAGE_KEY) as u64;
    let notification_bytes = persist::byte_len(NOTIFICATION_DISMISSED_STORAGE_KEY) as u64;
    let preference_bytes = [
        WARNING_ACK_STORAGE_KEY,
        ERROR_ACK_STORAGE_KEY,
        ERROR_DISMISS_STORAGE_KEY,
        MAIN_TAB_STORAGE_KEY,
        DATA_TAB_STORAGE_KEY,
        BASE_URL_STORAGE_KEY,
        MAP_DISTANCE_UNITS_STORAGE_KEY,
        THEME_PRESET_STORAGE_KEY,
        LANGUAGE_STORAGE_KEY,
        NETWORK_FLOW_ANIMATION_STORAGE_KEY,
        REMOTE_ALERT_ACKS_ENABLED_STORAGE_KEY,
        NETWORK_TOPOLOGY_VERTICAL_STORAGE_KEY,
        STATE_CHART_LABELS_VERTICAL_STORAGE_KEY,
        DATA_CACHE_ENABLED_STORAGE_KEY,
        MAP_TILE_CACHE_ENABLED_STORAGE_KEY,
        CACHE_BUDGET_MB_STORAGE_KEY,
        MAP_PREFETCH_ENABLED_STORAGE_KEY,
        MAP_PREFETCH_USER_RADIUS_STORAGE_KEY,
        MAP_PREFETCH_ROCKET_RADIUS_STORAGE_KEY,
        USER_LOCATION_SOURCE_STORAGE_KEY,
        USER_MANUAL_LAT_STORAGE_KEY,
        USER_MANUAL_LON_STORAGE_KEY,
        USER_HEADING_SOURCE_STORAGE_KEY,
        USER_MANUAL_HEADING_STORAGE_KEY,
        CALIBRATION_CAPTURE_SAMPLE_COUNT_STORAGE_KEY,
    ]
    .iter()
    .map(|key| persist::byte_len(key) as u64)
    .sum::<u64>();
    #[cfg(not(target_arch = "wasm32"))]
    let (tile_bytes, tile_files) = native_tile_cache_stats();
    #[cfg(target_arch = "wasm32")]
    let (tile_bytes, tile_files) = (browser_tile_cache_measured_bytes(), 0u64);

    let total = telemetry_bytes
        .saturating_add(layout_bytes)
        .saturating_add(calibration_layout_bytes)
        .saturating_add(map_metadata_bytes)
        .saturating_add(notification_bytes)
        .saturating_add(preference_bytes)
        .saturating_add(tile_bytes);
    vec![
        (
            "Telemetry data cache".to_string(),
            human_bytes_u64(telemetry_bytes),
        ),
        ("Layout cache".to_string(), human_bytes_u64(layout_bytes)),
        (
            "Calibration tab cache".to_string(),
            human_bytes_u64(calibration_layout_bytes),
        ),
        (
            "Notification cache".to_string(),
            human_bytes_u64(notification_bytes),
        ),
        (
            "Settings cache".to_string(),
            human_bytes_u64(preference_bytes),
        ),
        (
            "Map metadata cache".to_string(),
            human_bytes_u64(map_metadata_bytes),
        ),
        (
            "Map tile cache".to_string(),
            if tile_files > 0 {
                format!("{} / {} files", human_bytes_u64(tile_bytes), tile_files)
            } else {
                human_bytes_u64(tile_bytes)
            },
        ),
        ("Measured total".to_string(), human_bytes_u64(total)),
    ]
}

pub(super) fn human_bytes_u64(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.2} {}", units[unit])
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn native_tile_cache_stats() -> (u64, u64) {
    static TILE_CACHE_STATS_CACHE: Lazy<Mutex<(i64, u64, u64)>> =
        Lazy::new(|| Mutex::new((0, 0, 0)));

    let now = current_wallclock_ms();
    if let Ok(cache) = TILE_CACHE_STATS_CACHE.lock() {
        let (last_ms, bytes, files) = *cache;
        if now.saturating_sub(last_ms) < TILE_CACHE_STATS_TTL_MS {
            return (bytes, files);
        }
    }

    fn walk(path: &std::path::Path) -> (u64, u64) {
        let Ok(entries) = std::fs::read_dir(path) else {
            return (0, 0);
        };
        let mut bytes = 0u64;
        let mut files = 0u64;
        for entry in entries.flatten() {
            let entry_path = entry.path();
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                let (child_bytes, child_files) = walk(&entry_path);
                bytes = bytes.saturating_add(child_bytes);
                files = files.saturating_add(child_files);
            } else if metadata.is_file() {
                bytes = bytes.saturating_add(metadata.len());
                files = files.saturating_add(1);
            }
        }
        (bytes, files)
    }

    let (bytes, files) = walk(&crate::native_storage::tile_cache_root());
    if let Ok(mut cache) = TILE_CACHE_STATS_CACHE.lock() {
        *cache = (now, bytes, files);
    }
    (bytes, files)
}

pub(super) fn clear_cached_layout_configs() {
    persist::remove_prefix(LAYOUT_CACHE_KEY_PREFIX);
    persist::remove_prefix(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX);
    persist::remove_prefix(DATA_SUBTAB_STORAGE_KEY_PREFIX);
    persist::_remove(MAP_MAX_ZOOM_STORAGE_KEY);
}

pub(super) fn clear_browser_tile_and_data_caches() {
    js_eval(
        r#"
        (async function() {
          try {
            if (typeof window !== "undefined" && window.__gs26ChartCanvasCache && typeof window.__gs26ChartCanvasCache.clear === "function") {
              window.__gs26ChartCanvasCache.clear();
            }
            if (typeof window !== "undefined") {
              window.__gs26_ground_map_cache_state = { key: "", state: "idle", pending: 0, completed: 0, failed: 0, lastStartedAt: 0, lastCompletedAt: 0 };
              window.__gs26_ground_map_cache_ready = false;
              window.__gs26_ground_map_max_zoom_json = "";
              window.__gs26_tile_cache_usage_bytes = 0;
              if (window.localStorage) {
                window.localStorage.removeItem("gs26_ground_map_max_zoom_v1");
                window.localStorage.removeItem("gs26_tile_cache_usage_bytes");
              }
              // The 3D map's tiles and imagery levels in memory (map-3d.js).
              if (typeof window.gs26ClearMap3dCaches === "function") {
                window.gs26ClearMap3dCaches();
              }
              if (typeof window.clearGroundMapTileCaches === "function") {
                await window.clearGroundMapTileCaches();
              } else if (window.GS26 && typeof window.GS26.clearGroundMapTileCaches === "function") {
                await window.GS26.clearGroundMapTileCaches();
              }
            }
            if (typeof caches !== "undefined" && typeof caches.keys === "function") {
              const keys = await caches.keys();
              await Promise.all(
                keys
                  .filter((key) => key.startsWith("gs26-tiles-v1:") || key.startsWith("gs26-tiles-v2:"))
                  .map((key) => caches.delete(key))
              );
            }
          } catch (e) {
            console.warn("GS26 cache clear failed:", e);
          }
        })();
        "#,
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn clear_native_tile_cache() {
    let _ = std::fs::remove_dir_all(crate::native_storage::tile_cache_root());
    let _ = std::fs::remove_dir_all(crate::native_storage::legacy_tile_cache_root());
}

pub(super) fn clear_frontend_data_caches() {
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.dashboard_history = Default::default();
    }
    charts_cache_clear_active();
    clear_telemetry_runtime_buffers();
    clear_visible_telemetry_history_without_bridge();
    if let Ok(mut q) = PENDING_WS_OPEN_EVENTS.lock() {
        q.clear();
    }
    if let Ok(mut q) = PENDING_WS_MESSAGE_EVENTS.lock() {
        q.clear();
    }
    if let Ok(mut pending) = HIDDEN_PENDING_WS_STATE.lock() {
        *pending = HiddenPendingWsState::default();
    }
    LAST_WS_ACTIVITY_MONO_MS.store(0, Ordering::Relaxed);
    LAST_TOPOLOGY_ACTIVITY_MONO_MS.store(0, Ordering::Relaxed);
    bump_frontend_data_clear_epoch();
    #[cfg(not(target_arch = "wasm32"))]
    {
        reset_frontend_network_metrics_state();
    }
}

pub(super) fn clear_map_tile_caches() {
    #[cfg(test)]
    let _terrain = crate::telemetry_dashboard::map::terrain_cache::shared_test_guard();
    clear_browser_tile_and_data_caches();
    // The 3D map's heightmap and buildings replies kept in memory.
    crate::telemetry_dashboard::map::terrain_cache::clear_memory();
    #[cfg(not(target_arch = "wasm32"))]
    {
        clear_native_tile_cache();
    }
}

pub(super) fn clear_frontend_caches() {
    clear_frontend_data_caches();
    clear_map_tile_caches();
    clear_cached_layout_configs();
}

pub(super) fn trigger_map_prefetch_now() {
    js_eval(
        r#"
        (function() {
          try {
            if (typeof window.prefetchGroundMapTiles === "function") {
              window.prefetchGroundMapTiles();
            } else if (typeof window.scheduleHighResTilePrefetch === "function") {
              window.scheduleHighResTilePrefetch({ force: true });
            }
          } catch (e) {
            console.warn("GS26 prefetch trigger failed:", e);
          }
        })();
        "#,
    );
}

pub(super) fn clear_data_caches_and_reseed() {
    clear_frontend_data_caches();
    set_reseed_status_running();
    charts_cache_request_refit();
    reconnect_and_reload_ui();
}

pub(super) fn graph_history_key() -> String {
    format!(
        "graph_history_floor_v1:{}",
        normalize_base_url(UrlConfig::base_http())
    )
}

pub(super) fn load_graph_history_floor() {
    let floor = persist::get_string(&graph_history_key())
        .and_then(|s| serde_json::from_str::<(i64, i64)>(&s).ok())
        .unwrap_or((0, 0));
    GRAPH_SERVER_FLOOR_MS.store(floor.0, Ordering::Relaxed);
    GRAPH_CLIENT_FLOOR_MS.store(floor.1, Ordering::Relaxed);
}

pub(super) fn graph_row_allowed(timestamp_ms: i64) -> bool {
    let floor = GRAPH_SERVER_FLOOR_MS.load(Ordering::Relaxed);
    floor == 0 || timestamp_ms > floor
}

pub(super) fn clear_current_dashboard_data_without_reseed() {
    let client_now = current_wallclock_ms();
    let server_now = client_now.saturating_sub(GRAPH_CLOCK_OFFSET_MS.load(Ordering::Relaxed));
    GRAPH_SERVER_FLOOR_MS.store(server_now, Ordering::Relaxed);
    GRAPH_CLIENT_FLOOR_MS.store(client_now, Ordering::Relaxed);
    persist::set_string(
        &graph_history_key(),
        &serde_json::to_string(&(server_now, client_now)).unwrap(),
    );
    GRAPH_HISTORY_GENERATION.fetch_add(1, Ordering::Relaxed);
    charts_cache_cancel_reseed_build();
    persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
    clear_frontend_data_caches();
    set_reseed_status(0, None);
    charts_cache_request_refit();
}

pub(super) fn clear_data_and_map_tile_caches_and_reseed() {
    clear_frontend_data_caches();
    clear_map_tile_caches();
    set_reseed_status_running();
    charts_cache_request_refit();
    reconnect_and_reload_ui();
}

pub(super) fn clear_all_frontend_caches_and_reseed() {
    clear_frontend_caches();
    set_reseed_status_running();
    charts_cache_request_refit();
    reconnect_and_reload_ui();
}

pub(super) fn reset_local_app_data() {
    clear_frontend_caches();
    auth::clear_all_stored_sessions();
    persist::clear_all();
    *PREFERRED_LANGUAGE.write() = "en".to_string();
    *APP_THEME_CONFIG.write() = localized_theme(&layout::ThemeConfig::default(), "default");
    #[cfg(target_arch = "wasm32")]
    {
        js_eval(
            r#"
            (async function() {
              try {
                if (typeof sessionStorage !== "undefined") {
                  sessionStorage.clear();
                }
              } catch (e) {
                console.warn("GS26 sessionStorage clear failed:", e);
              }
            })();
            "#,
        );
    }
}

// When this number changes, we tear down and rebuild the websocket connection.

// Only display state uses this epoch. Saved telemetry and source timestamps are untouched.
pub(super) fn display_clock_moved_back(previous_ms: i64, now_ms: i64, clear_floor_ms: i64) -> bool {
    (previous_ms > 0 && previous_ms.saturating_sub(now_ms) > 1000)
        || clear_floor_ms.saturating_sub(now_ms) > 1000
}

pub(super) fn observe_display_wall_clock(now_ms: i64) {
    let previous_ms = LAST_DISPLAY_WALL_MS.swap(now_ms, Ordering::Relaxed);
    if display_clock_moved_back(
        previous_ms,
        now_ms,
        GRAPH_CLIENT_FLOOR_MS.load(Ordering::Relaxed),
    ) {
        // Invalidate a previous clear cutoff before checking the incoming row.
        GRAPH_SERVER_FLOOR_MS.store(0, Ordering::Relaxed);
        GRAPH_CLIENT_FLOOR_MS.store(0, Ordering::Relaxed);
        DISPLAY_CLOCK_RESET_PENDING.store(true, Ordering::Relaxed);
    }
}

pub(super) fn apply_pending_display_clock_reset() {
    if !DISPLAY_CLOCK_RESET_PENDING.swap(false, Ordering::Relaxed) {
        return;
    }
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.dashboard_history.reset_display_epoch();
    }
    persist::_remove(&graph_history_key());
    GRAPH_HISTORY_GENERATION.fetch_add(1, Ordering::Relaxed);
    charts_cache_cancel_reseed_build();
    // Keep rows just received in the new epoch. Do not clear queued control events.
    let now_ms = current_wallclock_ms();
    if let Ok(mut queue) = TELEMETRY_QUEUE.lock() {
        queue.retain(|row| row.received_timestamp_ms <= now_ms.saturating_add(1000));
    }
    clear_visible_telemetry_history_without_bridge();
    bump_frontend_data_clear_epoch();
    charts_cache_request_refit();
}

#[cfg(test)]
mod display_clock_tests {
    use super::display_clock_moved_back;
    #[test]
    fn backward_clock_invalidates_display_epoch_and_future_clear_floor_only() {
        assert!(display_clock_moved_back(100_000, 90_000, 0));
        assert!(display_clock_moved_back(0, 90_000, 100_000));
        assert!(!display_clock_moved_back(100_000, 99_500, 0));
        assert!(!display_clock_moved_back(90_000, 100_000, 80_000));
    }
}

#[cfg(test)]
mod prefetch_radii_tests {
    use super::prefetch_radii_changed;

    #[test]
    fn only_an_operator_change_restarts_the_full_download() {
        assert!(
            !prefetch_radii_changed(1609, 1609),
            "first mount applies the stored radii"
        );
        assert!(
            !prefetch_radii_changed(1609, 1609),
            "Settings mounting with the same radii"
        );
        assert!(prefetch_radii_changed(3000, 1609), "a changed user radius");
        assert!(!prefetch_radii_changed(3000, 1609));
        assert!(prefetch_radii_changed(3000, 500), "a changed rocket radius");
    }
}

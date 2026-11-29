//! Map configuration, markers and window reads through the JS runtime.
use super::*;

/* ================================================================================================
 * JS bridge helpers (no wasm-bindgen imports)
 * ============================================================================================== */

pub(super) struct MapJsConfig {
    pub(super) tiles: String,
    pub(super) max_native_zoom: String,
    pub(super) max_display_zoom: String,
    pub(super) center_lat: String,
    pub(super) center_lon: String,
    pub(super) zoom: String,
    pub(super) tracked_asset_label: String,
}

pub(super) fn map_js_config(tiles: &str, config: &MapConfig) -> MapJsConfig {
    MapJsConfig {
        tiles: serde_json::to_string(tiles).unwrap_or_else(|_| "\"\"".to_string()),
        max_native_zoom: config.max_native_zoom.to_string(),
        max_display_zoom: config.max_display_zoom.to_string(),
        center_lat: config.default_center_lat.to_string(),
        center_lon: config.default_center_lon.to_string(),
        zoom: config.default_zoom.to_string(),
        tracked_asset_label: serde_json::to_string(&config.tracked_asset_label)
            .unwrap_or_else(|_| "\"Tracked Asset\"".to_string()),
    }
}

pub(super) fn apply_map_js_config(script: &str, cfg: &MapJsConfig) -> String {
    script
        .replace("__TILES__", &cfg.tiles)
        .replace("__MAX_NATIVE_ZOOM__", &cfg.max_native_zoom)
        .replace("__MAX_DISPLAY_ZOOM__", &cfg.max_display_zoom)
        .replace("__CENTER_LAT__", &cfg.center_lat)
        .replace("__CENTER_LON__", &cfg.center_lon)
        .replace("__DEFAULT_ZOOM__", &cfg.zoom)
        .replace("__TRACKED_ASSET_TITLE__", &cfg.tracked_asset_label)
}

pub(crate) fn js_update_markers(r_lat: f64, r_lon: f64, u_lat: f64, u_lon: f64) {
    // Always cache the most recent values so the JS side can apply them later.
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            window.__gs26_pending_r_lat = {r_lat};
            window.__gs26_pending_r_lon = {r_lon};
            window.__gs26_pending_u_lat = {u_lat};
            window.__gs26_pending_u_lon = {u_lon};
            if (Number.isFinite(window.__gs26_pending_r_lat) && Number.isFinite(window.__gs26_pending_r_lon)) {{
              window.__gs26_rocket_lat = window.__gs26_pending_r_lat;
              window.__gs26_rocket_lon = window.__gs26_pending_r_lon;
            }}
            if (Number.isFinite(window.__gs26_pending_u_lat) && Number.isFinite(window.__gs26_pending_u_lon)) {{
              window.__gs26_user_lat = window.__gs26_pending_u_lat;
              window.__gs26_user_lon = window.__gs26_pending_u_lon;
            }}
            // The 3D map places the viewer and the rocket from these.
            window.dispatchEvent(new CustomEvent("gs26-map-markers"));
          }} catch (e) {{}}
        }})();
        "#,
        r_lat = r_lat,
        r_lon = r_lon,
        u_lat = u_lat,
        u_lon = u_lon,
    ));

    if !can_dispatch_map_markers() {
        return;
    }

    js_eval(
        r#"
        (function() {
          try {
            if (typeof window.updateGroundMapMarkers === "function") {
              window.updateGroundMapMarkers(
                window.__gs26_pending_r_lat,
                window.__gs26_pending_r_lon,
                window.__gs26_pending_u_lat,
                window.__gs26_pending_u_lon
              );
            }
          } catch (e) {
            console.warn("updateGroundMapMarkers threw:", e);
          }
        })();
        "#,
    );
}

pub(super) fn js_set_ground_map_runtime_active(active: bool) {
    let active_js = if active { "true" } else { "false" };
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            if (typeof window.setGroundMapRuntimeActive === "function") {{
              window.setGroundMapRuntimeActive({active_js});
            }} else {{
              window.__gs26_ground_map_runtime_active = {active_js};
            }}
          }} catch (e) {{
            console.warn("setGroundMapRuntimeActive threw:", e);
          }}
        }})();
        "#,
    ));
}

#[cfg(any(target_os = "ios", target_os = "android"))]
pub(super) fn js_set_user_heading(deg: f64) {
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            if (typeof window.setGroundMapUserHeading === "function") {{
              window.setGroundMapUserHeading({deg});
            }}
          }} catch (e) {{
            console.warn("setGroundMapUserHeading threw:", e);
          }}
        }})();
        "#,
        deg = deg
    ));
}

#[cfg(target_arch = "wasm32")]
pub(super) fn js_read_user_latlon_from_window() -> Option<(f64, f64)> {
    let lat = js_read_window_f64("__gs26_user_lat")?;
    let lon = js_read_window_f64("__gs26_user_lon")?;
    Some((lat, lon))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn read_window_string_native(key: &str) -> Option<String> {
    let eval = document::eval(&format!(
        r#"
        (function() {{
          try {{
            return String(window[{key:?}] ?? "");
          }} catch (e) {{
            return "";
          }}
        }})()
        "#,
        key = key
    ));
    eval.join::<String>()
        .await
        .ok()
        .filter(|value| !value.is_empty())
}

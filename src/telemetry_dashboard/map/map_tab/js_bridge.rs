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

/// The viewer's and the rocket's altitudes for the 3D map (metres; None:
/// none known), with the viewer's datum (`mean_sea_level`, `ellipsoid` or
/// `unknown`; station_ui/rendering/three/terrain.js converts). The 2D map
/// has no use for them, so only the 3D view hears about the change.
pub(crate) fn marker_altitudes_js(
    user: Option<f64>,
    user_reference: &str,
    rocket: Option<f64>,
) -> String {
    let num = |v: Option<f64>| {
        v.filter(|v| v.is_finite())
            .map(|v| format!("{v}"))
            .unwrap_or_else(|| "null".into())
    };
    let user_reference = serde_json::to_string(user_reference).unwrap_or_else(|_| "null".into());
    format!(
        "(function(){{try{{window.__gs26_user_alt={};window.__gs26_user_alt_ref={user_reference};window.__gs26_rocket_alt={};window.__gs26_rocket_alt_ref='unknown';window.dispatchEvent(new CustomEvent('gs26-map-markers'));}}catch(e){{}}}})();",
        num(user),
        num(rocket)
    )
}

/// The datum of this device's own altitude: CoreLocation reports mean sea
/// level; Android and the browser's Geolocation API the WGS84 ellipsoid;
/// GeoClue (from NMEA GGA) mean sea level; Windows does not say.
pub(crate) const fn user_altitude_reference() -> &'static str {
    if cfg!(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "linux"
    )) && !cfg!(target_arch = "wasm32")
    {
        "mean_sea_level"
    } else if cfg!(any(target_os = "android", target_arch = "wasm32")) {
        "ellipsoid"
    } else {
        "unknown"
    }
}

/// Whether Rust owns the viewer's window position (`__gs26_user_lat/lon`, which the 3D view reads):
/// on native builds the app's own location source feeds it only through here; on the web the
/// browser's geolocation watch writes it (js_setup.rs) and Rust only reads it back.
const RUST_OWNS_USER_WINDOW: bool = !cfg!(target_arch = "wasm32");

/// The script that hands the markers to the window. No viewer fix clears the viewer's window
/// position where Rust owns it, so the 3D view drops the dot together with the 2D map and the
/// "User location unavailable" banner (docs/native-map-and-gse.md "No fix, no dot").
pub(super) fn markers_js(
    r_lat: f64,
    r_lon: f64,
    u_lat: f64,
    u_lon: f64,
    owns_user: bool,
) -> String {
    let fmt = |v: f64| {
        if v.is_finite() {
            v.to_string()
        } else {
            "NaN".to_string()
        }
    };
    let clear_user = if owns_user {
        "else { try { delete window.__gs26_user_lat; delete window.__gs26_user_lon; } catch (e) { window.__gs26_user_lat = NaN; window.__gs26_user_lon = NaN; } }"
    } else {
        ""
    };
    format!(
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
            }} {clear_user}
            // The 3D map places the viewer and the rocket from these.
            window.dispatchEvent(new CustomEvent("gs26-map-markers"));
          }} catch (e) {{}}
        }})();
        "#,
        r_lat = fmt(r_lat),
        r_lon = fmt(r_lon),
        u_lat = fmt(u_lat),
        u_lon = fmt(u_lon),
    )
}

pub(crate) fn js_update_markers(r_lat: f64, r_lon: f64, u_lat: f64, u_lon: f64) {
    // Always cache the most recent values so the JS side can apply them later.
    js_eval(&markers_js(
        r_lat,
        r_lon,
        u_lat,
        u_lon,
        RUST_OWNS_USER_WINDOW,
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

/// Leaving the map tab: the 2D map is removed once its container has left the page (after the
/// DOM update, so a map tab remounted in place keeps its map). docs/hidden-page.md, "Leaving the map".
pub(super) const RELEASE_GROUND_MAP_JS: &str = "(function(){setTimeout(function(){try{if(typeof window.releaseDetachedGroundMap===\"function\")window.releaseDetachedGroundMap();}catch(e){console.warn(\"releaseDetachedGroundMap threw:\",e);}},0);})();";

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
    crate::geo_position::valid_position(Some((lat, lon)))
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

#[cfg(test)]
mod marker_altitude_tests {
    use super::*;

    #[test]
    fn altitudes_reach_the_3d_view_with_their_datum() {
        let js = marker_altitudes_js(Some(212.5), "ellipsoid", None);
        assert!(
            js.contains("__gs26_user_alt=212.5")
                && js.contains("__gs26_user_alt_ref=\"ellipsoid\"")
        );
        assert!(js.contains("__gs26_rocket_alt=null") && js.contains("gs26-map-markers"));
        assert!(
            marker_altitudes_js(Some(f64::NAN), "unknown", Some(300.0))
                .contains("__gs26_user_alt=null;")
        );
        assert!(["mean_sea_level", "ellipsoid", "unknown"].contains(&user_altitude_reference()));
    }

    #[test]
    fn no_viewer_fix_clears_the_window_position_the_3d_view_reads() {
        let lost = markers_js(43.0, -78.8, f64::NAN, f64::NAN, true);
        assert!(lost.contains("__gs26_pending_u_lat = NaN;"));
        assert!(lost.contains("delete window.__gs26_user_lat; delete window.__gs26_user_lon;"));
        assert!(lost.contains("gs26-map-markers"));
        // A fix sets it; the web leaves it to the browser watch that owns it.
        let fix = markers_js(43.0, -78.8, 42.99, -78.79, true);
        assert!(fix.contains("__gs26_pending_u_lat = 42.99;"));
        assert!(
            !markers_js(43.0, -78.8, f64::NAN, f64::NAN, false)
                .contains("delete window.__gs26_user_lat")
        );
        assert_eq!(RUST_OWNS_USER_WINDOW, !cfg!(target_arch = "wasm32"));
    }
}

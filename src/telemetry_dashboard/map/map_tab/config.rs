//! Map config, its cache and compass/window reads.
use super::*;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(super) struct MapConfig {
    pub(super) max_native_zoom: u32,
    #[serde(default = "default_max_display_zoom")]
    pub(super) max_display_zoom: u32,
    #[serde(default = "default_map_center_lat")]
    pub(super) default_center_lat: f64,
    #[serde(default = "default_map_center_lon")]
    pub(super) default_center_lon: f64,
    #[serde(default = "default_map_zoom")]
    pub(super) default_zoom: f64,
    #[serde(default = "default_map_title")]
    pub(super) map_title: String,
    #[serde(default = "default_tracked_asset_label")]
    pub(super) tracked_asset_label: String,
}

impl Default for MapConfig {
    fn default() -> Self {
        Self {
            max_native_zoom: DEFAULT_MAX_NATIVE_ZOOM,
            max_display_zoom: default_max_display_zoom(),
            default_center_lat: default_map_center_lat(),
            default_center_lon: default_map_center_lon(),
            default_zoom: default_map_zoom(),
            map_title: default_map_title(),
            tracked_asset_label: default_tracked_asset_label(),
        }
    }
}

impl MapConfig {
    pub(super) fn sanitized(mut self) -> Self {
        self.max_native_zoom = self.max_native_zoom.max(1);
        self.max_display_zoom = self
            .max_display_zoom
            .max(self.max_native_zoom.saturating_add(1));
        if !self.default_center_lat.is_finite() {
            self.default_center_lat = default_map_center_lat();
        }
        if !self.default_center_lon.is_finite() {
            self.default_center_lon = default_map_center_lon();
        }
        if !self.default_zoom.is_finite() || self.default_zoom < 0.0 {
            self.default_zoom = default_map_zoom();
        }
        if self.map_title.trim().is_empty() {
            self.map_title = default_map_title();
        }
        if self.tracked_asset_label.trim().is_empty() {
            self.tracked_asset_label = default_tracked_asset_label();
        }
        self
    }
}

pub(super) fn default_max_display_zoom() -> u32 {
    DEFAULT_MAX_NATIVE_ZOOM.saturating_add(1)
}

pub(super) fn default_map_center_lat() -> f64 {
    DEFAULT_MAP_CENTER_LAT
}

pub(super) fn default_map_center_lon() -> f64 {
    DEFAULT_MAP_CENTER_LON
}

pub(super) fn default_map_zoom() -> f64 {
    DEFAULT_MAP_ZOOM
}

pub(super) fn default_map_title() -> String {
    DEFAULT_MAP_TITLE.to_string()
}

pub(super) fn default_tracked_asset_label() -> String {
    DEFAULT_TRACKED_ASSET_LABEL.to_string()
}

pub(super) fn load_cached_map_config() -> Option<MapConfig> {
    let raw = persist::get_string(MAP_CONFIG_CACHE_STORAGE_KEY)?;
    serde_json::from_str::<MapConfig>(&raw)
        .ok()
        .map(MapConfig::sanitized)
}

pub(super) fn store_cached_map_config(config: &MapConfig) {
    if let Ok(raw) = serde_json::to_string(config) {
        persist::set_string(MAP_CONFIG_CACHE_STORAGE_KEY, &raw);
    }
}

#[cfg(target_os = "ios")]
pub(super) fn js_is_compass_denied() -> bool {
    js_eval(
        r#"
        (function() {
          try {
            const k = "gs26_compass_permission_v1";
            const v = (window.localStorage && window.localStorage.getItem(k)) || "";
            window.__gs26_compass_perm_state = v;
          } catch (e) {
            window.__gs26_compass_perm_state = "";
          }
        })();
        "#,
    );
    js_read_window_string("__gs26_compass_perm_state")
        .map(|v| v == "denied")
        .unwrap_or(false)
}

#[cfg(target_arch = "wasm32")]
pub(super) fn js_read_window_f64(key: &str) -> Option<f64> {
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            const v = window[{key:?}];
            window.__gs26_tmp_num = (typeof v === "number") ? String(v) : "";
          }} catch (e) {{
            window.__gs26_tmp_num = "";
          }}
        }})();
        "#,
        key = key
    ));
    let s = js_read_window_string("__gs26_tmp_num")?;
    if s.is_empty() {
        None
    } else {
        s.parse::<f64>().ok()
    }
}

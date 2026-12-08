//! Map state hydration and the fullscreen, retry, resize and touch guards.
use super::*;

pub(super) fn js_hydrate_persisted_map_state() {
    let Some(raw) = persist::get_string(MAP_STATE_STORAGE_KEY) else {
        return;
    };
    let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };

    // The viewer's position is never kept across sessions: the map draws the
    // dot only from a fix of this session (docs/native-map-and-gse.md "No fix,
    // no dot"). Older builds stored it here; drop it.
    if let Some(object) = parsed.as_object_mut() {
        object.remove("userLat");
        object.remove("userLon");
    }

    let sanitized_raw = serde_json::to_string(&parsed).unwrap_or(raw.clone());
    if sanitized_raw != raw {
        persist::set_string(MAP_STATE_STORAGE_KEY, &sanitized_raw);
    }

    let key_js =
        serde_json::to_string(MAP_STATE_STORAGE_KEY).unwrap_or_else(|_| "\"\"".to_string());
    let raw_js = serde_json::to_string(&sanitized_raw).unwrap_or_else(|_| "\"\"".to_string());
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            const key = {key_js};
            const raw = {raw_js};
            window.__gs26_ground_map_state_json = raw;
            if (window.localStorage) {{
              window.localStorage.setItem(key, raw);
            }}
            if (typeof window.__gs26_reload_persisted_map_state === "function") {{
              window.__gs26_reload_persisted_map_state();
            }}
          }} catch (e) {{}}
        }})();
        "#,
        key_js = key_js,
        raw_js = raw_js,
    ));
}

pub(super) fn js_hydrate_persisted_map_max_zoom() {
    let Some(raw) = persist::get_string(MAP_MAX_ZOOM_STORAGE_KEY) else {
        return;
    };
    if serde_json::from_str::<serde_json::Value>(&raw).is_err() {
        return;
    }

    let key_js =
        serde_json::to_string(MAP_MAX_ZOOM_STORAGE_KEY).unwrap_or_else(|_| "\"\"".to_string());
    let raw_js = serde_json::to_string(&raw).unwrap_or_else(|_| "\"\"".to_string());
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            const key = {key_js};
            const raw = {raw_js};
            window.__gs26_ground_map_max_zoom_json = raw;
            if (window.localStorage) {{
              window.localStorage.setItem(key, raw);
            }}
          }} catch (e) {{}}
        }})();
        "#,
        key_js = key_js,
        raw_js = raw_js,
    ));
}

pub(super) fn js_setup_js_fullscreen_reinit(tiles: &str, config: &MapConfig) {
    let cfg = map_js_config(tiles, config);

    let script = r#"
    (function() {
      window.__gs26_tiles_url = __TILES__;
      window.__gs26_max_native_zoom = __MAX_NATIVE_ZOOM__;
      window.__gs26_max_display_zoom = __MAX_DISPLAY_ZOOM__;
      window.__gs26_default_center_lat = __CENTER_LAT__;
      window.__gs26_default_center_lon = __CENTER_LON__;
      window.__gs26_default_zoom = __DEFAULT_ZOOM__;
      window.__gs26_tracked_asset_title = __TRACKED_ASSET_TITLE__;
      if (window.__gs26_fullscreen_reinit_installed) return;
      window.__gs26_fullscreen_reinit_installed = true;

      function doInvalidateMulti() {
        try {
          const m = window.__gs26_ground_map;
          if (m && typeof m.invalidateSize === "function") {
            requestAnimationFrame(() => { try { m.invalidateSize(); } catch(e) {} });
            setTimeout(() => { try { m.invalidateSize(); } catch(e) {} }, 120);
          }
        } catch(e) {}
      }

      function applyMarkers() {
        try {
          if (typeof window.updateGroundMapMarkers === "function") {
            window.updateGroundMapMarkers(
              window.__gs26_pending_r_lat,
              window.__gs26_pending_r_lon,
              window.__gs26_pending_u_lat,
              window.__gs26_pending_u_lon
            );
          }
        } catch(e) {}
      }

      window.__gs26_force_map_reinit = function(isFullscreen, delayMs) {
        try {
          const d = (typeof delayMs === "number") ? delayMs : 60;
          const run = () => {
            try {
              if (window.__gs26_ground_station_loaded === true &&
                  typeof window.initGroundMap === "function") {
                window.initGroundMap(
                  window.__gs26_tiles_url,
                  window.__gs26_default_center_lat,
                  window.__gs26_default_center_lon,
                  window.__gs26_default_zoom,
                  window.__gs26_max_native_zoom,
                  window.__gs26_tracked_asset_title
                );
              }
            } catch(e) {}

            try {
              if (typeof window.__gs26_map_size_hook_update === "function") {
                window.__gs26_map_size_hook_update();
              }
            } catch(e) {}

            applyMarkers();
            doInvalidateMulti();
          };

          if (d <= 0) {
            run();
          } else {
            setTimeout(run, d);
          }
        } catch(e) {}
      };
    })();
    "#;

    js_eval(&apply_map_js_config(script, &cfg));
}

pub(super) fn js_force_map_reinit_now(
    tiles: &str,
    config: &MapConfig,
    is_fullscreen: bool,
    delay_ms: u64,
) {
    let cfg = map_js_config(tiles, config);
    let fs_js = if is_fullscreen { "true" } else { "false" };
    let delay_js = delay_ms.to_string();

    let script = r#"
    (function() {
      try {
        window.__gs26_tiles_url = __TILES__;
        window.__gs26_max_native_zoom = __MAX_NATIVE_ZOOM__;
        window.__gs26_max_display_zoom = __MAX_DISPLAY_ZOOM__;
        window.__gs26_default_center_lat = __CENTER_LAT__;
        window.__gs26_default_center_lon = __CENTER_LON__;
        window.__gs26_default_zoom = __DEFAULT_ZOOM__;
        window.__gs26_tracked_asset_title = __TRACKED_ASSET_TITLE__;
        if (typeof window.__gs26_force_map_reinit === "function") {
          window.__gs26_force_map_reinit(__FS__, __DELAY__);
        }
      } catch(e) {}
    })();
    "#;

    js_eval(
        &apply_map_js_config(script, &cfg)
            .replace("__FS__", fs_js)
            .replace("__DELAY__", &delay_js),
    );
}

pub(super) fn js_setup_js_init_retry(tiles: &str, config: &MapConfig) {
    let cfg = map_js_config(tiles, config);

    let script = r#"
    (function() {
      window.__gs26_tiles_url = __TILES__;
      window.__gs26_max_native_zoom = __MAX_NATIVE_ZOOM__;
      window.__gs26_max_display_zoom = __MAX_DISPLAY_ZOOM__;
      window.__gs26_default_center_lat = __CENTER_LAT__;
      window.__gs26_default_center_lon = __CENTER_LON__;
      window.__gs26_default_zoom = __DEFAULT_ZOOM__;
      window.__gs26_tracked_asset_title = __TRACKED_ASSET_TITLE__;

      function tryInit() {
        try {
          const el = document.getElementById("ground-map");
          if (!el) return false;
          if (window.__gs26_ground_map && window.__gs26_ground_map.getContainer &&
              window.__gs26_ground_map.getContainer() === el) {
            return true;
          }
          if (!(window.__gs26_ground_station_loaded === true &&
                typeof window.initGroundMap === "function")) {
            return false;
          }

          window.initGroundMap(
            window.__gs26_tiles_url,
            window.__gs26_default_center_lat,
            window.__gs26_default_center_lon,
            window.__gs26_default_zoom,
            window.__gs26_max_native_zoom,
            window.__gs26_tracked_asset_title
          );

          try {
            if (typeof window.__gs26_map_size_hook_update === "function") {
              window.__gs26_map_size_hook_update();
            }
          } catch (e) {}

          try {
            if (typeof window.updateGroundMapMarkers === "function") {
              window.updateGroundMapMarkers(
                window.__gs26_pending_r_lat,
                window.__gs26_pending_r_lon,
                window.__gs26_pending_u_lat,
                window.__gs26_pending_u_lon
              );
            }
          } catch (e) {}

          try {
            const m = window.__gs26_ground_map;
            if (m && typeof m.invalidateSize === "function") {
              requestAnimationFrame(() => { try { m.invalidateSize(); } catch(e) {} });
            }
          } catch (e) {}

          return true;
        } catch (e) {
          return false;
        }
      }

      const initialized = tryInit();
      try {
        requestAnimationFrame(() => { tryInit(); });
      } catch (e) {}

      if (!initialized) {
        if (!window.__gs26_init_retry_listener_installed) {
          window.__gs26_init_retry_listener_installed = true;
          window.addEventListener("gs26-ground-map-ready", tryInit);
        }
        const retryMs = [16, 50, 100, 200, 400, 800, 1200];
        for (const ms of retryMs) {
          setTimeout(tryInit, ms);
        }
      }
    })();
    "#;

    js_eval(&apply_map_js_config(script, &cfg));
}

#[cfg(not(target_os = "android"))]
pub(super) fn _js_setup_js_geolocation_watch() {
    js_eval(
        r#"
        (function() {
          if (window.__gs26_disable_browser_geo === true) return;
          if (window.__gs26_geo_watch_started) return;
          if (typeof window.isSecureContext === "boolean" && window.isSecureContext !== true) {
            // WebViews on insecure origins cannot use navigator.geolocation.
            return;
          }
          if (!navigator || !navigator.geolocation) return;
          window.__gs26_geo_watch_started = true;

          try {
            navigator.geolocation.watchPosition(
              (pos) => {
                const c = pos.coords;
                // No fix (not a number, or 0, 0) is no position.
                if (!c || !Number.isFinite(c.latitude) || !Number.isFinite(c.longitude)
                    || (Math.abs(c.latitude) < 1e-6 && Math.abs(c.longitude) < 1e-6)) return;
                window.__gs26_user_lat = c.latitude;
                window.__gs26_user_lon = c.longitude;
                // Timestamped copy for the station location form's
                // "Use this device's location" (assets/browser/station_location.js).
                window.__gs26_device_fix = {
                  latitude: c.latitude,
                  longitude: c.longitude,
                  altitude_m: Number.isFinite(c.altitude) ? c.altitude : null,
                  accuracy_m: Number.isFinite(c.accuracy) && c.accuracy >= 0 ? c.accuracy : null,
                  // Speed and course (null when standing still or unknown) let the map's dot
                  // glide between fixes (static/ground_map/15_user_motion.js).
                  speed_mps: Number.isFinite(c.speed) && c.speed >= 0 ? c.speed : null,
                  course_deg: Number.isFinite(c.heading) && c.heading >= 0 ? c.heading : null,
                  at: Number.isFinite(pos.timestamp) ? pos.timestamp : Date.now()
                };
                // Straight to the map's dot, without waiting for the app's next position poll.
                try {
                  const f = window.__gs26_device_fix;
                  if (window.GS26 && typeof window.GS26.pushGroundMapUserFix === "function") {
                    window.GS26.pushGroundMapUserFix({lat: f.latitude, lon: f.longitude, atMs: f.at,
                      accuracyM: f.accuracy_m, speedMps: f.speed_mps, courseDeg: f.course_deg});
                  }
                } catch (e) {}
              },
              (err) => {
                try {
                  // Permission denied: the source is gone, and with it the dot
                  // (docs/native-map-and-gse.md "No fix, no dot"). A position
                  // that is briefly unavailable or late keeps the held fix.
                  if (err && err.code === 1) {
                    try {
                      delete window.__gs26_user_lat;
                      delete window.__gs26_user_lon;
                      delete window.__gs26_device_fix;
                    } catch (e) {
                      window.__gs26_user_lat = NaN;
                      window.__gs26_user_lon = NaN;
                      window.__gs26_device_fix = null;
                    }
                    try { window.dispatchEvent(new CustomEvent("gs26-map-markers")); } catch (e) {}
                    return;
                  }
                  if (err && (err.code === 2 || err.code === 3)) return;
                } catch (e) {}
                console.warn("geolocation watch error:", err);
              },
              { enableHighAccuracy: true, maximumAge: 50, timeout: 2000 }
            );
          } catch (e) {}
        })();
        "#,
    );
}

pub(super) fn js_setup_js_resize_reinit(tiles: &str, config: &MapConfig, debounce_ms: u64) {
    let tiles_js = serde_json::to_string(tiles).unwrap_or_else(|_| "\"\"".to_string());
    let max_native_zoom_js = config.max_native_zoom.to_string();
    let max_display_zoom_js = config.max_display_zoom.to_string();
    let center_lat_js = config.default_center_lat.to_string();
    let center_lon_js = config.default_center_lon.to_string();
    let zoom_js = config.default_zoom.to_string();
    let tracked_asset_label_js = serde_json::to_string(&config.tracked_asset_label)
        .unwrap_or_else(|_| "\"Tracked Asset\"".to_string());
    let debounce_js = debounce_ms.to_string();

    let script = r#"
    (function() {
      window.__gs26_tiles_url = __TILES__;
      window.__gs26_max_native_zoom = __MAX_NATIVE_ZOOM__;
      window.__gs26_max_display_zoom = __MAX_DISPLAY_ZOOM__;
      window.__gs26_default_center_lat = __CENTER_LAT__;
      window.__gs26_default_center_lon = __CENTER_LON__;
      window.__gs26_default_zoom = __DEFAULT_ZOOM__;
      window.__gs26_tracked_asset_title = __TRACKED_ASSET_TITLE__;
      if (window.__gs26_resize_reinit_installed) return;
      window.__gs26_resize_reinit_installed = true;
      const DEBOUNCE = __DEBOUNCE__;

      function doInvalidateMulti() {
        try {
          const m = window.__gs26_ground_map;
          if (m && typeof m.invalidateSize === "function") {
            requestAnimationFrame(() => { try { m.invalidateSize(); } catch(e) {} });
            setTimeout(() => { try { m.invalidateSize(); } catch(e) {} }, 120);
          }
        } catch(e) {}
      }

      function applyMarkers() {
        try {
          if (typeof window.updateGroundMapMarkers === "function") {
            window.updateGroundMapMarkers(
              window.__gs26_pending_r_lat,
              window.__gs26_pending_r_lon,
              window.__gs26_pending_u_lat,
              window.__gs26_pending_u_lon
            );
          }
        } catch(e) {}
      }

      function doReinit() {
        try {
          if (window.__gs26_ground_station_loaded === true &&
              typeof window.initGroundMap === "function") {
            window.initGroundMap(
              window.__gs26_tiles_url,
              window.__gs26_default_center_lat,
              window.__gs26_default_center_lon,
              window.__gs26_default_zoom,
              window.__gs26_max_native_zoom,
              window.__gs26_tracked_asset_title
            );
          }
        } catch (e) {}

        try {
          if (typeof window.__gs26_map_size_hook_update === "function") {
            window.__gs26_map_size_hook_update();
          }
        } catch (e) {}

        applyMarkers();
        doInvalidateMulti();
      }

      let t = null;
      function schedule() {
        try {
          if (t) clearTimeout(t);
          t = setTimeout(doReinit, DEBOUNCE);
        } catch (e) {}
      }

      window.addEventListener('resize', schedule, { passive: true });
      window.addEventListener('orientationchange', schedule, { passive: true });

      // iOS: visualViewport is often the only reliable signal during rotations/UI chrome changes
      try {
        if (window.visualViewport) {
          window.visualViewport.addEventListener('resize', schedule, { passive: true });
          window.visualViewport.addEventListener('scroll', schedule, { passive: true });
        }
      } catch (e) {}

      // iOS: matchMedia can fire even when resize doesn't
      try {
        const mq = window.matchMedia && window.matchMedia("(orientation: portrait)");
        if (mq && typeof mq.addEventListener === "function") mq.addEventListener("change", schedule);
        else if (mq && typeof mq.addListener === "function") mq.addListener(schedule);
      } catch (e) {}

    })();
    "#;

    js_eval(
        &script
            .replace("__TILES__", &tiles_js)
            .replace("__MAX_NATIVE_ZOOM__", &max_native_zoom_js)
            .replace("__MAX_DISPLAY_ZOOM__", &max_display_zoom_js)
            .replace("__CENTER_LAT__", &center_lat_js)
            .replace("__CENTER_LON__", &center_lon_js)
            .replace("__DEFAULT_ZOOM__", &zoom_js)
            .replace("__TRACKED_ASSET_TITLE__", &tracked_asset_label_js)
            .replace("__DEBOUNCE__", &debounce_js),
    );
}

pub(super) fn js_setup_map_touch_guard() {
    js_eval(
        r#"
        (function() {
          const el = document.getElementById("ground-map");
          if (!el || el.__gs26_touch_guard) return;
          el.__gs26_touch_guard = true;
        })();
        "#,
    );
}

pub(super) fn js_setup_map_size_guard() {
    js_eval(
        r#"
        (function() {
          if (window.__gs26_map_size_hook) {
            try {
              if (typeof window.__gs26_map_size_hook_update === "function") {
                window.__gs26_map_size_hook_update();
              }
              const observer = window.__gs26_map_resize_observer;
              const card = document.getElementById("map-card");
              if (observer && card) observer.observe(card);
            } catch (e) {}
            return;
          }
          window.__gs26_map_size_hook = true;
          let lastAppliedMaxPx = null;
          let lastMapWidth = -1;
          let lastMapHeight = -1;
          let sizeUpdateFrame = null;

          function getH() {
            try {
              const vv = window.visualViewport;
              if (vv && typeof vv.height === "number") return vv.height;
            } catch (e) {}
            return window.innerHeight || 800;
          }

          function runSizeUpdate() {
            sizeUpdateFrame = null;
            try {
              const card = document.getElementById("map-card");
              if (!card) return;
              const rect = card.getBoundingClientRect();
              const h = getH();
              const max = Math.round(Math.max(220, h - rect.top - 24));
              if (lastAppliedMaxPx !== max) {
                card.style.setProperty('--gs26-map-max', max + 'px');
                lastAppliedMaxPx = max;
              }
              const m = window.__gs26_ground_map;
              const map = document.getElementById("ground-map");
              const mapWidth = map ? Math.round(map.clientWidth || map.offsetWidth || 0) : 0;
              const mapHeight = map ? Math.round(map.clientHeight || map.offsetHeight || 0) : 0;
              const mapSizeChanged = mapWidth !== lastMapWidth || mapHeight !== lastMapHeight;
              lastMapWidth = mapWidth;
              lastMapHeight = mapHeight;
              if (mapSizeChanged && m && typeof m.invalidateSize === "function") {
                requestAnimationFrame(() => { try { m.invalidateSize(); } catch(e) {} });
              }
            } catch (e) {}
          }

          function updateSize() {
            if (sizeUpdateFrame != null) return;
            sizeUpdateFrame = requestAnimationFrame(runSizeUpdate);
          }

          window.__gs26_map_size_hook_update = updateSize;
          updateSize();

          window.addEventListener('resize', updateSize);
          window.addEventListener('orientationchange', updateSize);
          try {
            if (window.visualViewport) {
              window.visualViewport.addEventListener('resize', updateSize);
              window.visualViewport.addEventListener('scroll', updateSize);
            }
          } catch (e) {}
          try {
            if (typeof ResizeObserver === 'function') {
              const observer = new ResizeObserver(() => {
                updateSize();
              });
              const observeTargets = () => {
                const card = document.getElementById("map-card");
                if (card) observer.observe(card);
              };
              observeTargets();
              window.__gs26_map_resize_observer = observer;
              setTimeout(observeTargets, 250);
              setTimeout(observeTargets, 1000);
            }
          } catch (e) {}
        })();
        "#,
    );
}

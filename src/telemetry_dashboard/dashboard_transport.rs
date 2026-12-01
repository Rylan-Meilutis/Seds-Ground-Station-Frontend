//! HTTP seeding, notification synchronization, WebSocket transport and JS bridges.
use super::*;

mod http;
pub(crate) use http::*;
#[cfg(not(target_arch = "wasm32"))]
mod http_failure;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) use http_failure::*;
mod history_fetch;
pub(in crate::telemetry_dashboard) use history_fetch::*;
mod notifications;
pub(in crate::telemetry_dashboard) use notifications::*;
mod seed;
pub(in crate::telemetry_dashboard) use seed::*;
mod ws_connect;
pub(in crate::telemetry_dashboard) use ws_connect::*;
#[cfg(not(target_arch = "wasm32"))]
mod ws_native;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use ws_native::*;
mod ws_messages;
pub(in crate::telemetry_dashboard) use ws_messages::*;

pub(super) fn ws_activity_expired(elapsed_ms: f64) -> bool {
    elapsed_ms > 15_000.0
}

#[cfg(target_arch = "wasm32")]
pub(super) struct WebSocketCleanup(pub(super) web_sys::WebSocket);

#[cfg(target_arch = "wasm32")]
impl Drop for WebSocketCleanup {
    fn drop(&mut self) {
        self.0.set_onopen(None);
        self.0.set_onmessage(None);
        self.0.set_onerror(None);
        self.0.set_onclose(None);
        let _ = self.0.close();
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) struct HttpAbortOnDrop(pub(super) web_sys::AbortController);

#[cfg(target_arch = "wasm32")]
impl Drop for HttpAbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[test]
fn websocket_idle_deadline_allows_jitter_but_recovers_stalls() {
    assert!(!ws_activity_expired(1000.0));
    assert!(!ws_activity_expired(15_000.0));
    assert!(ws_activity_expired(15_001.0));
}

// --------------------------------------------------------------------------------------------
// JS helpers
// --------------------------------------------------------------------------------------------
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
pub(super) fn js_read_window_string(key: &str) -> Option<String> {
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            const v = window[{key:?}];
            window.__gs26_tmp_str = (typeof v === "string" || typeof v === "boolean" || typeof v === "number") ? String(v) : "";
          }} catch (e) {{
            window.__gs26_tmp_str = "";
          }}
        }})();
        "#
    ));

    js_get_tmp_str()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn js_eval(js: &str) {
    let _ = js_sys::eval(js);
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn js_eval(js: &str) {
    dioxus::document::eval(js);
}

#[cfg(target_arch = "wasm32")]
pub(super) fn js_get_tmp_str() -> Option<String> {
    let win = web_sys::window()?;
    let v = js_sys::Reflect::get(&win, &wasm_bindgen::JsValue::from_str("__gs26_tmp_str")).ok()?;
    v.as_string()
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "ios"))]
pub(super) fn js_get_tmp_str() -> Option<String> {
    None
}

#[cfg(target_arch = "wasm32")]
pub(super) fn js_is_ground_map_ready() -> bool {
    js_eval(
        r#"
        (function() {
          try {
            const ok =
              (window.__gs26_ground_station_loaded === true) &&
              (typeof window.updateGroundMapMarkers === "function") &&
              (typeof window.initGroundMap === "function");

            window.__gs26_tmp_ready = ok ? "true" : "false";
          } catch (e) {
            window.__gs26_tmp_ready = "false";
          }
        })();
        "#,
    );

    js_read_window_string("__gs26_tmp_ready")
        .unwrap_or_else(|| "false".to_string())
        .eq_ignore_ascii_case("true")
}

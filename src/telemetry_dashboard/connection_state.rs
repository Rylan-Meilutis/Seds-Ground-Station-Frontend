//! Base URLs, WebSocket/seed epochs and layout refresh after reconnect.
use super::*;

/// Normalizes a stored base URL down to `scheme://host[:port]`.
pub(super) fn normalize_base_url(mut url: String) -> String {
    if let Some(idx) = url.find('#') {
        url.truncate(idx);
    }
    if let Some(scheme_end) = url.find("://") {
        let rest = &url[scheme_end + 3..];
        if let Some(slash) = rest.find('/') {
            url.truncate(scheme_end + 3 + slash);
        }
    }
    url.trim_end_matches('/').trim().to_ascii_lowercase()
}

pub(super) fn layout_cache_key_for_base(base: &str) -> String {
    let normalized = normalize_base_url(base.to_string());
    // Saved by this app build only (definitions_version::cache_build_segment).
    let build = definitions_version::cache_build_segment();
    if normalized.is_empty() {
        return format!("{LAYOUT_CACHE_KEY_PREFIX}{build}_default");
    }

    let mut key =
        String::with_capacity(LAYOUT_CACHE_KEY_PREFIX.len() + build.len() + 1 + normalized.len());
    key.push_str(LAYOUT_CACHE_KEY_PREFIX);
    key.push_str(build);
    key.push('_');
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() {
            key.push(ch);
        } else {
            key.push('_');
        }
    }
    key
}

pub(super) fn calibration_visibility_cache_key_for_base(base: &str) -> String {
    let normalized = normalize_base_url(base.to_string());
    if normalized.is_empty() {
        return format!("{CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX}default");
    }

    let mut key =
        String::with_capacity(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX.len() + normalized.len());
    key.push_str(CALIBRATION_VISIBILITY_CACHE_KEY_PREFIX);
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() {
            key.push(ch);
        } else {
            key.push('_');
        }
    }
    key
}

#[cfg(target_arch = "wasm32")]
/// Builds an absolute HTTP path for the web build using the active backend base URL.
pub fn abs_http(path: &str) -> String {
    let base = UrlConfig::base_http();
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };

    if base.is_empty() {
        path
    } else {
        format!("{base}{path}")
    }
}

/// Returns the tile URL template appropriate for the current platform.
pub fn map_tiles_url() -> String {
    #[cfg(target_os = "windows")]
    {
        // WebView2 cannot always resolve custom subresource schemes directly.
        // WRY maps the custom `gs26://` protocol to this host form on Windows.
        "http://gs26.localhost/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(target_os = "android")]
    {
        // Android WebView raster loads work more reliably through WRY's host-mapped
        // alias while still routing into the same native protocol handler.
        "https://gs26.local/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(target_os = "ios")]
    {
        // iOS uses the same JS-side MapLibre loader path as Android, so route tiles
        // straight through the custom protocol handler here as well.
        "gs26://local/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(all(
        not(target_arch = "wasm32"),
        not(target_os = "windows"),
        not(target_os = "android"),
        not(target_os = "ios")
    ))]
    {
        // Native WebViews can block plain-http tile fetches; always proxy through
        // our native protocol handler, which performs the upstream HTTP(S) request.
        "gs26://local/tiles/{z}/{x}/{y}.jpg".to_string()
    }

    #[cfg(target_arch = "wasm32")]
    {
        abs_http("/tiles/{z}/{x}/{y}.jpg")
    }
}

/// Tests: open client Settings on a section (as if the viewer left it there).
/// Only the Linux native settings-route tests (app.rs) use it.
#[cfg(all(test, target_os = "linux", not(target_arch = "wasm32")))]
pub(crate) fn test_open_settings_section(section: &str) {
    super::settings_navigation::open_client_section(section);
}

#[cfg(not(target_arch = "wasm32"))]
/// Reads the persisted backend base URL for native blocking I/O paths.
pub(crate) fn persisted_base_http_for_native_io() -> String {
    persist::get_string(BASE_URL_STORAGE_KEY)
        .map(normalize_base_url)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://localhost:3000".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
/// Reads the persisted TLS-skip flag for the supplied native base URL.
pub(crate) fn persisted_skip_tls_for_base_for_native_io(base: &str) -> bool {
    persist::get_string(&tls_skip_key(base))
        .map(|v| v == "true")
        .unwrap_or(false)
}

/// Forces all WebSocket-backed tasks to tear down and reconnect on the next render tick.
pub(super) fn bump_ws_epoch() {
    *WS_SENDER.write() = None;
    mission_phase::forget_mission_phase();
    reset_tminus_display_latch();
    if let Ok(mut activity) = TELEMETRY_ACTIVITY_BY_SENDER.lock() {
        activity.clear();
    }

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(ws) = WS_RAW.write().take() {
            let _ = ws.close();
        }
    }

    *WS_EPOCH.write() += 1;
    status_push::note_epoch(*WS_EPOCH.peek());
}

/// Requests a fresh telemetry reseed from the backend.
pub(super) fn bump_seed_epoch() {
    let mut epoch = SEED_EPOCH.write();
    *epoch += 1;
    log!("[seed] bump_seed_epoch -> {}", *epoch);
    schedule_seed_watcher();
}

pub(super) fn note_ws_connected_and_restore_data_flow(
    ws_url: String,
    epoch: u64,
    notifications: &mut Signal<Vec<PersistentNotification>>,
    notification_history: &mut Signal<Vec<PersistentNotification>>,
    unread_notification_ids: &mut Signal<Vec<u64>>,
) {
    load_graph_history_floor();
    link_resilience::note_link_established();
    let was_connected = frontend_network_metrics_snapshot().ws_connected;
    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_ws_connection_state(true, ws_url, None, epoch);
    clear_ws_connection_notification(notifications, notification_history, unread_notification_ids);
    bump_render_epoch();
    set_reseed_status_running();
    bump_seed_epoch();
    if !was_connected {
        charts_cache_request_refit();
    }
}

pub(super) fn refresh_flight_state_after_ws_reconnect(
    mut flight_state: Signal<FlightState>,
    epoch: u64,
) {
    spawn(async move {
        match http_get_json::<mission_phase::FlightStateReply>("/flightstate").await {
            Ok(reply) => {
                if *WS_EPOCH.read() == epoch {
                    let (state, detail) = reply.into_parts();
                    mission_phase::apply_state_detail(detail);
                    set_signal_if_changed(&mut flight_state, state);
                }
            }
            Err(err) => {
                log!("[flightstate] reconnect refresh failed: {err}");
            }
        }
    });
}

pub(super) fn note_ws_connected_from_live_message(
    epoch: u64,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
) {
    if frontend_network_metrics_snapshot().ws_connected {
        return;
    }
    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_ws_connection_state(true, auth_ws_url(&UrlConfig::base_ws()), None, epoch);
    let mut notifications = notifications;
    let mut notification_history = notification_history;
    let mut unread_notification_ids = unread_notification_ids;
    clear_ws_connection_notification(
        &mut notifications,
        &mut notification_history,
        &mut unread_notification_ids,
    );
    bump_render_epoch();
}

pub(super) fn note_local_ws_disconnect(reason: impl Into<String>) {
    if !frontend_network_metrics_snapshot().ws_connected {
        return;
    }
    let reason = reason.into();
    LAST_WS_ACTIVITY_MONO_MS.store(0, Ordering::Relaxed);
    LAST_TOPOLOGY_ACTIVITY_MONO_MS.store(0, Ordering::Relaxed);
    note_ws_connection_state(
        false,
        auth_ws_url(&UrlConfig::base_ws()),
        Some(reason),
        *WS_EPOCH.read(),
    );
}

#[cfg(target_arch = "wasm32")]
pub(super) fn platform_network_available() -> bool {
    web_sys::window()
        .map(|window| window.navigator().on_line())
        .unwrap_or(true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn platform_network_available() -> bool {
    true
}

pub(crate) fn note_network_topology_received() {
    LAST_TOPOLOGY_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
}

pub(crate) fn frontend_topology_message_age_ms() -> Option<i64> {
    let last_mono_ms = LAST_TOPOLOGY_ACTIVITY_MONO_MS.load(Ordering::Relaxed);
    if last_mono_ms <= 0 {
        return None;
    }
    Some((monotonic_now_ms() as i64).saturating_sub(last_mono_ms))
}

/// Delay before asking for the layout again after `err`, or None when the
/// error is final. Only a request that outlived its connection state (the
/// owner check) is asked again, at most five times, 250 ms to 2 s apart.
pub(super) fn layout_refresh_retry_delay_ms(attempt: u32, err: &str) -> Option<u32> {
    (err == recording_download::STALE_OWNER_ERROR && attempt < 5)
        .then(|| (250u32 << attempt).min(2_000))
}

pub(super) async fn layout_refresh_sleep_ms(ms: u32) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(ms).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(u64::from(ms))).await;
}

#[test]
fn layout_refresh_asks_again_only_after_a_stale_owner() {
    let stale = recording_download::STALE_OWNER_ERROR;
    assert_eq!(
        (0..6)
            .map(|attempt| layout_refresh_retry_delay_ms(attempt, stale))
            .collect::<Vec<_>>(),
        vec![
            Some(250),
            Some(500),
            Some(1_000),
            Some(2_000),
            Some(2_000),
            None
        ]
    );
    assert_eq!(
        layout_refresh_retry_delay_ms(0, "HTTP GET /api/layout timed out"),
        None
    );
    assert_eq!(layout_refresh_retry_delay_ms(0, "HTTP 401"), None);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn refresh_layout_after_ws_reconnect(
    layout_config: Signal<Option<LayoutConfig>>,
    layout_loading: Signal<bool>,
    layout_error: Signal<Option<String>>,
    layout_error_dismissed: Signal<Option<String>>,
    layout_request_base: Signal<String>,
    calibration_has_sensors: Signal<Option<bool>>,
    calibration_request_base: Signal<String>,
    action_policy: Signal<ActionPolicyMsg>,
) {
    let base = UrlConfig::base_http();
    let cache_key = layout_cache_key_for_base(&base);
    let calibration_cache_key = calibration_visibility_cache_key_for_base(&base);
    let mut layout_config = layout_config;
    let mut layout_loading = layout_loading;
    let mut layout_error = layout_error;
    let mut layout_error_dismissed = layout_error_dismissed;
    let mut layout_request_base = layout_request_base;
    let mut calibration_has_sensors = calibration_has_sensors;
    let mut calibration_request_base = calibration_request_base;
    let mut action_policy = action_policy;

    layout_error.set(None);
    layout_error_dismissed.set(None);
    let generation = next_layout_generation();

    spawn(async move {
        let mut attempt = 0;
        let result = loop {
            let result = http_get_json::<LayoutConfig>("/api/layout").await;
            if !layout_generation_current(generation) {
                return;
            }
            // The request outlived the state it was made for (the reseed right
            // after a connect bumps the data epoch). This refresh is still the
            // latest one, so ask again rather than leave "Loading layout..."
            // up until the next reconnect.
            match result
                .as_ref()
                .err()
                .and_then(|err| layout_refresh_retry_delay_ms(attempt, err))
            {
                Some(delay) => {
                    attempt += 1;
                    log!(
                        "[layout] reconnect refresh outlived its connection state; asking again in {delay} ms"
                    );
                    layout_refresh_sleep_ms(delay).await;
                    if !layout_generation_current(generation) {
                        return;
                    }
                }
                None => break result,
            }
        };
        match result {
            Ok(layout) => {
                if let Err(err) = layout.validate() {
                    log!("[layout] reconnect validation failed: {err}");
                    layout_error.set(Some(
                        "Could not load the dashboard layout. The layout file is not valid for this frontend version.".to_string(),
                    ));
                    return;
                }

                let changed = layout_config
                    .read()
                    .as_ref()
                    .map(|current| current != &layout)
                    .unwrap_or(true);

                layout_request_base.set(base.clone());
                layout_error.set(None);
                layout_error_dismissed.set(None);

                if let Ok(mut policy) = http_get_json::<ActionPolicyMsg>("/api/action_policy").await
                {
                    BOARD_ABORT_SIGNAL
                        .read()
                        .constrain_launch_policy(&mut policy);
                    set_action_policy(&mut action_policy, policy);
                }

                if !changed {
                    return;
                }

                configure_sender_split_data_types(&layout.data_tab.sender_split_data_types);
                vehicle_bindings::configure(&layout);
                rebuild_chart_cache_from_visible_rows();
                RESTORED_TELEMETRY_CACHE_NEEDS_CHART_REBUILD.store(false, Ordering::Relaxed);
                layout_config.set(Some(layout.clone()));
                layout_loading.set(false);
                calibration_has_sensors.set(None);
                calibration_request_base.set(String::new());
                persist::_remove(&calibration_cache_key);
                if let Ok(raw) = serde_json::to_string(&layout) {
                    persist::set_string(&cache_key, &raw);
                }
            }
            Err(err) => {
                log!("[layout] reconnect refresh failed: {err}");
                layout_error.set(Some(layout_load_error_message(&err)));
            }
        }
    });
}

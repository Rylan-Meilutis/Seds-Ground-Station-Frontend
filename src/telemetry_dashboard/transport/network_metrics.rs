use super::*;

const WS_DISCONNECT_NOTIFICATION_PREFIX: &str = "GroundStation connection lost. Reconnecting…";
const RRLS_DISCONNECT_NOTIFICATION_PREFIX: &str = "RRLS connection lost. Reconnecting…";
const LEGACY_WS_DISCONNECT_PREFIX: &str = "WebSocket disconnected.\nURL:";

pub(in crate::telemetry_dashboard) fn is_ws_disconnect_notification(
    notification: &PersistentNotification,
) -> bool {
    notification
        .message
        .starts_with(WS_DISCONNECT_NOTIFICATION_PREFIX)
        || notification
            .message
            .starts_with(RRLS_DISCONNECT_NOTIFICATION_PREFIX)
        || notification
            .message
            .starts_with(LEGACY_WS_DISCONNECT_PREFIX)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrontendNetworkMetrics {
    pub(crate) ws_connected: bool,
    pub(crate) ws_url: String,
    pub(crate) base_http: String,
    pub(crate) ws_epoch: u64,
    pub(crate) ws_disconnects_total: u64,
    pub(crate) ws_messages_total: u64,
    pub(crate) ws_bytes_total: u64,
    pub(crate) telemetry_rows_total: u64,
    pub(crate) telemetry_batches_total: u64,
    pub(crate) bytes_per_sec: f64,
    pub(crate) msgs_per_sec: f64,
    pub(crate) rows_per_sec: f64,
    pub(crate) http_rtt_ms: Option<f64>,
    pub(crate) http_rtt_ema_ms: Option<f64>,
    pub(crate) last_connect_wall_ms: Option<i64>,
    pub(crate) last_disconnect_reason: Option<String>,
    pub(crate) last_ws_message_wall_ms: Option<i64>,
    pub(crate) last_rate_sample_mono_ms: f64,
    pub(crate) bytes_since_last_sample: u64,
    pub(crate) msgs_since_last_sample: u64,
    pub(crate) rows_since_last_sample: u64,
}

impl Default for FrontendNetworkMetrics {
    fn default() -> Self {
        Self {
            ws_connected: false,
            ws_url: String::new(),
            base_http: String::new(),
            ws_epoch: 0,
            ws_disconnects_total: 0,
            ws_messages_total: 0,
            ws_bytes_total: 0,
            telemetry_rows_total: 0,
            telemetry_batches_total: 0,
            bytes_per_sec: 0.0,
            msgs_per_sec: 0.0,
            rows_per_sec: 0.0,
            http_rtt_ms: None,
            http_rtt_ema_ms: None,
            last_connect_wall_ms: None,
            last_disconnect_reason: None,
            last_ws_message_wall_ms: None,
            last_rate_sample_mono_ms: 0.0,
            bytes_since_last_sample: 0,
            msgs_since_last_sample: 0,
            rows_since_last_sample: 0,
        }
    }
}

/// Resets the frontend-side WebSocket and HTTP metrics to a clean state.
pub(in crate::telemetry_dashboard) fn reset_frontend_network_metrics_state() {
    if let Ok(mut metrics) = FRONTEND_NETWORK_METRICS_STATE.lock() {
        *metrics = FrontendNetworkMetrics {
            base_http: crate::log_redaction::redact_urls_owned(&UrlConfig::base_http()),
            ..FrontendNetworkMetrics::default()
        };
    }
    *WS_CONNECTED_SIGNAL.write() = false;
}

/// Returns a snapshot of the frontend network metrics without exposing the mutex guard.
pub(in crate::telemetry_dashboard) fn frontend_network_metrics_snapshot() -> FrontendNetworkMetrics
{
    FRONTEND_NETWORK_METRICS_STATE
        .lock()
        .map(|metrics| metrics.clone())
        .unwrap_or_default()
}

/// Redacts authentication tokens from a WebSocket URL before it is shown in the UI.
pub(in crate::telemetry_dashboard) fn redact_ws_url_for_display(ws_url: &str) -> String {
    crate::log_redaction::redact_urls_owned(ws_url)
}

/// Records a WebSocket connection or disconnection transition for the dashboard diagnostics.
pub(in crate::telemetry_dashboard) fn note_ws_connection_state(
    connected: bool,
    ws_url: String,
    reason: Option<String>,
    epoch: u64,
) {
    *WS_CONNECTED_SIGNAL.write() = connected;
    if !connected {
        // The phase is the station's; a lost link leaves it unknown.
        crate::telemetry_dashboard::mission_phase::forget_mission_phase();
    }
    super::status_push::note_connection(connected);
    if connected {
        DASHBOARD_HAS_CONNECTED.store(true, Ordering::Relaxed);
        if let Ok(mut slot) = LAST_WS_CONNECT_WARNING.lock() {
            *slot = None;
        }
    }
    if let Ok(mut next) = FRONTEND_NETWORK_METRICS_STATE.lock() {
        let was_connected = next.ws_connected;
        next.ws_connected = connected;
        next.ws_url = redact_ws_url_for_display(&ws_url);
        next.base_http = crate::log_redaction::redact_urls_owned(&UrlConfig::base_http());
        next.ws_epoch = epoch;
        if connected {
            next.last_connect_wall_ms = Some(current_wallclock_ms());
        } else if was_connected {
            next.ws_disconnects_total = next.ws_disconnects_total.saturating_add(1);
        }
        if let Some(reason) = reason {
            next.last_disconnect_reason = Some(crate::log_redaction::redact_urls_owned(&reason));
        }
    }
}

pub(in crate::telemetry_dashboard) fn note_ws_connection_notification(
    notifications: &mut Signal<Vec<PersistentNotification>>,
    notification_history: &mut Signal<Vec<PersistentNotification>>,
    unread_notification_ids: &mut Signal<Vec<u64>>,
    ws_url: &str,
    reason: &str,
) {
    // The connection banner handles initial startup; notify once only after
    // an established station connection is lost.
    if !DASHBOARD_HAS_CONNECTED.load(Ordering::Relaxed) {
        return;
    }
    if notifications
        .read()
        .iter()
        .any(is_ws_disconnect_notification)
    {
        return;
    }

    let now_ms = current_wallclock_ms();
    if let Ok(mut slot) = LAST_WS_CONNECT_WARNING.lock() {
        if slot.is_some() {
            return;
        }
        *slot = Some(redact_ws_url_for_display(ws_url));
    }

    debug_log::append(&format!(
        "[network] disconnected: {} · {}",
        redact_ws_url_for_display(ws_url),
        reason.trim()
    ));
    let item = PersistentNotification {
        id: now_ms as u64,
        timestamp_ms: now_ms,
        message: ws_disconnect_message(
            &auth::station_name(),
            reason,
            super::link_resilience::os_reports_network_down(),
        ),
        persistent: false,
        action_label: None,
        action_cmd: None,
    };

    let mut active = notifications.read().clone();
    active.retain(|n| !is_ws_disconnect_notification(n));
    active.push(item.clone());
    active.sort_by_key(|n| n.timestamp_ms);
    if active.len() > MAX_ACTIVE_NOTIFICATIONS {
        let keep_from = active.len().saturating_sub(MAX_ACTIVE_NOTIFICATIONS);
        active = active.split_off(keep_from);
    }
    notifications.set(active);

    let mut history = notification_history.read().clone();
    history.retain(|n| !is_ws_disconnect_notification(n));
    history.push(item.clone());
    history.sort_by_key(|n| -n.timestamp_ms);
    if history.len() > MAX_NOTIFICATION_HISTORY {
        history.truncate(MAX_NOTIFICATION_HISTORY);
    }
    notification_history.set(history);

    let mut unread: HashSet<u64> = unread_notification_ids.read().iter().copied().collect();
    unread.insert(item.id);
    let mut unread_vec: Vec<u64> = unread.into_iter().collect();
    unread_vec.sort_unstable();
    unread_notification_ids.set(unread_vec);
}

/// The one disconnect notice. A "no route" failure (ENETUNREACH or
/// EHOSTUNREACH, or the OS saying the path is down) is this device's network
/// or VPN being down, not the station failing, and says so.
pub(in crate::telemetry_dashboard) fn ws_disconnect_message(
    station: &str,
    reason: &str,
    os_network_down: bool,
) -> String {
    let network_down = os_network_down
        || super::link_resilience::classify_link_error(reason)
            == super::link_resilience::LinkFailure::NetworkDown;
    if network_down {
        format!(
            "{station} connection lost. Reconnecting… This device's network is down (no route to the station); reconnecting as soon as it returns."
        )
    } else {
        format!("{station} connection lost. Reconnecting…")
    }
}

pub(in crate::telemetry_dashboard) fn clear_ws_connection_notification(
    notifications: &mut Signal<Vec<PersistentNotification>>,
    notification_history: &mut Signal<Vec<PersistentNotification>>,
    unread_notification_ids: &mut Signal<Vec<u64>>,
) {
    if let Ok(mut slot) = LAST_WS_CONNECT_WARNING.lock() {
        *slot = None;
    }

    let removed_ids: HashSet<u64> = notifications
        .read()
        .iter()
        .filter(|n| is_ws_disconnect_notification(n))
        .map(|n| n.id)
        .collect();
    if removed_ids.is_empty() {
        let mut history = notification_history.read().clone();
        history.retain(|n| !is_ws_disconnect_notification(n));
        notification_history.set(history);
        let active_ids: HashSet<u64> = notifications.read().iter().map(|n| n.id).collect();
        let mut unread = unread_notification_ids.read().clone();
        unread.retain(|id| active_ids.contains(id));
        unread_notification_ids.set(unread);
        return;
    }

    let mut active = notifications.read().clone();
    active.retain(|n| !removed_ids.contains(&n.id));
    notifications.set(active);

    let mut unread = unread_notification_ids.read().clone();
    unread.retain(|id| !removed_ids.contains(id));
    unread_notification_ids.set(unread);

    let mut history = notification_history.read().clone();
    history.retain(|n| !is_ws_disconnect_notification(n));
    notification_history.set(history);
}

/// Tracks incoming WebSocket message volume and updates rate calculations.
pub(in crate::telemetry_dashboard) fn note_incoming_ws_message(raw_bytes: usize) {
    if let Ok(mut next) = FRONTEND_NETWORK_METRICS_STATE.lock() {
        let now_mono = monotonic_now_ms();
        let now_wall = current_wallclock_ms();
        if next.last_rate_sample_mono_ms <= 0.0 {
            next.last_rate_sample_mono_ms = now_mono;
        }
        next.ws_messages_total = next.ws_messages_total.saturating_add(1);
        next.ws_bytes_total = next.ws_bytes_total.saturating_add(raw_bytes as u64);
        next.bytes_since_last_sample = next
            .bytes_since_last_sample
            .saturating_add(raw_bytes as u64);
        next.msgs_since_last_sample = next.msgs_since_last_sample.saturating_add(1);
        next.last_ws_message_wall_ms = Some(now_wall);

        let dt_ms = (now_mono - next.last_rate_sample_mono_ms).max(0.0);
        if dt_ms >= 800.0 {
            let scale = 1000.0 / dt_ms;
            next.bytes_per_sec = next.bytes_since_last_sample as f64 * scale;
            next.msgs_per_sec = next.msgs_since_last_sample as f64 * scale;
            next.rows_per_sec = next.rows_since_last_sample as f64 * scale;
            next.bytes_since_last_sample = 0;
            next.msgs_since_last_sample = 0;
            next.rows_since_last_sample = 0;
            next.last_rate_sample_mono_ms = now_mono;
        }
    }
}

/// Tracks telemetry row throughput separately from raw WebSocket message volume.
pub(in crate::telemetry_dashboard) fn note_incoming_telemetry_rows(
    telemetry_rows: usize,
    telemetry_batch_count: usize,
) {
    if let Ok(mut next) = FRONTEND_NETWORK_METRICS_STATE.lock() {
        next.telemetry_rows_total = next
            .telemetry_rows_total
            .saturating_add(telemetry_rows as u64);
        next.telemetry_batches_total = next
            .telemetry_batches_total
            .saturating_add(telemetry_batch_count as u64);
        next.rows_since_last_sample = next
            .rows_since_last_sample
            .saturating_add(telemetry_rows as u64);
    }
}

/// Records frontend-observed HTTP request round-trip time for diagnostics.
pub(in crate::telemetry_dashboard) fn note_http_rtt_ms(rtt_ms: f64) {
    if !rtt_ms.is_finite() || rtt_ms < 0.0 {
        return;
    }
    if let Ok(mut next) = FRONTEND_NETWORK_METRICS_STATE.lock() {
        next.base_http = crate::log_redaction::redact_urls_owned(&UrlConfig::base_http());
        next.http_rtt_ms = Some(rtt_ms);
        next.http_rtt_ema_ms = Some(match next.http_rtt_ema_ms {
            Some(prev) => prev * 0.82 + rtt_ms * 0.18,
            None => rtt_ms,
        });
    }
}

#[cfg(test)]
mod disconnect_message_tests {
    use super::*;

    #[test]
    fn unreachable_network_is_named_once_in_the_disconnect_notice() {
        let down = ws_disconnect_message(
            "GroundStation",
            "[WS] connect failed: IO error: Network is unreachable (os error 51)",
            false,
        );
        assert!(
            down.starts_with(WS_DISCONNECT_NOTIFICATION_PREFIX),
            "{down}"
        );
        assert!(down.contains("network is down"), "{down}");
        let timeout =
            ws_disconnect_message("GroundStation", "[WS] connect timed out after 8s", false);
        assert_eq!(timeout, WS_DISCONNECT_NOTIFICATION_PREFIX);
        // The OS path monitor alone is enough.
        assert!(
            ws_disconnect_message("GroundStation", "websocket closed", true)
                .contains("network is down")
        );
        // Both variants are the same single notice (replaced, never stacked).
        let notice = |message: String| PersistentNotification {
            id: 1,
            timestamp_ms: 1,
            message,
            persistent: false,
            action_label: None,
            action_cmd: None,
        };
        assert!(is_ws_disconnect_notification(&notice(down)));
        assert!(is_ws_disconnect_notification(&notice(timeout)));
    }
}

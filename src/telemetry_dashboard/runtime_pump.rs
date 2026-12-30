//! The dashboard runtime pump: render epochs, telemetry queue draining and reseed status.
use super::*;

/// Redraws the views that show live readings. While the page is hidden
/// nothing is redrawn: the request waits as a dirty flag and the dashboard
/// pump redraws once the page shows (docs/hidden-page.md). The data itself is
/// already updated; only the drawing waits.
pub(super) fn bump_telemetry_render_epoch() {
    if !redraw_now_or_defer(dashboard_page_visible(), &TELEMETRY_RENDER_DIRTY) {
        return;
    }
    let mut render_epoch = TELEMETRY_RENDER_EPOCH.write();
    *render_epoch = render_epoch.wrapping_add(1);
}

/// Whether a redraw may run now. Hidden, it is left in `dirty` for the pump,
/// which redraws when the page shows.
pub(super) fn redraw_now_or_defer(page_visible: bool, dirty: &AtomicBool) -> bool {
    if !page_visible {
        dirty.store(true, Ordering::Release);
    }
    page_visible
}

pub(super) fn bump_frontend_data_clear_epoch() {
    let mut epoch = FRONTEND_DATA_CLEAR_EPOCH.write();
    *epoch = epoch.wrapping_add(1);
}

pub(crate) fn frontend_data_clear_epoch() -> u64 {
    *FRONTEND_DATA_CLEAR_EPOCH.read()
}

pub(super) fn mark_live_dashboard_data_dirty() {
    TELEMETRY_RENDER_DIRTY.store(true, Ordering::Release);
    CHART_RENDER_DIRTY.store(true, Ordering::Release);
    schedule_dashboard_runtime_pump();
}

pub(super) fn telemetry_queue_has_rows() -> bool {
    TELEMETRY_QUEUE
        .lock()
        .map(|q| !q.is_empty())
        .unwrap_or(false)
}

pub(super) fn telemetry_queue_capacity_for_rows_per_sec(rows_per_sec: f64) -> usize {
    let rows_per_sec = rows_per_sec.max(1.0);
    ((rows_per_sec * MAX_TELEMETRY_QUEUE_LATENCY_MS / 1000.0).ceil() as usize)
        .clamp(MIN_TELEMETRY_QUEUE, MAX_TELEMETRY_QUEUE)
}

pub(super) fn telemetry_queue_capacity() -> usize {
    let metrics = frontend_network_metrics_snapshot();
    telemetry_queue_capacity_for_rows_per_sec(metrics.rows_per_sec)
}

pub(super) fn trim_telemetry_queue_to_live_window(q: &mut VecDeque<TelemetryRow>) {
    let overflow = q.len().saturating_sub(telemetry_queue_capacity());
    if overflow > 0 {
        q.drain(0..overflow);
    }
}

pub(super) fn telemetry_rows_per_drain_budget_for(
    rows_per_sec: f64,
    queue_len: usize,
    elapsed_ms: i64,
) -> usize {
    if queue_len == 0 {
        return 0;
    }

    let rows_per_sec = rows_per_sec.max(1.0);
    let elapsed_ms = elapsed_ms.clamp(TELEMETRY_RENDER_MIN_INTERVAL_MS, 1_000) as f64;
    let baseline = (rows_per_sec * elapsed_ms / 1000.0).ceil() as usize;
    let target_backlog =
        (rows_per_sec * TELEMETRY_QUEUE_TARGET_LATENCY_MS / 1000.0).ceil() as usize;
    let catch_up = queue_len.saturating_sub(target_backlog).saturating_add(3) / 4;

    baseline
        .saturating_add(catch_up)
        .clamp(1, MAX_TELEMETRY_DRAIN_ROWS)
        .min(queue_len)
}

pub(super) fn telemetry_rows_per_drain_budget(queue_len: usize, now_ms: i64) -> usize {
    let last = LAST_TELEMETRY_QUEUE_DRAIN_MS.swap(now_ms, Ordering::Relaxed);
    let elapsed_ms = if last > 0 {
        now_ms.saturating_sub(last)
    } else {
        TELEMETRY_RENDER_MIN_INTERVAL_MS
    };
    let metrics = frontend_network_metrics_snapshot();
    telemetry_rows_per_drain_budget_for(metrics.rows_per_sec, queue_len, elapsed_ms)
}

pub(super) fn drain_telemetry_queue_for_frame() -> Vec<TelemetryRow> {
    if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
        if !q.current() {
            q.clear();
            return Vec::new();
        }
        if q.is_empty() {
            return Vec::new();
        }
        trim_telemetry_queue_to_live_window(&mut q);
        let take = telemetry_rows_per_drain_budget(q.len(), monotonic_now_ms() as i64);
        q.drain(0..take).collect()
    } else {
        Vec::new()
    }
}

pub(super) fn hidden_pending_ws_state_exists() -> bool {
    HIDDEN_PENDING_WS_STATE
        .lock()
        .map(|pending| {
            pending.flight_state.is_some()
                || pending.launch_clock.is_some()
                || pending.board_status.is_some()
                || pending.network_topology.is_some()
                || pending.notifications.is_some()
                || pending.messages.is_some()
                || pending.action_policy.is_some()
                || pending.fill_targets.is_some()
                || pending.recording_status.is_some()
                || pending.network_time.is_some()
        })
        .unwrap_or(false)
}

pub(super) fn telemetry_render_flush_due(now_ms: i64) -> bool {
    now_ms.saturating_sub(LAST_TELEMETRY_RENDER_FLUSH_MS.load(Ordering::Relaxed))
        >= TELEMETRY_RENDER_MIN_INTERVAL_MS
}

pub(super) fn chart_render_flush_due(now_ms: i64) -> bool {
    now_ms.saturating_sub(LAST_CHART_RENDER_FLUSH_MS.load(Ordering::Relaxed))
        >= CHART_RENDER_MIN_INTERVAL_MS
}

#[allow(clippy::too_many_arguments)]
pub(super) fn flush_hidden_pending_ws_state(
    flight_state: &mut Signal<FlightState>,
    launch_clock: &mut Signal<Option<LaunchClockMsg>>,
    board_status: &mut Signal<Vec<BoardStatusEntry>>,
    network_topology: &mut Signal<NetworkTopologyMsg>,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    message_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
    action_policy: &mut Signal<ActionPolicyMsg>,
    fill_targets: &mut Signal<Option<FillTargetsConfig>>,
    recording_status: &mut Signal<RecordingStatusMsg>,
    network_time: &mut Signal<Option<NetworkTimeSync>>,
) {
    let pending = if let Ok(mut slot) = HIDDEN_PENDING_WS_STATE.lock() {
        std::mem::take(&mut *slot)
    } else {
        HiddenPendingWsState::default()
    };

    if let Some(next) = pending.flight_state {
        set_signal_if_changed(flight_state, next);
    }
    if let Some(next) = pending.launch_clock {
        set_signal_if_changed(launch_clock, Some(next));
    }
    if let Some(next) = pending.board_status {
        set_signal_if_changed(board_status, next);
    }
    if let Some(next) = pending.network_topology {
        note_network_topology_received();
        set_signal_if_changed(network_topology, next);
    }
    if let Some(next) = pending.notifications {
        apply_notifications_snapshot(
            next,
            notifications,
            notification_history,
            dismissed_notifications,
            unread_notification_ids,
            false,
        );
    }
    if let Some(next) = pending.messages {
        apply_messages_snapshot(next, message_history);
    }
    if let Some(mut next) = pending.action_policy {
        clear_command_feedback_latches();
        BOARD_ABORT_SIGNAL.read().constrain_launch_policy(&mut next);
        set_action_policy(action_policy, next);
    }
    if let Some(next) = pending.fill_targets {
        set_signal_if_changed(fill_targets, Some(next));
    }
    if let Some(next) = pending.recording_status {
        set_signal_if_changed(recording_status, next);
    }
    if let Some(next) = pending.network_time {
        let next_sync = NetworkTimeSync {
            network_ms: next.timestamp_ms,
            received_mono_ms: monotonic_now_ms(),
        };
        let changed = {
            let current = network_time.read();
            current
                .as_ref()
                .is_none_or(|value| value.network_ms != next_sync.network_ms)
        };
        if changed {
            network_time.set(Some(next_sync));
        }
    }
}

/// The one way to store a station action policy in a dashboard signal: the
/// emergency control (ABORT) is made enabled first
/// ([`ActionPolicyMsg::keep_emergency_enabled`]), so no reader of the signal
/// ever sees ABORT disabled, whichever path (seed, WebSocket, post-send
/// resync, RRLS poll, mode switch) brought the policy.
pub(super) fn set_action_policy(signal: &mut Signal<ActionPolicyMsg>, mut next: ActionPolicyMsg) {
    next.keep_emergency_enabled();
    set_signal_if_changed(signal, next);
}

pub(super) fn set_signal_if_changed<T>(signal: &mut Signal<T>, next: T)
where
    T: PartialEq + 'static,
{
    let changed = {
        let current = signal.read();
        *current != next
    };
    if changed {
        signal.set(next);
    }
}

/// Redraws the charts; while the page is hidden, once it shows (see
/// [`bump_telemetry_render_epoch`]).
pub(super) fn bump_chart_render_epoch() {
    if !redraw_now_or_defer(dashboard_page_visible(), &CHART_RENDER_DIRTY) {
        return;
    }
    let mut render_epoch = CHART_RENDER_EPOCH.write();
    *render_epoch = render_epoch.wrapping_add(1);
}

pub(super) fn bump_render_epoch() {
    bump_telemetry_render_epoch();
    bump_chart_render_epoch();
}

pub(super) fn schedule_dashboard_runtime_pump() {
    if DASHBOARD_RUNTIME_PUMP_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let sent = DASHBOARD_RUNTIME_TX
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned())
        .is_some_and(|pump| {
            pump.sender
                .unbounded_send(DashboardRuntimeEvent::Pump)
                .is_ok()
        });

    if !sent {
        DASHBOARD_RUNTIME_PUMP_SCHEDULED.store(false, Ordering::Release);
    }
}

pub(super) fn schedule_dashboard_runtime_pump_after(delay_ms: u32) {
    if delay_ms == 0 {
        schedule_dashboard_runtime_pump();
        return;
    }
    if DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    spawn(async move {
        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(delay_ms).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_millis(delay_ms as u64)).await;

        DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED.store(false, Ordering::Release);
        schedule_dashboard_runtime_pump();
    });
}

pub(super) fn pending_ws_open_events_exist() -> bool {
    PENDING_WS_OPEN_EVENTS
        .lock()
        .map(|q| !q.is_empty())
        .unwrap_or(false)
}

pub(super) fn pending_ws_message_events_exist() -> bool {
    PENDING_WS_MESSAGE_EVENTS
        .lock()
        .map(|q| !q.is_empty())
        .unwrap_or(false)
}

#[cfg(target_arch = "wasm32")]
pub(super) fn queue_ws_open_event(epoch: u64, ws_url: String) {
    if let Ok(mut q) = PENDING_WS_OPEN_EVENTS.lock() {
        q.push_back((epoch, ws_url));
        while q.len() > 8 {
            q.pop_front();
        }
    }
    schedule_dashboard_runtime_pump();
}

#[cfg(target_arch = "wasm32")]
pub(super) fn queue_ws_message_event(epoch: u64, condition_connection: u64, payload: String) {
    let Ok(permit) = incoming_epoch::PacketPermit::capture(&payload) else {
        return;
    };
    if let Ok(mut q) = PENDING_WS_MESSAGE_EVENTS.lock() {
        q.push_back((epoch, condition_connection, payload, permit));
        while q.len() > 512 {
            q.pop_front();
        }
    }
    schedule_dashboard_runtime_pump();
}

#[cfg(target_arch = "wasm32")]
pub(super) fn queue_live_telemetry_from_ws_message(payload: &str) -> bool {
    let Ok(msg) = serde_json::from_str::<WsTelemetryIngressMsg>(payload) else {
        return false;
    };

    let Ok(permit) = incoming_epoch::PacketPermit::capture(payload) else {
        return true;
    };

    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_incoming_ws_message(payload.len());
    telemetry_reseed_continuity::synchronize();

    let page_visible = dashboard_page_visible();
    let now_ms = current_wallclock_ms();

    match msg {
        WsTelemetryIngressMsg::Telemetry(row) => {
            let Some(row) = normalize_live_telemetry_row_for_client_clock(row, now_ms) else {
                return true;
            };
            note_incoming_telemetry_rows(1, 0);
            if RESEED_IN_PROGRESS.load(Ordering::Relaxed)
                && let Ok(mut v) = RESEED_LIVE_BUFFER.lock()
            {
                v.push(row.clone());
            }
            if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
                if !q.bind(&permit) {
                    return true;
                }
                q.push_back(row);
                trim_telemetry_queue_to_live_window(&mut q);
            }
        }
        WsTelemetryIngressMsg::TelemetryBatch(batch) => {
            if batch.is_empty() {
                return true;
            }
            let batch: Vec<TelemetryRow> = batch
                .into_iter()
                .filter_map(|row| normalize_live_telemetry_row_for_client_clock(row, now_ms))
                .collect();
            if batch.is_empty() {
                return true;
            }
            note_incoming_telemetry_rows(batch.len(), 1);
            let reseed_active = RESEED_IN_PROGRESS.load(Ordering::Relaxed);
            let mut reseed_live = if reseed_active {
                RESEED_LIVE_BUFFER.lock().ok()
            } else {
                None
            };
            if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
                if !q.bind(&permit) {
                    return true;
                }
                if let Some(v) = reseed_live.as_mut() {
                    q.reserve(batch.len());
                    for row in batch {
                        v.push(row.clone());
                        q.push_back(row);
                    }
                } else {
                    q.extend(batch);
                }
                trim_telemetry_queue_to_live_window(&mut q);
            }
        }
    }

    if page_visible {
        mark_live_dashboard_data_dirty();
    } else {
        schedule_hidden_telemetry_ingest();
    }
    true
}

pub(super) fn schedule_seed_watcher() {
    SEED_WATCHER_PENDING.store(true, Ordering::Release);
    let _ = SEED_WATCHER_TX
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned())
        .map(|sender| sender.unbounded_send(()));
}

pub(super) fn set_reseed_status(status: u8, detail: Option<String>) {
    RESEED_STATUS_TOKEN.fetch_add(1, Ordering::Relaxed);
    RESEED_STATUS.store(status, Ordering::Relaxed);
    if let Ok(mut slot) = RESEED_STATUS_DETAIL.lock() {
        *slot = detail;
    }
    bump_render_epoch();
}

pub(super) fn set_reseed_status_running() {
    set_reseed_status(
        1,
        Some("Getting past data from the Ground Station...".to_string()),
    );
}

pub(super) fn set_reseed_status_ok(_rows: usize) {
    let dropped = RESEED_LIVE_BUFFER
        .lock()
        .map(|buffer| buffer.dropped())
        .unwrap_or(0);
    let detail = if dropped == 0 {
        "Past data loaded.".to_string()
    } else {
        format!(
            "Past data loaded; {dropped} live display rows omitted during slow reload. Recordings are unchanged."
        )
    };
    set_reseed_status(2, Some(detail));
    let token = RESEED_STATUS_TOKEN.load(Ordering::Relaxed);
    spawn(async move {
        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(5_000).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        if RESEED_STATUS.load(Ordering::Relaxed) == 2
            && RESEED_STATUS_TOKEN.load(Ordering::Relaxed) == token
        {
            set_reseed_status(0, None);
        }
    });
}

pub(super) fn set_reseed_status_failed(message: impl Into<String>) {
    set_reseed_status(3, Some(message.into()));
}

pub(super) fn user_friendly_http_error(err: &str) -> String {
    let lower = err.to_ascii_lowercase();
    if lower.contains("http 502") || lower.contains("502 bad gateway") {
        return "The Ground Station service is temporarily unavailable. Check that the Ground Station is running and try reconnecting.".to_string();
    }
    if lower.contains("http 503") || lower.contains("503 service unavailable") {
        return "The Ground Station service is starting up or overloaded. Wait a moment, then try again.".to_string();
    }
    if lower.contains("http 504") || lower.contains("504 gateway timeout") {
        return "The Ground Station did not respond in time. Check the connection and try again."
            .to_string();
    }
    if lower.contains("http 401") || lower.contains("unauthorized") {
        return "Your session expired. Sign in again to continue.".to_string();
    }
    if lower.contains("http 403") || lower.contains("forbidden") {
        return "You do not have permission to perform this action.".to_string();
    }
    if lower.contains("http 404") || lower.contains("not found") {
        return "The Ground Station is missing a required API endpoint. Check that the backend version matches the frontend.".to_string();
    }
    if lower.contains("http 500") || lower.contains("internal server error") {
        return "The Ground Station backend reported an internal problem. Check the backend logs."
            .to_string();
    }
    if lower.contains("network unreachable") || lower.contains("network is unreachable") {
        return "This device has no network route to the Ground Station (its network or VPN is down). Data reloads when the connection returns.".to_string();
    }
    if lower.contains("(truncated; will retry)") {
        return "The connection to the Ground Station dropped while loading. Retrying.".to_string();
    }
    if lower.contains("request send failed")
        || lower.contains("could not connect")
        || lower.contains("no response within")
        || lower.contains("failed to fetch")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("dns")
        || lower.contains("timed out")
        || lower.contains("timeout")
    {
        return "Could not reach the Ground Station backend. Check the network connection and backend address.".to_string();
    }
    if lower.contains("retired") || lower.contains("verified original applied station domain") {
        return "The connection changed while loading. It will load again once the connection settles.".to_string();
    }
    if lower.contains("error decoding response body")
        || lower.contains("unknown variant")
        || lower.contains("missing field")
    {
        return "The Ground Station sent data this frontend could not read. Check that the frontend and backend versions match.".to_string();
    }
    if lower.contains("invalid json") || lower.contains("expected value") {
        return "The Ground Station sent data this frontend could not read. Check that the frontend and backend versions match.".to_string();
    }
    "The Ground Station request failed. Check the connection and try again.".to_string()
}

pub(super) fn layout_load_error_message(err: &str) -> String {
    format!(
        "Could not load the dashboard layout. {}",
        user_friendly_http_error(err)
    )
}

pub(super) fn reseed_error_message(refresh: bool, err: &str) -> String {
    let detail = user_friendly_http_error(err);
    if refresh {
        format!("Could not refresh past telemetry. Keeping the data already shown. {detail}")
    } else {
        format!("Could not load past telemetry. {detail}")
    }
}

pub(crate) fn reseed_status_note() -> Option<(&'static str, String)> {
    let kind = match RESEED_STATUS.load(Ordering::Relaxed) {
        1 => "info",
        2 => "success",
        3 => "error",
        _ => return None,
    };
    let text = RESEED_STATUS_DETAIL
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(|| match kind {
            "info" => "Getting past data from the Ground Station...".to_string(),
            "success" => "Past data loaded.".to_string(),
            "error" => "Could not get past data from the Ground Station.".to_string(),
            _ => String::new(),
        });
    Some((kind, text))
}

pub(crate) fn reseed_note_banner(
    kind: &'static str,
    note: &str,
    theme: &layout::ThemeConfig,
    margin_bottom: bool,
) -> Element {
    let (background, border, text) = match kind {
        "error" => (
            &theme.error_background,
            &theme.error_border,
            &theme.error_text,
        ),
        "success" => (
            &theme.notification_background,
            &theme.notification_border,
            &theme.notification_text,
        ),
        _ => (&theme.info_background, &theme.info_accent, &theme.info_text),
    };
    let margin = if margin_bottom {
        "margin-bottom:8px;"
    } else {
        ""
    };
    rsx! {
        div { style: "{margin} padding:6px 8px; border-radius:8px; border:1px solid {border}; background:{background}; color:{text}; font-size:11px; line-height:1.35;",
            "{translate_text(note)}"
        }
    }
}

#[cfg(test)]
mod hidden_redraw_tests {
    use super::*;

    #[test]
    fn redraws_wait_for_the_page_to_show() {
        let dirty = AtomicBool::new(false);
        assert!(redraw_now_or_defer(true, &dirty), "visible: redraw at once");
        assert!(!dirty.load(Ordering::Acquire), "nothing left over");
        assert!(!redraw_now_or_defer(false, &dirty), "hidden: no redraw");
        assert!(
            dirty.load(Ordering::Acquire),
            "the redraw waits for the pump, which runs when the page shows"
        );
    }
}

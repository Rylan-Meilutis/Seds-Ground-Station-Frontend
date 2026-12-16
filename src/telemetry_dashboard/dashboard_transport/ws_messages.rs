//! WebSocket message handling and alert acknowledgement merging.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::telemetry_dashboard) fn try_handle_ws_telemetry_message_fast(
    s: &str,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
) -> bool {
    let Ok(msg) = serde_json::from_str::<WsTelemetryIngressMsg>(s) else {
        return false;
    };

    let Ok(permit) = incoming_epoch::PacketPermit::capture(s) else {
        return true;
    };

    note_ws_connected_from_live_message(
        *WS_EPOCH.read(),
        notifications,
        notification_history,
        unread_notification_ids,
    );
    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    note_incoming_ws_message(s.len());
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

            if page_visible {
                mark_live_dashboard_data_dirty();
            } else {
                schedule_hidden_telemetry_ingest();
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

            if page_visible {
                mark_live_dashboard_data_dirty();
            } else {
                schedule_hidden_telemetry_ingest();
            }
        }
    }

    true
}

/// Remove events at or before an operator history clear. Returns whether any left.
pub(in crate::telemetry_dashboard) fn retain_alerts_after(
    alerts: &mut Vec<AlertMsg>,
    cutoff_ms: i64,
) -> bool {
    let before = alerts.len();
    alerts.retain(|alert| alert.timestamp_ms > cutoff_ms);
    alerts.len() != before
}

pub(in crate::telemetry_dashboard) fn drop_cleared_alert_history(
    mut warnings: Signal<Vec<AlertMsg>>,
    mut errors: Signal<Vec<AlertMsg>>,
    cutoff_ms: i64,
) {
    if cutoff_ms <= 0 {
        return;
    }
    for list in [&mut warnings, &mut errors] {
        let mut next = list.read().clone();
        if retain_alerts_after(&mut next, cutoff_ms) {
            list.set(next);
        }
    }
}

#[cfg(test)]
mod cleared_history_tests {
    use super::*;
    #[test]
    fn a_history_clear_drops_only_events_at_or_before_the_cutoff() {
        let alert = |timestamp_ms| AlertMsg {
            timestamp_ms,
            message: "fixture".into(),
            condition: None,
        };
        let mut alerts = vec![alert(90), alert(100), alert(101)];
        assert!(retain_alerts_after(&mut alerts, 100));
        assert_eq!(
            alerts.iter().map(|a| a.timestamp_ms).collect::<Vec<_>>(),
            vec![101]
        );
        assert!(!retain_alerts_after(&mut alerts, 100));
        let ack: AlertAckStateMsg =
            serde_json::from_str(r#"{"warning_ack_timestamp_ms":1,"error_ack_timestamp_ms":2}"#)
                .unwrap();
        assert_eq!(
            ack.history_cleared_through_ms, 0,
            "older stations omit the clear field"
        );
    }
}

#[allow(clippy::too_many_arguments)]
/// The connection whose first shared acknowledgement state was applied.
pub(in crate::telemetry_dashboard) static ALERT_ACK_CONNECTION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// True for the first acknowledgement state on a connection (its identity
/// from `begin_connection`, which starts at 1).
pub(in crate::telemetry_dashboard) fn first_alert_ack_state_on(connection: u64) -> bool {
    ALERT_ACK_CONNECTION.swap(connection, std::sync::atomic::Ordering::Relaxed) != connection
}

/// The station keeps the shared acknowledgements across restarts, so its
/// first state on a connection replaces what this viewer remembered: an older
/// acknowledgement from another station, or one ahead of a station clock that
/// came back behind it, would otherwise hide a new occurrence. Later states on
/// the same connection only move acknowledgements forward.
pub(in crate::telemetry_dashboard) fn merge_remote_alert_ack(
    local_ms: i64,
    station_ms: i64,
    first_on_connection: bool,
) -> i64 {
    if first_on_connection {
        station_ms
    } else {
        local_ms.max(station_ms)
    }
}

pub(in crate::telemetry_dashboard) fn handle_ws_message(
    s: &str,
    condition_connection: u64,
    warnings: Signal<Vec<AlertMsg>>,
    errors: Signal<Vec<AlertMsg>>,
    ack_warning_ts: Signal<i64>,
    ack_error_ts: Signal<i64>,
    remote_alert_acks_enabled: Signal<bool>,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    message_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
    action_policy: Signal<ActionPolicyMsg>,
    recording_status: Signal<RecordingStatusMsg>,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    network_time: Signal<Option<NetworkTimeSync>>,
    launch_clock: Signal<Option<LaunchClockMsg>>,
    network_topology: Signal<NetworkTopologyMsg>,
    warning_event_counter: Signal<u64>,
    error_event_counter: Signal<u64>,
    flight_state: Signal<FlightState>,
    board_status: Signal<Vec<BoardStatusEntry>>,
    rocket_gps: Signal<Option<(f64, f64)>>,
    rocket_gps_altitude_m: Signal<Option<f64>>,
    user_gps: Signal<Option<(f64, f64)>>,
    _user_gps_altitude_m: Signal<Option<f64>>,
) {
    let Ok(permit) = incoming_epoch::PacketPermit::capture(s) else {
        return;
    };
    if permit.check_current().is_err() {
        return;
    }

    if try_handle_ws_telemetry_message_fast(
        s,
        notifications,
        notification_history,
        unread_notification_ids,
    ) {
        return;
    }

    note_ws_connected_from_live_message(
        *WS_EPOCH.read(),
        notifications,
        notification_history,
        unread_notification_ids,
    );
    LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    if status_push::handle_message(s, *WS_EPOCH.peek()) {
        return;
    }
    let mut warnings = warnings;
    let mut errors = errors;
    let mut ack_warning_ts = ack_warning_ts;
    let mut ack_error_ts = ack_error_ts;
    let mut warning_event_counter = warning_event_counter;
    let mut error_event_counter = error_event_counter;
    let remote_alert_acks_enabled = remote_alert_acks_enabled;
    let notifications = notifications;
    let notification_history = notification_history;
    let message_history = message_history;
    let dismissed_notifications = dismissed_notifications;
    let unread_notification_ids = unread_notification_ids;
    let mut action_policy = action_policy;
    let mut recording_status = recording_status;
    let mut fill_targets = fill_targets;
    let mut network_time = network_time;
    let mut launch_clock = launch_clock;
    let mut network_topology = network_topology;
    let mut flight_state = flight_state;
    let mut board_status = board_status;
    let _rocket_gps = rocket_gps;
    let _rocket_gps_altitude_m = rocket_gps_altitude_m;
    let _user_gps = user_gps;

    let Ok(msg) = serde_json::from_str::<WsInMsg>(s) else {
        if serde_json::from_str::<serde_json::Value>(s)
            .ok()
            .and_then(|value| {
                value
                    .get("ty")
                    .and_then(|kind| kind.as_str())
                    .map(|kind| kind == "AlertConditions")
            })
            .unwrap_or(false)
        {
            ALERT_CONDITION_VIEW
                .write()
                .invalidate(condition_connection);
        }
        return;
    };
    note_incoming_ws_message(s.len());
    telemetry_reseed_continuity::synchronize();
    let page_visible = dashboard_page_visible();
    let now_ms = current_wallclock_ms();

    match msg {
        WsInMsg::DashboardReset | WsInMsg::CalibrationChanged => {
            let station_reset = matches!(msg, WsInMsg::DashboardReset);
            GRAPH_HISTORY_GENERATION.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut queue) = TELEMETRY_QUEUE.lock() {
                queue.clear();
            }
            // A station reset blanks the display; a calibration change only
            // reseeds the history (the station sends one on every connect):
            // the cards keep their last values until the reseed and the next
            // live rows replace them.
            if station_reset {
                telemetry_reseed_continuity::retire_display_for_station_reset();
            } else {
                fence_live_values_at_calibration_change();
            }
            bump_seed_epoch();
        }
        WsInMsg::Telemetry(row) => {
            let Some(row) = normalize_live_telemetry_row_for_client_clock(row, now_ms) else {
                return;
            };
            note_incoming_telemetry_rows(1, 0);
            if RESEED_IN_PROGRESS.load(Ordering::Relaxed)
                && let Ok(mut v) = RESEED_LIVE_BUFFER.lock()
            {
                v.push(row.clone());
            }

            // Queue telemetry for UI batch flush
            if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
                if !q.bind(&permit) {
                    return;
                }
                q.push_back(row);
                trim_telemetry_queue_to_live_window(&mut q);
            }

            if page_visible {
                mark_live_dashboard_data_dirty();
            } else {
                schedule_hidden_telemetry_ingest();
            }
        }

        WsInMsg::TelemetryBatch(batch) => {
            if batch.is_empty() {
                return;
            }
            let batch: Vec<TelemetryRow> = batch
                .into_iter()
                .filter_map(|row| normalize_live_telemetry_row_for_client_clock(row, now_ms))
                .collect();
            if batch.is_empty() {
                return;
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
                    return;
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

            if page_visible {
                mark_live_dashboard_data_dirty();
            } else {
                schedule_hidden_telemetry_ingest();
            }
        }

        WsInMsg::FlightState(st) => {
            if *FLIGHT_STATE_DETAIL.peek() != st.detail {
                *FLIGHT_STATE_DETAIL.write() = st.detail;
            }
            set_signal_if_changed(&mut flight_state, st.state);
        }

        WsInMsg::MissionPhase(phase) => {
            if MISSION_PHASE.peek().as_ref() != Some(&phase) {
                *MISSION_PHASE.write() = Some(phase);
            }
        }

        WsInMsg::FlightMaxima(maxima) => {
            if *FLIGHT_MAXIMA.peek() != maxima {
                *FLIGHT_MAXIMA.write() = maxima;
            }
        }

        WsInMsg::FcEstimator(status) => {
            if fc_estimator_notice::FC_ESTIMATOR.peek().as_ref() != Some(&status) {
                *fc_estimator_notice::FC_ESTIMATOR.write() = Some(status);
            }
        }

        WsInMsg::IgtStatus(status) => {
            igt::apply_status(status);
        }

        WsInMsg::ProximityLock(status) => {
            proximity_lock::apply_status(status);
        }

        WsInMsg::LaunchClock(clock) => {
            set_signal_if_changed(&mut launch_clock, Some(clock));
        }

        WsInMsg::Warning(w) => {
            let mut v = { warnings.read().clone() };
            if push_alert_deduped(&mut v, w) {
                warnings.set(v);
                let next = {
                    let current = *warning_event_counter.read();
                    current.saturating_add(1)
                };
                warning_event_counter.set(next);
            }
        }

        WsInMsg::Error(e) => {
            let mut v = { errors.read().clone() };
            if push_alert_deduped(&mut v, e) {
                errors.set(v);
                let next = {
                    let current = *error_event_counter.read();
                    current.saturating_add(1)
                };
                error_event_counter.set(next);
            }
        }

        WsInMsg::SessionChanged => crate::app::session_view::session_changed(),
        WsInMsg::DisconnectionNotesChanged => {
            super::network::disconnection_notes::condition_row::refresh()
        }
        WsInMsg::AlertReviewsChanged => occurrence_reviews::refresh(),
        WsInMsg::AlertConditions(snapshot) => {
            ALERT_CONDITION_VIEW
                .write()
                .ingest(condition_connection, snapshot);
        }
        WsInMsg::AlertAckState(ack_state) => {
            // A station-wide history clear applies to every viewer, acks or not.
            drop_cleared_alert_history(warnings, errors, ack_state.history_cleared_through_ms);
            if *remote_alert_acks_enabled.read() {
                let first = first_alert_ack_state_on(condition_connection);
                let next_warning_ack = merge_remote_alert_ack(
                    *ack_warning_ts.read(),
                    ack_state.warning_ack_timestamp_ms,
                    first,
                );
                if next_warning_ack != *ack_warning_ts.read() {
                    ack_warning_ts.set(next_warning_ack);
                }
                let next_error_ack = merge_remote_alert_ack(
                    *ack_error_ts.read(),
                    ack_state.error_ack_timestamp_ms,
                    first,
                );
                if next_error_ack != *ack_error_ts.read() {
                    ack_error_ts.set(next_error_ack);
                }
            }
        }

        WsInMsg::BoardStatus(status) => {
            set_signal_if_changed(&mut board_status, status.boards);
        }

        WsInMsg::NetworkTopology(topology) => {
            note_network_topology_received();
            set_signal_if_changed(&mut network_topology, topology);
        }

        WsInMsg::Notifications(list) => {
            apply_notifications_snapshot(
                list,
                notifications,
                notification_history,
                dismissed_notifications,
                unread_notification_ids,
                false,
            );
        }

        WsInMsg::Notification(event) => {
            apply_notifications_snapshot(
                vec![event],
                notifications,
                notification_history,
                dismissed_notifications,
                unread_notification_ids,
                page_visible,
            );
        }

        WsInMsg::Messages(list) => {
            apply_messages_snapshot(list, message_history);
        }

        WsInMsg::BoardAbort(snapshot) => {
            let snapshot = snapshot.reconciled(&BOARD_ABORT_SIGNAL.read(), *WS_EPOCH.peek());
            let mut blocked = action_policy.read().clone();
            snapshot.constrain_launch_policy(&mut blocked);
            set_signal_if_changed(&mut action_policy, blocked);
            abort_press::watch_progress(&snapshot);
            let mut signal = BOARD_ABORT_SIGNAL.signal();
            set_signal_if_changed(&mut signal, snapshot);
        }
        WsInMsg::ActionPolicy(mut policy) => {
            clear_command_feedback_latches();
            BOARD_ABORT_SIGNAL
                .read()
                .constrain_launch_policy(&mut policy);
            set_signal_if_changed(&mut action_policy, policy);
        }

        WsInMsg::StationModeChanged(change) => {
            note_station_mode_changed(change);
        }

        WsInMsg::FillTargets(targets) => {
            set_signal_if_changed(&mut fill_targets, Some(targets));
        }

        WsInMsg::RecordingStatus(status) => {
            set_signal_if_changed(&mut recording_status, status);
        }

        WsInMsg::NetworkTime(t) => {
            GRAPH_CLOCK_OFFSET_MS.store(
                current_wallclock_ms().saturating_sub(t.timestamp_ms),
                Ordering::Relaxed,
            );
            let next = NetworkTimeSync {
                network_ms: t.timestamp_ms,
                received_mono_ms: monotonic_now_ms(),
            };
            let changed = {
                let current = network_time.read();
                current
                    .as_ref()
                    .is_none_or(|value| value.network_ms != next.network_ms)
            };
            if changed {
                network_time.set(Some(next));
            }
        }
    }
}

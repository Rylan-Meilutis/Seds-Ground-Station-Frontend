//! Seeding the dashboard from the station database.
use super::*;

// ------------------------------
// Seed telemetry/alerts/gps
// ------------------------------
#[allow(clippy::too_many_arguments)]
pub(in crate::telemetry_dashboard) async fn seed_from_db(
    warnings: &mut Signal<Vec<AlertMsg>>,
    errors: &mut Signal<Vec<AlertMsg>>,
    notifications: &mut Signal<Vec<PersistentNotification>>,
    notification_history: &mut Signal<Vec<PersistentNotification>>,
    message_history: &mut Signal<Vec<PersistentNotification>>,
    dismissed_notifications: &mut Signal<Vec<DismissedNotification>>,
    unread_notification_ids: &mut Signal<Vec<u64>>,
    action_policy: &mut Signal<ActionPolicyMsg>,
    recording_status: &mut Signal<RecordingStatusMsg>,
    fill_targets: &mut Signal<Option<FillTargetsConfig>>,
    network_time: &mut Signal<Option<NetworkTimeSync>>,
    launch_clock: &mut Signal<Option<LaunchClockMsg>>,
    network_topology: &mut Signal<NetworkTopologyMsg>,
    board_status: &mut Signal<Vec<BoardStatusEntry>>,
    rocket_gps: &mut Signal<Option<(f64, f64)>>,
    rocket_gps_altitude_m: &mut Signal<Option<f64>>,
    _user_gps: &mut Signal<Option<(f64, f64)>>,
    _user_gps_altitude_m: &mut Signal<Option<f64>>,
    ack_warning_ts: &mut Signal<i64>,
    ack_error_ts: &mut Signal<i64>,
    alive: Arc<AtomicBool>,
) -> Result<(), SeedError> {
    load_graph_history_floor();
    let continuity = telemetry_reseed_continuity::begin_seed()
        .ok_or_else(|| SeedError::Failed("Telemetry source identity is unavailable".into()))?;
    let graph_generation = GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed);
    log!("[seed] seed_from_db entered");
    struct ReseedGuard;
    impl Drop for ReseedGuard {
        fn drop(&mut self) {
            RESEED_IN_PROGRESS.store(false, Ordering::Relaxed);
            if let Ok(mut v) = RESEED_LIVE_BUFFER.lock() {
                v.clear();
            }
            charts_cache_cancel_reseed_build();
            log!("[seed] seed_from_db exiting");
        }
    }
    RESEED_IN_PROGRESS.store(true, Ordering::Relaxed);
    if let Ok(mut v) = RESEED_LIVE_BUFFER.lock() {
        v.clear();
    }
    charts_cache_begin_reseed_build();
    let _reseed_guard = ReseedGuard;

    fn merge_db_and_live(
        db_rows: Vec<TelemetryRow>,
        live_rows: Vec<TelemetryRow>,
    ) -> Vec<TelemetryRow> {
        merge_reseed_with_local_rows(db_rows, live_rows)
    }

    let queue_snapshot = || -> Vec<TelemetryRow> {
        if let Ok(q) = TELEMETRY_QUEUE.lock() {
            if q.current() {
                q.iter().cloned().collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        }
    };

    if !alive.load(Ordering::Relaxed) {
        return Ok(());
    }

    // ---- Telemetry history (/api/recent) ----
    let existing_rows_before_seed = UI_TELEMETRY_STORE
        .lock()
        .ok()
        .map(|store| store.rows.len())
        .unwrap_or(0);
    if let Ok(mut rows) = RESEED_HISTORY_BRIDGE.lock() {
        rows.clear();
    }
    // A reseed whose owner was retired mid-flight (WebSocket reconnect,
    // display clear, clock reset, station/account change) is superseded, not
    // failed: its rows must not be applied, and the watcher reseeds with the
    // current owner. Treating it as success left the cleared display unfilled.
    let superseded = || {
        graph_generation != GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed)
            || !continuity.current()
    };
    let mut telemetry_failure: Option<String> = None;
    if existing_rows_before_seed == 0 {
        set_reseed_status_running();
    }
    log!(
        "[seed] /api/recent begin existing_rows_before_seed={}",
        existing_rows_before_seed
    );
    match fetch_recent_rows_for_reseed(&continuity).await {
        Ok(mut list) => {
            if !alive.load(Ordering::Relaxed) {
                return Ok(());
            }
            if superseded() {
                log!("[debug] [seed] /api/recent rows belong to a retired owner; not applied");
                return Err(SeedError::Superseded);
            }

            sort_rows(&mut list);
            prune_history(&mut list);
            list = compact_rows_for_ui(list);
            // Only actual local ingress in the original local domain can be
            // a floor; restored offline/database rows never gain provenance.
            let local_rows = UI_TELEMETRY_STORE
                .lock()
                .ok()
                .map(|store| store.live_snapshot())
                .unwrap_or_default();
            list = merge_reseed_with_local_rows(list, local_rows);
            log!("[seed] /api/recent ok compacted_rows={}", list.len());

            // Capture rows that arrived while reseed was running and keep them.
            // Existing visible rows may be restored offline cache, so successful
            // /api/recent responses replace them instead of merging stale data.
            let mut live_rows = queue_snapshot();
            if !live_rows.is_empty() {
                sort_rows(&mut live_rows);
                prune_history(&mut live_rows);
                live_rows = compact_rows_for_ui(live_rows);
                log!("[seed] /api/recent merging queued_rows={}", live_rows.len());
                list = merge_db_and_live(list, live_rows);
            }

            // Build reseed cache in a double buffer while active cache keeps live updates.
            const RESEED_INGEST_CHUNK: usize = 1024;
            for chunk in list.chunks(RESEED_INGEST_CHUNK) {
                data_chart::charts_cache_reseed_ingest_rows(chunk);
                cooperative_yield().await;
                if superseded() {
                    log!("[debug] [seed] owner retired while building the reseed cache");
                    return Err(SeedError::Superseded);
                }
            }

            // Replay queued rows into reseed cache as a second safety net.
            let post_reset_queued_rows = queue_snapshot();
            for chunk in post_reset_queued_rows.chunks(RESEED_INGEST_CHUNK) {
                data_chart::charts_cache_reseed_ingest_rows(chunk);
            }
            if !post_reset_queued_rows.is_empty() {
                list = merge_reseed_with_local_rows(list, post_reset_queued_rows);
            }

            // Replay live rows received during reseed build.
            let reseed_live_rows = if let Ok(mut v) = RESEED_LIVE_BUFFER.lock() {
                v.take_rows()
            } else {
                Vec::new()
            };
            if !reseed_live_rows.is_empty() {
                for chunk in reseed_live_rows.chunks(RESEED_INGEST_CHUNK) {
                    data_chart::charts_cache_reseed_ingest_rows(chunk);
                }
                list = merge_reseed_with_local_rows(list, reseed_live_rows);
            }

            // Atomically swap the prepared reseed cache in. Empty /api/recent
            // means empty history and should clear stale offline data.
            if superseded() {
                log!("[debug] [seed] owner retired before the reseed swap");
                return Err(SeedError::Superseded);
            }
            charts_cache_finish_reseed_build();
            charts_cache_request_refit();
            log!("[seed] applying reseed rows={}", list.len());
            if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
                store.replace_from_reseed(&list);
                rocket_gps.set(store.latest_rocket_gps());
                rocket_gps_altitude_m.set(store.latest_rocket_gps_altitude_m());
            }
            reseed_latest_telemetry(&list);
            rebuild_chart_cache_from_visible_rows();
            bump_render_epoch();
            persist_cached_telemetry_rows(&list);
            LAST_TELEMETRY_CACHE_PERSIST_MS.store(current_wallclock_ms(), Ordering::Relaxed);
            if !list.is_empty() {
                DASHBOARD_HAS_CONNECTED.store(true, Ordering::Relaxed);
            }
            set_reseed_status_ok(list.len());
        }
        Err(err) if alive.load(Ordering::Relaxed) && superseded() => {
            log!("[debug] [seed] /api/recent superseded by a newer owner ({err})");
            return Err(SeedError::Superseded);
        }
        Err(err) => {
            log!("[seed] /api/recent failed: {err}");
            if existing_rows_before_seed == 0 {
                set_reseed_status_failed(reseed_error_message(false, &err));
                return Err(SeedError::Failed(format!("telemetry reseed failed: {err}")));
            }
            set_reseed_status_failed(reseed_error_message(true, &err));
            log!("telemetry reseed failed (keeping existing history; will retry): {err}");
            // Alerts and status below still load; the watcher retries the
            // history so the gap is filled once the link recovers.
            telemetry_failure = Some(format!("telemetry reseed failed: {err}"));
        }
    }

    if !alive.load(Ordering::Relaxed) {
        return Ok(());
    }

    // ---- Alerts history (/api/alerts) ----
    if let Ok(mut alerts) = http_get_json::<Vec<AlertDto>>("/api/alerts?minutes=20").await {
        if !alive.load(Ordering::Relaxed) {
            return Ok(());
        }

        let max_ts = alerts.iter().map(|a| a.timestamp_ms).max().unwrap_or(0);
        let current_ack_warning_ts = *ack_warning_ts.read();
        let current_ack_error_ts = *ack_error_ts.read();
        let prev_ack = current_ack_warning_ts.max(current_ack_error_ts);
        if prev_ack > 0 && max_ts > 0 && max_ts < prev_ack - HISTORY_MS {
            ack_warning_ts.set(0);
            ack_error_ts.set(0);
        }

        alerts.sort_by_key(|a| -a.timestamp_ms);

        let mut w = Vec::<AlertMsg>::new();
        let mut e = Vec::<AlertMsg>::new();
        for a in alerts {
            match a.severity.as_str() {
                "warning" => w.push(AlertMsg {
                    timestamp_ms: a.timestamp_ms,
                    message: a.message,
                    condition: a.condition,
                }),
                "error" => e.push(AlertMsg {
                    timestamp_ms: a.timestamp_ms,
                    message: a.message,
                    condition: a.condition,
                }),
                _ => {}
            }
        }
        normalize_alert_list(&mut w);
        normalize_alert_list(&mut e);
        warnings.set(w);
        errors.set(e);
    }

    if let Ok(list) = http_get_json::<Vec<PersistentNotification>>("/api/notifications").await
        && alive.load(Ordering::Relaxed)
    {
        apply_notifications_snapshot(
            list,
            *notifications,
            *notification_history,
            *dismissed_notifications,
            *unread_notification_ids,
            false,
        );
    }

    if let Ok(list) = http_get_json::<Vec<PersistentNotification>>("/api/messages").await
        && alive.load(Ordering::Relaxed)
    {
        apply_messages_snapshot(list, *message_history);
    }

    if let Ok(mut policy) = http_get_json::<ActionPolicyMsg>("/api/action_policy").await
        && alive.load(Ordering::Relaxed)
    {
        clear_command_feedback_latches();
        BOARD_ABORT_SIGNAL
            .read()
            .constrain_launch_policy(&mut policy);
        set_action_policy(action_policy, policy);
    }

    if let Ok(targets) = http_get_json::<FillTargetsConfig>("/api/fill_targets").await
        && alive.load(Ordering::Relaxed)
    {
        fill_targets.set(Some(targets));
    }

    if let Ok(clock) = http_get_json::<LaunchClockMsg>("/api/launch_clock").await
        && alive.load(Ordering::Relaxed)
    {
        launch_clock.set(Some(clock));
    }

    if let Ok(status) = http_get_json::<BoardStatusMsg>("/api/boards").await
        && alive.load(Ordering::Relaxed)
    {
        board_status.set(status.boards);
    }

    if let Ok(topology) = http_get_json::<NetworkTopologyMsg>("/api/network_topology").await
        && alive.load(Ordering::Relaxed)
    {
        note_network_topology_received();
        network_topology.set(topology);
    }

    if let Ok(status) = http_get_json::<RecordingStatusMsg>("/api/recording_status").await
        && alive.load(Ordering::Relaxed)
    {
        recording_status.set(status);
    }

    if let Ok(nt) = http_get_json::<NetworkTimeMsg>("/api/network_time").await
        && alive.load(Ordering::Relaxed)
    {
        network_time.set(Some(NetworkTimeSync {
            network_ms: nt.timestamp_ms,
            received_mono_ms: monotonic_now_ms(),
        }));
    }

    if !alive.load(Ordering::Relaxed) {
        return Ok(());
    }

    match telemetry_failure {
        Some(error) => Err(SeedError::Failed(error)),
        None => Ok(()),
    }
}

/// Why a reseed did not complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum SeedError {
    /// A newer owner retired this reseed while it ran (expected; logged at
    /// debug). Its rows are discarded and the newest owner reseeds.
    Superseded,
    /// The station could not provide the history (network, HTTP, payload).
    Failed(String),
}

impl std::fmt::Display for SeedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SeedError::Superseded => f.write_str("superseded by a newer reseed owner"),
            SeedError::Failed(error) => f.write_str(error),
        }
    }
}

/// How one requested reseed epoch ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum EpochOutcome {
    Completed,
    /// A newer epoch was requested; the watcher runs that one next.
    Replaced,
    /// The dashboard unmounted.
    Stopped,
    Failed(String),
}

/// Real failures retried per epoch before giving up until the next request
/// (the next WebSocket connect requests one).
pub(in crate::telemetry_dashboard) const RESEED_ATTEMPTS: u32 = 3;
/// Back-to-back supersessions retried at once with the new owner before
/// they count as a failure (owner churn that never settles).
pub(in crate::telemetry_dashboard) const RESEED_SUPERSEDED_RETRIES: u32 = 4;
pub(in crate::telemetry_dashboard) const RESEED_RETRY_BASE_MS: u64 = 1_000;
pub(in crate::telemetry_dashboard) const RESEED_RETRY_CAP_MS: u64 = 8_000;

/// Runs one reseed epoch: retries real failures with jittered backoff,
/// re-runs a superseded reseed at once with the current owner, and yields to
/// a newer epoch as soon as one is requested so the newest reseed completes.
pub(in crate::telemetry_dashboard) async fn run_seed_epoch<S, SF, W, WF>(
    epoch: u64,
    mut seed: S,
    current_epoch: impl Fn() -> u64,
    alive: impl Fn() -> bool,
    mut wait: W,
    mut jitter: impl FnMut() -> f64,
) -> EpochOutcome
where
    S: FnMut() -> SF,
    SF: std::future::Future<Output = Result<(), SeedError>>,
    W: FnMut(u64) -> WF,
    WF: std::future::Future<Output = ()>,
{
    let mut backoff = link_resilience::ReconnectBackoff::new(RESEED_RETRY_BASE_MS);
    let (mut attempt, mut failures, mut superseded) = (0u32, 0u32, 0u32);
    loop {
        attempt += 1;
        log!("[seed] epoch={epoch} attempt={attempt} starting seed_from_db");
        let error = match seed().await {
            Ok(()) => {
                log!("[seed] epoch={epoch} attempt={attempt} completed");
                return EpochOutcome::Completed;
            }
            Err(error) => error,
        };
        if !alive() {
            return EpochOutcome::Stopped;
        }
        let newest = current_epoch();
        if newest != epoch {
            log!(
                "[debug] [seed] epoch={epoch} attempt={attempt} replaced by epoch={newest} ({error})"
            );
            return EpochOutcome::Replaced;
        }
        let error = match error {
            SeedError::Superseded if superseded < RESEED_SUPERSEDED_RETRIES => {
                superseded += 1;
                log!(
                    "[debug] [seed] epoch={epoch} attempt={attempt} superseded by an owner change; reseeding with the current owner"
                );
                continue;
            }
            SeedError::Superseded => {
                format!("reseed superseded {superseded} times in a row by owner changes")
            }
            SeedError::Failed(error) => error,
        };
        superseded = 0;
        failures += 1;
        log!("[seed] epoch={epoch} attempt={attempt} failed: {error}");
        if failures >= RESEED_ATTEMPTS {
            return EpochOutcome::Failed(error);
        }
        wait(backoff.next_delay_ms(RESEED_RETRY_CAP_MS, jitter())).await;
        if !alive() {
            return EpochOutcome::Stopped;
        }
        if current_epoch() != epoch {
            return EpochOutcome::Replaced;
        }
    }
}

#[cfg(test)]
#[path = "seed_epoch_tests.rs"]
mod seed_epoch_tests;

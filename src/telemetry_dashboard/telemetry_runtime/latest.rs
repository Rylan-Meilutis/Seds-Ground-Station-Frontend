//! Latest-value caches, sender activity and dashboard trends.
use super::*;

pub(in crate::telemetry_dashboard) static UI_TELEMETRY_STORE: Lazy<Mutex<UiTelemetryStore>> =
    Lazy::new(|| Mutex::new(UiTelemetryStore::default()));

pub(in crate::telemetry_dashboard) static LATEST_TELEMETRY: Lazy<
    Mutex<HashMap<LatestTelemetryKey, LatestTelemetrySample>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

pub(in crate::telemetry_dashboard) static LATEST_TELEMETRY_BY_TYPE: Lazy<
    Mutex<HashMap<TelemetryTextId, LatestTelemetrySample>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

/// Tests that write `LATEST_TELEMETRY`/`_BY_TYPE` (or the display filters'
/// latest values) and read them back hold this exclusively.
/// `reset_latest_telemetry` clears every key, so one test's reset wipes
/// rows another test running in parallel just inserted. A failed test
/// poisons nothing: the guard is recovered so others still run.
#[cfg(test)]
static LATEST_TELEMETRY_TEST_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[cfg(test)]
pub(in crate::telemetry_dashboard) fn latest_telemetry_test_guard()
-> std::sync::RwLockWriteGuard<'static, ()> {
    LATEST_TELEMETRY_TEST_LOCK
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Taken shared, for their duration, by the app paths that replace the
/// latest values or the display filters wholesale (a station URL change
/// clearing the history, a cache restore, a reseed, a filter choice), which
/// many tests reach without meaning to: they wait for a test holding
/// [`latest_telemetry_test_guard`] instead of wiping its rows mid-test.
#[cfg(test)]
pub(in crate::telemetry_dashboard) fn latest_telemetry_shared_test_guard()
-> std::sync::RwLockReadGuard<'static, ()> {
    LATEST_TELEMETRY_TEST_LOCK
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(in crate::telemetry_dashboard) static TELEMETRY_PACKET_COUNTS_BY_SENDER: Lazy<
    Mutex<HashMap<TelemetryTextId, u64>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(in crate::telemetry_dashboard) struct SenderTelemetryActivity {
    pub(in crate::telemetry_dashboard) last_mono_ms: i64,
    pub(in crate::telemetry_dashboard) ws_epoch: u64,
}

pub(in crate::telemetry_dashboard) static TELEMETRY_ACTIVITY_BY_SENDER: Lazy<
    Mutex<HashMap<TelemetryTextId, SenderTelemetryActivity>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

pub(in crate::telemetry_dashboard) static LAST_TELEMETRY_CACHE_PERSIST_MS: AtomicI64 =
    AtomicI64::new(0);

pub(in crate::telemetry_dashboard) static RESTORED_TELEMETRY_CACHE_NEEDS_CHART_REBUILD: AtomicBool =
    AtomicBool::new(false);

pub(in crate::telemetry_dashboard) static TELEMETRY_RETENTION_MS: AtomicU64 =
    AtomicU64::new(DEFAULT_TELEMETRY_RETENTION_MS);

pub(in crate::telemetry_dashboard) static TELEMETRY_VIEW_WINDOW_MS: AtomicU64 =
    AtomicU64::new(DEFAULT_TELEMETRY_VIEW_WINDOW_MS);

pub(crate) fn telemetry_history_retention_ms() -> i64 {
    TELEMETRY_RETENTION_MS.load(Ordering::Relaxed) as i64
}

pub(crate) fn telemetry_view_window_ms() -> i64 {
    TELEMETRY_VIEW_WINDOW_MS.load(Ordering::Relaxed) as i64
}

/// Sorts telemetry rows into a stable UI presentation order.
pub(in crate::telemetry_dashboard) fn sort_rows(rows: &mut [TelemetryRow]) {
    rows.sort_by(|a, b| {
        telemetry_row_received_ms(a)
            .cmp(&telemetry_row_received_ms(b))
            .then_with(|| a.timestamp_ms.cmp(&b.timestamp_ms))
            .then_with(|| a.sender_id.cmp(&b.sender_id))
            .then_with(|| a.data_type.cmp(&b.data_type))
    });
}

/// Trims a telemetry vector down to the retained history window.
pub(in crate::telemetry_dashboard) fn prune_history(rows: &mut Vec<TelemetryRow>) {
    if let Some(last_received_ms) = rows.iter().map(telemetry_row_received_ms).max() {
        let cutoff = last_received_ms - telemetry_history_retention_ms();
        rows.retain(|row| telemetry_row_received_ms(row) >= cutoff);
        sort_rows(rows);
    }
}

/// Compacts raw telemetry rows down to the newest row per UI bucket.
pub(in crate::telemetry_dashboard) fn compact_rows_for_ui(
    rows: Vec<TelemetryRow>,
) -> Vec<TelemetryRow> {
    let mut by_key: HashMap<(TelemetryTextId, TelemetryTextId, i64), TelemetryRow> = HashMap::new();
    for row in rows {
        let bucket = telemetry_row_received_ms(&row).div_euclid(UI_ROW_BUCKET_MS);
        let key = (
            row.interned_data_type_id(),
            row.interned_sender_id(),
            bucket,
        );
        by_key.insert(key, row);
    }
    let mut out: Vec<TelemetryRow> = by_key.into_values().collect();
    sort_rows(&mut out);
    prune_history(&mut out);
    out
}

/// Local observations are a display floor, not newly received samples. REST
/// wins exact ties; sorting before the existing compactor makes newer rows win.
pub(in crate::telemetry_dashboard) fn merge_reseed_with_local_rows(
    db_rows: Vec<TelemetryRow>,
    mut local_rows: Vec<TelemetryRow>,
) -> Vec<TelemetryRow> {
    local_rows.extend(db_rows);
    sort_rows(&mut local_rows);
    compact_rows_for_ui(local_rows)
}

/// Rebuilds the latest-row indexes from a full telemetry snapshot.
pub(in crate::telemetry_dashboard) fn reset_latest_telemetry(rows: &[TelemetryRow]) {
    if let Ok(mut latest) = LATEST_TELEMETRY.lock()
        && let Ok(mut latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock()
    {
        latest.clear();
        latest_by_type.clear();
        for row in rows {
            update_latest_telemetry_locked(&mut latest, &mut latest_by_type, row);
        }
    }
    display_filter::reseed_latest(rows);
    reset_telemetry_packet_counts(rows);
}

/// Inserts a batch of rows into the latest-row indexes under a single lock.
pub(in crate::telemetry_dashboard) fn update_latest_telemetry_batch(rows: &[TelemetryRow]) {
    if let Ok(mut latest) = LATEST_TELEMETRY.lock()
        && let Ok(mut latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock()
    {
        let arrival_mono_ms = monotonic_now_ms() as i64;
        for row in rows {
            update_latest_telemetry_with_provenance(
                &mut latest,
                &mut latest_by_type,
                row,
                Some(arrival_mono_ms),
            );
        }
    }
    display_filter::observe_live_rows(rows);
    note_sender_packet_count_batch(rows);
}

/// Monotonic time of the last calibration change (`CalibrationChanged`).
/// Values received live before it were computed with the old calibration.
pub(in crate::telemetry_dashboard) static CALIBRATION_FENCE_MONO_MS: AtomicI64 =
    AtomicI64::new(i64::MIN);

/// A calibration change: live values received until now keep showing (never
/// a blank card) but no longer outrank the station's snapshot.
pub(in crate::telemetry_dashboard) fn fence_live_values_at_calibration_change() {
    CALIBRATION_FENCE_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.demote_live_rows();
    }
}

// History snapshots must not roll back values received live while they load.
#[cfg(test)]
pub(in crate::telemetry_dashboard) fn rebuild_latest_preserving_live(
    latest: &mut HashMap<LatestTelemetryKey, LatestTelemetrySample>,
    latest_by_type: &mut HashMap<TelemetryTextId, LatestTelemetrySample>,
    rows: &[TelemetryRow],
    now_mono_ms: i64,
) {
    rebuild_latest_preserving_live_since(latest, latest_by_type, rows, now_mono_ms, i64::MIN);
}

/// [`rebuild_latest_preserving_live`] after a calibration change at
/// `fence_mono_ms`: a value received live before it is the old calibration's,
/// so the snapshot's value for its stream wins; it stays shown only where the
/// snapshot has none (a card never blanks for a reseed).
pub(in crate::telemetry_dashboard) fn rebuild_latest_preserving_live_since(
    latest: &mut HashMap<LatestTelemetryKey, LatestTelemetrySample>,
    latest_by_type: &mut HashMap<TelemetryTextId, LatestTelemetrySample>,
    rows: &[TelemetryRow],
    now_mono_ms: i64,
    fence_mono_ms: i64,
) {
    let received_live = |sample: &LatestTelemetrySample| {
        sample
            .live_received_mono_ms
            .is_some_and(|received| received <= now_mono_ms)
    };
    let known_live = |sample: &LatestTelemetrySample| {
        received_live(sample)
            && sample
                .live_received_mono_ms
                .is_some_and(|received| received > fence_mono_ms)
    };
    let before_fence =
        |sample: &LatestTelemetrySample| received_live(sample) && !known_live(sample);
    let live: Vec<_> = latest
        .iter()
        .filter(|(_, sample)| known_live(sample))
        .map(|(key, sample)| (key.clone(), sample.clone()))
        .collect();
    let live_by_type: Vec<_> = latest_by_type
        .iter()
        .filter(|(_, sample)| known_live(sample))
        .map(|(key, sample)| (*key, sample.clone()))
        .collect();
    let floor: Vec<_> = latest
        .iter()
        .filter(|(_, sample)| before_fence(sample))
        .map(|(key, sample)| (key.clone(), sample.clone()))
        .collect();
    let floor_by_type: Vec<_> = latest_by_type
        .iter()
        .filter(|(_, sample)| before_fence(sample))
        .map(|(key, sample)| (*key, sample.clone()))
        .collect();
    latest.clear();
    latest_by_type.clear();
    for row in rows {
        update_latest_telemetry_locked(latest, latest_by_type, row);
    }
    for (key, sample) in floor {
        latest.entry(key).or_insert(sample);
    }
    for (key, sample) in floor_by_type {
        latest_by_type.entry(key).or_insert(sample);
    }
    let keep_original = |original: &LatestTelemetrySample,
                         candidate: Option<&LatestTelemetrySample>| {
        candidate.is_none_or(|next| {
            next.received_timestamp_ms < original.received_timestamp_ms
                || (next.received_timestamp_ms == original.received_timestamp_ms
                    && next.timestamp_ms == original.timestamp_ms
                    && next.sender_id == original.sender_id
                    && next.values == original.values
                    && next.over_range == original.over_range
                    && next.over_range_low == original.over_range_low)
        })
    };
    for (key, original) in live {
        if keep_original(&original, latest.get(&key)) {
            latest.insert(key, original);
        }
    }
    for (key, original) in live_by_type {
        if keep_original(&original, latest_by_type.get(&key)) {
            latest_by_type.insert(key, original);
        }
    }
}

pub(in crate::telemetry_dashboard) fn reseed_latest_telemetry(rows: &[TelemetryRow]) {
    #[cfg(test)]
    let _latest = latest_telemetry_shared_test_guard();
    if let Ok(mut latest) = LATEST_TELEMETRY.lock()
        && let Ok(mut latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock()
    {
        rebuild_latest_preserving_live_since(
            &mut latest,
            &mut latest_by_type,
            rows,
            monotonic_now_ms() as i64,
            CALIBRATION_FENCE_MONO_MS.load(Ordering::Relaxed),
        );
    }
    display_filter::reseed_latest(rows);
    reset_telemetry_packet_counts(rows);
}

pub(in crate::telemetry_dashboard) fn reset_telemetry_packet_counts(rows: &[TelemetryRow]) {
    if let Ok(mut counts) = TELEMETRY_PACKET_COUNTS_BY_SENDER.lock() {
        counts.clear();
        for row in rows {
            let sender_id = row.interned_sender_id();
            if !sender_id.is_empty() {
                *counts.entry(sender_id).or_insert(0) += 1;
            }
        }
    }
}

pub(in crate::telemetry_dashboard) fn note_sender_packet_count_batch(rows: &[TelemetryRow]) {
    if let Ok(mut counts) = TELEMETRY_PACKET_COUNTS_BY_SENDER.lock() {
        for row in rows {
            let sender_id = row.interned_sender_id();
            if !sender_id.is_empty() {
                *counts.entry(sender_id).or_insert(0) += 1;
            }
        }
    }
}

pub(in crate::telemetry_dashboard) fn note_sender_telemetry_activity_batch(rows: &[TelemetryRow]) {
    let now_ms = monotonic_now_ms() as i64;
    let ws_epoch = *WS_EPOCH.read();
    if let Ok(mut activity) = TELEMETRY_ACTIVITY_BY_SENDER.lock() {
        for row in rows {
            let sender_id = row.interned_sender_id();
            if sender_id.is_empty() {
                continue;
            }
            activity.insert(
                sender_id,
                SenderTelemetryActivity {
                    last_mono_ms: now_ms,
                    ws_epoch,
                },
            );
        }
    }
}

pub(in crate::telemetry_dashboard) fn ingest_telemetry_rows_into_runtime_caches_with_chart_mode(
    rows: Vec<TelemetryRow>,
    charts_live_enabled: bool,
) -> Option<RocketPositionUpdate> {
    if rows.is_empty() {
        return None;
    }

    note_sender_telemetry_activity_batch(&rows);
    update_latest_telemetry_batch(&rows);
    if charts_live_enabled {
        data_chart::charts_cache_ingest_rows(&rows);
    } else {
        data_chart::charts_cache_store_rows_for_later(&rows);
    }
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.apply_live_rows(rows);
        return Some((
            store.latest_rocket_gps(),
            store.latest_rocket_gps_altitude_m(),
        ));
    }
    None
}

#[cfg(test)]
pub(in crate::telemetry_dashboard) fn ingest_telemetry_rows_profile_only(
    rows: Vec<TelemetryRow>,
) -> Option<RocketPositionUpdate> {
    if rows.is_empty() {
        return None;
    }

    update_latest_telemetry_batch(&rows);
    for row in &rows {
        charts_cache_ingest_row(row);
    }
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.apply_rows(rows);
        return Some((
            store.latest_rocket_gps(),
            store.latest_rocket_gps_altitude_m(),
        ));
    }
    None
}

#[allow(dead_code)]
pub(in crate::telemetry_dashboard) fn stale_sender_telemetry_for_epoch(
    activity: &HashMap<TelemetryTextId, SenderTelemetryActivity>,
    ws_epoch: u64,
    now_ms: i64,
    stale_limit_ms: i64,
    active_recent_limit_ms: i64,
) -> Vec<String> {
    if stale_limit_ms <= 0 || active_recent_limit_ms <= 0 {
        return Vec::new();
    }

    let mut current_epoch_senders = 0_usize;
    let mut active_sender_present = false;
    let mut stale_senders = Vec::new();

    for (sender_id, entry) in activity.iter() {
        if entry.ws_epoch != ws_epoch || sender_id.is_empty() {
            continue;
        }
        current_epoch_senders += 1;
        let idle_ms = now_ms.saturating_sub(entry.last_mono_ms);
        if idle_ms <= active_recent_limit_ms {
            active_sender_present = true;
        } else if idle_ms >= stale_limit_ms {
            stale_senders.push(resolve_telemetry_text(*sender_id).to_string());
        }
    }

    if active_sender_present && current_epoch_senders >= 2 {
        stale_senders.sort();
        stale_senders
    } else {
        Vec::new()
    }
}

#[allow(dead_code)]
pub(in crate::telemetry_dashboard) fn stale_sender_telemetry_for_current_ws_epoch(
    now_ms: i64,
    stale_limit_ms: i64,
    active_recent_limit_ms: i64,
) -> Vec<String> {
    let ws_epoch = *WS_EPOCH.read();
    let Ok(activity) = TELEMETRY_ACTIVITY_BY_SENDER.lock() else {
        return Vec::new();
    };
    stale_sender_telemetry_for_epoch(
        &activity,
        ws_epoch,
        now_ms,
        stale_limit_ms,
        active_recent_limit_ms,
    )
}

pub(crate) fn latest_rocket_gps_from_store() -> Option<(f64, f64)> {
    UI_TELEMETRY_STORE
        .lock()
        .ok()
        .and_then(|store| store.latest_rocket_gps())
}

pub(crate) fn latest_rocket_gps_altitude_m_from_store() -> Option<f64> {
    UI_TELEMETRY_STORE
        .lock()
        .ok()
        .and_then(|store| store.latest_rocket_gps_altitude_m())
}

/// Applies latest-row replacement rules while both latest-row maps are already locked.
pub(in crate::telemetry_dashboard) fn update_latest_telemetry_locked(
    latest: &mut HashMap<LatestTelemetryKey, LatestTelemetrySample>,
    latest_by_type: &mut HashMap<TelemetryTextId, LatestTelemetrySample>,
    row: &TelemetryRow,
) {
    update_latest_telemetry_with_provenance(latest, latest_by_type, row, None);
}

pub(in crate::telemetry_dashboard) fn update_latest_telemetry_with_provenance(
    latest: &mut HashMap<LatestTelemetryKey, LatestTelemetrySample>,
    latest_by_type: &mut HashMap<TelemetryTextId, LatestTelemetrySample>,
    row: &TelemetryRow,
    live_received_mono_ms: Option<i64>,
) {
    let row_received_ms = telemetry_row_received_ms(row);
    let data_type_id = row.interned_data_type_id();
    let sender_id = row.interned_sender_id();
    let key = LatestTelemetryKey::new(data_type_id, sender_id);
    let should_replace = latest.get(&key).is_none_or(|existing| {
        live_received_mono_ms.is_some()
            || (existing.live_received_mono_ms.is_none()
                && existing.received_timestamp_ms <= row_received_ms)
    });
    let should_replace_type = latest_by_type.get(&data_type_id).is_none_or(|existing| {
        live_received_mono_ms.is_some()
            || (existing.live_received_mono_ms.is_none()
                && existing.received_timestamp_ms <= row_received_ms)
    });
    if !should_replace && !should_replace_type {
        return;
    }

    let values = Arc::<[Option<f32>]>::from(row.values.clone());
    if should_replace {
        latest.insert(
            key,
            LatestTelemetrySample {
                timestamp_ms: row.timestamp_ms,
                received_timestamp_ms: row_received_ms,
                live_received_mono_ms,
                data_type: data_type_id,
                sender_id,
                values: values.clone(),
                over_range: row.over_range,
                over_range_low: row.over_range_low,
            },
        );
    }

    if should_replace_type {
        latest_by_type.insert(
            data_type_id,
            LatestTelemetrySample {
                timestamp_ms: row.timestamp_ms,
                received_timestamp_ms: row_received_ms,
                live_received_mono_ms,
                data_type: data_type_id,
                sender_id,
                values,
                over_range: row.over_range,
                over_range_low: row.over_range_low,
            },
        );
    }
}

pub(in crate::telemetry_dashboard) fn normalize_alert_list(alerts: &mut Vec<AlertMsg>) {
    let mut seen = HashSet::<(i64, String, Option<alert_conditions::ConditionLink>)>::new();
    alerts.retain(|alert| {
        seen.insert((
            alert.timestamp_ms,
            alert.message.clone(),
            alert.condition.clone(),
        ))
    });
    alerts.sort_by_key(|alert| -alert.timestamp_ms);
    if alerts.len() > 500 {
        alerts.truncate(500);
    }
}

pub(in crate::telemetry_dashboard) fn push_alert_deduped(
    alerts: &mut Vec<AlertMsg>,
    next: AlertMsg,
) -> bool {
    if alerts.iter().any(|existing| {
        existing.timestamp_ms == next.timestamp_ms
            && existing.message == next.message
            && existing.condition == next.condition
    }) {
        return false;
    }
    alerts.push(next);
    normalize_alert_list(alerts);
    true
}

/// The channel's own value counts as live this long when the layout's
/// stand-in names no `after_ms`.
const STAND_IN_AFTER_MS: i64 = 2_000;

/// The layout stand-in active now for `index` of (`data_type`, `sender_id`):
/// the channel has had no finite value for `after_ms` and the source has one
/// that is fresher. Returns the source (data type, sender, index).
fn active_stand_in(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<(String, String, usize)> {
    let stand_ins = crate::telemetry_dashboard::flight::vehicle_bindings::stand_ins();
    let now = crate::telemetry_dashboard::clock::current_wallclock_ms();
    for s in stand_ins.iter().filter(|s| {
        s.channel.data_type == data_type
            && s.channel.index == index
            && match (sender_id, s.channel.sender_id.as_deref()) {
                (Some(want), Some(have)) => want == have,
                (None, _) | (_, None) => true,
            }
    }) {
        let after = s.after_ms.map_or(STAND_IN_AFTER_MS, |ms| ms as i64);
        let own = latest_telemetry_row_raw(data_type, s.channel.sender_id.as_deref().or(sender_id));
        let own_live = own.as_ref().is_some_and(|r| {
            now.saturating_sub(r.received_timestamp_ms) <= after
                && r.values
                    .get(index)
                    .copied()
                    .flatten()
                    .is_some_and(f32::is_finite)
        });
        if own_live {
            return None;
        }
        let Some(src) =
            latest_telemetry_row_raw(&s.source.data_type, s.source.sender_id.as_deref())
        else {
            continue;
        };
        let fresh = now.saturating_sub(src.received_timestamp_ms) <= after;
        let finite = src
            .values
            .get(s.source.index)
            .copied()
            .flatten()
            .is_some_and(f32::is_finite);
        if fresh && finite {
            return Some((src.data_type.clone(), src.sender_id.clone(), s.source.index));
        }
    }
    None
}

/// Returns the latest telemetry row for a given data type and optional
/// sender. A layout stand-in fills a silent channel from its source: the
/// row keeps the asked-for data type but carries the source's sender, value
/// and times (display only).
pub(crate) fn latest_telemetry_row(
    data_type: &str,
    sender_id: Option<&str>,
) -> Option<TelemetryRow> {
    let row = latest_telemetry_row_raw(data_type, sender_id);
    let stand_ins = crate::telemetry_dashboard::flight::vehicle_bindings::stand_ins();
    let indices: Vec<usize> = stand_ins
        .iter()
        .filter(|s| s.channel.data_type == data_type)
        .map(|s| s.channel.index)
        .collect();
    for index in indices {
        if let Some((src_type, src_sender, src_index)) =
            active_stand_in(data_type, sender_id, index)
        {
            let src = latest_telemetry_row_raw(&src_type, Some(&src_sender))?;
            let mut values = row.as_ref().map(|r| r.values.clone()).unwrap_or_default();
            if values.len() <= index {
                values.resize(index + 1, None);
            }
            for (i, v) in values.iter_mut().enumerate() {
                *v = if i == index {
                    src.values.get(src_index).copied().flatten()
                } else {
                    None
                };
            }
            return Some(TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: src.timestamp_ms,
                received_timestamp_ms: src.received_timestamp_ms,
                data_type: data_type.to_string(),
                data_type_id: intern_telemetry_text(data_type),
                sender_id: src.sender_id.clone(),
                sender_id_id: src.sender_id_id,
                values,
            });
        }
    }
    row
}

fn latest_telemetry_row_raw(data_type: &str, sender_id: Option<&str>) -> Option<TelemetryRow> {
    let data_type_id = intern_telemetry_text(data_type);
    match sender_id {
        Some(sender_id) => {
            let sender_id = intern_telemetry_text(sender_id);
            if let Ok(latest) = LATEST_TELEMETRY.lock() {
                latest
                    .get(&LatestTelemetryKey::new(data_type_id, sender_id))
                    .map(|sample| TelemetryRow {
                        over_range: sample.over_range,
                        over_range_low: sample.over_range_low,
                        source_timestamp_ms: None,
                        timestamp_ms: sample.timestamp_ms,
                        received_timestamp_ms: sample.received_timestamp_ms,
                        data_type: resolve_telemetry_text(sample.data_type).to_string(),
                        data_type_id: sample.data_type,
                        sender_id: resolve_telemetry_text(sample.sender_id).to_string(),
                        sender_id_id: sample.sender_id,
                        values: sample.values.as_ref().to_vec(),
                    })
            } else {
                None
            }
        }
        None => {
            if let Ok(latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock() {
                latest_by_type
                    .get(&data_type_id)
                    .map(|sample| TelemetryRow {
                        over_range: sample.over_range,
                        over_range_low: sample.over_range_low,
                        source_timestamp_ms: None,
                        timestamp_ms: sample.timestamp_ms,
                        received_timestamp_ms: sample.received_timestamp_ms,
                        data_type: resolve_telemetry_text(sample.data_type).to_string(),
                        data_type_id: sample.data_type,
                        sender_id: resolve_telemetry_text(sample.sender_id).to_string(),
                        sender_id_id: sample.sender_id,
                        values: sample.values.as_ref().to_vec(),
                    })
            } else {
                None
            }
        }
    }
}

/// The latest row of every sender of a data type.
pub(crate) fn latest_telemetry_rows_of_type(data_type: &str) -> Vec<TelemetryRow> {
    let data_type_id = intern_telemetry_text(data_type);
    let senders: Vec<TelemetryTextId> = LATEST_TELEMETRY
        .lock()
        .map(|latest| {
            latest
                .values()
                .filter(|sample| sample.data_type == data_type_id)
                .map(|sample| sample.sender_id)
                .collect()
        })
        .unwrap_or_default();
    senders
        .into_iter()
        .filter_map(|sender| {
            latest_telemetry_row(data_type, Some(resolve_telemetry_text(sender).as_ref()))
        })
        .collect()
}

/// Returns a single channel from the latest telemetry row for the given key.
pub(crate) fn latest_telemetry_value(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<f32> {
    latest_telemetry_value_direct(data_type, sender_id, index)
        .or_else(|| fallback_latest_telemetry_value(data_type, sender_id, index))
}

/// A single channel of the latest row as a view shows it: an over-range
/// channel is [`Reading::OverRange`](over_range::Reading), never the
/// previous number.
pub(crate) fn latest_telemetry_reading(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> over_range::Reading {
    use over_range::Reading;
    let data_type_id = intern_telemetry_text(data_type);
    let read = |sample: &LatestTelemetrySample| {
        Reading::of(
            &sample.values,
            sample.over_range,
            sample.over_range_low,
            index,
        )
    };
    let reading = match sender_id {
        Some(sender_id) => {
            let key = LatestTelemetryKey::new(data_type_id, intern_telemetry_text(sender_id));
            LATEST_TELEMETRY
                .lock()
                .ok()
                .and_then(|latest| latest.get(&key).map(read))
        }
        None => LATEST_TELEMETRY_BY_TYPE
            .lock()
            .ok()
            .and_then(|latest| latest.get(&data_type_id).map(read)),
    };
    match reading {
        Some(reading @ Reading::OverRange(_)) => reading,
        _ => latest_telemetry_value(data_type, sender_id, index)
            .map_or(Reading::Missing, Reading::Value),
    }
}

/// Uses the same ingress/store lifetime as Data; never samples component renders.
pub(crate) fn dashboard_trend_samples(
    data_type: &str,
    sender: &str,
    index: usize,
    aggregate: bool,
) -> Vec<dashboard_history::Sample> {
    if let Some((src_type, src_sender, src_index)) =
        active_stand_in(data_type, (!sender.is_empty()).then_some(sender), index)
    {
        return dashboard_trend_samples_raw(&src_type, &src_sender, src_index, aggregate);
    }
    dashboard_trend_samples_raw(data_type, sender, index, aggregate)
}

fn dashboard_trend_samples_raw(
    data_type: &str,
    sender: &str,
    index: usize,
    aggregate: bool,
) -> Vec<dashboard_history::Sample> {
    let Ok(store) = UI_TELEMETRY_STORE.lock() else {
        return Vec::new();
    };
    let data_type = intern_telemetry_text(data_type);
    let sender = if sender.is_empty() {
        None
    } else {
        Some(intern_telemetry_text(sender))
    };
    store.dashboard_history.matching_samples(
        |&(kind, source, channel)| {
            kind == data_type && sender.is_none_or(|sender| sender == source) && index == channel
        },
        aggregate,
    )
}

pub(in crate::telemetry_dashboard) fn observe_dashboard_launch(
    session: String,
    anchor: Option<i64>,
    test_fire: bool,
) {
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store
            .dashboard_history
            .observe_launch(session, anchor, test_fire);
    }
}

pub(in crate::telemetry_dashboard) fn dashboard_launch_window() -> Option<(i64, i64)> {
    UI_TELEMETRY_STORE
        .lock()
        .ok()
        .and_then(|store| store.dashboard_history.launch)
}

pub(crate) fn telemetry_channel_minmax(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<(f32, f32)> {
    if let Some((src_type, src_sender, src_index)) = active_stand_in(data_type, sender_id, index) {
        return telemetry_channel_minmax_raw(&src_type, Some(&src_sender), src_index);
    }
    telemetry_channel_minmax_raw(data_type, sender_id, index)
}

fn telemetry_channel_minmax_raw(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<(f32, f32)> {
    let Ok(mut store) = UI_TELEMETRY_STORE.lock() else {
        return None;
    };
    let data_type_id = intern_telemetry_text(data_type);
    let sender_id = sender_id.map(intern_telemetry_text);
    store.channel_minmax(data_type_id, sender_id, index)
}

pub(in crate::telemetry_dashboard) fn latest_telemetry_value_direct(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<f32> {
    if let Some((src_type, src_sender, src_index)) = active_stand_in(data_type, sender_id, index) {
        return latest_telemetry_value_direct_raw(&src_type, Some(&src_sender), src_index);
    }
    latest_telemetry_value_direct_raw(data_type, sender_id, index)
}

fn latest_telemetry_value_direct_raw(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<f32> {
    let data_type_id = intern_telemetry_text(data_type);
    match sender_id {
        Some(sender_id) => {
            let sender_id = intern_telemetry_text(sender_id);
            if let Ok(latest) = LATEST_TELEMETRY.lock() {
                latest
                    .get(&LatestTelemetryKey::new(data_type_id, sender_id))
                    .and_then(|row| row.values.get(index).copied().flatten())
            } else {
                None
            }
        }
        None => {
            if let Ok(latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock() {
                latest_by_type
                    .get(&data_type_id)
                    .and_then(|row| row.values.get(index).copied().flatten())
            } else {
                None
            }
        }
    }
}

pub(in crate::telemetry_dashboard) fn fallback_latest_telemetry_value(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<f32> {
    let _ = (data_type, sender_id, index);
    None
}

use super::*;

pub(super) type RocketPositionUpdate = (Option<(f64, f64)>, Option<f64>);

// Live telemetry runtime.
//
// This include keeps the high-rate data path out of the dashboard component:
// queue trimming, live/latest caches, chart ingestion, persistence snapshots,
// and the focused unit tests for those behaviors live here.

pub const HISTORY_MS: i64 = 60_000 * 20; // default 20 minutes

// default 20 minutes
pub(super) const DEFAULT_TELEMETRY_RETENTION_MS: u64 = HISTORY_MS as u64;

pub(super) const DEFAULT_TELEMETRY_VIEW_WINDOW_MS: u64 = HISTORY_MS as u64;

pub(super) const MIN_TELEMETRY_HISTORY_MS: u64 = 5 * 60_000;

pub(super) const MAX_TELEMETRY_HISTORY_MS: u64 = 60 * 60_000;

pub(crate) const MIN_TELEMETRY_HISTORY_MINUTES: u64 = MIN_TELEMETRY_HISTORY_MS / 60_000;

pub(crate) const MAX_TELEMETRY_HISTORY_MINUTES: u64 = MAX_TELEMETRY_HISTORY_MS / 60_000;

pub(crate) const TELEMETRY_HISTORY_PRESET_MINUTES: [u64; 5] = [5, 10, 20, 30, 60];

pub(super) const UI_ROW_BUCKET_MS: i64 = 20; // Match chart bucket width in data_chart.rs.

// Match chart bucket width in data_chart.rs.
pub(super) const STARTUP_SEED_DELAY_MS: u64 = 1_200;

pub(super) const MAX_TELEMETRY_QUEUE: usize = 120_000;

pub(super) const MIN_TELEMETRY_QUEUE: usize = 64;

pub(super) const MAX_TELEMETRY_QUEUE_LATENCY_MS: f64 = 2_000.0;

pub(super) const TELEMETRY_QUEUE_TARGET_LATENCY_MS: f64 = 500.0;

pub(super) const MAX_TELEMETRY_DRAIN_ROWS: usize = 4_096;

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct UiRowKey {
    pub(super) bucket: i64,
    pub(super) data_type: TelemetryTextId,
    pub(super) sender_id: TelemetryTextId,
}

#[derive(Clone, Eq, PartialEq, Hash)]
pub(super) struct LatestTelemetryKey {
    pub(super) data_type: TelemetryTextId,
    pub(super) sender_id: TelemetryTextId,
}

#[derive(Clone)]
pub(super) struct LatestTelemetrySample {
    pub(super) timestamp_ms: i64,
    pub(super) received_timestamp_ms: i64,
    // Internal provenance only; never serialized into packets or recordings.
    pub(super) live_received_mono_ms: Option<i64>,
    pub(super) data_type: TelemetryTextId,
    pub(super) sender_id: TelemetryTextId,
    pub(super) values: Arc<[Option<f32>]>,
    // ADC over-range bits of the row (see `over_range`); an over-range
    // value is null in `values` and must not show a stale number.
    pub(super) over_range: u32,
    pub(super) over_range_low: u32,
}

#[cfg(test)]
mod backward_clock_latest_tests {
    use super::*;
    fn row(received: i64, value: f32) -> TelemetryRow {
        let mut row = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: received,
            received_timestamp_ms: received,
            data_type: "KG1000".into(),
            sender_id: "DAQ".into(),
            data_type_id: Default::default(),
            sender_id_id: Default::default(),
            values: vec![Some(value)],
        };
        row.refresh_interned_ids();
        row
    }
    #[test]
    fn future_history_cannot_freeze_or_replace_fresh_live_after_wall_clock_backstep() {
        let mut latest = HashMap::new();
        let mut by_type = HashMap::new();
        let future = row(2_000_000, 100.0);
        let live = row(1_000_000, 25.0);
        update_latest_telemetry_locked(&mut latest, &mut by_type, &future);
        update_latest_telemetry_with_provenance(&mut latest, &mut by_type, &live, Some(500));
        assert_eq!(
            by_type[&live.interned_data_type_id()].values.as_ref(),
            &[Some(25.0)]
        );
        let mut current_domain_history = vec![future.clone()];
        discard_future_display_history(&mut current_domain_history, 1_000_000);
        rebuild_latest_preserving_live(&mut latest, &mut by_type, &current_domain_history, 600);
        assert_eq!(
            by_type[&live.interned_data_type_id()].values.as_ref(),
            &[Some(25.0)]
        );
        // A second live receipt wins even when the CLIENT wall clock also moves backward.
        let newer = row(500_000, 26.0);
        update_latest_telemetry_with_provenance(&mut latest, &mut by_type, &newer, Some(700));
        assert_eq!(
            by_type[&live.interned_data_type_id()].values.as_ref(),
            &[Some(26.0)]
        );
        assert_eq!(
            latest.values().next().unwrap().received_timestamp_ms,
            500_000
        );
        // An explicit domain replacement, not an elapsed freshness timer,
        // retires old live provenance. New-domain historical rows may seed.
        latest.clear();
        by_type.clear();
        rebuild_latest_preserving_live(&mut latest, &mut by_type, &[future], 3_000);
        assert_eq!(
            by_type[&live.interned_data_type_id()].values.as_ref(),
            &[Some(100.0)]
        );
    }
}

#[cfg(test)]
mod chart_placement_latest_tests {
    use super::*;
    /// Chart history placement spreads a radio burst back to its source
    /// spacing; the latest-value readout must still show the newest value
    /// with its true receipt time, so its age is the real age.
    #[test]
    fn burst_placement_leaves_latest_value_and_age_true() {
        let received = 1_700_000_400_000;
        let rows: Vec<_> = (0..5)
            .map(|i| {
                let mut row = TelemetryRow {
                    over_range: 0,
                    over_range_low: 0,
                    source_timestamp_ms: Some(received - 900 + i * 200),
                    timestamp_ms: received,
                    received_timestamp_ms: received,
                    data_type: "PLACEMENT_LATEST_TEST".into(),
                    sender_id: "FC".into(),
                    data_type_id: Default::default(),
                    sender_id_id: Default::default(),
                    values: vec![Some(i as f32)],
                };
                row.refresh_interned_ids();
                row
            })
            .collect();
        // Same order as the live ingest: latest values, then chart history.
        update_latest_telemetry_batch(&rows);
        data_chart::charts_cache_ingest_rows(&rows);
        let latest = latest_telemetry_row("PLACEMENT_LATEST_TEST", Some("FC")).unwrap();
        assert_eq!(latest.values, vec![Some(4.0)]);
        assert_eq!(latest.received_timestamp_ms, received);
    }
}

#[cfg(test)]
mod reseed_continuity_tests {
    use super::*;
    fn row(time: i64, value: f32) -> TelemetryRow {
        let mut row = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: Some(time),
            timestamp_ms: time,
            received_timestamp_ms: time,
            data_type: "KG1000".into(),
            sender_id: "DAQ".into(),
            data_type_id: Default::default(),
            sender_id_id: Default::default(),
            values: vec![Some(value)],
        };
        row.refresh_interned_ids();
        row
    }
    #[test]
    fn old_snapshot_preserves_live_history_extrema_and_original_receipt_after_quiet_reconnect() {
        let old = row(1000, 1.);
        let live = row(4000, 441.);
        let mut store = UiTelemetryStore::default();
        store.apply_live_rows(vec![live.clone()]);
        let merged = merge_reseed_with_local_rows(vec![old], store.live_snapshot());
        store.replace_from_reseed(&merged);
        assert_eq!(store.snapshot(), merged);
        assert_eq!(store.live_snapshot(), vec![live.clone()]);
        assert_eq!(
            store.channel_minmax(
                live.interned_data_type_id(),
                Some(live.interned_sender_id()),
                0
            ),
            Some((1., 441.))
        );
        assert!(
            store
                .dashboard_history
                .samples(
                    &(live.interned_data_type_id(), live.interned_sender_id(), 0),
                    false
                )
                .iter()
                .any(|point| point.value == 441.)
        );
        let mut latest = HashMap::new();
        let mut by_type = HashMap::new();
        update_latest_telemetry_with_provenance(&mut latest, &mut by_type, &live, Some(100));
        rebuild_latest_preserving_live(&mut latest, &mut by_type, &merged, 60_000);
        let kept = by_type.get(&live.interned_data_type_id()).unwrap();
        assert_eq!(kept.values.as_ref(), &[Some(441.)]);
        assert_eq!(kept.received_timestamp_ms, 4000);
        assert_eq!(kept.live_received_mono_ms, Some(100));
    }
    #[test]
    fn newer_and_changed_equal_time_rest_win_without_becoming_live() {
        for rest in [row(4020, 442.), row(4000, 442.)] {
            let live = row(4000, 441.);
            let mut store = UiTelemetryStore::default();
            store.apply_live_rows(vec![live.clone()]);
            let merged = merge_reseed_with_local_rows(vec![rest.clone()], store.live_snapshot());
            store.replace_from_reseed(&merged);
            assert_eq!(store.snapshot().last(), Some(&rest));
            assert!(!store.live_snapshot().contains(&rest));
            let mut latest = HashMap::new();
            let mut by_type = HashMap::new();
            update_latest_telemetry_with_provenance(&mut latest, &mut by_type, &live, Some(100));
            rebuild_latest_preserving_live(&mut latest, &mut by_type, &merged, 60_000);
            let current = &by_type[&live.interned_data_type_id()];
            assert_eq!(current.values.as_ref(), &[Some(442.)]);
            assert_eq!(current.live_received_mono_ms, None);
        }
    }
    #[test]
    fn equal_time_value_from_another_sender_cannot_inherit_live_provenance() {
        let live = row(4000, 441.);
        let mut rest = live.clone();
        rest.sender_id = "ZZZ_OTHER".into();
        rest.refresh_interned_ids();
        let mut latest = HashMap::new();
        let mut by_type = HashMap::new();
        update_latest_telemetry_with_provenance(&mut latest, &mut by_type, &live, Some(100));
        let merged = merge_reseed_with_local_rows(vec![rest.clone()], vec![live.clone()]);
        rebuild_latest_preserving_live(&mut latest, &mut by_type, &merged, 60_000);
        let current = &by_type[&rest.interned_data_type_id()];
        assert_eq!(current.sender_id, rest.interned_sender_id());
        assert_eq!(current.live_received_mono_ms, None);
        assert_eq!(
            latest
                [&LatestTelemetryKey::new(live.interned_data_type_id(), live.interned_sender_id())]
                .live_received_mono_ms,
            Some(100)
        );
    }
    #[test]
    fn gps_position_and_altitude_follow_same_reseed_winner_as_values() {
        let gps = |time, lat, alt| {
            let mut value = row(time, lat);
            value.data_type = "GPS".into();
            value.values = vec![Some(lat), Some(-78.), Some(alt)];
            value.refresh_interned_ids();
            value
        };
        let mut store = UiTelemetryStore::default();
        let live = gps(4000, 43., 1000.);
        store.apply_live_rows(vec![live.clone()]);
        let rows = merge_reseed_with_local_rows(vec![gps(1000, 42., 10.)], store.live_snapshot());
        store.replace_from_reseed(&rows);
        assert_eq!(store.latest_rocket_gps(), Some((43., -78.)));
        assert_eq!(store.latest_rocket_gps_altitude_m(), Some(1000.));
        let rows = merge_reseed_with_local_rows(vec![gps(4020, 44., 2000.)], store.live_snapshot());
        store.replace_from_reseed(&rows);
        assert_eq!(store.latest_rocket_gps(), Some((44., -78.)));
        assert_eq!(store.latest_rocket_gps_altitude_m(), Some(2000.));
        assert!(
            !store
                .live_snapshot()
                .iter()
                .any(|row| row.received_timestamp_ms == 4020)
        );
    }
    #[test]
    fn restored_offline_future_rows_never_form_a_local_ingress_floor() {
        let mut store = UiTelemetryStore::default();
        store.replace_from_rows(&[row(500_000, 999.)]);
        assert!(store.live_snapshot().is_empty());
        let restored = merge_reseed_with_local_rows(vec![row(1000, 1.)], store.live_snapshot());
        store.replace_from_reseed(&restored);
        assert_eq!(store.snapshot(), vec![row(1000, 1.)]);
        assert!(store.live_snapshot().is_empty());
    }
    #[test]
    fn repeated_reseed_reindexes_without_duplicate_extrema_or_lost_provenance() {
        let mut store = UiTelemetryStore::default();
        let live = row(4000, 441.);
        store.apply_live_rows(vec![live.clone()]);
        for _ in 0..3 {
            let merged = merge_reseed_with_local_rows(vec![row(1000, 1.)], store.live_snapshot());
            store.replace_from_reseed(&merged);
            assert_eq!(store.live_snapshot(), vec![live.clone()]);
            assert_eq!(
                store.channel_minmax(live.interned_data_type_id(), None, 0),
                Some((1., 441.))
            );
        }
        store.replace_from_reseed(&[]);
        assert!(store.snapshot().is_empty());
        assert_eq!(
            store.channel_minmax(live.interned_data_type_id(), None, 0),
            None
        );
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub(super) struct ChannelMinMaxKey {
    pub(super) data_type: TelemetryTextId,
    pub(super) sender_id: TelemetryTextId,
    pub(super) index: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct OrderedTelemetryValue(f32);

impl Eq for OrderedTelemetryValue {}

impl PartialOrd for OrderedTelemetryValue {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedTelemetryValue {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl LatestTelemetryKey {
    /// Builds the cache key used for latest-row tracking.
    pub(super) fn new(data_type: TelemetryTextId, sender_id: TelemetryTextId) -> Self {
        Self {
            data_type,
            sender_id,
        }
    }
}

#[derive(Clone)]
pub(super) struct StoredUiRow {
    pub(super) row: TelemetryRow,
    // Local ingress evidence only. This is NOT backend-instance attestation.
    pub(super) locally_received_live: bool,
    // Temporary in-place reseed bookkeeping; never serialized or a clock.
    pub(super) seen_in_reseed: bool,
}

impl std::ops::Deref for StoredUiRow {
    type Target = TelemetryRow;
    fn deref(&self) -> &Self::Target {
        &self.row
    }
}

#[derive(Default)]
pub(super) struct UiTelemetryStore {
    pub(super) dashboard_history:
        dashboard_history::History<(TelemetryTextId, TelemetryTextId, usize)>,
    pub(super) rows: BTreeMap<UiRowKey, StoredUiRow>,
    // Index only valid GPS values. Fill-only sessions must not walk every
    // retained DAQ row twice on every UI drain looking for nonexistent GPS.
    pub(super) gps_positions: BTreeMap<UiRowKey, (f64, f64)>,
    pub(super) gps_altitudes: BTreeMap<UiRowKey, f64>,
    pub(super) channel_values: HashMap<ChannelMinMaxKey, BTreeMap<OrderedTelemetryValue, usize>>,
    pub(super) channel_minmax_cache: HashMap<ChannelMinMaxKey, (f32, f32)>,
    pub(super) channel_minmax_dirty: bool,
}

impl UiTelemetryStore {
    /// Replaces the compacted UI store with a fresh telemetry snapshot.
    pub(super) fn replace_from_rows(&mut self, rows: &[TelemetryRow]) {
        self.rows.clear();
        self.gps_positions.clear();
        self.gps_altitudes.clear();
        self.channel_values.clear();
        self.channel_minmax_cache.clear();
        self.channel_minmax_dirty = true;
        self.apply_rows(rows.iter().cloned());
    }

    /// Inserts rows into the compacted UI store, keeping only the newest row per bucket.
    pub(super) fn apply_rows<I>(&mut self, rows: I)
    where
        I: IntoIterator<Item = TelemetryRow>,
    {
        self.apply_rows_with_origin(rows, Some(false));
    }
    pub(super) fn apply_live_rows(&mut self, rows: Vec<TelemetryRow>) {
        self.apply_rows_with_origin(rows, Some(true));
    }
    pub(super) fn live_snapshot(&self) -> Vec<TelemetryRow> {
        self.rows
            .values()
            .filter(|entry| entry.locally_received_live)
            .map(|entry| entry.row.clone())
            .collect()
    }
    pub(super) fn replace_from_reseed(&mut self, rows: &[TelemetryRow]) {
        // Reuse the existing map. No copied payload/key ledger is required to
        // retain provenance only when the ORIGINAL row wins the replacement.
        for entry in self.rows.values_mut() {
            entry.seen_in_reseed = false;
        }
        self.gps_positions.clear();
        self.gps_altitudes.clear();
        self.channel_values.clear();
        self.channel_minmax_cache.clear();
        self.channel_minmax_dirty = true;
        self.apply_rows_with_origin(rows.iter().cloned(), None);
        self.rows.retain(|_, entry| entry.seen_in_reseed);
    }
    pub(super) fn apply_rows_with_origin<I>(&mut self, rows: I, live_origin: Option<bool>)
    where
        I: IntoIterator<Item = TelemetryRow>,
    {
        let mut newest_received_ms = None::<i64>;
        for row in rows {
            for (index, value) in row.values.iter().enumerate() {
                let key = (row.interned_data_type_id(), row.interned_sender_id(), index);
                if let Some(value) = value {
                    self.dashboard_history.record_source(
                        key,
                        dashboard_history::Sample {
                            time: row.timestamp_ms,
                            value: *value,
                            segment: 0,
                        },
                        row.source_timestamp_ms,
                    );
                } else {
                    self.dashboard_history.gap(&key);
                }
            }
            // The UI only needs one representative row per bucket/sender/type tuple.
            newest_received_ms = Some(
                newest_received_ms.map_or(telemetry_row_received_ms(&row), |current| {
                    current.max(telemetry_row_received_ms(&row))
                }),
            );
            let key = UiRowKey {
                bucket: telemetry_row_received_ms(&row).div_euclid(UI_ROW_BUCKET_MS),
                data_type: row.interned_data_type_id(),
                sender_id: row.interned_sender_id(),
            };
            igt::observe_row(&row);
            if let Some(position) = row_to_gps(&row) {
                self.gps_positions.insert(key.clone(), position);
            } else {
                self.gps_positions.remove(&key);
            }
            if let Some(altitude) = row_to_gps_altitude_m(&row) {
                self.gps_altitudes.insert(key.clone(), altitude);
            } else {
                self.gps_altitudes.remove(&key);
            }
            let previous = self.rows.remove(&key);
            let locally_received_live = live_origin.unwrap_or_else(|| {
                previous
                    .as_ref()
                    .is_some_and(|entry| entry.locally_received_live && entry.row == row)
            });
            if let Some(previous) = previous
                && previous.seen_in_reseed
            {
                self.index_channel_values(&previous, false);
            }
            self.index_channel_values(&row, true);
            self.rows.insert(
                key,
                StoredUiRow {
                    row,
                    locally_received_live,
                    seen_in_reseed: true,
                },
            );
        }
        self.channel_minmax_dirty = true;

        if let Some(newest_received_ms) = newest_received_ms {
            self.prune_history_from(newest_received_ms);
        }
    }

    /// Drops buckets that are older than the retained history window.
    #[allow(dead_code)]
    pub(super) fn prune_history(&mut self) {
        let newest_received_ms = self
            .rows
            .values()
            .map(|entry| telemetry_row_received_ms(entry))
            .max();
        let Some(newest_received_ms) = newest_received_ms else {
            return;
        };
        self.prune_history_from(newest_received_ms);
    }

    pub(super) fn prune_history_from(&mut self, newest_received_ms: i64) {
        let min_received_ms = newest_received_ms - telemetry_history_retention_ms();
        let mut pruned_any = false;
        while self
            .rows
            .first_key_value()
            .is_some_and(|(_, row)| telemetry_row_received_ms(row) < min_received_ms)
        {
            if let Some((key, row)) = self.rows.pop_first() {
                self.gps_positions.remove(&key);
                self.gps_altitudes.remove(&key);
                if row.seen_in_reseed {
                    self.index_channel_values(&row, false);
                }
            }
            pruned_any = true;
        }
        if pruned_any {
            self.channel_minmax_dirty = true;
        }
    }

    /// Returns the compacted UI store as a sorted vector.
    pub(super) fn snapshot(&self) -> Vec<TelemetryRow> {
        self.rows.values().map(|entry| entry.row.clone()).collect()
    }

    /// Returns whether the compacted UI store currently has any rows.
    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Returns up to the newest `limit` rows from the compacted UI store.
    pub(super) fn snapshot_tail(&self, limit: usize) -> Vec<TelemetryRow> {
        let take = self.rows.len().min(limit);
        self.rows
            .values()
            .rev()
            .take(take)
            .map(|entry| entry.row.clone())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }

    /// Returns the newest rocket GPS coordinates currently present in the compacted store.
    pub(super) fn latest_rocket_gps(&self) -> Option<(f64, f64)> {
        self.gps_positions.last_key_value().map(|(_, value)| *value)
    }

    /// The newest rocket fix with its receive time (ms, the UI bucket start).
    pub(super) fn latest_rocket_gps_with_time(&self) -> Option<((f64, f64), i64)> {
        self.gps_positions
            .last_key_value()
            .map(|(key, value)| (*value, key.bucket.saturating_mul(UI_ROW_BUCKET_MS)))
    }

    /// Returns the newest rocket GPS altitude currently present in the compacted store.
    pub(super) fn latest_rocket_gps_altitude_m(&self) -> Option<f64> {
        self.gps_altitudes.last_key_value().map(|(_, value)| *value)
    }

    pub(super) fn channel_minmax(
        &mut self,
        data_type: TelemetryTextId,
        sender_id: Option<TelemetryTextId>,
        index: usize,
    ) -> Option<(f32, f32)> {
        self.rebuild_channel_minmax_cache_if_dirty();
        let key = ChannelMinMaxKey {
            data_type,
            sender_id: sender_id.unwrap_or(TelemetryTextId::EMPTY),
            index,
        };
        self.channel_minmax_cache.get(&key).copied()
    }

    pub(super) fn rebuild_channel_minmax_cache_if_dirty(&mut self) {
        if !self.channel_minmax_dirty {
            return;
        }

        self.channel_minmax_cache.clear();
        for (key, values) in &self.channel_values {
            if let (Some((min, _)), Some((max, _))) =
                (values.first_key_value(), values.last_key_value())
            {
                self.channel_minmax_cache.insert(*key, (min.0, max.0));
            }
        }
        self.channel_minmax_dirty = false;
    }

    // Count values incrementally, including replacements and expiry. Rebuilding
    // every channel's extrema from the entire history on every incoming batch
    // made the Data tab progressively slower even when very few values changed.
    pub(super) fn index_channel_values(&mut self, row: &TelemetryRow, insert: bool) {
        let data_type = row.interned_data_type_id();
        let sender_id = row.interned_sender_id();
        for (index, value) in row.values.iter().enumerate() {
            let Some(value) = *value else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            // Canonicalize signed zero so equality and total ordering agree.
            let value = OrderedTelemetryValue(if value == 0.0 { 0.0 } else { value });
            for key in [
                ChannelMinMaxKey {
                    data_type,
                    sender_id,
                    index,
                },
                ChannelMinMaxKey {
                    data_type,
                    sender_id: TelemetryTextId::EMPTY,
                    index,
                },
            ] {
                if insert {
                    *self
                        .channel_values
                        .entry(key)
                        .or_default()
                        .entry(value)
                        .or_default() += 1;
                } else if let Some(values) = self.channel_values.get_mut(&key) {
                    if let Some(count) = values.get_mut(&value) {
                        *count -= 1;
                        if *count == 0 {
                            values.remove(&value);
                        }
                    }
                    if values.is_empty() {
                        self.channel_values.remove(&key);
                    }
                }
            }
        }
    }
}

pub(super) static UI_TELEMETRY_STORE: Lazy<Mutex<UiTelemetryStore>> =
    Lazy::new(|| Mutex::new(UiTelemetryStore::default()));

pub(super) static LATEST_TELEMETRY: Lazy<
    Mutex<HashMap<LatestTelemetryKey, LatestTelemetrySample>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

pub(super) static LATEST_TELEMETRY_BY_TYPE: Lazy<
    Mutex<HashMap<TelemetryTextId, LatestTelemetrySample>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

pub(super) static TELEMETRY_PACKET_COUNTS_BY_SENDER: Lazy<Mutex<HashMap<TelemetryTextId, u64>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(super) struct SenderTelemetryActivity {
    pub(super) last_mono_ms: i64,
    pub(super) ws_epoch: u64,
}

pub(super) static TELEMETRY_ACTIVITY_BY_SENDER: Lazy<
    Mutex<HashMap<TelemetryTextId, SenderTelemetryActivity>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

pub(super) static LAST_TELEMETRY_CACHE_PERSIST_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static RESTORED_TELEMETRY_CACHE_NEEDS_CHART_REBUILD: AtomicBool = AtomicBool::new(false);

pub(super) static TELEMETRY_RETENTION_MS: AtomicU64 =
    AtomicU64::new(DEFAULT_TELEMETRY_RETENTION_MS);

pub(super) static TELEMETRY_VIEW_WINDOW_MS: AtomicU64 =
    AtomicU64::new(DEFAULT_TELEMETRY_VIEW_WINDOW_MS);

pub(crate) fn telemetry_history_retention_ms() -> i64 {
    TELEMETRY_RETENTION_MS.load(Ordering::Relaxed) as i64
}

pub(crate) fn telemetry_view_window_ms() -> i64 {
    TELEMETRY_VIEW_WINDOW_MS.load(Ordering::Relaxed) as i64
}

/// Sorts telemetry rows into a stable UI presentation order.
pub(super) fn sort_rows(rows: &mut [TelemetryRow]) {
    rows.sort_by(|a, b| {
        telemetry_row_received_ms(a)
            .cmp(&telemetry_row_received_ms(b))
            .then_with(|| a.timestamp_ms.cmp(&b.timestamp_ms))
            .then_with(|| a.sender_id.cmp(&b.sender_id))
            .then_with(|| a.data_type.cmp(&b.data_type))
    });
}

/// Trims a telemetry vector down to the retained history window.
pub(super) fn prune_history(rows: &mut Vec<TelemetryRow>) {
    if let Some(last_received_ms) = rows.iter().map(telemetry_row_received_ms).max() {
        let cutoff = last_received_ms - telemetry_history_retention_ms();
        rows.retain(|row| telemetry_row_received_ms(row) >= cutoff);
        sort_rows(rows);
    }
}

/// Compacts raw telemetry rows down to the newest row per UI bucket.
pub(super) fn compact_rows_for_ui(rows: Vec<TelemetryRow>) -> Vec<TelemetryRow> {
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
pub(super) fn merge_reseed_with_local_rows(
    db_rows: Vec<TelemetryRow>,
    mut local_rows: Vec<TelemetryRow>,
) -> Vec<TelemetryRow> {
    local_rows.extend(db_rows);
    sort_rows(&mut local_rows);
    compact_rows_for_ui(local_rows)
}

/// Rebuilds the latest-row indexes from a full telemetry snapshot.
pub(super) fn reset_latest_telemetry(rows: &[TelemetryRow]) {
    if let Ok(mut latest) = LATEST_TELEMETRY.lock()
        && let Ok(mut latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock()
    {
        latest.clear();
        latest_by_type.clear();
        for row in rows {
            update_latest_telemetry_locked(&mut latest, &mut latest_by_type, row);
        }
    }
    reset_telemetry_packet_counts(rows);
}

/// Inserts a batch of rows into the latest-row indexes under a single lock.
pub(super) fn update_latest_telemetry_batch(rows: &[TelemetryRow]) {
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
    note_sender_packet_count_batch(rows);
}

// History snapshots must not roll back values received live while they load.
pub(super) fn rebuild_latest_preserving_live(
    latest: &mut HashMap<LatestTelemetryKey, LatestTelemetrySample>,
    latest_by_type: &mut HashMap<TelemetryTextId, LatestTelemetrySample>,
    rows: &[TelemetryRow],
    now_mono_ms: i64,
) {
    let known_live = |sample: &LatestTelemetrySample| {
        sample
            .live_received_mono_ms
            .is_some_and(|received| received <= now_mono_ms)
    };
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
    latest.clear();
    latest_by_type.clear();
    for row in rows {
        update_latest_telemetry_locked(latest, latest_by_type, row);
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

pub(super) fn reseed_latest_telemetry(rows: &[TelemetryRow]) {
    if let Ok(mut latest) = LATEST_TELEMETRY.lock()
        && let Ok(mut latest_by_type) = LATEST_TELEMETRY_BY_TYPE.lock()
    {
        rebuild_latest_preserving_live(
            &mut latest,
            &mut latest_by_type,
            rows,
            monotonic_now_ms() as i64,
        );
    }
    reset_telemetry_packet_counts(rows);
}

pub(super) fn reset_telemetry_packet_counts(rows: &[TelemetryRow]) {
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

pub(super) fn note_sender_packet_count_batch(rows: &[TelemetryRow]) {
    if let Ok(mut counts) = TELEMETRY_PACKET_COUNTS_BY_SENDER.lock() {
        for row in rows {
            let sender_id = row.interned_sender_id();
            if !sender_id.is_empty() {
                *counts.entry(sender_id).or_insert(0) += 1;
            }
        }
    }
}

pub(super) fn note_sender_telemetry_activity_batch(rows: &[TelemetryRow]) {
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

pub(super) fn ingest_telemetry_rows_into_runtime_caches_with_chart_mode(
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
pub(super) fn ingest_telemetry_rows_profile_only(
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
pub(super) fn stale_sender_telemetry_for_epoch(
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
pub(super) fn stale_sender_telemetry_for_current_ws_epoch(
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

/// The newest rocket fix and when it was received (client wall clock, ms),
/// for the proximity lock's freshness check.
pub(crate) fn latest_rocket_gps_fix_from_store() -> Option<((f64, f64), i64)> {
    UI_TELEMETRY_STORE
        .lock()
        .ok()
        .and_then(|store| store.latest_rocket_gps_with_time())
}

pub(crate) fn latest_rocket_gps_altitude_m_from_store() -> Option<f64> {
    UI_TELEMETRY_STORE
        .lock()
        .ok()
        .and_then(|store| store.latest_rocket_gps_altitude_m())
}

/// Applies latest-row replacement rules while both latest-row maps are already locked.
pub(super) fn update_latest_telemetry_locked(
    latest: &mut HashMap<LatestTelemetryKey, LatestTelemetrySample>,
    latest_by_type: &mut HashMap<TelemetryTextId, LatestTelemetrySample>,
    row: &TelemetryRow,
) {
    update_latest_telemetry_with_provenance(latest, latest_by_type, row, None);
}

pub(super) fn update_latest_telemetry_with_provenance(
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

pub(super) fn normalize_alert_list(alerts: &mut Vec<AlertMsg>) {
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

pub(super) fn push_alert_deduped(alerts: &mut Vec<AlertMsg>, next: AlertMsg) -> bool {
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

/// Returns the latest telemetry row for a given data type and optional sender.
pub(crate) fn latest_telemetry_row(
    data_type: &str,
    sender_id: Option<&str>,
) -> Option<TelemetryRow> {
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

pub(super) fn observe_dashboard_launch(session: String, anchor: Option<i64>, test_fire: bool) {
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store
            .dashboard_history
            .observe_launch(session, anchor, test_fire);
    }
}

pub(super) fn dashboard_launch_window() -> Option<(i64, i64)> {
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
    let Ok(mut store) = UI_TELEMETRY_STORE.lock() else {
        return None;
    };
    let data_type_id = intern_telemetry_text(data_type);
    let sender_id = sender_id.map(intern_telemetry_text);
    store.channel_minmax(data_type_id, sender_id, index)
}

pub(super) fn latest_telemetry_value_direct(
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

pub(super) fn fallback_latest_telemetry_value(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<f32> {
    let _ = (data_type, sender_id, index);
    None
}

#[cfg(test)]
mod latest_telemetry_tests {
    use super::{
        AlertMsg, LIVE_TELEMETRY_MAX_AGE_MS, LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS, LatestTelemetryKey,
        SenderTelemetryActivity, TelemetryRow, compact_rows_for_ui,
        ingest_telemetry_rows_profile_only, intern_telemetry_text, latest_telemetry_row,
        latest_telemetry_value, live_telemetry_row_is_fresh, normalize_alert_list,
        normalize_telemetry_rows_for_runtime, prune_history, push_alert_deduped,
        reset_latest_telemetry, sort_rows, stale_sender_telemetry_for_epoch,
        telemetry_channel_minmax, telemetry_queue_capacity_for_rows_per_sec,
        telemetry_rows_per_drain_budget_for, update_latest_telemetry_locked,
    };
    use crate::telemetry_dashboard::{
        UI_TELEMETRY_STORE, charts_cache_clear_active, data_chart, data_chart::charts_cache_get,
    };
    use once_cell::sync::Lazy;
    use std::collections::HashMap;
    use std::sync::Mutex;

    static PROFILE_TEST_GUARD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

    fn indexed_test_row(
        ts: i64,
        kind: &str,
        board: &str,
        values: Vec<Option<f32>>,
    ) -> TelemetryRow {
        TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: ts,
            received_timestamp_ms: ts,
            data_type: kind.into(),
            sender_id: board.into(),
            data_type_id: Default::default(),
            sender_id_id: Default::default(),
            values,
        }
    }

    #[test]
    fn dashboard_captures_every_ingress_extreme_and_reseed_preserves_capture() {
        let mut store = super::UiTelemetryStore::default();
        let kind = intern_telemetry_text("LOADCELL_WEIGHT_KG");
        let source = intern_telemetry_text("DAQ");
        store
            .dashboard_history
            .observe_launch("test".into(), Some(1000), true);
        store.apply_rows([
            {
                let mut row = indexed_test_row(1000, "LOADCELL_WEIGHT_KG", "DAQ", vec![Some(-5.)]);
                row.source_timestamp_ms = Some(1000);
                row
            },
            {
                let mut row = indexed_test_row(1001, "LOADCELL_WEIGHT_KG", "DAQ", vec![Some(500.)]);
                row.source_timestamp_ms = Some(1001);
                row
            },
            {
                let mut row = indexed_test_row(1002, "LOADCELL_WEIGHT_KG", "DAQ", vec![Some(10.)]);
                row.source_timestamp_ms = Some(1002);
                row
            },
        ]);
        // Three samples in one Data bucket must still preserve the spike.
        assert_eq!(store.rows.len(), 1);
        assert_eq!(
            store.channel_minmax(kind, Some(source), 0),
            Some((10., 10.))
        );
        let points = store.dashboard_history.samples(&(kind, source, 0), true);
        assert!(
            points
                .iter()
                .any(|sample| sample.time == 1001 && sample.value == 500.)
        );
        store.replace_from_rows(&[]); // Existing reconnect/reseed lifecycle.
        assert_eq!(
            store.dashboard_history.samples(&(kind, source, 0), true),
            points
        );
    }

    #[test]
    fn dashboard_none_and_nonfinite_values_preserve_short_gap_discontinuities() {
        let mut store = super::UiTelemetryStore::default();
        let kind = intern_telemetry_text("LOADCELL_WEIGHT_KG");
        let sender = intern_telemetry_text("DAQ");
        let rows = [
            (1000, Some(1.)),
            (1001, None),
            (1002, Some(10.)),
            (1003, Some(f32::NAN)),
            (1004, Some(-3.)),
        ]
        .into_iter()
        .map(|(time, value)| {
            let mut row = indexed_test_row(time, "LOADCELL_WEIGHT_KG", "DAQ", vec![value]);
            row.source_timestamp_ms = Some(time);
            row
        });
        store.apply_rows(rows);
        let before = store.dashboard_history.samples(&(kind, sender, 0), false);
        assert_eq!(
            before.iter().map(|p| (p.time, p.value)).collect::<Vec<_>>(),
            vec![(1000, 1.), (1002, 10.), (1004, -3.)]
        );
        assert_ne!(before[0].segment, before[1].segment);
        assert_ne!(before[1].segment, before[2].segment);
        store.replace_from_rows(&[]);
        assert_eq!(
            store.dashboard_history.samples(&(kind, sender, 0), false),
            before
        );
        store.dashboard_history.reset_display_epoch();
        assert!(
            store
                .dashboard_history
                .samples(&(kind, sender, 0), false)
                .is_empty()
        );
    }

    #[test]
    fn history_indexes_follow_replacement_expiry_and_reset() {
        let mut store = super::UiTelemetryStore::default();
        let dt = intern_telemetry_text("KG1000");
        let daq = intern_telemetry_text("DAQ");
        store.apply_rows([
            indexed_test_row(1000, "KG1000", "DAQ", vec![Some(-132.95)]),
            indexed_test_row(1020, "KG1000", "DAQ", vec![Some(200.0)]),
            indexed_test_row(1040, "KG1000", "other", vec![Some(300.0)]),
            indexed_test_row(
                1000,
                "GPS",
                "RF",
                vec![Some(42.0), Some(-78.0), Some(123.0)],
            ),
        ]);
        assert_eq!(store.channel_minmax(dt, None, 0), Some((-132.95, 300.0)));
        assert_eq!(
            store.channel_minmax(dt, Some(daq), 0),
            Some((-132.95, 200.0))
        );
        assert_eq!(store.latest_rocket_gps(), Some((42.0, -78.0)));
        // Same-bucket replacement removes the previous extreme and GPS value.
        store.apply_rows([
            indexed_test_row(1001, "KG1000", "DAQ", vec![Some(10.0)]),
            indexed_test_row(1001, "GPS", "RF", vec![None, None, None]),
        ]);
        assert_eq!(store.channel_minmax(dt, Some(daq), 0), Some((10.0, 200.0)));
        assert_eq!(store.latest_rocket_gps(), None);
        assert_eq!(store.latest_rocket_gps_altitude_m(), None);
        store.prune_history_from(1021 + super::telemetry_history_retention_ms());
        assert_eq!(store.channel_minmax(dt, Some(daq), 0), None);
        assert_eq!(store.channel_minmax(dt, None, 0), Some((300.0, 300.0)));
        store.replace_from_rows(&[]);
        assert!(store.channel_values.is_empty());
        assert_eq!(store.channel_minmax(dt, None, 0), None);
    }

    #[test]
    fn fill_only_long_history_has_constant_size_gps_lookup() {
        let mut store = super::UiTelemetryStore::default();
        // Twenty minutes at 100 rows/second; every drain queries GPS even when
        // only the fill system is connected. No GPS index grows with DAQ data.
        let dt = intern_telemetry_text("KG1000");
        for batch in 0..1200i64 {
            store.apply_rows((0..100).map(|i| {
                indexed_test_row(
                    1_700_000_000_000 + batch * 1000 + i * 10,
                    "KG1000",
                    "DAQ",
                    vec![Some((i - 50) as f32)],
                )
            }));
            assert_eq!(store.latest_rocket_gps(), None);
            assert_eq!(store.latest_rocket_gps_altitude_m(), None);
            assert!(store.channel_minmax(dt, None, 0).is_some());
        }
        assert!(store.rows.len() >= 15_000);
        assert!(store.gps_positions.is_empty() && store.gps_altitudes.is_empty());
    }

    #[test]
    #[ignore = "long-history before/after lookup profiling"]
    fn long_history_lookup_profile() {
        use std::{hint::black_box, time::Instant};
        let mut store = super::UiTelemetryStore::default();
        store.apply_rows((0..60_000).map(|i| {
            indexed_test_row(
                1_700_000_000_000 + i * 20,
                "KG1000",
                "DAQ",
                vec![Some(i as f32)],
            )
        }));
        let start = Instant::now();
        for _ in 0..100 {
            black_box(
                store
                    .rows
                    .values()
                    .rev()
                    .find_map(|entry| super::row_to_gps(entry)),
            );
            black_box(
                store
                    .rows
                    .values()
                    .rev()
                    .find_map(|entry| super::row_to_gps_altitude_m(entry)),
            );
        }
        let old = start.elapsed();
        let start = Instant::now();
        for _ in 0..100 {
            black_box(store.latest_rocket_gps());
            black_box(store.latest_rocket_gps_altitude_m());
        }
        eprintln!(
            "100 GPS lookup pairs after 20-minute fill-only history: old scan {old:?}, indexed {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn telemetry_drain_budget_uses_real_elapsed_time() {
        let budget = telemetry_rows_per_drain_budget_for(1_000.0, 10_000, 250);
        assert!(budget >= 250);
    }

    #[test]
    fn telemetry_drain_budget_catches_up_backlog() {
        let steady_state = telemetry_rows_per_drain_budget_for(1_000.0, 500, 16);
        let backlogged = telemetry_rows_per_drain_budget_for(1_000.0, 10_000, 16);
        assert!(backlogged > steady_state);
        assert!(backlogged <= 4_096);
    }

    #[test]
    fn telemetry_queue_capacity_tracks_live_latency_window() {
        assert_eq!(telemetry_queue_capacity_for_rows_per_sec(1.0), 64);
        assert_eq!(telemetry_queue_capacity_for_rows_per_sec(1_000.0), 2_000);
    }

    #[test]
    fn latest_rows_and_ui_compaction_keep_over_range_bits() {
        use crate::telemetry_dashboard::over_range::{OverRange, Reading};
        let mut row = TelemetryRow {
            over_range: 0b10,
            over_range_low: 0b10,
            source_timestamp_ms: None,
            timestamp_ms: 1_700_000_030_000,
            received_timestamp_ms: 1_700_000_030_000,
            data_type: "DAQ_SDADC_VOLTAGES".to_string(),
            data_type_id: Default::default(),
            sender_id: "DAQ".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(0.25), None],
        };
        row.refresh_interned_ids();
        let mut latest = HashMap::new();
        let mut by_type = HashMap::new();
        update_latest_telemetry_locked(&mut latest, &mut by_type, &row);
        let sample = &by_type[&row.interned_data_type_id()];
        assert_eq!(
            Reading::of(&sample.values, sample.over_range, sample.over_range_low, 1),
            Reading::OverRange(OverRange::Low)
        );
        assert_eq!(
            Reading::of(&sample.values, sample.over_range, sample.over_range_low, 0),
            Reading::Value(0.25)
        );
        // A later in-range row clears it: the bits follow the newest row.
        let mut next = row.clone();
        next.received_timestamp_ms += 100;
        next.timestamp_ms += 100;
        next.over_range = 0;
        next.over_range_low = 0;
        next.values = vec![Some(0.25), Some(-1.0)];
        update_latest_telemetry_locked(&mut latest, &mut by_type, &next);
        let sample = &by_type[&row.interned_data_type_id()];
        assert_eq!(
            Reading::of(&sample.values, sample.over_range, sample.over_range_low, 1),
            Reading::Value(-1.0)
        );
        // The UI store's compaction, sorting and pruning keep whole rows.
        let compacted = compact_rows_for_ui(vec![row.clone()]);
        assert_eq!(
            (compacted[0].over_range, compacted[0].over_range_low),
            (0b10, 0b10)
        );
    }

    #[test]
    fn does_not_alias_raw_loadcell_samples_into_calibrated_labels() {
        reset_latest_telemetry(&[TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: 1_700_000_030_000,
            received_timestamp_ms: 1_700_000_030_000,
            data_type: "KG1000".to_string(),
            data_type_id: Default::default(),
            sender_id: "DAQ".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(9.5754)],
        }]);

        assert_eq!(latest_telemetry_value("KG1000", None, 0), Some(9.5754));
        assert_eq!(latest_telemetry_value("LOADCELL_WEIGHT_KG", None, 0), None);
        reset_latest_telemetry(&[]);
    }

    #[test]
    fn detects_stale_sender_when_another_sender_is_still_active() {
        let mut activity = HashMap::new();
        activity.insert(
            intern_telemetry_text("DAQ"),
            SenderTelemetryActivity {
                last_mono_ms: 1_000,
                ws_epoch: 42,
            },
        );
        activity.insert(
            intern_telemetry_text("PB"),
            SenderTelemetryActivity {
                last_mono_ms: 19_500,
                ws_epoch: 42,
            },
        );

        let stale = stale_sender_telemetry_for_epoch(&activity, 42, 20_000, 15_000, 4_000);
        assert_eq!(stale, vec!["DAQ".to_string()]);
    }

    #[test]
    fn drops_live_rows_that_arrive_too_late() {
        let now_ms = 1_700_000_100_000;
        let row = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: now_ms - LIVE_TELEMETRY_MAX_AGE_MS - 1,
            received_timestamp_ms: now_ms - LIVE_TELEMETRY_MAX_AGE_MS - 1,
            data_type: "BATTERY_VOLTAGE".to_string(),
            data_type_id: Default::default(),
            sender_id: "PB".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(12.0)],
        };
        assert!(!live_telemetry_row_is_fresh(&row, now_ms));
    }

    #[test]
    fn keeps_live_rows_with_small_clock_skew() {
        let now_ms = 1_700_000_100_000;
        let row = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: now_ms + LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS - 1,
            received_timestamp_ms: now_ms + LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS - 1,
            data_type: "BATTERY_VOLTAGE".to_string(),
            data_type_id: Default::default(),
            sender_id: "PB".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(12.0)],
        };
        assert!(live_telemetry_row_is_fresh(&row, now_ms));
    }

    #[test]
    fn latest_cache_prefers_newer_received_time_over_future_skewed_timestamp() {
        let mut latest = HashMap::new();
        let mut latest_by_type = HashMap::new();
        let data_type = "BATTERY_VOLTAGE".to_string();
        let sender_id = "PB".to_string();

        let first = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: 1_700_000_000_000 + LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS - 1,
            received_timestamp_ms: 1_700_000_000_000,
            data_type: data_type.clone(),
            data_type_id: Default::default(),
            sender_id: sender_id.clone(),
            sender_id_id: Default::default(),
            values: vec![Some(10.0)],
        };
        update_latest_telemetry_locked(&mut latest, &mut latest_by_type, &first);

        let second = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: 1_700_000_000_100,
            received_timestamp_ms: 1_700_000_000_100,
            data_type,
            data_type_id: Default::default(),
            sender_id,
            sender_id_id: Default::default(),
            values: vec![Some(11.0)],
        };
        update_latest_telemetry_locked(&mut latest, &mut latest_by_type, &second);

        let key =
            LatestTelemetryKey::new(second.interned_data_type_id(), second.interned_sender_id());
        let sample = latest.get(&key).expect("latest sample should exist");
        assert_eq!(sample.received_timestamp_ms, second.received_timestamp_ms);
        assert_eq!(sample.values.as_ref(), &[Some(11.0)]);
    }

    #[test]
    fn history_pruning_uses_received_time_instead_of_network_timestamp() {
        let newest_received_ms = 1_700_000_500_000;
        let mut rows = vec![
            TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: 1_699_000_000_000,
                received_timestamp_ms: newest_received_ms - 1_000,
                data_type: "GPS".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(1.0)],
            },
            TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: 1_700_000_490_000,
                received_timestamp_ms: newest_received_ms,
                data_type: "GPS".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(2.0)],
            },
        ];

        prune_history(&mut rows);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].values, vec![Some(1.0)]);
    }

    #[test]
    fn duplicate_warning_is_not_added_twice() {
        let warning = AlertMsg {
            timestamp_ms: 1_700_000_100_000,
            message: "low battery".to_string(),
            condition: None,
        };
        let mut alerts = vec![warning.clone()];
        assert!(!push_alert_deduped(&mut alerts, warning));
        assert_eq!(alerts.len(), 1);
    }

    #[test]
    fn normalize_alerts_removes_duplicates_and_keeps_newest_first() {
        let mut alerts = vec![
            AlertMsg {
                timestamp_ms: 20,
                message: "b".to_string(),
                condition: None,
            },
            AlertMsg {
                timestamp_ms: 10,
                message: "a".to_string(),
                condition: None,
            },
            AlertMsg {
                timestamp_ms: 20,
                message: "b".to_string(),
                condition: None,
            },
        ];
        normalize_alert_list(&mut alerts);
        assert_eq!(alerts.len(), 2);
        assert_eq!(alerts[0].timestamp_ms, 20);
        assert_eq!(alerts[1].timestamp_ms, 10);
    }

    #[test]
    #[ignore = "profiling smoke test"]
    fn ingress_profile_smoke() {
        use std::time::Instant;

        let _guard = PROFILE_TEST_GUARD.lock().unwrap();
        charts_cache_clear_active();
        if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
            store.replace_from_rows(&[]);
        }
        reset_latest_telemetry(&[]);

        let total_rows = 20_000usize;
        let start_ts = 1_700_000_000_000i64;
        let mut rows: Vec<TelemetryRow> = (0..total_rows)
            .map(|i| TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: start_ts + (i as i64 * 17),
                received_timestamp_ms: start_ts + (i as i64 * 17),
                data_type: if i % 2 == 0 {
                    "BATTERY_VOLTAGE".to_string()
                } else {
                    "GPS".to_string()
                },
                data_type_id: Default::default(),
                sender_id: if i % 3 == 0 {
                    "PB".to_string()
                } else {
                    "DAQ".to_string()
                },
                sender_id_id: Default::default(),
                values: if i % 2 == 0 {
                    vec![Some(12.0 + (i % 10) as f32 * 0.1)]
                } else {
                    vec![
                        Some(42.0 + i as f32 * 0.0001),
                        Some(-78.0 - i as f32 * 0.0001),
                    ]
                },
            })
            .collect();
        normalize_telemetry_rows_for_runtime(&mut rows);

        let started = Instant::now();
        let result = ingest_telemetry_rows_profile_only(rows);
        let elapsed = started.elapsed();

        assert!(result.is_some());
        eprintln!(
            "ingress_profile_smoke: {} rows in {:?} ({:.0} rows/s)",
            total_rows,
            elapsed,
            total_rows as f64 / elapsed.as_secs_f64().max(1e-9)
        );
    }

    #[test]
    #[ignore = "profiling smoke test"]
    fn minmax_lookup_profile_smoke() {
        use std::time::Instant;

        let _guard = PROFILE_TEST_GUARD.lock().unwrap();
        charts_cache_clear_active();
        if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
            store.replace_from_rows(&[]);
            store.channel_minmax_cache.clear();
            store.channel_minmax_dirty = true;
        }
        reset_latest_telemetry(&[]);

        let total_rows = 20_000usize;
        let start_ts = 1_700_100_000_000i64;
        let mut rows: Vec<TelemetryRow> = (0..total_rows)
            .map(|i| TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: start_ts + (i as i64 * 20),
                received_timestamp_ms: start_ts + (i as i64 * 20),
                data_type: if i % 2 == 0 {
                    "BATTERY_VOLTAGE".to_string()
                } else {
                    "LOADCELL_WEIGHT_KG".to_string()
                },
                data_type_id: Default::default(),
                sender_id: if i % 3 == 0 {
                    "PB".to_string()
                } else {
                    "DAQ".to_string()
                },
                sender_id_id: Default::default(),
                values: vec![Some(10.0 + (i % 100) as f32 * 0.1), Some((i % 50) as f32)],
            })
            .collect();
        normalize_telemetry_rows_for_runtime(&mut rows);

        assert!(ingest_telemetry_rows_profile_only(rows).is_some());

        let started = Instant::now();
        let mut observed = 0usize;
        for _ in 0..2_000 {
            observed += telemetry_channel_minmax("BATTERY_VOLTAGE", None, 0).is_some() as usize;
            observed +=
                telemetry_channel_minmax("BATTERY_VOLTAGE", Some("PB"), 0).is_some() as usize;
            observed +=
                telemetry_channel_minmax("LOADCELL_WEIGHT_KG", Some("DAQ"), 1).is_some() as usize;
        }
        let elapsed = started.elapsed();

        assert_eq!(observed, 6_000);
        eprintln!(
            "minmax_lookup_profile_smoke: {} lookups in {:?} ({:.0} lookups/s)",
            observed,
            elapsed,
            observed as f64 / elapsed.as_secs_f64().max(1e-9)
        );
    }

    #[test]
    #[ignore = "profiling smoke test"]
    fn latest_and_chart_query_profile_smoke() {
        use std::time::Instant;

        let _guard = PROFILE_TEST_GUARD.lock().unwrap();
        charts_cache_clear_active();
        if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
            store.replace_from_rows(&[]);
            store.channel_minmax_cache.clear();
            store.channel_minmax_dirty = true;
        }
        reset_latest_telemetry(&[]);

        let total_rows = 12_000usize;
        let start_ts = 1_700_200_000_000i64;
        let mut rows: Vec<TelemetryRow> = (0..total_rows)
            .map(|i| TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: start_ts + (i as i64 * 20),
                received_timestamp_ms: start_ts + (i as i64 * 20),
                data_type: "BATTERY_VOLTAGE".to_string(),
                data_type_id: Default::default(),
                sender_id: if i % 2 == 0 {
                    "PB".to_string()
                } else {
                    "DAQ".to_string()
                },
                sender_id_id: Default::default(),
                values: vec![Some(12.0 + (i % 20) as f32 * 0.05)],
            })
            .collect();
        normalize_telemetry_rows_for_runtime(&mut rows);

        assert!(ingest_telemetry_rows_profile_only(rows).is_some());

        let started = Instant::now();
        let mut lookups = 0usize;
        for _ in 0..500 {
            lookups += latest_telemetry_value("BATTERY_VOLTAGE", None, 0).is_some() as usize;
            lookups += latest_telemetry_row("BATTERY_VOLTAGE", Some("PB")).is_some() as usize;
            let _ = charts_cache_get("BATTERY_VOLTAGE", 1200.0, 280.0);
            lookups += 1;
        }
        let elapsed = started.elapsed();

        assert_eq!(lookups, 1_500);
        eprintln!(
            "latest_and_chart_query_profile_smoke: {} ops in {:?} ({:.0} ops/s)",
            lookups,
            elapsed,
            lookups as f64 / elapsed.as_secs_f64().max(1e-9)
        );
    }

    #[test]
    #[ignore = "profiling smoke test"]
    fn cached_restore_profile_smoke() {
        use std::time::Instant;

        let _guard = PROFILE_TEST_GUARD.lock().unwrap();
        charts_cache_clear_active();
        if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
            store.replace_from_rows(&[]);
            store.channel_minmax_cache.clear();
            store.channel_minmax_dirty = true;
        }
        reset_latest_telemetry(&[]);

        let total_rows = 20_000usize;
        let start_ts = 1_700_300_000_000i64;
        let mut rows: Vec<TelemetryRow> = (0..total_rows)
            .map(|i| TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: start_ts + (i as i64 * 20),
                received_timestamp_ms: start_ts + (i as i64 * 20),
                data_type: if i % 2 == 0 {
                    "BATTERY_VOLTAGE".to_string()
                } else {
                    "LOADCELL_WEIGHT_KG".to_string()
                },
                data_type_id: Default::default(),
                sender_id: if i % 3 == 0 {
                    "PB".to_string()
                } else {
                    "DAQ".to_string()
                },
                sender_id_id: Default::default(),
                values: vec![Some(10.0 + (i % 100) as f32 * 0.1), Some((i % 50) as f32)],
            })
            .collect();

        let started = Instant::now();
        normalize_telemetry_rows_for_runtime(&mut rows);
        sort_rows(&mut rows);
        prune_history(&mut rows);
        let rows = compact_rows_for_ui(rows);
        if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
            store.replace_from_rows(&rows);
        }
        reset_latest_telemetry(&rows);
        charts_cache_clear_active();
        for row in &rows {
            data_chart::charts_cache_ingest_row(row);
        }
        let elapsed = started.elapsed();

        assert!(!rows.is_empty());
        eprintln!(
            "cached_restore_profile_smoke: {} rows in {:?} ({:.0} rows/s)",
            total_rows,
            elapsed,
            total_rows as f64 / elapsed.as_secs_f64().max(1e-9)
        );
    }

    #[test]
    #[ignore = "profiling smoke test"]
    fn offscreen_chart_store_profile_smoke() {
        use std::time::Instant;

        let _guard = PROFILE_TEST_GUARD.lock().unwrap();
        charts_cache_clear_active();

        let total_rows = 20_000usize;
        let start_ts = 1_700_400_000_000i64;
        let mut rows: Vec<TelemetryRow> = (0..total_rows)
            .map(|i| TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: start_ts + (i as i64 * 17),
                received_timestamp_ms: start_ts + (i as i64 * 17),
                data_type: if i % 2 == 0 {
                    "BATTERY_VOLTAGE".to_string()
                } else {
                    "GPS".to_string()
                },
                data_type_id: Default::default(),
                sender_id: if i % 3 == 0 {
                    "PB".to_string()
                } else {
                    "DAQ".to_string()
                },
                sender_id_id: Default::default(),
                values: if i % 2 == 0 {
                    vec![Some(12.0 + (i % 10) as f32 * 0.1)]
                } else {
                    vec![
                        Some(42.0 + i as f32 * 0.0001),
                        Some(-78.0 - i as f32 * 0.0001),
                    ]
                },
            })
            .collect();
        normalize_telemetry_rows_for_runtime(&mut rows);

        let started = Instant::now();
        data_chart::charts_cache_store_rows_for_later(&rows);
        let elapsed = started.elapsed();

        eprintln!(
            "offscreen_chart_store_profile_smoke: {} rows in {:?} ({:.0} rows/s)",
            total_rows,
            elapsed,
            total_rows as f64 / elapsed.as_secs_f64().max(1e-9)
        );
    }
}

/// Returns the compacted UI telemetry store as a snapshot vector.
pub(crate) fn ui_telemetry_rows_snapshot() -> Vec<TelemetryRow> {
    if let Ok(store) = UI_TELEMETRY_STORE.lock() {
        store.snapshot()
    } else {
        Vec::new()
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct TelemetryRowsCache {
    pub(super) base_url: String,
    pub(super) rows: Vec<TelemetryRow>,
}

pub(super) fn persist_cached_telemetry_rows(rows: &[TelemetryRow]) {
    if !data_cache_enabled() {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        return;
    }
    if cache_storage_measured_bytes() >= stored_cache_budget_bytes() {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        return;
    }
    if rows.is_empty() {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        return;
    }
    let start = rows.len().saturating_sub(TELEMETRY_CACHE_MAX_ROWS);
    let cache = TelemetryRowsCache {
        base_url: normalize_base_url(UrlConfig::base_http()),
        rows: rows[start..].to_vec(),
    };
    if let Ok(raw) = serde_json::to_string(&cache) {
        persist::set_string(TELEMETRY_CACHE_STORAGE_KEY, &raw);
    }
}

pub(super) fn persist_cached_telemetry_snapshot_if_due(force: bool) {
    if !data_cache_enabled() {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        LAST_TELEMETRY_CACHE_PERSIST_MS.store(0, Ordering::Relaxed);
        return;
    }
    let now_ms = current_wallclock_ms();
    let last_ms = LAST_TELEMETRY_CACHE_PERSIST_MS.load(Ordering::Relaxed);
    if !force && now_ms.saturating_sub(last_ms) < TELEMETRY_CACHE_WRITE_INTERVAL_MS {
        return;
    }

    let rows = if let Ok(store) = UI_TELEMETRY_STORE.lock() {
        if store.is_empty() {
            return;
        }
        store.snapshot_tail(TELEMETRY_CACHE_MAX_ROWS)
    } else {
        return;
    };

    persist_cached_telemetry_rows(&rows);
    LAST_TELEMETRY_CACHE_PERSIST_MS.store(now_ms, Ordering::Relaxed);
}

pub(super) fn restore_cached_telemetry_rows_if_needed() -> usize {
    load_graph_history_floor();
    if !data_cache_enabled() {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        return 0;
    }
    if let Ok(store) = UI_TELEMETRY_STORE.lock()
        && !store.is_empty()
    {
        return 0;
    }

    let Some(raw) = persist::get_string(TELEMETRY_CACHE_STORAGE_KEY) else {
        return 0;
    };
    let Ok(cache) = serde_json::from_str::<TelemetryRowsCache>(&raw) else {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        return 0;
    };
    if normalize_base_url(cache.base_url) != normalize_base_url(UrlConfig::base_http()) {
        persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        return 0;
    }
    let mut rows = cache.rows;
    let floor = GRAPH_CLIENT_FLOOR_MS.load(Ordering::Relaxed);
    if floor != 0 {
        rows.retain(|row| telemetry_row_received_ms(row) > floor);
    }
    if rows.is_empty() {
        return 0;
    }

    normalize_telemetry_rows_for_runtime(&mut rows);
    sort_rows(&mut rows);
    prune_history(&mut rows);
    rows = compact_rows_for_ui(rows);
    if rows.is_empty() {
        return 0;
    }

    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.replace_from_rows(&rows);
    }
    reset_latest_telemetry(&rows);
    rebuild_chart_cache_from_visible_rows();
    RESTORED_TELEMETRY_CACHE_NEEDS_CHART_REBUILD.store(true, Ordering::Relaxed);
    bump_render_epoch();
    bump_chart_render_epoch();
    rows.len()
}

pub(super) fn rebuild_chart_cache_from_visible_rows() {
    let Ok(store) = UI_TELEMETRY_STORE.lock() else {
        return;
    };
    if store.is_empty() {
        return;
    }
    charts_cache_clear_active();
    for row in store.rows.values() {
        charts_cache_ingest_row(row);
    }
    bump_chart_render_epoch();
}

pub(super) fn apply_telemetry_history_settings(retention_ms: u64, view_window_ms: u64) {
    let retention_ms = clamp_telemetry_history_ms(retention_ms);
    let view_window_ms = clamp_telemetry_history_ms(view_window_ms).min(retention_ms);
    TELEMETRY_RETENTION_MS.store(retention_ms, Ordering::Relaxed);
    TELEMETRY_VIEW_WINDOW_MS.store(view_window_ms, Ordering::Relaxed);

    let mut rows = ui_telemetry_rows_snapshot();
    if !rows.is_empty() {
        prune_history(&mut rows);
        if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
            store.replace_from_reseed(&rows);
        }
        reseed_latest_telemetry(&rows);
        if rows.is_empty() {
            charts_cache_clear_active();
            persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
        } else {
            rebuild_chart_cache_from_visible_rows();
            persist_cached_telemetry_rows(&rows);
            LAST_TELEMETRY_CACHE_PERSIST_MS.store(current_wallclock_ms(), Ordering::Relaxed);
        }
    }

    charts_cache_request_refit();
    bump_chart_render_epoch();
}

/// Calibration must not reuse stale display/cache values after a disconnect.
/// `data_type`'s newest value from `sender`, only when it was received within
/// the last 2 s (calibration reads only a current reading of the board being
/// calibrated).
pub(crate) fn fresh_calibration_value(data_type: &str, sender: &str, now_ms: i64) -> Option<f32> {
    let key = LatestTelemetryKey::new(
        intern_telemetry_text(data_type),
        intern_telemetry_text(sender),
    );
    let latest = LATEST_TELEMETRY.lock().ok()?;
    let row = latest.get(&key)?;
    fresh_calibration_sample(row, now_ms)
}

/// Like [`fresh_calibration_value`], but a fresh over-range row is
/// reported as over range rather than as no reading.
pub(crate) fn fresh_calibration_reading(
    data_type: &str,
    sender: &str,
    now_ms: i64,
) -> over_range::Reading {
    use over_range::Reading;
    let key = LatestTelemetryKey::new(
        intern_telemetry_text(data_type),
        intern_telemetry_text(sender),
    );
    let Ok(latest) = LATEST_TELEMETRY.lock() else {
        return Reading::Missing;
    };
    let Some(row) = latest.get(&key) else {
        return Reading::Missing;
    };
    let fresh = now_ms
        .checked_sub(row.received_timestamp_ms)
        .is_some_and(|age| (0..=2000).contains(&age));
    match over_range::OverRange::from_bits(row.over_range, row.over_range_low, 0) {
        Some(state) if fresh => Reading::OverRange(state),
        _ => fresh_calibration_sample(row, now_ms).map_or(Reading::Missing, Reading::Value),
    }
}

pub(super) fn fresh_calibration_sample(row: &LatestTelemetrySample, now_ms: i64) -> Option<f32> {
    // Live ingestion stamps receipt using the client clock. Source timestamps
    // may be slightly ahead while network clocks converge; they must not make
    // a newly received temperature disappear until the browser catches up.
    let age_ms = now_ms.checked_sub(row.received_timestamp_ms)?;
    if !(0..=2000).contains(&age_ms) {
        return None;
    }
    row.values
        .first()
        .copied()
        .flatten()
        .filter(|v| v.is_finite())
}

#[cfg(test)]
mod calibration_freshness_tests {
    use super::*;

    fn sample(source_ms: i64, received_ms: i64, value: Option<f32>) -> LatestTelemetrySample {
        LatestTelemetrySample {
            timestamp_ms: source_ms,
            received_timestamp_ms: received_ms,
            live_received_mono_ms: None,
            data_type: intern_telemetry_text("DAQ_ADC_TEMPERATURE"),
            sender_id: intern_telemetry_text("DAQ"),
            values: Arc::from(vec![value]),
            over_range: 0,
            over_range_low: 0,
        }
    }

    #[test]
    fn source_clock_skew_does_not_blank_fresh_temperature() {
        let row = sample(10100, 10000, Some(29.5));
        for now in [10000, 10001, 10099, 10100, 12000] {
            assert_eq!(fresh_calibration_sample(&row, now), Some(29.5));
        }
        assert_eq!(fresh_calibration_sample(&row, 12001), None);
    }

    #[test]
    fn stale_receipt_cannot_be_refreshed_by_a_future_source_timestamp() {
        let row = sample(90000, 10000, Some(29.5));
        assert_eq!(fresh_calibration_sample(&row, 12001), None);
        assert_eq!(fresh_calibration_sample(&row, 9999), None);
    }

    #[test]
    fn missing_and_nonfinite_values_are_not_calibration_samples() {
        for value in [None, Some(f32::NAN), Some(f32::INFINITY)] {
            assert_eq!(
                fresh_calibration_sample(&sample(10000, 10000, value), 10000),
                None
            );
        }
    }
}

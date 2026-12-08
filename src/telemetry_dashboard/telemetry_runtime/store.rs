//! UI row keys and the UI telemetry store.
use super::*;

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(in crate::telemetry_dashboard) struct UiRowKey {
    pub(in crate::telemetry_dashboard) bucket: i64,
    pub(in crate::telemetry_dashboard) data_type: TelemetryTextId,
    pub(in crate::telemetry_dashboard) sender_id: TelemetryTextId,
}

#[derive(Clone, Eq, PartialEq, Hash)]
pub(in crate::telemetry_dashboard) struct LatestTelemetryKey {
    pub(in crate::telemetry_dashboard) data_type: TelemetryTextId,
    pub(in crate::telemetry_dashboard) sender_id: TelemetryTextId,
}

#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct LatestTelemetrySample {
    pub(in crate::telemetry_dashboard) timestamp_ms: i64,
    pub(in crate::telemetry_dashboard) received_timestamp_ms: i64,
    // Internal provenance only; never serialized into packets or recordings.
    pub(in crate::telemetry_dashboard) live_received_mono_ms: Option<i64>,
    pub(in crate::telemetry_dashboard) data_type: TelemetryTextId,
    pub(in crate::telemetry_dashboard) sender_id: TelemetryTextId,
    pub(in crate::telemetry_dashboard) values: Arc<[Option<f32>]>,
    // ADC over-range bits of the row (see `over_range`); an over-range
    // value is null in `values` and must not show a stale number.
    pub(in crate::telemetry_dashboard) over_range: u32,
    pub(in crate::telemetry_dashboard) over_range_low: u32,
}

#[cfg(test)]
mod backward_clock_latest_tests;

#[cfg(test)]
mod chart_placement_latest_tests {
    use super::*;
    /// Chart history placement spreads a radio burst back to its source
    /// spacing; the latest-value readout must still show the newest value
    /// with its true receipt time, so its age is the real age.
    #[test]
    fn burst_placement_leaves_latest_value_and_age_true() {
        let _latest = latest_telemetry_test_guard();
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
mod reseed_continuity_tests;

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub(in crate::telemetry_dashboard) struct ChannelMinMaxKey {
    pub(in crate::telemetry_dashboard) data_type: TelemetryTextId,
    pub(in crate::telemetry_dashboard) sender_id: TelemetryTextId,
    pub(in crate::telemetry_dashboard) index: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::telemetry_dashboard) struct OrderedTelemetryValue(f32);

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
    pub(in crate::telemetry_dashboard) fn new(
        data_type: TelemetryTextId,
        sender_id: TelemetryTextId,
    ) -> Self {
        Self {
            data_type,
            sender_id,
        }
    }
}

#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct StoredUiRow {
    pub(in crate::telemetry_dashboard) row: TelemetryRow,
    // Local ingress evidence only. This is NOT backend-instance attestation.
    pub(in crate::telemetry_dashboard) locally_received_live: bool,
    // Temporary in-place reseed bookkeeping; never serialized or a clock.
    pub(in crate::telemetry_dashboard) seen_in_reseed: bool,
}

impl std::ops::Deref for StoredUiRow {
    type Target = TelemetryRow;
    fn deref(&self) -> &Self::Target {
        &self.row
    }
}

#[derive(Default)]
pub(in crate::telemetry_dashboard) struct UiTelemetryStore {
    pub(in crate::telemetry_dashboard) dashboard_history:
        dashboard_history::History<(TelemetryTextId, TelemetryTextId, usize)>,
    pub(in crate::telemetry_dashboard) rows: BTreeMap<UiRowKey, StoredUiRow>,
    // Index only valid GPS values. Fill-only sessions must not walk every
    // retained DAQ row twice on every UI drain looking for nonexistent GPS.
    pub(in crate::telemetry_dashboard) gps_positions: BTreeMap<UiRowKey, (f64, f64)>,
    pub(in crate::telemetry_dashboard) gps_altitudes: BTreeMap<UiRowKey, f64>,
    /// The newest `VEHICLE_ATTITUDE` row (timestamp, values): the station's
    /// attitude and heading for the maps and watches. Kept past the history
    /// window (an FC reports its pad attitude once, when it calibrates).
    pub(in crate::telemetry_dashboard) rocket_attitude: Option<(i64, RocketAttitude)>,
    pub(in crate::telemetry_dashboard) channel_values:
        HashMap<ChannelMinMaxKey, BTreeMap<OrderedTelemetryValue, usize>>,
    pub(in crate::telemetry_dashboard) channel_minmax_cache: HashMap<ChannelMinMaxKey, (f32, f32)>,
    pub(in crate::telemetry_dashboard) channel_minmax_dirty: bool,
}

impl UiTelemetryStore {
    /// Replaces the compacted UI store with a fresh telemetry snapshot.
    pub(in crate::telemetry_dashboard) fn replace_from_rows(&mut self, rows: &[TelemetryRow]) {
        self.rows.clear();
        self.gps_positions.clear();
        self.gps_altitudes.clear();
        self.rocket_attitude = None;
        self.channel_values.clear();
        self.channel_minmax_cache.clear();
        self.channel_minmax_dirty = true;
        self.apply_rows(rows.iter().cloned());
    }

    /// Inserts rows into the compacted UI store, keeping only the newest row per bucket.
    pub(in crate::telemetry_dashboard) fn apply_rows<I>(&mut self, rows: I)
    where
        I: IntoIterator<Item = TelemetryRow>,
    {
        self.apply_rows_with_origin(rows, Some(false));
    }
    pub(in crate::telemetry_dashboard) fn apply_live_rows(&mut self, rows: Vec<TelemetryRow>) {
        self.apply_rows_with_origin(rows, Some(true));
    }
    pub(in crate::telemetry_dashboard) fn live_snapshot(&self) -> Vec<TelemetryRow> {
        self.rows
            .values()
            .filter(|entry| entry.locally_received_live)
            .map(|entry| entry.row.clone())
            .collect()
    }
    /// A calibration change: rows received live so far were computed with the
    /// old calibration. They stay shown, but no longer act as a floor over the
    /// station's next snapshot.
    pub(in crate::telemetry_dashboard) fn demote_live_rows(&mut self) {
        for entry in self.rows.values_mut() {
            entry.locally_received_live = false;
        }
    }
    pub(in crate::telemetry_dashboard) fn replace_from_reseed(&mut self, rows: &[TelemetryRow]) {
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
    pub(in crate::telemetry_dashboard) fn apply_rows_with_origin<I>(
        &mut self,
        rows: I,
        live_origin: Option<bool>,
    ) where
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
            if let Some(attitude) = RocketAttitude::from_row(&row)
                && self
                    .rocket_attitude
                    .is_none_or(|(at, _)| at <= row.timestamp_ms)
            {
                self.rocket_attitude = Some((row.timestamp_ms, attitude));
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
    pub(in crate::telemetry_dashboard) fn prune_history(&mut self) {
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

    pub(in crate::telemetry_dashboard) fn prune_history_from(&mut self, newest_received_ms: i64) {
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
    pub(in crate::telemetry_dashboard) fn snapshot(&self) -> Vec<TelemetryRow> {
        self.rows.values().map(|entry| entry.row.clone()).collect()
    }

    /// Returns whether the compacted UI store currently has any rows.
    pub(in crate::telemetry_dashboard) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Returns up to the newest `limit` rows from the compacted UI store.
    pub(in crate::telemetry_dashboard) fn snapshot_tail(&self, limit: usize) -> Vec<TelemetryRow> {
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
    pub(in crate::telemetry_dashboard) fn latest_rocket_gps(&self) -> Option<(f64, f64)> {
        self.gps_positions.last_key_value().map(|(_, value)| *value)
    }

    /// The station's newest vehicle attitude, if it has sent one.
    pub(in crate::telemetry_dashboard) fn latest_rocket_attitude(&self) -> Option<RocketAttitude> {
        self.rocket_attitude.map(|(_, attitude)| attitude)
    }

    /// Returns the newest rocket GPS altitude currently present in the compacted store.
    pub(in crate::telemetry_dashboard) fn latest_rocket_gps_altitude_m(&self) -> Option<f64> {
        self.gps_altitudes.last_key_value().map(|(_, value)| *value)
    }

    pub(in crate::telemetry_dashboard) fn channel_minmax(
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

    pub(in crate::telemetry_dashboard) fn rebuild_channel_minmax_cache_if_dirty(&mut self) {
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
    pub(in crate::telemetry_dashboard) fn index_channel_values(
        &mut self,
        row: &TelemetryRow,
        insert: bool,
    ) {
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

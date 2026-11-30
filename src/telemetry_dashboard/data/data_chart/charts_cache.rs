//! Stream placement and the per-chart cache.
use super::super::display_filter::FilterSpec;
use super::*;
use std::sync::Arc;

// ============================================================
// Internals
// ============================================================

// Chart history placement. A radio link delivers a stream in bursts, and a
// WebSocket batch carries one client receipt time, so receipt-time plotting
// stacks a burst into one 20 ms bucket and leaves a flat hold between bursts.
// Rows with a canonical source time are instead placed at their source
// spacing, anchored to the stream's lowest recent latency so the newest row
// of a burst sits at its receipt. Placement never moves a row later than its
// receipt, never fills time the source did not cover (lost samples stay a
// gap), and applies to chart history only: latest-value and age displays read
// the unmodified rows.
pub(super) const PLACEMENT_WINDOW_MS: i64 = 10_000;

pub(super) const PLACEMENT_CLOCK_STEP_MS: i64 = 5_000;

pub(super) const PLACEMENT_MAX_BACKFILL_MS: i64 = 5_000;

#[derive(Default)]
pub(super) struct StreamPlacement {
    // (receipt, receipt - source) over the recent window.
    pub(super) latency: VecDeque<(i64, i64)>,
    pub(super) last: Option<i64>,
}

impl StreamPlacement {
    /// Records one row's latency. Every row of a batch is observed before any
    /// is placed, so a burst anchors on its newest (lowest-latency) row.
    pub(super) fn observe(&mut self, received: i64, source: Option<i64>) {
        let Some(source) = source else { return };
        let latency = received.saturating_sub(source);
        while self
            .latency
            .front()
            .is_some_and(|(at, _)| *at < received.saturating_sub(PLACEMENT_WINDOW_MS))
        {
            self.latency.pop_front();
        }
        let floor = self.latency.iter().map(|(_, l)| *l).min();
        // A board clock step (or a backlog older than the window) restarts
        // placement at receipt instead of stacking rows on the last one.
        if floor.is_some_and(|floor| latency.saturating_sub(floor) > PLACEMENT_CLOCK_STEP_MS) {
            self.latency.clear();
        }
        self.latency.push_back((received, latency));
    }

    pub(super) fn place(&mut self, received: i64, source: Option<i64>) -> i64 {
        let mut placed = received;
        if let Some(source) = source {
            let latency = received.saturating_sub(source);
            let offset = self
                .latency
                .iter()
                .map(|(_, l)| *l)
                .min()
                .unwrap_or(latency);
            placed = source
                .saturating_add(offset)
                .clamp(received.saturating_sub(PLACEMENT_MAX_BACKFILL_MS), received);
        }
        if let Some(last) = self.last {
            placed = placed.max(last.min(received));
        }
        self.last = Some(placed);
        placed
    }
}

pub(super) struct ChartsCache {
    pub(super) charts: HashMap<ChartSeriesKey, CachedChart>,
    pub(super) raw_rows: BTreeMap<ChartRawRowKey, TelemetryRow>,
    pub(super) source_generation: HashMap<ChartSeriesKey, u64>,
    pub(super) interested_until_generation: HashMap<ChartSeriesKey, u64>,
    pub(super) generation: u64,
    pub(super) newest_ts: i64,
    pub(super) placement: HashMap<ChartSeriesKey, StreamPlacement>,
    /// The display filters the charts were built with, and their generation.
    pub(super) filters: Arc<HashMap<TelemetryTextId, FilterSpec>>,
    pub(super) filter_generation: u64,
}

impl ChartsCache {
    pub(super) fn new() -> Self {
        Self {
            charts: HashMap::new(),
            raw_rows: BTreeMap::new(),
            source_generation: HashMap::new(),
            interested_until_generation: HashMap::new(),
            generation: 0,
            newest_ts: 0,
            placement: HashMap::new(),
            filters: Arc::default(),
            filter_generation: 0,
        }
    }

    /// Takes up changed display filters: a chart whose filter changed is
    /// rebuilt from the kept rows on its next draw, and its source generation
    /// moves so views redraw. One atomic load when nothing changed.
    pub(super) fn sync_display_filters(&mut self) {
        let generation = super::super::display_filter::generation();
        if generation == self.filter_generation {
            return;
        }
        self.filter_generation = generation;
        let next = super::super::display_filter::specs();
        let changed =
            |data_type: &TelemetryTextId| self.filters.get(data_type) != next.get(data_type);
        let keys = self
            .source_generation
            .keys()
            .chain(self.charts.keys())
            .filter(|key| changed(&key.data_type))
            .copied()
            .collect::<HashSet<_>>();
        self.filters = next;
        if keys.is_empty() {
            return;
        }
        self.generation = self.generation.wrapping_add(1).max(1);
        for key in keys {
            self.charts.remove(&key);
            self.source_generation.insert(key, self.generation);
        }
    }

    pub(super) fn filter_for(&self, key: ChartSeriesKey) -> Option<FilterSpec> {
        self.filters.get(&key.data_type).copied()
    }

    pub(super) fn ingest_row(&mut self, r: &TelemetryRow) {
        self.ingest_rows(std::slice::from_ref(r));
    }

    /// Chart copies of `rows`, in receipt order, with `received_timestamp_ms`
    /// set to their chart placement. The input rows are never modified.
    pub(super) fn placed_rows(&mut self, rows: &[TelemetryRow]) -> Vec<TelemetryRow> {
        let mut ordered = rows.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|row| telemetry_row_received_ms(row));
        for row in &ordered {
            self.placement
                .entry(ChartSeriesKey::from_row(row))
                .or_default()
                .observe(telemetry_row_received_ms(row), row.source_timestamp_ms);
        }
        ordered
            .into_iter()
            .map(|row| {
                let mut placed = row.clone();
                placed.received_timestamp_ms = self
                    .placement
                    .entry(ChartSeriesKey::from_row(row))
                    .or_default()
                    .place(telemetry_row_received_ms(row), row.source_timestamp_ms);
                placed
            })
            .collect()
    }

    pub(super) fn ingest_rows(&mut self, rows: &[TelemetryRow]) {
        let placed = self.placed_rows(rows);
        self.ingest_placed_rows(&placed);
    }

    pub(super) fn ingest_placed_rows(&mut self, rows: &[TelemetryRow]) {
        self.sync_display_filters();
        self.generation = self.generation.wrapping_add(1).max(1);
        // A websocket/UI flush can contain rows in a different order from their
        // receipt timestamps. Feed the fixed-bucket cache chronologically:
        // otherwise its freeze rule drops earlier samples in the same batch.
        // Keep the normal ordered path allocation-free; never modify raw input.
        let ordered = if rows
            .windows(2)
            .any(|pair| telemetry_row_received_ms(&pair[0]) > telemetry_row_received_ms(&pair[1]))
        {
            let mut ordered = rows.iter().collect::<Vec<_>>();
            ordered.sort_by_key(|row| telemetry_row_received_ms(row));
            Some(ordered)
        } else {
            None
        };
        let already_ordered = if ordered.is_none() { rows } else { &[] };
        let ordered_rows = already_ordered
            .iter()
            .chain(ordered.iter().flatten().copied());
        for row in ordered_rows {
            self.store_raw_row_without_prune(row);
            self.note_source_row(row);
            self.ingest_interested_row(row);

            for derived in derived_chart_rows(row) {
                self.note_source_row(&derived);
                self.ingest_interested_row(&derived);
            }
        }
        self.prune_raw_rows();
        self.prune_interest();
    }

    pub(super) fn store_rows_for_later(&mut self, rows: &[TelemetryRow]) {
        self.sync_display_filters();
        self.generation = self.generation.wrapping_add(1).max(1);
        for row in &self.placed_rows(rows) {
            self.store_raw_row_without_prune(row);
            self.note_source_row(row);
        }
        self.prune_raw_rows();
        self.prune_interest();
    }

    pub(super) fn store_raw_row_without_prune(&mut self, r: &TelemetryRow) {
        let plot_ts = telemetry_row_received_ms(r);
        if self.newest_ts == 0 || plot_ts > self.newest_ts {
            self.newest_ts = plot_ts;
        }
        let key = ChartRawRowKey {
            bucket: plot_ts.div_euclid(BUCKET_MS),
            data_type: r.interned_data_type_id(),
            sender_id: r.interned_sender_id(),
        };
        self.raw_rows.insert(key, r.clone());
    }

    pub(super) fn prune_raw_rows(&mut self) {
        if self.newest_ts == 0 {
            return;
        }
        let oldest_allowed_bid = self
            .newest_ts
            .saturating_sub(telemetry_history_retention_ms())
            .div_euclid(BUCKET_MS);
        while self
            .raw_rows
            .first_key_value()
            .is_some_and(|(key, _)| key.bucket < oldest_allowed_bid)
        {
            self.raw_rows.pop_first();
        }
    }

    pub(super) fn note_source_row(&mut self, r: &TelemetryRow) {
        for_each_chart_key(r, |key| {
            self.source_generation.insert(key, self.generation);
        });
    }

    pub(super) fn ingest_interested_row(&mut self, r: &TelemetryRow) {
        for_each_chart_key(r, |key| {
            if !self.is_key_interested(key) {
                return;
            }
            let spec = self.filters.get(&key.data_type).copied();
            let chart = self.charts.entry(key).or_insert_with(CachedChart::new);
            chart.ingest_filtered(r, spec);
            chart.source_generation = self.generation;
        });
    }

    pub(super) fn is_key_interested(&self, key: ChartSeriesKey) -> bool {
        self.interested_until_generation
            .get(&key)
            .is_some_and(|until| *until >= self.generation)
    }

    pub(super) fn prune_interest(&mut self) {
        let generation = self.generation;
        let expired = self
            .interested_until_generation
            .iter()
            .filter_map(|(key, until)| {
                if *until < generation {
                    Some(*key)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        self.interested_until_generation
            .retain(|_, until| *until >= generation);
        for key in expired {
            self.charts.remove(&key);
        }
    }

    pub(super) fn mark_interested(&mut self, key: ChartSeriesKey) {
        self.interested_until_generation.insert(
            key,
            self.generation
                .saturating_add(CHART_INTEREST_TTL_GENERATIONS),
        );
    }

    pub(super) fn ensure_interested_chart(&mut self, key: ChartSeriesKey) {
        self.sync_display_filters();
        self.mark_interested(key);
        let source_generation = self.source_generation.get(&key).copied().unwrap_or(0);
        let existing_chart = self.charts.get(&key);
        let chart_generation = existing_chart
            .map(|chart| chart.source_generation)
            .unwrap_or(0);
        if existing_chart.is_none() {
            self.rebuild_chart_for_key(key, source_generation);
            return;
        }
        if chart_generation >= source_generation {
            return;
        }
        self.rebuild_chart_for_key(key, source_generation);
    }

    /// Kept rows of these data types (every sender), oldest first.
    pub(super) fn history_rows(&self, data_types: &HashSet<TelemetryTextId>) -> Vec<TelemetryRow> {
        self.raw_rows
            .iter()
            .filter(|(key, _)| data_types.contains(&key.data_type))
            .map(|(_, row)| row.clone())
            .collect()
    }

    pub(super) fn source_generation_for_key(&self, key: ChartSeriesKey) -> u64 {
        self.source_generation.get(&key).copied().unwrap_or(0)
    }

    pub(super) fn rebuild_chart_for_key(&mut self, key: ChartSeriesKey, source_generation: u64) {
        let rows = self.raw_rows.values().cloned().collect::<Vec<_>>();
        let mut chart = CachedChart::new();
        for row in rows.iter() {
            self.ingest_row_for_key(&mut chart, key, row);
            for derived in derived_chart_rows(row) {
                self.ingest_row_for_key(&mut chart, key, &derived);
            }
        }
        chart.source_generation = source_generation;
        self.charts.insert(key, chart);
    }

    pub(super) fn ingest_row_for_key(
        &self,
        chart: &mut CachedChart,
        key: ChartSeriesKey,
        row: &TelemetryRow,
    ) {
        let mut matched = false;
        for_each_chart_key(row, |candidate| {
            if candidate == key {
                matched = true;
            }
        });
        if matched {
            chart.ingest_filtered(row, self.filter_for(key));
        }
    }

    pub(super) fn get(
        &mut self,
        dt: &str,
        w: f32,
        h: f32,
    ) -> (Rc<Vec<ChartRenderChunk>>, f32, f32, f32) {
        let chart_key = ChartSeriesKey::from_query(dt);
        self.ensure_interested_chart(chart_key);
        if let Some(c) = self.charts.get_mut(&chart_key) {
            c.build_if_needed(w, h);
            (c.chunks.clone(), c.disp_min, c.disp_max, c.span_min)
        } else {
            (Rc::new(Vec::new()), 0.0, 1.0, 0.0)
        }
    }

    #[allow(dead_code)]
    pub(super) fn request_refit(&mut self) {
        for ch in self.charts.values_mut() {
            ch.request_refit();
        }
    }
}

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct ChartRawRowKey {
    pub(super) bucket: i64,
    pub(super) data_type: TelemetryTextId,
    pub(super) sender_id: TelemetryTextId,
}

#[derive(Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub(super) struct ChartSeriesKey {
    pub(super) data_type: TelemetryTextId,
    pub(super) sender_id: TelemetryTextId,
}

impl ChartSeriesKey {
    pub(super) fn from_row(row: &TelemetryRow) -> Self {
        Self {
            data_type: row.interned_data_type_id(),
            sender_id: row.interned_sender_id(),
        }
    }

    pub(super) fn from_query(key: &str) -> Self {
        if let Some((data_type, sender_id)) = key.split_once("@@") {
            return Self {
                data_type: intern_telemetry_text(data_type),
                sender_id: intern_telemetry_text(sender_id),
            };
        }
        Self {
            data_type: intern_telemetry_text(key),
            sender_id: TelemetryTextId::EMPTY,
        }
    }
}

pub(super) fn for_each_chart_key(row: &TelemetryRow, mut visit: impl FnMut(ChartSeriesKey)) {
    let base = ChartSeriesKey::from_row(row);
    visit(ChartSeriesKey {
        data_type: base.data_type,
        sender_id: TelemetryTextId::EMPTY,
    });
    if !base.sender_id.is_empty() {
        visit(base);
    }
}

pub(super) fn derived_chart_rows(row: &TelemetryRow) -> Vec<TelemetryRow> {
    let _ = row;
    Vec::new()
}

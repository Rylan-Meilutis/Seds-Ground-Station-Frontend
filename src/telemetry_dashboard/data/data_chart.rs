#![allow(clippy::missing_const_for_thread_local)]

// frontend/src/telemetry_dashboard/data_chart.rs
//
// Stable chart buckets (artifact-free):
// - Fixed bucket grid in absolute time (epoch-aligned).
// - Historical bucket values NEVER change (only newest bucket is "live").
// - Rendering uses the last N buckets -> stable X ordering, stable per-bucket Y.
//
// Keeps the API:
//   charts_cache_reset_and_ingest(rows)
//   charts_cache_ingest_row(row)
//   charts_cache_get(data_type, width, height) -> ([d;8], y_min, y_max, span_min)
//
// Y-axis:
// - Expand immediately (never clip)
// - Shrink only on explicit refit (charts_cache_request_refit)
// - Padding added around range
//
// Span:
// - Expand immediately
// - Shrink only on refit
//
// IMPORTANT:
// - This intentionally trades “perfect accuracy for late/out-of-order samples”
//   for visual stability: once a bucket is in the past, it is frozen.

use super::types::{TelemetryRow, TelemetryTextId, intern_telemetry_text};
use dioxus::prelude::*;
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use super::{
    HISTORY_MS, telemetry_history_retention_ms, telemetry_row_received_ms, telemetry_view_window_ms,
};

static SENDER_SPLIT_DATA_TYPES: OnceLock<Mutex<HashSet<TelemetryTextId>>> = OnceLock::new();
static CHART_DRAW_QUEUE: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
static CHART_DRAW_FLUSH_SCHEDULED: AtomicBool = AtomicBool::new(false);

/// The page was replaced (the webview reloaded its document): the canvas
/// renderer must be installed into the new page, and draws queued for the old
/// page's canvases, with their flush task, went with the old virtual dom.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reset_for_new_document() {
    CHART_CANVAS_RENDERER_INSTALLED.store(false, Ordering::SeqCst);
    if let Some(queue) = CHART_DRAW_QUEUE.get()
        && let Ok(mut pending) = queue.lock()
    {
        pending.clear();
    }
    CHART_DRAW_FLUSH_SCHEDULED.store(false, Ordering::Release);
}

pub fn configure_sender_split_data_types(data_types: &[String]) {
    let configured = SENDER_SPLIT_DATA_TYPES.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut configured) = configured.lock() {
        *configured = data_types
            .iter()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(intern_telemetry_text)
            .collect();
    }
}

pub fn sender_scoped_chart_key(data_type: &str, sender_id: &str) -> String {
    format!("{data_type}@@{sender_id}")
}

// -------------------------
// Bucket grid configuration
// -------------------------
//
// This is our downsample timebase.
// Smaller = more detail, more points.
// Larger = smoother, fewer points.
//
// 20ms = 50Hz plotted. 40ms = 25Hz plotted. 100ms = 10Hz plotted.
const BUCKET_MS: i64 = 20;
pub const CHART_GRID_LEFT: f64 = 96.0;
pub const CHART_GRID_RIGHT_PAD: f64 = 20.0;
pub const CHART_GRID_TOP: f64 = 20.0;
pub const CHART_GRID_BOTTOM_PAD: f64 = 52.0;
pub const CHART_X_LABEL_LEFT_INSET: f64 = 28.0;
pub const CHART_X_LABEL_BOTTOM: f64 = 14.0;
pub const CHART_Y_LABEL_LEFT: f64 = 10.0;
pub const CHART_Y_LABEL_MAX_WIDTH: f64 = 64.0;

// Only this many most-recent buckets are kept (hard cap besides HISTORY_MS).
// Keep enough to cover the full HISTORY_MS window at BUCKET_MS granularity.
// Only recent buckets are mutable. Older buckets are frozen.
// Allow a few buckets for packet jitter/reordering on slower devices.
const LIVE_BUCKETS_BACK: i64 = 3;
const CURVE_MIN_DELTA_PX: f32 = 0.35;
const RENDER_CHUNK_MS: i64 = 30_000;
const SMOOTHING_MAX_POINTS_PER_SEGMENT: usize = 240;
const TARGET_PIXELS_PER_SAMPLE: f32 = 2.0;
const MIN_RENDER_COLUMNS: f32 = 96.0;

// Avoid zero span
const MIN_SPAN_MS: i64 = 1_000;

// X-span refit tuning (used only when refit_pending=true)
const X_SHRINK_ALPHA: f32 = 0.18;
const X_SHRINK_EPS_MS: i64 = 250;

// Y-range tuning
const Y_SHRINK_ALPHA: f32 = 0.10; // used only during refit_pending
const Y_PAD_FRAC: f32 = 0.06;
// Preserve microvolt-scale input detail. Relative padding also keeps f32
// endpoints distinct for large values; a fixed millivolt floor hid P6 data.
const Y_MIN_PAD_ABS: f32 = 1e-12;
fn y_resolution(min: f32, max: f32) -> f32 {
    (min.abs().max(max.abs()) * f32::EPSILON * 4.0).max(Y_MIN_PAD_ABS)
}
const CHART_INTEREST_TTL_GENERATIONS: u64 = 50_000;

#[allow(dead_code)]
pub fn charts_cache_request_refit() {
    CHARTS_CACHE.with(|c| c.borrow_mut().request_refit());
}

#[allow(dead_code)]
pub fn charts_cache_clear_active() {
    CHARTS_CACHE.with(|c| {
        *c.borrow_mut() = ChartsCache::new();
    });
}

// ============================================================
// Global cache
// ============================================================

thread_local! {
    static CHARTS_CACHE: RefCell<ChartsCache> = RefCell::new(ChartsCache::new());
    static RESEED_CACHE: RefCell<Option<ChartsCache>> = const { RefCell::new(None) };
}

pub fn _charts_cache_is_dirty(data_type: &str) -> bool {
    CHARTS_CACHE.with(|c| {
        let c = c.borrow();
        c.charts
            .get(&ChartSeriesKey::from_query(data_type))
            .map(|ch| ch.dirty)
            .unwrap_or(false)
    })
}

pub fn charts_cache_begin_reseed_build() {
    RESEED_CACHE.with(|c| {
        *c.borrow_mut() = Some(ChartsCache::new());
    });
}

pub fn charts_cache_cancel_reseed_build() {
    RESEED_CACHE.with(|c| {
        c.borrow_mut().take();
    });
}

pub fn charts_cache_reseed_ingest_rows(rows: &[TelemetryRow]) {
    if rows.is_empty() {
        return;
    }
    RESEED_CACHE.with(|c| {
        if let Some(cache) = c.borrow_mut().as_mut() {
            cache.ingest_rows(rows);
        }
    });
}

pub fn charts_cache_finish_reseed_build() {
    RESEED_CACHE.with(|slot| {
        if let Some(new_cache) = slot.borrow_mut().take() {
            CHARTS_CACHE.with(|active| {
                *active.borrow_mut() = new_cache;
            });
        }
    });
}

pub fn charts_cache_ingest_row(row: &TelemetryRow) {
    CHARTS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.ingest_row(row);
    });
}

pub fn accel_filter_note(key: &str) -> Option<String> {
    CHARTS_CACHE.with(|cache| {
        let cache = cache.borrow();
        let chart = cache.charts.get(&ChartSeriesKey::from_query(key))?;
        if !chart.preserve_peaks { return None; }
        let suspicious: usize = chart.accel_filters.values().map(|f| f.suspicious).sum();
        let invalid: usize = chart.accel_filters.values().map(|f| f.invalid).sum();
        Some(format!("Acceleration display: causal screening, no look-ahead; peaks preserved. {suspicious} suspect samples retained; {invalid} invalid values omitted. Raw recordings unchanged."))
    })
}

pub fn charts_cache_ingest_rows(rows: &[TelemetryRow]) {
    if rows.is_empty() {
        return;
    }
    CHARTS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.ingest_rows(rows);
    });
}

pub fn charts_cache_store_rows_for_later(rows: &[TelemetryRow]) {
    if rows.is_empty() {
        return;
    }
    CHARTS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.store_rows_for_later(rows);
    });
}

/// Returns:
/// - chunked path groups for canvas rendering
/// - y_min, y_max (labels)
/// - span_min (minutes of effective window)
pub fn charts_cache_get(
    data_type: &str,
    width: f32,
    height: f32,
) -> (Rc<Vec<ChartRenderChunk>>, f32, f32, f32) {
    CHARTS_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.get(data_type, width, height)
    })
}

pub fn charts_cache_source_generation(data_type: &str) -> u64 {
    CHARTS_CACHE.with(|c| {
        c.borrow()
            .source_generation_for_key(ChartSeriesKey::from_query(data_type))
    })
}

pub fn charts_cache_source_generation_multi(series: &[(String, usize)]) -> u64 {
    CHARTS_CACHE.with(|c| {
        let cache = c.borrow();
        series
            .iter()
            .map(|(key, _)| cache.source_generation_for_key(ChartSeriesKey::from_query(key)))
            .max()
            .unwrap_or(0)
    })
}

pub fn charts_cache_get_subset(
    data_type: &str,
    channels: &[usize],
    width: f32,
    height: f32,
) -> (Rc<Vec<ChartRenderChunk>>, f32, f32, f32) {
    CHARTS_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let chart_key = ChartSeriesKey::from_query(data_type);
        c.ensure_interested_chart(chart_key);
        if let Some(chart) = c.charts.get_mut(&chart_key) {
            chart.build_subset(channels, width, height)
        } else {
            (Rc::new(Vec::new()), 0.0, 1.0, 0.0)
        }
    })
}

#[allow(dead_code)]
pub fn charts_cache_get_subset_per_series(
    data_type: &str,
    channels: &[usize],
    width: f32,
    height: f32,
) -> PerSeriesChartCacheResult {
    charts_cache_get_subset_per_series_with_grid(
        data_type,
        channels,
        width,
        height,
        CHART_GRID_LEFT as f32,
        CHART_GRID_RIGHT_PAD as f32,
        CHART_GRID_TOP as f32,
        CHART_GRID_BOTTOM_PAD as f32,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn charts_cache_get_subset_per_series_with_grid(
    data_type: &str,
    channels: &[usize],
    width: f32,
    height: f32,
    grid_left: f32,
    grid_right_pad: f32,
    grid_top: f32,
    grid_bottom_pad: f32,
) -> PerSeriesChartCacheResult {
    CHARTS_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let chart_key = ChartSeriesKey::from_query(data_type);
        c.ensure_interested_chart(chart_key);
        if let Some(chart) = c.charts.get_mut(&chart_key) {
            chart.build_subset_per_series_with_grid(
                channels,
                width,
                height,
                grid_left,
                grid_right_pad,
                grid_top,
                grid_bottom_pad,
            )
        } else {
            (Rc::new(Vec::new()), Rc::new(Vec::new()), 0.0)
        }
    })
}

#[allow(dead_code)]
pub fn charts_cache_get_multi_series_per_series(
    series: &[(String, usize)],
    width: f32,
    height: f32,
) -> PerSeriesChartCacheResult {
    charts_cache_get_multi_series_per_series_with_grid(
        series,
        width,
        height,
        CHART_GRID_LEFT as f32,
        CHART_GRID_RIGHT_PAD as f32,
        CHART_GRID_TOP as f32,
        CHART_GRID_BOTTOM_PAD as f32,
    )
}

pub fn charts_cache_get_multi_series_per_series_with_grid(
    series: &[(String, usize)],
    width: f32,
    height: f32,
    grid_left: f32,
    grid_right_pad: f32,
    grid_top: f32,
    grid_bottom_pad: f32,
) -> PerSeriesChartCacheResult {
    CHARTS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        let series_count = series.len();
        if series_count == 0 {
            return (Rc::new(Vec::new()), Rc::new(Vec::new()), 0.0);
        }

        let mut merged: BTreeMap<i64, ChartRenderChunk> = BTreeMap::new();
        let mut series_scales = Vec::with_capacity(series_count);
        let mut span_min = 0.0_f32;

        for (series_idx, (data_type, channel)) in series.iter().enumerate() {
            let chart_key = ChartSeriesKey::from_query(data_type);
            cache.ensure_interested_chart(chart_key);
            let Some(chart) = cache.charts.get_mut(&chart_key) else {
                series_scales.push(None);
                continue;
            };
            let (chunks, scales, next_span_min) = chart.build_subset_per_series_with_grid(
                &[*channel],
                width,
                height,
                grid_left,
                grid_right_pad,
                grid_top,
                grid_bottom_pad,
            );
            span_min = span_min.max(next_span_min);
            series_scales.push(scales.first().copied().flatten());

            for chunk in chunks.iter() {
                let entry = merged.entry(chunk.id).or_insert_with(|| ChartRenderChunk {
                    id: chunk.id,
                    x: chunk.x,
                    width: chunk.width,
                    right: chunk.right,
                    paths: vec![String::new(); series_count],
                    gap_paths: vec![String::new(); series_count],
                    ovr_paths: vec![String::new(); series_count],
                    ovr_band: String::new(),
                    signature: 0,
                    live: false,
                });
                entry.x = entry.x.min(chunk.x);
                entry.right = entry.right.max(chunk.right);
                entry.width = entry.right - entry.x;
                entry.live |= chunk.live;
                if let Some(path) = chunk.paths.first() {
                    entry.paths[series_idx] = path.clone();
                }
                if let Some(gap_path) = chunk.gap_paths.first() {
                    entry.gap_paths[series_idx] = gap_path.clone();
                }
                if let Some(ovr_path) = chunk.ovr_paths.first() {
                    entry.ovr_paths[series_idx] = ovr_path.clone();
                }
                entry.ovr_band.push_str(&chunk.ovr_band);
            }
        }

        let chunks = merged
            .into_values()
            .filter_map(|mut chunk| {
                if chunk.paths.iter().all(|path| path.is_empty())
                    && chunk.gap_paths.iter().all(|path| path.is_empty())
                    && chunk.ovr_band.is_empty()
                {
                    return None;
                }
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                chunk.id.hash(&mut hasher);
                chunk.x.to_bits().hash(&mut hasher);
                chunk.width.to_bits().hash(&mut hasher);
                chunk.right.to_bits().hash(&mut hasher);
                chunk.paths.hash(&mut hasher);
                chunk.gap_paths.hash(&mut hasher);
                chunk.ovr_paths.hash(&mut hasher);
                chunk.ovr_band.hash(&mut hasher);
                chunk.signature = hasher.finish();
                Some(chunk)
            })
            .collect::<Vec<_>>();

        (Rc::new(chunks), Rc::new(series_scales), span_min)
    })
}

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
const PLACEMENT_WINDOW_MS: i64 = 10_000;
const PLACEMENT_CLOCK_STEP_MS: i64 = 5_000;
const PLACEMENT_MAX_BACKFILL_MS: i64 = 5_000;

#[derive(Default)]
struct StreamPlacement {
    // (receipt, receipt - source) over the recent window.
    latency: VecDeque<(i64, i64)>,
    last: Option<i64>,
}

impl StreamPlacement {
    /// Records one row's latency. Every row of a batch is observed before any
    /// is placed, so a burst anchors on its newest (lowest-latency) row.
    fn observe(&mut self, received: i64, source: Option<i64>) {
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

    fn place(&mut self, received: i64, source: Option<i64>) -> i64 {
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

struct ChartsCache {
    charts: HashMap<ChartSeriesKey, CachedChart>,
    raw_rows: BTreeMap<ChartRawRowKey, TelemetryRow>,
    source_generation: HashMap<ChartSeriesKey, u64>,
    interested_until_generation: HashMap<ChartSeriesKey, u64>,
    generation: u64,
    newest_ts: i64,
    placement: HashMap<ChartSeriesKey, StreamPlacement>,
}

impl ChartsCache {
    fn new() -> Self {
        Self {
            charts: HashMap::new(),
            raw_rows: BTreeMap::new(),
            source_generation: HashMap::new(),
            interested_until_generation: HashMap::new(),
            generation: 0,
            newest_ts: 0,
            placement: HashMap::new(),
        }
    }

    fn _clear(&mut self) {
        self.charts.clear();
        self.raw_rows.clear();
        self.source_generation.clear();
        self.interested_until_generation.clear();
        self.generation = 0;
        self.newest_ts = 0;
        self.placement.clear();
    }

    fn ingest_row(&mut self, r: &TelemetryRow) {
        self.ingest_rows(std::slice::from_ref(r));
    }

    /// Chart copies of `rows`, in receipt order, with `received_timestamp_ms`
    /// set to their chart placement. The input rows are never modified.
    fn placed_rows(&mut self, rows: &[TelemetryRow]) -> Vec<TelemetryRow> {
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

    fn ingest_rows(&mut self, rows: &[TelemetryRow]) {
        let placed = self.placed_rows(rows);
        self.ingest_placed_rows(&placed);
    }

    fn ingest_placed_rows(&mut self, rows: &[TelemetryRow]) {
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

    fn store_rows_for_later(&mut self, rows: &[TelemetryRow]) {
        self.generation = self.generation.wrapping_add(1).max(1);
        for row in &self.placed_rows(rows) {
            self.store_raw_row_without_prune(row);
            self.note_source_row(row);
        }
        self.prune_raw_rows();
        self.prune_interest();
    }

    fn store_raw_row_without_prune(&mut self, r: &TelemetryRow) {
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

    fn prune_raw_rows(&mut self) {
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

    fn note_source_row(&mut self, r: &TelemetryRow) {
        for_each_chart_key(r, |key| {
            self.source_generation.insert(key, self.generation);
        });
    }

    fn ingest_interested_row(&mut self, r: &TelemetryRow) {
        for_each_chart_key(r, |key| {
            if !self.is_key_interested(key) {
                return;
            }
            let chart = self.charts.entry(key).or_insert_with(CachedChart::new);
            chart.ingest(r);
            chart.source_generation = self.generation;
        });
    }

    fn is_key_interested(&self, key: ChartSeriesKey) -> bool {
        self.interested_until_generation
            .get(&key)
            .is_some_and(|until| *until >= self.generation)
    }

    fn prune_interest(&mut self) {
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

    fn mark_interested(&mut self, key: ChartSeriesKey) {
        self.interested_until_generation.insert(
            key,
            self.generation
                .saturating_add(CHART_INTEREST_TTL_GENERATIONS),
        );
    }

    fn ensure_interested_chart(&mut self, key: ChartSeriesKey) {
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

    fn source_generation_for_key(&self, key: ChartSeriesKey) -> u64 {
        self.source_generation.get(&key).copied().unwrap_or(0)
    }

    fn rebuild_chart_for_key(&mut self, key: ChartSeriesKey, source_generation: u64) {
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

    fn ingest_row_for_key(&self, chart: &mut CachedChart, key: ChartSeriesKey, row: &TelemetryRow) {
        let mut matched = false;
        for_each_chart_key(row, |candidate| {
            if candidate == key {
                matched = true;
            }
        });
        if matched {
            chart.ingest(row);
        }
    }

    fn get(&mut self, dt: &str, w: f32, h: f32) -> (Rc<Vec<ChartRenderChunk>>, f32, f32, f32) {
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
    fn request_refit(&mut self) {
        for ch in self.charts.values_mut() {
            ch.request_refit();
        }
    }
}

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
struct ChartRawRowKey {
    bucket: i64,
    data_type: TelemetryTextId,
    sender_id: TelemetryTextId,
}

#[derive(Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
struct ChartSeriesKey {
    data_type: TelemetryTextId,
    sender_id: TelemetryTextId,
}

impl ChartSeriesKey {
    fn from_row(row: &TelemetryRow) -> Self {
        Self {
            data_type: row.interned_data_type_id(),
            sender_id: row.interned_sender_id(),
        }
    }

    fn from_query(key: &str) -> Self {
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

fn for_each_chart_key(row: &TelemetryRow, mut visit: impl FnMut(ChartSeriesKey)) {
    let base = ChartSeriesKey::from_row(row);
    visit(ChartSeriesKey {
        data_type: base.data_type,
        sender_id: TelemetryTextId::EMPTY,
    });
    if !base.sender_id.is_empty() {
        visit(base);
    }
}

fn derived_chart_rows(row: &TelemetryRow) -> Vec<TelemetryRow> {
    let _ = row;
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::{
        charts_cache_clear_active, charts_cache_get,
        charts_cache_get_multi_series_per_series_with_grid, charts_cache_ingest_row,
        configure_sender_split_data_types,
    };
    use crate::telemetry_dashboard::types::TelemetryRow;

    #[test]
    fn microvolt_chart_range_preserves_detail_and_startup_peaks() {
        let (mut lo, mut hi) = (0.0000276, 0.0000278);
        super::CachedChart::stabilize_raw_range(&mut lo, &mut hi);
        let (lo, hi) = super::CachedChart::apply_padding(lo, hi);
        assert!(lo < 0.0000276 && hi > 0.0000278);
        assert!(hi - lo < 0.000001);
        let (lo, hi) = super::CachedChart::apply_padding(0.0000277, 0.03);
        assert!(lo < 0.0000277 && hi > 0.03, "Never erase an actual peak");
        for center in [0.0, 0.0000277, 1000.0] {
            let (mut lo, mut hi) = (center, center);
            super::CachedChart::stabilize_raw_range(&mut lo, &mut hi);
            assert!(lo.is_finite() && hi.is_finite() && lo < hi);
        }
    }

    fn sourced(data_type: &str, received: i64, source: i64, value: f32) -> TelemetryRow {
        let mut row = TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: Some(source),
            timestamp_ms: received,
            received_timestamp_ms: received,
            data_type: data_type.into(),
            data_type_id: Default::default(),
            sender_id: "FC".into(),
            sender_id_id: Default::default(),
            values: vec![Some(value)],
        };
        row.refresh_interned_ids();
        row
    }

    fn bucket_ids(cache: &mut super::ChartsCache, key: &str) -> Vec<i64> {
        cache.get(key, 1200.0, 260.0);
        cache.charts[&super::ChartSeriesKey::from_query(key)]
            .buckets
            .iter()
            .map(|bucket| bucket.id)
            .collect()
    }

    /// A radio burst delivers five 5 Hz samples in one batch at one client
    /// time. The chart keeps their source spacing, newest at the receipt.
    #[test]
    fn burst_rows_plot_at_their_source_spacing() {
        let base = 1_700_000_100_000;
        let received = base + 1_400;
        let rows: Vec<_> = (0..5)
            .map(|i| sourced("BAROMETER_DATA", received, base + i * 200, i as f32))
            .collect();
        let mut cache = super::ChartsCache::new();
        cache.ensure_interested_chart(super::ChartSeriesKey::from_query("BAROMETER_DATA@@FC"));
        cache.ingest_rows(&rows);
        let ids = bucket_ids(&mut cache, "BAROMETER_DATA@@FC");
        let step = 200 / super::BUCKET_MS;
        let newest = received.div_euclid(super::BUCKET_MS);
        assert_eq!(
            ids,
            (0..5).map(|i| newest - (4 - i) * step).collect::<Vec<_>>()
        );
        // The input rows, which also feed latest-value displays, are untouched.
        assert!(rows.iter().all(|row| row.received_timestamp_ms == received));
    }

    /// Samples lost on the link stay a gap: placement never fills time the
    /// source did not cover.
    #[test]
    fn lost_samples_remain_a_gap() {
        let base = 1_700_000_200_000;
        let mut cache = super::ChartsCache::new();
        cache.ensure_interested_chart(super::ChartSeriesKey::from_query("BAROMETER_DATA@@FC"));
        cache.ingest_rows(
            &[0, 200, 400].map(|s| sourced("BAROMETER_DATA", base + 1_000, base + s, 1.0)),
        );
        // 600..2200 never arrived.
        cache.ingest_rows(
            &[2_400, 2_600].map(|s| sourced("BAROMETER_DATA", base + 3_000, base + s, 2.0)),
        );
        let ids = bucket_ids(&mut cache, "BAROMETER_DATA@@FC");
        assert_eq!(ids.len(), 5);
        let gap = ids[3] - ids[2];
        assert!(
            gap * super::BUCKET_MS >= 1_800,
            "lost samples must leave a gap, got {} ms",
            gap * super::BUCKET_MS
        );
        assert!(ids.windows(2).all(|pair| pair[1] > pair[0]));
    }

    /// A board clock step must not stack or drop history.
    #[test]
    fn source_clock_step_restarts_placement_at_receipt() {
        let base = 1_700_000_300_000;
        let mut cache = super::ChartsCache::new();
        cache.ensure_interested_chart(super::ChartSeriesKey::from_query("BAROMETER_DATA@@FC"));
        cache.ingest_rows(&[sourced("BAROMETER_DATA", base, base - 100, 1.0)]);
        // The source clock jumps 48 s back (as seen on AV-bay boards).
        cache.ingest_rows(&[sourced("BAROMETER_DATA", base + 200, base - 48_000, 2.0)]);
        cache.ingest_rows(&[sourced("BAROMETER_DATA", base + 400, base - 47_800, 3.0)]);
        let ids = bucket_ids(&mut cache, "BAROMETER_DATA@@FC");
        assert_eq!(ids.len(), 3);
        assert_eq!(
            *ids.last().unwrap(),
            (base + 400).div_euclid(super::BUCKET_MS)
        );
    }

    #[test]
    fn accel_batch_order_does_not_drop_samples_or_create_spikes() {
        let rows: Vec<_> = (0..400)
            .map(|i| {
                let timestamp_ms = 1_700_000_000_000 + i * 200;
                TelemetryRow {
                    over_range: 0,
                    over_range_low: 0,
                    source_timestamp_ms: None,
                    timestamp_ms,
                    received_timestamp_ms: timestamp_ms,
                    data_type: "ACCEL_DATA".into(),
                    data_type_id: Default::default(),
                    sender_id: "FC".into(),
                    sender_id_id: Default::default(),
                    values: vec![Some(0.1), Some(-0.2), Some(9.81)],
                }
            })
            .collect();
        let key = super::ChartSeriesKey::from_query("ACCEL_DATA@@FC");
        let mut cache = super::ChartsCache::new();
        cache.ensure_interested_chart(key);
        for batch in rows.chunks(10) {
            let reversed: Vec<_> = batch.iter().rev().cloned().collect();
            cache.ingest_rows(&reversed);
            cache.get("ACCEL_DATA@@FC", 1200.0, 260.0);
        }
        let chart = &cache.charts[&key];
        assert_eq!(chart.buckets.len(), rows.len());
        for bucket in &chart.buckets {
            assert_eq!(bucket.last, vec![0.1, -0.2, 9.81]);
        }
        // A real acceleration event must remain visible, not be flattened by
        // the batching fix. Raw records and acquisition are never filtered.
        let mut event = rows.last().unwrap().clone();
        event.timestamp_ms += 200;
        event.received_timestamp_ms += 200;
        event.values[0] = Some(20.0);
        cache.ingest_row(&event);
        assert_eq!(cache.charts[&key].buckets.back().unwrap().last[0], 20.0);
        let buckets = cache.charts[&key].view_buckets(0, i64::MAX / super::BUCKET_MS, 10_000);
        assert!(buckets.iter().any(|b| b.last[0] == 20.0));
    }

    #[test]
    fn does_not_derive_calibrated_loadcell_chart_rows_from_raw_samples() {
        charts_cache_clear_active();

        for i in 0..3 {
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: 1_700_000_000_000 + i * 40,
                received_timestamp_ms: 1_700_000_000_000 + i * 40,
                data_type: "KG1000".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(5.0 + i as f32)],
            });
        }

        let (weight_chunks, _, _, _) = charts_cache_get("LOADCELL_WEIGHT_KG", 1200.0, 260.0);
        let (fill_chunks, _, _, _) = charts_cache_get("LOADCELL_FILL_PERCENT", 1200.0, 260.0);

        assert!(
            weight_chunks
                .iter()
                .all(|chunk| chunk.paths.iter().all(|path| path.is_empty())),
            "raw KG1000 samples should not fabricate calibrated chart rows"
        );
        assert!(
            fill_chunks
                .iter()
                .all(|chunk| chunk.paths.iter().all(|path| path.is_empty())),
            "raw KG1000 samples should not fabricate fill-percent chart rows"
        );
    }

    #[test]
    fn combines_raw_and_derived_loadcell_series_into_distinct_paths() {
        charts_cache_clear_active();

        for i in 0..3 {
            let timestamp_ms = 1_700_000_010_000 + i * 40;
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms,
                received_timestamp_ms: timestamp_ms,
                data_type: "OX_TANK_PRESSURE".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(100.0 + i as f32)],
            });
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms,
                received_timestamp_ms: timestamp_ms,
                data_type: "KG1000".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(4.0 + i as f32)],
            });
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms,
                received_timestamp_ms: timestamp_ms,
                data_type: "LOADCELL_WEIGHT_KG".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(8.0 + i as f32)],
            });
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms,
                received_timestamp_ms: timestamp_ms,
                data_type: "LOADCELL_FILL_PERCENT".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(40.0 + i as f32)],
            });
        }

        let series = vec![
            ("OX_TANK_PRESSURE".to_string(), 0),
            ("LOADCELL_WEIGHT_KG".to_string(), 0),
            ("LOADCELL_FILL_PERCENT".to_string(), 0),
        ];
        let (chunks, scales, _) = charts_cache_get_multi_series_per_series_with_grid(
            &series, 1200.0, 260.0, 18.0, 12.0, 20.0, 52.0,
        );

        assert_eq!(scales.len(), 3);
        assert!(scales.iter().all(Option::is_some));
        for series_idx in 0..3 {
            assert!(
                chunks.iter().any(|chunk| chunk
                    .paths
                    .get(series_idx)
                    .is_some_and(|path| !path.is_empty())),
                "combined chart should include a drawable path for series index {series_idx}"
            );
        }
    }

    #[test]
    fn sparse_timestamp_jumps_do_not_allocate_intermediate_buckets() {
        let mut chart = super::CachedChart::new();
        chart.ingest(&TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: 1_700_000_000_000,
            received_timestamp_ms: 1_700_000_000_000,
            data_type: "GPS".to_string(),
            data_type_id: Default::default(),
            sender_id: "DAQ".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(1.0)],
        });
        chart.ingest(&TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: i64::MAX - 1_000,
            received_timestamp_ms: i64::MAX - 1_000,
            data_type: "GPS".to_string(),
            data_type_id: Default::default(),
            sender_id: "DAQ".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(2.0)],
        });

        assert!(
            chart.buckets.len() <= 2,
            "large timestamp jumps must not fill every missing 20 ms bucket"
        );
    }

    #[test]
    fn sender_scoped_battery_chart_builds_distinct_series() {
        charts_cache_clear_active();
        configure_sender_split_data_types(&[
            "BATTERY_VOLTAGE".to_string(),
            "BATTERY_CURRENT".to_string(),
        ]);

        for i in 0..3 {
            let timestamp_ms = 1_700_000_020_000 + i * 40;
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms,
                received_timestamp_ms: timestamp_ms,
                data_type: "BATTERY_VOLTAGE".to_string(),
                data_type_id: Default::default(),
                sender_id: "GB".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(14.0 + i as f32 * 0.1)],
            });
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms,
                received_timestamp_ms: timestamp_ms,
                data_type: "BATTERY_VOLTAGE".to_string(),
                data_type_id: Default::default(),
                sender_id: "VB".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(7.0 + i as f32 * 0.1)],
            });
        }

        let (gb_chunks, _, _, _) = charts_cache_get("BATTERY_VOLTAGE@@GB", 1200.0, 260.0);
        let (vb_chunks, _, _, _) = charts_cache_get("BATTERY_VOLTAGE@@VB", 1200.0, 260.0);

        assert!(
            gb_chunks
                .iter()
                .any(|chunk| chunk.paths.iter().any(|path| !path.is_empty())),
            "GB battery chart should build a drawable sender-scoped path"
        );
        assert!(
            vb_chunks
                .iter()
                .any(|chunk| chunk.paths.iter().any(|path| !path.is_empty())),
            "VB battery chart should build a drawable sender-scoped path"
        );
    }

    #[test]
    fn single_series_sender_scoped_battery_multi_series_path_builds_drawable_path() {
        charts_cache_clear_active();
        configure_sender_split_data_types(&["BATTERY_VOLTAGE".to_string()]);

        for i in 0..3 {
            charts_cache_ingest_row(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: 1_700_000_030_000 + i * 40,
                received_timestamp_ms: 1_700_000_030_000 + i * 40,
                data_type: "BATTERY_VOLTAGE".to_string(),
                data_type_id: Default::default(),
                sender_id: "PB".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(12.0 + i as f32 * 0.1)],
            });
        }

        let (chunks, scales, _) = charts_cache_get_multi_series_per_series_with_grid(
            &[("BATTERY_VOLTAGE@@PB".to_string(), 0)],
            1200.0,
            260.0,
            18.0,
            12.0,
            20.0,
            52.0,
        );

        assert_eq!(scales.len(), 1);
        assert!(scales[0].is_some());
        assert!(
            chunks
                .iter()
                .any(|chunk| chunk.paths.first().is_some_and(|path| !path.is_empty())),
            "single-series sender-scoped battery chart should still build a drawable path"
        );
    }

    #[test]
    fn single_point_curve_segment_is_drawable() {
        let mut path = String::new();
        super::flush_curve_segment_with_limit(&mut path, &[(10.0, 20.0)], false, 8);

        assert!(
            path.contains("L"),
            "single-point segments should emit a visible stroke, not only a move command"
        );
    }

    #[test]
    fn long_running_visible_chunks_still_allow_smoothing() {
        assert!(
            super::should_smooth_chunk(360.0, 1_500),
            "smoothing should be gated by visible density, not only raw bucket count"
        );
    }

    #[test]
    fn interpolated_gap_reuses_previous_point_when_next_chunk_starts() {
        let mut paths = vec![String::new()];
        let mut gap_paths = vec![String::new()];
        let mut segment_points = vec![Vec::new()];

        super::bridge_or_mark_gap(
            &mut paths,
            &mut gap_paths,
            &mut segment_points,
            0,
            100,
            102,
            Some((-8.0, 12.0)),
            (4.0, 16.0),
            false,
        );

        assert_eq!(segment_points[0], vec![(-8.0, 12.0)]);
        assert!(paths[0].is_empty());
        assert!(gap_paths[0].is_empty());
    }

    #[test]
    fn large_gap_keeps_solid_path_continuous_without_marking_gap() {
        let mut paths = vec![String::new()];
        let mut gap_paths = vec![String::new()];
        let mut segment_points = vec![Vec::new()];

        super::bridge_or_mark_gap(
            &mut paths,
            &mut gap_paths,
            &mut segment_points,
            0,
            100,
            1_000,
            Some((-8.0, 12.0)),
            (4.0, 16.0),
            false,
        );

        assert_eq!(segment_points[0], vec![(-8.0, 12.0)]);
        assert!(paths[0].is_empty());
        assert!(gap_paths[0].is_empty());
    }

    #[test]
    fn chart_path_stays_continuous_across_render_chunk_boundary() {
        let mut chart = super::CachedChart::new();
        let base_ts = 1_700_000_040_000;
        for i in 0..36 {
            chart.ingest(&TelemetryRow {
                over_range: 0,
                over_range_low: 0,
                source_timestamp_ms: None,
                timestamp_ms: base_ts + i * 1_000,
                received_timestamp_ms: base_ts + i * 1_000,
                data_type: "PRESSURE".to_string(),
                data_type_id: Default::default(),
                sender_id: "DAQ".to_string(),
                sender_id_id: Default::default(),
                values: vec![Some(100.0 + i as f32)],
            });
        }

        chart.build_if_needed(1200.0, 260.0);

        assert!(
            chart.chunks.len() >= 2,
            "expected enough history to span more than one render chunk"
        );
        assert!(
            chart.chunks.iter().skip(1).any(|chunk| chunk
                .paths
                .first()
                .and_then(|path| super::first_path_move_x(path))
                .is_some_and(|x| x <= 0.001)),
            "later chunks should seed their path from the previous sample position so the combined stroke stays continuous"
        );
        assert!(
            chart
                .chunks
                .iter()
                .all(|chunk| chunk.gap_paths.first().is_none_or(String::is_empty)),
            "1 Hz data should remain interpolated without explicit gap strokes"
        );
    }

    fn ovr_row(ts: i64, value: Option<f32>, over_range: u32, over_range_low: u32) -> TelemetryRow {
        TelemetryRow {
            over_range,
            over_range_low,
            source_timestamp_ms: None,
            timestamp_ms: ts,
            received_timestamp_ms: ts,
            data_type: "LOADCELL_WEIGHT_KG".to_string(),
            data_type_id: Default::default(),
            sender_id: "DAQ".to_string(),
            sender_id_id: Default::default(),
            values: vec![value],
        }
    }

    fn move_count(path: &str) -> usize {
        path.split_ascii_whitespace().filter(|t| *t == "M").count()
    }

    /// 10 Hz for 6 s; samples 20..30 are over range (high or low).
    fn chart_with_over_range(low: bool, carried: Option<f32>) -> super::CachedChart {
        let mut chart = super::CachedChart::new();
        let base_ts = 1_700_000_040_000;
        for i in 0..60 {
            let ts = base_ts + i * 100;
            if (20..30).contains(&i) {
                chart.ingest(&ovr_row(ts, carried, 1, u32::from(low)));
            } else {
                chart.ingest(&ovr_row(ts, Some(100.0 + i as f32 * 0.1), 0, 0));
            }
        }
        chart.build_if_needed(1200.0, 260.0);
        chart
    }

    #[test]
    fn over_range_samples_break_the_line_and_mark_the_top_edge() {
        let chart = chart_with_over_range(false, None);
        let combined = super::build_combined_canvas_paths(&chart.chunks);
        assert_eq!(
            move_count(&combined[0]),
            2,
            "a gap, not a bridge: {}",
            combined[0]
        );
        let (marks, band) = super::build_combined_over_range(&chart.chunks);
        assert!(!band.is_empty(), "the over-range span is shaded");
        let top = format!("{:.2}", super::CHART_GRID_TOP);
        assert!(
            marks[0].contains(&top),
            "high ticks sit on the top edge: {}",
            marks[0]
        );
        // One merged span: one rectangle (one move) for the tick and band.
        assert_eq!(move_count(&marks[0]), 1, "{}", marks[0]);
        assert_eq!(move_count(&band), 1, "{band}");
    }

    #[test]
    fn low_over_range_marks_the_bottom_edge() {
        let chart = chart_with_over_range(true, None);
        let (marks, _) = super::build_combined_over_range(&chart.chunks);
        let bottom = format!("{:.2}", 260.0 - super::CHART_GRID_BOTTOM_PAD);
        assert!(
            marks[0].contains(&bottom),
            "low ticks sit on the bottom edge: {}",
            marks[0]
        );
        assert!(!marks[0].contains(&format!("{:.2} L", super::CHART_GRID_TOP)));
    }

    #[test]
    fn over_range_values_never_pull_autoscale() {
        // Even if an over-range row carried a number, it is not plotted.
        let chart = chart_with_over_range(false, Some(1.0e6));
        assert!(chart.raw_max < 200.0, "raw_max {}", chart.raw_max);
        let combined = super::build_combined_canvas_paths(&chart.chunks);
        assert_eq!(move_count(&combined[0]), 2);
    }

    #[test]
    fn null_without_over_range_keeps_todays_bridged_line() {
        let mut chart = super::CachedChart::new();
        let base_ts = 1_700_000_040_000;
        for i in 0..60 {
            let value = (!(20..30).contains(&i)).then_some(100.0 + i as f32 * 0.1);
            chart.ingest(&ovr_row(base_ts + i * 100, value, 0, 0));
        }
        chart.build_if_needed(1200.0, 260.0);
        let combined = super::build_combined_canvas_paths(&chart.chunks);
        assert_eq!(move_count(&combined[0]), 1, "{}", combined[0]);
        let (marks, band) = super::build_combined_over_range(&chart.chunks);
        assert!(band.is_empty() && marks.iter().all(String::is_empty));
    }

    #[test]
    fn subset_and_multi_series_charts_carry_over_range_marks() {
        let mut chart = chart_with_over_range(false, None);
        let (chunks, _, _, _) = chart.build_subset(&[0], 1200.0, 260.0);
        assert_eq!(
            move_count(&super::build_combined_canvas_paths(&chunks)[0]),
            2
        );
        assert!(!super::build_combined_over_range(&chunks).1.is_empty());
        let (chunks, _, _) = chart.build_subset_per_series(&[0], 1200.0, 260.0);
        assert_eq!(
            move_count(&super::build_combined_canvas_paths(&chunks)[0]),
            2
        );
        assert!(!super::build_combined_over_range(&chunks).0[0].is_empty());
    }

    #[test]
    fn combined_canvas_paths_join_chunk_carry_segments_into_one_stroke() {
        let chunks = vec![
            super::ChartRenderChunk {
                id: 0,
                x: 100.0,
                width: 20.0,
                right: 120.0,
                paths: vec!["M 9.50 5.00 L 19.50 5.00 ".to_string()],
                gap_paths: vec![String::new()],
                ovr_paths: vec![String::new()],
                ovr_band: String::new(),
                signature: 1,
                live: false,
            },
            super::ChartRenderChunk {
                id: 1,
                x: 120.0,
                width: 20.0,
                right: 140.0,
                paths: vec!["M -0.50 5.00 L 9.50 7.00 ".to_string()],
                gap_paths: vec![String::new()],
                ovr_paths: vec![String::new()],
                ovr_band: String::new(),
                signature: 2,
                live: true,
            },
        ];

        let combined = super::build_combined_canvas_paths(&chunks);

        assert_eq!(combined.len(), 1);
        assert_eq!(
            combined[0], "M 109.50 5.00 L 119.50 5.00 L 119.50 5.00 L 129.50 7.00 ",
            "chunk carry-in points should continue the same stroked path instead of starting a new subpath"
        );
    }
}

#[derive(Clone, Default)]
struct Bucket {
    // absolute bucket id (ts_ms / BUCKET_MS)
    id: i64,

    has: Vec<bool>,
    last: Vec<f32>,
    min: Vec<f32>,
    max: Vec<f32>,
    // ADC over range seen in this bucket: OVR_HIGH / OVR_LOW bits per channel.
    ovr: Vec<u8>,
}

const OVR_HIGH: u8 = 1;
const OVR_LOW: u8 = 2;

impl Bucket {
    fn new(id: i64, channels: usize) -> Self {
        Self {
            id,
            has: vec![false; channels],
            last: vec![0.0; channels],
            min: vec![0.0; channels],
            max: vec![0.0; channels],
            ovr: vec![0; channels],
        }
    }

    fn merge_ovr(&mut self, other: &Bucket) {
        for (mine, theirs) in self.ovr.iter_mut().zip(&other.ovr) {
            *mine |= *theirs;
        }
    }

    fn ensure_channels(&mut self, channels: usize) {
        if self.has.len() >= channels {
            return;
        }
        let add = channels - self.has.len();
        self.has.extend(std::iter::repeat_n(false, add));
        self.last.extend(std::iter::repeat_n(0.0, add));
        self.min.extend(std::iter::repeat_n(0.0, add));
        self.max.extend(std::iter::repeat_n(0.0, add));
        self.ovr.extend(std::iter::repeat_n(0, add));
    }

    fn update(&mut self, v: &[Option<f32>], over_range: u32, over_range_low: u32) {
        self.ensure_channels(v.len());
        for ch in 0..v.len() {
            match super::over_range::OverRange::from_bits(over_range, over_range_low, ch) {
                Some(super::over_range::OverRange::High) => self.ovr[ch] |= OVR_HIGH,
                Some(super::over_range::OverRange::Low) => self.ovr[ch] |= OVR_LOW,
                None => {}
            }
        }
        for (ch, val) in v.iter().enumerate() {
            // An over-range value is not a reading, whatever the row carries.
            if super::over_range::OverRange::from_bits(over_range, over_range_low, ch).is_some() {
                continue;
            }
            if let Some(x) = val {
                if !x.is_finite() {
                    continue;
                }
                if !self.has[ch] {
                    self.has[ch] = true;
                    self.last[ch] = *x;
                    self.min[ch] = *x;
                    self.max[ch] = *x;
                } else {
                    self.last[ch] = *x;
                    self.min[ch] = self.min[ch].min(*x);
                    self.max[ch] = self.max[ch].max(*x);
                }
            }
        }
    }
}

struct CachedChart {
    accel_filters: HashMap<TelemetryTextId, super::accel_display_filter::AccelDisplayFilter>,
    preserve_peaks: bool,
    buckets: VecDeque<Bucket>,
    newest_bucket_id: i64,
    newest_ts: i64,
    source_generation: u64,
    dirty: bool,
    channel_count: usize,

    // cached output
    chunks: Rc<Vec<ChartRenderChunk>>,
    subset_cache: HashMap<SubsetCacheKey, CachedSubset>,
    subset_per_series_cache: HashMap<SubsetCacheKey, CachedSubsetPerSeries>,

    // per-window min/max (raw)
    raw_min: f32,
    raw_max: f32,

    // per-channel min/max over window
    chan_min: Vec<Option<f32>>,
    chan_max: Vec<Option<f32>>,

    // displayed (sticky) range
    disp_min: f32,
    disp_max: f32,

    // displayed span (sticky)
    span_min: f32,
    prev_span_ms: i64,

    // last size
    last_w: f32,
    last_h: f32,

    // if true: allow shrink of x-span and y-range until settled
    refit_pending: bool,
}

fn lod_bucket_ms_for_span(span_ms: i64) -> i64 {
    let levels = [
        (2 * 60_000, BUCKET_MS),
        (5 * 60_000, 50),
        (10 * 60_000, 100),
        (15 * 60_000, 250),
        (18 * 60_000, 250),
        (telemetry_view_window_ms(), 100),
    ];
    for (span_threshold_ms, bucket_ms) in levels {
        if span_ms <= span_threshold_ms {
            return bucket_ms.max(BUCKET_MS);
        }
    }
    BUCKET_MS
}

fn render_bucket_ms_for_span(span_ms: i64, plot_width_px: f32) -> i64 {
    let span_bucket_ms = lod_bucket_ms_for_span(span_ms);
    let target_columns = (plot_width_px.max(MIN_RENDER_COLUMNS) / TARGET_PIXELS_PER_SAMPLE)
        .round()
        .max(1.0) as i64;
    let width_bucket_ms =
        ((span_ms.max(BUCKET_MS) + target_columns - 1) / target_columns).max(BUCKET_MS);
    let width_bucket_ms = width_bucket_ms
        .div_euclid(BUCKET_MS)
        .max(1)
        .saturating_mul(BUCKET_MS);
    span_bucket_ms.max(width_bucket_ms)
}

fn max_buckets_per_type() -> usize {
    (telemetry_history_retention_ms().max(BUCKET_MS) as usize / BUCKET_MS as usize) + 500
}

impl CachedChart {
    fn new() -> Self {
        Self {
            accel_filters: HashMap::new(),
            preserve_peaks: false,
            buckets: VecDeque::new(),
            newest_bucket_id: 0,
            newest_ts: 0,
            source_generation: 0,
            dirty: true,
            channel_count: 0,
            chunks: Rc::new(Vec::new()),
            subset_cache: HashMap::new(),
            subset_per_series_cache: HashMap::new(),
            raw_min: 0.0,
            raw_max: 1.0,
            chan_min: Vec::new(),
            chan_max: Vec::new(),
            disp_min: 0.0,
            disp_max: 1.0,
            span_min: 0.0,
            prev_span_ms: 0,
            last_w: 0.0,
            last_h: 0.0,
            refit_pending: false,
        }
    }

    #[allow(dead_code)]
    fn request_refit(&mut self) {
        self.refit_pending = true;
        self.dirty = true;
    }

    fn ingest(&mut self, r: &TelemetryRow) {
        if r.data_type == "ACCEL_DATA" {
            self.preserve_peaks = true;
            let filter = self
                .accel_filters
                .entry(r.interned_sender_id())
                .or_default();
            if let Some((time, values)) =
                filter.push(telemetry_row_received_ms(r), r.values.clone())
            {
                let mut display = r.clone();
                display.received_timestamp_ms = time;
                display.timestamp_ms = time;
                display.values = values;
                self.ingest_display(&display);
            }
        } else {
            self.ingest_display(r);
        }
    }

    fn ingest_display(&mut self, r: &TelemetryRow) {
        let ch_count = r.values.len();
        if ch_count > self.channel_count {
            self.ensure_channels(ch_count);
        }
        let ts = telemetry_row_received_ms(r);
        let bid = ts.div_euclid(BUCKET_MS);

        if self.newest_ts == 0 || ts > self.newest_ts {
            self.newest_ts = ts;
        }
        if self.buckets.is_empty() {
            self.newest_bucket_id = bid;
            self.buckets.push_back(Bucket::new(bid, self.channel_count));
        } else if bid > self.newest_bucket_id {
            // Keep sparse time jumps sparse. Filling every 20 ms bucket before pruning can
            // allocate unbounded memory if a device/backend timestamp jumps far forward.
            self.buckets.push_back(Bucket::new(bid, self.channel_count));
            self.newest_bucket_id = bid;
        }

        // Freeze rule: only allow updating buckets within LIVE_BUCKETS_BACK of newest.
        // This guarantees historical buckets never change.
        let live_min = self.newest_bucket_id.saturating_sub(LIVE_BUCKETS_BACK - 1);

        if bid < live_min {
            // ignore late/out-of-order for stability
            return;
        }

        // find bucket
        if let Some(back) = self.buckets.back_mut() {
            if back.id == bid {
                back.update(&r.values, r.over_range, r.over_range_low);
            } else {
                // bid may be within last LIVE_BUCKETS_BACK; scan from back a tiny amount
                for b in self
                    .buckets
                    .iter_mut()
                    .rev()
                    .take(LIVE_BUCKETS_BACK as usize + 2)
                {
                    if b.id == bid {
                        b.update(&r.values, r.over_range, r.over_range_low);
                        break;
                    }
                }
            }
        }

        // time prune by the configured retention window using bucket ids
        let oldest_allowed_ts = self
            .newest_ts
            .saturating_sub(telemetry_history_retention_ms());
        let oldest_allowed_bid = oldest_allowed_ts.div_euclid(BUCKET_MS);

        while let Some(front) = self.buckets.front() {
            if front.id < oldest_allowed_bid {
                self.buckets.pop_front();
            } else {
                break;
            }
        }

        while self.buckets.len() > max_buckets_per_type() {
            self.buckets.pop_front();
        }

        self.dirty = true;
    }

    fn ensure_channels(&mut self, channels: usize) {
        if self.channel_count >= channels {
            return;
        }
        let add = channels - self.channel_count;
        self.channel_count = channels;
        self.chan_min.extend(std::iter::repeat_n(None, add));
        self.chan_max.extend(std::iter::repeat_n(None, add));
        for b in self.buckets.iter_mut() {
            b.ensure_channels(channels);
        }
        self.dirty = true;
    }

    fn stabilize_raw_range(min: &mut f32, max: &mut f32) {
        if !min.is_finite() || !max.is_finite() {
            *min = 0.0;
            *max = 1.0;
            return;
        }
        let range = *max - *min;
        if range.abs() <= y_resolution(*min, *max) {
            let center = *min;
            let pad = if center == 0.0 {
                1e-6
            } else {
                (center.abs() * 0.05).max(Y_MIN_PAD_ABS)
            };
            *min = center - pad;
            *max = center + pad;
        }
    }

    fn apply_padding(min: f32, max: f32) -> (f32, f32) {
        let mut lo = min;
        let mut hi = max;
        let r = (hi - lo).abs();
        let pad = (r * Y_PAD_FRAC).max(y_resolution(lo, hi));
        lo -= pad;
        hi += pad;
        (lo, hi)
    }

    fn update_display_range(&mut self, raw_min: f32, raw_max: f32) {
        let (raw_min, raw_max) = Self::apply_padding(raw_min, raw_max);

        if !self.disp_min.is_finite()
            || !self.disp_max.is_finite()
            || self.disp_max <= self.disp_min
        {
            self.disp_min = raw_min;
            self.disp_max = raw_max;
            return;
        }

        // expand immediately
        let mut lo = self.disp_min;
        let mut hi = self.disp_max;

        if raw_min < lo {
            lo = raw_min;
        }
        if raw_max > hi {
            hi = raw_max;
        }

        // shrink only during refit
        if self.refit_pending {
            if raw_min > lo {
                lo = lo + (raw_min - lo) * Y_SHRINK_ALPHA;
            }
            if raw_max < hi {
                hi = hi + (raw_max - hi) * Y_SHRINK_ALPHA;
            }
        }

        if hi <= lo {
            hi = lo + y_resolution(lo, hi);
        }

        self.disp_min = lo;
        self.disp_max = hi;
    }

    fn view_buckets(&self, start_bid: i64, newest_bid: i64, bucket_ms: i64) -> Vec<Bucket> {
        let effective_bucket_ms = bucket_ms.max(BUCKET_MS);
        let start_ts = start_bid.saturating_mul(BUCKET_MS);
        let newest_ts = newest_bid.saturating_mul(BUCKET_MS);

        if self.preserve_peaks && effective_bucket_ms > BUCKET_MS {
            // Keep first/last and every channel's extrema, in sample order.
            // At most 2 + 2*channels points per render bucket, not an average.
            let mut groups: BTreeMap<i64, Vec<&Bucket>> = BTreeMap::new();
            for bucket in self
                .buckets
                .iter()
                .filter(|b| b.id >= start_bid && b.id <= newest_bid)
            {
                groups
                    .entry(
                        bucket
                            .id
                            .saturating_mul(BUCKET_MS)
                            .div_euclid(effective_bucket_ms),
                    )
                    .or_default()
                    .push(bucket);
            }
            let mut out = Vec::new();
            for (id, group) in groups {
                let mut selected = vec![0, group.len() - 1];
                for ch in 0..self.channel_count {
                    let valid: Vec<_> = group
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.has[ch])
                        .collect();
                    if let Some((i, _)) = valid
                        .iter()
                        .min_by(|a, b| a.1.last[ch].total_cmp(&b.1.last[ch]))
                    {
                        selected.push(*i);
                    }
                    if let Some((i, _)) = valid
                        .iter()
                        .max_by(|a, b| a.1.last[ch].total_cmp(&b.1.last[ch]))
                    {
                        selected.push(*i);
                    }
                }
                selected.sort_unstable();
                selected.dedup();
                // Over range anywhere in the group must survive decimation.
                let mut group_ovr = Bucket::new(id, self.channel_count);
                for bucket in &group {
                    group_ovr.merge_ovr(bucket);
                }
                for index in selected {
                    let mut bucket = group[index].clone();
                    bucket.id = id;
                    bucket.merge_ovr(&group_ovr);
                    out.push(bucket);
                }
            }
            return out;
        }

        if effective_bucket_ms <= BUCKET_MS {
            return self
                .buckets
                .iter()
                .filter(|bucket| bucket.id >= start_bid && bucket.id <= newest_bid)
                .cloned()
                .collect();
        }

        let mut out = Vec::new();
        let mut current: Option<Bucket> = None;
        let mut current_id = i64::MIN;

        for bucket in self.buckets.iter() {
            if bucket.id < start_bid || bucket.id > newest_bid {
                continue;
            }

            let bucket_ts = bucket.id.saturating_mul(BUCKET_MS);
            if bucket_ts < start_ts || bucket_ts > newest_ts {
                continue;
            }

            let agg_id = bucket_ts.div_euclid(effective_bucket_ms);
            if current.is_none() || current_id != agg_id {
                if let Some(done) = current.take() {
                    out.push(done);
                }
                current_id = agg_id;
                current = Some(Bucket::new(agg_id, self.channel_count));
            }

            if let Some(agg) = current.as_mut() {
                agg.merge_ovr(bucket);
                for ch in 0..self.channel_count {
                    if !bucket.has[ch] {
                        continue;
                    }
                    let last = bucket.last[ch];
                    let min = bucket.min[ch];
                    let max = bucket.max[ch];
                    if !agg.has[ch] {
                        agg.has[ch] = true;
                        agg.last[ch] = last;
                        agg.min[ch] = min;
                        agg.max[ch] = max;
                    } else {
                        agg.last[ch] = last;
                        agg.min[ch] = agg.min[ch].min(min);
                        agg.max[ch] = agg.max[ch].max(max);
                    }
                }
            }
        }

        if let Some(done) = current.take() {
            out.push(done);
        }

        out
    }

    fn build_if_needed(&mut self, w: f32, h: f32) {
        let size_changed = (self.last_w - w).abs() > 0.5 || (self.last_h - h).abs() > 0.5;
        if !self.dirty && !size_changed {
            return;
        }
        self.subset_cache.clear();
        self.subset_per_series_cache.clear();
        self.last_w = w;
        self.last_h = h;

        if self.buckets.is_empty() {
            self.chunks = Rc::new(Vec::new());
            self.raw_min = 0.0;
            self.raw_max = 1.0;
            self.chan_min = vec![None; self.channel_count];
            self.chan_max = vec![None; self.channel_count];
            self.disp_min = 0.0;
            self.disp_max = 1.0;
            self.span_min = 0.0;
            self.prev_span_ms = 0;
            self.refit_pending = false;
            self.dirty = false;
            return;
        }

        let newest_bid = self.newest_bucket_id;
        let oldest_bid_available = self.buckets.front().map(|b| b.id).unwrap_or(newest_bid);

        // compute actual available span from buckets (in ms)
        let raw_span_ms = ((newest_bid - oldest_bid_available + 1).max(1)) * BUCKET_MS;

        let view_window_ms = telemetry_view_window_ms().max(MIN_SPAN_MS);
        let desired_span_ms = raw_span_ms.clamp(MIN_SPAN_MS, view_window_ms);

        // expand-only span unless refit
        let prev = self.prev_span_ms;
        let mut span_ms = if prev <= 0 || desired_span_ms > prev {
            desired_span_ms
        } else if self.refit_pending {
            let diff = (prev - desired_span_ms) as f32;
            let step = (diff * X_SHRINK_ALPHA).max(1.0);
            let mut next = (prev as f32 - step).round() as i64;
            next = next.max(desired_span_ms);
            if (next - desired_span_ms).abs() <= X_SHRINK_EPS_MS {
                desired_span_ms
            } else {
                next
            }
        } else {
            prev
        };
        span_ms = span_ms.min(view_window_ms);
        self.prev_span_ms = span_ms;
        let plot_width_px = ((w - CHART_GRID_RIGHT_PAD as f32).max(CHART_GRID_LEFT as f32 + 1.0))
            - CHART_GRID_LEFT as f32;
        let lod_bucket_ms = render_bucket_ms_for_span(span_ms, plot_width_px);

        // Determine how many buckets to render from that span (stable)
        let want_buckets = span_ms.div_euclid(BUCKET_MS).max(1);
        let start_bid = newest_bid.saturating_sub(want_buckets - 1);
        let view_buckets = self.view_buckets(start_bid, newest_bid, lod_bucket_ms);
        let start_view_id = start_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);
        let newest_view_id = newest_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);

        // Build window min/max from buckets in [start_bid, newest_bid]
        let mut chan_min: Vec<Option<f32>> = vec![None; self.channel_count];
        let mut chan_max: Vec<Option<f32>> = vec![None; self.channel_count];
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;

        for b in &view_buckets {
            for ch in 0..self.channel_count {
                if b.has[ch] {
                    let v = b.last[ch];
                    min = min.min(v);
                    max = max.max(v);
                    chan_min[ch] = Some(match chan_min[ch] {
                        Some(m) => m.min(v),
                        None => v,
                    });
                    chan_max[ch] = Some(match chan_max[ch] {
                        Some(m) => m.max(v),
                        None => v,
                    });
                }
            }
        }

        Self::stabilize_raw_range(&mut min, &mut max);
        self.raw_min = min;
        self.raw_max = max;
        self.chan_min = chan_min;
        self.chan_max = chan_max;

        self.update_display_range(self.raw_min, self.raw_max);

        // If refit, clear it when close to target
        if self.refit_pending {
            let span_settled = (self.prev_span_ms - desired_span_ms).abs() <= X_SHRINK_EPS_MS;
            let (pmin, pmax) = Self::apply_padding(self.raw_min, self.raw_max);
            let epsilon = ((pmax - pmin).abs() * 0.001).max(y_resolution(pmin, pmax));
            let y_settled =
                (self.disp_min - pmin).abs() < epsilon && (self.disp_max - pmax).abs() < epsilon;
            if span_settled && y_settled {
                self.refit_pending = false;
            }
        }

        // Viewport mapping (match DataTab geometry)
        let left = CHART_GRID_LEFT as f32;
        let right = (w - CHART_GRID_RIGHT_PAD as f32).max(left + 1.0);
        let top = CHART_GRID_TOP as f32;
        let bottom = (h - CHART_GRID_BOTTOM_PAD as f32).max(top + 1.0);

        let pw = right - left;
        let ph = bottom - top;

        let y_min = self.disp_min;
        let y_max = self.disp_max;
        let map_y = |v: f32| -> f32 { bottom - (v - y_min) / (y_max - y_min) * ph };

        let mut chunks = Vec::new();

        let total = (newest_view_id - start_view_id + 1).max(1) as f32;
        let render_chunk_buckets = (RENDER_CHUNK_MS / lod_bucket_ms).max(1);
        let first_chunk_id = start_view_id.div_euclid(render_chunk_buckets);
        let last_chunk_id = newest_view_id.div_euclid(render_chunk_buckets);
        let mut carry_last_bucket_id_drawn: Vec<Option<i64>> = vec![None; self.channel_count];
        let mut carry_last_value_drawn: Vec<Option<f32>> = vec![None; self.channel_count];

        for chunk_id in first_chunk_id..=last_chunk_id {
            let chunk_start_bid = (chunk_id * render_chunk_buckets).max(start_view_id);
            let chunk_end_bid = ((chunk_id + 1) * render_chunk_buckets - 1).min(newest_view_id);
            let chunk_bucket_count = (chunk_end_bid - chunk_start_bid + 1).max(1);
            let chunk_start_x = left + pw * ((chunk_start_bid - start_view_id) as f32 / total);
            let chunk_end_x = left + pw * ((chunk_end_bid - start_view_id + 1) as f32 / total);
            let chunk_width = (chunk_end_x - chunk_start_x).max(1.0);
            let smooth_chunk = !self.preserve_peaks
                && lod_bucket_ms <= 100
                && should_smooth_chunk(chunk_width, chunk_bucket_count);

            let mut paths = vec![String::new(); self.channel_count];
            let mut gap_paths = vec![String::new(); self.channel_count];
            let mut segment_points: Vec<Vec<(f32, f32)>> = vec![Vec::new(); self.channel_count];
            let mut last_bucket_id_drawn: Vec<Option<i64>> = vec![None; self.channel_count];
            let mut last_point_drawn: Vec<Option<(f32, f32)>> = vec![None; self.channel_count];

            let first = view_buckets.partition_point(|b| b.id < chunk_start_bid);
            let end = view_buckets.partition_point(|b| b.id <= chunk_end_bid);
            let mut ovr_marks = OvrMarks::new(self.channel_count, top, bottom);
            for b in &view_buckets[first..end] {
                let has_any = b.has.iter().any(|v| *v) || b.ovr.iter().any(|f| *f != 0);
                if !has_any {
                    continue;
                }

                let rel_bid = b.id - chunk_start_bid;
                let x = chunk_width * ((rel_bid as f32 + 0.5) / chunk_bucket_count as f32);

                for ch in 0..self.channel_count {
                    if b.ovr[ch] != 0 {
                        let mut line = LineState {
                            paths: &mut paths,
                            segment_points: &mut segment_points,
                            last_bucket_id_drawn: &mut last_bucket_id_drawn,
                            last_point_drawn: &mut last_point_drawn,
                            carry_last_bucket_id_drawn: &mut carry_last_bucket_id_drawn,
                            carry_last_value_drawn: &mut carry_last_value_drawn,
                        };
                        line.break_for_over_range(ch, smooth_chunk);
                        ovr_marks.mark(ch, rel_bid, chunk_bucket_count, chunk_width, b.ovr[ch]);
                    }
                    if !b.has[ch] {
                        continue;
                    }
                    if b.ovr[ch] == 0 {
                        ovr_marks.close(ch);
                    }
                    let v = b.last[ch];
                    let y = map_y(v);
                    let prev_bid = last_bucket_id_drawn[ch].or(carry_last_bucket_id_drawn[ch]);
                    if let Some(prev_bid) = prev_bid {
                        let prev_point = last_point_drawn[ch].or_else(|| {
                            carry_last_value_drawn[ch].map(|prev_value| {
                                (
                                    chunk_local_x(
                                        prev_bid,
                                        chunk_start_bid,
                                        chunk_bucket_count,
                                        chunk_width,
                                    ),
                                    map_y(prev_value),
                                )
                            })
                        });
                        bridge_or_mark_gap(
                            &mut paths,
                            &mut gap_paths,
                            &mut segment_points,
                            ch,
                            prev_bid,
                            b.id,
                            prev_point,
                            (x, y),
                            smooth_chunk,
                        );
                    }

                    push_segment_point(&mut segment_points[ch], x, y);
                    last_bucket_id_drawn[ch] = Some(b.id);
                    last_point_drawn[ch] = Some((x, y));
                    carry_last_value_drawn[ch] = Some(v);
                }
            }

            for ch in 0..self.channel_count {
                flush_smoothed_segment(&mut paths[ch], &segment_points[ch], smooth_chunk);
            }

            let (ovr_paths, ovr_band) = ovr_marks.finish();
            if paths.iter().all(|p| p.is_empty())
                && gap_paths.iter().all(|p| p.is_empty())
                && ovr_band.is_empty()
            {
                continue;
            }

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            chunk_id.hash(&mut hasher);
            paths.hash(&mut hasher);
            gap_paths.hash(&mut hasher);
            ovr_paths.hash(&mut hasher);
            ovr_band.hash(&mut hasher);

            chunks.push(ChartRenderChunk {
                id: chunk_id,
                x: chunk_start_x as f64,
                width: chunk_width as f64,
                right: chunk_end_x as f64,
                paths,
                gap_paths,
                ovr_paths,
                ovr_band,
                signature: hasher.finish(),
                live: chunk_id == last_chunk_id,
            });

            carry_last_bucket_id_drawn = last_bucket_id_drawn;
        }

        self.chunks = Rc::new(chunks);

        self.span_min = span_ms as f32 / 60_000.0;
        self.dirty = false;
    }

    fn build_subset(
        &mut self,
        channels: &[usize],
        w: f32,
        h: f32,
    ) -> (Rc<Vec<ChartRenderChunk>>, f32, f32, f32) {
        self.build_if_needed(w, h);

        if self.buckets.is_empty() || channels.is_empty() {
            return (Rc::new(Vec::new()), 0.0, 1.0, 0.0);
        }

        let valid_channels = self.normalize_channels(channels);
        if valid_channels.is_empty() {
            return (Rc::new(Vec::new()), 0.0, 1.0, 0.0);
        }

        let cache_key = SubsetCacheKey::new(&valid_channels, w, h);
        if let Some(cached) = self.subset_cache.get(&cache_key) {
            return (
                cached.chunks.clone(),
                cached.y_min,
                cached.y_max,
                cached.span_min,
            );
        }

        let newest_bid = self.newest_bucket_id;
        let span_ms = self
            .prev_span_ms
            .clamp(MIN_SPAN_MS, telemetry_view_window_ms().max(MIN_SPAN_MS));
        let left = CHART_GRID_LEFT as f32;
        let right = (w - CHART_GRID_RIGHT_PAD as f32).max(left + 1.0);
        let top = CHART_GRID_TOP as f32;
        let bottom = (h - CHART_GRID_BOTTOM_PAD as f32).max(top + 1.0);
        let pw = right - left;
        let ph = bottom - top;
        let lod_bucket_ms = render_bucket_ms_for_span(span_ms, pw);
        let want_buckets = span_ms.div_euclid(BUCKET_MS).max(1);
        let start_bid = newest_bid.saturating_sub(want_buckets - 1);
        let view_buckets = self.view_buckets(start_bid, newest_bid, lod_bucket_ms);
        let start_view_id = start_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);
        let newest_view_id = newest_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);

        let mut raw_min = f32::INFINITY;
        let mut raw_max = f32::NEG_INFINITY;
        for b in &view_buckets {
            for &ch in &valid_channels {
                if b.has[ch] {
                    let v = b.last[ch];
                    raw_min = raw_min.min(v);
                    raw_max = raw_max.max(v);
                }
            }
        }

        Self::stabilize_raw_range(&mut raw_min, &mut raw_max);
        let (y_min, y_max) = Self::apply_padding(raw_min, raw_max);
        let map_y = |v: f32| -> f32 { bottom - (v - y_min) / (y_max - y_min) * ph };

        let total = (newest_view_id - start_view_id + 1).max(1) as f32;
        let render_chunk_buckets = (RENDER_CHUNK_MS / lod_bucket_ms).max(1);
        let first_chunk_id = start_view_id.div_euclid(render_chunk_buckets);
        let last_chunk_id = newest_view_id.div_euclid(render_chunk_buckets);
        let mut chunks = Vec::new();
        let mut carry_last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
        let mut carry_last_value_drawn: Vec<Option<f32>> = vec![None; valid_channels.len()];

        for chunk_id in first_chunk_id..=last_chunk_id {
            let chunk_start_bid = (chunk_id * render_chunk_buckets).max(start_view_id);
            let chunk_end_bid = ((chunk_id + 1) * render_chunk_buckets - 1).min(newest_view_id);
            let chunk_bucket_count = (chunk_end_bid - chunk_start_bid + 1).max(1);
            let chunk_start_x = left + pw * ((chunk_start_bid - start_view_id) as f32 / total);
            let chunk_end_x = left + pw * ((chunk_end_bid - start_view_id + 1) as f32 / total);
            let chunk_width = (chunk_end_x - chunk_start_x).max(1.0);
            let smooth_chunk = !self.preserve_peaks
                && lod_bucket_ms <= 100
                && should_smooth_chunk(chunk_width, chunk_bucket_count);

            let mut paths = vec![String::new(); valid_channels.len()];
            let mut gap_paths = vec![String::new(); valid_channels.len()];
            let mut segment_points: Vec<Vec<(f32, f32)>> = vec![Vec::new(); valid_channels.len()];
            let mut last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
            let mut last_point_drawn: Vec<Option<(f32, f32)>> = vec![None; valid_channels.len()];

            let first = view_buckets.partition_point(|b| b.id < chunk_start_bid);
            let end = view_buckets.partition_point(|b| b.id <= chunk_end_bid);
            let mut ovr_marks = OvrMarks::new(valid_channels.len(), top, bottom);
            for b in &view_buckets[first..end] {
                let rel_bid = b.id - chunk_start_bid;
                let x = chunk_width * ((rel_bid as f32 + 0.5) / chunk_bucket_count as f32);

                for (group_idx, &ch) in valid_channels.iter().enumerate() {
                    if b.ovr[ch] != 0 {
                        let mut line = LineState {
                            paths: &mut paths,
                            segment_points: &mut segment_points,
                            last_bucket_id_drawn: &mut last_bucket_id_drawn,
                            last_point_drawn: &mut last_point_drawn,
                            carry_last_bucket_id_drawn: &mut carry_last_bucket_id_drawn,
                            carry_last_value_drawn: &mut carry_last_value_drawn,
                        };
                        line.break_for_over_range(group_idx, smooth_chunk);
                        ovr_marks.mark(
                            group_idx,
                            rel_bid,
                            chunk_bucket_count,
                            chunk_width,
                            b.ovr[ch],
                        );
                    }
                    if !b.has[ch] {
                        continue;
                    }
                    if b.ovr[ch] == 0 {
                        ovr_marks.close(group_idx);
                    }
                    let v = b.last[ch];
                    let y = map_y(v);
                    let prev_bid =
                        last_bucket_id_drawn[group_idx].or(carry_last_bucket_id_drawn[group_idx]);
                    if let Some(prev_bid) = prev_bid {
                        let prev_point = last_point_drawn[group_idx].or_else(|| {
                            carry_last_value_drawn[group_idx].map(|prev_value| {
                                (
                                    chunk_local_x(
                                        prev_bid,
                                        chunk_start_bid,
                                        chunk_bucket_count,
                                        chunk_width,
                                    ),
                                    map_y(prev_value),
                                )
                            })
                        });
                        bridge_or_mark_gap(
                            &mut paths,
                            &mut gap_paths,
                            &mut segment_points,
                            group_idx,
                            prev_bid,
                            b.id,
                            prev_point,
                            (x, y),
                            smooth_chunk,
                        );
                    }

                    push_segment_point(&mut segment_points[group_idx], x, y);
                    last_bucket_id_drawn[group_idx] = Some(b.id);
                    last_point_drawn[group_idx] = Some((x, y));
                    carry_last_value_drawn[group_idx] = Some(v);
                }
            }

            for group_idx in 0..valid_channels.len() {
                flush_smoothed_segment(
                    &mut paths[group_idx],
                    &segment_points[group_idx],
                    smooth_chunk,
                );
            }

            let (ovr_paths, ovr_band) = ovr_marks.finish();
            if paths.iter().all(|p| p.is_empty())
                && gap_paths.iter().all(|p| p.is_empty())
                && ovr_band.is_empty()
            {
                continue;
            }

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            chunk_id.hash(&mut hasher);
            valid_channels.hash(&mut hasher);
            paths.hash(&mut hasher);
            gap_paths.hash(&mut hasher);
            ovr_paths.hash(&mut hasher);
            ovr_band.hash(&mut hasher);

            chunks.push(ChartRenderChunk {
                id: chunk_id,
                x: chunk_start_x as f64,
                width: chunk_width as f64,
                right: chunk_end_x as f64,
                paths,
                gap_paths,
                ovr_paths,
                ovr_band,
                signature: hasher.finish(),
                live: chunk_id == last_chunk_id,
            });

            carry_last_bucket_id_drawn = last_bucket_id_drawn;
        }

        let cached = CachedSubset {
            chunks: Rc::new(chunks),
            y_min,
            y_max,
            span_min: self.span_min,
        };
        let result = (
            cached.chunks.clone(),
            cached.y_min,
            cached.y_max,
            cached.span_min,
        );
        self.subset_cache.insert(cache_key, cached);
        result
    }

    #[allow(dead_code)]
    fn build_subset_per_series(
        &mut self,
        channels: &[usize],
        w: f32,
        h: f32,
    ) -> PerSeriesChartCacheResult {
        self.build_subset_per_series_with_grid(
            channels,
            w,
            h,
            CHART_GRID_LEFT as f32,
            CHART_GRID_RIGHT_PAD as f32,
            CHART_GRID_TOP as f32,
            CHART_GRID_BOTTOM_PAD as f32,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_subset_per_series_with_grid(
        &mut self,
        channels: &[usize],
        w: f32,
        h: f32,
        grid_left: f32,
        grid_right_pad: f32,
        grid_top: f32,
        grid_bottom_pad: f32,
    ) -> PerSeriesChartCacheResult {
        self.build_if_needed(w, h);

        if self.buckets.is_empty() || channels.is_empty() {
            return (Rc::new(Vec::new()), Rc::new(Vec::new()), 0.0);
        }

        let valid_channels = self.normalize_channels(channels);
        if valid_channels.is_empty() {
            return (Rc::new(Vec::new()), Rc::new(Vec::new()), 0.0);
        }

        let cache_key = SubsetCacheKey::new_with_grid(
            &valid_channels,
            w,
            h,
            grid_left,
            grid_right_pad,
            grid_top,
            grid_bottom_pad,
        );
        if let Some(cached) = self.subset_per_series_cache.get(&cache_key) {
            return (
                cached.chunks.clone(),
                cached.series_scales.clone(),
                cached.span_min,
            );
        }

        let newest_bid = self.newest_bucket_id;
        let span_ms = self
            .prev_span_ms
            .clamp(MIN_SPAN_MS, telemetry_view_window_ms().max(MIN_SPAN_MS));
        let left = grid_left.max(0.0);
        let right = (w - grid_right_pad.max(0.0)).max(left + 1.0);
        let top = grid_top.max(0.0);
        let bottom = (h - grid_bottom_pad.max(0.0)).max(top + 1.0);
        let pw = right - left;
        let ph = bottom - top;
        let lod_bucket_ms = render_bucket_ms_for_span(span_ms, pw);
        let want_buckets = span_ms.div_euclid(BUCKET_MS).max(1);
        let start_bid = newest_bid.saturating_sub(want_buckets - 1);
        let view_buckets = self.view_buckets(start_bid, newest_bid, lod_bucket_ms);
        let start_view_id = start_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);
        let newest_view_id = newest_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);

        let mut raw_min = f32::INFINITY;
        let mut raw_max = f32::NEG_INFINITY;
        let mut channel_ranges: Vec<Option<(f32, f32)>> = vec![None; valid_channels.len()];

        for b in &view_buckets {
            for (group_idx, &ch) in valid_channels.iter().enumerate() {
                if !b.has[ch] {
                    continue;
                }
                let v = b.last[ch];
                raw_min = raw_min.min(v);
                raw_max = raw_max.max(v);
                channel_ranges[group_idx] = Some(match channel_ranges[group_idx] {
                    Some((min, max)) => (min.min(v), max.max(v)),
                    None => (v, v),
                });
            }
        }

        Self::stabilize_raw_range(&mut raw_min, &mut raw_max);
        let (global_min, global_max) = Self::apply_padding(raw_min, raw_max);
        let zero_ratio = zero_anchor_ratio(global_min, global_max);
        let series_scales: Vec<Option<(f32, f32)>> = channel_ranges
            .iter()
            .map(|range| range.map(|(min, max)| anchored_series_range(min, max, zero_ratio)))
            .collect();

        let total = (newest_view_id - start_view_id + 1).max(1) as f32;
        let render_chunk_buckets = (RENDER_CHUNK_MS / lod_bucket_ms).max(1);
        let first_chunk_id = start_view_id.div_euclid(render_chunk_buckets);
        let last_chunk_id = newest_view_id.div_euclid(render_chunk_buckets);
        let mut chunks = Vec::new();
        let mut carry_last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
        let mut carry_last_value_drawn: Vec<Option<f32>> = vec![None; valid_channels.len()];

        for chunk_id in first_chunk_id..=last_chunk_id {
            let chunk_start_bid = (chunk_id * render_chunk_buckets).max(start_view_id);
            let chunk_end_bid = ((chunk_id + 1) * render_chunk_buckets - 1).min(newest_view_id);
            let chunk_bucket_count = (chunk_end_bid - chunk_start_bid + 1).max(1);
            let chunk_start_x = left + pw * ((chunk_start_bid - start_view_id) as f32 / total);
            let chunk_end_x = left + pw * ((chunk_end_bid - start_view_id + 1) as f32 / total);
            let chunk_width = (chunk_end_x - chunk_start_x).max(1.0);
            let smooth_chunk = !self.preserve_peaks
                && lod_bucket_ms <= 100
                && should_smooth_chunk(chunk_width, chunk_bucket_count);

            let mut paths = vec![String::new(); valid_channels.len()];
            let mut gap_paths = vec![String::new(); valid_channels.len()];
            let mut segment_points: Vec<Vec<(f32, f32)>> = vec![Vec::new(); valid_channels.len()];
            let mut last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
            let mut last_point_drawn: Vec<Option<(f32, f32)>> = vec![None; valid_channels.len()];

            let first = view_buckets.partition_point(|b| b.id < chunk_start_bid);
            let end = view_buckets.partition_point(|b| b.id <= chunk_end_bid);
            let mut ovr_marks = OvrMarks::new(valid_channels.len(), top, bottom);
            for b in &view_buckets[first..end] {
                let rel_bid = b.id - chunk_start_bid;
                let x = chunk_width * ((rel_bid as f32 + 0.5) / chunk_bucket_count as f32);

                for (group_idx, &ch) in valid_channels.iter().enumerate() {
                    if b.ovr[ch] != 0 {
                        let mut line = LineState {
                            paths: &mut paths,
                            segment_points: &mut segment_points,
                            last_bucket_id_drawn: &mut last_bucket_id_drawn,
                            last_point_drawn: &mut last_point_drawn,
                            carry_last_bucket_id_drawn: &mut carry_last_bucket_id_drawn,
                            carry_last_value_drawn: &mut carry_last_value_drawn,
                        };
                        line.break_for_over_range(group_idx, smooth_chunk);
                        ovr_marks.mark(
                            group_idx,
                            rel_bid,
                            chunk_bucket_count,
                            chunk_width,
                            b.ovr[ch],
                        );
                    }
                    if !b.has[ch] {
                        continue;
                    }
                    if b.ovr[ch] == 0 {
                        ovr_marks.close(group_idx);
                    }
                    let v = b.last[ch];
                    let (series_min, series_max) =
                        series_scales[group_idx].unwrap_or((global_min, global_max));
                    let y = bottom - (v - series_min) / (series_max - series_min) * ph;
                    let prev_bid =
                        last_bucket_id_drawn[group_idx].or(carry_last_bucket_id_drawn[group_idx]);
                    if let Some(prev_bid) = prev_bid {
                        let prev_point = last_point_drawn[group_idx].or_else(|| {
                            carry_last_value_drawn[group_idx].map(|prev_value| {
                                (
                                    chunk_local_x(
                                        prev_bid,
                                        chunk_start_bid,
                                        chunk_bucket_count,
                                        chunk_width,
                                    ),
                                    bottom
                                        - (prev_value - series_min) / (series_max - series_min)
                                            * ph,
                                )
                            })
                        });
                        bridge_or_mark_gap(
                            &mut paths,
                            &mut gap_paths,
                            &mut segment_points,
                            group_idx,
                            prev_bid,
                            b.id,
                            prev_point,
                            (x, y),
                            smooth_chunk,
                        );
                    }

                    push_segment_point(&mut segment_points[group_idx], x, y);
                    last_bucket_id_drawn[group_idx] = Some(b.id);
                    last_point_drawn[group_idx] = Some((x, y));
                    carry_last_value_drawn[group_idx] = Some(v);
                }
            }

            for group_idx in 0..valid_channels.len() {
                flush_smoothed_segment(
                    &mut paths[group_idx],
                    &segment_points[group_idx],
                    smooth_chunk,
                );
            }

            let (ovr_paths, ovr_band) = ovr_marks.finish();
            if paths.iter().all(|p| p.is_empty())
                && gap_paths.iter().all(|p| p.is_empty())
                && ovr_band.is_empty()
            {
                continue;
            }

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            chunk_id.hash(&mut hasher);
            valid_channels.hash(&mut hasher);
            paths.hash(&mut hasher);
            gap_paths.hash(&mut hasher);
            ovr_paths.hash(&mut hasher);
            ovr_band.hash(&mut hasher);

            chunks.push(ChartRenderChunk {
                id: chunk_id,
                x: chunk_start_x as f64,
                width: chunk_width as f64,
                right: chunk_end_x as f64,
                paths,
                gap_paths,
                ovr_paths,
                ovr_band,
                signature: hasher.finish(),
                live: chunk_id == last_chunk_id,
            });

            carry_last_bucket_id_drawn = last_bucket_id_drawn;
        }

        let cached = CachedSubsetPerSeries {
            chunks: Rc::new(chunks),
            series_scales: Rc::new(series_scales),
            span_min: self.span_min,
        };
        let result = (
            cached.chunks.clone(),
            cached.series_scales.clone(),
            cached.span_min,
        );
        self.subset_per_series_cache.insert(cache_key, cached);
        result
    }

    fn normalize_channels(&self, channels: &[usize]) -> Vec<usize> {
        channels
            .iter()
            .copied()
            .filter(|idx| *idx < self.channel_count)
            .collect()
    }
}

#[derive(Clone)]
struct CachedSubset {
    chunks: ChartChunkList,
    y_min: f32,
    y_max: f32,
    span_min: f32,
}

#[derive(Clone)]
struct CachedSubsetPerSeries {
    chunks: ChartChunkList,
    series_scales: SeriesScaleList,
    span_min: f32,
}

#[derive(Clone, Eq, PartialEq, Hash)]
struct SubsetCacheKey {
    channels: Vec<usize>,
    width_px: u32,
    height_px: u32,
    grid_left_px: u32,
    grid_right_pad_px: u32,
    grid_top_px: u32,
    grid_bottom_pad_px: u32,
}

impl SubsetCacheKey {
    fn new(channels: &[usize], width: f32, height: f32) -> Self {
        Self::new_with_grid(
            channels,
            width,
            height,
            CHART_GRID_LEFT as f32,
            CHART_GRID_RIGHT_PAD as f32,
            CHART_GRID_TOP as f32,
            CHART_GRID_BOTTOM_PAD as f32,
        )
    }

    fn new_with_grid(
        channels: &[usize],
        width: f32,
        height: f32,
        grid_left: f32,
        grid_right_pad: f32,
        grid_top: f32,
        grid_bottom_pad: f32,
    ) -> Self {
        Self {
            channels: channels.to_vec(),
            width_px: width.max(0.0).round() as u32,
            height_px: height.max(0.0).round() as u32,
            grid_left_px: grid_left.max(0.0).round() as u32,
            grid_right_pad_px: grid_right_pad.max(0.0).round() as u32,
            grid_top_px: grid_top.max(0.0).round() as u32,
            grid_bottom_pad_px: grid_bottom_pad.max(0.0).round() as u32,
        }
    }
}

pub(crate) fn zero_anchor_ratio(min: f32, max: f32) -> f32 {
    let neg = (-min).max(0.0);
    let pos = max.max(0.0);
    let total = neg + pos;
    if total <= 1e-6 {
        0.5
    } else {
        (neg / total).clamp(0.0, 1.0)
    }
}

pub(crate) fn anchored_series_range(min: f32, max: f32, zero_ratio: f32) -> (f32, f32) {
    let neg_needed = (-min).max(0.0);
    let pos_needed = max.max(0.0);
    let ratio = zero_ratio.clamp(0.05, 0.95);
    let span_from_neg = if ratio > 1e-6 {
        neg_needed / ratio
    } else {
        0.0
    };
    let span_from_pos = if (1.0 - ratio) > 1e-6 {
        pos_needed / (1.0 - ratio)
    } else {
        0.0
    };
    let mut span = span_from_neg.max(span_from_pos).max(1.0);
    if !span.is_finite() {
        span = 1.0;
    }
    let padded_span = span * 1.06_f32;
    (-padded_span * ratio, padded_span * (1.0 - ratio))
}

pub(crate) fn push_curve_point_with_delta(
    points: &mut Vec<(f32, f32)>,
    x: f32,
    y: f32,
    min_delta_px: f32,
) {
    if let Some((px, py)) = points.last().copied()
        && (px - x).abs() < min_delta_px
        && (py - y).abs() < min_delta_px
    {
        return;
    }
    points.push((x, y));
}

pub(crate) fn flush_curve_segment_with_limit(
    path: &mut String,
    points: &[(f32, f32)],
    smooth: bool,
    max_smoothing_points: usize,
) {
    if points.is_empty() {
        return;
    }

    let (x0, y0) = points[0];
    path.push_str(&format!("M {:.2} {:.2} ", x0, y0));

    if points.len() == 1 {
        // The canvas path renderer will not visibly stroke a lone move command.
        // Emit a tiny horizontal segment so single-sample charts still show up.
        path.push_str(&format!("L {:.2} {:.2} ", x0 + 0.75, y0));
        return;
    }

    if points.len() == 2 || !smooth || points.len() > max_smoothing_points {
        for &(x, y) in &points[1..] {
            path.push_str(&format!("L {:.2} {:.2} ", x, y));
        }
        return;
    }

    for i in 1..(points.len() - 1) {
        let (cx, cy) = points[i];
        let (nx, ny) = points[i + 1];
        let mx = (cx + nx) * 0.5;
        let my = (cy + ny) * 0.5;
        path.push_str(&format!("Q {:.2} {:.2} {:.2} {:.2} ", cx, cy, mx, my));
    }

    let (xl, yl) = points[points.len() - 1];
    path.push_str(&format!("L {:.2} {:.2} ", xl, yl));
}

// ============================================================
// Labels / colors
// ============================================================

pub fn series_color(i: usize) -> &'static str {
    [
        "#f97316", "#22d3ee", "#a3e635", "#f43f5e", "#8b5cf6", "#e879f9", "#10b981", "#fbbf24",
    ]
    .get(i)
    .copied()
    .unwrap_or("#9ca3af")
}

#[component]
pub fn SeriesSwatch(index: usize) -> Element {
    let color = series_color(index);
    rsx! {
        svg { width:"26", height:"8", view_box:"0 0 26 8",
            line {
                x1:"1",
                y1:"4",
                x2:"25",
                y2:"4",
                stroke:"rgba(15, 23, 42, 0.9)",
                stroke_width:"3.4",
                stroke_linecap:"round"
            }
            line {
                x1:"1",
                y1:"4",
                x2:"25",
                y2:"4",
                stroke:"rgba(248, 250, 252, 0.78)",
                stroke_width:"2.45",
                stroke_linecap:"round"
            }
            line {
                x1:"1",
                y1:"4",
                x2:"25",
                y2:"4",
                stroke:"{color}",
                stroke_width:"1.8",
                stroke_linecap:"round"
            }
        }
    }
}

static NEXT_CANVAS_ID: AtomicU64 = AtomicU64::new(1);
static CHART_CANVAS_RENDERER_INSTALLED: AtomicBool = AtomicBool::new(false);
static CHART_CANVAS_RENDERER_BOOTSTRAP: OnceLock<String> = OnceLock::new();
static INTERPOLATED_GAP_THRESHOLD_MS: AtomicU64 = AtomicU64::new(HISTORY_MS as u64);

pub fn set_interpolated_gap_threshold_ms(value_ms: u64) {
    INTERPOLATED_GAP_THRESHOLD_MS.store(value_ms.clamp(0, HISTORY_MS as u64), Ordering::Relaxed);
}

fn should_smooth_chunk(chunk_width: f32, chunk_bucket_count: i64) -> bool {
    if chunk_width < 220.0 {
        return false;
    }

    let estimated_visible_points = (chunk_width / TARGET_PIXELS_PER_SAMPLE).ceil() as i64;
    chunk_bucket_count <= SMOOTHING_MAX_POINTS_PER_SEGMENT as i64
        || estimated_visible_points <= SMOOTHING_MAX_POINTS_PER_SEGMENT as i64
}

fn flush_smoothed_segment(path: &mut String, points: &[(f32, f32)], smooth: bool) {
    flush_curve_segment_with_limit(path, points, smooth, SMOOTHING_MAX_POINTS_PER_SEGMENT);
}

fn push_segment_point(points: &mut Vec<(f32, f32)>, x: f32, y: f32) {
    push_curve_point_with_delta(points, x, y, CURVE_MIN_DELTA_PX);
}

fn chunk_local_x(
    bucket_id: i64,
    chunk_start_bid: i64,
    chunk_bucket_count: i64,
    chunk_width: f32,
) -> f32 {
    chunk_width * (((bucket_id - chunk_start_bid) as f32 + 0.5) / chunk_bucket_count as f32)
}

#[allow(clippy::too_many_arguments)]
fn bridge_or_mark_gap(
    _paths: &mut [String],
    _gap_paths: &mut [String],
    segment_points: &mut [Vec<(f32, f32)>],
    idx: usize,
    prev_bid: i64,
    current_bid: i64,
    prev_point: Option<(f32, f32)>,
    _current_point: (f32, f32),
    _smooth_chunk: bool,
) {
    if segment_points[idx].is_empty()
        && let Some((prev_x, prev_y)) = prev_point
    {
        push_segment_point(&mut segment_points[idx], prev_x, prev_y);
    }

    let gap_buckets = current_bid - prev_bid;
    if gap_buckets <= 1 {
        return;
    }
    let gap_ms = (gap_buckets as u64).saturating_mul(BUCKET_MS as u64);
    if gap_ms <= INTERPOLATED_GAP_THRESHOLD_MS.load(Ordering::Relaxed) {}
}

#[derive(Clone, PartialEq, Serialize)]
pub struct ChartRenderChunk {
    pub id: i64,
    pub x: f64,
    pub width: f64,
    pub right: f64,
    pub paths: Vec<String>,
    pub gap_paths: Vec<String>,
    /// Per series: filled ticks at the plot's top (high) or bottom (low)
    /// edge where the channel was ADC over range. Chunk-local x.
    pub ovr_paths: Vec<String>,
    /// Shaded over-range spans across the plot height, any series.
    pub ovr_band: String,
    pub signature: u64,
    pub live: bool,
}

/// The line drawing state of a chunk's series, so an over-range bucket can
/// end the line: the plot must show a gap there, never bridge the last valid
/// sample to the next one.
struct LineState<'a> {
    paths: &'a mut [String],
    segment_points: &'a mut [Vec<(f32, f32)>],
    last_bucket_id_drawn: &'a mut [Option<i64>],
    last_point_drawn: &'a mut [Option<(f32, f32)>],
    carry_last_bucket_id_drawn: &'a mut [Option<i64>],
    carry_last_value_drawn: &'a mut [Option<f32>],
}

impl LineState<'_> {
    fn break_for_over_range(&mut self, series: usize, smooth: bool) {
        flush_smoothed_segment(
            &mut self.paths[series],
            &self.segment_points[series],
            smooth,
        );
        self.segment_points[series].clear();
        self.last_bucket_id_drawn[series] = None;
        self.last_point_drawn[series] = None;
        self.carry_last_bucket_id_drawn[series] = None;
        self.carry_last_value_drawn[series] = None;
    }
}

const OVR_TICK_PX: f32 = 6.0;
const OVR_MIN_WIDTH_PX: f32 = 2.0;

/// Builds a chunk's over-range ticks (per series) and band, merging adjacent
/// buckets into one span.
struct OvrMarks {
    top: f32,
    bottom: f32,
    ticks: Vec<String>,
    open: Vec<Option<(f32, f32, u8)>>,
    band: String,
    band_open: Option<(f32, f32)>,
}

fn push_rect(path: &mut String, x0: f32, x1: f32, y0: f32, y1: f32) {
    path.push_str(&format!(
        "M {x0:.2} {y0:.2} L {x1:.2} {y0:.2} L {x1:.2} {y1:.2} L {x0:.2} {y1:.2} L {x0:.2} {y0:.2} "
    ));
}

impl OvrMarks {
    fn new(series: usize, top: f32, bottom: f32) -> Self {
        Self {
            top,
            bottom,
            ticks: vec![String::new(); series],
            open: vec![None; series],
            band: String::new(),
            band_open: None,
        }
    }

    fn mark(
        &mut self,
        series: usize,
        rel_bid: i64,
        bucket_count: i64,
        chunk_width: f32,
        flags: u8,
    ) {
        let count = bucket_count.max(1) as f32;
        let mut x0 = chunk_width * (rel_bid as f32 / count);
        let mut x1 = chunk_width * ((rel_bid + 1) as f32 / count);
        if x1 - x0 < OVR_MIN_WIDTH_PX {
            let mid = (x0 + x1) * 0.5;
            x0 = mid - OVR_MIN_WIDTH_PX * 0.5;
            x1 = mid + OVR_MIN_WIDTH_PX * 0.5;
        }
        match &mut self.open[series] {
            // Rows between over-range buckets leave empty buckets; the span
            // stays open until the series draws a valid sample again.
            Some((_, end, open_flags)) if *open_flags == flags => *end = end.max(x1),
            open => {
                let previous = open.replace((x0, x1, flags));
                if let Some(span) = previous {
                    self.flush_tick(series, span);
                }
            }
        }
        match &mut self.band_open {
            Some((_, end)) => *end = end.max(x1),
            open => {
                if let Some((a, b)) = open.replace((x0, x1)) {
                    push_rect(&mut self.band, a, b, self.top, self.bottom);
                }
            }
        }
    }

    /// The series drew a valid sample: its over-range span (and the band,
    /// once no series is over range) ends here.
    fn close(&mut self, series: usize) {
        if let Some(span) = self.open[series].take() {
            self.flush_tick(series, span);
        }
        if self.open.iter().all(Option::is_none)
            && let Some((a, b)) = self.band_open.take()
        {
            push_rect(&mut self.band, a, b, self.top, self.bottom);
        }
    }

    fn flush_tick(&mut self, series: usize, (x0, x1, flags): (f32, f32, u8)) {
        let (top, bottom) = (self.top, self.bottom);
        if flags & OVR_HIGH != 0 {
            push_rect(&mut self.ticks[series], x0, x1, top, top + OVR_TICK_PX);
        }
        if flags & OVR_LOW != 0 {
            push_rect(
                &mut self.ticks[series],
                x0,
                x1,
                bottom - OVR_TICK_PX,
                bottom,
            );
        }
    }

    fn finish(mut self) -> (Vec<String>, String) {
        for series in 0..self.open.len() {
            if let Some(span) = self.open[series].take() {
                self.flush_tick(series, span);
            }
        }
        if let Some((a, b)) = self.band_open.take() {
            push_rect(&mut self.band, a, b, self.top, self.bottom);
        }
        (self.ticks, self.band)
    }
}

type ChartChunkList = Rc<Vec<ChartRenderChunk>>;
type SeriesScaleRange = Option<(f32, f32)>;
type SeriesScaleList = Rc<Vec<SeriesScaleRange>>;
type PerSeriesChartCacheResult = (ChartChunkList, SeriesScaleList, f32);

#[derive(Serialize)]
struct CanvasChartPayload<'a> {
    view_w: f64,
    view_h: f64,
    chunks: &'a [ChartRenderChunk],
    combined_paths: Vec<String>,
    ovr_marks: Vec<String>,
    ovr_band: String,
    colors: Vec<&'static str>,
    grid_left: Option<f64>,
    grid_right: Option<f64>,
    grid_top: Option<f64>,
    grid_bottom: Option<f64>,
    signature: u64,
}

fn first_path_move_x(path: &str) -> Option<f64> {
    let mut tokens = path.split_ascii_whitespace();
    while let Some(token) = tokens.next() {
        if token == "M" {
            return tokens.next()?.parse::<f64>().ok();
        }
    }
    None
}

fn append_translated_path(
    target: &mut String,
    path: &str,
    offset_x: f64,
    continue_from_previous: bool,
) -> bool {
    let mut tokens = path.split_ascii_whitespace().peekable();
    let mut mode = "";
    let mut first_move = true;
    let mut wrote_any = false;

    while let Some(token) = tokens.next() {
        match token {
            "M" | "L" | "Q" => {
                mode = token;
            }
            _ => match mode {
                "M" | "L" => {
                    let Ok(x) = token.parse::<f64>() else {
                        break;
                    };
                    let Some(y_token) = tokens.next() else {
                        break;
                    };
                    let Ok(y) = y_token.parse::<f64>() else {
                        break;
                    };
                    let command = if mode == "M" && first_move && continue_from_previous {
                        "L"
                    } else {
                        mode
                    };
                    target.push_str(&format!("{command} {:.2} {:.2} ", x + offset_x, y));
                    first_move = false;
                    wrote_any = true;
                }
                "Q" => {
                    let Ok(cpx) = token.parse::<f64>() else {
                        break;
                    };
                    let Some(cpy_token) = tokens.next() else {
                        break;
                    };
                    let Ok(cpy) = cpy_token.parse::<f64>() else {
                        break;
                    };
                    let Some(x_token) = tokens.next() else {
                        break;
                    };
                    let Ok(x) = x_token.parse::<f64>() else {
                        break;
                    };
                    let Some(y_token) = tokens.next() else {
                        break;
                    };
                    let Ok(y) = y_token.parse::<f64>() else {
                        break;
                    };
                    target.push_str(&format!(
                        "Q {:.2} {:.2} {:.2} {:.2} ",
                        cpx + offset_x,
                        cpy,
                        x + offset_x,
                        y
                    ));
                    wrote_any = true;
                }
                _ => break,
            },
        }
    }

    wrote_any
}

fn build_combined_canvas_paths(chunks: &[ChartRenderChunk]) -> Vec<String> {
    let series_count = chunks
        .iter()
        .map(|chunk| chunk.paths.len())
        .max()
        .unwrap_or(0);
    let mut combined_paths = vec![String::new(); series_count];

    for chunk in chunks {
        let offset_x = chunk.x;
        for (series_index, path) in chunk.paths.iter().enumerate() {
            if path.trim().is_empty() {
                continue;
            }
            let continue_from_previous = !combined_paths[series_index].is_empty()
                && first_path_move_x(path).is_some_and(|x| x <= 0.001);
            append_translated_path(
                &mut combined_paths[series_index],
                path,
                offset_x,
                continue_from_previous,
            );
        }
    }

    combined_paths
}

/// Over-range ticks per series and the shaded band, in chart coordinates.
fn build_combined_over_range(chunks: &[ChartRenderChunk]) -> (Vec<String>, String) {
    let series_count = chunks
        .iter()
        .map(|chunk| chunk.ovr_paths.len())
        .max()
        .unwrap_or(0);
    let mut marks = vec![String::new(); series_count];
    let mut band = String::new();
    for chunk in chunks {
        for (series_index, path) in chunk.ovr_paths.iter().enumerate() {
            if !path.trim().is_empty() {
                append_translated_path(&mut marks[series_index], path, chunk.x, false);
            }
        }
        if !chunk.ovr_band.trim().is_empty() {
            append_translated_path(&mut band, &chunk.ovr_band, chunk.x, false);
        }
    }
    (marks, band)
}

fn queue_chart_canvas_draw(canvas_id_json: String, payload_json: String) {
    let queue = CHART_DRAW_QUEUE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut pending) = queue.lock() {
        pending.push((canvas_id_json, payload_json));
    }
    if CHART_DRAW_FLUSH_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    // The queue/latch are global, so its task must outlive a chart component.
    // A tab/state change could cancel a component-owned task during the yield,
    // leaving FLUSH_SCHEDULED true and every future chart draw stuck until reload.
    dioxus::core::spawn_forever(async move {
        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(0).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_millis(0)).await;

        CHART_DRAW_FLUSH_SCHEDULED.store(false, Ordering::Release);
        let queued = CHART_DRAW_QUEUE
            .get()
            .and_then(|queue| {
                queue
                    .lock()
                    .ok()
                    .map(|mut pending| std::mem::take(&mut *pending))
            })
            .unwrap_or_default();
        if queued.is_empty() {
            return;
        }

        let mut batch_json = String::from("[");
        for (index, (canvas_id_json, payload_json)) in queued.iter().enumerate() {
            if index > 0 {
                batch_json.push(',');
            }
            batch_json.push_str("{\"id\":");
            batch_json.push_str(canvas_id_json);
            batch_json.push_str(",\"data\":");
            batch_json.push_str(payload_json);
            batch_json.push('}');
        }
        batch_json.push(']');
        super::js_eval(&format!(
            r#"
                (function() {{
                  try {{
                    if (typeof window.__gs26QueueChartCanvasDrawBatch === "function") {{
                      window.__gs26QueueChartCanvasDrawBatch({batch_json});
                    }} else if (typeof window.__gs26DrawChartCanvas === "function") {{
                      const batch = {batch_json};
                      for (const item of batch) {{
                        if (item && item.id) {{
                          window.__gs26DrawChartCanvas(item.id, item.data);
                        }}
                      }}
                    }}
                  }} catch (e) {{
                    console.warn("chart canvas batch draw failed", e);
                  }}
                }})();
            "#,
        ));
    });
}

fn chart_canvas_renderer_bootstrap() -> &'static str {
    CHART_CANVAS_RENDERER_BOOTSTRAP.get_or_init(|| {
        format!(
            r##"
                (function() {{
                  if (typeof window.__gs26DrawChartCanvas === "function") return;
                  const chartCanvasCacheRoot = window.__gs26ChartCanvasCache || (window.__gs26ChartCanvasCache = new Map());
                  const pendingDraws = new Map();
                  const scheduledDraws = new Map();
                  const chartCanvasResizeObserver = typeof ResizeObserver === "function"
                    ? new ResizeObserver(entries => {{
                        for (const {{ target }} of entries) {{
                          const cache = chartCanvasCacheRoot.get(target.id);
                          if (cache && cache.latestData) window.__gs26DrawChartCanvas(target.id, cache.latestData);
                        }}
                      }}) : null;
                  window.__gs26DisposeChartCanvas = function(canvasId) {{
                    pendingDraws.delete(canvasId);
                    const scheduled = scheduledDraws.get(canvasId);
                    if (scheduled) {{
                      if (scheduled.raf) cancelAnimationFrame(scheduled.handle);
                      else clearTimeout(scheduled.handle);
                    }}
                    scheduledDraws.delete(canvasId);
                    const cache = chartCanvasCacheRoot.get(canvasId);
                    const el = cache?.element || document.getElementById(canvasId);
                    if (el) {{
                      chartCanvasVisibilityObserver?.unobserve(el);
                      chartCanvasResizeObserver?.unobserve(el);
                      delete el.__gs26ChartCanvasObserved;
                    }}
                    chartCanvasCacheRoot.delete(canvasId);
                  }};
                  document.addEventListener("visibilitychange", () => {{
                    if (document.visibilityState === "hidden") return;
                    for (const [id, cache] of chartCanvasCacheRoot) {{
                      if (cache.latestData) window.__gs26DrawChartCanvas(id, cache.latestData);
                    }}
                  }});
                  const chartCanvasVisibilityObserver = typeof IntersectionObserver === "function"
                    ? new IntersectionObserver((entries) => {{
                        for (const entry of entries) {{
                          const target = entry && entry.target;
                          const canvasId = target && target.id;
                          if (!canvasId) continue;
                          const cache = chartCanvasCacheRoot.get(canvasId);
                          if (!cache) continue;
                          cache.isVisible = !!(entry.isIntersecting && entry.intersectionRatio > 0);
                          if (cache.isVisible && cache.pendingData) {{
                            const pending = cache.pendingData;
                            cache.pendingData = null;
                            if (typeof requestAnimationFrame === "function") {{
                              requestAnimationFrame(() => {{
                                if (typeof window.__gs26DrawChartCanvas === "function") {{
                                  window.__gs26DrawChartCanvas(canvasId, pending);
                                }}
                              }});
                            }} else if (typeof window.__gs26DrawChartCanvas === "function") {{
                              window.__gs26DrawChartCanvas(canvasId, pending);
                            }}
                          }}
                        }}
                      }}, {{ root: null, threshold: 0 }})
                    : null;
                  const ensureChartCanvasObserved = (el) => {{
                    if (!el || el.__gs26ChartCanvasObserved) return;
                    el.__gs26ChartCanvasObserved = true;
                    if (chartCanvasVisibilityObserver) {{
                      chartCanvasVisibilityObserver.observe(el);
                    }}
                    chartCanvasResizeObserver?.observe(el);
                  }};
                  window.__gs26DrawChartCanvas = function(canvasId, data) {{
                    pendingDraws.set(canvasId, data);
                    if (scheduledDraws.has(canvasId)) return;
                    scheduledDraws.set(canvasId, null);
                    const isWindows = /Windows/i.test(navigator.userAgent || navigator.platform || "");
                    const draw = () => {{
                      scheduledDraws.delete(canvasId);
                      const data = pendingDraws.get(canvasId);
                      pendingDraws.delete(canvasId);
                      const el = document.getElementById(canvasId);
                      if (!el || !data) return;
                      ensureChartCanvasObserved(el);

                      const docVisible = !(document && document.visibilityState === "hidden");
                      const rect = el.getBoundingClientRect();
                      const viewportW = Math.max(1, window.innerWidth || document.documentElement?.clientWidth || 0);
                      const viewportH = Math.max(1, window.innerHeight || document.documentElement?.clientHeight || 0);
                      const rectVisible = rect.width > 0
                        && rect.height > 0
                        && rect.bottom > 0
                        && rect.right > 0
                        && rect.top < viewportH
                        && rect.left < viewportW;
                      let cache = chartCanvasCacheRoot.get(canvasId) || {{
                        signature: null,
                        pxW: 0,
                        pxH: 0,
                        gridBuffer: null,
                        path2dCache: new Map(),
                        combinedPathCache: new Map(),
                        isVisible: rectVisible,
                        pendingData: null,
                      }};
                      cache.element = el;
                      cache.latestData = data;
                      cache.isVisible = cache.isVisible !== false && rectVisible;
                      if (!docVisible || !rectVisible || cache.isVisible === false) {{
                        cache.pendingData = data;
                        chartCanvasCacheRoot.set(canvasId, cache);
                        return;
                      }}

                      const cssW = Math.max(1, Math.round(rect.width || data.view_w || 1));
                      const cssH = Math.max(1, Math.round(rect.height || data.view_h || 1));
                      const mobilePlatform = /iPhone|iPad|iPod|Android/i.test(navigator.userAgent || navigator.platform || "");
                      const maxDpr = mobilePlatform ? 2 : 5;
                      const dpr = Math.max(1, Math.min(maxDpr, (window.devicePixelRatio || 1)));
                      const qualityBoost = 1.0;
                      const maxCanvasEdge = 16384;
                      let renderScale = dpr * qualityBoost;
                      if (cssW * renderScale > maxCanvasEdge) {{
                        renderScale = Math.min(renderScale, maxCanvasEdge / Math.max(1, cssW));
                      }}
                      if (cssH * renderScale > maxCanvasEdge) {{
                        renderScale = Math.min(renderScale, maxCanvasEdge / Math.max(1, cssH));
                      }}
                      renderScale = Math.max(1, renderScale);
                      const pxW = Math.max(1, Math.round(cssW * renderScale));
                      const pxH = Math.max(1, Math.round(cssH * renderScale));
                      const renderSignature = [
                        data.signature,
                        pxW,
                        pxH,
                        data.grid_left,
                        data.grid_right,
                        data.grid_top,
                        data.grid_bottom
                      ].join("|");
                      if (el.__gs26RenderSignature === renderSignature) {{
                        cache.pendingData = null;
                        chartCanvasCacheRoot.set(canvasId, cache);
                        return;
                      }}

                      if (el.width !== pxW) el.width = pxW;
                      if (el.height !== pxH) el.height = pxH;

                      const get2d = (canvas) => {{
                        return canvas.getContext("2d", isWindows
                          ? {{ alpha: true }}
                          : {{ alpha: true, desynchronized: true }});
                      }};
                      const hexToRgb = (color) => {{
                        if (typeof color !== "string") return null;
                        const value = color.trim();
                        const match = /^#([0-9a-f]{{6}})$/i.exec(value);
                        if (!match) return null;
                        const hex = match[1];
                        return {{
                          r: parseInt(hex.slice(0, 2), 16),
                          g: parseInt(hex.slice(2, 4), 16),
                          b: parseInt(hex.slice(4, 6), 16),
                        }};
                      }};
                      const relativeLuma = (color) => {{
                        const rgb = hexToRgb(color);
                        if (!rgb) return 0;
                        return (0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b) / 255.0;
                      }};
                      const seriesDrawOrder = (data.colors || [])
                        .map((color, index) => ({{
                          index,
                          luma: relativeLuma(color || "")
                        }}))
                        .sort((a, b) => b.luma - a.luma || a.index - b.index)
                        .map((entry) => entry.index);
                      const ctx = get2d(el);
                      if (!ctx) return;
                      function buildPath2d(pathCache, key, path) {{
                        if (!path) return null;
                        if (pathCache && pathCache.has(key)) {{
                          return pathCache.get(key);
                        }}
                        const tokens = path.trim().split(/[ \t\r\n]+/);
                        if (!tokens.length) return null;
                        const p = new Path2D();
                        let mode = "";
                        for (let i = 0; i < tokens.length; ) {{
                          const tok = tokens[i];
                          if (tok === "M" || tok === "L" || tok === "Q") {{
                            mode = tok;
                            i += 1;
                            continue;
                          }}
                          const x = Number(tok);
                          const y = Number(tokens[i + 1]);
                          if (!Number.isFinite(x) || !Number.isFinite(y)) break;
                          if (mode === "M") {{
                            p.moveTo(x, y);
                            mode = "L";
                          }} else if (mode === "Q") {{
                            const cpx = x;
                            const cpy = y;
                            const qx = Number(tokens[i + 2]);
                            const qy = Number(tokens[i + 3]);
                            if (!Number.isFinite(qx) || !Number.isFinite(qy)) break;
                            p.quadraticCurveTo(cpx, cpy, qx, qy);
                            i += 4;
                            continue;
                          }} else {{
                            p.lineTo(x, y);
                          }}
                          i += 2;
                        }}
                        if (pathCache) {{
                          pathCache.set(key, p);
                        }}
                        return p;
                      }}
                      const left = Number.isFinite(data.grid_left) ? data.grid_left : {chart_grid_left};
                      const right = Number.isFinite(data.grid_right) ? data.grid_right : (data.view_w - {chart_grid_right_pad});
                      const top = Number.isFinite(data.grid_top) ? data.grid_top : {chart_grid_top};
                      const bottom = Number.isFinite(data.grid_bottom) ? data.grid_bottom : (data.view_h - {chart_grid_bottom_pad});
                      const drawGrid = (targetCtx, widthPx, heightPx) => {{
                        if (typeof targetCtx.resetTransform === "function") {{
                          targetCtx.resetTransform();
                        }} else {{
                          targetCtx.setTransform(1, 0, 0, 1, 0, 0);
                        }}
                        targetCtx.clearRect(0, 0, widthPx, heightPx);
                        targetCtx.scale(widthPx / data.view_w, heightPx / data.view_h);

                        const gridXStep = (right - left) / 6.0;
                        const gridYStep = (bottom - top) / 6.0;

                        targetCtx.save();
                        targetCtx.fillStyle = "rgba(3, 12, 24, 0.72)";
                        targetCtx.fillRect(left, top, Math.max(1, right - left), Math.max(1, bottom - top));
                        targetCtx.strokeStyle = "rgba(100, 116, 139, 0.72)";
                        targetCtx.lineWidth = 1;
                        for (let i = 1; i <= 5; i += 1) {{
                          const y = top + gridYStep * i;
                          targetCtx.beginPath();
                          targetCtx.moveTo(left, y);
                          targetCtx.lineTo(right, y);
                          targetCtx.stroke();
                        }}
                        for (let i = 1; i <= 5; i += 1) {{
                          const x = left + gridXStep * i;
                          targetCtx.beginPath();
                          targetCtx.moveTo(x, top);
                          targetCtx.lineTo(x, bottom);
                          targetCtx.stroke();
                        }}

                        targetCtx.strokeStyle = "rgba(226, 232, 240, 0.92)";
                        targetCtx.lineWidth = 1.4;
                        targetCtx.beginPath();
                        targetCtx.moveTo(left, top);
                        targetCtx.lineTo(left, bottom);
                        targetCtx.lineTo(right, bottom);
                        targetCtx.lineTo(right, top);
                        targetCtx.closePath();
                        targetCtx.stroke();
                        targetCtx.restore();
                        if (typeof targetCtx.resetTransform === "function") {{
                          targetCtx.resetTransform();
                        }} else {{
                          targetCtx.setTransform(1, 0, 0, 1, 0, 0);
                        }}
                      }};
                      const strokeWithContrast = (ctx2, path2d, color, width, alpha = 1.0) => {{
                        ctx2.save();
                        ctx2.globalAlpha = Math.max(0.12, alpha * 0.42);
                        ctx2.strokeStyle = "rgba(15, 23, 42, 0.88)";
                        ctx2.lineWidth = width + 1.8;
                        ctx2.lineJoin = "round";
                        ctx2.lineCap = "round";
                        ctx2.stroke(path2d);
                        ctx2.restore();

                        ctx2.save();
                        ctx2.globalAlpha = Math.max(0.08, alpha * 0.20);
                        ctx2.strokeStyle = "rgba(248, 250, 252, 0.68)";
                        ctx2.lineWidth = width + 0.9;
                        ctx2.lineJoin = "round";
                        ctx2.lineCap = "round";
                        ctx2.stroke(path2d);
                        ctx2.restore();

                        ctx2.save();
                        ctx2.globalAlpha = alpha;
                        ctx2.strokeStyle = color;
                        ctx2.lineWidth = width;
                        ctx2.lineJoin = "round";
                        ctx2.lineCap = "round";
                        ctx2.stroke(path2d);
                        ctx2.restore();
                      }};
                      const drawChunkDirect = (targetCtx, chunk, scaleX, scaleY, alignOffset) => {{
                        targetCtx.save();
                        targetCtx.translate(chunk.x * scaleX + alignOffset, 0);
                        targetCtx.scale(scaleX, scaleY);
                        targetCtx.imageSmoothingEnabled = false;
                        for (const i of seriesDrawOrder) {{
                          if (i >= chunk.paths.length) continue;
                          const path2d = buildPath2d(cache.path2dCache, `p:${{chunk.id}}:${{chunk.signature}}:${{i}}`, chunk.paths[i]);
                          if (!path2d) continue;
                          strokeWithContrast(targetCtx, path2d, data.colors[i] || "#9ca3af", 2.0, 1.0);
                        }}
                        targetCtx.restore();
                      }};
                      // ADC over range: a shaded band under the lines and a
                      // tick in the series colour at the top (high) or
                      // bottom (low) edge, over the gap in the line.
                      const drawOverRange = (targetCtx, scaleX, scaleY, alignOffset, ticks) => {{
                        if (ticks) {{
                          if (!Array.isArray(data.ovr_marks)) return;
                          for (let i = 0; i < data.ovr_marks.length; i += 1) {{
                            const p = buildPath2d(null, "", data.ovr_marks[i]);
                            if (!p) continue;
                            targetCtx.save();
                            targetCtx.translate(alignOffset, 0);
                            targetCtx.scale(scaleX, scaleY);
                            targetCtx.fillStyle = data.colors[i] || "#9ca3af";
                            targetCtx.fill(p);
                            targetCtx.lineWidth = 1.0;
                            targetCtx.strokeStyle = "#f07c96";
                            targetCtx.stroke(p);
                            targetCtx.restore();
                          }}
                          return;
                        }}
                        const band = data.ovr_band ? buildPath2d(null, "", data.ovr_band) : null;
                        if (!band) return;
                        targetCtx.save();
                        targetCtx.translate(alignOffset, 0);
                        targetCtx.scale(scaleX, scaleY);
                        targetCtx.fillStyle = "rgba(240, 124, 150, 0.16)";
                        targetCtx.fill(band);
                        targetCtx.restore();
                      }};
                      const buildCombinedSeriesPath = (seriesIndex) => {{
                        const key = `c:${{data.signature}}:${{pxW}}:${{pxH}}:${{seriesIndex}}`;
                        if (cache.combinedPathCache && cache.combinedPathCache.has(key)) {{
                          return cache.combinedPathCache.get(key);
                        }}
                        if (!data.combined_paths || seriesIndex >= data.combined_paths.length) {{
                          return null;
                        }}
                        const path = data.combined_paths[seriesIndex];
                        if (!path) {{
                          return null;
                        }}
                        const combined = buildPath2d(
                          cache.path2dCache,
                          key,
                          path
                        );
                        if (!combined) {{
                          return null;
                        }}
                        if (cache.combinedPathCache) {{
                          cache.combinedPathCache.set(key, combined);
                        }}
                        return combined;
                      }};
                      // Grid geometry is independent of incoming sample values.
                      // Reuse its backing canvas while data/path signatures change.
                      const gridSignature = [pxW, pxH, data.view_w, data.view_h,
                        left, right, top, bottom].join("|");
                      const cacheMiss = !cache.gridBuffer || cache.gridSignature !== gridSignature;

                      if (isWindows) {{
                        cache.signature = data.signature;
                        cache.pxW = pxW;
                        cache.pxH = pxH;
                        chartCanvasCacheRoot.set(canvasId, cache);
                        if (typeof ctx.resetTransform === "function") {{
                          ctx.resetTransform();
                        }} else {{
                          ctx.setTransform(1, 0, 0, 1, 0, 0);
                        }}
                        ctx.clearRect(0, 0, el.width, el.height);
                        ctx.imageSmoothingEnabled = false;
                        drawGrid(ctx, pxW, pxH);
                        const scaleX = pxW / data.view_w;
                        const scaleY = pxH / data.view_h;
                        const firstChunk = data.chunks.length ? data.chunks[0] : null;
                        const alignOffset = firstChunk
                          ? Math.round(firstChunk.x * scaleX) - (firstChunk.x * scaleX)
                          : 0;
                        drawOverRange(ctx, scaleX, scaleY, alignOffset, false);
                        let drewCombined = false;
                        for (const i of seriesDrawOrder) {{
                          const combinedPath = buildCombinedSeriesPath(i);
                          if (!combinedPath) continue;
                          ctx.save();
                          ctx.translate(alignOffset, 0);
                          ctx.scale(scaleX, scaleY);
                          strokeWithContrast(ctx, combinedPath, data.colors[i] || "#9ca3af", 2.0, 1.0);
                          ctx.restore();
                          drewCombined = true;
                        }}
                        if (!drewCombined) {{
                          for (const chunk of data.chunks) {{
                            drawChunkDirect(ctx, chunk, scaleX, scaleY, alignOffset);
                          }}
                        }}
                        drawOverRange(ctx, scaleX, scaleY, alignOffset, true);
                        return;
                      }}

                      if (cacheMiss) {{
                        const gridBuffer = document.createElement("canvas");
                        gridBuffer.width = pxW;
                        gridBuffer.height = pxH;
                        const bctx = get2d(gridBuffer);
                        if (!bctx) return;
                        drawGrid(bctx, gridBuffer.width, gridBuffer.height);

                        cache = {{
                          signature: data.signature,
                          gridSignature,
                          pxW,
                          pxH,
                          gridBuffer,
                          path2dCache: cache.path2dCache || new Map(),
                          combinedPathCache: cache.combinedPathCache || new Map(),
                          isVisible: true,
                          pendingData: null,
                          element: el,
                          latestData: data,
                        }};
                        chartCanvasCacheRoot.set(canvasId, cache);
                      }}

                      if (typeof ctx.resetTransform === "function") {{
                        ctx.resetTransform();
                      }} else {{
                        ctx.setTransform(1, 0, 0, 1, 0, 0);
                      }}
                      ctx.clearRect(0, 0, el.width, el.height);
                      ctx.imageSmoothingEnabled = false;
                      ctx.drawImage(cache.gridBuffer, 0, 0);
                      const scaleX = pxW / data.view_w;
                      const scaleY = pxH / data.view_h;
                      const firstChunk = data.chunks.length ? data.chunks[0] : null;
                      const alignOffset = firstChunk
                        ? Math.round(firstChunk.x * scaleX) - (firstChunk.x * scaleX)
                        : 0;
                      const activePathKeys = new Set();
                      for (const chunk of data.chunks) {{
                        for (let i = 0; i < chunk.paths.length; i += 1) {{
                          if (chunk.paths[i]) activePathKeys.add(`p:${{chunk.id}}:${{chunk.signature}}:${{i}}`);
                        }}
                        for (let i = 0; i < chunk.gap_paths.length; i += 1) {{
                          if (chunk.gap_paths[i]) activePathKeys.add(`g:${{chunk.id}}:${{chunk.signature}}:${{i}}`);
                        }}
                      }}
                      for (const key of cache.path2dCache.keys()) {{
                        if (!activePathKeys.has(key)) {{
                          cache.path2dCache.delete(key);
                        }}
                      }}
                      const activeCombinedKeys = new Set();
                      for (const i of seriesDrawOrder) {{
                        activeCombinedKeys.add(`c:${{data.signature}}:${{pxW}}:${{pxH}}:${{i}}`);
                      }}
                      if (cache.combinedPathCache) {{
                        for (const key of cache.combinedPathCache.keys()) {{
                          if (!activeCombinedKeys.has(key)) {{
                            cache.combinedPathCache.delete(key);
                          }}
                        }}
                      }}
                      drawOverRange(ctx, scaleX, scaleY, alignOffset, false);
                      let drewCombined = false;
                      for (const i of seriesDrawOrder) {{
                        const combinedPath = buildCombinedSeriesPath(i);
                        if (!combinedPath) continue;
                        ctx.save();
                        ctx.translate(alignOffset, 0);
                        ctx.scale(scaleX, scaleY);
                        strokeWithContrast(ctx, combinedPath, data.colors[i] || "#9ca3af", 2.0, 1.0);
                        ctx.restore();
                        drewCombined = true;
                      }}
                      if (!drewCombined) {{
                        for (const chunk of data.chunks) {{
                          drawChunkDirect(ctx, chunk, scaleX, scaleY, alignOffset);
                        }}
                      }}
                      drawOverRange(ctx, scaleX, scaleY, alignOffset, true);
                      cache.pendingData = null;
                      chartCanvasCacheRoot.set(canvasId, cache);
                      el.__gs26RenderSignature = renderSignature;
                    }};

                    if (typeof requestAnimationFrame === "function") {{
                      scheduledDraws.set(canvasId, {{ handle: requestAnimationFrame(draw), raf: true }});
                    }} else {{
                      scheduledDraws.set(canvasId, {{ handle: setTimeout(draw, 0), raf: false }});
                    }}
                  }};
                  window.__gs26QueueChartCanvasDrawBatch = function(batch) {{
                    if (!Array.isArray(batch) || !batch.length) return;
                    for (const item of batch) {{
                      if (!item || !item.id) continue;
                      window.__gs26DrawChartCanvas(item.id, item.data);
                    }}
                  }};
                }})();
            "##,
            chart_grid_left = CHART_GRID_LEFT,
            chart_grid_right_pad = CHART_GRID_RIGHT_PAD,
            chart_grid_top = CHART_GRID_TOP,
            chart_grid_bottom_pad = CHART_GRID_BOTTOM_PAD,
        )
    })
}

pub fn use_chart_panel_visibility(enabled: bool) -> (String, bool) {
    let panel_id = use_hook(|| {
        format!(
            "gs26-chart-panel-{}",
            NEXT_CANVAS_ID.fetch_add(1, Ordering::Relaxed)
        )
    });
    let _ = enabled;
    (panel_id, true)
}

fn ensure_chart_canvas_renderer_installed() {
    if CHART_CANVAS_RENDERER_INSTALLED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        super::js_eval(chart_canvas_renderer_bootstrap());
    }
}

#[component]
pub fn ChartCanvas(
    identity_key: String,
    view_w: f64,
    view_h: f64,
    chunks: Rc<Vec<ChartRenderChunk>>,
    grid_left: Option<f64>,
    grid_right: Option<f64>,
    grid_top: Option<f64>,
    grid_bottom: Option<f64>,
    style: String,
) -> Element {
    ensure_chart_canvas_renderer_installed();

    let canvas_id = use_hook(|| {
        format!(
            "gs26-chart-canvas-{}",
            NEXT_CANVAS_ID.fetch_add(1, Ordering::Relaxed)
        )
    });
    let dispose_id = canvas_id.clone();
    use_drop(move || {
        let id = serde_json::to_string(&dispose_id).unwrap_or_default();
        super::js_eval(&format!("window.__gs26DisposeChartCanvas?.({id});"));
    });
    let last_draw_signature = use_hook(|| Cell::new(0_u64));

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    identity_key.hash(&mut hasher);
    view_w.to_bits().hash(&mut hasher);
    view_h.to_bits().hash(&mut hasher);
    grid_left.map(f64::to_bits).hash(&mut hasher);
    grid_right.map(f64::to_bits).hash(&mut hasher);
    grid_top.map(f64::to_bits).hash(&mut hasher);
    grid_bottom.map(f64::to_bits).hash(&mut hasher);
    for chunk in chunks.iter() {
        chunk.id.hash(&mut hasher);
        chunk.signature.hash(&mut hasher);
        chunk.x.to_bits().hash(&mut hasher);
        chunk.width.to_bits().hash(&mut hasher);
        chunk.right.to_bits().hash(&mut hasher);
    }
    let render_signature = hasher.finish();

    let (ovr_marks, ovr_band) = build_combined_over_range(chunks.as_slice());
    let payload = CanvasChartPayload {
        view_w,
        view_h,
        combined_paths: build_combined_canvas_paths(chunks.as_slice()),
        ovr_marks,
        ovr_band,
        colors: (0..8).map(series_color).collect(),
        grid_left,
        grid_right,
        grid_top,
        grid_bottom,
        chunks: chunks.as_slice(),
        signature: render_signature,
    };
    let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    let id_json = serde_json::to_string(&canvas_id).unwrap_or_else(|_| "\"\"".to_string());
    use_effect(use_reactive!(|(
        render_signature,
        payload_json,
        id_json,
    )| {
        if last_draw_signature.get() == render_signature {
            return;
        }
        queue_chart_canvas_draw(id_json.clone(), payload_json.clone());
        last_draw_signature.set(render_signature);
    }));

    rsx! {
        canvas {
            id: "{canvas_id}",
            width: "{view_w.round() as u32}",
            height: "{view_h.round() as u32}",
            style: "{style}",
        }
    }
}

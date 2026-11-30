//! Chart cache entry points used by the dashboard.
use super::*;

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
        let mut cache = c.borrow_mut();
        cache.sync_display_filters();
        cache.source_generation_for_key(ChartSeriesKey::from_query(data_type))
    })
}

/// Kept chart rows of these data types, oldest first (display-filter priming).
pub(in crate::telemetry_dashboard) fn charts_cache_history_rows(
    data_types: &HashSet<TelemetryTextId>,
) -> Vec<TelemetryRow> {
    if data_types.is_empty() {
        return Vec::new();
    }
    CHARTS_CACHE.with(|c| c.borrow().history_rows(data_types))
}

pub fn charts_cache_source_generation_multi(series: &[(String, usize)]) -> u64 {
    CHARTS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.sync_display_filters();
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

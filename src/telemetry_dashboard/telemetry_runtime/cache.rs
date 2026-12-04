//! Telemetry row cache persistence, history settings and fresh calibration reads.
use super::*;

/// Returns the compacted UI telemetry store as a snapshot vector.
pub(crate) fn ui_telemetry_rows_snapshot() -> Vec<TelemetryRow> {
    if let Ok(store) = UI_TELEMETRY_STORE.lock() {
        store.snapshot()
    } else {
        Vec::new()
    }
}

#[derive(Serialize, Deserialize)]
pub(in crate::telemetry_dashboard) struct TelemetryRowsCache {
    pub(in crate::telemetry_dashboard) base_url: String,
    pub(in crate::telemetry_dashboard) rows: Vec<TelemetryRow>,
}

pub(in crate::telemetry_dashboard) fn persist_cached_telemetry_rows(rows: &[TelemetryRow]) {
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

pub(in crate::telemetry_dashboard) fn persist_cached_telemetry_snapshot_if_due(force: bool) {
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

pub(in crate::telemetry_dashboard) fn restore_cached_telemetry_rows_if_needed() -> usize {
    #[cfg(test)]
    let _latest = latest_telemetry_shared_test_guard();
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

pub(in crate::telemetry_dashboard) fn rebuild_chart_cache_from_visible_rows() {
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

pub(in crate::telemetry_dashboard) fn apply_telemetry_history_settings(
    retention_ms: u64,
    view_window_ms: u64,
) {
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

pub(in crate::telemetry_dashboard) fn fresh_calibration_sample(
    row: &LatestTelemetrySample,
    now_ms: i64,
) -> Option<f32> {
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
mod calibration_freshness_tests;

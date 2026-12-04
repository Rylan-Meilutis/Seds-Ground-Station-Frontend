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

#[test]
fn a_display_filter_change_rebuilds_the_chart_from_its_kept_rows() {
    use crate::telemetry_dashboard::display_filter::{FilterSpec, install_specs_for_tests};
    // The installed filters and their latest values are global; a reset
    // of the latest store elsewhere drops those values.
    let _guard = crate::telemetry_dashboard::latest_telemetry_test_guard();
    let source = "FILTER_TEST_CHART";
    let mut cache = super::ChartsCache::new();
    let key = super::ChartSeriesKey::from_query(source);
    cache.mark_interested(key);
    let rows = [(0, 0.0), (40, 10.0), (80, 10.0)]
        .map(|(offset, value)| sourced_row(source, 1_700_000_000_000 + offset, value));
    let last_values = |cache: &super::ChartsCache| {
        cache.charts[&key]
            .buckets
            .iter()
            .map(|bucket| bucket.last[0])
            .collect::<Vec<_>>()
    };
    install_specs_for_tests(&[]);
    cache.ingest_rows(&rows);
    assert_eq!(last_values(&cache), vec![0.0, 10.0, 10.0]);

    install_specs_for_tests(&[(source, FilterSpec::ExponentialAverage { alpha: 0.5 })]);
    let before = cache.source_generation_for_key(key);
    cache.ensure_interested_chart(key);
    assert!(
        cache.source_generation_for_key(key) > before,
        "views redraw when the filter changes"
    );
    assert_eq!(last_values(&cache), vec![0.0, 5.0, 7.5]);
    // New rows go through the filter too.
    cache.ingest_rows(&[sourced_row(source, 1_700_000_000_120, 10.0)]);
    assert_eq!(last_values(&cache), vec![0.0, 5.0, 7.5, 8.75]);

    install_specs_for_tests(&[]);
    cache.ensure_interested_chart(key);
    assert_eq!(last_values(&cache), vec![0.0, 10.0, 10.0, 10.0]);
}

fn sourced_row(data_type: &str, received: i64, value: f32) -> TelemetryRow {
    TelemetryRow {
        over_range: 0,
        over_range_low: 0,
        source_timestamp_ms: None,
        timestamp_ms: received,
        received_timestamp_ms: received,
        data_type: data_type.to_string(),
        data_type_id: Default::default(),
        sender_id: String::new(),
        sender_id_id: Default::default(),
        values: vec![Some(value)],
    }
}

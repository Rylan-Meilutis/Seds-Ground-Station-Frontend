use super::{
    AlertMsg, LIVE_TELEMETRY_MAX_AGE_MS, LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS, LatestTelemetryKey,
    SenderTelemetryActivity, TelemetryRow, compact_rows_for_ui, ingest_telemetry_rows_profile_only,
    intern_telemetry_text, latest_telemetry_row, latest_telemetry_value,
    live_telemetry_row_is_fresh, normalize_alert_list, normalize_telemetry_rows_for_runtime,
    prune_history, push_alert_deduped, reset_latest_telemetry, sort_rows,
    stale_sender_telemetry_for_epoch, telemetry_channel_minmax,
    telemetry_queue_capacity_for_rows_per_sec, telemetry_rows_per_drain_budget_for,
    update_latest_telemetry_locked,
};
use crate::telemetry_dashboard::{
    UI_TELEMETRY_STORE, charts_cache_clear_active, data_chart, data_chart::charts_cache_get,
};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Mutex;

static PROFILE_TEST_GUARD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn indexed_test_row(ts: i64, kind: &str, board: &str, values: Vec<Option<f32>>) -> TelemetryRow {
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
        .observe_launch("test".into(), Some(1000), 30_000);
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
fn rocket_gps_without_a_fix_is_no_position_and_no_altitude() {
    let mut store = super::UiTelemetryStore::default();
    for (time, values) in [
        (1000, vec![Some(0.0), Some(0.0), Some(0.0)]),
        (2000, vec![Some(f32::NAN), Some(-78.0), Some(100.0)]),
        (3000, vec![Some(43.0), Some(f32::INFINITY), Some(100.0)]),
    ] {
        store.apply_rows([indexed_test_row(time, "GPS", "RF", values)]);
        assert_eq!(store.latest_rocket_gps(), None, "{time}");
        assert_eq!(store.latest_rocket_gps_altitude_m(), None, "{time}");
    }
    store.apply_rows([indexed_test_row(
        4000,
        "GPS",
        "RF",
        vec![Some(43.0), Some(-78.8), Some(180.0)],
    )]);
    assert_eq!(store.latest_rocket_gps().map(|p| p.0.round()), Some(43.0));
    assert_eq!(store.latest_rocket_gps_altitude_m(), Some(180.0));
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
    let _latest = super::latest_telemetry_test_guard();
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

    let key = LatestTelemetryKey::new(second.interned_data_type_id(), second.interned_sender_id());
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
    let _latest = super::latest_telemetry_test_guard();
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
    let _latest = super::latest_telemetry_test_guard();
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
        observed += telemetry_channel_minmax("BATTERY_VOLTAGE", Some("PB"), 0).is_some() as usize;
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
    let _latest = super::latest_telemetry_test_guard();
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
    let _latest = super::latest_telemetry_test_guard();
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

#[test]
fn a_layout_stand_in_fills_a_silent_channel_with_the_source_and_its_sender() {
    use crate::telemetry_dashboard::flight::vehicle_bindings::set_stand_ins_for_test;
    use crate::telemetry_dashboard::layout::{StandIn, WatchChannel};
    let _latest = super::latest_telemetry_test_guard();
    let ch = |t: &str, s: &str, i: usize| WatchChannel {
        data_type: t.into(),
        sender_id: Some(s.into()),
        index: i,
    };
    set_stand_ins_for_test(vec![StandIn {
        channel: ch("SI_TEST_CHAMBER", "DAQ", 0),
        source: ch("SI_TEST_LIVE", "HTFP", 4),
        after_ms: None,
    }]);
    let now = crate::telemetry_dashboard::clock::current_wallclock_ms();
    // DAQ silent, HTFP streaming: the DAQ channel shows the HTFP value, sender HTFP.
    reset_latest_telemetry(&[indexed_test_row(
        now,
        "SI_TEST_LIVE",
        "HTFP",
        vec![Some(3.8), None, Some(3.8), None, Some(14.7)],
    )]);
    let row = latest_telemetry_row("SI_TEST_CHAMBER", Some("DAQ")).expect("stood in");
    assert_eq!(
        (
            row.sender_id.as_str(),
            row.values.first().copied().flatten()
        ),
        ("HTFP", Some(14.7))
    );
    assert_eq!(
        super::latest_telemetry_value_direct("SI_TEST_CHAMBER", Some("DAQ"), 0),
        Some(14.7)
    );
    // A live DAQ value wins.
    reset_latest_telemetry(&[
        indexed_test_row(
            now,
            "SI_TEST_LIVE",
            "HTFP",
            vec![None, None, None, None, Some(14.7)],
        ),
        indexed_test_row(now, "SI_TEST_CHAMBER", "DAQ", vec![Some(15.0)]),
    ]);
    let row = latest_telemetry_row("SI_TEST_CHAMBER", Some("DAQ")).unwrap();
    assert_eq!((row.sender_id.as_str(), row.values[0]), ("DAQ", Some(15.0)));
    // A stale source stands in for nothing.
    reset_latest_telemetry(&[indexed_test_row(
        now - 60_000,
        "SI_TEST_LIVE",
        "HTFP",
        vec![None, None, None, None, Some(14.7)],
    )]);
    assert!(latest_telemetry_row("SI_TEST_CHAMBER", Some("DAQ")).is_none());
    set_stand_ins_for_test(Vec::new());
    reset_latest_telemetry(&[]);
}

/// The station's attitude stays the maps' until a newer one arrives, also
/// past the history window (the FC reports its pad attitude once).
#[test]
fn the_newest_vehicle_attitude_outlives_the_history_window() {
    let mut store = super::UiTelemetryStore::default();
    let attitude = |t: i64, heading: f32| {
        indexed_test_row(
            t,
            "VEHICLE_ATTITUDE",
            "FC",
            vec![
                Some(1.0),
                Some(0.0),
                Some(0.0),
                Some(0.0),
                Some(heading),
                Some(0.0),
            ],
        )
    };
    store.apply_rows([attitude(1_000, 40.0)]);
    assert_eq!(
        store.latest_rocket_attitude().map(|a| a.heading_deg),
        Some(40.0)
    );
    // An older row (a reseed's) does not replace it.
    store.apply_rows([attitude(500, 90.0)]);
    assert_eq!(
        store.latest_rocket_attitude().map(|a| a.heading_deg),
        Some(40.0)
    );
    store.prune_history_from(2_000 + super::telemetry_history_retention_ms());
    assert_eq!(
        store.latest_rocket_attitude().map(|a| a.heading_deg),
        Some(40.0)
    );
    store.apply_rows([attitude(3_000, 41.0)]);
    assert_eq!(
        store.latest_rocket_attitude().map(|a| a.heading_deg),
        Some(41.0)
    );
    store.replace_from_rows(&[]);
    assert_eq!(store.latest_rocket_attitude(), None);
}

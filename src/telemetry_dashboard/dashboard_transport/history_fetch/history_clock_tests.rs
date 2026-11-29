use super::*;

#[test]
fn old_future_display_seed_is_excluded_without_rewriting_raw_timestamps() {
    let row = |timestamp_ms| TelemetryRow {
        over_range: 0,
        over_range_low: 0,
        source_timestamp_ms: None,
        timestamp_ms,
        received_timestamp_ms: timestamp_ms,
        data_type: "KG50".into(),
        sender_id: "DAQ".into(),
        data_type_id: Default::default(),
        sender_id_id: Default::default(),
        values: vec![Some(1.0)],
    };
    let mut rows = vec![row(900), row(1_000), row(2_001), row(900_000)];
    discard_future_display_history(&mut rows, 1_000);
    assert_eq!(
        rows.iter().map(|row| row.timestamp_ms).collect::<Vec<_>>(),
        vec![900, 1_000]
    );
}

#[test]
fn reload_keeps_ten_minutes_when_backend_clock_is_a_day_behind() {
    let server_now = 1_700_000_000_000i64;
    let client_now = server_now + 86_400_000;
    let mut rows: Vec<TelemetryRow> = (0..=600)
        .map(|second| TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: server_now - 600_000 + second * 1000,
            received_timestamp_ms: 0,
            data_type: "KG1000".into(),
            sender_id: "DAQ".into(),
            data_type_id: Default::default(),
            sender_id_id: Default::default(),
            values: vec![Some(second as f32)],
        })
        .collect();
    normalize_telemetry_rows_for_runtime(&mut rows);
    align_history_receipt_clock(&mut rows, server_now, client_now);
    // The same merge/prune used on reseed must not discard the prefix.
    let mut live = rows.last().unwrap().clone();
    live.received_timestamp_ms = client_now + 100;
    rows.push(live);
    let merged = compact_rows_for_ui(rows);
    assert_eq!(merged.len(), 602);
    assert_eq!(merged[0].received_timestamp_ms, client_now - 600_000);
    assert_eq!(merged[0].timestamp_ms, server_now - 600_000);
}

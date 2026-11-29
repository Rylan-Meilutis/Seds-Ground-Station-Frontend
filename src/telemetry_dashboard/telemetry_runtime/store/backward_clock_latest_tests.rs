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

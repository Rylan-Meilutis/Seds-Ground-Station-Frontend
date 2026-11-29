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
        latest[&LatestTelemetryKey::new(live.interned_data_type_id(), live.interned_sender_id())]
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

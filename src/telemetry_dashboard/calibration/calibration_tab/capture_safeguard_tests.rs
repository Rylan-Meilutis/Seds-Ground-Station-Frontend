use super::*;

fn with_kg1000_captures() -> CalibrationFile {
    let mut cfg = CalibrationFile::default();
    upsert_point_by_key(&mut cfg, "ch1", 0.0, 0.012, false);
    upsert_point_by_key(&mut cfg, "ch1", 10.0, 0.013, false);
    upsert_point_by_key(&mut cfg, "ch1", 20.0, 0.014, false);
    for (expected, raw) in [(0.0, 0.012), (10.0, 0.013), (20.0, 0.014)] {
        record_temperature_capture(&mut cfg, "KG1000", expected, raw, Some(21.0));
    }
    upsert_point_by_key(&mut cfg, "kg50", 5.0, 0.0043, false);
    record_temperature_capture(&mut cfg, "KG50", 5.0, 0.0043, Some(21.0));
    cfg
}

#[test]
fn removing_a_point_drops_only_its_temperature_capture() {
    let mut cfg = with_kg1000_captures();
    let idx = cfg.channels["ch1"]
        .points
        .iter()
        .position(|p| p.expected == 10.0)
        .unwrap();
    assert!(remove_point_by_key(&mut cfg, "ch1", idx));
    let left: Vec<f32> = cfg.temperature_captures["KG1000"]
        .iter()
        .map(|c| c.expected)
        .collect();
    assert_eq!(left, vec![0.0, 20.0]);
    assert_eq!(cfg.temperature_captures["KG50"].len(), 1);
    assert!(!remove_point_by_key(&mut cfg, "ch1", 99));
    assert_eq!(cfg.temperature_captures["KG1000"].len(), 2);
    assert!(remove_zero_by_key(&mut cfg, "ch1"));
    let left: Vec<f32> = cfg.temperature_captures["KG1000"]
        .iter()
        .map(|c| c.expected)
        .collect();
    assert_eq!(left, vec![20.0]);
}

#[test]
fn resetting_a_channel_clears_that_sensors_temperature_captures() {
    let mut cfg = with_kg1000_captures();
    reset_channel_by_key(&mut cfg, "ch1");
    assert!(!cfg.channels.contains_key("ch1"));
    assert!(!cfg.temperature_captures.contains_key("KG1000"));
    assert_eq!(cfg.temperature_captures["KG50"].len(), 1);
    // A replacing sequence capture starts without the old captures.
    let mut cfg = with_kg1000_captures();
    apply_sequence_capture(
        &mut cfg,
        "ch1",
        CaptureMode::SequencePoint,
        30.0,
        0.015,
        true,
        None,
    )
    .unwrap();
    assert!(!cfg.temperature_captures.contains_key("KG1000"));
}

#[test]
fn switching_sensors_clears_manual_entry_and_capture_progress() {
    let mut dom = VirtualDom::new(|| rsx! { div {} });
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        let entry = ManualEntrySignals {
            raw: Signal::new("0.0120500".to_string()),
            kg: Signal::new("10".to_string()),
            temperature: Signal::new(Some(22.5)),
            progress: Signal::new("Capturing samples for 1000kg: 40/200".to_string()),
            progress_epoch: Signal::new(3),
        };
        clear_manual_entry(entry);
        assert_eq!(*entry.raw.read(), "");
        assert_eq!(*entry.kg.read(), "");
        assert_eq!(*entry.temperature.read(), None);
        assert_eq!(*entry.progress.read(), "");
        assert_eq!(*entry.progress_epoch.read(), 4);
    });
}

fn live_row(sender: &str, received_ms: i64, value: f32) -> super::super::TelemetryRow {
    let mut row = super::super::TelemetryRow {
        over_range: 0,
        over_range_low: 0,
        source_timestamp_ms: Some(received_ms),
        timestamp_ms: received_ms,
        received_timestamp_ms: received_ms,
        data_type: "KG1000".into(),
        sender_id: sender.into(),
        data_type_id: Default::default(),
        sender_id_id: Default::default(),
        values: vec![Some(value)],
    };
    row.refresh_interned_ids();
    row
}

#[test]
fn live_raw_uses_only_fresh_daq_rows_for_load_cells() {
    let _latest = crate::telemetry_dashboard::latest_telemetry_test_guard();
    let now = now_ms() as i64;
    super::super::update_latest_telemetry_batch(&[
        live_row("DAQ", now - 5_000, 7.25),
        live_row("GW", now, 5.5),
    ]);
    let shown = latest_raw("KG1000", Some("DAQ"));
    assert_ne!(
        shown,
        Some(5.5),
        "another sender's KG1000 row must not be shown"
    );
    assert_ne!(
        shown,
        Some(7.25),
        "a DAQ row older than 2 s must not be shown"
    );
    let now = now_ms() as i64;
    super::super::update_latest_telemetry_batch(&[live_row("DAQ", now, 0.0123457)]);
    assert_eq!(latest_raw("KG1000", Some("DAQ")), Some(0.0123457));
}

fn spec(data_type: &str, sender_id: Option<&str>) -> CalibrationSensorSpec {
    serde_json::from_value(serde_json::json!({
        "id": data_type, "label": data_type, "data_type": data_type, "channel": "ch1", "sender_id": sender_id,
    }))
    .unwrap()
}

/// SEDS: the station names DAQ for the load cells and no sender for the
/// ox tank PT; a station that names none keeps the same sources.
#[test]
fn sensors_are_read_from_the_sender_the_station_names() {
    let shipped: CalibrationTabLayout = serde_json::from_value(serde_json::json!({"sensors": [
        {"id": "KG1000", "label": "1000kg", "data_type": "KG1000", "channel": "ch1", "sender_id": "DAQ"},
        {"id": "KG50", "label": "50kg", "data_type": "KG50", "channel": "kg50", "sender_id": "DAQ"},
        {"id": "IADC", "label": "Ox Tank Pressure", "data_type": "OX_TANK_PRESSURE", "channel": "iadc"},
    ]}))
    .unwrap();
    let senders: Vec<_> = shipped
        .sensors
        .iter()
        .map(|s| (s.label.as_str(), s.reading_sender()))
        .collect();
    assert_eq!(
        senders,
        [
            ("1000kg", Some("DAQ")),
            ("50kg", Some("DAQ")),
            ("Ox Tank Pressure", None)
        ]
    );
    assert_eq!(spec("KG1000", None).reading_sender(), Some("DAQ"));
    assert_eq!(spec("KG50", Some(" ")).reading_sender(), Some("DAQ"));
    assert_eq!(spec("OX_TANK_PRESSURE", None).reading_sender(), None);
    assert_eq!(spec("KG1000", Some("LC")).reading_sender(), Some("LC"));
    // Round trip keeps the field, and omits it when unnamed.
    assert_eq!(
        serde_json::to_value(spec("KG1000", Some("LC"))).unwrap()["sender_id"],
        "LC"
    );
    assert!(
        serde_json::to_value(spec("KG1000", None))
            .unwrap()
            .get("sender_id")
            .is_none()
    );
}

#[test]
fn a_load_cell_on_another_board_is_read_from_that_board() {
    let _latest = crate::telemetry_dashboard::latest_telemetry_test_guard();
    // Its own data type, so parallel tests' KG1000 rows do not interfere.
    let sensor = spec("SENDER_TEST_LOAD", Some("LCB"));
    let row = |sender: &str, received_ms: i64, value: f32| {
        let mut row = live_row(sender, received_ms, value);
        row.data_type = "SENDER_TEST_LOAD".into();
        row.refresh_interned_ids();
        row
    };
    let now = now_ms() as i64;
    super::super::update_latest_telemetry_batch(&[row("DAQ", now, 9.0)]);
    assert_eq!(
        latest_raw(&sensor.data_type, sensor.reading_sender()),
        None,
        "not another board's row"
    );
    super::super::update_latest_telemetry_batch(&[row("LCB", now - 5_000, 2.0)]);
    assert_eq!(
        latest_raw(&sensor.data_type, sensor.reading_sender()),
        None,
        "not a stale row"
    );
    let now = now_ms() as i64;
    super::super::update_latest_telemetry_batch(&[row("LCB", now, 3.5)]);
    assert_eq!(
        latest_raw(&sensor.data_type, sensor.reading_sender()),
        Some(3.5)
    );
    assert_eq!(latest_raw(&sensor.data_type, Some("DAQ")), Some(9.0));
}

#[test]
fn live_raw_shows_ovr_for_a_fresh_over_range_daq_row() {
    let _latest = crate::telemetry_dashboard::latest_telemetry_test_guard();
    use super::super::over_range::{OverRange, Reading};
    let now = now_ms() as i64;
    let mut row = live_row("DAQ", now, 0.0);
    row.data_type = "KG50".into();
    row.values = vec![None];
    row.over_range = 1;
    row.over_range_low = 1;
    row.refresh_interned_ids();
    super::super::update_latest_telemetry_batch(&[row.clone()]);
    assert_eq!(
        latest_raw_reading("KG50", Some("DAQ")),
        Reading::OverRange(OverRange::Low)
    );
    assert_eq!(latest_raw("KG50", Some("DAQ")), None, "never a number");
    assert_eq!(ovr_or(Some(OverRange::Low), "-".into()), "−OVR");
    assert_eq!(ovr_or(None, "-".into()), "-");
    // An old over-range row is just no reading, like any stale row.
    row.received_timestamp_ms = now - 5_000;
    row.timestamp_ms = now - 5_000;
    row.source_timestamp_ms = Some(now - 5_000);
    super::super::update_latest_telemetry_batch(&[row]);
    assert_eq!(latest_raw_reading("KG50", Some("DAQ")), Reading::Missing);
}

use super::*;

fn sensor(json: serde_json::Value) -> CalibrationSensorSpec {
    serde_json::from_value(json).unwrap()
}

fn preview() -> RezeroPreview {
    serde_json::from_value(serde_json::json!({
        "preview_id": "p1", "sensor_id": "KG1000", "channel": "ch1", "store": "loadcell",
        "revision": 40, "previous_zero_raw": 0.01, "zero_raw": 0.012,
        "reading_before": 10.0, "previous_zero_reading_after": -10.0,
        "raw_unit": "V", "unit": "kg", "samples": 100, "window_ms": 2000,
        "first_sample_ms": 1, "last_sample_ms": 2, "expires_ms": 3
    }))
    .unwrap()
}

#[test]
fn the_endpoint_follows_the_sensors_store() {
    let loadcell = sensor(serde_json::json!({
        "id": "KG1000", "label": "1000kg", "data_type": "KG1000", "channel": "ch1", "rezero": true
    }));
    assert!(loadcell.rezero);
    assert_eq!(rezero_endpoint(&loadcell), "/api/calibration/rezero");
    let htfp = sensor(serde_json::json!({
        "id": "htfp_pt", "label": "HTFP PT", "data_type": "HTFP_PT_V", "channel": "htfp_pt",
        "store": {"id": "htfp", "endpoint": "/api/calibration/htfp"}, "rezero": true
    }));
    assert_eq!(rezero_endpoint(&htfp), "/api/calibration/htfp/rezero");
    // A station without the field offers no re-zero.
    let old = sensor(serde_json::json!({
        "id": "IADC", "label": "PT", "data_type": "OX_TANK_PRESSURE", "channel": "iadc"
    }));
    assert!(!old.rezero);
}

#[test]
fn requests_carry_the_action_and_undo_reverses_the_change() {
    assert_eq!(
        serde_json::to_value(RezeroRequest::Preview {
            sensor_id: "KG50".into()
        })
        .unwrap(),
        serde_json::json!({"action": "preview", "sensor_id": "KG50"})
    );
    let change: RezeroChange = serde_json::from_value(serde_json::json!({
        "kind": "zero", "action": "rezero", "sensor_id": "KG1000", "channel": "ch1",
        "store": "loadcell", "previous_zero_raw": 0.01, "zero_raw": 0.012,
        "previous_revision": 40, "revision": 41, "at_ms": 5, "calibration": {}
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(undo_request(&change)).unwrap(),
        serde_json::json!({"action": "undo", "sensor_id": "KG1000", "revision": 41,
            "from_zero_raw": 0.012f32, "to_zero_raw": 0.01f32})
    );
}

#[test]
fn the_confirmation_shows_old_and_new_zero_raw_and_in_units() {
    let rows = preview_rows(&preview(), ReadingUnit::Volts, 6);
    assert_eq!(
        rows[0],
        (
            "Old zero",
            "0.010000 V".to_string(),
            "0.000 kg".to_string(),
            "-10.000 kg".to_string()
        )
    );
    assert_eq!(
        rows[1],
        (
            "New zero",
            "0.012000 V".to_string(),
            "10.000 kg".to_string(),
            "0.000 kg".to_string()
        )
    );
    // HTFP volts are shown in mV; a channel without a zero says so.
    let mut p = preview();
    p.previous_zero_raw = None;
    p.previous_zero_reading_after = None;
    let rows = preview_rows(&p, ReadingUnit::Millivolts, 6);
    assert_eq!((rows[0].1.as_str(), rows[0].2.as_str()), ("none", "-"));
    assert_eq!(rows[1].1, "12.0000 mV");
}

#[test]
fn undo_is_offered_only_while_the_station_still_has_that_zero() {
    let change = RezeroChange {
        kind: "zero".into(),
        action: "rezero".into(),
        sensor_id: "KG1000".into(),
        previous_zero_raw: Some(0.01),
        zero_raw: Some(0.012),
        revision: 41,
        warning: None,
    };
    let mut cfg = CalibrationFile {
        revision: 41,
        ..CalibrationFile::default()
    };
    cfg.channels.insert(
        "ch1".into(),
        GenericCalibrationChannel {
            zero_raw: Some(0.012),
            ..Default::default()
        },
    );
    assert!(undo_available(&change, Some(&cfg), "ch1"));
    // Another save moved the revision on: no undo.
    cfg.revision = 42;
    assert!(!undo_available(&change, Some(&cfg), "ch1"));
    cfg.revision = 41;
    assert!(!undo_available(&change, None, "ch1"));
    let undone = RezeroChange {
        action: "undo".into(),
        ..change
    };
    assert!(!undo_available(&undone, Some(&cfg), "ch1"));
}

#[test]
fn rezero_waits_for_unsaved_changes_and_captures() {
    assert!(
        rezero_blocked(true, false, true)
            .unwrap()
            .contains("unsaved")
    );
    assert!(rezero_blocked(false, true, true).is_some());
    assert!(rezero_blocked(false, false, false).is_some());
    assert_eq!(rezero_blocked(false, false, true), None);
}

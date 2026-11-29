use super::*;
#[test]
fn capture_temperature_survives_save_and_raw_is_not_double_corrected() {
    let mut cfg = CalibrationFile::default();
    cfg.thermal.insert(
        "KG1000".into(),
        ThermalCalibration {
            reference_c: 20.,
            raw_per_c: 0.2,
            points: vec![],
        },
    );
    let corrected = thermal_raw(&cfg, "ch1", 12., Some(30.)).unwrap();
    assert_eq!(corrected, 10.);
    assert_eq!(thermal_raw(&cfg, "ch1", 12., None), None);
    assert!(thermal_correction_enabled(&cfg, "ch1"));
    record_temperature_capture(&mut cfg, "KG1000", 0., corrected, Some(30.));
    let saved: CalibrationFile =
        serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(saved.temperature_captures["KG1000"][0].raw, 12.);
    assert_eq!(
        saved.temperature_captures["KG1000"][0].temperature_c,
        Some(30.)
    );
    assert_eq!(saved.thermal["KG1000"].raw_per_c, 0.2);
}

#[test]
fn without_a_thermal_correction_temperature_is_not_needed() {
    let cfg = CalibrationFile::default();
    assert!(!thermal_correction_enabled(&cfg, "ch1"));
    assert_eq!(thermal_raw(&cfg, "ch1", 12., None), Some(12.));
    let mut zero = CalibrationFile::default();
    zero.thermal.insert(
        "KG1000".into(),
        ThermalCalibration {
            reference_c: 20.,
            raw_per_c: 0.0,
            points: vec![],
        },
    );
    assert!(!thermal_correction_enabled(&zero, "ch1"));
    assert_eq!(thermal_raw(&zero, "ch1", 12., None), Some(12.));
}

use super::*;

fn sample(source_ms: i64, received_ms: i64, value: Option<f32>) -> LatestTelemetrySample {
    LatestTelemetrySample {
        timestamp_ms: source_ms,
        received_timestamp_ms: received_ms,
        live_received_mono_ms: None,
        data_type: intern_telemetry_text("DAQ_ADC_TEMPERATURE"),
        sender_id: intern_telemetry_text("DAQ"),
        values: Arc::from(vec![value]),
        over_range: 0,
        over_range_low: 0,
    }
}

#[test]
fn source_clock_skew_does_not_blank_fresh_temperature() {
    let row = sample(10100, 10000, Some(29.5));
    for now in [10000, 10001, 10099, 10100, 12000] {
        assert_eq!(fresh_calibration_sample(&row, now), Some(29.5));
    }
    assert_eq!(fresh_calibration_sample(&row, 12001), None);
}

#[test]
fn stale_receipt_cannot_be_refreshed_by_a_future_source_timestamp() {
    let row = sample(90000, 10000, Some(29.5));
    assert_eq!(fresh_calibration_sample(&row, 12001), None);
    assert_eq!(fresh_calibration_sample(&row, 9999), None);
}

#[test]
fn missing_and_nonfinite_values_are_not_calibration_samples() {
    for value in [None, Some(f32::NAN), Some(f32::INFINITY)] {
        assert_eq!(
            fresh_calibration_sample(&sample(10000, 10000, value), 10000),
            None
        );
    }
}

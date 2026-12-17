use super::{
    CalibrationFile, CalibrationPoint, ChannelLinear, GenericCalibrationChannel, eval_fit_key,
    local_refit_channel, mapped_raw, set_zero_raw_by_key,
};
use std::collections::BTreeMap;

#[test]
fn zero_raw_offsets_linear_calibrated_value() {
    let mut channels = BTreeMap::new();
    channels.insert(
        "LOADCELL".to_string(),
        GenericCalibrationChannel {
            linear: ChannelLinear {
                m: Some(2.0),
                b: Some(1.0),
            },
            zero_raw: Some(3.0),
            ..Default::default()
        },
    );
    let cfg = CalibrationFile {
        channels,
        ..Default::default()
    };

    assert_eq!(eval_fit_key(&cfg, "LOADCELL", 3.0), Some(0.0));
    assert_eq!(eval_fit_key(&cfg, "LOADCELL", 4.5), Some(3.0));
}

#[test]
fn changing_zero_raw_shifts_existing_points_by_same_delta() {
    let mut channels = BTreeMap::new();
    channels.insert(
        "LOADCELL".to_string(),
        GenericCalibrationChannel {
            zero_raw: Some(10.0),
            points: vec![
                CalibrationPoint {
                    expected: 5.0,
                    raw: 15.0,
                    ..Default::default()
                },
                CalibrationPoint {
                    expected: 10.0,
                    raw: 20.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let mut cfg = CalibrationFile {
        channels,
        ..Default::default()
    };

    set_zero_raw_by_key(&mut cfg, "LOADCELL", 13.5, true);

    let channel = cfg.channels.get("LOADCELL").expect("channel should exist");
    assert_eq!(channel.zero_raw, Some(13.5));
    // Stored as captured, against the old zero; used moved with the zero.
    assert_eq!(channel.points[0].raw, 15.0);
    assert_eq!(channel.points[0].zero_raw_ref, Some(10.0));
    assert_eq!(mapped_raw(channel, &channel.points[0]), 18.5);
    assert_eq!(mapped_raw(channel, &channel.points[1]), 23.5);
}

#[test]
fn local_linear_refit_supports_negative_point_values() {
    let mut channels = BTreeMap::new();
    channels.insert(
        "LOADCELL".to_string(),
        GenericCalibrationChannel {
            points: vec![
                CalibrationPoint {
                    expected: -10.0,
                    raw: 1.0,
                    ..Default::default()
                },
                CalibrationPoint {
                    expected: 10.0,
                    raw: 3.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let mut cfg = CalibrationFile {
        channels,
        ..Default::default()
    };

    local_refit_channel(&mut cfg, "LOADCELL", "linear").expect("linear fit should succeed");

    let channel = cfg.channels.get("LOADCELL").expect("channel should exist");
    assert_eq!(channel.linear.m, Some(10.0));
    assert_eq!(channel.linear.b, Some(-20.0));
}

#[test]
fn changing_zero_raw_without_preserving_regression_keeps_existing_points() {
    let mut channels = BTreeMap::new();
    channels.insert(
        "LOADCELL".to_string(),
        GenericCalibrationChannel {
            zero_raw: Some(10.0),
            points: vec![CalibrationPoint {
                expected: 5.0,
                raw: 15.0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut cfg = CalibrationFile {
        channels,
        ..Default::default()
    };

    set_zero_raw_by_key(&mut cfg, "LOADCELL", 13.5, false);

    let channel = cfg.channels.get("LOADCELL").expect("channel should exist");
    assert_eq!(channel.zero_raw, Some(13.5));
    assert_eq!(channel.points[0].raw, 15.0);
    assert_eq!(mapped_raw(channel, &channel.points[0]), 15.0);
}

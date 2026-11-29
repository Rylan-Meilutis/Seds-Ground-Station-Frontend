use super::*;
#[test]
fn gaps_are_broken_and_capture_has_fixed_time_axis() {
    let samples = vec![
        super::super::dashboard_history::Sample {
            time: 10_000,
            value: -5.,
            segment: 0,
        },
        super::super::dashboard_history::Sample {
            time: 10_001,
            value: 100.,
            segment: 0,
        },
        super::super::dashboard_history::Sample {
            time: 30_000,
            value: 0.,
            segment: 0,
        },
    ];
    let path = trend_path(&samples, Some((10_000, 40_000)));
    assert_eq!(path.matches('M').count(), 2);
    assert!(path.contains("M0.00,"));
    assert!(path.contains("M173.33,"));
}
#[test]
fn short_missing_channel_gap_starts_new_subpath() {
    let samples = vec![
        super::super::dashboard_history::Sample {
            time: 1000,
            value: 1.,
            segment: 1,
        },
        super::super::dashboard_history::Sample {
            time: 1001,
            value: 2.,
            segment: 1,
        },
        super::super::dashboard_history::Sample {
            time: 1003,
            value: 3.,
            segment: 2,
        },
        super::super::dashboard_history::Sample {
            time: 1004,
            value: 4.,
            segment: 2,
        },
    ];
    let path = trend_path(&samples, None);
    assert_eq!(path.matches('M').count(), 2);
    assert_eq!(path.matches('L').count(), 2);
}

use super::*;
#[test]
fn held_model_samples_ignore_wall_progress_and_missing_wall_sync() {
    let minus = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: None,
        duration_ms: Some(9167),
    };
    assert_eq!(
        launch_clock_tminus_remaining_ms(&minus, 1_792_000_000_000),
        Some(9167)
    );
    assert_eq!(
        launch_clock_tminus_remaining_ms(&minus, 1_792_100_000_000),
        Some(9167)
    );
    let plus = LaunchClockMsg {
        kind: LaunchClockKind::TPlus,
        anchor_timestamp_ms: None,
        duration_ms: Some(2500),
    };
    assert_eq!(
        launch_clock_tplus_elapsed_ms(&plus, Some(1_792_000_000_000), Some(10)),
        Some(2500)
    );
    assert_eq!(
        launch_clock_tplus_elapsed_ms(&plus, Some(1_792_100_000_000), None),
        Some(2500)
    );
    assert_eq!(launch_clock_tplus_elapsed_ms(&plus, None, None), Some(2500));
}
#[test]
fn ordinary_anchored_clock_and_fallback_are_unchanged() {
    let plus = LaunchClockMsg {
        kind: LaunchClockKind::TPlus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: None,
    };
    assert_eq!(
        launch_clock_tplus_elapsed_ms(&plus, Some(105_000), None),
        Some(5000)
    );
    assert_eq!(launch_clock_tplus_elapsed_ms(&plus, None, None), None);
    let missing = LaunchClockMsg {
        anchor_timestamp_ms: None,
        ..plus
    };
    assert_eq!(
        launch_clock_tplus_elapsed_ms(&missing, Some(105_000), Some(101_000)),
        Some(4000)
    );
}

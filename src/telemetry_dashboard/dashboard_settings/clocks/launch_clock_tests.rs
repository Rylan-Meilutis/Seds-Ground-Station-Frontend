use super::{
    LaunchClockKind, LaunchClockMsg, launch_clock_tminus_remaining_ms, monotonic_tminus_display_ms,
    reset_tminus_display_latch,
};
use std::sync::Mutex;

static MONOTONIC_TMINUS_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn header_value_keeps_hundredths_and_extends_past_an_hour() {
    use super::format_launch_clock_delta as f;
    assert_eq!(f(9_167), "00:09.17");
    assert_eq!(f(-50), "00:00.00");
    assert_eq!(f(3_599_996), "1:00:00.00");
    assert_eq!(f(6_000_000), "1:40:00.00");
    assert_eq!(f(93_784_000), "1:02:03:04.00");
    assert_eq!(f(i64::MAX), "106751991167:07:12:55.81");
}

#[test]
fn tminus_holds_duration_until_backend_anchor_arrives() {
    let clock = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: None,
        duration_ms: Some(10_000),
    };

    assert_eq!(
        launch_clock_tminus_remaining_ms(&clock, 123_000),
        Some(10_000)
    );
}

#[test]
fn tminus_counts_down_from_backend_start_anchor() {
    let clock = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: Some(10_000),
    };

    assert_eq!(
        launch_clock_tminus_remaining_ms(&clock, 100_000),
        Some(10_000)
    );
    assert_eq!(
        launch_clock_tminus_remaining_ms(&clock, 104_250),
        Some(5_750)
    );
}

#[test]
fn tminus_clamps_at_zero_until_tplus_arrives() {
    let clock = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: Some(10_000),
    };

    assert_eq!(launch_clock_tminus_remaining_ms(&clock, 115_000), Some(0));
}

#[test]
fn tminus_display_never_increases_after_backend_reset() {
    let _guard = MONOTONIC_TMINUS_TEST_LOCK.lock().unwrap();
    reset_tminus_display_latch();
    let original = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: Some(10_000),
    };
    let restarted = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(111_000),
        duration_ms: Some(10_000),
    };

    assert_eq!(
        monotonic_tminus_display_ms(&original, Some(110_500)),
        Some(0)
    );
    assert_eq!(
        monotonic_tminus_display_ms(&restarted, Some(111_000)),
        Some(0)
    );
    reset_tminus_display_latch();
}

#[test]
fn tminus_display_snaps_final_milliseconds_to_zero() {
    let _guard = MONOTONIC_TMINUS_TEST_LOCK.lock().unwrap();
    reset_tminus_display_latch();
    let clock = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: Some(10_000),
    };

    assert_eq!(monotonic_tminus_display_ms(&clock, Some(109_989)), Some(0));
    reset_tminus_display_latch();
}

#[test]
fn tminus_display_latches_zero_if_backend_restarts_after_final_tick_window() {
    let _guard = MONOTONIC_TMINUS_TEST_LOCK.lock().unwrap();
    reset_tminus_display_latch();
    let original = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: Some(10_000),
    };
    let restarted = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(110_050),
        duration_ms: Some(10_000),
    };

    assert_eq!(
        monotonic_tminus_display_ms(&original, Some(109_900)),
        Some(100)
    );
    assert_eq!(
        monotonic_tminus_display_ms(&restarted, Some(110_050)),
        Some(0)
    );
    reset_tminus_display_latch();
}

#[test]
fn tminus_display_can_reset_after_reconnect_or_idle_snapshot() {
    let _guard = MONOTONIC_TMINUS_TEST_LOCK.lock().unwrap();
    reset_tminus_display_latch();
    let expired = LaunchClockMsg {
        kind: LaunchClockKind::TMinus,
        anchor_timestamp_ms: Some(100_000),
        duration_ms: Some(10_000),
    };
    let reset = LaunchClockMsg {
        kind: LaunchClockKind::Idle,
        anchor_timestamp_ms: None,
        duration_ms: Some(10_000),
    };

    assert_eq!(
        monotonic_tminus_display_ms(&expired, Some(110_500)),
        Some(0)
    );
    reset_tminus_display_latch();
    assert_eq!(
        monotonic_tminus_display_ms(&reset, Some(111_000)),
        Some(10_000)
    );
    reset_tminus_display_latch();
}

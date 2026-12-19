use super::*;
use serde_json::json;

/// The station's contract example (GroundStation26
/// backend/tests/contract-fixtures/sim/progress.json), invented values.
fn example() -> Value {
    crate::backend_contract::fixture("sim/progress")
}

#[test]
fn the_station_snapshot_is_read_as_sent() {
    let s = parse(&example()).unwrap();
    assert_eq!(s.seq, 42);
    assert_eq!(s.revisions.runs, 7);
    assert_eq!(s.revisions.recordings, 3);
    assert_eq!(s.tasks.len(), 2);
    let run = &s.tasks[1];
    assert!(run.active() && run.cancellable);
    assert_eq!(parts_text(run).as_deref(), Some("23 of 50 flights"));
    assert_eq!(percent_text(run).as_deref(), Some("33 %"));
    let refine = &s.tasks[0];
    assert!(!refine.active());
    assert_eq!(
        outcome_text(refine).as_deref(),
        Some("Failed: The recording has no barometer altitude to fit.")
    );
    assert_eq!(s.active().len(), 1);
    // Anything else is no snapshot.
    assert!(parse(&json!({"tasks": []})).is_none());
    assert!(parse(&json!({"format": "gs26.sim_progress"})).is_none());
}

#[test]
fn durations_read_as_time_not_milliseconds() {
    assert_eq!(duration_text(1.6), "1.6 s");
    assert_eq!(duration_text(42.2), "42 s");
    assert_eq!(duration_text(86.0), "1 min 26 s");
    assert_eq!(duration_text(120.0), "2 min");
    assert_eq!(duration_text(3900.0), "1 h 5 min");
    assert_eq!(duration_text(f64::NAN), "0 s");
}

#[test]
fn elapsed_and_time_left_use_the_station_clock() {
    let s = parse(&example()).unwrap();
    let run = &s.tasks[1];
    // 2 s after the station's last update: 6.1 s elapsed, the estimate 2 s shorter.
    let now = 1767225606100;
    assert!((elapsed_s(run, now) - 6.1).abs() < 1e-9);
    assert!((left_s(run, now).unwrap() - 6.3).abs() < 1e-9);
    assert_eq!(
        detail_line(run, now),
        "Landing dispersion · 23 of 50 flights · 33 % · 6.1 s elapsed · about 6.3 s left"
    );
    // An ended task keeps its own duration whatever the clock says now.
    let refine = &s.tasks[0];
    assert!((elapsed_s(refine, now) - 10.0).abs() < 1e-9);
    assert_eq!(detail_line(refine, now), "Failed · 10 s elapsed");
    // A device clock far off does not make the time negative.
    assert_eq!(elapsed_s(run, 0), 4.1);
}

#[test]
fn the_header_names_one_or_many_running_simulations() {
    let s = parse(&example()).unwrap();
    assert_eq!(
        indicator_text(&s.active()).as_deref(),
        Some("Simulation 33 %")
    );
    let mut two = s.tasks[1].clone();
    two.id = "ff:t-2".into();
    two.state = "queued".into();
    assert_eq!(
        indicator_text(&[&two]).as_deref(),
        Some("Simulation queued")
    );
    assert_eq!(
        indicator_text(&[&s.tasks[1], &two]).as_deref(),
        Some("2 simulations")
    );
    assert_eq!(indicator_text(&[]), None, "nothing running: no indicator");
}

#[test]
fn ids_go_into_the_cancel_path_unchanged_or_not_at_all() {
    assert_eq!(encode("run:sim-1-0a1b2c3d"), "run:sim-1-0a1b2c3d");
    assert_eq!(encode("ff:t-1/../x"), "ff:t-1..x");
}

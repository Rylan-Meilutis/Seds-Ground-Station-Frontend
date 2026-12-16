use super::*;
use serde_json::json;

#[test]
fn empty_nested_reviews_have_one_empty_state_without_a_provisional_result() {
    for (motor, flight) in [(true, true), (true, false), (false, true)] {
        let mut example = live("normal", false, motor, flight, false);
        example.motor = motor.then(|| serde_json::from_value(json!({"report":{}})).unwrap());
        example.flight = flight.then(|| serde_json::from_value(json!({})).unwrap());
        let page = render_live(example);
        assert_eq!(page.matches("No measurements recorded.").count(), 1);
        for absent in [
            "PROVISIONAL",
            "data-burn-status",
            "data-review-metrics",
            "data-review-chart",
            "0 m/s",
            "0 N·s",
        ] {
            assert!(!page.contains(absent), "{absent}");
        }
    }
}

#[test]
fn sparse_review_keeps_single_values_without_inventing_a_reading() {
    let f = FlightSummary {
        max_velocity: Some(Point {
            value: Some(0.0),
            ..Default::default()
        }),
        notes: vec!["Synthetic review note.".into()],
        ..Default::default()
    };
    let mut sample = live("normal", false, false, true, false);
    sample.flight = Some(f);
    let page = render_live(sample);
    assert!(page.contains("Max velocity") && page.contains("0 m/s"));
    assert!(page.contains("Synthetic review note."));
    assert!(!page.contains("Max acceleration") && !page.contains("Mach"));
    assert!(!page.contains("—") && !page.contains("not seen"));
}

#[test]
fn missing_and_null_nested_fields_stay_absent_and_explicit_zero_survives() {
    let review = |fields| {
        let mut sample = live("normal", false, false, true, false);
        sample.flight = Some(serde_json::from_value(fields).unwrap());
        render_live(sample)
    };
    let partial = review(json!({
        "t0_ms": 0,
        "apogee": {"source":"Sample sensor"},
        "altitude_maxima": [{"source":"Empty sample","value":null}],
        "max_velocity": {},
        "max_acceleration": {"value":null,"t_ms":null},
        "landing":{"lat":null,"lon":2.0},
        "drogue":{"altitude_m":3.0}
    }));
    for absent in [
        ">Apogee</dt>",
        "Time from T-0",
        "Max Empty sample",
        ">Max velocity</dt>",
        "Max acceleration",
        "Landing (GPS)",
    ] {
        assert!(!partial.contains(absent), "{absent}");
    }
    assert!(partial.contains("3 m"));
    let supplied = review(json!({
        "t0_ms":0,
        "apogee":{"value":0.0,"t_ms":0},
        "landing":{"lat":0.0,"lon":0.0}
    }));
    for present in [">Apogee</dt>", ">0 m</dd>", ">+0.0 s</dd>", "Landing (GPS)"] {
        assert!(supplied.contains(present), "{present}");
    }
}

fn motor(simulated: bool) -> MotorView {
    serde_json::from_value(json!({
        "report_origin": "saved", "simulated": simulated, "ignition_ms": 1000, "window_from_ms": -4000, "window_to_ms": 18000,
        "report": {
            "id": "launch.x", "capture_label": "Test fire", "status": "final", "simulated": simulated, "mode": "test_fire",
            "total_impulse_ns": 9192.0, "burn_time_s": 5.65, "peak_thrust_n": 3295.0, "average_thrust_n": 1627.0, "impulse_sigma_ns": 900.0,
            "curve": [[0.0, 0.0], [0.8, 3295.0], [5.0, 400.0], [7.5, 0.0]], "isp_s": 140.0, "fill_at_ignition_kg": 5.65,
            "propellant_consumed_kg": 6.65, "oxidizer_kg": 5.65, "fuel_kg": 1.0, "of_ratio": 5.65, "tank_psi_at_ignition": 650.0, "tank_psi_end": 120.0,
            "burn_end_s": 5.9, "chamber": {"valid": true, "peak_psi": 412.0, "mean_psi": 300.0},
            "coverage": {"daq_sd": true, "gs_telemetry": true, "daq_rows": 9000, "gs_rows": 900},
            "quality_flags": [{"code": "drop_back", "severity": "info", "message": "Rocket dropped back at 5.4 s"}]
        },
        "series": {"kg1000_kg": [[-1.0, 0.0], [1.0, 300.0]], "kg50_kg": [[-1.0, 40.0], [1.0, -38.0]], "chamber_psi": [[0.0, 0.0], [1.0, 400.0]], "tank_psi": [[0.0, 650.0], [6.0, 120.0]], "sources": {"kg1000": "daq_sd"}},
        "predicted": {"model": "apogee_planner", "label": "Apogee planner motor for plan p1", "total_impulse_ns": 9000.0, "impulse_sigma_ns": 700.0, "curve": [[0.0, 0.0], [1.0, 3000.0], [6.0, 0.0]]}
    }))
    .unwrap()
}

fn flight(simulated: bool) -> FlightSummary {
    serde_json::from_value(json!({
        "simulated": simulated, "data_label": if simulated { "SIMULATED flight: replay" } else { "FC telemetry" },
        "launch_accepted_ms": 7000, "t0_ms": 10000, "liftoff_ms": 10300,
        "apogee": {"t_ms": 34700, "value": 2442.4, "source": "FC Kalman altitude (estimator)"},
        "altitude_maxima": [{"t_ms": 34700, "value": 2442.4, "source": "FC Kalman altitude"}, {"t_ms": 34800, "value": 2450.0, "source": "GPS altitude above the pad"}],
        "time_to_apogee_s": 24.4, "time_to_apogee_from": "liftoff",
        "drogue": {"t_ms": 35700, "altitude_m": 2430.0, "altitude_source": "FC reported", "evidence": "FC phase Descent", "dry_run": simulated},
        "main": {"t_ms": 121200, "altitude_m": 300.0, "altitude_source": "station notice", "evidence": "station notice"},
        "landed_ms": 173200, "landed_source": "FC flight state Landed", "flight_time_s": 162.9,
        "max_velocity": {"t_ms": 14300, "value": 200.0, "source": "FC Kalman velocity"}, "max_mach": 0.59,
        "max_acceleration": {"t_ms": 11000, "value": 60.0, "source": "Raw accelerometer"}, "max_acceleration_g": 6.12,
        "descent_rate_drogue_mps": 25.0, "descent_rate_main_mps": 6.0,
        "landing": {"lat": 43.01, "lon": -78.8, "source": "GPS"}, "landing_distance_m": 1112.0, "landing_bearing_deg": 0.0,
        "events": [{"name": "Apogee (max altitude)", "t_ms": 34700, "t_plus_s": 24.7, "t_launch_s": 27.7, "altitude_m": 2442.4, "source": "FC Kalman"},
                   {"name": "Drogue deploy", "t_ms": 35700, "t_plus_s": 25.7, "t_launch_s": 28.7, "altitude_m": 2430.0, "source": "FC phase Descent"}],
        "altitude_curve": [[0.0, 0.0], [24.7, 2442.4], [163.2, 0.0]], "altitude_source": "FC Kalman altitude", "curve_zero_ms": 10000,
        "velocity_curve": [[0.0, 0.0], [4.3, 200.0]], "velocity_source": "FC Kalman velocity"
    }))
    .unwrap()
}

/// A live review as the station sends it: `simulated` is a simulated data
/// source, `igt` the replayed flight; the station's flags, notice and mode
/// label (GroundStation26 `flight_review/labels.rs`).
fn live(mode: &str, igt: bool, show_motor: bool, show_flight: bool, simulated: bool) -> LiveReview {
    let notice = if simulated {
        Some("Simulated data source (firmware sim): every value here is SIMULATED.".to_owned())
    } else if igt {
        Some("Replayed flight: the motor section is the stand's real burn; the flight summary is the FC's SIMULATED replay of recorded flight data.".to_owned())
    } else {
        None
    };
    LiveReview {
        mode: mode.into(),
        mode_label: format!("{mode} (station label)"),
        igt_active: igt,
        simulated: simulated || igt,
        motor_simulated: simulated,
        flight_simulated: simulated || igt,
        simulated_notice: notice,
        show_motor,
        show_flight,
        capture: Some(LiveCapture {
            label: "Launch".into(),
            kind: "launch".into(),
            open: true,
            window_start_ms: 0,
        }),
        motor: show_motor.then(|| motor(simulated)),
        flight: show_flight.then(|| flight(simulated || igt)),
        ..LiveReview::default()
    }
}

fn render_live(l: LiveReview) -> String {
    let mut dom = VirtualDom::new_with_props(
        |l: LiveReview| rsx! { LiveReviewView { theme: ThemeConfig::default(), live: Some(Ok(l)) } },
        l,
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn rows_format_the_motor_and_flight_values() {
    let page = render_live(live("normal", false, true, true, false));
    for label in [
        "Total impulse",
        "Oxidizer to fuel ratio",
        "Peak chamber pressure",
        "Final tank pressure",
        "Prediction uncertainty",
        "Time to apogee",
        "Drogue deploy",
        "Mach",
        "Drogue descent rate",
        "Main descent rate",
        "Landing (GPS)",
    ] {
        assert!(page.contains(label), "{label}");
    }
    for value in [
        "9192 ± 900 N·s",
        "5.65",
        "412 psi",
        "300 psi",
        "650 psi",
        "120 psi",
        "9000 N·s",
        "700 N·s",
        "+2.1 %",
        "2442 m",
        "FC Kalman altitude (estimator)",
        "+24.7 s",
        "+27.7 s",
        "24.4 s",
        "liftoff",
        "2430 m",
        "+25.7 s",
        "200 m/s",
        "0.59",
        "25.0 m/s",
        "6.0 m/s",
        "1112 m",
    ] {
        assert!(page.contains(value), "{value}");
    }
    assert!(!page.contains("Peak tank pressure") && !page.contains("650 psi /"));
    let mut live_without_report = live("normal", false, true, false, false);
    live_without_report.motor = Some(MotorView {
        reason: Some("No saved review.".into()),
        ..Default::default()
    });
    assert!(render_live(live_without_report).contains("No saved review."));
    assert_eq!(
        export_path("event.launch.a b.db", "motor_export", Some((1, 2))),
        "/api/flight_review/recording/event.launch.a%20b.db/motor_export?from_ms=1&to_ms=2"
    );
    assert_eq!(
        parse_utc_input("2026-11-16T18:30:05"),
        Some(1_794_853_805_000)
    );
    assert_eq!(
        parse_utc_input(&utc_input(1_794_853_805_000)),
        Some(1_794_853_805_000),
        "{}",
        utc_input(1_794_853_805_000)
    );
    assert!(parse_utc_input("yesterday").is_none());
}

#[test]
fn explicit_non_burn_shows_one_status_and_hides_measurements() {
    let mut sample = live("normal", false, true, false, false);
    let report = sample.motor.as_mut().unwrap().report.as_mut().unwrap();
    report.summary.burn_detected = Some(false);
    let page = render_live(sample);
    assert_eq!(page.matches("No burn detected").count(), 1);
    assert!(!page.contains("Total impulse") && !page.contains("data-review-chart"));
}

#[test]
fn sections_render_per_mode() {
    // Test fire: the motor alone, real.
    let page = render_live(live("test_fire", false, true, false, false));
    assert!(
        page.contains("data-review-section=\"motor\"")
            && !page.contains("data-review-section=\"flight\""),
        "{page}"
    );
    assert!(
        !page.contains("SIMULATED")
            && page.contains("Total impulse")
            && page.contains("data-thrust") == false
    );
    assert!(
        page.contains("data-review-chart=\"Thrust\"")
            && page.contains("predicted: Apogee planner motor")
    );
    assert!(page.contains("Rocket dropped back at 5.4 s"));
    // Normal: the flight alone.
    let page = render_live(live("normal", false, false, true, false));
    assert!(
        !page.contains("data-review-section=\"motor\"")
            && page.contains("data-review-section=\"flight\"")
    );
    assert!(
        page.contains("data-review-events")
            && page.contains("Drogue deploy")
            && !page.contains("SIMULATED")
    );
    // HITL with no simulator on: both sections, real (no SIMULATED badge or
    // notice: the mode alone is not simulation).
    let page = render_live(live("hitl", false, true, true, false));
    assert!(
        page.contains("data-review-section=\"motor\"")
            && page.contains("data-review-section=\"flight\"")
    );
    assert!(
        !page.contains("SIMULATED")
            && !page.contains("data-review-simulated")
            && !page.contains("data-review-notice"),
        "{page}"
    );
    assert!(
        page.contains("hitl (station label)"),
        "the station's mode label"
    );
    assert!(page.contains("data-review-layout=\"single\""));
    // A simulated source (here simulated firmware): the station's notice and
    // both sections SIMULATED, in HITL as in any mode.
    let page = render_live(live("hitl", false, true, true, true));
    assert!(
        page.contains("Simulated data source (firmware sim): every value here is SIMULATED.")
            && page.contains("Simulated data source: not a measurement of the motor.")
    );
    assert_eq!(
        page.matches("data-review-simulated").count(),
        3,
        "header, motor, flight"
    );
    // Integrated ground test: the real stand beside the simulated flight.
    let page = render_live(live("integrated_ground_test", true, true, true, false));
    assert!(page.contains("data-review-layout=\"two-body\""), "{page}");
    assert!(
        page.contains("Stand: motor burn (real)")
            && page.contains("Rocket: SIMULATED replayed flight")
    );
    assert!(
        !page.contains("not a measurement of the motor"),
        "the stand's motor is real"
    );
    assert!(page.contains("Replayed flight: the motor section is the stand"));
    assert!(page.contains("DRY-RUN: not fired"));
    // Nothing open yet.
    let page = render_live(LiveReview {
        mode: "normal".into(),
        show_flight: true,
        ..LiveReview::default()
    });
    assert!(page.contains("No launch capture open"));
}

#[test]
fn recording_review_renders_sections_and_exports() {
    let review = RecordingReview {
        id: "event.launch.x.db".into(),
        source_kind: "capture".into(),
        label: "Test fire".into(),
        mode: Some("test_fire".into()),
        mode_label: "Test fire".into(),
        motor: Some(motor(false)),
        ..RecordingReview::default()
    };
    let mut dom = VirtualDom::new_with_props(
        |r: RecordingReview| rsx! { RecordingReviewView { theme: ThemeConfig::default(), review: Some(Ok(r)), on_close: None } },
        review,
    );
    dom.rebuild_in_place();
    let page = dioxus::ssr::render(&dom);
    assert!(
        page.contains("data-review-export=\"event.launch.x.db\""),
        "{page}"
    );
    assert!(
        page.contains("Export motor data (.zip)") && !page.contains("Export flight summary (.zip)")
    );
    assert!(page.contains("Test fire · Capture"));
}

/// Writes the rendered sections per mode (and any backend sample reviews
/// in `GS_REVIEW_SAMPLE_DIR`) as HTML pages to `GS_REVIEW_SNAPSHOT_DIR`,
/// for screenshots: `cargo test --bin groundstation_frontend write_review_snapshots -- --ignored`.
#[test]
#[ignore]
fn write_review_snapshots() {
    let Some(dir) = std::env::var_os("GS_REVIEW_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let theme = ThemeConfig::default();
    let page = |body: String| {
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><style>{}</style></head><body style=\"margin:0;padding:12px;font-family:sans-serif;background:{};color:{};\">{body}</body></html>",
            include_str!("../../../design_system.css"),
            theme.app_background,
            theme.text_primary
        )
    };
    for (name, l) in [
        (
            "live-test-fire",
            live("test_fire", false, true, false, false),
        ),
        ("live-normal", live("normal", false, false, true, false)),
        ("live-hitl", live("hitl", false, true, true, false)),
        (
            "live-hitl-firmware-sim",
            live("hitl", false, true, true, true),
        ),
        (
            "live-igt",
            live("integrated_ground_test", true, true, true, false),
        ),
    ] {
        std::fs::write(dir.join(format!("{name}.html")), page(render_live(l))).unwrap();
    }
    let samples = std::env::var_os("GS_REVIEW_SAMPLE_DIR").map(std::path::PathBuf::from);
    for name in ["review-test-fire", "review-flight"] {
        let Some(text) = samples
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join(format!("{name}.json"))).ok())
        else {
            continue;
        };
        let review: RecordingReview = serde_json::from_str(&text).unwrap();
        let mut dom = VirtualDom::new_with_props(
            |r: RecordingReview| rsx! { RecordingReviewView { theme: ThemeConfig::default(), review: Some(Ok(r)), on_close: None } },
            review,
        );
        dom.rebuild_in_place();
        std::fs::write(
            dir.join(format!("{name}.html")),
            page(dioxus::ssr::render(&dom)),
        )
        .unwrap();
    }
}

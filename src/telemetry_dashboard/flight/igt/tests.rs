use super::*;
use crate::telemetry_dashboard::mode_profile::test_support::{served, snapshot};
use serde_json::json;

fn status(value: Value) -> IgtStatus {
    serde_json::from_value(value).unwrap()
}

#[test]
fn mode_label_and_ticket_only_commands() {
    assert!(ticket_only("IgtEnter") && ticket_only("IgtLivePyro"));
    assert!(!ticket_only("IgtDryRun") && !ticket_only("IgtExit"));
    assert_eq!(prepare_action("IgtEnter"), Some("enter"));
    assert_eq!(prepare_action("IgtLivePyro"), Some("live_pyro"));
    assert_eq!(prepare_action("IgtExit"), None);
    let mode = snapshot("integrated_ground_test");
    assert_eq!(
        super::super::station_mode::description(&mode, false),
        "Operating mode: Integrated ground test"
    );
}

#[test]
fn igt_status_decodes_every_contract_field() {
    let s = status(json!({
        "supported": true, "fc_mode": "fault", "live_pyro": false, "gps_simulated": true,
        "drogue_dry_run": true, "main_dry_run": false, "reason": 3,
        "reason_text": "IGT IMU0.CSV:1 bad header", "station_mode_igt": true, "updated_ms": 1234
    }));
    assert!(s.supported && s.fault() && s.gps_simulated && s.drogue_dry_run && !s.main_dry_run);
    assert_eq!((s.reason, s.updated_ms), (3, Some(1234)));
    // Before the FC's first report the station sends updated_ms: null.
    let before = status(
        json!({"supported": false, "fc_mode": "off", "live_pyro": false, "gps_simulated": false,
        "drogue_dry_run": false, "main_dry_run": false, "reason": 0, "reason_text": "none",
        "station_mode_igt": true, "updated_ms": null}),
    );
    assert_eq!(before.updated_ms, None);
    assert!(
        banner(true, Some(&before)).unwrap().fault.is_none(),
        "no report is not a flight image"
    );
    assert_eq!(
        s.reason_words().as_deref(),
        Some("IGT IMU0.CSV:1 bad header")
    );
    // Missing fields default; an unknown future field is ignored.
    let sparse = status(json!({"fc_mode": "ready", "future": 1}));
    assert!(
        !sparse.supported && !sparse.ready(),
        "ready needs the support bit"
    );
    assert_eq!(
        status(json!({"reason": 8})).reason_words().as_deref(),
        Some("vehicle not stationary at Launch")
    );
}

#[test]
fn igt_status_websocket_frame_decodes_like_fc_estimator() {
    let frame: super::super::WsInMsg = serde_json::from_value(json!({
        "ty": "IgtStatus",
        "data": {"supported": true, "fc_mode": "sim", "live_pyro": true, "gps_simulated": true,
                 "drogue_dry_run": false, "main_dry_run": false, "reason": 0, "reason_text": "",
                 "station_mode_igt": true, "updated_ms": 99}
    }))
    .unwrap();
    let super::super::WsInMsg::IgtStatus(s) = frame else {
        panic!("not IgtStatus")
    };
    assert!(s.replaying_or_done() && s.live_pyro);
    assert!(super::super::incoming_epoch::mode_family("IgtStatus"));
}

#[test]
fn banner_only_in_igt_and_says_dry_run_live_and_fault() {
    let igt = snapshot("integrated_ground_test");
    let fire = snapshot("test_fire");
    let ready = status(
        json!({"supported": true, "fc_mode": "ready", "station_mode_igt": true, "updated_ms": 1}),
    );
    assert!(active(&igt, None));
    assert!(
        !active(&fire, Some(&ready)),
        "the station mode wins over a stale status"
    );
    assert!(
        active(&Value::Null, Some(&ready)),
        "no mode read yet: the status says IGT"
    );
    assert!(!active(&Value::Null, None));
    assert_eq!(banner(false, Some(&ready)), None);

    let b = banner(true, Some(&ready)).unwrap();
    assert_eq!(b.title, "INTEGRATED GROUND TEST — SIMULATED FLIGHT DATA");
    assert_eq!(
        (b.fc.as_str(), b.pyro, b.gps),
        ("FC IGT: Ready", Pyro::DryRun, "GPS: real")
    );
    assert!(b.pyro_text.contains("DRY-RUN") && b.fault.is_none());

    let live = status(
        json!({"supported": true, "fc_mode": "sim", "live_pyro": true, "gps_simulated": true,
        "drogue_dry_run": false, "updated_ms": 2}),
    );
    let b = banner(true, Some(&live)).unwrap();
    assert_eq!((b.pyro, b.gps), (Pyro::Live, "GPS: simulated"));
    assert!(b.pyro_text.starts_with("LIVE PYRO") && b.fc.contains("SIM"));

    let fault = status(json!({"supported": true, "fc_mode": "fault", "reason": 2,
        "reason_text": "IGT BARO0.CSV missing", "updated_ms": 3}));
    assert_eq!(
        banner(true, Some(&fault)).unwrap().fault.as_deref(),
        Some("FC IGT fault: IGT BARO0.CSV missing")
    );
    let coded =
        status(json!({"supported": true, "fc_mode": "fault", "reason": 6, "updated_ms": 3}));
    assert!(
        banner(true, Some(&coded))
            .unwrap()
            .fault
            .unwrap()
            .contains("value out of range")
    );
    let flight_image = status(json!({"supported": false, "fc_mode": "off", "updated_ms": 3}));
    assert!(
        banner(true, Some(&flight_image))
            .unwrap()
            .fault
            .unwrap()
            .contains("no ground-test support")
    );

    let done = status(
        json!({"supported": true, "fc_mode": "done", "reason": 12, "drogue_dry_run": true,
        "main_dry_run": true, "updated_ms": 4}),
    );
    let b = banner(true, Some(&done)).unwrap();
    assert!(b.fault.is_none());
    assert_eq!(
        b.notes,
        vec![
            "FC note: replay data ended before landing (info)".to_string(),
            "Drogue dry-run recorded (not fired)".to_string(),
            "Main dry-run recorded (not fired)".to_string(),
        ]
    );

    let unknown = banner(true, None).unwrap();
    assert_eq!((unknown.pyro, unknown.gps), (Pyro::Unknown, "GPS: unknown"));
}

#[test]
fn igt_status_decodes_the_round_two_fields() {
    let s = status(json!({
        "supported": true, "fc_mode": "off", "live_pyro": false, "gps_simulated": false,
        "drogue_dry_run": false, "main_dry_run": false, "reason": 0, "reason_text": "",
        "station_mode_igt": false, "updated_ms": 10,
        "fc_image": "ground_test", "launch_latched": true,
        "launch_latch_reason": LATCH_REASON,
        "image_notice": {"level": "warning", "text": "FC is running a ground-test image"},
        "igt_active": false, "mock_wet_dress": true, "hitl_replay": false,
        "sd_ready": false, "sd_retry_pending": true
    }));
    assert_eq!(s.fc_image, "ground_test");
    assert!(
        s.launch_latched
            && s.mock_wet_dress
            && !s.hitl_replay
            && !s.igt_active
            && s.sd_retry_pending
    );
    assert_eq!(s.launch_latch_reason.as_deref(), Some(LATCH_REASON));
    assert_eq!(
        s.image_notice,
        Some(ImageNotice {
            level: "warning".into(),
            text: "FC is running a ground-test image".into()
        })
    );
    assert_eq!(s.sd_ready, Some(false));
    // An older station: every new field defaults.
    let old = status(
        json!({"supported": true, "fc_mode": "ready", "station_mode_igt": true, "updated_ms": 1}),
    );
    assert_eq!(
        (
            old.fc_image.as_str(),
            old.launch_latched,
            old.launch_latch_reason.clone()
        ),
        ("", false, None)
    );
    assert_eq!(
        (
            old.image_notice.clone(),
            old.igt_active,
            old.mock_wet_dress,
            old.hitl_replay
        ),
        (None, false, false, false)
    );
    assert_eq!((old.sd_ready, old.sd_retry_pending), (None, false));
    // Nulls decode as absent.
    let nulls =
        status(json!({"launch_latch_reason": null, "image_notice": null, "sd_ready": null}));
    assert_eq!(
        (
            nulls.launch_latch_reason,
            nulls.image_notice,
            nulls.sd_ready
        ),
        (None, None, None)
    );
}

#[test]
fn ground_test_presentation_keys_off_igt_active() {
    let hitl = snapshot("hitl");
    let replay = status(
        json!({"supported": true, "igt_active": true, "hitl_replay": true, "updated_ms": 1}),
    );
    let plain = status(json!({"igt_active": false, "updated_ms": 1}));
    assert!(active(&hitl, Some(&replay)), "HITL with the replay on");
    assert!(!active(&hitl, Some(&plain)) && !active(&hitl, None));
    assert!(banner(active(&hitl, Some(&replay)), Some(&replay)).is_some());
    assert!(
        active(&snapshot("integrated_ground_test"), Some(&plain)),
        "the IGT mode always"
    );
    for mode in ["normal", "test_fire", "testing"] {
        assert!(
            !active(&snapshot(mode), Some(&replay)),
            "{mode}: a stale status never wins"
        );
    }
    assert!(
        active(&Value::Null, Some(&replay)),
        "no mode read yet: the status decides"
    );
    // The decision is the served profile's, not the mode id's: a mode the UI
    // does not know follows its `ground_test`, and a known id with no profile
    // shows nothing.
    let mut bench = snapshot("hitl");
    bench["effective_mode"] = json!("cold_flow_bench");
    assert!(active(&bench, Some(&replay)) && !active(&bench, Some(&plain)));
    bench["mode_profile"]["ground_test"] = json!("always");
    assert!(active(&bench, None));
    let mut igt_never = snapshot("integrated_ground_test");
    igt_never["mode_profile"]["ground_test"] = json!("never");
    assert!(!active(&igt_never, Some(&replay)));
    assert!(
        !active(
            &json!({"effective_mode": "integrated_ground_test"}),
            Some(&replay)
        ),
        "a known mode without a served profile shows nothing"
    );
    // Enter is open in HITL with the replay (the caller passes `active`).
    assert_eq!(
        enter_disabled_reason(Some(&replay), true, true, false, true),
        None
    );
    assert!(
        enter_disabled_reason(Some(&plain), true, true, false, false)
            .unwrap()
            .contains("HITL ground-test replay")
    );
}

#[test]
fn image_notice_by_level() {
    let warn = status(json!({"image_notice": {"level": "warning",
        "text": "FC is running a flight image: integrated ground test unavailable, flash the ground-test image"}}));
    let n = image_notice(Some(&warn)).unwrap();
    assert!(n.warning && n.text.starts_with("FC is running a flight image"));
    let info = status(
        json!({"image_notice": {"level": "info", "text": "FC is running the ground-test image"}}),
    );
    assert!(!image_notice(Some(&info)).unwrap().warning);
    let odd = status(json!({"image_notice": {"level": "later", "text": "x"}}));
    assert!(
        !image_notice(Some(&odd)).unwrap().warning,
        "an unknown level is a note"
    );
    let blank = status(json!({"image_notice": {"level": "warning", "text": " \u{7} "}}));
    assert_eq!(image_notice(Some(&blank)), None);
    assert_eq!(image_notice(Some(&status(json!({})))), None);
    assert_eq!(image_notice(None), None);
    // A flight image in IGT is a banner fault too, even before `supported` arrives.
    let flight = status(json!({"supported": false, "fc_image": "flight"}));
    assert!(
        banner(true, Some(&flight))
            .unwrap()
            .fault
            .unwrap()
            .contains("flight image")
    );
}

#[test]
fn launch_latch_reason_is_shown_in_full() {
    let long = format!(
        "{LATCH_REASON}. Flash the flight image and power-cycle the FC; the latch clears on its next BOARD_HEALTH."
    );
    let latched = status(json!({"launch_latched": true, "launch_latch_reason": long}));
    assert_eq!(
        launch_latch(Some(&latched)).as_deref(),
        Some(long.as_str()),
        "not truncated"
    );
    let bare = status(json!({"launch_latched": true}));
    assert_eq!(launch_latch(Some(&bare)).as_deref(), Some(LATCH_REASON));
    let clear = status(json!({"launch_latched": false, "launch_latch_reason": "stale"}));
    assert_eq!(launch_latch(Some(&clear)), None);
    // The Launch control's reason: the latch wins; a policy text that
    // already carries it is kept whole.
    assert_eq!(
        launch_reason(Some("Fill not complete"), Some(LATCH_REASON)).as_deref(),
        Some(LATCH_REASON)
    );
    let policy = format!("Launch blocked: {LATCH_REASON}");
    assert_eq!(
        launch_reason(Some(&policy), Some(LATCH_REASON)).as_deref(),
        Some(policy.as_str())
    );
    assert_eq!(
        launch_reason(Some("Fill not complete"), None).as_deref(),
        Some("Fill not complete")
    );
    assert_eq!(launch_reason(None, None), None);
}

#[test]
fn sd_state_and_retry() {
    assert_eq!(
        sd_view(Some(&status(json!({"sd_ready": false})))),
        SdView {
            warning: true,
            text: SD_NOT_READY.into()
        }
    );
    let pending = status(json!({"sd_ready": false, "sd_retry_pending": true}));
    assert_eq!(
        sd_view(Some(&pending)).text,
        "FC SD card not mounted / not writable · Retry pending"
    );
    assert!(
        sd_retry_blocked(Some(&pending))
            .unwrap()
            .contains("already pending")
    );
    let ok = status(json!({"sd_ready": true}));
    assert!(!sd_view(Some(&ok)).warning && sd_retry_blocked(Some(&ok)).is_none());
    assert!(sd_view(None).text.contains("no report"));
    assert_eq!(SD_RETRY, "FcSdRetry");
}

#[test]
fn settings_toggles_are_admin_only_and_send_one_field() {
    assert_eq!(
        serde_json::to_value(Toggle::MockWetDress.update(true)).unwrap(),
        json!({"mock_wet_dress": true})
    );
    assert_eq!(
        serde_json::to_value(Toggle::MockWetDress.update(false)).unwrap(),
        json!({"mock_wet_dress": false})
    );
    assert_eq!(
        serde_json::to_value(Toggle::HitlReplay.update(true)).unwrap(),
        json!({"hitl_replay": true})
    );
    let got: IgtSettings =
        serde_json::from_value(json!({"mock_wet_dress": true, "hitl_replay": false})).unwrap();
    assert_eq!(
        got,
        IgtSettings {
            mock_wet_dress: true,
            hitl_replay: false
        }
    );
    assert_eq!(SETTINGS_PATH, "/api/igt/settings");
    assert!(
        toggle_disabled_reason(false, true, false, false)
            .unwrap()
            .contains("Administrator")
    );
    assert_eq!(toggle_disabled_reason(true, true, false, false), None);
    assert!(toggle_disabled_reason(true, false, false, false).is_some());
    assert!(toggle_disabled_reason(true, true, true, false).is_some());
    assert!(toggle_disabled_reason(true, true, false, true).is_some());
    let (igt, hitl, normal) = (
        served("integrated_ground_test"),
        served("hitl"),
        served("normal"),
    );
    assert!(Toggle::MockWetDress.offered(Some(&igt)) && !Toggle::MockWetDress.offered(Some(&hitl)));
    assert!(Toggle::HitlReplay.offered(Some(&hitl)) && !Toggle::HitlReplay.offered(Some(&igt)));
    assert!(!Toggle::HitlReplay.offered(Some(&normal)) && !Toggle::MockWetDress.offered(None));
    let mut both = normal.clone();
    both.ground_test_settings = vec!["mock_wet_dress".into(), "hitl_replay".into()];
    assert!(Toggle::MockWetDress.offered(Some(&both)) && Toggle::HitlReplay.offered(Some(&both)));
    let s = status(json!({"mock_wet_dress": true, "hitl_replay": false}));
    assert_eq!(
        (
            Toggle::MockWetDress.value(Some(&s)),
            Toggle::HitlReplay.value(Some(&s))
        ),
        (Some(true), Some(false))
    );
    assert_eq!(Toggle::MockWetDress.value(None), None);
    for toggle in [Toggle::MockWetDress, Toggle::HitlReplay] {
        for on in [true, false] {
            let (title, lines, button) = toggle.confirm_copy(on);
            assert!(!title.is_empty() && !lines.is_empty() && !button.is_empty());
        }
    }
    assert!(
        Toggle::MockWetDress
            .confirm_copy(true)
            .1
            .iter()
            .any(|l| l.contains("flight fill steps") || l.contains("FLIGHT fill steps"))
    );
}

#[test]
fn the_two_pyro_channels_are_drogue_and_main_everywhere_in_the_ui() {
    // The FC has exactly two pyro channels, drogue and main, and the UI
    // names them only that way (no third, cutter-style name).
    let needles = [
        ["line", " cutter"].concat(),
        ["line", "-cutter"].concat(),
        ["line", "cutter"].concat(),
    ];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut stack = vec![
        root.join("src"),
        root.join("static"),
        root.join("assets"),
        root.join("station_ui"),
    ];
    let mut hits = Vec::new();
    while let Some(path) = stack.pop() {
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            for entry in std::fs::read_dir(&path).unwrap().flatten() {
                stack.push(entry.path());
            }
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            let lower = text.to_ascii_lowercase();
            if needles.iter().any(|n| lower.contains(n.as_str())) {
                hits.push(path.display().to_string());
            }
        }
    }
    assert!(hits.is_empty(), "a third pyro name in {hits:?}");
    assert!(LIVE_PYRO_LINES[0].contains("drogue (CO2) and main (REEF)"));
}

#[test]
fn live_pyro_phrase_is_exact() {
    assert!(live_pyro_phrase_ok("LIVE PYRO"));
    for wrong in [
        "live pyro",
        "LIVE  PYRO",
        " LIVE PYRO",
        "LIVE PYRO ",
        "LIVEPYRO",
        "LIVE PYR0",
        "",
    ] {
        assert!(!live_pyro_phrase_ok(wrong), "{wrong:?}");
    }
}

#[test]
fn confirm_body_carries_the_ticket_and_only_the_typed_phrase() {
    let enter: Prepared = serde_json::from_value(json!({"ticket": "t-1", "expires_ms": 15000,
        "required_confirmation": null}))
    .unwrap();
    assert_eq!(
        confirm_request(&enter, None).unwrap(),
        ConfirmRequest {
            ticket: "t-1".into(),
            confirmation: None
        }
    );
    let live: Prepared = serde_json::from_value(json!({"ticket": "t-2", "expires_ms": 15000,
        "required_confirmation": "LIVE PYRO"}))
    .unwrap();
    assert!(confirm_request(&live, None).is_err());
    assert!(confirm_request(&live, Some("live pyro")).is_err());
    let body = confirm_request(&live, Some("LIVE PYRO")).unwrap();
    assert_eq!(
        serde_json::to_value(&body).unwrap(),
        json!({"ticket": "t-2", "confirmation": "LIVE PYRO"})
    );
    let empty: Prepared = serde_json::from_value(json!({"ticket": " "})).unwrap();
    assert!(confirm_request(&empty, None).is_err());
    assert_eq!(
        serde_json::to_value(PrepareRequest {
            action: "live_pyro"
        })
        .unwrap(),
        json!({"action": "live_pyro"})
    );
}

#[test]
fn live_pyro_is_enabled_only_for_an_admin_when_fc_igt_is_ready() {
    let ready = status(json!({"supported": true, "fc_mode": "ready", "updated_ms": 1}));
    assert_eq!(
        live_pyro_disabled_reason(Some(&ready), true, true, false),
        None
    );
    assert!(
        live_pyro_disabled_reason(Some(&ready), false, true, false)
            .unwrap()
            .contains("Administrator")
    );
    assert!(live_pyro_disabled_reason(Some(&ready), true, false, false).is_some());
    assert!(live_pyro_disabled_reason(Some(&ready), true, true, true).is_some());
    assert!(live_pyro_disabled_reason(None, true, true, false).is_some());
    for mode in ["off", "validating", "sim", "done", "fault"] {
        let s = status(json!({"supported": true, "fc_mode": mode, "updated_ms": 1}));
        assert!(
            live_pyro_disabled_reason(Some(&s), true, true, false)
                .unwrap()
                .contains("must be Ready"),
            "{mode}"
        );
    }
    let armed = status(json!({"supported": true, "fc_mode": "ready", "live_pyro": true}));
    assert!(
        live_pyro_disabled_reason(Some(&armed), true, true, false)
            .unwrap()
            .contains("already armed")
    );
}

#[test]
fn enter_needs_the_igt_station_mode_and_an_idle_fc() {
    assert_eq!(enter_disabled_reason(None, true, true, false, true), None);
    assert!(
        enter_disabled_reason(None, true, true, false, false)
            .unwrap()
            .contains("Settings > Station")
    );
    assert!(enter_disabled_reason(None, false, true, false, true).is_some());
    let validating = status(json!({"supported": true, "fc_mode": "validating", "updated_ms": 1}));
    assert!(enter_disabled_reason(Some(&validating), true, true, false, true).is_some());
    let fault = status(json!({"supported": true, "fc_mode": "fault", "updated_ms": 1}));
    assert_eq!(
        enter_disabled_reason(Some(&fault), true, true, false, true),
        None,
        "re-enter clears a fault"
    );
    let flight = status(json!({"supported": false, "fc_mode": "off", "updated_ms": 1}));
    assert!(
        enter_disabled_reason(Some(&flight), true, true, false, true)
            .unwrap()
            .contains("flight image")
    );
}

#[test]
fn refusals_show_the_station_message() {
    assert_eq!(
        refusal(r#"HTTP 403: {"error":"Administrator required"}"#),
        "Administrator required"
    );
    assert_eq!(
        refusal(r#"HTTP 409: {"error":"igt_refused","message":"FC IGT is not Ready"}"#),
        "FC IGT is not Ready"
    );
    assert_eq!(refusal("network down"), "network down");
}

#[test]
fn simulated_labels() {
    assert_eq!(
        tag_simulated("In flight · Descent"),
        "SIMULATED · In flight · Descent"
    );
    assert_eq!(tag_simulated("SIMULATED flight"), "SIMULATED flight");
    assert_eq!(
        estimator_title("FC estimator: running", true),
        "SIMULATED input: FC estimator: running"
    );
    assert_eq!(
        estimator_title("FC estimator: running", false),
        "FC estimator: running"
    );
    assert_eq!(
        estimator_title("SIMULATED input: FC estimator", true),
        "SIMULATED input: FC estimator"
    );
    assert!(is_simulated_message(
        "SIMULATED flight: drogue DRY-RUN (not fired) at 812 m"
    ));
    assert!(is_simulated_message("IGT dry-run: drogue not fired"));
    assert!(!is_simulated_message("Drogue deployed at 812 m"));
    assert_eq!(
        series_label(Some("SIM_SAMPLE"), "Replayed flight"),
        "Replayed flight (SIMULATED)"
    );
    assert_eq!(series_label(Some("SIM_IMU_DATA"), "IMU"), "IMU (SIMULATED)");
    assert_eq!(series_label(Some("IMU_DATA"), "IMU"), "IMU");
    assert_eq!(
        series_label(Some("SIM_GPS"), "GPS (SIMULATED)"),
        "GPS (SIMULATED)"
    );
    assert_eq!(
        series_label(Some("SIM_IMU_DATA"), "SIM_IMU_DATA"),
        "IMU (SIMULATED)"
    );
    assert_eq!(
        series_label(Some("SIM_SAMPLE"), ""),
        "Replayed flight (SIMULATED)"
    );
    assert_eq!(series_label(Some("GPS_DATA"), "GPS_DATA"), "GPS_DATA");
    assert!(
        !is_simulated_type("SIM_CARD_STATUS"),
        "only the replayed kinds"
    );
}

#[test]
fn replayed_rows_are_recognised_in_either_shape() {
    let v = |xs: &[f32]| xs.iter().copied().map(Some).collect::<Vec<_>>();
    assert_eq!(
        sim_kind("SIM_SAMPLE", &v(&[1.0, 0.5, 0.0, 0.0, 9.8, 0.0, 0.0, 0.0])),
        Some((SimKind::Imu, 2))
    );
    assert_eq!(sim_kind("SIM_SAMPLE", &v(&[7.0, 0.5])), None);
    assert_eq!(sim_kind("SIM_SAMPLE", &v(&[1.5])), None);
    assert_eq!(
        sim_kind("SIM_BAROMETER_DATA", &v(&[100.0])),
        Some((SimKind::Baro, 0))
    );
    assert_eq!(
        sim_kind("GPS_DATA", &v(&[31.7, -102.0])),
        None,
        "a normal type never carries replayed data"
    );
    let fix = sim_gps(
        "SIM_SAMPLE",
        &v(&[3.0, 12.0, 31.758, -102.046, 1200.0, 0.0, 0.0, 0.0]),
    )
    .unwrap();
    assert!((fix.0 - 31.758).abs() < 1e-4 && (fix.1 + 102.046).abs() < 1e-4);
    assert!(sim_gps("SIM_GPS_DATA", &v(&[31.758, -102.046, 1200.0])).is_some());
    assert!(sim_gps("SIM_GPS_NAV", &v(&[31.758, -102.046, 1200.0])).is_some());
    assert_eq!(
        sim_gps("SIM_SAMPLE", &v(&[5.0, 12.0, -102.0, 31.7, 900.0, 0.0])),
        None,
        "descent state is not the GPS track"
    );
    assert_eq!(sim_gps("SIM_SAMPLE", &v(&[3.0, 12.0, 0.0, 0.0])), None);
}

#[test]
fn simulated_track_grows_until_gps_switches_back_to_real() {
    sim_track::reset_for_test();
    let before = sim_track::revision();
    sim_track::set_gps_simulated(Some(true));
    sim_track::observe(10, (31.0, -102.0));
    sim_track::observe(10, (31.1, -102.0)); // same time: a reseed duplicate
    sim_track::observe(20, (31.1, -102.0));
    assert_eq!(sim_track::points(), vec![(31.0, -102.0), (31.1, -102.0)]);
    assert!(sim_track::revision() > before);
    sim_track::set_gps_simulated(Some(false));
    sim_track::observe(30, (31.2, -102.0));
    assert_eq!(
        sim_track::points().len(),
        2,
        "stops at the switch to real GPS"
    );
    sim_track::clear();
    assert!(sim_track::points().is_empty());
    sim_track::reset_for_test();
}

#[test]
fn thrust_source_is_ticketed_and_its_stream_rows_show_as_given() {
    assert!(ticket_only("IgtThrust"));
    assert_eq!(prepare_action("IgtThrust"), Some("enter_thrust"));
    let s = status(json!({
        "supported": true, "fc_mode": "sim",
        "thrust_stream": {"state": "fallback", "state_label": "Fallback: predicted curve", "level": "warning",
            "rows": [{"label": "Thrust stream", "value": "Fallback: predicted curve", "level": "warning"},
                     {"label": "FC acked batch", "value": "41 (of 44 sent)", "level": "info"},
                     {"label": "Odd\u{7}", "value": "x", "level": "bogus"}]}
    }));
    let stream = s.thrust_stream.clone().unwrap();
    assert_eq!(stream.state, "fallback");
    let rows = stream.display_rows();
    assert_eq!(
        rows[0],
        (
            "Thrust stream".into(),
            "Fallback: predicted curve".into(),
            "warning"
        )
    );
    assert_eq!(rows[1].1, "41 (of 44 sent)");
    // control characters dropped, unknown levels shown as info
    assert_eq!(rows[2], ("Odd".into(), "x".into(), "info"));
    // an older station sends none
    assert!(status(json!({"supported": true})).thrust_stream.is_none());
}

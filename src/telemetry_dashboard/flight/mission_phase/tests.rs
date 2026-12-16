use super::*;

fn view(phase: Phase, since_ms: i64) -> MissionPhaseView {
    serde_json::from_value(serde_json::json!({
        "phase": phase, "label": phase.label(), "detailed": "Landed", "since_ms": since_ms
    }))
    .unwrap()
}

#[test]
fn decodes_backend_phase_message() {
    let msg: MissionPhaseView = serde_json::from_str(
        r#"{"phase":"in_flight","label":"In flight","detailed":"Descent","mode":"flight","manual_only":false,"aborted":false,"required_boards_seen":true,"fill_activity":false,"disconnect_aborts_armed":false,"comms_loss_landed":false,"since_ms":5}"#,
    )
    .unwrap();
    assert_eq!(msg.phase, Phase::InFlight);
    assert_eq!(msg.detailed, "Descent");
    for phase in Phase::ALL {
        assert_eq!(Phase::from_key(phase.key()), Some(phase));
    }
}

fn message(json: serde_json::Value) -> MissionPhaseView {
    serde_json::from_value(json).unwrap()
}

fn none() -> StateDetail {
    StateDetail::default()
}

#[test]
fn simulated_flight_state_is_labelled_from_the_flag_or_the_igt_status() {
    let flying = message(serde_json::json!({
        "phase":"in_flight","label":"In flight","detailed":"InFlight","simulated":true,
        "fc_phase":{"value":11,"label":"Descent","source":"fc"}
    }));
    assert!(
        flying.state_detail.simulated,
        "the flag rides beside the state detail"
    );
    let view = StateView::resolve(Some(&flying), "InFlight", &none());
    assert!(view.simulated);
    assert_eq!(view.label(), "In flight");
    assert_eq!(view.text(), "SIMULATED · In flight · Descent");
    let frame: FlightStateWire =
        serde_json::from_value(serde_json::json!({"state":"Landed","simulated":true})).unwrap();
    assert!(StateView::resolve(None, &frame.state, &frame.detail).simulated);
    let real = StateView::resolve(None, "InFlight", &none());
    assert!(!real.simulated && real.text() == "In flight");
    assert!(real.clone().with_igt_fallback(true).simulated);
    assert!(!real.with_igt_fallback(false).simulated);
    assert!(
        !StateView::resolve(None, "Fill", &none())
            .with_igt_fallback(true)
            .simulated,
        "only In flight / Landed"
    );
}

#[test]
fn state_is_the_current_flight_state() {
    let fill = message(serde_json::json!({
        "phase":"fill","label":"Fill","detail":"Nitrous fill","detailed":"NitrousFill"
    }));
    // The phase message's detailed state wins over the separate signal.
    let view = StateView::resolve(Some(&fill), "Idle", &none());
    assert_eq!(view.text(), "Fill · Nitrous fill");
    let overlay = message(serde_json::json!({
        "phase":"fill","label":"Fill","detail":"GSE fill active","detailed":"Idle"
    }));
    assert_eq!(
        StateView::resolve(Some(&overlay), "Idle", &none()).text(),
        "Idle"
    );
    let idle = message(serde_json::json!({"phase":"idle","detail":null,"detailed":"Idle"}));
    assert_eq!(
        StateView::resolve(Some(&idle), "Idle", &none()).text(),
        "Idle"
    );
    let aborted = message(serde_json::json!({
        "phase":"in_flight","detail":"Aborted","detailed":"Aborted","aborted":true
    }));
    let view = StateView::resolve(Some(&aborted), "Aborted", &none());
    assert!(view.aborted);
    assert_eq!(view.text(), "Aborted");
}

#[test]
fn contract_states_show_the_state_with_the_fc_phase_or_fill_step_beside_it() {
    let in_flight = message(serde_json::json!({
        "phase":"in_flight","label":"In flight","detail":"In flight · Descent","detailed":"InFlight",
        "fill_phase":null,
        "fc_phase":{"value":11,"label":"Descent","source":"fc_state_report","age_ms":1200}
    }));
    let view = StateView::resolve(Some(&in_flight), "InFlight", &none());
    assert_eq!(view.phase, Some(Phase::InFlight));
    assert_eq!(view.label(), "In flight");
    assert_eq!(view.detail.as_deref(), Some("Descent"));
    assert_eq!(view.text(), "In flight · Descent");

    let fill = message(serde_json::json!({
        "phase":"fill","detail":"Fill · Nitrous fill","detailed":"Fill",
        "fill_phase":"NitrousFill","fill_phase_label":"Nitrous fill","fc_phase":null
    }));
    assert_eq!(
        StateView::resolve(Some(&fill), "Fill", &none()).text(),
        "Fill · Nitrous fill"
    );
    // Without the label the sub-phase name is labelled here.
    let fill =
        message(serde_json::json!({"phase":"fill","detailed":"Fill","fill_phase":"FillTest"}));
    assert_eq!(
        StateView::resolve(Some(&fill), "Fill", &none()).text(),
        "Fill · Fill test"
    );

    let landed = message(serde_json::json!({
        "phase":"landed","detailed":"Landed",
        "fc_phase":{"value":14,"label":"Recovery","source":"fc_state_report","age_ms":10}
    }));
    assert_eq!(
        StateView::resolve(Some(&landed), "Landed", &none()).text(),
        "Landed · Recovery"
    );
    let landed = message(serde_json::json!({
        "phase":"landed","detailed":"Landed",
        "fc_phase":{"value":13,"label":"Landed","source":"fc_flight_state","age_ms":10}
    }));
    assert_eq!(
        StateView::resolve(Some(&landed), "Landed", &none()).text(),
        "Landed"
    );

    // A FC phase never decorates a state it does not belong to.
    let idle = message(serde_json::json!({
        "phase":"idle","detailed":"Idle","fc_phase":{"value":0,"label":"Startup"}
    }));
    assert_eq!(
        StateView::resolve(Some(&idle), "Idle", &none()).text(),
        "Idle"
    );
    let aborted = message(serde_json::json!({
        "phase":"in_flight","detailed":"Aborted","aborted":true,"fc_phase":{"label":"Coast"}
    }));
    assert_eq!(
        StateView::resolve(Some(&aborted), "Aborted", &none()).text(),
        "Aborted"
    );
}

#[test]
fn without_a_phase_message_the_flight_state_message_supplies_the_detail() {
    let detail: StateDetail = serde_json::from_value(serde_json::json!({
        "state":"InFlight","fill_phase":null,
        "fc_phase":{"value":9,"label":"Coast","source":"fc_state_report","age_ms":300}
    }))
    .unwrap();
    let view = StateView::resolve(None, "InFlight", &detail);
    assert_eq!(view.phase, Some(Phase::InFlight));
    assert_eq!(view.text(), "In flight · Coast");
    assert_eq!(
        StateView::resolve(None, "InFlight", &none()).text(),
        "In flight"
    );
    let fill: StateDetail = serde_json::from_value(serde_json::json!({
        "state":"Fill","fill_phase":"NitrogenFill","fill_phase_label":"Nitrogen fill","fc_phase":null
    }))
    .unwrap();
    assert_eq!(
        StateView::resolve(None, "Fill", &fill).text(),
        "Fill · Nitrogen fill"
    );
    assert_eq!(StateView::resolve(None, "Fill", &none()).text(), "Fill");
    // A stale fill step from the previous message does not label Launch.
    assert_eq!(StateView::resolve(None, "Launch", &fill).text(), "Launch");
}

#[test]
fn older_stations_still_show_the_flight_state() {
    // Phase message without `detail`.
    let old = message(serde_json::json!({"phase":"in_flight","detailed":"Coast"}));
    assert_eq!(
        StateView::resolve(Some(&old), "Coast", &none()).text(),
        "In flight · Coast"
    );
    let old = message(serde_json::json!({"phase":"launch","detailed":"Launch"}));
    assert_eq!(
        StateView::resolve(Some(&old), "Launch", &none()).text(),
        "Launch"
    );
    // No phase message at all: retired values map to their network state.
    for (detailed, shown, phase) in [
        ("Startup", "Startup", Phase::Startup),
        ("Idle", "Idle", Phase::Idle),
        ("Fill", "Fill", Phase::Fill),
        ("PreFill", "Fill · Pre-fill", Phase::Fill),
        ("FillTest", "Fill · Fill test", Phase::Fill),
        ("NitrogenFill", "Fill · Nitrogen fill", Phase::Fill),
        ("NitrousFill", "Fill · Nitrous fill", Phase::Fill),
        ("Armed", "Armed", Phase::Fill),
        ("Launch", "Launch", Phase::Launch),
        ("InFlight", "In flight", Phase::InFlight),
        ("Ascent", "In flight · Ascent", Phase::InFlight),
        ("Coast", "In flight · Coast", Phase::InFlight),
        ("Apogee", "In flight · Apogee", Phase::InFlight),
        ("Descent", "In flight · Descent", Phase::InFlight),
        ("ParachuteDeploy", "In flight · Descent", Phase::InFlight),
        ("Reefing", "In flight · Reefing", Phase::InFlight),
        ("Landed", "Landed", Phase::Landed),
        ("Recovery", "Landed · Recovery", Phase::Landed),
        ("Aborted", "Aborted", Phase::Idle),
    ] {
        let view = StateView::resolve(None, detailed, &none());
        assert_eq!(view.text(), shown, "{detailed}");
        assert_eq!(view.phase, Some(phase), "{detailed}");
    }
    assert_eq!(
        StateView::resolve(None, "Unknown", &none()).text(),
        "Unknown"
    );
    assert_eq!(StateView::resolve(None, "", &none()).text(), "Unknown");
}

#[test]
fn flightstate_endpoint_decodes_the_station_object_or_an_older_bare_name() {
    let reply: FlightStateReply = serde_json::from_str(
        r#"{"fc_phase":null,"fill_phase":"NitrousFill","fill_phase_label":"Nitrous fill","label":"Fill","state":"Fill"}"#,
    )
    .unwrap();
    let (state, detail) = reply.into_parts();
    assert_eq!(state, "Fill");
    let detail = detail.unwrap();
    assert_eq!(
        StateView::resolve(None, &state, &detail).text(),
        "Fill · Nitrous fill"
    );
    let reply: FlightStateReply = serde_json::from_str(
        r#"{"fc_phase":{"age_ms":0,"label":"Descent","source":"fc_state_report","value":11},"fill_phase":null,"fill_phase_label":null,"label":"In flight","state":"InFlight"}"#,
    )
    .unwrap();
    let (state, detail) = reply.into_parts();
    assert_eq!(
        StateView::resolve(None, &state, &detail.unwrap()).text(),
        "In flight · Descent"
    );
    let (state, detail) = serde_json::from_str::<FlightStateReply>(r#""Coast""#)
        .unwrap()
        .into_parts();
    assert_eq!((state.as_str(), detail), ("Coast", None));
}

#[test]
fn network_state_numbers_follow_the_contract() {
    for (value, name) in [
        (0, "Startup"),
        (1, "Idle"),
        (2, "Fill"),
        (6, "Armed"),
        (7, "Launch"),
        (13, "Landed"),
        (15, "Aborted"),
        (16, "InFlight"),
        // Retired values map to the nearest network value.
        (3, "Fill"),
        (4, "Fill"),
        (5, "Fill"),
        (8, "InFlight"),
        (9, "InFlight"),
        (10, "InFlight"),
        (11, "InFlight"),
        (12, "InFlight"),
        (14, "Landed"),
    ] {
        assert_eq!(network_state_value(value), Some(name), "{value}");
    }
    assert_eq!(network_state_value(17), None);
    assert_eq!(network_state_value(255), None);
}

#[test]
fn in_flight_default_puts_flight_data_on_top_of_fill_data() {
    let ids = [
        "fill-a",
        "fill-b",
        "flight-altitude",
        "flight-accel",
        "flight-gyro-x",
    ];
    let visible = [true, true, false, false, false];
    let profiles = PhaseProfiles::default();
    let order = profile_order(&ids, &visible, profiles.profile(Phase::InFlight));
    assert_eq!(
        order,
        vec![(2, true), (3, true), (4, true), (0, true), (1, true)]
    );
    // Fill keeps the base dashboard; hidden flight cards stay hidden.
    let order = profile_order(&ids, &visible, profiles.profile(Phase::Fill));
    assert_eq!(
        order,
        vec![(0, true), (1, true), (2, false), (3, false), (4, false)]
    );
}

#[test]
fn profile_hides_and_ignores_unknown_or_duplicate_ids() {
    let ids = ["a", "b", "c"];
    let profile = PhaseProfile {
        top: vec!["c".into(), "missing".into(), "c".into()],
        hidden: vec!["a".into()],
    };
    assert_eq!(
        profile_order(&ids, &[true, true, true], Some(&profile)),
        vec![(2, true), (0, false), (1, true)]
    );
}

#[test]
fn profiles_round_trip_and_validate() {
    let profiles = PhaseProfiles::default();
    let json = serde_json::to_string(&profiles).unwrap();
    let back: PhaseProfiles = serde_json::from_str(&json).unwrap();
    assert_eq!(back, profiles);
    assert!(back.valid());
    let bad: PhaseProfiles =
        serde_json::from_str(r#"{"auto_switch":true,"profiles":{"orbit":{}}}"#).unwrap();
    assert!(!bad.valid());
}

#[test]
fn map_switch_happens_once_per_landing_and_only_live() {
    let landed = view(Phase::Landed, 100);
    assert!(should_switch_to_map(
        Some(Phase::InFlight),
        &landed,
        true,
        true,
        None
    ));
    assert!(!should_switch_to_map(
        Some(Phase::InFlight),
        &landed,
        true,
        true,
        Some(100)
    ));
    assert!(!should_switch_to_map(
        Some(Phase::InFlight),
        &landed,
        false,
        true,
        None
    ));
    assert!(!should_switch_to_map(
        Some(Phase::InFlight),
        &landed,
        true,
        false,
        None
    ));
    // A reload while already Landed is not a landing.
    assert!(!should_switch_to_map(None, &landed, true, true, None));
    assert!(!should_switch_to_map(
        Some(Phase::Landed),
        &landed,
        true,
        true,
        None
    ));
    // A later landing episode switches again.
    assert!(should_switch_to_map(
        Some(Phase::InFlight),
        &view(Phase::Landed, 200),
        true,
        true,
        Some(100)
    ));
}

#[test]
fn formats_maxima_with_time_and_source() {
    let e = Extreme {
        value: 98.0665,
        source: "Raw accelerometer".into(),
        t_plus_ms: Some(2_500),
    };
    assert_eq!(
        format_extreme(MaxQuantity::Acceleration, &e),
        "98.1 m/s² (10.0 g) · T+2.5 s · Raw accelerometer"
    );
}

#[test]
fn only_a_quiet_ground_phase_counts_as_no_sequence_running() {
    for phase in [Phase::Startup, Phase::Idle, Phase::Landed] {
        assert!(no_sequence_running(Some(&view(phase, 1))), "{phase:?}");
    }
    for phase in [Phase::Fill, Phase::Launch, Phase::InFlight] {
        assert!(!no_sequence_running(Some(&view(phase, 1))), "{phase:?}");
    }
    assert!(
        !no_sequence_running(None),
        "an unknown phase keeps the gate"
    );
    let aborted = message(serde_json::json!({
        "phase": "idle", "label": "Idle", "detailed": "Aborted", "aborted": true, "since_ms": 1
    }));
    assert!(!no_sequence_running(Some(&aborted)));
    let filling = message(serde_json::json!({
        "phase": "idle", "label": "Idle", "detailed": "Idle", "fill_activity": true, "since_ms": 1
    }));
    assert!(!no_sequence_running(Some(&filling)));
}

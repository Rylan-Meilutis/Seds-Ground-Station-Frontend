use super::*;
use crate::telemetry_dashboard::{LaunchClockKind, LaunchClockMsg};

fn reading(label: &str, value: &str, unit: &str) -> Reading {
    Reading {
        label: label.into(),
        value: value.into(),
        unit: unit.into(),
    }
}

fn inputs<'a>(mode: Mode, phase: Option<Phase>, boards: &'a [String]) -> Inputs<'a> {
    Inputs {
        mode,
        station: "Pad station".into(),
        phase,
        state_text: "",
        aborted: false,
        aborted_boards: boards,
        clock: LiveClock::idle(),
        connected: true,
        readings: vec![reading("Ox tank", "812", "psi")],
    }
}

#[test]
fn auto_runs_only_during_an_operation() {
    let none: [String; 0] = [];
    for phase in [None, Some(Phase::Startup), Some(Phase::Idle)] {
        assert_eq!(build(&inputs(Mode::Auto, phase, &none)), None, "{phase:?}");
    }
    for phase in [Phase::Fill, Phase::Launch, Phase::InFlight, Phase::Landed] {
        assert!(
            build(&inputs(Mode::Auto, Some(phase), &none)).is_some(),
            "{phase:?}"
        );
    }
    // A running T-clock or an abort is an operation in any phase.
    let mut counting = inputs(Mode::Auto, Some(Phase::Idle), &none);
    counting.clock = LiveClock {
        kind: "tminus",
        target_ms: Some(10_000),
        text: "T- 00:00:10".into(),
    };
    assert!(build(&counting).is_some());
    let mut aborted = inputs(Mode::Auto, Some(Phase::Idle), &none);
    aborted.aborted = true;
    assert_eq!(build(&aborted).unwrap().abort.as_deref(), Some("Aborted"));
    // The user's choice wins either way.
    assert!(build(&inputs(Mode::Connected, Some(Phase::Idle), &none)).is_some());
    assert_eq!(
        build(&inputs(Mode::Off, Some(Phase::InFlight), &none)),
        None
    );
}

#[test]
fn status_carries_state_clock_abort_link_and_the_stations_readings() {
    let boards = vec![
        "Flight computer".to_string(),
        " ".to_string(),
        "Valve board".to_string(),
    ];
    let mut input = inputs(Mode::Auto, Some(Phase::InFlight), &boards);
    input.state_text = "In flight · Descent";
    input.connected = false;
    let status = build(&input).unwrap();
    assert_eq!(status.title, "In flight · Descent");
    assert_eq!(status.abort.as_deref(), Some("Abort: Flight computer +1"));
    assert_eq!(status.link, "reconnecting");
    assert_eq!(status.readings, vec![reading("Ox tank", "812", "psi")]);
    // Exactly the fields the Swift `Payload` and Kotlin bridge read.
    let json = serde_json::to_value(&status).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "station": "Pad station",
            "title": "In flight · Descent",
            "clock": {"kind": "idle", "target_ms": null, "text": ""},
            "abort": "Abort: Flight computer +1",
            "link": "reconnecting",
            "readings": [{"label": "Ox tank", "value": "812", "unit": "psi"}],
            "stale_after_s": STALE_AFTER_S,
        })
    );
    let none: [String; 0] = [];
    let unnamed = build(&inputs(Mode::Connected, None, &none)).unwrap();
    assert_eq!((unnamed.title.as_str(), unnamed.abort), ("Connected", None));
}

fn clock(kind: LaunchClockKind, anchor: Option<i64>, duration: Option<i64>) -> LaunchClockMsg {
    LaunchClockMsg {
        kind,
        anchor_timestamp_ms: anchor,
        duration_ms: duration,
    }
}

#[test]
fn running_clocks_carry_t0_on_the_device_clock() {
    // The station clock is 2 s ahead of this device.
    let (network, device) = (1_000_000, 998_000);
    let countdown = clock(LaunchClockKind::TMinus, Some(network - 4_000), Some(10_000));
    let live = live_clock(Some(&countdown), network, device);
    assert_eq!(
        live,
        LiveClock {
            kind: "tminus",
            target_ms: Some(device + 6_000),
            text: "T- 00:06".into()
        }
    );
    let counting = clock(LaunchClockKind::TPlus, Some(network - 65_000), None);
    let live = live_clock(Some(&counting), network, device);
    assert_eq!(
        (live.kind, live.target_ms),
        ("tplus", Some(device - 65_000))
    );
    assert_eq!(live.text, "T+ 01:05");
    // A countdown on hold has no anchor: its text only, nothing ticks.
    let held = live_clock(
        Some(&clock(LaunchClockKind::TMinus, None, Some(30_000))),
        network,
        device,
    );
    assert_eq!(
        (held.kind, held.target_ms, held.text.as_str()),
        ("tminus", None, "T- 00:30")
    );
    assert_eq!(live_clock(None, network, device), LiveClock::idle());
    assert_eq!(
        live_clock(
            Some(&clock(LaunchClockKind::Idle, None, None)),
            network,
            device
        ),
        LiveClock::idle()
    );
}

#[test]
fn reading_values_use_the_stations_decimals_and_hide_old_samples() {
    assert_eq!(reading_value(Some((812.44, 1_000)), 0, 2_000), "812");
    assert_eq!(reading_value(Some((12.25, 1_000)), 1, 2_000), "12.2");
    assert_eq!(reading_value(Some((-0.04, 1_000)), 1, 2_000), "0.0");
    assert_eq!(reading_value(Some((3.0, 1_000)), 9, 2_000), "3.000000");
    assert_eq!(reading_value(Some((f64::NAN, 1_000)), 1, 2_000), "--");
    assert_eq!(reading_value(None, 1, 2_000), "--");
    assert_eq!(
        reading_value(Some((5.0, 0)), 1, READING_MAX_AGE_MS + 1),
        "--"
    );
}

fn status(title: &str, value: &str) -> LiveStatus {
    LiveStatus {
        station: "GS".into(),
        title: title.into(),
        clock: LiveClock {
            kind: "tplus",
            target_ms: Some(50_000),
            text: "T+ 00:00:10".into(),
        },
        abort: None,
        link: "connected",
        readings: vec![reading("Altitude", value, "m")],
        stale_after_s: STALE_AFTER_S,
    }
}

#[test]
fn throttle_sends_state_changes_at_once_and_readings_at_a_slower_rate() {
    let mut throttle = Throttle::default();
    // The first step that wants none ends a left-over from an earlier run.
    assert_eq!(throttle.step(0.0, None), Some(Action::End));
    assert_eq!(throttle.step(0.0, None), None, "nothing to end");
    assert_eq!(
        throttle.step(0.0, Some(status("Launch", "0"))),
        Some(Action::Update(status("Launch", "0")))
    );
    assert!(throttle.running());
    // The same status is not resent until the heartbeat.
    assert_eq!(throttle.step(1_000.0, Some(status("Launch", "0"))), None);
    // A new reading waits for the readings interval.
    assert_eq!(throttle.step(2_000.0, Some(status("Launch", "120"))), None);
    let later = status("Launch", "480");
    assert_eq!(
        throttle.step(READINGS_INTERVAL_MS, Some(later.clone())),
        Some(Action::Update(later))
    );
    // A state change goes out after the short minimum gap, readings with it.
    let t = READINGS_INTERVAL_MS;
    assert_eq!(
        throttle.step(t + 500.0, Some(status("In flight", "900"))),
        None
    );
    let flight = status("In flight", "900");
    assert_eq!(
        throttle.step(t + MIN_INTERVAL_MS, Some(flight.clone())),
        Some(Action::Update(flight.clone()))
    );
    // A T-0 that moved by less than the tolerance is the same clock.
    let mut jitter = flight.clone();
    jitter.clock.target_ms = Some(50_000 + CLOCK_TOLERANCE_MS - 1);
    assert_eq!(
        throttle.step(t + 2.0 * MIN_INTERVAL_MS, Some(jitter.clone())),
        None
    );
    let mut moved = flight.clone();
    moved.clock.target_ms = Some(50_000 + CLOCK_TOLERANCE_MS);
    assert_eq!(
        throttle.step(t + 3.0 * MIN_INTERVAL_MS, Some(moved.clone())),
        Some(Action::Update(moved.clone()))
    );
    // Heartbeat keeps the stale date moving.
    let beat = t + 3.0 * MIN_INTERVAL_MS + HEARTBEAT_MS;
    assert_eq!(
        throttle.step(beat, Some(moved.clone())),
        Some(Action::Update(moved))
    );
    // Nothing wanted: end once.
    assert_eq!(throttle.step(beat + 1.0, None), Some(Action::End));
    assert_eq!(throttle.step(beat + 2.0, None), None);
    assert!(!throttle.running());
}

#[test]
fn a_refused_update_is_retried_on_the_next_tick() {
    let mut throttle = Throttle::default();
    assert!(throttle.step(0.0, Some(status("Fill", "1"))).is_some());
    throttle.rejected();
    assert!(!throttle.running());
    assert_eq!(
        throttle.step(1.0, Some(status("Fill", "1"))),
        Some(Action::Update(status("Fill", "1")))
    );
    // Refused and then not wanted: nothing to end.
    throttle.rejected();
    assert_eq!(throttle.step(2.0, None), None);
}

#[test]
fn a_left_over_status_is_adopted_by_the_first_update_not_ended() {
    // Opening the dashboard while a Live Activity from an earlier run is on
    // the lock screen: no End before the first update (an End racing the
    // update ended the adopted activity, and from the background iOS
    // refuses a new one), the update goes out at once.
    let mut throttle = Throttle::default();
    assert_eq!(
        throttle.step(0.0, Some(status("Connected", "--"))),
        Some(Action::Update(status("Connected", "--")))
    );
    // Later ends are only for something this run showed.
    assert_eq!(throttle.step(1.0, None), Some(Action::End));
    assert_eq!(throttle.step(2.0, None), None);
}

#[test]
fn ios_refusals_keep_being_retried_until_the_app_is_in_the_foreground() {
    // iOS refuses to start from the background every time; each tick asks
    // again, so the first tick after the app is opened starts it.
    let mut throttle = Throttle::default();
    for tick in 0..30 {
        let now = f64::from(tick) * LOOP_MS as f64;
        assert_eq!(
            throttle.step(now, Some(status("Launch", "0"))),
            Some(Action::Update(status("Launch", "0"))),
            "tick {tick}"
        );
        throttle.rejected();
    }
    assert!(!throttle.running());
}

#[test]
fn connected_is_the_default_so_ios_starts_it_before_the_phone_is_locked() {
    let none: [String; 0] = [];
    assert_eq!(DEFAULT_MODE, Mode::Connected);
    // Connected and idle: already running, so a countdown that starts with
    // the app in the background only updates it.
    let status = build(&inputs(DEFAULT_MODE, Some(Phase::Idle), &none)).unwrap();
    assert_eq!(status.title, "Connected");
    assert_eq!(Mode::ALL[0], Mode::Connected, "the default is listed first");
}

#[test]
fn mode_round_trips_through_its_saved_key() {
    for mode in Mode::ALL {
        assert_eq!(Mode::from_key(mode.key()), Some(mode));
        assert!(!mode.label().is_empty());
    }
    assert_eq!(Mode::from_key("always"), None);
}

/// The station's `live_summary` (GroundStation `layout/live-summary` fixture)
/// decodes into the layout type and fills the status with its own labels
/// and units; with no telemetry yet every value reads "--".
#[test]
fn the_stations_live_summary_decodes_and_names_the_readings() {
    use crate::telemetry_dashboard::layout::LiveSummaryItem;
    let items: Vec<LiveSummaryItem> = crate::backend_contract::decode("layout/live-summary");
    assert!(!items.is_empty() && items.len() <= 4);
    for item in &items {
        assert!(
            !item.label.is_empty() && !item.unit.is_empty() && !item.channels.is_empty(),
            "{item:?}"
        );
        assert!(item.decimals <= 6);
        let value = reading_value(None, item.decimals, 0);
        let reading = Reading {
            label: item.label.clone(),
            value,
            unit: item.unit.clone(),
        };
        assert_eq!(reading.value, "--");
    }
}

//! The local station answers the station contract in the shapes the live
//! dashboard decodes, pushes the station's frames as its clock runs, answers
//! every write itself, and the demo scenario is internally consistent.
use super::*;
use crate::telemetry_dashboard::{
    ActionPolicyMsg, AlertMsg, WsInMsg, layout::LayoutConfig, mission_phase::FlightStateReply,
    types, vehicle_replay,
};

mod bundles;
use bundles::*;
mod export_parity;
use export_parity::*;
mod clocks;
mod records;

const EPOCH: i64 = 1_767_225_600_000;

fn decode<T: serde::de::DeserializeOwned>(station: &LocalStation, path: &str) -> T {
    let reply = station.request_at("GET", path, None, EPOCH);
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    serde_json::from_slice(&reply.body)
        .unwrap_or_else(|e| panic!("{path} does not decode with the UI type: {e}"))
}

fn frames(station: &LocalStation, wall: i64) -> Vec<WsInMsg> {
    station
        .frames(wall)
        .iter()
        .map(|f| {
            serde_json::from_str(f).unwrap_or_else(|e| panic!("frame {f:.80} does not decode: {e}"))
        })
        .collect()
}

#[test]
fn demo_routes_decode_with_the_live_dashboard_types() {
    let station = LocalStation::new(demo::session(0), EPOCH);
    let layout: LayoutConfig = decode(&station, "/api/layout");
    assert!(!layout.data_tab.tabs.is_empty());
    assert!(!layout.state_tab.states.is_empty());
    // The vehicle bindings a station names in its layout are answered too.
    assert_eq!(
        layout.gps.as_ref().map(|gps| gps.data_types.clone()),
        Some(vec!["GPS_DATA".to_string()])
    );
    assert!(
        layout
            .watch_items
            .iter()
            .any(|item| item.id == "loadcell_mass"
                && item.channels[0].data_type == "LOADCELL_50_WEIGHT_KG")
    );
    assert!(
        layout
            .actions_tab
            .controls
            .iter()
            .any(|c| c.cmd == "ToggleChecklistInterlock")
    );
    assert_eq!(layout.actions_tab.fill_target_fluids.len(), 2);
    let boards: types::BoardStatusMsg = decode(&station, "/api/boards");
    assert_eq!(boards.boards.len(), 7);
    assert!(
        boards
            .boards
            .iter()
            .all(|b| b.seen && b.age_ms.is_some_and(|a| a <= 1_000)),
        "every demo board is fresh"
    );
    let (state, detail) = decode::<FlightStateReply>(&station, "/flightstate").into_parts();
    assert_eq!(state, "Fill", "the network state, as a station reports it");
    assert_eq!(detail.unwrap().fill_phase.as_deref(), Some("NitrousFill"));
    let recent: Vec<types::TelemetryRow> =
        decode(&station, "/api/recent?display=true&max_rows=12000");
    assert!(recent.len() > 100);
    assert!(
        recent
            .iter()
            .all(|r| r.timestamp_ms <= EPOCH && r.timestamp_ms >= EPOCH - demo::OPEN_AT_MS),
        "history is the scenario so far, stamped as received"
    );
    let alerts: Vec<AlertMsg> = decode(&station, "/api/alerts?minutes=20");
    assert_eq!(alerts.len(), 2, "the warnings raised before the demo opens");
    let recordings: Vec<vehicle_replay::Recording> = decode(&station, "/api/recordings");
    assert_eq!(recordings.len(), 1);
    let replay: Value = decode(&station, "/api/recordings/demo-flight.db/replay/export");
    assert_eq!(replay["format"], "seds-replay");
    let session: crate::auth::SessionStatus = decode(&station, "/api/auth/session");
    assert!(
        session.permissions.view_data && session.permissions.send_commands && session.anonymous
    );
    assert_eq!(session.station_name.as_deref(), Some("Demo rocket"));
    let policy: ActionPolicyMsg = decode(&station, "/api/action_policy");
    assert!(
        policy
            .controls
            .iter()
            .any(|c| c.cmd == "Launch" && c.enabled),
        "the layout's actions are offered"
    );
    let _: types::NetworkTopologyMsg = decode(&station, "/api/network_topology");
    assert!(station.request("GET", "/api/calibration", None).ok());
    let missing = station.request("GET", "/api/firmware/targets", None);
    assert_eq!(missing.status, 404, "unserved routes are not invented");
}

#[test]
fn the_clock_pushes_station_frames_in_order() {
    let station = LocalStation::new(demo::session(0), EPOCH);
    assert!(
        frames(&station, EPOCH)
            .iter()
            .any(|f| matches!(f, WsInMsg::BoardStatus(_)))
    );
    // 40 s on: the fill completes, the station arms and Launch is pressed.
    let later = frames(&station, EPOCH + 40_000);
    let rows: usize = later
        .iter()
        .map(|f| match f {
            WsInMsg::TelemetryBatch(rows) => rows.len(),
            _ => 0,
        })
        .sum();
    assert!(rows > 500, "{rows} rows in 40 s");
    let batches: Vec<&Vec<types::TelemetryRow>> = later
        .iter()
        .filter_map(|f| match f {
            WsInMsg::TelemetryBatch(rows) => Some(rows),
            _ => None,
        })
        .collect();
    assert!(
        batches
            .iter()
            .flat_map(|b| b.iter())
            .all(|r| r.timestamp_ms > EPOCH && r.timestamp_ms <= EPOCH + 40_000),
        "rows are stamped as received now"
    );
    assert!(
        later
            .iter()
            .any(|f| matches!(f, WsInMsg::FlightState(m) if m.state == "Launch"))
    );
    assert!(later.iter().any(|f| matches!(f, WsInMsg::MissionPhase(p) if p.phase == crate::telemetry_dashboard::mission_phase::Phase::Launch)),
        "the operator phase the dashboard's phase profiles follow");
    // In flight: the FC's detailed phase rides along as detail, never a retired state name.
    let flying = frames(&station, EPOCH + 60_000);
    assert!(flying.iter().any(|f| matches!(f, WsInMsg::FlightState(m) if m.state == "InFlight" && m.detail.fc_phase.as_ref().is_some_and(|p| p.label == "Ascent" || p.label == "Coast"))));
    assert!(flying.iter().any(|f| matches!(f, WsInMsg::MissionPhase(p) if p.phase == crate::telemetry_dashboard::mission_phase::Phase::InFlight)));
    assert!(
        frames(&station, EPOCH + 40_000)
            .iter()
            .all(|f| !matches!(f, WsInMsg::TelemetryBatch(_))),
        "nothing is sent twice"
    );
    // Ten times faster: 10 s of wall time covers 100 s of the scenario.
    station.set_speed(10.0, false, EPOCH + 40_000);
    assert_eq!(
        station.playback(EPOCH + 50_000).position,
        demo::OPEN_AT_MS + 140_000
    );
    // The demo loops; a replay stops at its end.
    assert_eq!(
        station.playback(EPOCH + 90_000).position,
        (demo::OPEN_AT_MS + 40_000 + 500_000) % demo::LOOP_MS
    );
    let replay = LocalStation::new(bundle::open("flight.gsreplay", BUNDLE).unwrap(), EPOCH);
    let end = replay.session.end_ms();
    assert_eq!(replay.playback(EPOCH + 10_000_000).position, end);
    assert!(replay.playback(EPOCH + 10_000_000).paused);
    replay.seek(replay.session.start_ms() + 60_000, EPOCH);
    assert_eq!(
        replay.playback(EPOCH).position,
        replay.session.start_ms() + 60_000
    );
    let recent: Vec<types::TelemetryRow> = decode(&replay, "/api/recent");
    assert!(
        !recent.is_empty() && recent.iter().all(|r| r.timestamp_ms <= EPOCH),
        "history up to the new position"
    );
    assert!(recent.iter().any(|r| r.timestamp_ms > EPOCH - 1_000));
}

/// A hidden page holds the demo still: no rows are simulated or pushed while
/// it is hidden, and on return it carries on from where it stopped (no
/// burst of the hidden time's rows). An operator's pause stays a pause.
#[test]
fn a_hidden_page_holds_playback_still() {
    let station = LocalStation::new(demo::session(0), EPOCH);
    frames(&station, EPOCH + 1_000);
    let at_hide = station.playback(EPOCH + 1_000).position;
    assert!(station.hold_hidden(EPOCH + 1_000));
    // Ten minutes hidden.
    assert_eq!(
        station.playback(EPOCH + 601_000).position,
        at_hide,
        "the clock stood still"
    );
    assert!(
        frames(&station, EPOCH + 601_000)
            .iter()
            .all(|f| !matches!(f, WsInMsg::TelemetryBatch(_))),
        "nothing simulated while hidden"
    );
    station.resume_shown(EPOCH + 601_000);
    let shown = frames(&station, EPOCH + 602_000);
    let rows: usize = shown
        .iter()
        .map(|f| match f {
            WsInMsg::TelemetryBatch(rows) => rows.len(),
            _ => 0,
        })
        .sum();
    assert!(
        rows > 0 && rows < 200,
        "one second of rows after showing, not ten minutes: {rows}"
    );
    assert_eq!(station.playback(EPOCH + 602_000).position, at_hide + 1_000);
    // Paused by the operator: hiding and showing leaves it paused.
    station.set_speed(1.0, true, EPOCH + 602_000);
    assert!(!station.hold_hidden(EPOCH + 603_000));
    assert!(station.playback(EPOCH + 700_000).paused);
}

#[test]
fn commands_and_writes_are_answered_here_and_never_sent() {
    let station = LocalStation::new(demo::session(0), EPOCH);
    station.command(r#"{"cmd":"Launch"}"#);
    let acks: Vec<String> = frames(&station, EPOCH)
        .into_iter()
        .filter_map(|f| match f {
            WsInMsg::Notification(n) => Some(n.message),
            _ => None,
        })
        .collect();
    assert_eq!(
        acks,
        ["Demo: “Launch” acknowledged. Nothing was sent; no station is connected."]
    );
    for (method, path) in [
        ("POST", "/api/command"),
        ("POST", "/api/calibration"),
        ("PUT", "/api/layout"),
        ("DELETE", "/api/recordings/x"),
        ("PATCH", "/api/fill_targets"),
    ] {
        let reply = station.request(method, path, Some(br#"{"cmd":"Dump"}"#));
        assert_eq!(reply.status, 409, "{method} {path} is refused, not applied");
        assert!(reply.text().contains("Nothing was sent"));
    }
    // The `POST /api/command` body names the command too: a bare string or
    // `{"command"}`.
    for body in [&br#""Abort""#[..], br#"{"command":"Abort","confirm":"x"}"#] {
        let reply = station.request("POST", "/api/command", Some(body));
        assert_eq!(reply.status, 409);
        assert!(reply.text().contains("“Abort”"), "{}", reply.text());
    }
    let replay = LocalStation::new(
        replay_file::open(
            "f.json",
            include_str!("../../../tests/fixtures/offline-flight.json"),
        )
        .unwrap(),
        EPOCH,
    );
    replay.command(r#"{"cmd":"Abort"}"#);
    let acks: Vec<String> = frames(&replay, EPOCH)
        .into_iter()
        .filter_map(|f| match f {
            WsInMsg::Notification(n) => Some(n.message),
            _ => None,
        })
        .collect();
    assert_eq!(acks, ["Replay is read-only: “Abort” was not sent."]);
    assert!(
        replay
            .request("POST", "/api/fill_targets", None)
            .text()
            .contains("read-only")
    );
}

#[test]
fn selecting_a_local_station_reroutes_and_releases_everything() {
    use crate::telemetry_dashboard::{UrlConfig, persist, station_link};
    let before = live_sessions();
    persist::set_string("local-station-test-key", "station");
    {
        let station = std::rc::Rc::new(LocalStation::new(demo::session(0), EPOCH));
        let _selected = station_link::LocalSelection::install(station.clone());
        assert!(station_link::is_local());
        assert_eq!(UrlConfig::base_http(), station_link::LOCAL_BASE);
        assert_eq!(
            station_link::request("GET", "/flightstate", None)
                .unwrap()
                .status,
            200
        );
        assert!(
            station_link::request_url("GET", "https://elsewhere/api/layout", None).is_none(),
            "only the local base is answered"
        );
        persist::set_string("local-station-test-key", "demo");
        assert_eq!(
            persist::get_string("local-station-test-key").as_deref(),
            Some("demo"),
            "the dashboard sees its own writes"
        );
        assert!(
            station_link::native_local_tile(10, 1, 1).is_some_and(|t| t.is_none()),
            "the map never asks a station for tiles"
        );
    }
    assert!(!station_link::is_local());
    assert!(station_link::request("GET", "/flightstate", None).is_none());
    assert_eq!(
        persist::get_string("local-station-test-key").as_deref(),
        Some("station"),
        "stored preferences are untouched"
    );
    assert!(station_link::native_local_tile(10, 1, 1).is_none());
    assert_eq!(
        live_sessions(),
        before,
        "the station and its rows are freed"
    );
    persist::_remove("local-station-test-key");
}

#[test]
fn the_demo_scenario_is_consistent() {
    let s = demo::session(EPOCH);
    let order: Vec<&str> = s.states.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(
        order,
        [
            "Idle",
            "PreFill",
            "NitrogenFill",
            "NitrousFill",
            "Armed",
            "Launch",
            "Ascent",
            "Coast",
            "Descent",
            "Landed"
        ]
    );
    let v = |ty: &str, index: usize, at: i64| {
        s.latest(ty, None, at)
            .and_then(|r| r.values[index])
            .unwrap()
    };
    let m_open = v("LOADCELL_50_WEIGHT_KG", 0, demo::OPEN_AT_MS);
    assert!(
        (5.0..10.5).contains(&m_open),
        "the demo opens partway through the fill: {m_open}"
    );
    assert!((10.3..10.6).contains(&v("LOADCELL_50_WEIGHT_KG", 0, 120_000)));
    assert!(v("OX_TANK_PRESSURE", 0, 120_000) > 700.0);
    assert!(
        v("BAROMETER_DATA", 0, 120_000).abs() < 2.0,
        "on the pad before launch"
    );
    let apogee = s
        .samples
        .iter()
        .filter(|r| r.data_type == "BAROMETER_DATA")
        .filter_map(|r| r.values[0])
        .fold(0.0f32, f32::max);
    assert!(
        (3_000.0..3_100.0).contains(&apogee),
        "nominal 10k ft flight: {apogee} m"
    );
    assert!(
        v("LOADCELL_50_WEIGHT_KG", 0, 200_000).abs() < 0.1,
        "tank empty after the burn"
    );
    assert_eq!(s.state_at(170_000), "Descent");
    // Valve states agree with the phase.
    let valves = s.latest("VALVE_STATE", None, 60_500).unwrap();
    assert_eq!(valves.values[5], Some(1.0), "nitrous open while filling");
    let valves = s.latest("VALVE_STATE", None, 120_000).unwrap();
    assert!(
        valves.values[..6].iter().all(|v| *v == Some(0.0)),
        "armed: outputs closed"
    );
    assert!(
        s.samples
            .iter()
            .all(|r| r.values.iter().flatten().all(|v| v.is_finite()))
    );
    assert!(s.track(demo::LOOP_MS).len() > 400);
}

#[test]
fn sessions_are_counted_and_released() {
    let before = live_sessions();
    let s = demo::session(EPOCH);
    let r = replay_file::open(
        "f.json",
        include_str!("../../../tests/fixtures/offline-flight.json"),
    )
    .unwrap();
    assert_eq!(live_sessions(), before + 2);
    drop((s, r));
    assert_eq!(live_sessions(), before);
}

#[test]
fn replay_files_open_in_every_mode_and_degrade_without_config() {
    let text = include_str!("../../../tests/fixtures/offline-flight.json");
    let mut file: Value = serde_json::from_str(text).unwrap();
    for (context, expected) in [
        (json!({"recorded_mode": "normal"}), Mode::Flight),
        (json!({"recorded_mode": "test_fire"}), Mode::TestFire),
        (
            json!({"recorded_mode": "integrated_ground_test", "igt": true}),
            Mode::GroundTest,
        ),
        (json!({"recorded_mode": "hitl", "hitl": true}), Mode::Hitl),
        (json!({"recorded_mode": "normal", "hitl": true}), Mode::Hitl),
    ] {
        file["replay_context"] = context;
        let s = replay_file::open("r.json", &file.to_string()).unwrap();
        assert_eq!(s.mode, expected);
        assert_eq!(
            s.replay_document.as_ref().unwrap()["mode"],
            s.mode.player_mode()
        );
    }
    // An older file: no layout, mode, boards or geometry.
    for field in [
        "layout",
        "view_config",
        "valve_mappings",
        "mode",
        "replay_context",
    ] {
        file.as_object_mut().unwrap().remove(field);
    }
    let s = replay_file::open("old.json", &file.to_string()).unwrap();
    assert!(s.boards.iter().any(|b| b.sender == "VB"));
    assert!(s.vehicle_geometry.is_none());
    assert!(s.notes.iter().any(|n| n.contains("generic rocket")));
    let document = s.replay_document.as_ref().unwrap();
    assert!(
        document["view_config"]["stages"].is_array()
            && document["valve_mappings"].is_array()
            && document["layout"].is_object(),
        "the 3D player gets the sections it requires"
    );
    assert!(
        replay_file::open("x.json", "{\"format\":\"csv\"}")
            .err()
            .unwrap()
            .contains("Not a SEDS replay")
    );
    assert!(
        replay_file::open(
            "x.json",
            "{\"format\":\"seds-replay\",\"version\":2,\"samples\":[]}"
        )
        .err()
        .unwrap()
        .contains("newer")
    );
    assert!(replay_file::open("x.json", "not json").is_err());
}

#[test]
fn replay_flight_state_rows_become_the_state_timeline() {
    let file = json!({"format": "seds-replay", "version": 1, "samples": [
        {"id": 1, "timestamp_ms": 1000, "sender_id": "FC", "data_type": "FLIGHT_STATE", "values": [6.0], "phase": null},
        {"id": 2, "timestamp_ms": 2000, "sender_id": "FC", "data_type": "FLIGHT_STATE", "values": [7.0], "phase": "Launch"},
        {"id": 3, "timestamp_ms": 2500, "sender_id": "FC", "data_type": "FLIGHT_STATE", "values": [7.0], "phase": "Launch"},
        {"id": 4, "timestamp_ms": 9000, "sender_id": "FC", "data_type": "FLIGHT_STATE", "values": [13.0]}
    ]});
    let s = replay_file::open("r.json", &file.to_string()).unwrap();
    assert_eq!(
        s.states,
        vec![
            (1000, "Armed".to_string()),
            (2000, "Launch".to_string()),
            (9000, "Landed".to_string())
        ]
    );
    assert_eq!(s.mode, Mode::Flight, "FC rows imply a flight");
}

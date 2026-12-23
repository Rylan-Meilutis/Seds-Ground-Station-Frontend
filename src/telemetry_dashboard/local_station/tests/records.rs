//! Flight prediction tabs, SD timelines, station records, review windows and firmware mode.
use super::*;

#[test]
fn the_flight_prediction_tabs_read_the_local_station() {
    // Demo: the phase-coloured track comes from the rows and the state timeline.
    let station = LocalStation::new(demo::session(0), EPOCH);
    let _ = station.frames(EPOCH + 120_000);
    let track: crate::telemetry_dashboard::map_3d::FlightTrack =
        serde_json::from_value(station.get_json_for_test("/api/flight_phases", EPOCH + 120_000))
            .unwrap();
    assert!(track.points.len() > 10);
    let phases: Vec<&str> = track.phases.iter().map(|p| p.phase.as_str()).collect();
    assert_eq!(phases.first(), Some(&"pad"));
    assert!(
        phases.contains(&"boost") && phases.contains(&"coast"),
        "{phases:?}"
    );
    assert!(
        track
            .points
            .iter()
            .all(|p| p.timestamp_ms <= EPOCH + 120_000),
        "stamped on the playback clock"
    );
    let plans: crate::telemetry_dashboard::flight_plans::PlanList =
        decode(&station, "/api/flight_plans");
    assert!(plans.plans.is_empty(), "the demo has no plans");
    let search: crate::telemetry_dashboard::recovery_search::Status =
        decode(&station, "/api/recovery_search");
    assert!(!search.active);
    let simulate = station.request("POST", "/api/los_prediction/simulate", Some(b"{}"));
    assert_eq!(
        simulate.status, 501,
        "a station computation, not a write to acknowledge"
    );
    assert_eq!(
        station
            .request(
                "GET",
                "/api/terrain/heightmap?lat=1&lon=2&extent_m=2000&size=129",
                None
            )
            .text()
            .contains("\"available\":false"),
        true
    );
}

/// The station's labelled events in the local port: an abort per Aborted
/// state (one per 5 s), the igniter attempts and the thrust fallback from the
/// messages, as GroundStation26's flight_phases emits them.
#[test]
fn the_local_flight_phases_carry_aborts_igniter_attempts_and_fallbacks() {
    let mut session = demo::session(0);
    session.alerts.push(Alert {
        t_ms: 40_000,
        warning: false,
        message: "Igniter fire attempt: Launch command sent; watching the igniter current for 16 s"
            .into(),
    });
    session.alerts.push(Alert {
        t_ms: 41_000,
        warning: true,
        message: "Thrust stream fallback: the FC is flying the predicted thrust curve for the rest of the flight".into(),
    });
    session.states.push((50_000, "Aborted".into()));
    session.states.push((51_000, "Aborted".into()));
    session.states.sort_by_key(|s| s.0);
    let station = LocalStation::new(session, EPOCH);
    let _ = station.frames(EPOCH + 120_000);
    let track: crate::telemetry_dashboard::map_3d::FlightTrack =
        serde_json::from_value(station.get_json_for_test("/api/flight_phases", EPOCH + 120_000))
            .unwrap();
    let labelled: Vec<(&str, &str)> = track
        .events
        .iter()
        .filter_map(|e| Some((e.kind.as_str(), e.label.as_deref()?)))
        .collect();
    assert_eq!(
        labelled,
        vec![
            ("igniter_attempt", "Igniter fire sent"),
            ("fallback", "Thrust fallback: predicted curve"),
            ("abort", "Abort"),
        ]
    );
    assert!(track.events.windows(2).all(|w| w[0].t_ms <= w[1].t_ms));
}

/// An SD-resolved recording's bundle: the resolved CSV is the recording's
/// CSV route, the rows as received answer the time range, and a bundle
/// without them (an older station's) says the range needs the station.
#[test]
fn an_sd_resolved_bundle_answers_both_timelines() {
    let session = bundle::open("sd.gsreplay", SD_BUNDLE).unwrap();
    let id = session.manifest.as_ref().unwrap()["source"]["recording"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        session.manifest.as_ref().unwrap()["sd"]["receipt_csv"]["included"],
        true
    );
    let station = LocalStation::new(session, EPOCH);
    let csv = station.request("GET", &format!("/api/recordings/{id}/csv"), None);
    assert!(csv.body.starts_with(b"id,received_timestamp_ms,source_timestamp_ms,sender_id,data_type,values_json,payload_json,canonical_utc_ms,provenance_json"));
    let sources: Value = decode(&station, &format!("/api/recordings/{id}/sd/sources"));
    let sha = sources["sources"][0]["file_sha256"]
        .as_str()
        .unwrap()
        .to_owned();
    let original = station.request(
        "GET",
        &format!("/api/recordings/{id}/sd/sources/{sha}"),
        None,
    );
    assert_eq!(original.status, 200, "the original SD file is bundled");
    assert!(
        original
            .body
            .starts_with(b"timestamp_ms,monotonic_ms,sensor")
    );
    let mut files = bundle::unzip(SD_BUNDLE).unwrap();
    files.remove("data/receipt_telemetry.csv");
    let older = exports::ExportInputs::from_bundle(
        &id,
        std::rc::Rc::new(files["data/telemetry.csv"].clone()),
        &files,
    );
    let snapshot: vehicle_replay::Snapshot =
        decode(&station, &format!("/api/recordings/{id}/replay"));
    let (code, message) = exports::answer(
        &older,
        &format!(
            "/api/recordings/csv?start_ms={}&end_ms={}",
            snapshot.start_ms.unwrap(),
            snapshot.end_ms.unwrap() + 1
        ),
    )
    .unwrap()
    .unwrap_err();
    assert_eq!(code, 501);
    assert!(message.contains("rows as received"), "{message}");
}

/// Station records a bundle carries (checklists, recovery history) are
/// served byte for byte under their routes, the bundled checklist document
/// replaces the empty one, and the demo station answers the same routes in
/// the station's shapes.
#[test]
fn station_records_are_served_from_the_bundle_and_by_the_demo() {
    let mut session = bundle::open("flight.gsreplay", BUNDLE).unwrap();
    let records = [
        ("/api/checklists", &br#"{"revision":7,"signoffs":[],"completion_events":[],"enforce_before_launch":true,"checklists":[]}"#[..], "application/json"),
        ("/api/checklists/export", br#"{"revision":7,"signoffs":[],"completion_events":[],"enforce_before_launch":true,"checklists":[]}"#, "application/json"),
        ("/api/checklists/export.csv", b"checklist_id,checklist_title,status,signed_by,signed_at_ms,signed_revision,content_digest,invalidated_at_ms,invalidation_reason\r\n", "text/csv"),
        ("/api/recovery/export.json", br#"{"version":1,"events":[]}"#, "application/json"),
        ("/api/recovery/export.csv", b"event_id,launch_session\r\n", "text/csv"),
    ];
    let empty = LocalStation::new(bundle::open("flight.gsreplay", BUNDLE).unwrap(), EPOCH);
    assert_eq!(
        empty
            .request("GET", "/api/recovery/export.csv", None)
            .status,
        404,
        "a bundle without records says so"
    );
    for (route, body, media_type) in records {
        session.routes.insert(
            route.to_owned(),
            RouteEntry {
                body: std::rc::Rc::new(body.to_vec()),
                media_type: media_type.to_owned(),
            },
        );
    }
    let station = LocalStation::new(session, EPOCH);
    for (route, body, _) in records {
        let reply = station.request("GET", route, None);
        assert_eq!(
            (reply.status, reply.body.as_slice()),
            (200, body),
            "{route}"
        );
    }
    let demo = LocalStation::new(demo::session(0), EPOCH);
    let document: Value = decode(&demo, "/api/checklists/export");
    assert_eq!(
        document,
        decode::<Value>(&demo, "/api/checklists"),
        "the export is the document the tab shows"
    );
    for key in [
        "revision",
        "signoffs",
        "completion_events",
        "enforce_before_launch",
        "checklists",
    ] {
        assert!(document.get(key).is_some(), "{key}");
    }
    let csv = demo
        .request("GET", "/api/checklists/export.csv", None)
        .text();
    assert!(csv.starts_with("checklist_id,checklist_title,status,signed_by,signed_at_ms,signed_revision,content_digest,invalidated_at_ms,invalidation_reason\r\n"));
    assert!(
        csv.contains("\"pad\",\"Pad checks (demo)\",unsigned,,,,,,\r\n")
            && csv.contains(",\"signed_off\","),
        "{csv}"
    );
    let recovery: Value = decode(&demo, "/api/recovery/export.json");
    assert_eq!(
        recovery["events"][0]["launch_session"],
        recovery["current"]["session"]
    );
    let csv = demo.request("GET", "/api/recovery/export.csv", None).text();
    assert!(csv.starts_with("event_id,launch_session,authority,clock_revision,t0_utc_ms,reached_utc_ms,t_relative_ms,actor,auth_session,station,primary_verified\r\n\"demo-recovery-1\""), "{csv}");
}

/// The station's custom-window reviews and review exports (`raster=false`)
/// of three bundles (GroundStation26 `contract_fixtures`,
/// `replay-bundle/review/requests.json`): the bundled flight recording, a
/// flight capture and a test-fire capture with its DAQ launch file and
/// applied plan. Offline answers are the same bytes (summaries: the same JSON).
#[test]
fn offline_review_windows_equal_the_station_byte_for_byte() {
    // The station's clock while it answered (contract_fixtures `T0`).
    const STATION_NOW: i64 = 1_767_225_600_000;
    let open = |name: &str, bytes: &[u8]| {
        bundle::open(name, bytes)
            .unwrap()
            .exports
            .clone()
            .expect("a bundle answers exports")
    };
    let bundles = [
        ("flight", open("flight.gsreplay", BUNDLE)),
        (
            "flight_capture",
            open(
                "flight_capture.gsreplay",
                &export_fixture("review/flight_capture.gsreplay"),
            ),
        ),
        (
            "test_fire",
            open(
                "test_fire.gsreplay",
                &export_fixture("review/test_fire.gsreplay"),
            ),
        ),
    ];
    let requests: Value = serde_json::from_slice(&export_fixture("review/requests.json")).unwrap();
    let mut compared = 0;
    for request in requests.as_array().unwrap() {
        let path = request["path"].as_str().unwrap();
        let inputs = &bundles
            .iter()
            .find(|(name, _)| request["bundle"] == *name)
            .unwrap()
            .1;
        let answer = exports::answer_at(inputs, path, STATION_NOW)
            .unwrap_or_else(|| panic!("{path} is answered offline"));
        let status = request["status"].as_u64().unwrap() as u16;
        match answer {
            Ok(file) => {
                assert_eq!(
                    status, 200,
                    "{path}: the station answered {status} {}",
                    request["body"]
                );
                let file_name = request["file"].as_str().unwrap();
                let expected = export_fixture(file_name);
                if file_name.ends_with(".json") {
                    let ours: Value = serde_json::from_slice(&file.bytes).unwrap();
                    assert_eq!(
                        ours,
                        serde_json::from_slice::<Value>(&expected).unwrap(),
                        "{path}: review differs from {file_name}"
                    );
                } else {
                    if file.bytes != expected {
                        let ours =
                            crate::telemetry_dashboard::local_station::bundle::unzip(&file.bytes)
                                .unwrap();
                        let theirs =
                            crate::telemetry_dashboard::local_station::bundle::unzip(&expected)
                                .unwrap();
                        for (name, station) in &theirs {
                            let mine = ours.get(name).cloned().unwrap_or_default();
                            if &mine != station {
                                let at = mine
                                    .iter()
                                    .zip(station.iter())
                                    .position(|(a, b)| a != b)
                                    .unwrap_or(mine.len().min(station.len()));
                                let show = |b: &[u8]| {
                                    String::from_utf8_lossy(
                                        &b[at.saturating_sub(200).min(b.len())
                                            ..(at + 300).min(b.len())],
                                    )
                                    .into_owned()
                                };
                                panic!(
                                    "{path}: {name} differs at byte {at}\n--- offline\n{}\n--- station\n{}",
                                    show(&mine),
                                    show(station)
                                );
                            }
                        }
                        assert_eq!(
                            ours.keys().collect::<Vec<_>>(),
                            theirs.keys().collect::<Vec<_>>(),
                            "{path}: entries"
                        );
                        panic!(
                            "{path}: entries equal but the archive bytes differ from {file_name}"
                        );
                    }
                    assert_eq!(file.content_type, "application/zip");
                }
            }
            Err((code, message)) => {
                assert_eq!(
                    (code, message.as_str()),
                    (status, request["body"].as_str().unwrap_or_default()),
                    "{path}"
                );
            }
        }
        compared += 1;
    }
    assert!(compared >= 12, "{compared} requests");
}

/// Firmware, mode and the live review answer from what the session holds;
/// live-only panels and missing settings say why in words.
#[test]
fn firmware_mode_and_review_are_answered_from_the_session() {
    use crate::telemetry_dashboard::{
        flight_review_view::LiveReview, station_mode, station_mode_contract::Snapshot,
    };
    let demo = LocalStation::new(demo::session(0), EPOCH);
    let id = demo.recording_id().unwrap();
    let firmware: Value = decode(
        &demo,
        &format!(
            "/api/recordings/{}/firmware",
            station::percent_component(&id)
        ),
    );
    let boards = firmware["boards"].as_array().unwrap();
    assert_eq!(boards.len(), 7);
    assert!(boards.iter().all(
        |b| b["firmware"]["describe"].is_string() && b["health"]["reports"].as_u64() > Some(0)
    ));
    let snapshot = Snapshot::decode(decode::<Value>(&demo, "/api/station-modes"))
        .expect("a valid mode capability");
    assert!(
        !snapshot.change_supported
            && snapshot
                .reason
                .as_deref()
                .is_some_and(|r| r.contains("needs a Ground Station"))
    );
    let mode: Value = decode(&demo, "/api/station_mode");
    assert!(
        station_mode::description(&mode, false).contains("Normal"),
        "{}",
        station_mode::description(&mode, false)
    );
    let review: LiveReview = decode(&demo, "/api/flight_review/live");
    assert!(review.flight.is_none() && review.show_flight);
    let reply = demo.request_at("GET", "/api/gse/config", None, EPOCH);
    assert_eq!(
        (
            reply.status,
            reply
                .text()
                .starts_with("Demo mode has no station settings")
        ),
        (404, true)
    );

    let replay = LocalStation::new(bundle::open("flight.gsreplay", BUNDLE).unwrap(), EPOCH);
    let id = replay.recording_id().unwrap();
    let firmware: Value = decode(
        &replay,
        &format!(
            "/api/recordings/{}/firmware",
            station::percent_component(&id)
        ),
    );
    assert!(
        firmware["identity_note"].is_string(),
        "hardware recordings say why there is no build"
    );
    assert_eq!(
        firmware["boards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["sender_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["FC", "PB", "VB"]
    );
    let review: LiveReview = decode(&replay, "/api/flight_review/live");
    assert!(review.flight.is_some(), "the recording's flight summary");
    assert_eq!(review.latest_capture_id.as_deref(), Some(id.as_str()));
    for route in [
        "/api/gse/config",
        "/api/fill_targets",
        "/api/safety/about",
        "/api/fc/launch-site",
        "/api/station/parameters",
    ] {
        assert_eq!(
            replay.request_at("GET", route, None, EPOCH).status,
            200,
            "{route}: the station's settings at export"
        );
    }
    let reply = replay.request_at("GET", "/api/live_streams", None, EPOCH);
    assert_eq!(
        (reply.status, reply.text()),
        (404, "Live cameras need a Ground Station.".to_string())
    );
    assert_eq!(
        replay
            .request_at("GET", "/api/firmware/targets", None, EPOCH)
            .text(),
        "Flashing needs a station."
    );
    assert_eq!(
        replay.misses(),
        ["/api/firmware/targets", "/api/live_streams"],
        "only the live-only routes asked here were not served"
    );
}

/// A custom window's burn report carries the motor setup in the bundle's
/// review inputs (the capture's stamp, else the station's setup for the
/// recording's purpose) and, with no model, their `prediction_refusal` (null:
/// the prediction needs the station). A bundle from before those keys falls
/// back to the setup of its own review (`derived/flight_review.json`) and
/// that setup's refusal; one with neither gives no `motor_setup`.
#[test]
fn offline_review_takes_the_motor_setup_from_the_review_inputs() {
    const INPUTS: &str = "derived/review_inputs.json";
    const REVIEW: &str = "derived/flight_review.json";
    let requests: Value = serde_json::from_slice(&export_fixture("review/requests.json")).unwrap();
    let path = requests
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["file"] == "review/fire-burn-summary.json")
        .and_then(|r| r["path"].as_str())
        .unwrap()
        .to_owned();
    let bytes = export_fixture("review/test_fire.gsreplay");
    let bundled: Value = serde_json::from_slice(&bundle::unzip(&bytes).unwrap()[INPUTS]).unwrap();
    // The fixture capture has no stamp: the station's setup for its test_fire mode.
    assert_eq!(bundled["motor_setup"]["purpose"], "static_fire");
    let report = |inputs: Option<(Value, Value)>, review: Option<Value>| -> Value {
        let mut files = bundle::unzip(&bytes).unwrap();
        let mut doc = bundled.clone();
        let fields = doc.as_object_mut().unwrap();
        fields.remove("motor_setup");
        fields.remove("prediction_refusal");
        if let Some((setup, refusal)) = inputs {
            fields.insert("motor_setup".into(), setup);
            fields.insert("prediction_refusal".into(), refusal);
        }
        files.insert(INPUTS.into(), serde_json::to_vec(&doc).unwrap());
        files.remove(REVIEW);
        if let Some(review) = review {
            files.insert(REVIEW.into(), serde_json::to_vec(&review).unwrap());
        }
        let csv = std::rc::Rc::new(files["data/telemetry.csv"].clone());
        let manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
        let recording = manifest["source"]["recording"].as_str().unwrap();
        let inputs = exports::ExportInputs::from_bundle(recording, csv, &files);
        let file = exports::answer_at(&inputs, &path, 0).unwrap().unwrap();
        let review: Value = serde_json::from_slice(&file.bytes).unwrap();
        review["motor"]["report"].clone()
    };
    let needs = "The motor prediction of a custom window needs the station: a replay bundle carries no motor model.";
    let stamp = serde_json::json!({
        "provider": "flightforge", "provider_label": "FlightForge 1.5.0",
        "motor": {"name": "a.motor", "sha256": "0123456789abcdef"},
        "grain": "g", "grain_label": "G", "grain_source": "setting",
        "purpose": "static_fire", "motor_source": "setting",
        "motor_reason": "set by someone", "refusal": "stamped refusal"
    });
    let mut expected = stamp.clone();
    expected["motor"]["sha256_short"] = "0123456789ab".into();
    let review = serde_json::json!({"motor": {"report": {"motor_setup": stamp}}});

    // The review inputs win over the bundle's review; the reason is the
    // station's refusal for the purpose, not the stamp's.
    let given = report(
        Some((stamp.clone(), "provider refusal".into())),
        Some(serde_json::json!({})),
    );
    assert_eq!(given["motor_setup"], expected);
    assert_eq!(given["predicted_unavailable"], "provider refusal");
    assert!(
        given["flags"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f != "motor_setup_mismatch")
    );
    // The station could have predicted: offline it needs the station.
    let given = report(Some((stamp.clone(), Value::Null)), None);
    assert_eq!(given["motor_setup"], expected);
    assert_eq!(given["predicted_unavailable"], needs);

    // An older bundle: its review's setup and that setup's refusal.
    let older = report(None, Some(review));
    assert_eq!(older["motor_setup"], expected);
    assert_eq!(older["predicted_unavailable"], "stamped refusal");
    let none = report(None, None);
    assert!(none.get("motor_setup").is_none(), "{}", none["motor_setup"]);
    assert_eq!(none["predicted_unavailable"], needs);
}

//! Replay bundles: opening, verification, plans, search tracks and terrain.
use super::*;

pub(super) const BUNDLE: &[u8] =
    include_bytes!("../../../../tests/fixtures/backend-contract/replay-bundle/flight.gsreplay");

pub(super) const STATION_CSV: &[u8] =
    include_bytes!("../../../../tests/fixtures/backend-contract/replay-bundle/flight.csv");

/// An SD-resolved recording's bundle (GroundStation26 `contract_fixtures_sd`).
pub(super) const SD_BUNDLE: &[u8] =
    include_bytes!("../../../../tests/fixtures/backend-contract/replay-bundle/sd.gsreplay");

#[test]
fn a_station_bundle_opens_with_everything_and_exports_the_station_csv() {
    let s = bundle::open("flight.gsreplay", BUNDLE).unwrap();
    assert_eq!(s.mode, Mode::Flight);
    assert_eq!(s.samples.len(), 601);
    assert!(s.layout["state_tab"].is_object(), "layout from the bundle");
    assert!(
        s.vehicle_geometry.is_some(),
        "vehicle geometry from the bundle"
    );
    assert!(
        s.boards.iter().any(|b| b.sender == "FC" && b.label != "FC"),
        "board names from the bundle"
    );
    assert!(s.track(i64::MAX).len() > 100);
    // The flight replay player gets the backend track, the flight review and the predicted flag.
    let extras = &s.replay_document.as_ref().unwrap()["replay_extras"];
    assert!(
        extras["trajectory"]["points"]
            .as_array()
            .is_some_and(|p| p.len() > 100)
    );
    assert!(extras["flight_review"]["flight"]["events"].is_array());
    assert_eq!(extras["manifest"]["predicted"], false);
    assert!(
        extras["flight_plan"].is_null(),
        "a recording bundle carries no plan"
    );
    // Round trip: the CSV exported offline is the station's own CSV export of the recording.
    assert_eq!(s.csv.as_deref().map(Vec::as_slice), Some(STATION_CSV));
    assert!(std::str::from_utf8(STATION_CSV).unwrap().starts_with("id,"));
    assert_eq!(s.manifest.as_ref().unwrap()["version"], 1);
    // Served as the station served it: the recording's CSV route and its snapshots.
    let station = LocalStation::new(s, EPOCH);
    let id = station.session.manifest.as_ref().unwrap()["source"]["recording"]
        .as_str()
        .unwrap()
        .to_string();
    let csv = station.request("GET", &format!("/api/recordings/{id}/csv"), None);
    assert_eq!(csv.body, STATION_CSV);
    for route in [
        "/api/calibration",
        "/api/diagrams",
        "/api/vehicle/geometry",
        &format!("/api/recordings/{id}/replay/export"),
    ] {
        assert!(
            station.request("GET", route, None).ok(),
            "{route} from the bundle"
        );
    }
    let recordings: Vec<vehicle_replay::Recording> = decode(&station, "/api/recordings");
    assert_eq!(recordings[0].id, id);
    // Replay windows are computed from the rows, paged by id like the station.
    let snapshot: vehicle_replay::Snapshot =
        decode(&station, &format!("/api/recordings/{id}/replay"));
    let mid = (snapshot.start_ms.unwrap() + snapshot.end_ms.unwrap()) / 2;
    let window: Value = decode(
        &station,
        &format!(
            "/api/recordings/{id}/replay/window?upper_id={}&after_id=0&start_ms={mid}&end_ms={}&types=%5B%22GPS_DATA%22%5D",
            snapshot.upper_id,
            snapshot.end_ms.unwrap()
        ),
    );
    let rows = window["rows"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.iter().all(|r| r["data_type"] == "GPS_DATA" && r["timestamp_ms"].as_i64().unwrap() >= mid));
    assert_eq!(
        window["seeds"].as_array().unwrap().len(),
        1,
        "the last fix before the window seeds it"
    );
    let store: Value = decode(&station, "/api/recordings/store");
    assert_eq!(store["legacy"][0]["id"], id.as_str());
}

#[test]
fn a_bundle_serves_its_phased_track_and_says_when_it_has_no_terrain() {
    let s = bundle::open("flight.gsreplay", BUNDLE).unwrap();
    let all: crate::telemetry_dashboard::map_3d::FlightTrack =
        serde_json::from_value(s.get("/api/flight_phases", i64::MAX / 4).unwrap()).unwrap();
    assert!(all.points.len() > 100);
    assert_eq!(
        all.phases
            .iter()
            .map(|p| p.phase.as_str())
            .collect::<Vec<_>>(),
        ["pad", "boost", "coast", "drogue", "landed"]
    );
    for point in &all.points {
        assert_eq!(point.phase.as_deref(), all.phase_at(point.timestamp_ms));
    }
    let boost = all.phases[1].start_ms;
    let early: crate::telemetry_dashboard::map_3d::FlightTrack =
        serde_json::from_value(s.get("/api/flight_phases", boost - s.epoch_ms).unwrap()).unwrap();
    assert!(early.points.iter().all(|p| p.timestamp_ms <= boost));
    assert_eq!(early.current_phase.as_deref(), Some("boost"));
    // The fixture station had no DEM: the bundle carries none and the route says so.
    assert!(s.terrain.is_none());
    assert_eq!(
        s.get("/api/terrain/heightmap", 0).unwrap()["available"],
        false
    );
    assert_eq!(s.manifest.as_ref().unwrap()["terrain"]["included"], false);
}

#[test]
fn bundles_are_verified_and_newer_versions_refused() {
    let mut files = bundle::unzip(BUNDLE).unwrap();
    assert!(bundle::verify(&files).is_ok());
    let mut tampered = files.clone();
    tampered.get_mut("data/telemetry.csv").unwrap().push(b'x');
    assert!(
        bundle::verify(&tampered)
            .err()
            .unwrap()
            .contains("does not match its manifest hash")
    );
    let mut manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    manifest["version"] = 2.into();
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec(&manifest).unwrap(),
    );
    assert!(
        bundle::verify(&files)
            .err()
            .unwrap()
            .contains("newer than this app understands")
    );
    manifest["format"] = "zip".into();
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec(&manifest).unwrap(),
    );
    assert!(
        bundle::verify(&files)
            .err()
            .unwrap()
            .contains("Not a ground-station replay bundle")
    );
    assert!(bundle::open("x.gsreplay", b"PK\x03\x04 not really").is_err());
    assert!(!bundle::is_bundle(b"{\"format\":\"seds-replay\"}"));
}

/// A stored (uncompressed) ZIP of `files` with a manifest listing their hashes.
pub(super) fn stored_bundle(mut manifest: serde_json::Value, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let hex = |b: &[u8]| {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>()
    };
    manifest["entries"] = files
        .iter()
        .map(|(p, d)| serde_json::json!({"path": p, "sha256": hex(d)}))
        .collect();
    let mut all: Vec<(String, Vec<u8>)> = vec![(
        "manifest.json".into(),
        serde_json::to_vec(&manifest).unwrap(),
    )];
    all.extend(files.iter().map(|(p, d)| (p.to_string(), d.clone())));
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in &all {
        let offset = out.len() as u32;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((all.len() as u16).to_le_bytes());
    out.extend((all.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0u8; 2]);
    out
}

/// A stored (uncompressed) ZIP of `files`, as a station writes one.
pub(super) fn stored_zip(files: &std::collections::BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let offset = out.len() as u32;
        let header = |sig: u32, central_entry: bool| {
            let mut h = sig.to_le_bytes().to_vec();
            if central_entry {
                h.extend(20u16.to_le_bytes());
            }
            h.extend(20u16.to_le_bytes());
            h.extend([0u8; 4]); // flags, method 0 (stored)
            h.extend([0u8; 8]); // time, date, crc32 (not checked by the reader)
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            if central_entry {
                h.extend([0u8; 6]); // comment, disk, internal attributes
                h.extend(0u32.to_le_bytes()); // external attributes
                h.extend(offset.to_le_bytes());
            }
            h
        };
        out.extend(header(0x0403_4b50, false));
        out.extend(name.as_bytes());
        out.extend(data);
        central.extend(header(0x0201_4b50, true));
        central.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[test]
fn a_flight_plan_bundle_is_labelled_predicted_and_carries_its_plan() {
    let plan: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/flight-predict-mock/plan.json"
    ))
    .unwrap();
    let replay = serde_json::json!({"format": "seds-replay", "version": 1, "mode": "flight", "predicted": true, "label": "Predicted: 8.5 kg nominal",
        "samples": [{"timestamp_ms": 1_767_225_600_000i64, "data_type": "GPS_DATA", "sender_id": "FC", "values": [31.758, -102.046, 890.0]},
                    {"timestamp_ms": 1_767_225_600_000i64, "data_type": "FLIGHT_STATE", "sender_id": "FC", "values": [7]}]});
    let manifest = serde_json::json!({"format": "gsreplay", "version": 1, "predicted": true, "label": "Predicted: 8.5 kg nominal", "source": {"flight_plan": plan["id"]}});
    let bytes = stored_bundle(
        manifest,
        &[
            ("replay.json", serde_json::to_vec(&replay).unwrap()),
            (
                "derived/flight_plan.json",
                serde_json::to_vec(&plan).unwrap(),
            ),
        ],
    );
    let session = bundle::open("plan.gsreplay", &bytes).unwrap();
    assert_eq!(
        session.predicted.as_deref(),
        Some("Predicted: 8.5 kg nominal")
    );
    assert!(session.provenance.starts_with("Predicted"));
    assert_eq!(session.plans.len(), 1);
    assert!(session.plans[0].map_overlay().is_some());
    assert_eq!(session.title, "Flight plan fp-1767225600000-1a2b3c4d");

    // A recording bundle with recent plans is not predicted; its plans are offered for comparison.
    let mut recording = replay.clone();
    recording["predicted"] = false.into();
    let manifest = serde_json::json!({"format": "gsreplay", "version": 1, "source": {"recording": "flight.db"}});
    let plans = serde_json::json!({"plans": [plan.clone(), plan]});
    let bytes = stored_bundle(
        manifest,
        &[
            ("replay.json", serde_json::to_vec(&recording).unwrap()),
            (
                "derived/flight_plans.json",
                serde_json::to_vec(&plans).unwrap(),
            ),
        ],
    );
    let session = bundle::open("flight.gsreplay", &bytes).unwrap();
    assert_eq!(session.predicted, None);
    assert_eq!(session.plans.len(), 1, "duplicate plan ids are dropped");
}

#[test]
fn a_bundle_with_recovery_search_tracks_serves_the_coverage_overlay() {
    let mut files = bundle::unzip(BUNDLE).unwrap();
    assert!(
        bundle::open("flight.gsreplay", BUNDLE)
            .unwrap()
            .recovery_search
            .is_none()
    );
    let search = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/backend-contract/recovery-search/stopped.json"
    ))
    .unwrap();
    files.insert("derived/recovery_search.json".into(), search);
    let bytes = stored_zip(&files);
    assert_eq!(
        bundle::unzip(&bytes).unwrap(),
        files,
        "the test writer round-trips"
    );
    let s = bundle::open("flight.gsreplay", &bytes).unwrap();
    let served = s
        .get("/api/recovery_search", s.end_ms())
        .expect("served like the station's route");
    assert_eq!(served["overlay"]["kind"], "search_coverage");
    let status: super::super::super::recovery_search::Status =
        serde_json::from_value(served).unwrap();
    assert!(!status.active);
    assert!(
        status.overlay["areas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["kind"] == "uncovered")
    );
}

#[test]
fn a_bundles_terrain_and_search_reach_the_flight_replay() {
    let mut files = bundle::unzip(BUNDLE).unwrap();
    let terrain = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/backend-contract/terrain/heightmap.json"
    ))
    .unwrap();
    let search = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/backend-contract/recovery-search/stopped.json"
    ))
    .unwrap();
    files.insert("terrain/heightmap.json".into(), terrain);
    files.insert("derived/recovery_search.json".into(), search);
    let s = bundle::open("flight.gsreplay", &stored_zip(&files)).unwrap();
    let extras = &s.replay_document.as_ref().unwrap()["replay_extras"];
    assert_eq!(extras["terrain"]["format"], "gs26.heightmap");
    assert!(
        extras["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["kind"] == "search_coverage")
    );
}

/// A bundle with the near grid and buildings (GroundStation's `?terrain=1`
/// beside its heightmap): the flight replay gets both, and the 3D map's
/// requests are answered from them offline.
#[test]
fn a_bundles_near_grid_and_buildings_reach_the_replay_and_the_map() {
    let mut files = bundle::unzip(BUNDLE).unwrap();
    let read = |name: &str| {
        std::fs::read(format!(
            "{}/tests/fixtures/backend-contract/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    let mut near: Value = serde_json::from_slice(&read("terrain/heightmap")).unwrap();
    near["extent_m"] = json!(500.0);
    files.insert("terrain/heightmap.json".into(), read("terrain/heightmap"));
    files.insert(
        "terrain/heightmap-near.json".into(),
        serde_json::to_vec(&near).unwrap(),
    );
    files.insert("buildings/area.json".into(), read("buildings/area-v2"));
    let s = bundle::open("flight.gsreplay", &stored_zip(&files)).unwrap();
    let extras = &s.replay_document.as_ref().unwrap()["replay_extras"];
    assert_eq!(extras["terrain_near"]["extent_m"], 500.0);
    assert_eq!(extras["buildings"]["encoding"], "gs26-bldg-v2-base64");
    let get = |path: &str| s.get(path, 0).unwrap();
    assert_eq!(
        get("/api/terrain/heightmap?lat=31.758&lon=-102.046&extent_m=2000&size=129")["extent_m"],
        2000.0
    );
    assert_eq!(
        get("/api/terrain/heightmap?lat=31.758&lon=-102.046&extent_m=500&size=129")["extent_m"],
        500.0,
        "the near grid's extent gets the near grid"
    );
    assert_eq!(
        get("/api/buildings?lat=42.7&lon=-77.19&encoding=gs26-bldg-v2")["appearance_tiles"],
        2
    );
    // Without them: the heightmap for any extent, and no buildings.
    let plain = bundle::open("flight.gsreplay", BUNDLE).unwrap();
    assert_eq!(plain.get("/api/buildings", 0).unwrap()["available"], false);
}

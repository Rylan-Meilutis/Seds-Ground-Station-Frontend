//! Backend contract fixtures: real GroundStation26 responses and websocket
//! frames, decoded here with the UI's own types.
//!
//! The backend writes them to `GroundStation26/backend/tests/contract-fixtures`
//! (its `contract_fixtures` test fails when they are stale). This repository
//! keeps a copy in `tests/fixtures/backend-contract`; set
//! `GS_CONTRACT_FIXTURES_DIR` to decode a backend checkout's files directly.
//! `scripts/check_backend_contract_fixtures.py` compares or refreshes the copy.
//! See `docs/backend-contract-tests.md`.
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(crate) const DIR_ENV: &str = "GS_CONTRACT_FIXTURES_DIR";

pub(crate) fn dir() -> PathBuf {
    std::env::var_os(DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("fixtures")
                .join("backend-contract")
        })
}

/// The fixture's JSON, e.g. `fixture("station-modes/snapshot")`.
pub(crate) fn fixture(name: &str) -> Value {
    let path = dir().join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "backend contract fixture {} unreadable: {e}",
            path.display()
        )
    });
    serde_json::from_str(&text).unwrap_or_else(|e| {
        panic!(
            "backend contract fixture {} is not JSON: {e}",
            path.display()
        )
    })
}

/// Decodes a fixture with a UI type, naming the fixture on failure.
pub(crate) fn decode<T: serde::de::DeserializeOwned>(name: &str) -> T {
    serde_json::from_value(fixture(name))
        .unwrap_or_else(|e| panic!("the UI cannot decode backend contract fixture {name}: {e}"))
}

/// Every fixture some UI test decodes. A fixture the backend adds must be
/// covered here too, so a new contract cannot go untested.
pub(crate) const COVERED: &[&str] = &[
    "action-policy/get",
    "alerts/ack",
    // alert_conditions.rs `backend_contract_condition_limits_match_the_station`.
    "alerts/condition-limits",
    "alerts/history-clear",
    "alerts/list",
    "auth/challenge",
    "auth/session-anonymous",
    "auth/session-operator",
    "board-abort/status-hitl",
    "board-recovery/status-operator",
    "board-recovery/status-viewer",
    "fc-estimator/get",
    // fire_archive_view.rs `decodes_the_archive_with_its_burn_phases`.
    "fire-archive/list",
    // live_activity/tests.rs: the lock-screen readings the station names.
    "layout/live-summary",
    // launch_weather/tests.rs `decodes_the_backend_fixtures`.
    "launch-weather/places",
    "launch-weather/view-archive-typed",
    "launch-weather/view-empty",
    "launch-weather/view-out-of-range",
    "live-prediction/record",
    "live-prediction/status",
    "flight-state/get-fill",
    // backend_contract_tests.rs `an_idle_station_clock_shows_its_countdown_length`.
    "launch-clock/get-idle",
    // Flight plans and loss-of-signal prediction: flight_plans.rs and
    // los_prediction.rs `decodes_the_backend_fixtures`.
    "flight-plans/bundle-manifest",
    "flight-plans/list",
    "flight-plans/plan",
    "flight-plans/run-forbidden",
    "los-prediction/idle",
    "los-prediction/simulate",
    // map_3d.rs: the live track, the recorded trajectory and terrain, with phases.
    "flight-phases/live",
    // sim_runs.rs and sim_run_form.rs: the Simulator's runs and the labelled events.
    "flight-phases/live-events",
    "sim/catalog",
    "sim/catalog-refused",
    // flight/sim_ff_new_flight_tests.rs: FlightForge's New flight form and a flight's full result.
    "sim/ff-new-flight",
    "sim/ff-new-flight-form",
    // flight/sim_progress.rs: the live progress of the station's simulations.
    "sim/progress",
    "sim/run-flight",
    "sim/run-ground-test",
    "sim/runs",
    // A whole-recording review's prediction accuracy (flight and test fire),
    // rendered by flight/prediction_accuracy_view_tests.rs.
    "flight-review/prediction-accuracy",
    "flight-review/prediction-accuracy-test-fire",
    // The load-cell FFT analysis (viewer, preview, refused and saved save,
    // the save request): flight/oscillation_view/tests.rs; a custom run, its
    // plan and a saved run: flight/oscillation_view/custom_tests.rs.
    "flight-review/oscillation",
    "flight-review/oscillation-preview",
    "flight-review/oscillation-save-refused",
    "flight-review/oscillation-saved",
    "flight-review/oscillation-settings.request",
    "flight-review/oscillation-fft",
    "flight-review/oscillation-fft.request",
    "flight-review/oscillation-runs",
    "flight-review/fft-plan",
    "flight-review/fft-plan.request",
    "network-diagnostics/fc-health-card",
    // backend_contract_tests.rs `link_health_decodes_and_covers_the_diagram_bindings`.
    "network-topology/link-health",
    "network-diagnostics/radio-tx-budget",
    "proximity/ignore",
    "proximity/status-active",
    "proximity/status-no-pad",
    "radio/link-stats",
    "radio/modem",
    // Opened with no station in offline_preview/tests.rs and local_station/tests.rs.
    "replay-export/flight",
    // With replay-bundle/flight.gsreplay and flight.csv: opened with no station
    // and its CSV export compared with the station's (local_station/tests.rs).
    // Recovery search (backend_contract_tests::recovery_search_*).
    "recovery-search/cleared",
    "recovery-search/cleared-own",
    "recovery-search/opt-in",
    "recovery-search/refused-clear-other-user",
    "recovery-search/refused-clear-viewer",
    "recovery-search/refused-not-opted-in",
    "recovery-search/refused-start-viewer",
    // searched_area_tests.rs and backend_contract_tests.rs: the merged layer.
    "recovery-search/searched-area",
    "recovery-search/started",
    "recovery-search/status",
    "recovery-search/stopped",
    "recovery-search/track-accepted",
    "recovery-search/track-duplicate",
    "replay-bundle/flight.manifest",
    "replay-trajectory/flight",
    // Saved flights and their best data source
    // (recorded_replay_controls.rs `station_flight_list_decodes_with_labels`).
    "replay-flights/list",
    // Recorded camera video and voice chat (`?video=1&voice=1`): the index
    // parses and media.gsreplay opens with every clip (local_station/media.rs).
    "replay-bundle/media.index",
    // The station's exports of the bundled recording and of a report-cases
    // recording, answered offline and compared (local_station/tests.rs).
    "replay-bundle/exports/cases-calibration-history",
    "replay-bundle/exports/cases-report-preview",
    "replay-bundle/exports/cases-report-preview-window",
    "replay-bundle/exports/flight-report-preview",
    "replay-bundle/exports/flight-report-preview-window",
    "replay-bundle/exports/requests",
    // An SD-resolved recording's bundle (its manifest is the one inside
    // sd.gsreplay) and the station's previews of it (local_station/tests.rs).
    "replay-bundle/sd.manifest",
    "replay-bundle/exports/sd-report-preview",
    "replay-bundle/exports/sd-report-preview-window",
    // Custom-window reviews and review exports of three bundles, answered
    // offline and compared (local_station/tests.rs).
    "replay-bundle/review/fire-burn-summary",
    "replay-bundle/review/flight-launch-summary",
    "replay-bundle/review/requests",
    // The station's Excel/PDF reports, compared with the ones built offline
    // (local_station/exports/document_tests.rs).
    "replay-bundle/exports/report-documents",
    "replay-bundle/exports/reports",
    "requests/gse-self-test-confirmation",
    "rrls/status",
    "rrls/status-relaying",
    // Settings > Ground Station station parameters
    // (settings/station_parameters/tests.rs).
    "settings-access/admin",
    "settings-access/confirmation",
    "settings-access/operator",
    "settings-access/viewer",
    "simulator/settings-operator",
    "simulator/settings-viewer",
    "station-parameters/audit",
    "station-parameters/list-operator",
    "station-parameters/list-viewer",
    "station-parameters/put-conflict",
    "station-parameters/put-forbidden",
    "station-parameters/put-invalid",
    "station-parameters/put-saved",
    "station-mode/status",
    // Saved-data replay view names and tabs (saved_replay/tests.rs).
    "replay-context/view-profiles",
    // Settings > Ground Station > Station pairing
    // (admin/station_pairing_admin.rs).
    "station-pairing/primary-attempt-failed",
    "station-pairing/primary-saved",
    "station-pairing/primary-show-code",
    "station-pairing/primary-show-code-viewer",
    "station-pairing/primary-unpaired",
    "station-pairing/rrls-failed",
    "station-pairing/rrls-joining",
    "station-modes/confirm-accepted",
    "station-modes/prepare-in-process",
    "station-modes/prepare-restart",
    "station-modes/snapshot",
    "station-modes/snapshot-after-switch",
    // Stream manager: studio_model.rs `station_studio_view_decodes...`.
    // GET /api/station/site (for FlightForge's own app; this app does not
    // show it): station_site_fixtures_place_the_station_or_say_why below.
    "station/site-configured",
    "station/site-gps",
    "station/site-none",
    "studio/program-scene",
    "studio/take",
    "studio/take.request",
    "studio/view",
    "terrain/heightmap",
    // map_3d.rs `buildings_route_decodes_with_and_without_a_bundle`.
    "buildings/area",
    "buildings/area-v2",
    // Opt-in cameras: live_stream_tab.rs `station_camera_listing_decodes...`.
    "cameras/live-streams",
    "cameras/start",
    "cameras/stop",
    "cameras/streams",
    "buildings/area-unavailable",
    // version_page.rs `station_credits_decode_and_list_map_data_first`.
    "credits/station",
    // definitions_version.rs `the_reply_matches_the_station_contract`.
    "definitions/version",
    // HTFP live ingest (an external board's contract): the shapes in
    // `htfp_live_ingest_fixtures_keep_their_shape` below; the status the UI's
    // stream card reads in data/live_ingest_status.rs.
    "integration/htfp-live-reply-busy",
    "integration/htfp-live-reply-chamber",
    "integration/htfp-live-reply-clock-skew",
    "integration/htfp-live-reply-invalid",
    "integration/htfp-live-reply-off",
    "integration/htfp-live-reply-ok",
    "integration/htfp-live-reply-role-contradiction",
    "integration/htfp-live-reply-stream-conflict",
    "integration/htfp-live-request",
    "integration/htfp-live-request-chamber",
    "integration/htfp-live-request-off",
    "integration/htfp-live-status",
    // The station-owned HTFP calibration and raw volts:
    // `htfp_calibration_fixtures_keep_their_shape` below.
    "integration/htfp-calibration",
    "integration/htfp-calibration-upload-reply",
    "integration/htfp-calibration-upload-reply-invalid",
    "integration/htfp-calibration-upload-request",
    "integration/htfp-live-reply-raw",
    "integration/htfp-live-request-raw",
    "integration/htfp-live-status-calibrated",
    "terrain/heightmap-unavailable",
    "terrain/status-empty",
    "vehicle/geometry",
    "websocket/action-policy",
    "websocket/alert-ack-state",
    "websocket/fc-estimator",
    "websocket/flight-state-in-flight",
    "websocket/resource",
    "websocket/resource-snapshot",
    "board-sd/upload-already",
    "board-sd/upload-invalid",
    "board-sd/upload-matched",
    "board-sd/upload-no-capture",
    "board-sd/upload-token-issued",
    "board-sd/upload-tokens",
    "board-sd/uploads",
    "pairing/claim-invalid",
    "pairing/claim-ok",
    "pairing/claim-rate-limited",
    "pairing/claim-request",
    "pairing/device-code-cancelled",
    "pairing/device-code-claimed",
    "pairing/device-code-created",
    "pairing/device-code-waiting",
    "pairing/device-kinds",
    "pairing/paired-upload-tokens",
    "websocket/station-mode-changed",
    "websocket/notification-igniter-fired",
    "notifications/igniter-fired",
    // Mission Live's trajectory (the programme page's JS): shapes in
    // `program_trajectory_fixtures_keep_their_shape` below; decoded by
    // tests/trajectory-path.test.mjs into the page's TrajectoryModel.
    "program/trajectory",
    "program/trajectory-two-stage",
    // Every label a watch can show (watch_companion::actions tests; the
    // watch label-fit tests in watch/apple and watch/wear read it too).
    "watch/action-labels",
];

fn json_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            json_files(root, &path, out);
        } else if path.extension().is_some_and(|e| e == "json") {
            let name = path.strip_prefix(root).unwrap().with_extension("");
            out.push(name.to_string_lossy().replace('\\', "/"));
        }
    }
}

#[test]
fn station_site_fixtures_place_the_station_or_say_why() {
    for (name, source) in [
        ("station/site-gps", "gps"),
        ("station/site-configured", "configured"),
    ] {
        let v = fixture(name);
        assert!(v["lat"].is_f64() && v["lon"].is_f64(), "{name}");
        assert_eq!(v["source"], source);
    }
    let none = fixture("station/site-none");
    assert!(none["site"].is_null());
    assert!(none["reason"].as_str().is_some_and(|r| !r.is_empty()));
}

#[test]
fn every_backend_contract_fixture_is_decoded_by_a_ui_test() {
    let root = dir();
    let mut found = Vec::new();
    json_files(&root, &root, &mut found);
    found.sort();
    let mut covered = COVERED.to_vec();
    covered.sort();
    assert_eq!(
        found,
        covered,
        "fixtures in {} and the UI's covered list differ; add a decoding test for each new fixture",
        root.display()
    );
}

/// The programme state's `trajectory` (GroundStation26
/// docs/backend/program-trajectory.md), drawn by station_ui's trajectory view.
#[test]
fn program_trajectory_fixtures_keep_their_shape() {
    for name in ["program/trajectory", "program/trajectory-two-stage"] {
        let reply = fixture(name);
        assert_eq!(reply["schema"], "gs26.program_trajectory", "{name}");
        assert_eq!(reply["version"], 1, "{name}");
        assert!(
            reply["cursor"].as_str().is_some_and(|c| c.contains('.')),
            "{name}"
        );
        assert!(reply["config"]["liftoff_altitude_m"].is_number(), "{name}");
        assert!(
            reply["config"]["stages"]
                .as_array()
                .is_some_and(|s| !s.is_empty()),
            "{name}"
        );
        let points = reply["points"].as_array().unwrap();
        assert!(
            points.iter().all(|p| p["t_ms"].is_u64()
                && p["lat"].is_number()
                && p["lon"].is_number()
                && p["track"].is_string()),
            "{name}"
        );
        assert!(
            reply["events"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["id"].is_string() && e["kind"].is_string()),
            "{name}"
        );
    }
    let one = fixture("program/trajectory");
    assert!(
        one["predicted"]["points"]
            .as_array()
            .is_some_and(|p| p.len() >= 2)
    );
    let kinds: Vec<_> = one["config"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["drogue", "main"]);
}

/// The station's HTFP live-ingest contract (GroundStation26
/// docs/integration/htfp-live-ingest.md). The UI shows HTFP rows through the
/// layout like any telemetry; these fixtures are checked for shape only.
#[test]
fn htfp_live_ingest_fixtures_keep_their_shape() {
    let request = fixture("integration/htfp-live-request");
    assert_eq!(request["schema"], "gs26.htfp-live.v1");
    assert_eq!(request["source"], "HTFP");
    assert!(request["samples"].as_array().is_some_and(|s| !s.is_empty()));
    let ok = fixture("integration/htfp-live-reply-ok");
    assert_eq!(ok["status"], "ok");
    assert!(ok["launch_clock"]["kind"].is_string());
    assert!(ok["tank_pressure_source"]["source"].is_string());
    for (name, code) in [
        ("integration/htfp-live-reply-busy", "busy"),
        ("integration/htfp-live-reply-clock-skew", "clock_skew"),
        ("integration/htfp-live-reply-invalid", "invalid_json"),
    ] {
        assert_eq!(fixture(name)["code"], code, "{name}");
    }
    let status = fixture("integration/htfp-live-status");
    assert_eq!(status["source"], "HTFP");
    assert!(status["totals"]["accepted"].is_u64());
    assert!(status["pressure_role"].is_string());
    assert!(status["chamber_pressure_source"]["source"].is_string());
    // Decoded by the UI's card: live_ingest_status.rs
    // `the_station_status_fixture_decodes_into_the_card`.
    assert!(status["chamber_stand_in"].is_boolean());
    // The HTFP PT as the chamber PT.
    let request = fixture("integration/htfp-live-request-chamber");
    assert_eq!(request["pressure_role"], "chamber");
    assert!(request["samples"][0]["chamber_psi"].is_number());
    // As the HTFP sends it: the tank flag agrees with the chamber role.
    assert_eq!(request["tank_pressure_disabled"], true);
    // The PT off: no role, the tank flag set, no pressure field.
    let off = fixture("integration/htfp-live-request-off");
    assert!(off.get("pressure_role").is_none_or(|r| r.is_null()));
    assert_eq!(off["tank_pressure_disabled"], true);
    let first = &off["samples"][0];
    assert!(first.get("tank_psi").is_none_or(|v| v.is_null()));
    assert!(first.get("chamber_psi").is_none_or(|v| v.is_null()));
    let reply = fixture("integration/htfp-live-reply-off");
    assert_eq!(reply["status"], "ok");
    assert_eq!(reply["tank_pressure_source"]["htfp"], "disabled_at_source");
    assert_eq!(
        reply["chamber_pressure_source"]["htfp"],
        "disabled_at_source"
    );
    let reply = fixture("integration/htfp-live-reply-chamber");
    assert_eq!(reply["chamber_pressure_source"]["source"], "htfp");
    assert_eq!(reply["tank_pressure_source"]["htfp"], "disabled_at_source");
    assert_eq!(
        fixture("integration/htfp-live-reply-role-contradiction")["code"],
        "pressure_role"
    );
    // A second HTFP client while the first streams: refused, retry later.
    let conflict = fixture("integration/htfp-live-reply-stream-conflict");
    assert_eq!(conflict["status"], "error");
    assert_eq!(conflict["code"], "stream_conflict");
    assert_eq!(conflict["retry_after_ms"], 2000);
    assert!(conflict["last_accepted_utc_ms"].is_null());
    assert!(conflict["launch_clock"]["kind"].is_string());
}

/// Raw volts and the station-owned HTFP calibration (GroundStation26
/// docs/integration/htfp-live-ingest.md section 2.6), shape only: the
/// calibration tab edits it through `/api/calibration/htfp` like any store.
#[test]
fn htfp_calibration_fixtures_keep_their_shape() {
    let calibration = fixture("integration/htfp-calibration");
    assert!(calibration["revision"].is_u64());
    for channel in ["htfp_kg1000", "htfp_kg50", "htfp_pt"] {
        let value = &calibration["channels"][channel];
        assert!(value.is_null() || value["fit"].is_object(), "{channel}");
    }
    assert!(calibration["channels"]["htfp_kg1000"]["linear"]["m"].is_number());
    let request = fixture("integration/htfp-live-request-raw");
    assert!(request["calibration_revision"].is_u64());
    let sample = &request["samples"][0];
    for field in ["kg1000_v", "kg50_v", "pt_v"] {
        assert!(sample[field].is_number(), "{field}");
    }
    assert!(sample.get("kg1000").is_none());
    let reply = fixture("integration/htfp-live-reply-raw");
    let features: Vec<&str> = reply["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f.as_str())
        .collect();
    for feature in ["raw_volts", "htfp_calibration", "htfp_calibration_upload"] {
        assert!(features.contains(&feature), "{feature}");
    }
    assert!(reply["htfp_calibration_revision"].is_u64());
    assert!(reply["pt_v_out_of_range"].is_u64());
    let status = fixture("integration/htfp-live-status-calibrated");
    assert_eq!(status["calibration_current"], true);
    assert!(status["value_sources"].is_array());
    let upload = fixture("integration/htfp-calibration-upload-request");
    assert!(upload["channels"].is_object());
    assert!(upload["base_revision"].is_u64());
    assert!(fixture("integration/htfp-calibration-upload-reply")["revision"].is_u64());
    assert_eq!(
        fixture("integration/htfp-calibration-upload-reply-invalid")["code"],
        "invalid_calibration"
    );
}

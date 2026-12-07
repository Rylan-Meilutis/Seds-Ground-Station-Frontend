use super::*;

fn mock(name: &str) -> LosState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/flight-predict-mock")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn parses_states_and_nulls() {
    let p = mock("los-predicting.json");
    assert!(p.shows_prediction());
    assert_eq!(p.label(), "Predicted: no signal");
    assert_eq!(p.map_overlay().unwrap().kind, "los_prediction");
    assert_eq!(p.landing.as_ref().unwrap().in_s, Some(140.0));
    let idle = mock("los-idle.json");
    assert!(!idle.shows_prediction());
    assert!(idle.map_overlay().is_none());
    assert_eq!(
        idle.settings,
        Settings {
            enabled: true,
            timeout_s: 5.0
        }
    );
    let resolved = mock("los-resolved.json");
    assert_eq!(resolved.comparison.as_ref().unwrap().error_m, Some(38.4));
    assert_eq!(resolved.history.len(), 1);
}

fn real(name: &str) -> LosState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/backend-contract/los-prediction")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn decodes_the_backend_fixtures() {
    let idle = real("idle.json");
    assert_eq!(idle.state, "idle");
    assert!(!idle.shows_prediction());
    assert_eq!(
        idle.settings,
        Settings {
            enabled: true,
            timeout_s: 5.0
        }
    );
    let sim = real("simulate.json");
    assert!(sim.simulated);
    assert_eq!(sim.label(), "Predicted: no signal");
    assert_eq!(
        sim.map_overlay()
            .unwrap()
            .markers
            .iter()
            .map(|m| m.kind.as_str())
            .collect::<Vec<_>>(),
        ["last_fix", "predicted_position", "landing"]
    );
    let rows = card_rows(&sim, Some((31.758, -102.046)), true);
    assert!(
        rows.iter()
            .any(|r| r.0 == "Predicted landing" && r.1.contains("from you"))
    );
    assert!(
        rows.iter()
            .any(|r| r.0 == "Since last fix" && r.1 == "12 s"),
        "{rows:?}"
    );
    // Station fallback for the landing point.
    let mut station = sim.clone();
    station.from_station = Some(FromStation {
        bearing_deg: 70.0,
        distance_m: 900.0,
        landing_bearing_deg: Some(91.0),
        landing_distance_m: Some(1200.0),
    });
    let rows = card_rows(&station, None, true);
    assert!(
        rows.iter()
            .any(|r| r.0 == "Predicted landing"
                && r.1.starts_with("1.20 km at 91° E from the station")),
        "{rows:?}"
    );
}

#[test]
fn bearing_and_distance_text() {
    assert_eq!(
        bearing_deg((0.0, 10.0), (1.0, 10.0)).map(|b| b.round()),
        Some(0.0)
    );
    assert_eq!(
        bearing_deg((0.0, 10.0), (0.0, 11.0)).map(|b| b.round()),
        Some(90.0)
    );
    assert_eq!(bearing_deg((0.0, 10.0), (0.0, 10.0)), None);
    // No bearing from or to (0, 0), a receiver without a fix.
    assert_eq!(bearing_deg((0.0, 0.0), (1.0, 0.0)), None);
    assert_eq!(bearing_deg((43.0, -78.8), (0.0, 0.0)), None);
    assert_eq!(cardinal(70.0), "ENE");
    assert_eq!(cardinal(359.0), "N");
    assert_eq!(distance_text(1500.0, true), "1.50 km");
    assert_eq!(distance_text(250.4, true), "250 m");
    assert_eq!(distance_text(1500.0, false), "0.93 mi");
    assert_eq!(seconds_text(140.0), "2 min 20 s");
    assert_eq!(seconds_text(12.3), "12 s");
    let station = FromStation {
        bearing_deg: 70.1,
        distance_m: 1500.0,
        ..Default::default()
    };
    assert_eq!(
        direction_text(None, (31.76, -102.03), Some(&station), true).unwrap(),
        "1.50 km at 70° ENE from the station"
    );
    let from_you = direction_text(
        Some((31.75, -102.05)),
        (31.75, -102.04),
        Some(&station),
        true,
    )
    .unwrap();
    assert!(from_you.ends_with("at 90° E from you"), "{from_you}");
    assert!(from_you.starts_with("946 m"), "{from_you}");
    assert_eq!(direction_text(None, (31.0, -102.0), None, true), None);
}

#[test]
fn card_rows_measure_from_the_viewer_and_fall_back_to_the_station() {
    let p = mock("los-predicting.json");
    let viewer = Some((31.75, -102.05));
    let rows = card_rows(&p, viewer, true);
    let get =
        |rows: &[(String, String)], k: &str| rows.iter().find(|r| r.0 == k).map(|r| r.1.clone());
    assert_eq!(get(&rows, "Since last fix").unwrap(), "12 s (FC GPS)");
    assert_eq!(
        get(&rows, "Predicted now").unwrap(),
        "1300 m above the pad, drogue descent"
    );
    assert!(
        get(&rows, "Predicted position")
            .unwrap()
            .contains("from you (±25 m)")
    );
    assert_eq!(get(&rows, "Time to landing").unwrap(), "2 min 20 s");
    assert!(
        get(&rows, "Predicted landing")
            .unwrap()
            .contains("from you (area 440 m × 180 m)")
    );
    assert!(get(&rows, "Your position").is_none());
    let rows = card_rows(&p, None, true);
    assert!(
        get(&rows, "Predicted position")
            .unwrap()
            .ends_with("from the station (±25 m)")
    );
    assert!(get(&rows, "Your position").is_some());
    let resolved = card_rows(&mock("los-resolved.json"), viewer, true);
    assert_eq!(
        get(&resolved, "Resolved").unwrap(),
        "a GPS fix came back; the prediction was off by 38 m"
    );
}

#[test]
fn simulate_body_uses_the_last_fix_previous_velocity_and_phase() {
    let track: Vec<TrackPoint> = vec![
        (0, 31.758, -102.046, 890.0),
        (10_000, 31.759, -102.046, 2890.0),
        (10_200, 31.759, -102.046, 2895.0),
        (11_000, 31.759, -102.045, 2900.0),
        (20_000, 31.76, -102.04, 3000.0),
    ];
    let body = simulate_body(&track, 11_500, "Coast", 30.0).unwrap();
    assert_eq!(body["last_fix"]["t_ms"], 11_000);
    assert_eq!(body["phase"], "coast");
    assert_eq!(body["elapsed_s"], 30.0);
    assert_eq!(body["site"]["alt_msl_m"], 890.0);
    // Previous fix at least 0.5 s earlier: 10 200 ms (0.8 s).
    let vu = body["last_fix"]["vu_mps"].as_f64().unwrap();
    assert!((vu - 6.25).abs() < 1e-9, "{vu}");
    assert!(body["last_fix"]["ve_mps"].as_f64().unwrap() > 0.0);
    assert!(body["last_fix"]["vn_mps"].as_f64().unwrap().abs() < 1e-9);
    let first = simulate_body(&track, 5_000, "Ascent", 30.0).unwrap();
    assert!(
        first["last_fix"].get("vu_mps").is_none(),
        "no earlier fix, no velocity"
    );
    assert_eq!(
        simulate_body(&track, 11_000, "Landed", 30.0).unwrap_err(),
        "The rocket has landed at this point of the replay."
    );
    assert!(simulate_body(&track, 11_000, "Armed", 30.0).is_err());
    assert_eq!(
        simulate_body(&[], 11_000, "Coast", 30.0).unwrap_err(),
        "No GPS fix before this point of the replay."
    );
    assert_eq!(
        simulate_body(&track, -1, "Coast", 30.0).unwrap_err(),
        "No GPS fix before this point of the replay."
    );
    assert_eq!(
        simulate_body(&track, 11_000, "Unknown", 30.0).unwrap()["phase"],
        serde_json::Value::Null
    );
}

#[test]
fn card_renders_predicted_label_and_viewer_overlays_js() {
    fn app() -> Element {
        // The backend's simulated cut, shown as a live prediction.
        let mut state = real("simulate.json");
        state.simulated = false;
        rsx! { LosMapCard { theme: ThemeConfig::default(), viewer: Some((31.75, -102.05)), metric: true, initial: Some(state) } }
    }
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    if let Some(dir) = std::env::var_os("GS_FLIGHT_PREDICT_PREVIEW_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("los-card.html"), &html).unwrap();
    }
    assert!(html.contains("Predicted: no signal"));
    assert!(html.contains("data-los-state=\"predicting\""));
    assert!(html.contains("from you"));
    let js = viewer_overlays_js(
        "gs26-vehicle-model-1",
        &[MapOverlay {
            id: "x".into(),
            ..Default::default()
        }],
    );
    assert!(js.contains("setAttribute('data-overlays',"));
    assert!(js.contains("\\\"id\\\":\\\"x\\\""));
}

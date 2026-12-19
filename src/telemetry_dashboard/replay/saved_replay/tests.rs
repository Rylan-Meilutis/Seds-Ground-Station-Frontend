use super::*;

fn ctx(mode: &str, provenance: &str, extra: Value) -> ReplayContext {
    let mut v = serde_json::json!({
        "replay": true, "read_only": true, "recording": "event.manual.x.db", "source_kind": "capture",
        "recorded_mode": mode, "mode_source": "recording_rows", "provenance": provenance,
        "firmware_sim": provenance == "firmware_sim", "hitl": mode == "hitl", "igt": mode == "integrated_ground_test",
        "test_fire": mode == "test_fire", "default_view": mode, "live_station_mode": "normal",
        "view_profiles": crate::backend_contract::fixture("replay-context/view-profiles"),
        "start_ms": 1000, "end_ms": 9000, "upper_id": 9,
        "series": [
            {"data_type": "LOADCELL_WEIGHT_KG", "sender_id": "DAQ", "rows": 3},
            {"data_type": "LOADCELL_WEIGHT_KG", "sender_id": "DAQ_SD", "rows": 3},
            {"data_type": "COMBUSTION_CHAMBER_PRESSURE", "sender_id": "DAQ", "rows": 3},
            {"data_type": "BAROMETER_DATA", "sender_id": "FC", "rows": 3},
            {"data_type": "GPS_DATA", "sender_id": "FC", "rows": 3},
            {"data_type": "SIM_SAMPLE", "sender_id": "FC", "rows": 3},
            {"data_type": "FLIGHT_STATE", "sender_id": "FC", "rows": 3}
        ]
    });
    if mode == "integrated_ground_test" {
        v["bodies"] = serde_json::json!([
            {"key": "stand", "label": "Stand (real)", "senders": ["GS","DAQ","VB"], "simulated_types": [], "note": "stand"},
            {"key": "rocket", "label": "Rocket flight (replayed)", "senders": ["FC","RF","PB"], "simulated_types": ["SIM_SAMPLE"], "note": "rocket"}
        ]);
    }
    if let Value::Object(map) = extra {
        for (k, x) in map {
            v[k] = x;
        }
    }
    serde_json::from_value(v).unwrap()
}

fn sample(id: i64, ts: i64, sender: &str, ty: &str, values: &[f32]) -> Sample {
    Sample {
        id,
        timestamp_ms: ts,
        sender_id: sender.into(),
        data_type: ty.into(),
        values: values.iter().map(|v| Some(*v)).collect(),
        decoded: None,
        valid_until_ms: None,
        ..Sample::default()
    }
}

fn stage(c: &ReplayContext, view: &str, tab: &str, frame: Frame, overlay: Value) -> String {
    let mut labels = BTreeMap::new();
    labels.insert(
        "BAROMETER_DATA".to_string(),
        (
            "Barometer Data".to_string(),
            vec!["Altitude".into(), "Pressure".into(), "Temp".into()],
        ),
    );
    // Render the production details component. A single-section profile isolates
    // each group for tests of which series belong in it.
    let mut ctx = c.clone();
    if tab != "overview" {
        if let Some(profile) = ctx.view_profiles.iter_mut().find(|p| p.id == view) {
            profile.tabs = vec![tab.into()];
        } else {
            ctx.view_profiles.push(ViewProfile {
                id: view.into(),
                tabs: vec![tab.into()],
                ..Default::default()
            });
        }
    }
    let props = RecordedDetailsProps {
        ctx,
        view: view.into(),
        frame,
        labels,
        overlay,
        alerts: vec![
            serde_json::json!({"timestamp_ms":2000,"severity":"critical","message":"Archive test notice","recorded":true}),
        ],
    };
    let mut dom = VirtualDom::new_with_props(RecordedDetails, props);
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn optional_details_cannot_mount_a_second_player_or_a_station_control() {
    let c = ctx("normal", "hardware", Value::Null);
    let page = stage(&c, "normal", "overview", Frame::default(), Value::Null);
    for disabled in [
        "data-replay-header",
        "data-replay-banner",
        "Play replay",
        "Close replay",
        "<button",
        "<input",
        "<video",
        "<select",
        "role=\"tab\"",
    ] {
        assert!(!page.contains(disabled), "{disabled}");
    }
    assert!(page.contains("event.manual.x.db") && page.contains("data-replay-details"));
}

#[test]
fn every_mode_opens_the_sections_from_its_recorded_profile() {
    for (mode, provenance) in [
        ("normal", "hardware"),
        ("test_fire", "hardware"),
        ("testing", "hardware"),
        ("hitl", "hardware"),
        ("integrated_ground_test", "hardware"),
        ("normal", "firmware_sim"),
        ("test_fire", "firmware_sim"),
    ] {
        let c = ctx(mode, provenance, Value::Null);
        let page = stage(
            &c,
            &c.default_view,
            "overview",
            Frame::default(),
            Value::Null,
        );
        assert!(
            page.contains(&format!("data-replay-stage=\"{mode}\"")),
            "{mode}: {page}"
        );
        assert!(!page.contains("data-replay-banner") && !page.contains("Live station"));
        assert!(
            page.contains(&format!("{} · recorded station mode", c.view_label(mode))),
            "{mode}"
        );
        let tabs: Vec<String> = c.tabs_for(mode).into_iter().map(|t| t.0).collect();
        let tabs: Vec<&str> = tabs.iter().map(String::as_str).collect();
        for t in &tabs {
            assert!(
                page.contains(&format!("data-replay-tab=\"{t}\"")),
                "{mode} {t}"
            );
        }
        match mode {
            "test_fire" => {
                assert!(tabs.contains(&"gse") && tabs.contains(&"thrust") && !tabs.contains(&"map"))
            }
            "integrated_ground_test" => {
                assert!(
                    page.contains("data-replay-context=\"igt\"")
                        && page.contains("SIMULATED FLIGHT DATA")
                );
                assert!(tabs.contains(&"stand") && tabs.contains(&"rocket"));
            }
            "hitl" => {
                assert!(page.contains("data-replay-context=\"hitl\"") && tabs.contains(&"hitl"))
            }
            _ => assert!(
                tabs.contains(&"map") && tabs.contains(&"estimator") && tabs.contains(&"recovery")
            ),
        }
        assert_eq!(
            page.contains("data-replay-context=\"firmware_sim\""),
            provenance == "firmware_sim",
            "{mode}"
        );
        assert!(
            !page.contains("data-replay-context=\"view\""),
            "recorded view: no override note"
        );
    }
}

#[test]
fn igt_replay_keeps_the_stand_and_the_replayed_rocket_apart() {
    let c = ctx("integrated_ground_test", "hardware", Value::Null);
    let rows = vec![
        sample(1, 2000, "DAQ", "LOADCELL_WEIGHT_KG", &[812.0]),
        sample(2, 2100, "FC", "SIM_SAMPLE", &[1200.0, 85.0]),
        sample(3, 2200, "FC", "BAROMETER_DATA", &[0.5, 98765.0, 21.5]),
    ];
    let frame = frame_at(&[], &rows, 3000);
    let stand = stage(
        &c,
        "integrated_ground_test",
        "stand",
        frame.clone(),
        Value::Null,
    );
    assert!(
        stand.contains("data-replay-body=\"stand\"") && stand.contains("Stand (real)"),
        "{stand}"
    );
    assert!(stand.contains("data-series-type=\"LOADCELL_WEIGHT_KG\""));
    assert!(
        !stand.contains("data-series-type=\"SIM_SAMPLE\""),
        "no rocket data on the stand"
    );
    let rocket = stage(
        &c,
        "integrated_ground_test",
        "rocket",
        frame.clone(),
        Value::Null,
    );
    assert!(
        rocket.contains("data-replay-body=\"rocket\"")
            && rocket.contains("Rocket flight (replayed)")
    );
    assert!(
        rocket.contains("data-origin=\"Rocket flight (replayed) · SIMULATED\""),
        "{rocket}"
    );
    assert!(
        rocket.contains("data-origin=\"Rocket (real)\""),
        "at-rest sensors are real"
    );
    assert!(
        rocket.contains("Altitude 0.500, Pressure 98765.0, Temp 21.500"),
        "barometer in FC order: {rocket}"
    );
    assert!(
        !rocket.contains("LOADCELL_WEIGHT_KG"),
        "stand thrust never in the rocket's views"
    );
    assert!(
        !tab_series(&c, "estimator")
            .iter()
            .any(|(t, _)| t.contains("LOADCELL"))
    );
    assert!(
        !tab_series(&c, "recovery")
            .iter()
            .any(|(t, _)| t.contains("LOADCELL"))
    );
}

#[test]
fn test_fire_replay_shows_the_stand_with_its_thrust_overlay_and_sd_rows_labelled() {
    let c = ctx("test_fire", "hardware", Value::Null);
    let overlay = serde_json::json!({"thrust": {"source": "burn_report", "simulated": false, "points": [[1000, 0.0], [1500, 2000.0], [2000, 0.0]]}});
    let rows = vec![
        sample(1, 1500, "DAQ_SD", "LOADCELL_WEIGHT_KG", &[11.0]),
        sample(2, 1600, "DAQ", "LOADCELL_WEIGHT_KG", &[10.0]),
    ];
    let page = stage(
        &c,
        "test_fire",
        "gse",
        frame_at(&[], &rows, 1700),
        overlay.clone(),
    );
    assert!(
        page.contains("data-thrust-overlay=\"burn_report\"")
            && page.contains("Saved report graph")
            && !page.contains("peak 2000 N"),
        "{page}"
    );
    assert!(
        page.contains("data-origin=\"board SD\""),
        "SD rows are their own series: {page}"
    );
    assert!(page.contains("data-series-type=\"COMBUSTION_CHAMBER_PRESSURE\""));
    assert!(!page.contains("GPS_DATA"));
    let none = stage(&c, "test_fire", "thrust", Frame::default(), Value::Null);
    assert!(none.contains("data-thrust-overlay=\"none\""));
}

#[test]
fn hitl_view_picker_redraws_only_the_replay_and_says_so() {
    let c = ctx("hitl", "hardware", Value::Null);
    let views = c.view_ids();
    assert_eq!(views.len(), 5, "every station view is offered");
    for view in views.iter().map(String::as_str) {
        let page = stage(&c, view, "overview", Frame::default(), Value::Null);
        assert!(page.contains(&format!("data-replay-stage=\"{view}\"")));
        assert!(
            page.contains("data-replay-context=\"hitl\""),
            "{view}: the HITL banner stays"
        );
        assert_eq!(
            page.contains("data-replay-context=\"view\""),
            view != "hitl",
            "{view}"
        );
        assert!(!page.contains("Live station"));
        assert!(page.contains("HITL · recorded station mode"));
    }
    let igt = stage(
        &c,
        "integrated_ground_test",
        "overview",
        Frame::default(),
        Value::Null,
    );
    assert!(
        igt.contains("data-replay-tab=\"stand\"")
            && igt.contains("Shown in the Integrated ground test view; recorded in HITL mode.")
    );
    let fire = stage(&c, "test_fire", "overview", Frame::default(), Value::Null);
    assert!(fire.contains("data-replay-tab=\"gse\""));
}

#[test]
fn recorded_alerts_are_labelled_and_firmware_sim_series_marked() {
    let c = ctx("normal", "firmware_sim", Value::Null);
    let earlier = stage(
        &c,
        "normal",
        "alerts",
        Frame {
            at_ms: 1999,
            ..Default::default()
        },
        Value::Null,
    );
    assert!(!earlier.contains("Archive test notice"));
    let page = stage(
        &c,
        "normal",
        "alerts",
        Frame {
            at_ms: 2000,
            ..Default::default()
        },
        Value::Null,
    );
    assert!(
        page.contains("data-recorded-alert=\"true\"") && page.contains("RECORDED (critical"),
        "{page}"
    );
    assert!(
        !page.contains("role=\"alert\""),
        "recorded alerts never present as live alerts"
    );
    let rows = vec![sample(1, 2000, "FC", "BAROMETER_DATA", &[1.0, 2.0, 3.0])];
    let est = stage(
        &c,
        "normal",
        "estimator",
        frame_at(&[], &rows, 2500),
        Value::Null,
    );
    assert!(est.contains("data-origin=\"SIMULATED FIRMWARE\""), "{est}");
    let mode_change = ctx(
        "normal",
        "hardware",
        serde_json::json!({"mode_timeline": [{"from_ms": 0, "mode": "normal"}, {"from_ms": 5000, "mode": "test_fire"}]}),
    );
    assert!(
        banners(&mode_change, "normal")
            .iter()
            .any(|b| b.kind == "mode_change" && b.text.contains("Test fire from"))
    );
}

#[test]
fn frames_take_the_latest_sample_per_series_and_ids_name_composed_sources() {
    let seeds = vec![sample(1, 500, "DAQ", "KG50", &[1.0])];
    let rows = vec![
        sample(2, 1500, "DAQ", "KG50", &[2.0]),
        sample(3, 2500, "DAQ", "KG50", &[3.0]),
    ];
    assert_eq!(
        frame_at(&seeds, &rows, 1000).latest[&("KG50".into(), "DAQ".into())].values,
        vec![Some(1.0)]
    );
    assert_eq!(
        frame_at(&seeds, &rows, 2000).latest[&("KG50".into(), "DAQ".into())].values,
        vec![Some(2.0)]
    );
    assert_eq!(range_id(10, 20), "range.10.20");
    assert_eq!(
        merge_sd_id("event.launch.x.db"),
        "merge-sd.event.launch.x.db"
    );
    assert_eq!(sd_only_id("event.launch.x.db"), "sd-only.event.launch.x.db");
    assert_eq!(fire_id("f1"), "fire.f1");
    let c = ctx("integrated_ground_test", "hardware", Value::Null);
    let groups = fetch_groups(&c, "data");
    assert!(groups.iter().all(|g| g.len() <= TYPES_PER_REQUEST));
    assert_eq!(groups.concat().len(), 6, "distinct types");
}

#[test]
fn views_are_presented_from_the_served_view_profiles_not_their_ids() {
    // The served profiles keep each view as it was: names and tabs.
    let c = ctx("hitl", "hardware", Value::Null);
    for (view, label, first_tabs) in [
        (
            "normal",
            "Flight (normal)",
            &["overview", "data", "map"][..],
        ),
        (
            "test_fire",
            "Test fire",
            &["overview", "data", "gse", "thrust"],
        ),
        ("testing", "Testing", &["overview", "data", "map"]),
        (
            "hitl",
            "HITL",
            &["overview", "data", "map", "estimator", "recovery", "hitl"],
        ),
        (
            "integrated_ground_test",
            "Integrated ground test",
            &["overview", "stand", "rocket"],
        ),
    ] {
        assert_eq!(c.view_label(view), label);
        let tabs: Vec<String> = c.tabs_for(view).into_iter().map(|t| t.0).collect();
        assert_eq!(&tabs[..first_tabs.len()], first_tabs, "{view}");
        assert_eq!(tabs.last().map(String::as_str), Some("alerts"), "{view}");
        assert_eq!(c.splits_bodies(view), view == "integrated_ground_test");
    }
    // A view the UI has never heard of: its served label, tabs and body split.
    let custom = ctx(
        "cold_flow_bench",
        "hardware",
        serde_json::json!({"view_options": ["cold_flow_bench"], "view_profiles": [
            {"id": "cold_flow_bench", "label": "Cold-flow bench", "tabs": ["overview", "gse", "alerts"], "split_bodies": true}]}),
    );
    assert_eq!(custom.view_ids(), ["cold_flow_bench"]);
    let page = stage(
        &custom,
        "cold_flow_bench",
        "overview",
        Frame::default(),
        Value::Null,
    );
    assert!(
        page.contains("Cold-flow bench · recorded station mode"),
        "{page}"
    );
    assert!(
        page.contains("data-replay-context=\"igt\""),
        "body split shows the split banner"
    );
    assert!(page.contains("data-replay-tab=\"gse\"") && !page.contains("data-replay-tab=\"map\""));
    assert_eq!(
        origin_label(&custom, "cold_flow_bench", "FC", "SIM_SAMPLE"),
        "Rocket flight (replayed) · SIMULATED"
    );
    // A known id the station does not describe is not guessed at.
    let bare = ctx("hitl", "hardware", serde_json::json!({"view_profiles": []}));
    assert_eq!(bare.view_label("hitl"), "Unknown mode");
    assert!(!bare.splits_bodies("integrated_ground_test"));
    let tabs: Vec<String> = bare
        .tabs_for("test_fire")
        .into_iter()
        .map(|t| t.0)
        .collect();
    assert_eq!(tabs, DEFAULT_TABS);
}

#[test]
fn a_refreshed_recording_keeps_the_cursor_and_only_offered_views_and_tabs() {
    let mut c = ReplayContext {
        default_view: "desk".into(),
        view_options: vec!["desk".into(), "map".into()],
        start_ms: Some(500),
        end_ms: Some(2500),
        ..Default::default()
    };
    assert_eq!(
        c.restore_cursor(1200, "map", "overview"),
        (1200, "map".into(), "overview".into())
    );
    assert_eq!(
        c.restore_cursor(8300, "retired", "retired"),
        (2000, "desk".into(), "overview".into())
    );
    assert_eq!(c.restore_cursor(-200, "desk", "overview").0, 0);
    c.end_ms = None;
    assert_eq!(c.restore_cursor(1200, "desk", "overview").0, 0);
}

#[test]
fn recorded_system_overview_uses_utility_samples_at_cursor() {
    let catalog = serde_json::json!({
        "origin":"capture",
        "diagrams":[{"schema":1,"id":"utility","title":"Water utility",
            "view_box":[0,0,400,180],
            "readings":[{"id":"meter","label":"Meter","x":80,"y":70,
                "value":{"telemetry":"LEVEL","sender":"West"},"unit":"cm","precision":0}]
        }]
    });
    let context: ReplayContext = serde_json::from_value(serde_json::json!({
        "recording":"desk.db","replay":true,"read_only":true,"diagram_catalog":catalog,
        "series":[{"data_type":"LEVEL","sender_id":"West","rows":2}]
    }))
    .unwrap();
    let rows = [
        sample(1, 1000, "West", "LEVEL", &[17.0]),
        sample(2, 2000, "West", "LEVEL", &[28.0]),
    ];
    let html = stage(
        &context,
        "utility",
        "system-overview",
        frame_at(&[], &rows, 1300),
        Value::Null,
    );
    assert!(
        html.contains("Recorded system overview"),
        "missing historical diagram"
    );
    assert!(html.contains("Water utility"));
    assert!(html.contains("17 cm"));
    assert!(!html.contains("28 cm"));
}

#[test]
fn diagram_leaves_the_replay_indicator_to_the_outer_screen() {
    let context: ReplayContext = serde_json::from_value(serde_json::json!({
        "recording":"meter.db", "replay":true, "read_only":true,
        "diagram_catalog":{"origin":"export","diagrams":[]}
    }))
    .unwrap();
    let html = stage(
        &context,
        "water",
        "system-overview",
        Frame::default(),
        Value::Null,
    );
    assert!(html.contains("Recorded system overview"));
    assert!(
        !html.contains("Replay · Read-only"),
        "duplicate per-diagram replay label"
    );
    assert!(
        !html.contains("data-replay-banner=\"replay\""),
        "the workspace owns the screen banner"
    );
}

#[test]
fn expired_future_and_over_range_channel_values_are_never_reused_in_details() {
    let mut context = ctx("normal", "hardware", Value::Null);
    context.series = vec![SeriesInfo {
        data_type: "DESK_SAMPLE".into(),
        sender_id: "Desk".into(),
        rows: 1,
    }];
    let mut row = sample(1, 2000, "Desk", "DESK_SAMPLE", &[17.]);
    row.valid_until_ms = Some(2200);
    let render = |at, row: Sample| {
        let latest = BTreeMap::from([(("DESK_SAMPLE".into(), "Desk".into()), row)]);
        stage(
            &context,
            "normal",
            "data",
            Frame {
                at_ms: at,
                latest,
                ..Default::default()
            },
            Value::Null,
        )
    };
    assert!(render(2200, row.clone()).contains("17.000"));
    let expired = render(2201, row.clone());
    assert!(expired.contains("Sample expired") && !expired.contains("17.000"));
    let early = render(1999, row.clone());
    assert!(early.contains("No sample at this time") && !early.contains("17.000"));
    row.over_range = 1;
    let saturated = render(2020, row);
    assert!(saturated.contains("OVR") && !saturated.contains("17.000"));
}

#[test]
fn repeated_profile_sections_and_the_same_saved_report_appear_once() {
    let extra = serde_json::json!({"view_profiles":[{"id":"desk","tabs":["overview","gse","thrust","alerts","alerts"]}]});
    let context = ctx("desk", "hardware", extra);
    let page = stage(
        &context,
        "desk",
        "overview",
        Frame::default(),
        serde_json::json!({
        "thrust":{"source":"file","simulated":true,"points":[[1500,2]]}}),
    );
    assert_eq!(page.matches("data-replay-tab=\"alerts\"").count(), 1);
    assert_eq!(page.matches("data-thrust-overlay=\"file\"").count(), 1);
    assert!(page.contains("SIMULATED"));
}

#[test]
fn a_window_refusal_is_distinct_from_missing_or_invalid_readings() {
    let valid = r#"{"next_id":0,"has_more":false,"rows":[]}"#;
    assert!(window_page(200, valid).unwrap().rows.is_empty());
    for status in [401, 403] {
        assert_eq!(
            window_page(status, valid).unwrap_err(),
            WindowError::Access(status)
        );
    }
    for (status, body) in [(200, "bad"), (200, "403"), (429, valid), (503, "401")] {
        assert_eq!(
            window_page(status, body).unwrap_err(),
            WindowError::Unavailable
        );
    }
}

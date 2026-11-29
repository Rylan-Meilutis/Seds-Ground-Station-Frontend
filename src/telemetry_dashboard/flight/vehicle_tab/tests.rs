use super::*;

#[test]
fn illustrative_tanks_require_explicit_mass_or_percent_mapping_and_range() {
    let mut c = VehicleComponentConfig {
        kind: "tank".into(),
        unit: "kg".into(),
        min: Some(1.0),
        max: Some(11.0),
        binding: Some(VehicleTelemetryBinding {
            data_type: "FILL_MASS".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(configured_tank_fraction(&c, Some(6.0)), Some(0.5));
    assert_eq!(configured_tank_fraction(&c, None), None);
    for unit in ["psi", "bar", "kPa", "V", ""] {
        c.unit = unit.into();
        assert_eq!(configured_tank_fraction(&c, Some(6.0)), None);
    }
    c.unit = "%".into();
    assert_eq!(configured_tank_fraction(&c, Some(6.0)), Some(0.5));
    c.min = None;
    assert_eq!(configured_tank_fraction(&c, Some(6.0)), None);
}

#[test]
fn shared_scene_and_text_valves_use_named_saved_states_and_expire_together() {
    use super::super::vehicle_replay::{Frame, Index, Sample};
    let mut frame = Frame {
        data: Some(std::rc::Rc::new(Index::new(vec![Sample {
            id: 1,
            timestamp_ms: 1000,
            source_timestamp_ms: Some(999),
            sender_id: "VB".into(),
            data_type: "VALVE_STATE".into(),
            values: vec![Some(1.0), Some(0.0), None],
            phase: None,
            valid_until_ms: None,
        }]))),
        at_ms: 1500,
    };
    let layout = serde_json::json!({"data_type":"VALVE_STATE","valves":[{"index":0,"label":"Saved pilot name"},{"index":1},{"index":2}]});
    let rows = replay_visual_valves(&layout, &frame);
    assert_eq!(rows[0]["label"], "Saved pilot name");
    assert_eq!(rows[0]["state"], "Open");
    assert_eq!(rows[1]["state"], "Closed");
    assert_eq!(rows[2]["state"], "Unknown");
    frame.at_ms = 9000;
    let stale = replay_visual_valves(&layout, &frame);
    assert!(
        stale
            .iter()
            .all(|row| row["state"] == "Unknown" && row["value"].is_null())
    );
}

#[test]
fn saved_valve_labels_preserve_inverted_custom_and_unknown_raw_samples() {
    use super::super::vehicle_replay::{Frame, Index, Sample};
    let mut frame = Frame {
        data: Some(std::rc::Rc::new(Index::new(vec![Sample {
            id: 1,
            timestamp_ms: 1000,
            source_timestamp_ms: None,
            sender_id: "VB".into(),
            data_type: "VALVE_STATE".into(),
            values: vec![
                Some(1.0),
                Some(0.0),
                Some(1.0),
                Some(0.0),
                Some(1.0),
                None,
                Some(2.0),
            ],
            phase: None,
            valid_until_ms: None,
        }]))),
        at_ms: 1500,
    };
    let layout = serde_json::json!({"data_type":"VALVE_STATE","valves":[{"index":0},{"index":1},{"index":2},{"index":3},{"index":4},{"index":5},{"index":6}],"valve_labels":[{"true_label":"Closed","false_label":"Open","unknown_label":"No saved sample"},{"true_label":"Closed","false_label":"Open"},{"true_label":"On","false_label":"Off"},{"true_label":"Ouvert","false_label":"Fermé"},{"true_label":" cLoSeD ","false_label":" OpEn "}]});
    let rows = replay_visual_valves(&layout, &frame);
    for (index, expected) in [
        "Closed", "Open", "On", "Fermé", " cLoSeD ", "Unknown", "Unknown",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(rows[index]["state"], expected);
    }
    assert_eq!(rows[0]["value"], 1.0);
    assert_eq!(rows[1]["value"], 0.0);
    assert!(rows[5]["value"].is_null());
    assert_eq!(rows[6]["value"], 2.0);
    assert_eq!(rows[0]["true_label"], "Closed");
    assert_eq!(rows[2]["true_label"], "On");
    frame.at_ms = 9000;
    let stale = replay_visual_valves(&layout, &frame);
    assert!(stale.iter().all(|row| row["value"].is_null()));
    assert_eq!(stale[0]["state"], "No saved sample");
    assert!(stale[1..].iter().all(|row| row["state"] == "Unknown"));
}

#[test]
fn recording_paths_and_filter_json_are_encoded_as_one_url_component() {
    assert_eq!(percent_component("a/b ?#é"), "a%2Fb%20%3F%23%C3%A9");
    assert_eq!(
        percent_component(r#"["ROLL","GPS_DATA"]"#),
        "%5B%22ROLL%22%2C%22GPS_DATA%22%5D"
    );
}

#[test]
fn parses_documented_vehicle_configuration() {
    let config: VehicleVisualizationConfig = serde_json::from_str(include_str!(
        "../../../../docs/api-examples/vehicle-visualization.json"
    ))
    .expect("vehicle example should remain valid");

    assert_eq!(config.stages.len(), 1);
    assert_eq!(config.stages[0].id, "stage-1");
    assert!(config.ground_systems.is_empty());
    assert_eq!(config.motions.len(), 3);
    assert_eq!(model_animation(&config, "Descent"), None);
}

#[test]
fn component_fraction_is_clamped_for_deflection_ranges() {
    let component = VehicleComponentConfig {
        min: Some(-20.0),
        max: Some(20.0),
        ..Default::default()
    };
    let (_, _, fraction, active) =
        component_readout(&component, &super::super::vehicle_replay::Frame::default());
    assert_eq!(fraction, 0.0);
    assert!(!active);
}

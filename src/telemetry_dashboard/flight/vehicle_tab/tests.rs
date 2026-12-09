use super::*;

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
}

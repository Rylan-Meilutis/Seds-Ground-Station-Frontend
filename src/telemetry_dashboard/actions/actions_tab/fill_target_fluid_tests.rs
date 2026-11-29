use super::*;

fn targets() -> FillTargetsConfig {
    serde_json::from_value(serde_json::json!({"fill_source": "kg50", "version": 1,
        "nitrogen": {"target_mass_kg": 0.5, "target_pressure_psi": 500.0},
        "nitrous": {"target_mass_kg": 8.0, "target_pressure_psi": 750.0}}))
    .unwrap()
}

fn titles(layout: &ActionsTabLayout) -> Vec<(String, String)> {
    fill_target_editors(layout, &targets())
        .into_iter()
        .map(|(field, title, _)| (field, title))
        .collect()
}

/// SEDS: the station's layout names nitrogen and nitrous, the editors
/// read as before; a layout naming none gets the same two.
#[test]
fn fill_target_editors_follow_the_layout_fluids() {
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/backend-contract/replay-export/flight.json"
    ))
    .unwrap();
    let seds: ActionsTabLayout =
        serde_json::from_value(file["layout"]["actions_tab"].clone()).unwrap();
    let expected = vec![
        ("nitrogen".to_string(), "Nitrogen".to_string()),
        ("nitrous".to_string(), "Nitrous".to_string()),
    ];
    assert_eq!(titles(&seds), expected);
    let bare: ActionsTabLayout =
        serde_json::from_value(serde_json::json!({"actions": []})).unwrap();
    assert_eq!(titles(&bare), expected);
    // Another station renames and reorders them; a fluid the fill-targets
    // document does not carry gets no editor.
    let other: ActionsTabLayout = serde_json::from_value(serde_json::json!({"actions": [], "fill_target_fluids": [
        {"id": "nitrous", "label": "Oxidizer"}, {"id": "ethanol", "label": "Fuel"}, {"id": "nitrogen", "label": "Pressurant"}]})).unwrap();
    assert_eq!(
        titles(&other),
        [
            ("nitrous".to_string(), "Oxidizer".to_string()),
            ("nitrogen".to_string(), "Pressurant".to_string())
        ]
    );
    let (_, _, target) = &fill_target_editors(&other, &targets())[0];
    assert_eq!(target.target_mass_kg, 8.0);
}

#[test]
fn a_layout_naming_another_propellant_still_decodes() {
    let item: super::super::layout::SummaryItem = serde_json::from_value(serde_json::json!(
        {"label": "LOX", "index": 0, "formatter": null, "fill_target_fluid": "lox", "fill_target_kind": "mass_kg"})).unwrap();
    assert_eq!(item.fill_target_fluid.as_deref(), Some("lox"));
}

#[test]
fn edits_reach_the_named_fluid_only() {
    let mut cfg = targets();
    cfg.fluid_mut("nitrous").unwrap().target_mass_kg = 9.0;
    assert_eq!(cfg.nitrous.target_mass_kg, 9.0);
    assert_eq!(cfg.nitrogen.target_mass_kg, 0.5);
    assert!(cfg.fluid_mut("ethanol").is_none());
}

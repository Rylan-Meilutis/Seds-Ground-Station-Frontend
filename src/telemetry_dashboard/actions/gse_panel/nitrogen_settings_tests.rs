use super::*;
#[test]
fn cold_target_save_preserves_legacy_nitrogen_plan_and_explicit_edit_still_installs() {
    let mut config: Settings =
        serde_json::from_value(serde_json::json!({"nitrogen_target_psi":100.,"dry_self_test_confirmed":false,"grouped_panel":true})).unwrap();
    let before = serde_json::to_value(&config).unwrap();
    let rows = nitrogen_drafts(&config);
    config.cold_flow_target_psi = Some(90.);
    install_nitrogen_drafts(&mut config, &rows).unwrap();
    let after = serde_json::to_value(&config).unwrap();
    assert_eq!(before["nitrogen_steps"], after["nitrogen_steps"]);
    assert_eq!(before["nitrogen_target_psi"], after["nitrogen_target_psi"]);
    let mut changed = rows;
    changed[0].pressure = "45".into();
    install_nitrogen_drafts(&mut config, &changed).unwrap();
    assert!(!config.nitrogen_steps.is_empty());
    assert_eq!(config.nitrogen_steps[0].target_psi, 45.);
}
fn row(pressure: &str, settle: &str, hold: &str) -> NitrogenStepDraft {
    NitrogenStepDraft {
        pressure: pressure.into(),
        settle: settle.into(),
        hold: hold.into(),
    }
}
#[test]
fn custom_targets_and_per_step_waits_round_trip_without_losing_other_settings() {
    let mut config: Settings = serde_json::from_value(serde_json::json!({
        "nitrogen_target_psi":500.0,"pressure_step_psi":50.0,"pressure_ceiling_psi":650.0,
        "maximum_zero_offset_psi":20.0,"dry_self_test_confirmed":false,"grouped_panel":true,
        "future_fill_setting":{"tolerance":0.1}
    }))
    .unwrap();
    config.nitrogen_steps = validated_nitrogen_steps(&[
        row("100", "2", "5"),
        row("300", "3.5", "12"),
        row("500", "10", "30"),
    ])
    .unwrap();
    config.nitrogen_target_psi = config.nitrogen_steps.last().unwrap().target_psi;
    let encoded = serde_json::to_value(&config).unwrap();
    assert_eq!(encoded["nitrogen_steps"][1]["settle_ms"], 3500);
    assert_eq!(encoded["future_fill_setting"]["tolerance"], 0.1);
    assert_eq!(encoded["pressure_ceiling_psi"], 650.0);
    let restored: Settings = serde_json::from_value(encoded).unwrap();
    assert_eq!(
        validated_nitrogen_steps(&nitrogen_drafts(&restored)).unwrap(),
        config.nitrogen_steps
    );
}
#[test]
fn fill_defaults_units_and_limits_are_preserved() {
    let config:Settings=serde_json::from_value(serde_json::json!({"nitrogen_target_psi":100.0,"pressure_step_psi":50.0,"pressure_ceiling_psi":null,"maximum_zero_offset_psi":20.0,"dry_self_test_confirmed":false,"grouped_panel":false})).unwrap();
    assert_eq!(
        validated_fill(&FillDraft::from(&config)).unwrap(),
        (0.05, 0.07, 3000)
    );
    assert_eq!(
        validated_fill(&FillDraft {
            overfill: "0.1".into(),
            tolerance: "0.03".into(),
            settle: "4.25".into(),
            ..FillDraft::default()
        })
        .unwrap(),
        (0.1, 0.03, 4250)
    );
    for (overfill, tolerance, settle) in [
        ("0.101", "0.07", "3"),
        ("NaN", "0.07", "3"),
        ("0.05", "0", "3"),
        ("0.05", "0.071", "3"),
        ("0.05", "0.07", "0"),
        ("0.05", "0.07", "601"),
    ] {
        assert!(
            validated_fill(&FillDraft {
                overfill: overfill.into(),
                tolerance: tolerance.into(),
                settle: settle.into(),
                ..FillDraft::default()
            })
            .is_err()
        );
    }
}
#[test]
fn launch_window_draft_mirrors_station_validation_and_hides_on_older_stations() {
    let legacy: Settings = serde_json::from_value(serde_json::json!({"nitrogen_target_psi":100.0,"pressure_ceiling_psi":null,"maximum_zero_offset_psi":20.0,"dry_self_test_confirmed":false,"grouped_panel":false})).unwrap();
    let draft = FillDraft::from(&legacy);
    assert_eq!(
        (draft.launch_min.as_str(), draft.launch_max.as_str()),
        ("", "")
    );
    assert_eq!(validated_launch_window(&draft, false), Ok(None));
    let current: Settings = serde_json::from_value(serde_json::json!({"nitrogen_target_psi":100.0,"pressure_ceiling_psi":null,"maximum_zero_offset_psi":20.0,"dry_self_test_confirmed":false,"grouped_panel":false,"launch_mass_min_kg":4.0,"launch_mass_max_kg":9.0})).unwrap();
    let draft = FillDraft::from(&current);
    assert_eq!(validated_launch_window(&draft, true), Ok(Some((4.0, 9.0))));
    let window = |min: &str, max: &str| FillDraft {
        launch_min: min.into(),
        launch_max: max.into(),
        ..FillDraft::default()
    };
    assert_eq!(
        validated_launch_window(&window(" 3.5 ", "9.5"), true),
        Ok(Some((3.5, 9.5)))
    );
    for (min, max, expected) in [
        ("", "9", "must both be numbers"),
        ("4", "abc", "must both be numbers"),
        ("NaN", "9", "must both be numbers"),
        ("4", "inf", "must both be numbers"),
        ("0", "9", "greater than 0"),
        ("-1", "9", "greater than 0"),
        ("9", "9", "less than the maximum"),
        ("9.5", "9", "less than the maximum"),
    ] {
        let error = validated_launch_window(&window(min, max), true).unwrap_err();
        assert!(error.contains(expected), "{min}/{max}: {error}");
    }
}
#[test]
fn viewing_legacy_profile_does_not_modify_it() {
    let config = Settings {
        cold_flow_target_psi: None,
        nitrogen_target_psi: 125.0,
        pressure_step_psi: 50.0,
        ..Settings::default()
    };
    let steps = validated_nitrogen_steps(&nitrogen_drafts(&config)).unwrap();
    assert_eq!(
        steps.iter().map(|s| s.target_psi).collect::<Vec<_>>(),
        vec![50.0, 100.0, 125.0]
    );
    assert!(
        steps
            .iter()
            .all(|s| s.settle_ms == 2000 && s.hold_ms == 5000)
    );
    assert!(config.nitrogen_steps.is_empty());
    assert!(
        nitrogen_drafts(&Settings {
            pressure_step_psi: 0.0,
            ..config
        })
        .is_empty()
    );
}
#[test]
fn rejects_invalid_pressure_waits_and_unbounded_plans() {
    for rows in [
        vec![],
        vec![row("NaN", "2", "5")],
        vec![row("0", "2", "5")],
        vec![row("300", "2", "5"), row("100", "2", "5")],
        vec![row("100", "", "5")],
        vec![row("100", "0", "5")],
        vec![row("100", "2", "601")],
        vec![row("100", "inf", "5")],
    ] {
        assert!(validated_nitrogen_steps(&rows).is_err());
    }
    assert!(
        validated_nitrogen_steps(
            &(1..=33)
                .map(|i| row(&i.to_string(), "1", "1"))
                .collect::<Vec<_>>()
        )
        .is_err()
    );
    assert!(
        validated_nitrogen_steps(
            &(1..=4)
                .map(|i| row(&i.to_string(), "600", "600"))
                .collect::<Vec<_>>()
        )
        .is_err()
    );
    assert!(validated_nitrogen_steps(&[row("100", "1", "600")]).is_ok());
}
#[test]
fn cold_flow_optional_target_roundtrips_without_changing_other_settings() {
    let mut settings = Settings {
        nitrogen_target_psi: 120.,
        turbocharge_max_added_mass_kg: Some(0.3),
        fill_tolerance_kg: 0.07,
        ..Default::default()
    };
    assert!(settings.cold_flow_target_psi.is_none());
    settings.cold_flow_target_psi = Some(95.);
    let json = serde_json::to_value(&settings).unwrap();
    let restored: Settings = serde_json::from_value(json).unwrap();
    assert_eq!(restored.cold_flow_target_psi, Some(95.));
    assert_eq!(restored.nitrogen_target_psi, 120.);
    assert_eq!(restored.turbocharge_max_added_mass_kg, Some(0.3));
    assert_eq!(restored.fill_tolerance_kg, 0.07);
}
#[test]
fn turbocharge_allowance_is_explicit_and_roundtrips_without_liquid_tolerance_reuse() {
    let mut settings = Settings::default();
    assert!(settings.turbocharge_max_added_mass_kg.is_none());
    settings.fill_tolerance_kg = 0.07;
    settings.turbocharge_max_added_mass_kg = Some(0.3);
    let json = serde_json::to_value(&settings).unwrap();
    assert_eq!(json["turbocharge_max_added_mass_kg"], 0.3_f32);
    let restored: Settings = serde_json::from_value(json).unwrap();
    assert_eq!(restored.turbocharge_max_added_mass_kg, Some(0.3));
    assert_eq!(restored.fill_tolerance_kg, 0.07);
}

#[test]
fn a_save_round_trips_the_fields_this_editor_does_not_model() {
    let served = serde_json::json!({"target_apogee_m": 3048.0, "display_unit": "ft", "weather_source": "manual",
        "online_weather_enabled": false, "launch_time_ms": null, "manual_weather": {"surface_temp_c": 15.0, "wind_mps": 0.0, "wind_from_deg": 0.0, "gust_mps": 0.0},
        "tank_temp_c": null, "tank_volume_l": 15.8537, "min_ullage_frac": 0.15, "min_fill_kg": 3.0, "meop_psi": 750.0,
        "nominal_supercharge_psi": null, "motor_model": "scaling", "version": 1, "added_by_a_newer_station": {"x": 1}});
    let mut settings: Settings = serde_json::from_value(served.clone()).unwrap();
    settings.target_apogee_m = 2500.0;
    let saved = serde_json::to_value(&settings).unwrap();
    assert_eq!(saved["motor_model"], "scaling", "not reset by a save");
    assert_eq!(saved["version"], 1, "never written as 0");
    assert_eq!(
        saved["added_by_a_newer_station"],
        served["added_by_a_newer_station"]
    );
    assert_eq!(saved["tank_volume_l"], 15.8537);
    assert_eq!(saved["target_apogee_m"], 2500.0);
}

use super::*;
use serde_json::json;

pub(crate) fn plan_fixture(status: &str) -> Plan {
    serde_json::from_value(json!({
        "id": "plan-1", "computed_ms": 1_795_000_000_000i64, "status": status,
        "target_apogee_m": 3048.0, "fill_mass_kg": 6.4, "supercharge_psi": 700.0,
        "apogee_m": 3050.0, "apogee_band_m": [2800.0, 3300.0], "apogee_sigma_m": 250.0,
        "max_achievable_apogee_m": 3300.0, "min_achievable_apogee_m": 1200.0,
        "rail_exit_mps": 28.0, "max_mach": 0.71, "time_to_apogee_s": 25.0, "burnout_s": 6.0,
        "drift_m": 900.0, "drift_bearing_deg": 120.0, "impulse_ns": 10400.0, "impulse_sigma_ns": 1000.0,
        "fill_band_kg": [5.9, 7.1],
        "limits": {"max_fill_kg": 8.0, "min_fill_kg": 3.0, "max_supercharge_psi": 750.0, "vapour_pressure_psi": 730.0, "limit_sources": ["MEOP 750 psi"]},
        "warnings": ["Forecast is 7 h old."],
        "weather": {"provider": "open_meteo", "surface_temp_c": 21.0, "surface_pressure_pa": 91000.0, "wind_mps": 4.0, "wind_from_deg": 300.0, "gust_mps": 6.0},
        "weather_age_s": 1800.0, "vehicle_source": "default", "motor_fit": {"c_ref_ns_per_kg": 1627.0, "n": 0.3, "sigma_c_rel": 0.1, "fires": 1},
        "current_targets": {"nitrous_target_mass_kg": 8.0, "nitrous_target_pressure_psi": 750.0}
    }))
    .unwrap()
}

fn status_fixture(plan: Option<Plan>, gate: (bool, Option<&str>)) -> Status {
    let mut s: Status = serde_json::from_value(json!({
        "settings": {"target_apogee_m": 3048.0, "display_unit": "ft", "weather_source": "open_meteo", "online_weather_enabled": true},
        "vehicle": {"source": "default", "name": "6 in x 15 ft (assumed)", "dry_mass_kg": 31.6},
        "motor_fit": {"c_ref_ns_per_kg": 1627.0, "n": 0.3, "sigma_c_rel": 0.1, "p_ref_psi": 350.0,
            "fires": [{"id": "2026-11-16_static", "label": "2026-11-16 static fire", "fill_kg": 5.65, "impulse_ns": 9192.0, "weight": 1.0}]},
        "online_request_preview": "https://api.open-meteo.com/v1/forecast?latitude=31.76&longitude=-102.05"
    }))
    .unwrap();
    s.last_plan = plan;
    s.apply_gate = ApplyGate {
        allowed: gate.0,
        reason: gate.1.map(str::to_owned),
    };
    s
}

#[test]
fn omitted_tank_and_limit_settings_are_not_set_rather_than_invented() {
    let empty: Settings = serde_json::from_value(json!({})).unwrap();
    assert_eq!(
        (
            empty.tank_volume_l,
            empty.min_ullage_frac,
            empty.min_fill_kg,
            empty.meop_psi
        ),
        (None, None, None, None)
    );
    assert_eq!(opt_text(empty.tank_volume_l), "");
    assert_eq!(
        limit_placeholder(&opt_text(empty.tank_volume_l), false),
        "not set"
    );
    assert_eq!(
        limit_placeholder("", true),
        "",
        "optional overrides explain themselves"
    );
    // Saving leaves them out, so the station keeps its own values.
    let saved = serde_json::to_value(&empty).unwrap();
    for field in [
        "tank_volume_l",
        "min_ullage_frac",
        "min_fill_kg",
        "meop_psi",
    ] {
        assert!(
            saved.get(field).is_none(),
            "{field} must not be sent when not set"
        );
    }
    // Values the station sends are shown and saved unchanged.
    let station: Settings = serde_json::from_value(json!({"tank_volume_l": 15.8537, "min_ullage_frac": 0.15, "min_fill_kg": 3.0, "meop_psi": 750.0})).unwrap();
    assert_eq!(station.tank_volume_l, Some(15.8537));
    assert_eq!(opt_text(station.tank_volume_l), "15.8537");
    assert_eq!(serde_json::to_value(&station).unwrap()["meop_psi"], 750.0);
}

#[test]
fn status_decodes_leniently() {
    let empty: Status = serde_json::from_value(json!({})).unwrap();
    assert_eq!(empty.settings, Settings::default());
    assert!(empty.last_plan.is_none());
    assert_eq!(empty.flight_calibration.cd_scale, 1.0);
    let s = status_fixture(Some(plan_fixture("ok")), (true, None));
    assert_eq!(s.motor_fit.fires.len(), 1);
    assert_eq!(s.last_plan.unwrap().apogee_band_m, [2800.0, 3300.0]);
}

#[test]
fn units_convert_and_validate() {
    assert!((parse_altitude("10000", "ft").unwrap() - 3048.0).abs() < 1e-9);
    assert_eq!(parse_altitude(" 3000 ", "m").unwrap(), 3000.0);
    assert!(parse_altitude("0", "ft").is_err());
    assert!(parse_altitude("-5", "m").is_err());
    assert!(parse_altitude("abc", "m").is_err());
    assert!(parse_altitude("NaN", "m").is_err());
    assert!(parse_altitude("200000", "ft").is_err());
    assert_eq!(altitude_label(3048.0, "ft"), "10000 ft");
    assert_eq!(altitude_label(3048.0, "m"), "3048 m");
    assert_eq!(band_label([2800.0, 3300.0], "m"), "2800–3300 m");
    assert_eq!(parse_optional(""), Ok(None));
    assert_eq!(parse_optional("2.5"), Ok(Some(2.5)));
    assert!(parse_optional("x").is_err());
    assert!(parse_optional("inf").is_err());
}

#[test]
fn labels() {
    assert_eq!(age_label(30.0), "30 s old");
    assert_eq!(age_label(600.0), "10 min old");
    assert_eq!(age_label(7.0 * 3600.0), "7.0 h old");
    assert_eq!(age_label(-1.0), "unknown age");
    assert_eq!(hhmm_utc(0), "00:00 UTC");
    assert_eq!(hhmm_utc(13 * 3_600_000 + 5 * 60_000), "13:05 UTC");
    assert_eq!(provider_label("open_meteo"), "Open-Meteo forecast");
    let high = plan_fixture("unreachable_high");
    assert!(status_label(&high, "ft").unwrap().contains("10827 ft"));
    assert!(status_label(&plan_fixture("ok"), "ft").is_none());
    assert!(
        status_label(&plan_fixture("unreachable_low"), "m")
            .unwrap()
            .contains("1200 m")
    );
    assert!(rail_exit_low(&plan_fixture("ok")));
}

#[test]
fn apply_gate_reason_comes_from_the_station() {
    let plan = plan_fixture("ok");
    let refused = status_fixture(
        Some(plan.clone()),
        (
            false,
            Some("Test fire mode: plans are not applied to fill targets."),
        ),
    );
    assert_eq!(
        apply_disabled_reason(&refused, refused.last_plan.as_ref(), true).unwrap(),
        "Test fire mode: plans are not applied to fill targets."
    );
    let ok = status_fixture(Some(plan.clone()), (true, None));
    assert_eq!(
        apply_disabled_reason(&ok, ok.last_plan.as_ref(), true),
        None
    );
    assert!(
        apply_disabled_reason(&ok, ok.last_plan.as_ref(), false)
            .unwrap()
            .contains("permission")
    );
    assert!(
        apply_disabled_reason(&ok, None, true)
            .unwrap()
            .contains("Compute")
    );
    let high = status_fixture(Some(plan_fixture("unreachable_high")), (true, None));
    assert!(
        apply_disabled_reason(&high, high.last_plan.as_ref(), true)
            .unwrap()
            .contains("does not reach")
    );
}

#[test]
fn confirm_lists_old_and_new_targets_and_inputs() {
    let lines = confirm_lines(&plan_fixture("ok"), "ft");
    assert_eq!(lines[0], "Nitrous fill mass target: 8.00 kg → 6.40 kg.");
    assert_eq!(lines[1], "Supercharge pressure target: 750 psi → 700 psi.");
    assert!(
        lines[2].contains("10000 ft") && lines[2].contains("9186–10827 ft"),
        "{}",
        lines[2]
    );
    assert!(lines[3].contains("Open-Meteo") && lines[3].contains("30 min old"));
    assert!(lines.last().unwrap().contains("Nothing is actuated"));
    assert_eq!(
        serde_json::to_value(ApplyRequest {
            plan_id: "plan-1".into()
        })
        .unwrap(),
        json!({"plan_id": "plan-1"})
    );
    assert_eq!(
        serde_json::to_value(CalibrateRequest {
            actual_apogee_m: None
        })
        .unwrap(),
        json!({"actual_apogee_m": null})
    );
}

#[test]
fn applied_note_only_while_targets_match() {
    let applied = Applied {
        plan: plan_fixture("ok"),
        applied_ms: 14 * 3_600_000 + 30 * 60_000,
        applied_by: Some("rylan".into()),
        new_targets: Targets {
            nitrous_target_mass_kg: 6.4,
            nitrous_target_pressure_psi: 700.0,
        },
        ..Default::default()
    };
    assert_eq!(
        applied_note(&applied, 6.4, 700.0, "ft").unwrap(),
        "Set by apogee plan for 10000 ft at 14:30 UTC by rylan"
    );
    assert!(applied_note(&applied, 6.5, 700.0, "ft").is_none());
    assert!(applied_note(&applied, 6.4, 650.0, "ft").is_none());
}

fn render(admin: bool, can_send: bool, status: Status) -> String {
    let mut dom = VirtualDom::new_with_props(
        |(admin, can_send, status): (bool, bool, Status)| {
            rsx! {
                ApogeePlannerView { theme: super::super::layout::ThemeConfig::default(), admin, can_send, initial: Some(status) }
            }
        },
        (admin, can_send, status),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn admin_edits_operators_read_only_but_compute() {
    let s = status_fixture(Some(plan_fixture("ok")), (true, None));
    let admin = render(true, true, s.clone());
    assert!(
        admin.contains("Save planner settings") && admin.contains("Import OpenRocket"),
        "{admin}"
    );
    assert!(admin.contains("Fetch forecast"));
    assert!(admin.contains("api.open-meteo.com/v1/forecast?latitude=31.76"));
    let operator = render(false, true, s.clone());
    assert!(
        operator.contains("Read only: an administrator"),
        "{operator}"
    );
    assert!(!operator.contains("Save planner settings") && !operator.contains("Import OpenRocket"));
    assert!(operator.contains("data-compute"));
    assert!(
        admin.contains("data-rehearse") && !operator.contains("data-rehearse"),
        "the firmware-sim rehearsal is admin only"
    );
    let viewer = render(false, false, s);
    assert!(viewer.contains("Command permission is required"));
}

#[test]
fn apply_disabled_with_station_reason_and_plan_shown() {
    let reason = "Integrated ground test fill already started (flight state NitrousFill).";
    let page = render(
        true,
        true,
        status_fixture(Some(plan_fixture("ok")), (false, Some(reason))),
    );
    assert!(page.contains(reason), "{page}");
    assert!(page.contains("6.40 kg") && page.contains("700 psi"));
    assert!(page.contains("data-rail-exit-low"));
    assert!(page.contains("Forecast is 7 h old."));
    let ok = render(
        true,
        true,
        status_fixture(Some(plan_fixture("ok")), (true, None)),
    );
    assert!(!ok.contains("data-apply-disabled-reason"), "{ok}");
}

#[test]
fn unreachable_plan_shows_max_and_blocks_apply() {
    let page = render(
        true,
        true,
        status_fixture(Some(plan_fixture("unreachable_high")), (true, None)),
    );
    assert!(
        page.contains("data-plan-unreachable") && page.contains("10827 ft"),
        "{page}"
    );
    assert!(page.contains("does not reach the target"));
}

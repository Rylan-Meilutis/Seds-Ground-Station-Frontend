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
        apply_disabled_reason(
            &refused,
            refused.last_plan.as_ref(),
            true,
            true,
            super::super::mission_phase::SettingsGate::Quiet
        )
        .unwrap(),
        "Test fire mode: plans are not applied to fill targets."
    );
    let ok = status_fixture(Some(plan.clone()), (true, None));
    assert_eq!(
        apply_disabled_reason(
            &ok,
            ok.last_plan.as_ref(),
            true,
            true,
            super::super::mission_phase::SettingsGate::Quiet
        ),
        None
    );
    assert!(
        apply_disabled_reason(
            &ok,
            ok.last_plan.as_ref(),
            false,
            true,
            super::super::mission_phase::SettingsGate::Quiet
        )
        .unwrap()
        .contains("permission")
    );
    assert!(
        apply_disabled_reason(
            &ok,
            None,
            true,
            true,
            super::super::mission_phase::SettingsGate::Quiet
        )
        .unwrap()
        .contains("Compute")
    );
    let high = status_fixture(Some(plan_fixture("unreachable_high")), (true, None));
    assert!(
        apply_disabled_reason(
            &high,
            high.last_plan.as_ref(),
            true,
            true,
            super::super::mission_phase::SettingsGate::Quiet
        )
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
    render_gated(admin, can_send, true, status)
}

fn render_gated(admin: bool, can_send: bool, editable: bool, status: Status) -> String {
    let mut dom = VirtualDom::new_with_props(
        |(admin, can_send, editable, status): (bool, bool, bool, Status)| {
            rsx! {
                ApogeePlannerView { theme: super::super::layout::ThemeConfig::default(), admin, can_send, fill_targets_editable: editable, initial: Some(status) }
            }
        },
        (admin, can_send, editable, status),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

/// The station's newer fields: band by factor, landing zone, regulators,
/// window, fires, recovery, the OpenRocket check and the apply preview.
fn station_status(preview: serde_json::Value) -> Status {
    let mut plan = plan_fixture("ok");
    plan.rail_exit_mps = 40.0;
    let extra: Plan = serde_json::from_value(json!({
        "sensitivity": [
            {"factor": "impulse", "label": "motor impulse ±10 %", "minus_apogee_m": 2700.0, "plus_apogee_m": 3400.0, "sigma_m": 350.0},
            {"factor": "wind", "label": "wind ±3.0 m/s", "minus_apogee_m": 3045.0, "plus_apogee_m": 3051.0, "sigma_m": 3.0},
            {"factor": "temperature", "label": "air and tank temperature ±3.0 °C", "minus_apogee_m": 3070.0, "plus_apogee_m": 3030.0, "sigma_m": 20.0},
            {"factor": "fill", "label": "fill cutoff ±0.07 kg", "minus_apogee_m": 3020.0, "plus_apogee_m": 3080.0, "sigma_m": 30.0}],
        "apogee_per_kg_m": 430.0,
        "limits": {"max_fill_kg": 8.9, "min_fill_kg": 4.1, "max_supercharge_psi": 750.0, "vapour_pressure_psi": 640.0,
            "limit_sources": ["planner MEOP 750 psi", "N2 regulator set pressure 1000 psi (station parameters)"],
            "fill_limit_sources": ["Launch mass window 4.00..9.00 kg less the ±0.07 kg fill tolerance"],
            "regulators": {"n2_psi": 1000.0, "n2o_psi": 750.0, "source": "station parameters", "supercharge": false},
            "launch_mass_window_kg": [4.0, 9.0]},
        "landing_zone": {"flight_plan_id": "fp-1767225600000-1a2b3c4d", "landing": {"lat_deg": 31.7612, "lon_deg": -102.0371},
            "landing_ellipse": {"semi_major_m": 640.0, "semi_minor_m": 210.0, "major_bearing_deg": 95.0}, "samples": 50, "compute_ms": 40.0},
        "physics_fit": {"source": "station", "reduced_chi2": 0.94, "fire_ids": ["2026-11-16_static"], "impulse_sigma_rel": 0.1,
            "quality": [{"fire": "2026-11-16_static", "impulse_error_pct": 1.2, "thrust_rms_n": 210.0, "tank_rms_psi": 18.0}]}
    }))
    .unwrap();
    plan.sensitivity = extra.sensitivity;
    plan.apogee_per_kg_m = extra.apogee_per_kg_m;
    plan.limits = extra.limits;
    plan.landing_zone = extra.landing_zone;
    plan.physics_fit = extra.physics_fit;
    let mut s = status_fixture(Some(plan), (true, None));
    let more: Status = serde_json::from_value(json!({
        "apply_preview": preview,
        "available_fires": [
            {"id": "2026-11-16_static", "label": "2026-11-16 static fire", "fill_kg": 5.65, "impulse_ns": 9192.0, "impulse_sigma_ns": 900.0, "has_thrust_curve": true, "selected": true},
            {"id": "2026-12-01_static", "label": "2026-12-01 static fire", "fill_kg": 7.0, "impulse_ns": 11000.0, "impulse_sigma_ns": 600.0, "has_thrust_curve": true, "selected": true}],
        "station_limits": {"regulators": {"n2_psi": 1000.0, "n2o_psi": 750.0, "source": "station parameters"}, "launch_mass_window_kg": [4.0, 9.0], "fill_tolerance_kg": 0.07},
        "station_pressure": {"pressure_pa": 90512.0, "age_s": 3.0, "source": "FC barometer"},
        "weather_fetch": {"last_error": "Forecast request failed: offline"},
        "recovery": {"source": "ork", "devices": [{"name": "Reefed Parachute", "kind": "parachute", "cd": 0.55, "area_m2": 2.48, "deploy_event": "apogee"},
            {"name": "Main Parachute", "kind": "parachute", "cd": 1.4, "area_m2": 9.93, "deploy_event": "altitude", "deploy_altitude_agl_m": 457.2}],
            "notes": ["Drogue: Reefed Parachute at apogee, 24.6 m/s at 1500 m AGL."]},
        "openrocket_check": [{"name": "IREC_STANDARDREPORT", "status": "uptodate", "openrocket": {"apogee_m": 2111.5}, "station": {"apogee_m": 2081.9}, "apogee_error_pct": -1.4}]
    }))
    .unwrap();
    s.apply_preview = more.apply_preview;
    s.available_fires = more.available_fires;
    s.station_limits = more.station_limits;
    s.station_pressure = more.station_pressure;
    s.weather_fetch = more.weather_fetch;
    s.recovery = more.recovery;
    s.openrocket_check = more.openrocket_check;
    s
}

fn preview(allowed: bool, refusal: Option<&str>, warnings: &[&str]) -> serde_json::Value {
    json!({"plan_id": "plan-1", "computed_ms": 1_795_000_000_000i64,
        "from": {"nitrous_target_mass_kg": 8.0, "nitrous_target_pressure_psi": 750.0},
        "to": {"nitrous_target_mass_kg": 6.4, "nitrous_target_pressure_psi": 700.0},
        "warnings": warnings, "basis": "Plan plan-1 computed 2026-11-30 17:40 UTC by operator: target 3048 m AGL, open_meteo weather.",
        "allowed": allowed, "refusal": refusal})
}

#[test]
fn set_as_fill_targets_follows_the_manual_edit_gate_and_the_station() {
    let ok = station_status(preview(true, None, &[]));
    let page = render_gated(false, true, true, ok.clone());
    assert!(page.contains("Set as fill targets"), "{page}");
    assert!(!page.contains("data-apply-disabled-reason"), "{page}");
    // Without command permission, and with Actions disabled: the manual-edit gate.
    assert!(
        render_gated(false, false, true, ok.clone())
            .contains("Command permission is required to set the fill targets")
    );
    let off = render_gated(false, true, false, ok.clone());
    assert!(
        off.contains("data-apply-disabled-reason")
            && off.contains("enable Actions to change the fill targets"),
        "{off}"
    );
    // The station refuses (above the regulator): its reason, never a silent clamp.
    let reason = "The plan's supercharge 800 psi is above the N2 regulator set pressure 700 psi; it can't be reached. Raise the regulator setting and compute again, or set the targets by hand.";
    let refused = render_gated(
        false,
        true,
        true,
        station_status(preview(false, Some(reason), &[])),
    );
    assert!(
        refused.contains("N2 regulator set pressure 700 psi"),
        "{refused}"
    );
    // The confirmation: old → new, each warning, the plan it came from, nothing else changes.
    let warn = station_status(preview(
        true,
        None,
        &[
            "The N2O regulator set pressure (600 psi) is below the N2O vapour pressure in the run tank (745 psi at 20.0 °C).",
        ],
    ));
    let lines = preview_lines(warn.apply_preview.as_ref().unwrap());
    assert_eq!(lines[0], "Nitrous fill mass target: 8.00 kg → 6.40 kg.");
    assert_eq!(lines[1], "Supercharge pressure target: 750 psi → 700 psi.");
    assert!(lines[2].starts_with("Warning: The N2O regulator"));
    assert!(lines[3].starts_with("From: Plan plan-1"));
    assert!(lines.last().unwrap().contains("The fill is not started"));
}

#[test]
fn supply_warnings_the_plan_would_raise_are_shown_in_the_stations_words() {
    let station = "N2O fill target 800 psi is above the N2O regulator set pressure 750 psi; it can't be reached.";
    let mut value = preview(true, None, &[]);
    value["supply_warnings"] = json!([station]);
    let status = station_status(value);
    let lines = preview_lines(status.apply_preview.as_ref().unwrap());
    assert!(
        lines.contains(&format!("Supply warning once applied: {station}")),
        "{lines:?}"
    );
    let page = render_gated(false, true, true, status);
    assert!(page.contains("data-apply-supply-warning"), "{page}");
    assert_eq!(page.matches("N2O fill target 800 psi").count(), 1, "{page}");
    // The same warning twice is shown twice and does not stop the page.
    let mut value = preview(true, None, &[]);
    value["supply_warnings"] = json!([station, station]);
    let twice = render_gated(false, true, true, station_status(value));
    assert_eq!(twice.matches("data-apply-supply-warning").count(), 2);
    // Older stations send none: nothing is shown.
    let none = render_gated(false, true, true, station_status(preview(true, None, &[])));
    assert!(!none.contains("data-apply-supply-warning"));
}

#[test]
fn the_station_fields_render() {
    let page = render(true, true, station_status(preview(true, None, &[])));
    for needle in [
        "data-plan-sensitivity",
        "motor impulse ±10 %",
        "fill cutoff ±0.07 kg",
        "Apogee per kg of fill",
        "N2 1000 psi, N2O 750 psi",
        "Tank pressure capped by",
        "N2O regulator (not supercharged: Supercharge off)",
        "Launch mass window",
        "4.00–9.00 kg",
        "data-show-landing-zone",
        "95% zone 1280 × 420 m",
        "data-ork-check",
        "IREC_STANDARDREPORT",
        "-1.4 %",
        "data-recovery",
        "Main Parachute",
        "data-fit-fire",
        "2026-12-01 static fire",
        "data-fit-quality",
        "reduced χ² 0.94",
        "data-station-pressure-reading",
        "905.1 hPa",
        "data-weather-fetch-error",
        "Relative humidity",
        "Automatic",
    ] {
        assert!(page.contains(needle), "{needle} missing");
    }
}

#[test]
fn humidity_and_the_fire_selection_round_trip() {
    let served = json!({"manual_weather": {"surface_temp_c": 20.0, "relative_humidity_pct": 55.0, "future": 1},
        "fit_fire_ids": null, "use_station_pressure": false});
    let mut s: Settings = serde_json::from_value(served).unwrap();
    assert_eq!(s.manual_weather.relative_humidity_pct, Some(55.0));
    assert!(s.fit_fire_ids().is_none() && !s.use_station_pressure());
    s.set_fit_fire_ids(Some(vec!["a".into()]));
    let saved = serde_json::to_value(&s).unwrap();
    assert_eq!(saved["fit_fire_ids"], json!(["a"]));
    assert_eq!(saved["manual_weather"]["relative_humidity_pct"], 55.0);
    assert_eq!(saved["manual_weather"]["future"], 1, "kept as served");
    s.set_fit_fire_ids(None);
    assert_eq!(
        serde_json::to_value(&s).unwrap()["fit_fire_ids"],
        serde_json::Value::Null,
        "null: every fire"
    );
}

/// Fragments for tests/apogee-planner-browser.mjs (run with GS_APOGEE_PLANNER_PREVIEW_DIR set).
#[test]
fn write_browser_preview_fragments() {
    let Some(dir) = std::env::var_os("GS_APOGEE_PLANNER_PREVIEW_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let regulator = "The plan's supercharge (800 psi) is above the N2 regulator set pressure (700 psi): raise the regulator setting and compute again, or set the targets by hand.";
    let window = "The plan's fill (8.95 kg ± 0.07 kg cutoff tolerance) is outside the 4.00..9.00 kg Launch mass window: compute it again.";
    let warn = "The N2O regulator set pressure (600 psi) is below the N2O vapour pressure in the run tank (745 psi at 20.0 °C): the fill stalls before the tank is full, and the planned fill may not be reached.";
    for (name, can_send, editable, p) in [
        ("permitted", true, true, preview(true, None, &[])),
        ("no-permission", false, true, preview(true, None, &[])),
        ("actions-disabled", true, false, preview(true, None, &[])),
        (
            "above-regulator",
            true,
            true,
            preview(false, Some(regulator), &[]),
        ),
        (
            "outside-window",
            true,
            true,
            preview(false, Some(window), &[]),
        ),
        ("warning", true, true, preview(true, None, &[warn])),
    ] {
        let status = station_status(p);
        std::fs::write(
            dir.join(format!("{name}.html")),
            render_gated(false, can_send, editable, status.clone()),
        )
        .unwrap();
        if name == "warning" {
            let lines = preview_lines(status.apply_preview.as_ref().unwrap());
            let mut dom = VirtualDom::new_with_props(
                |lines: Vec<String>| {
                    rsx! {
                        super::super::igt_view::ConfirmDialog { id: "gs26-apogee-apply-confirm", title: "Set this plan as the fill targets?".to_string(), lines,
                            confirm_label: "Set as fill targets".to_string(), busy: false, on_cancel: move |_| {}, on_confirm: move |_| {} }
                    }
                },
                lines,
            );
            dom.rebuild_in_place();
            std::fs::write(dir.join("confirm.html"), dioxus::ssr::render(&dom)).unwrap();
        }
    }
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
    // The administrator's settings are not shown to an operator at all: no
    // read-only copy, no disabled fields.
    assert!(!operator.contains("Read only"), "{operator}");
    assert!(!operator.contains("Target and weather") && !operator.contains("data-fit-fires"));
    assert!(admin.contains("Target and weather"));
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

#[test]
fn planner_settings_are_editable_with_actions_disabled_and_enabled() {
    // Saving the planner settings needs the settings permission only; Actions
    // gate "Set as fill targets" alone.
    let ok = station_status(preview(true, None, &[]));
    for actions_enabled in [false, true] {
        let page = render_gated(true, true, actions_enabled, ok.clone());
        assert!(page.contains("Save planner settings"), "{page}");
        let fieldsets: Vec<&str> = page
            .split("<fieldset")
            .skip(1)
            .map(|rest| rest.split('>').next().unwrap_or_default())
            .collect();
        assert!(!fieldsets.is_empty(), "{page}");
        assert!(
            fieldsets.iter().all(|tag| !tag.contains("disabled")),
            "actions_enabled={actions_enabled}: {fieldsets:?}"
        );
        assert_eq!(
            page.contains("enable Actions to change the fill targets"),
            !actions_enabled,
            "{page}"
        );
    }
}

#[test]
fn the_fit_defaults_to_the_most_recent_fire_on_newer_stations_and_all_on_older() {
    let fire = |id: &str, recent: bool, ms: Option<i64>| AvailableFire {
        id: id.into(),
        most_recent: recent,
        fire_ms: ms,
        ..AvailableFire::default()
    };
    let newer = [fire("a", false, Some(1)), fire("b", true, Some(2))];
    assert_eq!(default_fit_ids(&newer), vec!["b".to_owned()]);
    let older = [fire("a", false, None), fire("b", false, None)];
    assert_eq!(
        default_fit_ids(&older),
        vec!["a".to_owned(), "b".to_owned()]
    );
    assert_eq!(fire_name("Test fire", None), "Test fire");
    let excluded = ExcludedFire {
        id: "x".into(),
        label: "Simulated burn".into(),
        status: "rejected".into(),
        reason: Some("no burn detected".into()),
        reviewed_by: Some("station".into()),
        ..ExcludedFire::default()
    };
    assert_eq!(
        excluded_reason(&excluded),
        "rejected (no burn detected), reviewed by station"
    );
    let status: Status = serde_json::from_value(serde_json::json!({
        "excluded_fires": [{"id": "x", "label": "Simulated burn", "fire_ms": 5, "status": "accepted", "why": "simulated", "simulated": true}],
        "available_fires": [{"id": "b", "label": "Test fire", "fire_ms": 9, "most_recent": true, "selected": true}]
    }))
    .unwrap();
    assert_eq!(status.excluded_fires[0].why.as_deref(), Some("simulated"));
    assert!(status.available_fires[0].most_recent);
}

#[test]
fn a_locked_apply_names_why_the_actions_unlock_is_needed() {
    use super::super::mission_phase::SettingsGate;
    let ok = status_fixture(Some(plan_fixture("ok")), (true, None));
    let reason =
        |gate| apply_disabled_reason(&ok, ok.last_plan.as_ref(), true, false, gate).unwrap();
    assert!(reason(SettingsGate::Running).starts_with("A sequence is running: enable Actions"));
    assert!(reason(SettingsGate::Aborted).starts_with("The vehicle is aborted: enable Actions"));
    assert!(reason(SettingsGate::Unknown).starts_with("The station's phase is not known yet"));
    assert!(reason(SettingsGate::Flight).starts_with("Launch or flight is under way"));
    for gate in [
        SettingsGate::Aborted,
        SettingsGate::Unknown,
        SettingsGate::Flight,
    ] {
        assert!(!reason(gate).contains("sequence is running"), "{gate:?}");
    }
}

#[test]
fn a_confirmed_apply_is_checked_again_against_the_gate() {
    use super::super::mission_phase::SettingsGate as G;
    assert!(
        apply_allowed_now(true, G::Quiet, false),
        "quiet: permission is enough"
    );
    for gate in [G::Running, G::Aborted, G::Flight, G::Unknown] {
        assert!(
            !apply_allowed_now(true, gate, false),
            "{gate:?} without the unlock"
        );
        assert!(
            apply_allowed_now(true, gate, true),
            "{gate:?} with the unlock"
        );
    }
    assert!(
        !apply_allowed_now(false, G::Quiet, true),
        "never without permission"
    );
}

/// The planner's own dialog closes on a gate change: `use_on_gate_change`
/// fires on each change after mount, never at mount.
#[test]
fn the_planner_dialog_closes_when_the_gate_changes() {
    use super::super::mission_phase::{MISSION_PHASE, MissionPhaseView, use_on_gate_change};
    thread_local! {
        static CLOSED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    fn app() -> Element {
        use_on_gate_change(|| CLOSED.with(|c| c.set(c.get() + 1)));
        rsx! {}
    }
    let view =
        |json: serde_json::Value| -> MissionPhaseView { serde_json::from_value(json).unwrap() };
    let idle = view(
        serde_json::json!({"phase": "idle", "label": "Idle", "detailed": "Idle", "since_ms": 1}),
    );
    let idle_later = view(
        serde_json::json!({"phase": "idle", "label": "Idle", "detailed": "Idle", "since_ms": 9}),
    );
    let fill = view(
        serde_json::json!({"phase": "fill", "label": "Fill", "detailed": "Fill", "fill_activity": true, "since_ms": 2}),
    );
    let mut dom = VirtualDom::new(app);
    dom.in_runtime(|| *MISSION_PHASE.write() = Some(idle.clone()));
    dom.rebuild_in_place();
    let settle = |dom: &mut VirtualDom| {
        for _ in 0..5 {
            let _ = futures_util::FutureExt::now_or_never(dom.wait_for_work());
            dom.render_immediate_to_vec();
        }
    };
    settle(&mut dom);
    assert_eq!(CLOSED.with(|c| c.get()), 0, "not at mount");
    dom.in_runtime(|| *MISSION_PHASE.write() = Some(idle_later.clone()));
    settle(&mut dom);
    assert_eq!(CLOSED.with(|c| c.get()), 0, "the same gate keeps it open");
    dom.in_runtime(|| *MISSION_PHASE.write() = Some(fill.clone()));
    settle(&mut dom);
    assert_eq!(CLOSED.with(|c| c.get()), 1, "a sequence started");
    dom.in_runtime(|| *MISSION_PHASE.write() = None);
    settle(&mut dom);
    assert_eq!(CLOSED.with(|c| c.get()), 2, "the link dropped");
}

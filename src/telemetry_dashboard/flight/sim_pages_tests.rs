//! The Simulator pages' text and requests, with invented values.
use super::*;
use crate::telemetry_dashboard::flight::{
    sim_compare_view as cmp, sim_ff_flight_view as ff, sim_planning_view as plan,
    sim_refine_view as refine,
};
use serde_json::json;

const METRIC: Units = Units { metric: true };
const IMPERIAL: Units = Units { metric: false };

#[test]
fn the_pages_have_short_distinct_names() {
    let labels: Vec<&str> = Page::ALL.iter().map(|p| p.label()).collect();
    assert_eq!(
        labels,
        [
            "Runs",
            "Motors",
            "Flight",
            "Flight setup",
            "Targets",
            "Compare",
            "Refine"
        ]
    );
    let keys: std::collections::BTreeSet<&str> = Page::ALL.iter().map(|p| p.key()).collect();
    assert_eq!(keys.len(), Page::ALL.len());
}

#[test]
fn cards_show_a_fires_and_a_flights_key_numbers_in_the_users_units() {
    let fire = json!({"kind": "ground_test", "headline": {"impulse_ns": 9100.0, "peak_thrust_n": 2100.0, "burn_s": 5.4}});
    assert_eq!(
        card_figures(&fire, METRIC),
        vec![
            ("Impulse", "9,100 N·s".to_owned()),
            ("Peak thrust", "2,100 N".to_owned()),
            ("Burn", "5.4 s".to_owned())
        ]
    );
    let flight = json!({"kind": "flight", "headline": {"apogee_m": 3048.0, "max_speed_mps": 300.0, "drift_m": null}});
    let f = card_figures(&flight, IMPERIAL);
    assert_eq!(f[0], ("Apogee", "10,000 ft".to_owned()));
    assert_eq!(f.len(), 2, "no row for a missing figure");
}

#[test]
fn a_card_chart_needs_two_points() {
    assert!(spark_points(&json!({"x_s": [0], "y": [1], "kind": "thrust_n"})).is_none());
    assert_eq!(
        spark_points(&json!({"kind": "thrust_n", "x_s": [0, 1, 2], "y": [0, 900, 0]}))
            .unwrap()
            .len(),
        3
    );
    assert!(spark_points(&Value::Null).is_none());
}

#[test]
fn the_compare_request_names_only_what_was_chosen() {
    assert_eq!(cmp::compare_path("flight", &[], &[], &[]), None);
    let runs = vec!["sim-1".to_owned()];
    let recs = vec!["capture-2026-12-01".to_owned()];
    let fires = vec!["fire-1".to_owned()];
    assert_eq!(
        cmp::compare_path("flight", &runs, &recs, &fires).unwrap(),
        "/api/sim/compare?kind=flight&runs=sim-1&recordings=capture-2026-12-01"
    );
    assert_eq!(
        cmp::compare_path("fire", &runs, &recs, &fires).unwrap(),
        "/api/sim/compare?kind=fire&runs=sim-1&fires=fire-1"
    );
    assert_eq!(cmp::id_text("a/../b&c=d"), "a..bcd");
}

#[test]
fn the_compare_table_gives_value_delta_and_percent() {
    let row = json!({"key": "apogee_m", "quantity": "altitude"});
    let run = json!({"series": "sim-1", "value": 3150.0, "delta": 150.0, "pct": 5.0});
    assert_eq!(
        cmp::cell(&row, &run, "rec", METRIC),
        "3,150 m (+150 m, +5.0 %)"
    );
    let rec = json!({"series": "rec", "value": 3000.0, "delta": 0.0, "pct": 0.0});
    assert_eq!(
        cmp::cell(&row, &rec, "rec", METRIC),
        "3,000 m",
        "the reference has no delta"
    );
    let time = json!({"key": "burn_s", "quantity": "time"});
    let short = json!({"series": "sim-1", "value": 4.6, "delta": -0.4, "pct": -8.0});
    assert_eq!(
        cmp::cell(&time, &short, "rec", METRIC),
        "4.6 s (−0.4 s, −8.0 %)"
    );
    assert_eq!(
        cmp::cell(&row, &json!({"series": "x", "value": null}), "rec", METRIC),
        "No value"
    );
}

#[test]
fn typed_values_are_read_in_the_users_units() {
    assert_eq!(plan::metres_of("10000", IMPERIAL), Some(3048.0));
    assert_eq!(plan::metres_of("3000", METRIC), Some(3000.0));
    assert_eq!(plan::metres_of("ten", METRIC), None);
    assert!((plan::kg_of("22.046", IMPERIAL).unwrap() - 10.0).abs() < 1e-3);
    assert_eq!(plan::mass_unit(IMPERIAL), "lb");
}

#[test]
fn a_flight_setup_reads_as_planning_figures() {
    let s = json!({"status": "unreachable_high", "fill_mass_kg": 8.4, "supercharge_psi": 700.0, "apogee_m": 2900.0,
                   "apogee_band_m": [2800.0, 3000.0], "max_achievable_apogee_m": 2950.0, "time_to_apogee_s": 26.0,
                   "rail_exit_mps": 31.0, "max_mach": 0.82, "drift_m": 900.0});
    let tiles = plan::solution_tiles(&s, METRIC);
    assert_eq!(tiles[0], ("Fill mass", "8.40 kg".to_owned(), "fill"));
    assert_eq!(tiles[1].1, "700 psig");
    assert_eq!(tiles[2].1, "2,900 m (2,800 m to 3,000 m)");
    assert!(tiles.iter().any(|t| t.1 == "26 s"));
    assert!(plan::status_note("unreachable_high").is_some());
    assert!(plan::status_note("ok").is_none());
}

#[test]
fn refine_shows_the_stations_reason_when_the_worker_cannot() {
    let worker = json!({"features": [
        {"id": "refine", "available": false, "reason": "Needs FlightForge's worker API 1.8 or newer; this FlightForge has 1.6."},
        {"id": "manual_refine", "available": true, "reason": null}]});
    assert!(
        refine::feature_reason(&worker, "refine")
            .unwrap()
            .contains("1.8")
    );
    assert_eq!(refine::feature_reason(&worker, "manual_refine"), None);
    let fit = json!({"value": 1.12, "sigma": 0.03, "start": 1.0, "at_limit": false});
    assert_eq!(
        refine::fitted_text(&fit, "cd_scale", METRIC).unwrap(),
        "1.120 ± 0.030"
    );
    let mass = json!({"value": 21.4, "sigma": null, "at_limit": true});
    assert_eq!(
        refine::fitted_text(&mass, "dry_mass_kg", METRIC).unwrap(),
        "21.40 kg (at its limit: not a measurement)"
    );
    assert_eq!(refine::state_badge("interrupted").1, "Interrupted");
}

#[test]
fn refine_curves_become_lines_without_gaps_after_the_simulation_ends() {
    let curves = json!({"time_s": [0.0, 10.0, 20.0, 30.0], "measured_m": [0.0, 600.0, 1800.0, 1700.0],
                        "before_m": [0.0, 640.0, 1900.0, null], "after_m": [0.0, 605.0, 1810.0, null]});
    let lines = refine::curve_lines(&curves, METRIC);
    let names: Vec<&str> = lines.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(names, ["Recorded", "Before", "Refined"]);
    assert_eq!(
        lines[1].points.len(),
        3,
        "null where the simulation ended is left out"
    );
}

#[test]
fn a_coupled_flight_shows_both_impulses_and_whether_it_settled() {
    let rec = json!({"run_id": "r1", "state": "finished", "result": {
        "basis": "coupled", "apogee_m": 1500.0, "impulse_ns": 5040.0, "pad_impulse_ns": 5000.0,
        "impulse_gain_ns": 40.0, "impulse_gain_percent": 0.8,
        "coupled": {"passes": 3, "converged": true, "last_change_m": 0.2}}});
    let figures = ff::flight_figures(&rec, METRIC);
    assert!(
        figures.contains(&("Impulse in flight", "5,040 N·s".to_owned())),
        "{figures:?}"
    );
    assert!(figures.contains(&("Impulse at the pad", "5,000 N·s".to_owned())));
    assert!(figures.contains(&("Gain in flight", "+40 N·s (+0.8 %)".to_owned())));
    assert!(figures.contains(&("Converged", "Yes, 3 passes".to_owned())));
    assert_eq!(ff::basis_note(&rec), None);

    let mut unsettled = rec.clone();
    unsettled["result"]["coupled"] =
        json!({"passes": 5, "converged": false, "last_change_m": -1.2});
    let c = ff::converged_text(&unsettled["result"]["coupled"], METRIC).unwrap();
    assert!(
        c.starts_with("No: the apogee still moved") && c.ends_with("after 5 passes"),
        "{c}"
    );
    assert!(
        ff::basis_note(&unsettled)
            .unwrap()
            .contains("did not settle")
    );

    // An older worker: the pad curve, the station's reason, no coupled figures.
    let pad = json!({"run_id": "r1", "state": "finished", "result": {"basis": "pad_curve",
        "basis_reason": "Flown with the run's pad thrust curve: needs API 1.10.", "apogee_m": 1400.0,
        "impulse_ns": null, "pad_impulse_ns": null, "coupled": null}});
    assert_eq!(
        ff::basis_note(&pad).unwrap(),
        "Flown with the run's pad thrust curve: needs API 1.10."
    );
    assert_eq!(ff::flight_figures(&pad, METRIC).len(), 1);
    let flights = vec![
        json!({"id": "b", "run_id": "r2"}),
        pad.clone(),
        json!({"id": "old", "run_id": "r1"}),
    ];
    assert_eq!(ff::latest_for(&flights, "r1"), Some(pad));
    assert_eq!(ff::latest_for(&flights, "r9"), None);
}

#[test]
fn motor_factors_by_hand_send_only_typed_positive_numbers() {
    let typed = vec![
        ("cstar_efficiency".to_owned(), " 0.9 ".to_owned()),
        ("injector_cd".to_owned(), String::new()),
    ];
    assert_eq!(
        ff::typed_values(&typed).unwrap(),
        json!({"cstar_efficiency": 0.9})
    );
    assert!(ff::typed_values(&[("injector_cd".to_owned(), "0".to_owned())]).is_err());
    assert!(ff::typed_values(&[("injector_cd".to_owned(), "x".to_owned())]).is_err());
    assert!(ff::typed_values(&[]).is_err());
    let r = json!({"comparison": {"measured": {"impulse_ns": 5000.0}, "before": {"impulse_ns": 5300.0}, "after": {"impulse_ns": 5050.0}}});
    assert_eq!(
        ff::comparison_text(&r, METRIC).unwrap(),
        "Impulse 5,300 N·s → 5,050 N·s (fire 5,000 N·s)"
    );
}

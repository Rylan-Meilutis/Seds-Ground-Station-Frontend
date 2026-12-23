//! FlightForge's New flight: the form the station sends and the request back
//! (the station's contract fixtures: invented values only).
use super::*;
use crate::telemetry_dashboard::flight::sim_ff_flight_view as ff;
use crate::telemetry_dashboard::flight::sim_runs::Units;

const FORM: &str =
    include_str!("../../../tests/fixtures/backend-contract/sim/ff-new-flight-form.json");
const FLIGHT: &str =
    include_str!("../../../tests/fixtures/backend-contract/sim/ff-new-flight.json");

#[test]
fn the_form_has_flightforge_s_cards_and_says_why_a_choice_is_off() {
    let form: Value = serde_json::from_str(FORM).unwrap();
    assert_eq!(form["thrust_from"]["label"], "Thrust from");
    assert_eq!(chosen(&form["thrust_from"], &None), "motor_package");
    assert_eq!(chosen(&form["goal"], &Some("target".into())), "target");
    // The fixture's worker has no targets: the choice is off with a reason.
    let target = &form["goal"]["choices"][1];
    assert_eq!(target["label"], "Reach a target apogee");
    assert_eq!(target["available"], false);
    assert!(target["reason"].as_str().unwrap().contains("1.10"));
    let labels: Vec<&str> = form["vehicle"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Dry mass",
            "Diameter",
            "Cd",
            "Drag scale",
            "Under drogue",
            "Under main",
            "Main opens at",
            "Drogue delay"
        ]
    );
    // Every choice group has at most three: buttons, not selects (UI-STYLE).
    for g in [
        &form["thrust_from"],
        &form["goal"],
        &form["target"]["solve_for"],
        &form["vehicle"]["refined"],
        &form["launch"]["weather"],
        &form["nozzle_flow"],
    ] {
        assert!(g["choices"].as_array().unwrap().len() <= 3);
    }
}

#[test]
fn the_request_sends_only_what_was_chosen_or_typed() {
    let mut c = Choices::default();
    assert_eq!(
        request("sim-1", &c).unwrap(),
        json!({"run_id": "sim-1", "rail": {}, "typed": {}})
    );
    c.goal = Some("target".into());
    c.solve_for = Some("both".into());
    c.typed
        .insert("target.target_apogee_m".into(), "3000".into());
    c.typed.insert("vehicle.dry_mass_kg".into(), "22.5".into());
    c.typed.insert("typed.wind_m_s".into(), " 4 ".into());
    c.typed.insert("rail.angle_deg".into(), "".into());
    c.name = " Windy ".into();
    let body = request("sim-1", &c).unwrap();
    assert_eq!(body["target_apogee_m"], json!(3000.0));
    assert_eq!(body["solve_for"], "both");
    assert_eq!(body["name"], "Windy");
    assert!(
        body.get("vehicle").is_none(),
        "vehicle values go only with Edit values"
    );
    assert_eq!(body["typed"], json!({"wind_m_s": 4.0}));
    assert_eq!(body["rail"], json!({}));
    c.edit_vehicle = true;
    assert_eq!(
        request("sim-1", &c).unwrap()["vehicle"],
        json!({"dry_mass_kg": 22.5})
    );
    c.typed.insert("rail.length_m".into(), "nine".into());
    assert_eq!(request("sim-1", &c).unwrap_err(), "length_m");
}

#[test]
fn the_main_button_says_what_it_finds() {
    assert_eq!(primary_label("fly", "fill"), "Fly");
    assert_eq!(primary_label("target", "fill"), "Find the fill");
    assert_eq!(primary_label("target", "nitrogen"), "Find the nitrogen");
    assert_eq!(primary_label("target", "both"), "Find fill and nitrogen");
    assert_eq!(
        value_text(&json!({"value": 1.0, "unit": ""})).as_deref(),
        Some("1")
    );
    assert_eq!(
        value_text(&json!({"value": 890.016, "unit": "m"})).as_deref(),
        Some("890 m")
    );
    assert_eq!(
        value_text(&json!({"value": 0.157, "unit": "m"})).as_deref(),
        Some("0.157 m")
    );
    assert_eq!(value_text(&json!({"value": null})), None);
}

#[test]
fn the_result_has_flightforge_s_flight_numbers_weather_and_inputs() {
    let rec: Value = serde_json::from_str(FLIGHT).unwrap();
    let units = Units { metric: true };
    let s = ff::result_sections(&rec, units);
    let titles: Vec<&str> = s.iter().map(|(t, _)| *t).collect();
    assert_eq!(titles, ["Flight numbers", "Weather flown", "Inputs"]);
    let numbers = &s[0].1;
    assert_eq!(numbers[0], ("Apogee".to_owned(), "2,300 m".to_owned()));
    let landing = numbers.iter().find(|(l, _)| l == "Landing").unwrap();
    assert!(landing.1.ends_with("from the pad"), "{}", landing.1);
    assert_eq!(
        s[1].1[0],
        ("Wind at 10 m".to_owned(), "4.0 m/s from 230°".to_owned())
    );
    assert_eq!(
        ff::notes_of(&rec),
        ["The wind profile was flown: 6 levels."]
    );
}

#[test]
fn a_goal_the_worker_cannot_do_is_hidden_not_disabled() {
    let form: Value = serde_json::from_str(FORM).unwrap();
    // The fixture's worker is too old for targets: only "Fly this fill" is
    // offered, so the form shows no Goal choice at all.
    let goal = offered(&form["goal"]);
    let ids: Vec<&str> = goal["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["fly"]);
    let mut newer = form["goal"].clone();
    newer["choices"][1]["available"] = json!(true);
    assert_eq!(offered(&newer)["choices"].as_array().unwrap().len(), 2);
}

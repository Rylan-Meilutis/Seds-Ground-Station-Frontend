use super::*;
use serde_json::json;

fn station(ignored: Value, refuses_open: bool, reason: Value) -> Value {
    json!({"fill_mass_limit":{
        "limit_kg":8.9,"release_below_kg":8.6,"release_hold_s":10,"cell":"kg50",
        "reading_kg":9.1,"watched":true,"note":null,
        "locked":refuses_open,"ignored":ignored,"refuses_open":refuses_open,"reason":reason,
        "ignored_notice":"Fill mass limit ignored","storage_error":false,
        "switch":{"label":"Ignore fill mass limit","on":false,
            "path":"/api/gse/fill-mass-limit/ignore","permission":"Nitrous",
            "confirm":{"title":"Ignore the fill mass limit?","message":"Fill can open above 8.9 kg.","button":"Ignore limit"}}}})
}

#[test]
fn a_station_without_the_field_or_with_nothing_to_say_shows_nothing() {
    assert_eq!(notice(&json!({"phase":"idle"})), None);
    assert_eq!(notice(&station(Value::Null, false, Value::Null)), None);
}

#[test]
fn refusing_to_open_shows_the_station_reason_and_its_confirmation() {
    let n = notice(&station(
        Value::Null,
        true,
        json!("Fill valve refused: tank holds 9.1 kg (limit 8.9 kg)."),
    ))
    .unwrap();
    assert!(!n.ignored && !n.watch_only);
    assert_eq!(
        n.title,
        "Fill valve refused: tank holds 9.1 kg (limit 8.9 kg)."
    );
    assert_eq!(n.note, None);
    let switch = n.switch.unwrap();
    assert_eq!(
        (switch.label.as_str(), switch.ignore, switch.path.as_str()),
        (
            "Ignore fill mass limit",
            true,
            "/api/gse/fill-mass-limit/ignore"
        )
    );
    assert_eq!(switch.permission, "Nitrous");
    assert_eq!(
        switch.confirm,
        Some(Confirm {
            title: "Ignore the fill mass limit?".into(),
            message: "Fill can open above 8.9 kg.".into(),
            button: "Ignore limit".into(),
        })
    );
}

#[test]
fn an_ignored_limit_is_red_and_the_switch_turns_it_back_on_without_asking() {
    let mut status = station(
        json!({"by":"ops","at_ms":1,"reading_kg":9.1}),
        false,
        Value::Null,
    );
    status["fill_mass_limit"]["switch"]["label"] = json!("Stop ignoring");
    status["fill_mass_limit"]["switch"]["on"] = json!(true);
    status["fill_mass_limit"]["switch"]["confirm"] = Value::Null;
    let n = notice(&status).unwrap();
    assert!(n.ignored);
    assert_eq!(n.title, "Fill mass limit ignored");
    let switch = n.switch.unwrap();
    assert_eq!(
        (switch.label.as_str(), switch.ignore),
        ("Stop ignoring", false)
    );
    assert_eq!(switch.confirm, None);
}

#[test]
fn only_station_routes_and_station_texts_are_used() {
    let mut status = station(Value::Null, true, json!("Refused."));
    status["fill_mass_limit"]["switch"]["path"] = json!("https://elsewhere.invalid/x");
    assert_eq!(notice(&status).unwrap().switch, None);
    // No reason from the station: no made-up text.
    assert_eq!(notice(&station(Value::Null, true, Value::Null)), None);
    let mut status = station(
        json!({"by":"ops","at_ms":1,"reading_kg":9.1}),
        false,
        Value::Null,
    );
    status["fill_mass_limit"]["ignored_notice"] = Value::Null;
    assert_eq!(notice(&status), None);
}

#[test]
fn a_limit_that_cannot_be_watched_says_so_also_while_nothing_is_locked() {
    let note = "The fill mass limit cannot be watched: the 50 kg cell reading is frozen";
    let mut status = station(Value::Null, false, Value::Null);
    status["fill_mass_limit"]["watched"] = json!(false);
    status["fill_mass_limit"]["note"] = json!(note);
    let n = notice(&status).unwrap();
    assert!(n.watch_only && !n.ignored);
    assert_eq!(n.title, note);
    assert_eq!(n.note, None);
    assert_eq!(n.switch, None, "nothing to switch while nothing is locked");
    // Locked and not watched: the reason first, the note under it.
    let mut status = station(Value::Null, true, json!("Refused."));
    status["fill_mass_limit"]["note"] = json!(note);
    let n = notice(&status).unwrap();
    assert!(!n.watch_only);
    assert_eq!((n.title.as_str(), n.note.as_deref()), ("Refused.", Some(note)));
}

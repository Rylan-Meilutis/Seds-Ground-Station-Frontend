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
    assert_eq!(
        (n.title.as_str(), n.note.as_deref()),
        ("Refused.", Some(note))
    );
}

fn locked(ready: bool) -> Value {
    let mut status = station(Value::Null, true, json!("Nitrous is locked."));
    status["fill_mass_limit"]["release_ready"] = json!(ready);
    status["fill_mass_limit"]["reopen"] = json!({
        "label":"Allow Nitrous again","path":"/api/gse/fill-mass-limit/reopen",
        "permission":"Nitrous","shown":true,"available":ready,
        "unavailable_reason": if ready { Value::Null } else { json!("Wait for the mass to drop.") },
        "confirm":{"title":"Allow Nitrous again?","message":"Nothing opens now.","button":"Allow Nitrous again"}});
    status
}

#[test]
fn the_reopen_button_is_grey_with_the_reason_until_the_station_allows_it() {
    let reopen = notice(&locked(false)).unwrap().reopen.unwrap();
    assert_eq!(reopen.label, "Allow Nitrous again");
    assert!(!reopen.available);
    assert_eq!(
        reopen.unavailable_reason.as_deref(),
        Some("Wait for the mass to drop.")
    );
    let reopen = notice(&locked(true)).unwrap().reopen.unwrap();
    assert!(reopen.available);
    assert_eq!(reopen.permission, "Nitrous");
    let press = reopen.press();
    assert_eq!(
        (press.path.as_str(), &press.body),
        ("/api/gse/fill-mass-limit/reopen", &json!({}))
    );
    assert_eq!(
        press.confirm.map(|c| c.title),
        Some("Allow Nitrous again?".into())
    );
}

#[test]
fn the_reopen_button_only_while_shown_with_station_texts_and_routes() {
    let mut status = locked(true);
    status["fill_mass_limit"]["reopen"]["shown"] = json!(false);
    assert_eq!(notice(&status).unwrap().reopen, None);
    let mut status = locked(true);
    status["fill_mass_limit"]["reopen"]["path"] = json!("https://elsewhere.invalid/x");
    assert_eq!(notice(&status).unwrap().reopen, None);
    let mut status = locked(true);
    status["fill_mass_limit"]["reopen"]["label"] = Value::Null;
    assert_eq!(notice(&status).unwrap().reopen, None);
    // No `available` from the station: not available.
    let mut status = locked(true);
    status["fill_mass_limit"]["reopen"]["available"] = Value::Null;
    assert!(!notice(&status).unwrap().reopen.unwrap().available);
}

#[test]
fn the_switch_is_grey_with_the_station_reason_while_unavailable() {
    let mut status = station(Value::Null, true, json!("Refused."));
    // A station without the field: as before.
    assert!(notice(&status).unwrap().switch.unwrap().available);
    status["fill_mass_limit"]["switch"]["available"] = json!(false);
    status["fill_mass_limit"]["switch"]["unavailable_reason"] =
        json!("Only while it locks Nitrous or during a fill.");
    let switch = notice(&status).unwrap().switch.unwrap();
    assert!(!switch.available);
    assert_eq!(
        switch.unavailable_reason.as_deref(),
        Some("Only while it locks Nitrous or during a fill.")
    );
    assert_eq!(switch.press().body, json!({"ignore": true}));
}

#[test]
fn a_confirmation_ends_once_its_button_is_unavailable_and_does_not_come_back() {
    let ready = notice(&locked(true)).unwrap();
    let (switch, reopen) = offered(&ready, |_| true);
    let mut asking = Some(reopen.clone().unwrap().press());
    assert!(settle(&mut asking, switch.as_ref(), reopen.as_ref()).is_some());
    // The mass rose again: the button is unavailable, the wait ends.
    let waiting = notice(&locked(false)).unwrap();
    let (switch, reopen) = offered(&waiting, |_| true);
    assert_eq!(settle(&mut asking, switch.as_ref(), reopen.as_ref()), None);
    assert_eq!(asking, None, "the stale confirmation is cleared");
    // Available again: no dialog by itself.
    let (switch, reopen) = offered(&ready, |_| true);
    assert_eq!(settle(&mut asking, switch.as_ref(), reopen.as_ref()), None);
    // The button gone altogether ends it too.
    let mut asking = Some(ready.reopen.clone().unwrap().press());
    assert_eq!(settle(&mut asking, None, None), None);
    assert_eq!(asking, None);
}

#[test]
fn a_viewer_without_the_permission_sees_neither_button() {
    let n = notice(&locked(true)).unwrap();
    assert_eq!(offered(&n, |_| false), (None, None));
    let (switch, reopen) = offered(&n, |permission| permission == "Nitrous");
    assert!(switch.is_some() && reopen.is_some());
}

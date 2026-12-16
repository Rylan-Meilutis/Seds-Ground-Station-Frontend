// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! The page with the sample descriptions of the contract: what FlightForge says now, a newer and an older one.
//! All values are invented.

use gs_sim_core::api::State;
use gs_sim_core::form;
use gs_sim_core::run::Page;
use gs_sim_core::site;
use serde_json::{Value, json};

const TIME: &str = "2026-12-10T07:00:00Z";
const NOW: &str = include_str!("../../../contract/describe-now.json");
const NEWER: &str = include_str!("../../../contract/describe-newer.json");
const OLDER: &str = include_str!("../../../contract/describe-older.json");
const PRESSURE: &str = "outside_pressure_psia";

/// Takes the lines that the page wants to send, as (id, method, params).
fn sent(page: &mut Page) -> Vec<(u64, String, Value)> {
    let read = |line: &String| {
        let mut m: Value = serde_json::from_str(line).unwrap();
        let method = m["method"].as_str().unwrap().to_string();
        (m["id"].as_u64().unwrap(), method, m["params"].take())
    };
    page.take_lines().iter().map(read).collect()
}

fn reply(page: &mut Page, id: u64, result: Value) {
    page.receive(&json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string());
}

/// Expects one call and answers it.
fn answer(page: &mut Page, method: &str, result: Value) -> Value {
    let mut calls = sent(page);
    assert_eq!(calls.len(), 1, "{calls:?}");
    let (id, name, params) = calls.remove(0);
    assert_eq!(name, method);
    reply(page, id, result);
    params
}

fn fine() -> Value {
    json!({"ok": true, "problems": [], "saved_run": null})
}

fn event(page: &mut Page, job: &str, n: u64, state: &str, run: Option<&str>) {
    let mut params = json!({"watch": "w1", "job": job, "n": n, "state": state, "done": 0, "total": 1, "failed": 0, "unit": "runs"});
    if let Some(run) = run {
        params["run"] = run.into();
    }
    page.receive(&json!({"jsonrpc": "2.0", "method": "event", "params": params}).to_string());
}

/// The page up to its first check, which is not answered yet.
fn open(sample: &str) -> Page {
    let mut sample: Value = serde_json::from_str(sample).unwrap();
    let mut page = Page::new("test", "standalone");
    let hello =
        json!({"program": "0", "api": sample["api"], "capabilities": sample["capabilities"]});
    answer(&mut page, "system.hello", hello);
    answer(&mut page, "system.describe", sample["describe"].take());
    let motor = json!({"id": sample["motor"]["motor"], "use": "test", "table_ready": true});
    answer(&mut page, "motors.list", json!({"motors": [motor]}));
    answer(&mut page, "motors.get", sample["motor"].take());
    assert_eq!(page.error, None);
    page
}

/// A page with checked inputs whose run has started as job `j-0`.
fn started() -> (Page, Value) {
    let mut page = open(NOW);
    answer(&mut page, "job.validate", fine());
    page.set_weather(site::standard(890.0, TIME));
    assert!(!page.can_run(), "changed inputs are not checked yet");
    answer(&mut page, "job.validate", fine());
    page.start("j-1");
    page.start("j-2");
    let accepted = json!({"job": "j-0", "state": "queued", "key": "k", "from_saved": false});
    let request = answer(&mut page, "job.submit", accepted);
    (page, request)
}

fn run() -> Value {
    json!({"run": "r-0", "name": "", "kind": "run", "state": "finished", "motor": "teapot", "inputs": {}, "conditions": {},
        "results": {"pour_time": {"unit": "s", "value": 2.346}, "sweetness": {"unit": "N s", "value": 100.4}, "extra": {"unit": "m", "value": 7}},
        "model_current": true, "tables_here": true, "messages": []})
}

fn labels(page: &Page) -> Vec<(String, Vec<String>)> {
    let names = |s: &form::Section| s.items.iter().map(|i| i.input.name.clone()).collect();
    page.sections()
        .iter()
        .map(|s| (s.label.to_string(), names(s)))
        .collect()
}

#[test]
fn from_the_inputs_to_the_results() {
    let (mut page, request) = started();
    assert_eq!(request["job"], "j-1");
    let pressure = &request["conditions"]["pressure_psia"]["value"];
    assert!(pressure.is_number());
    assert_eq!(
        request["inputs"],
        json!({PRESSURE: pressure}),
        "only what was changed is sent"
    );
    // An event comes before the answer to job.watch, which then is older.
    event(&mut page, "j-0", 5, "running", None);
    let snapshot = json!({"job": "j-0", "n": 2, "state": "queued", "done": 0, "total": 1, "failed": 0, "unit": "runs"});
    let watch = answer(
        &mut page,
        "job.watch",
        json!({"watch": "w1", "snapshot": snapshot}),
    );
    assert_eq!(watch["job"], "j-0", "the job of the answer counts");
    assert_eq!(page.progress.as_ref().unwrap().state, State::Running);
    assert!(!page.can_run());
    event(&mut page, "j-other", 9, "failed", None);
    event(&mut page, "j-0", 6, "finished", Some("r-0"));
    answer(&mut page, "runs.get", run());
    let curves =
        json!({"time_s": [0, 1], "columns": {"flow_kg_s": {"unit": "kg/s", "values": [1, null]}}});
    let asked = answer(&mut page, "runs.series", curves);
    assert_eq!(asked["columns"], json!(["flow_kg_s"]));
    assert!(page.series["flow"].is_ok());
    let rows = form::results(&page.about, page.run.as_ref().unwrap());
    let texts: Vec<_> = rows
        .iter()
        .map(|r| (r.label.as_str(), r.text.as_str(), r.key))
        .collect();
    let expected = [
        ("Sweetness", "100 N s", true),
        ("Pour time", "2.35 s", false),
        ("extra", "7 m", false),
    ];
    assert_eq!(
        texts, expected,
        "a result without a description is shown too"
    );
    assert!(page.can_run());
}

#[test]
fn a_saved_run_is_shown_at_once() {
    let mut page = open(NOW);
    answer(&mut page, "job.validate", fine());
    page.start("j-1");
    let saved =
        json!({"job": "j-0", "state": "finished", "key": "k", "from_saved": true, "run": "r-0"});
    answer(&mut page, "job.submit", saved);
    let snapshot = json!({"job": "j-0", "n": 4, "state": "finished", "done": 1, "total": 1, "failed": 0, "unit": "runs", "run": "r-0"});
    answer(
        &mut page,
        "job.watch",
        json!({"watch": "w1", "snapshot": snapshot}),
    );
    answer(&mut page, "runs.get", run());
    assert!(page.from_saved && page.run.is_some());
}

#[test]
fn the_page_follows_the_description() {
    let groups = labels(&open(NOW));
    assert_eq!(
        groups.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        ["Filling", "Place", "Spout"]
    );
    assert_eq!(groups[1].1, [PRESSURE]);
}

#[test]
fn newer_flightforge() {
    let mut page = open(NEWER);
    let groups = labels(&page);
    assert!(groups.contains(&(
        "Stirring".into(),
        vec!["spoon_speed".into(), "spoon_path".into()]
    )));
    assert_eq!(
        groups.last().unwrap(),
        &("More".into(), vec!["steam".into()]),
        "a group that is not listed"
    );
    let sections = page.sections();
    let unknown: Vec<_> = sections
        .iter()
        .flat_map(|s| &s.items)
        .filter(|i| i.notice().is_some())
        .collect();
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0].input.name, "spoon_path");
    drop(sections);
    let missing = page.missing().join("\n");
    assert!(missing.contains("\"Paint\" needs a newer app"), "{missing}");
    sent(&mut page);
    page.enter("spoon_speed", "5", TIME);
    let request = answer(&mut page, "job.validate", fine());
    assert_eq!(
        request["inputs"],
        json!({"spoon_speed": 5.0}),
        "a new input works without an app change"
    );
    page.choose_kind("paint");
    assert_eq!(page.kind, "run");
    page.choose_kind("taste");
    let request = answer(&mut page, "job.validate", fine());
    assert_eq!(
        request["kind"], "taste",
        "an unknown kind uses the generic form"
    );
    assert!(
        page.missing()
            .join("\n")
            .contains("The graph \"Cloud\" needs a newer app.")
    );
}

#[test]
fn older_flightforge() {
    let mut page = open(OLDER);
    let missing = page.missing().join("\n");
    for part in ["ranges", "comparing values", "export", "place and weather"] {
        assert!(missing.contains(part), "{part}: {missing}");
    }
    assert!(
        page.site_pressure().is_none(),
        "no map without an input for its pressure"
    );
    answer(&mut page, "job.validate", fine());
    page.set_weather(site::standard(890.0, TIME));
    let request = answer(&mut page, "job.validate", fine());
    assert_eq!(request["inputs"], json!({}));
    assert!(
        request.get("conditions").is_none(),
        "it would refuse what it does not know"
    );
    assert!(page.can_run());
}

#[test]
fn versions_that_do_not_fit_are_named() {
    for (api, capabilities) in [("2.0", json!(["describe"])), ("1.0", json!([]))] {
        let mut page = Page::new("test", "standalone");
        answer(
            &mut page,
            "system.hello",
            json!({"program": "9", "api": api, "capabilities": capabilities}),
        );
        assert!(
            page.error.as_ref().unwrap().contains("pdate"),
            "{:?}",
            page.error
        );
        assert!(sent(&mut page).is_empty());
    }
    let mut page = Page::new("test", "standalone");
    answer(
        &mut page,
        "system.hello",
        json!({"program": "9", "api": "1.5", "capabilities": ["describe"]}),
    );
    answer(&mut page, "system.describe", json!({"format": 2}));
    assert!(page.error.unwrap().contains("newer app"));
}

#[test]
fn every_type_of_input_is_sent_as_described() {
    let mut page = open(NOW);
    sent(&mut page);
    for (name, text) in [
        ("spout_area_mm2", "follow"),
        ("lid", "open"),
        ("stir", "true"),
        ("spout_factor", " 2 "),
    ] {
        page.enter(name, text, TIME);
    }
    let request = sent(&mut page).pop().unwrap().2;
    assert_eq!(
        request["inputs"],
        json!({"spout_area_mm2": "follow", "lid": "open", "stir": true, "spout_factor": 2.0})
    );
}

#[test]
fn a_wrong_text_is_never_sent() {
    let mut page = open(NOW);
    sent(&mut page);
    for (name, text) in [
        ("syrup_mass_kg", "much"),
        ("lid", "ajar"),
        ("stir", "maybe"),
        ("spout_factor", "NaN"),
    ] {
        page.enter(name, text, TIME);
        assert!(sent(&mut page).is_empty(), "{name}");
        assert!(!page.can_run());
        page.enter(name, "", TIME);
        sent(&mut page);
    }
}

#[test]
fn an_old_check_does_not_count_for_new_inputs() {
    let mut page = open(NOW);
    let first = sent(&mut page).remove(0).0;
    page.enter("syrup_temperature_c", "70", TIME);
    reply(&mut page, first, fine());
    assert!(!page.can_run());
    let problem = |field: &str| json!({"code": "out_of_range", "text": field, "field": field, "retry": false});
    let problems = json!([problem("syrup_temperature_c"), problem("not_on_the_page")]);
    answer(
        &mut page,
        "job.validate",
        json!({"ok": false, "problems": problems, "saved_run": null}),
    );
    assert!(!page.can_run());
    let sections = page.sections();
    assert_eq!(
        page.problem(&sections[0].items[1]).as_deref(),
        Some("syrup_temperature_c")
    );
    assert_eq!(
        page.other_problems().len(),
        1,
        "a problem of an unknown input is shown too"
    );
}

#[test]
fn all_reasons_for_a_visible_input_reach_the_page() {
    let mut page = open(NOW);
    let reason = |text: &str| json!({"code": "invalid_params", "text": text, "field": "syrup_temperature_c", "retry": false});
    let problems = [reason("First reason."), reason("Second reason.")];
    answer(
        &mut page,
        "job.validate",
        json!({"ok": false, "problems": problems, "saved_run": null}),
    );
    let groups = page.sections();
    let shown = page.problem(&groups[0].items[1]).unwrap();
    assert_eq!(
        shown.lines().collect::<Vec<_>>(),
        ["First reason.", "Second reason."]
    );
    assert!(page.other_problems().is_empty());
}

#[test]
fn a_typed_pressure_wins_over_new_weather() {
    let mut page = open(NOW);
    page.enter(PRESSURE, "13.25", TIME);
    sent(&mut page);
    page.set_weather(site::standard(182.0, TIME));
    let request = answer(&mut page, "job.validate", fine());
    assert_eq!(request["inputs"][PRESSURE], 13.25);
    assert_eq!(request["conditions"]["pressure_psia"]["source"], "typed");
}

#[test]
fn a_refused_start_can_be_tried_again() {
    let mut page = open(NOW);
    answer(&mut page, "job.validate", fine());
    page.start("j-1");
    let id = sent(&mut page).remove(0).0;
    let problem = json!({"code": "disk_full", "text": "The disk is full.", "retry": true});
    page.receive(
        &json!({"id": id, "error": {"code": -32000, "message": "disk_full", "data": problem}})
            .to_string(),
    );
    assert_eq!(page.error.as_deref(), Some("The disk is full."));
    assert!(page.can_run());
}

#[test]
fn late_curves_of_the_run_before_are_dropped() {
    let (mut page, _) = started();
    sent(&mut page);
    event(&mut page, "j-0", 3, "finished", Some("r-0"));
    answer(&mut page, "runs.get", run());
    let curves = sent(&mut page).remove(0).0;
    page.start("j-3");
    reply(&mut page, curves, json!({"time_s": [0], "columns": {}}));
    assert!(page.series.is_empty());
}

#[test]
fn selecting_a_site_stays_local_until_checked_and_preserves_typed_conditions() {
    let mut page = open(NOW);
    page.enter(PRESSURE, "13.25", TIME);
    sent(&mut page);
    let place = site::Place {
        latitude: 5.,
        longitude: 15.,
        name: Some("Sample lake".to_owned()),
        source: site::Source::Map,
        from: None,
        accuracy_m: None,
        time: TIME.into(),
        fetched: None,
    };
    page.select_place(place.clone());
    let request = answer(&mut page, "job.validate", fine());
    assert_eq!(request["conditions"]["place"], json!(place));
    assert_eq!(request["conditions"]["pressure_psia"]["source"], "typed");
    assert!(sent(&mut page).is_empty());
    let mut legacy = open(OLDER);
    sent(&mut legacy);
    legacy.select_place(place.clone());
    assert_eq!(legacy.conditions.place, None);
    assert!(sent(&mut legacy).is_empty());
    page.select_place(site::Place {
        latitude: f64::NAN,
        ..place.clone()
    });
    assert_eq!(page.conditions.place, Some(place));
    assert!(sent(&mut page).is_empty());
}

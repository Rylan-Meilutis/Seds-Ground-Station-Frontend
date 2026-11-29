use super::*;
pub(super) fn run() -> Snapshot {
    serde_json::from_value(serde_json::json!({"version":1,"key":{"backend_instance":"11111111111111111111111111111111","reset_epoch":"2222222222222222","run_id":"33333333333333333333333333333333"},"revision":1,"kind":"nitrogen_test","outcome":"running","origin_client":"origin-a","title":"Nitrogen test","message":"Watching tank pressure","current_step":"raise-0","next_step":"hold-0","steps":[{"id":"raise-0","label":"Raise pressure","state":"watching","watch":[{"id":"tank-pt","label":"Tank pressure","target":50.0,"observed":42.0,"unit":"psi","age_ms":0,"valid_for_ms":2000,"evidence":"measured"}]},{"id":"hold-0","label":"Verify hold","state":"planned","watch":[]}],"observed_age_ms":0,"valid_for_ms":2000,"cancel_allowed":true})).unwrap()
}
#[test]
fn output_display_is_separate_from_revision_proofs_and_never_refreshes_sensors() {
    let snapshot = run();
    let mut header:Envelope=serde_json::from_value(serde_json::json!({"version":1,"backend_instance":snapshot.key.backend_instance,"reset_epoch":snapshot.key.reset_epoch,"cancel_api_version":1,"active":[snapshot.clone()],"terminal":[],"reporting_error":null,"board_display":{"VB":{"connected":true,"known":true,"boot":"0000000000000002","epoch":3,"outputs":5,"outputs_age_ms":0}}})).unwrap();
    let mut model = Model::default();
    model.accept_envelope(0, header.clone(), 0, 0).unwrap();
    let mut output = snapshot.steps[0].watch[0].clone();
    output.id = "board-output-0".into();
    assert_eq!(
        board_output_display(&output, &model.output_display()),
        Some(Value::Boolean(true))
    );
    assert_eq!(
        board_output_display(&snapshot.steps[0].watch[0], &model.output_display()),
        None,
        "measured pressure never uses board heartbeat/output authority"
    );
    header.board_display.get_mut("VB").unwrap().outputs = Some(0);
    model
        .accept_envelope(0, header.clone(), 30000, 30000)
        .unwrap();
    assert_eq!(model.panels()[0].snapshot.revision, 1);
    assert_eq!(
        board_output_display(&output, &model.output_display()),
        Some(Value::Boolean(false)),
        "mutable display does not falsify frozen watch revisions"
    );
    assert!(
        model.panels()[0]
            .observed_value(&snapshot.steps[0].watch[0], 33000)
            .is_none(),
        "old sensor receipt remains expired"
    );
    header.board_display.get_mut("VB").unwrap().connected = false;
    header.board_display.get_mut("VB").unwrap().known = false;
    model.accept_envelope(0, header, 31000, 31000).unwrap();
    assert_eq!(board_output_display(&output, &model.output_display()), None);
    assert!(
        board_output_metadata_present(&output, &model.board_display),
        "explicit disconnect suppresses fallback to any still-fresh producer watch"
    );
    model.retire_source();
    assert!(model.board_display.is_empty());
}
#[test]
fn display_metadata_schema_is_bounded_and_missing_old_fields_are_strict() {
    let snapshot = run();
    let make = |display: serde_json::Value| {
        serde_json::from_value::<Envelope>(serde_json::json!({"version":1,"backend_instance":snapshot.key.backend_instance,"reset_epoch":snapshot.key.reset_epoch,"cancel_api_version":1,"active":[snapshot.clone()],"terminal":[],"reporting_error":null,"board_display":display})).unwrap()
    };
    let mut model = Model::default();
    model
        .accept_envelope(0, make(serde_json::json!({})), 0, 0)
        .unwrap();
    assert!(model.board_display.is_empty());
    for display in [
        serde_json::json!({"FC":{"connected":true,"known":false,"boot":null,"epoch":null,"outputs":null}}),
        serde_json::json!({"AB":{"connected":false,"known":true,"boot":"0000000000000001","epoch":1,"outputs":0}}),
        serde_json::json!({"AB":{"connected":true,"known":false,"boot":"x".repeat(4096),"epoch":null,"outputs":null}}),
    ] {
        assert!(
            Model::default()
                .accept_envelope(0, make(display), 0, 0)
                .is_err()
        );
    }
}
fn display_boards(value: bool, age: u64, boot: &str) -> BoardDisplayMap {
    [(
        "VB".into(),
        BoardDisplay {
            connected: true,
            known: true,
            boot: Some(boot.into()),
            epoch: Some(3),
            outputs: Some(u32::from(value)),
            outputs_age_ms: Some(age),
        },
    )]
    .into_iter()
    .collect()
}
fn display_panel(value: bool, age: u64, received: u64) -> Panel {
    let mut snapshot = run();
    snapshot.observed_age_ms = age;
    let watch = &mut snapshot.steps[0].watch[0];
    watch.id = "board-output-0".into();
    watch.observed = Some(Value::Boolean(value));
    watch.evidence = Evidence::BoardReported;
    watch.unit = None;
    let mut model = Model::default();
    model.accept(0, snapshot, received, received).unwrap();
    model.panels()[0].clone()
}
#[test]
fn latest_output_source_wins_in_both_directions_without_duplicate_restamping() {
    let mut cache = OutputCache::default();
    let panel = display_panel(true, 0, 100);
    cache.observe(
        &display_boards(false, 10000, "0000000000000002"),
        std::slice::from_ref(&panel),
        100,
    );
    assert_eq!(cache.values().get(&0), Some(&true));
    cache.observe(
        &display_boards(false, 11000, "0000000000000002"),
        std::slice::from_ref(&panel),
        1100,
    );
    assert_eq!(cache.receipts[&0].received_at, 100);
    assert_eq!(cache.receipts[&0].source_age_ms, 0);
    cache.observe(
        &display_boards(false, 13000, "0000000000000002"),
        &[panel],
        3100,
    );
    assert_eq!(
        cache.values().get(&0),
        Some(&true),
        "producer expiry cannot resurrect an older QUERY mask"
    );
    cache.observe(
        &display_boards(false, 0, "0000000000000002"),
        &[display_panel(true, 1500, 4100)],
        4100,
    );
    assert_eq!(
        cache.values().get(&0),
        Some(&false),
        "new QUERY supersedes an older still-fresh producer receipt"
    );
    cache.observe(
        &display_boards(false, 1000, "0000000000000002"),
        &[display_panel(true, 0, 5100)],
        5100,
    );
    assert_eq!(cache.values().get(&0), Some(&true));
    assert!(cache.receipts.len() <= 5);
}
#[test]
fn disconnect_and_boot_fences_never_resurrect_prechange_producer_or_query_outputs() {
    let mut cache = OutputCache::default();
    let boot = "0000000000000002";
    cache.observe(
        &display_boards(false, 10000, boot),
        &[display_panel(true, 0, 100)],
        100,
    );
    cache.observe(
        &[("VB".into(), BoardDisplay::default())]
            .into_iter()
            .collect(),
        &[],
        1100,
    );
    assert!(cache.values().is_empty());
    cache.observe(
        &display_boards(false, 12000, boot),
        &[display_panel(true, 1500, 2100)],
        2100,
    );
    assert!(
        cache.values().is_empty(),
        "nothing from before disconnect returns on reconnect"
    );
    cache.observe(&display_boards(false, 0, boot), &[], 3100);
    assert_eq!(cache.values().get(&0), Some(&false));
    cache.observe(
        &display_boards(false, 0, "0000000000000004"),
        &[display_panel(true, 500, 4100)],
        4100,
    );
    assert_eq!(cache.values().get(&0), Some(&false));
    cache.observe(
        &display_boards(false, 1000, "0000000000000004"),
        &[display_panel(true, 1500, 5100)],
        5100,
    );
    assert_eq!(cache.values().get(&0), Some(&false));
    cache.observe(
        &display_boards(false, 2000, "0000000000000004"),
        &[display_panel(true, 0, 6100)],
        6100,
    );
    assert_eq!(cache.values().get(&0), Some(&true));
}
#[test]
fn output_cache_missing_invalid_clock_sensor_and_historical_sources_fail_closed() {
    let mut cache = OutputCache::default();
    let boards = display_boards(false, 10000, "0000000000000002");
    let mut panel = display_panel(true, 0, 100);
    panel.snapshot.steps[0].watch[0].evidence = Evidence::Measured;
    cache.observe(&boards, std::slice::from_ref(&panel), 100);
    assert_eq!(
        cache.values().get(&0),
        Some(&false),
        "measured sensor cannot supply display state"
    );
    panel.snapshot.steps[0].watch[0].evidence = Evidence::BoardReported;
    panel.historical = true;
    cache.observe(&boards, std::slice::from_ref(&panel), 200);
    assert_eq!(cache.values().get(&0), Some(&false));
    panel.historical = false;
    panel.snapshot.outcome = Outcome::Passed;
    cache.observe(&boards, &[panel], 300);
    assert_eq!(cache.values().get(&0), Some(&false));
    assert!(!cache.observe(&boards, &[], 299));
    assert!(
        cache.values().is_empty(),
        "clock rollback erases display receipts"
    );
    cache.observe(&BoardDisplayMap::new(), &[], 400);
    assert!(cache.values().is_empty());
    let mut invalid = boards;
    invalid.get_mut("VB").unwrap().outputs_age_ms = None;
    cache.observe(&invalid, &[], 500);
    assert!(cache.values().is_empty());
}
#[test]
fn every_actions_client_observes_identical_steps_and_origin_minimizes_elsewhere() {
    let value = run();
    let mut origin = Model::default();
    let mut observer = Model::default();
    for m in [&mut origin, &mut observer] {
        m.set_source(1);
        m.set_surface(true);
        m.accept(1, value.clone(), 100, 100).unwrap();
    }
    assert_eq!(origin.panels()[0].snapshot, observer.panels()[0].snapshot);
    assert!(!origin.panels()[0].minimized && !observer.panels()[0].minimized);
    origin.set_surface(false);
    assert!(origin.panels()[0].minimized);
    assert!(!origin.dismiss(&value.key));
    assert!(origin.panels()[0].visible);
    origin.set_surface(true);
    assert!(origin.panels()[0].minimized); // Explicit minimize choice persists.
    origin.restore(&value.key);
    assert!(!origin.panels()[0].minimized);
}
#[test]
fn cancellation_intent_is_not_completion_and_old_server_has_no_command_fallback() {
    let value = run();
    let mut m = Model::default();
    m.accept(0, value.clone(), 0, 0).unwrap();
    assert_eq!(
        m.request_cancel(&value.key, 100, true, None),
        Err(Error::Permission)
    );
    assert_eq!(
        m.request_cancel(&value.key, 100, false, Some(1)),
        Err(Error::Permission)
    );
    assert_eq!(
        m.request_cancel(&value.key, 100, true, Some(1)),
        Ok(value.key.clone())
    );
    assert!(m.panels()[0].cancel_pending);
    assert_eq!(m.panels()[0].snapshot.outcome, Outcome::Running);
    assert!(m.notices().is_empty());
    m.tick(9000);
    assert!(m.panels()[0].visible);
    m.cancel_failed(&value.key);
    assert!(!m.panels()[0].cancel_pending);
    assert_eq!(
        m.request_cancel(&value.key, 2100, true, Some(1)),
        Err(Error::Permission)
    );
}
#[test]
fn stale_or_missing_evidence_is_unknown_not_zero() {
    let value = run();
    let mut m = Model::default();
    m.accept(0, value.clone(), 0, 0).unwrap();
    let p = &m.panels()[0];
    assert_eq!(
        p.observed_value(&p.snapshot.steps[0].watch[0], 100),
        Some(&Value::Number(42.))
    );
    assert_eq!(p.observed_value(&p.snapshot.steps[0].watch[0], 2001), None);
    assert!(!p.fresh(2001));
    assert!(!p.fresh(0u64.wrapping_sub(1)));
}
#[test]
fn compact_completion_retains_only_labels_until_authoritative_details_arrive() {
    let mut live = run();
    live.current_step = Some("step".into());
    live.next_step = None;
    live.steps = vec![Step {
        id: "step".into(),
        label: "Recorded step".into(),
        state: StepState::Watching,
        watch: vec![],
    }];
    let mut model = Model::default();
    model.accept(0, live.clone(), 0, 0).unwrap();
    let mut full = live;
    full.revision += 1;
    full.outcome = Outcome::Passed;
    full.cancel_allowed = false;
    full.current_step = None;
    full.next_step = None;
    full.steps[0].state = StepState::Passed;
    model.accept(0, full.compact_result(), 100, 100).unwrap();
    assert!(model.panels()[0].snapshot.steps.is_empty());
    assert_eq!(
        model.panels()[0].loading_steps,
        vec![("step".into(), "Recorded step".into())]
    );
    model.tick(15000);
    assert!(!model.panels()[0].visible);
    model.accept(0, full, 16000, 16000).unwrap();
    assert!(
        !model.panels()[0].visible,
        "detail arrival cannot reopen a completed live panel"
    );
    assert!(model.panels()[0].loading_steps.is_empty());
    assert_eq!(model.panels()[0].snapshot.steps[0].state, StepState::Passed);
}
#[test]
fn terminal_live_progress_closes_once_and_notification_result_stays_reopened() {
    for outcome in [
        Outcome::Passed,
        Outcome::Failed,
        Outcome::Cancelled,
        Outcome::Interrupted,
    ] {
        let mut value = run();
        let mut model = Model::default();
        model.set_surface(true);
        model.accept(0, value.clone(), 0, 0).unwrap();
        assert!(model.panels()[0].visible);
        assert!(
            !model.dismiss(&value.key),
            "running progress cannot be dismissed"
        );
        model.restore(&value.key);
        value.revision += 1;
        value.outcome = outcome;
        value.cancel_allowed = false;
        value.current_step = None;
        value.next_step = None;
        value.notification_id = Some(9);
        value.notification_timestamp_ms = Some(1000);
        model.accept(0, value.clone(), 1000, 1000).unwrap();
        assert!(
            !model.panels()[0].visible,
            "{outcome:?} must close live progress"
        );
        assert_eq!(model.notices().len(), 1);
        assert_eq!(model.notices()[0].warning, outcome != Outcome::Passed);
        assert_eq!(model.cached_result(&value.key), Some(&value));
        model.accept(0, value.clone(), 4000, 4000).unwrap();
        model.set_surface(false);
        model.set_surface(true);
        model.tick(15000);
        assert!(
            !model.panels()[0].visible,
            "polls/navigation cannot reopen a result"
        );
        model.open_result(0, value.clone(), 16000).unwrap();
        assert!(model.panels()[0].visible && model.panels()[0].historical);
        model.accept(0, value.clone(), 17000, 17000).unwrap();
        model.tick(20000);
        assert!(
            model.panels()[0].visible,
            "an explicitly reopened result stays open"
        );
        assert!(model.dismiss(&value.key));
        model.accept(0, value.clone(), 21000, 21000).unwrap();
        assert!(
            !model.panels()[0].visible,
            "polls cannot undo explicit close"
        );
        model.open_result(0, value, 22000).unwrap();
        assert!(model.panels()[0].visible);
    }
}
#[test]
fn first_observed_terminal_is_catalogued_without_covering_running_progress() {
    let mut value = run();
    value.revision = 2;
    value.outcome = Outcome::Passed;
    value.cancel_allowed = false;
    value.current_step = None;
    value.next_step = None;
    value.notification_id = Some(11);
    value.notification_timestamp_ms = Some(100);
    let mut model = Model::default();
    model.set_surface(true);
    model.accept(0, value.clone(), 100, 100).unwrap();
    assert!(!model.panels()[0].visible);
    assert_eq!(model.notices().len(), 1);
    let mut live = run();
    live.key.run_id = "4".repeat(32);
    model.accept(0, live, 101, 101).unwrap();
    assert_eq!(model.panels().iter().filter(|p| p.visible).count(), 1);
    model.open_result(0, value, 102).unwrap();
    assert_eq!(model.panels().iter().filter(|p| p.visible).count(), 2);
}
#[test]
fn backend_auth_epoch_and_reset_scope_reject_stale_callbacks() {
    let value = run();
    let mut m = Model::default();
    m.set_scope(
        1,
        value.key.backend_instance.clone(),
        value.key.reset_epoch.clone(),
    );
    m.accept(1, value.clone(), 0, 0).unwrap();
    m.set_source(2);
    assert!(m.panels().is_empty());
    assert_eq!(m.accept(1, value.clone(), 0, 0), Err(Error::Stale));
    let mut other = value.clone();
    other.key.reset_epoch = "4444444444444444".into();
    m.set_scope(
        2,
        value.key.backend_instance.clone(),
        value.key.reset_epoch.clone(),
    );
    assert_eq!(m.accept(2, other, 0, 0), Err(Error::Stale));
    assert!(serde_json::from_value::<Kind>(serde_json::json!("launch")).is_err());
}
#[test]
fn same_revision_conflicting_steps_cannot_overwrite_server_history() {
    let value = run();
    let mut m = Model::default();
    m.accept(0, value.clone(), 0, 0).unwrap();
    let mut conflict = value.clone();
    conflict.steps[0].state = StepState::Passed;
    assert_eq!(m.accept(0, conflict, 1, 1), Err(Error::Conflict));
    assert!(m.unavailable);
    assert_eq!(m.panels()[0].snapshot.steps[0].state, StepState::Watching);
}

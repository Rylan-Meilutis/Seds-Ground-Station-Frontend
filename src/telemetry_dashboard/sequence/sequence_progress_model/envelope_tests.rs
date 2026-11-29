use super::*;
fn terminal() -> Snapshot {
    serde_json::from_value(serde_json::json!({"version":1,"key":{"backend_instance":"11111111111111111111111111111111","reset_epoch":"2222222222222222","run_id":"33333333333333333333333333333333"},"revision":2,"kind":"fill","outcome":"cancelled","origin_client":null,"title":"Fill","message":"Safe cancellation confirmed","current_step":null,"next_step":null,"steps":[],"observed_age_ms":8000,"valid_for_ms":2000,"cancel_allowed":false,"notification_id":7,"notification_timestamp_ms":123})).unwrap()
}
fn envelope(value: Snapshot) -> Envelope {
    Envelope {
        version: 1,
        backend_instance: value.key.backend_instance.clone(),
        reset_epoch: value.key.reset_epoch.clone(),
        cancel_api_version: 1,
        active: vec![],
        terminal: vec![value],
        reporting_error: None,
        result_links: Vec::new(),
        board_display: Default::default(),
        controls: Vec::new(),
    }
}
#[test]
fn old_results_bind_notifications_without_reopening_on_every_poll() {
    let value = terminal();
    let mut model = Model::default();
    model.set_source(5);
    model
        .accept_envelope(5, envelope(value.clone()), 100, 100)
        .unwrap();
    assert!(model.panels().is_empty());
    assert_eq!(model.notices()[0].notification_id, 7);
    model.open_result(5, value.clone(), 200).unwrap();
    assert!(model.panels()[0].historical);
    model.dismiss(&value.key);
    model.accept_envelope(5, envelope(value), 300, 300).unwrap();
    assert!(!model.panels()[0].visible);
    assert_eq!(model.notices().len(), 1);
}
#[test]
fn compact_result_fetches_once_upgrades_without_fake_steps_or_new_close_deadline() {
    let mut full = terminal();
    full.observed_age_ms = 0;
    full.steps = vec![Step {
        id: "actual-step".into(),
        label: "Actual completed step".into(),
        state: StepState::Passed,
        watch: vec![],
    }];
    let summary = full.compact_result();
    let mut model = Model::default();
    model.set_source(5);
    model.set_surface(true);
    model
        .accept_envelope(5, envelope(summary.clone()), 0, 0)
        .unwrap();
    assert!(!model.panels()[0].snapshot.details_complete);
    assert!(model.panels()[0].snapshot.steps.is_empty());
    assert!(!model.panels()[0].visible);
    assert!(model.needed_result_details().is_empty());
    assert!(model.cached_result(&full.key).is_none());
    // The notification/history GET supplies full immutable details.
    model.open_result(5, full.clone(), 1000).unwrap();
    assert!(model.panels()[0].snapshot.details_complete);
    assert_eq!(model.cached_result(&full.key).unwrap().steps.len(), 1);
    model.tick(4000);
    assert!(
        model.panels()[0].visible,
        "detail arrival must not close the operator's open view"
    );
    model
        .accept_envelope(5, envelope(summary), 4000, 4000)
        .unwrap();
    assert!(model.panels()[0].snapshot.details_complete);
    assert!(model.panels()[0].visible);
    assert!(model.needed_result_details().is_empty());
    full.steps[0].state = StepState::Failed;
    assert_eq!(model.accept(5, full, 4000, 4000), Err(Error::Conflict));
}
#[test]
fn old_notification_link_survives_without_inventing_pruned_result_details() {
    let full = terminal();
    let mut header = envelope(full.compact_result());
    header.terminal.clear();
    header.result_links = vec![ResultNotice {
        key: full.key.clone(),
        notification_id: 7,
        timestamp_ms: 123,
        warning: true,
    }];
    let mut model = Model::default();
    model.set_source(5);
    model.accept_envelope(5, header, 100, 100).unwrap();
    assert_eq!(model.notices()[0].key, full.key);
    assert!(model.cached_result(&full.key).is_none());
    assert!(model.panels().is_empty());
    assert!(
        model.needed_result_details().is_empty(),
        "old links are fetched only on explicit reopen"
    );
}
#[test]
fn malformed_envelope_cannot_replace_source_scope_or_create_launch() {
    let value = terminal();
    let mut model = Model::default();
    model.set_source(5);
    let mut malformed = envelope(value.clone());
    malformed.backend_instance = "bad".into();
    assert_eq!(
        model.accept_envelope(5, malformed, 100, 100),
        Err(Error::Invalid)
    );
    assert!(model.panels().is_empty());
    assert!(model.expected_scope.is_none());
    assert!(serde_json::from_value::<Kind>(serde_json::json!("launch")).is_err());
    assert_eq!(
        model.accept_envelope(4, envelope(value), 100, 100),
        Err(Error::Stale)
    );
}
#[test]
fn cold_flow_release_is_server_flag_permission_source_and_run_bound_without_launch_fallback() {
    let mut snapshot = super::tests::run();
    snapshot.kind = Kind::ColdFlow;
    snapshot.title = "Auto Cold Flow".into();
    snapshot.cold_flow_release_allowed = true;
    let key = snapshot.key.clone();
    let mut model = Model::default();
    model.set_surface(true);
    model.accept(0, snapshot.clone(), 100, 100).unwrap();
    assert!(model.request_release(&key, 101, false).is_err());
    assert_eq!(model.request_release(&key, 101, true).unwrap(), key);
    assert!(model.request_release(&key, 101, true).is_err());
    assert!(
        model.panels()[0].can_cancel(101, true, Some(1)),
        "safe cancel stays available while release is pending"
    );
    let mut stale = snapshot.clone();
    stale.revision = 0;
    stale.cold_flow_release_allowed = false;
    assert!(model.accept(0, stale, 101, 101).is_err());
    assert!(!model.can_release(&key, 101, true));
    snapshot.revision = 2;
    snapshot.cold_flow_release_allowed = false;
    model.accept(0, snapshot.clone(), 102, 102).unwrap();
    model.tick(102);
    assert!(!model.can_release(&key, 102, true));
    snapshot.revision = 3;
    snapshot.cold_flow_release_allowed = true;
    model.accept(0, snapshot, 103, 103).unwrap();
    assert!(!model.can_release(&key, 2104, true));
    model.set_source(1);
    assert!(!model.can_release(&key, 104, true));
    let old = super::tests::run();
    let mut model = Model::default();
    model.accept(0, old.clone(), 100, 100).unwrap();
    assert!(!model.can_release(&old.key, 101, true));
}

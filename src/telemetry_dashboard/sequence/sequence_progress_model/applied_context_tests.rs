use super::*;
#[test]
fn applied_retirement_preserves_history_and_age_but_only_current_envelope_restores_live_facts() {
    let live = super::tests::run();
    let mut value = serde_json::to_value(&live).unwrap();
    value["key"]["run_id"] = "44444444444444444444444444444444".into();
    value["outcome"] = "passed".into();
    value["current_step"] = serde_json::Value::Null;
    value["next_step"] = serde_json::Value::Null;
    value["steps"] = serde_json::json!([]);
    value["cancel_allowed"] = false.into();
    let terminal: Snapshot = serde_json::from_value(value).unwrap();
    let mut envelope = Envelope {
        controls: Vec::new(),
        version: 1,
        backend_instance: live.key.backend_instance.clone(),
        reset_epoch: live.key.reset_epoch.clone(),
        cancel_api_version: 1,
        active: vec![live.clone()],
        terminal: vec![terminal.clone()],
        reporting_error: None,
        result_links: Vec::new(),
        board_display: Default::default(),
    };
    let mut model = Model::default();
    model.accept_envelope(0, envelope.clone(), 10, 10).unwrap();
    let original = model.panels()[0].clone();
    let source = model.source_epoch;
    let scope = model.expected_scope.clone();
    assert!(original.can_cancel(20, true, Some(1)));
    model.retire_applied_context();
    assert_eq!(model.source_epoch, source);
    assert_eq!(model.expected_scope, scope);
    assert_eq!(model.panels()[0].snapshot, original.snapshot);
    assert_eq!(
        model.panels()[0].observed_at_ms,
        original.observed_at_ms,
        "mode clearing never rewrites capture/receipt age"
    );
    assert_eq!(
        model.cached_result(&terminal.key),
        Some(&terminal),
        "immutable result survives mode change"
    );
    assert!(!model.panels()[0].fresh(20));
    assert!(!model.panels()[0].can_cancel(20, true, Some(1)));
    model.accept(0, live.clone(), 21, 21).unwrap();
    assert!(
        !model.panels()[0].fresh(21),
        "generic/result acceptance cannot rehabilitate a retired live projection"
    );
    envelope.terminal.clear();
    model.accept_envelope(0, envelope, 22, 22).unwrap();
    assert!(model.panels()[0].fresh(22));
    assert!(model.panels()[0].can_cancel(22, true, Some(1)));
    assert_eq!(model.cached_result(&terminal.key), Some(&terminal));
}

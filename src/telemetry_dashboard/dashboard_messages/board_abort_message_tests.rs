use super::*;

#[test]
fn a_confirmation_names_only_the_source_reported_by_the_station() {
    for (source, expected) in [
        (Some("board_report"), "Confirmed 1.2 s (board report)"),
        (Some("readback"), "Confirmed 1.2 s (readback)"),
        (None, "Confirmed 1.2 s"),
        (Some("future_source"), "Confirmed 1.2 s"),
    ] {
        let mut data = serde_json::json!({
            "board": "sample",
            "stage": "confirmed",
            "confirmed_ms": 1200,
        });
        if let Some(source) = source {
            data["confirmed_by"] = source.into();
        }
        let row: BoardAbortProgress = serde_json::from_value(data).unwrap();
        assert!(row.confirmed());
        assert_eq!(row.stage_text(), expected);
    }
}

#[test]
fn dismissed_aborts_hide_until_the_board_aborts_again() {
    let snapshot: BoardAbortSnapshot = serde_json::from_value(serde_json::json!({"version":1,"active_errors":[
        {"source":"board_abort:RF","board":"RF","board_label":"RF Board","timestamp_ms":10,"message":"m"},
        {"source":"board_abort:VB","board":"VB","board_label":"Valve Board","timestamp_ms":11,"message":"m"}]})).unwrap();
    let rf = snapshot.active_errors[0].clone();
    let mut dismissed = std::collections::BTreeSet::new();
    dismissed.insert(rf.dismissal_key());
    assert_eq!(snapshot.active_error_count_visible(&dismissed), 1);
    assert_eq!(snapshot.visible_active_errors(&dismissed)[0].board, "VB");
    let mut again = snapshot.clone();
    again.active_errors[0].timestamp_ms = 99;
    assert_eq!(
        again.active_error_count_visible(&dismissed),
        2,
        "a new Abort shows again"
    );
}
#[test]
fn absent_board_abort_stays_visible_without_disabling_launch() {
    let error = |blocking: bool| {
        serde_json::json!({"source":"board_abort:VB","board":"VB","board_label":"Valve Board",
        "timestamp_ms":1,"message":"m","launch_blocking":blocking})
    };
    let snapshot = |blocking: bool| {
        serde_json::from_value::<BoardAbortSnapshot>(
            serde_json::json!({"version":1,"active_errors":[error(blocking)]}),
        )
        .unwrap()
    };
    let absent = snapshot(false);
    assert_eq!(absent.active_error_count(), 1);
    assert!(absent.launch_message().is_none());
    assert!(
        snapshot(true)
            .launch_message()
            .unwrap()
            .contains("Valve Board")
    );
    // A station without the field keeps blocking.
    let legacy: BoardAbortSnapshot =
        serde_json::from_value(serde_json::json!({"version":1,"active_errors":[
        {"source":"s","board":"VB","board_label":"Valve Board","timestamp_ms":1,"message":"m"}]}))
        .unwrap();
    assert!(legacy.launch_message().is_some());
}
#[test]
fn hitl_history_error_is_reported_without_disabling_launch() {
    let report = |blocks: bool| {
        serde_json::from_value::<BoardAbortSnapshot>(serde_json::json!({
        "version":1,"history_error":"Journal corrupt","history_blocks_launch":blocks}))
        .unwrap()
    };
    assert!(report(false).launch_message().is_none());
    assert_eq!(report(false).active_error_count(), 1);
    assert!(
        report(true)
            .launch_message()
            .unwrap()
            .contains("Journal corrupt")
    );
}
fn snapshot(value: serde_json::Value) -> BoardAbortSnapshot {
    serde_json::from_value(value).unwrap()
}
#[test]
fn history_absence_stale_report_and_explicit_current_clear_are_distinct() {
    let active = snapshot(serde_json::json!({"version":9,"history_error":"Journal corrupt","missing_required_state":["FC"]}))
        .reconciled(&BoardAbortSnapshot::default(), 1);
    let absent = snapshot(serde_json::json!({"version":10})).reconciled(&active, 1);
    assert_eq!(absent.history_error_message(), Some("Journal corrupt"));
    assert_eq!(absent.missing_required_state(), ["FC"]);
    let stale =
        snapshot(serde_json::json!({"version":8,"history_error":null,"missing_required_state":[]}))
            .reconciled(&absent, 1);
    assert_eq!(stale, absent);
    let clear = snapshot(
        serde_json::json!({"version":11,"history_error":null,"missing_required_state":[]}),
    )
    .reconciled(&stale, 1);
    assert!(clear.history_error_message().is_none());
    assert!(clear.missing_required_state().is_empty());
    assert!(clear.local_revision > active.local_revision);
}
#[test]
fn current_new_connection_can_report_a_new_revision_but_absence_does_not_clear_fault() {
    let active = snapshot(serde_json::json!({"version":90,"history_error":"Storage failed"}))
        .reconciled(&BoardAbortSnapshot::default(), 1);
    let reconnect = snapshot(serde_json::json!({"version":1})).reconciled(&active, 2);
    assert_eq!(reconnect.version, 1);
    assert_eq!(reconnect.history_error_message(), Some("Storage failed"));
    let clear =
        snapshot(serde_json::json!({"version":2,"history_error":null})).reconciled(&reconnect, 2);
    assert!(clear.history_error_message().is_none());
}
#[test]
fn history_fault_or_applicable_missing_proof_constrains_every_launch_family_only() {
    let policy = || {
        let controls = [
            "Launch",
            "GroundStationLaunch",
            "AdvanceFlightState",
            "RewindFlightState",
            "Abort",
            "ToggleAvBayUnderglow",
        ]
        .map(|cmd| serde_json::json!({"cmd":cmd,"enabled":true,"blink":"slow","actuated":false}));
        serde_json::from_value::<ActionPolicyMsg>(serde_json::json!({
            "key_enabled":true,"software_buttons_enabled":true,"controls":controls
        }))
        .unwrap()
    };
    for value in [
        serde_json::json!({"version":1,"history_error":"Unreadable"}),
        serde_json::json!({"version":1,"missing_required_state":["FC"]}),
    ] {
        let current = snapshot(value);
        let mut next = policy();
        current.constrain_launch_policy(&mut next);
        assert!(next.controls[..4].iter().all(|c| !c.enabled));
        assert!(next.controls[4..].iter().all(|c| c.enabled));
        assert!(current.launch_message().is_some());
        let mut local = policy();
        local.local_phase_controls = true;
        local.controls[3].enabled = false; // server boundary denial stays denied
        current.constrain_launch_policy(&mut local);
        assert!(!local.controls[0].enabled && !local.controls[1].enabled);
        assert!(local.controls[2].enabled);
        assert!(!local.controls[3].enabled);
        assert!(local.controls[4..].iter().all(|c| c.enabled));
    }
    // HITL proof enforcement is server-scoped, never inferred from raw history.
    let optional = snapshot(
        serde_json::json!({"version":2,"history_unknown_boards":["FC"],"missing_required_state":[],"history_error":null}),
    );
    let mut next = policy();
    optional.constrain_launch_policy(&mut next);
    assert!(next.controls.iter().all(|c| c.enabled));
    assert!(optional.launch_message().is_none());
}
#[test]
fn late_policy_cannot_override_retained_board_abort_or_incomplete_motion_and_other_controls_remain()
{
    let mut snapshot:BoardAbortSnapshot=serde_json::from_value(serde_json::json!({"version":1,"active_errors":[
        {"source":"board_abort:AB","board":"AB","board_label":"Actuator Board","timestamp_ms":1,"message":"Abort"}]})).unwrap();
    let fresh = || {
        serde_json::from_value::<ActionPolicyMsg>(
            serde_json::json!({"key_enabled":true,"software_buttons_enabled":true,"controls":[
        {"cmd":"Launch","enabled":true,"blink":"slow","actuated":false},
        {"cmd":"Abort","enabled":true,"blink":"none","actuated":false},
        {"cmd":"ToggleAvBayUnderglow","enabled":true,"blink":"none","actuated":false}]}),
        )
        .unwrap()
    };
    let mut policy = fresh();
    snapshot.constrain_launch_policy(&mut policy);
    assert!(!policy.controls[0].enabled);
    assert!(policy.controls[1].enabled && policy.controls[2].enabled);
    // An acknowledgment changes neither the separate live snapshot nor its
    // authority, so a later enabled policy still cannot re-enable Launch.
    let mut late = fresh();
    snapshot.constrain_launch_policy(&mut late);
    assert!(!late.controls[0].enabled);
    snapshot.active_errors.clear();
    snapshot.retraction = Some(RetractionInterlock {
        configured: true,
        allowed: false,
        ..Default::default()
    });
    let mut late = fresh();
    snapshot.constrain_launch_policy(&mut late);
    assert!(!late.controls[0].enabled);
    snapshot.retraction.as_mut().unwrap().allowed = true;
    let mut fresh = fresh();
    snapshot.constrain_launch_policy(&mut fresh);
    assert!(fresh.controls[0].enabled);
}
#[test]
fn all_active_board_names_remain_until_individually_cleared() {
    let mut snapshot:BoardAbortSnapshot=serde_json::from_value(serde_json::json!({"version":1,"active_errors":[
        {"source":"board_abort:AB","board":"AB","board_label":"Actuator Board","timestamp_ms":1,"message":"Abort"},
        {"source":"board_abort:DAQ","board":"DAQ","board_label":"DAQ Board","timestamp_ms":2,"message":"Abort"}]})).unwrap();
    let text = snapshot.launch_message().unwrap();
    assert!(text.contains("Actuator Board") && text.contains("DAQ Board"));
    snapshot.active_errors.remove(0);
    assert_eq!(
        snapshot.launch_message().as_deref(),
        Some("Launch disabled: DAQ Board report Abort.")
    );
    snapshot.active_errors.clear();
    assert!(snapshot.launch_message().is_none());
}

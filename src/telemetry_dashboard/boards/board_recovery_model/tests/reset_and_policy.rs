//! Reset phrases, scoped policy, FC reset and blocked reasons.
use super::*;

#[test]
fn aborted_station_can_review_reset_but_partial_recovery_cannot_drop_old_targets() {
    let mut s = all_boards();
    s.flight_state = Some(15);
    assert!(s.reset_reason(0).is_none());
    assert!(
        s.board_reason(s.board("AB").unwrap(), "recover_abort", 0)
            .is_none()
    );
    s.host_recovery = Some(HostRecovery {
        pending: true,
        verified: false,
        publication_acknowledged: false,
        targets: vec!["AB".into(), "VB".into()],
        ..Default::default()
    });
    // VB read back healthy since: the server no longer lists it, so AB
    // alone may be retried.
    assert!(
        s.board_reason(s.board("AB").unwrap(), "recover_abort", 0)
            .is_none(),
        "a pending board that reads back healthy does not block"
    );
    s.boards
        .iter_mut()
        .find(|b| b.id == "VB")
        .unwrap()
        .recovery_reason = Some("unfinished_recovery".into());
    assert_eq!(s.unfinished_boards(), vec!["VB".to_string()]);
    assert!(
        s.board_reason(s.board("AB").unwrap(), "recover_abort", 0)
            .is_some_and(|reason| reason.contains("VB"))
    );
    assert!(
        s.board_reason(s.board("VB").unwrap(), "recover_abort", 0)
            .is_none(),
        "the board that still needs recovery can be retried alone"
    );
    assert!(
        s.reset_reason(0).is_none(),
        "Explicit ALL includes all retained targets"
    );
    s.flight_state = Some(8);
    s.permissions.reset_startup = false;
    assert!(
        s.reset_reason(0).is_some(),
        "Server must withhold reset permission for an active operation"
    );
}

/// The board set comes from the station's status (`boards[].id`); the
/// SEDS station lists exactly the seven built-in boards, in that order.
#[test]
fn the_board_set_and_reset_phrase_come_from_the_station_status() {
    assert_eq!(status().board_ids(), BOARD_IDS);
    let backend: Status = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/backend-contract/board-recovery/status-operator.json"
    ))
    .unwrap();
    assert_eq!(
        backend.board_ids(),
        BOARD_IDS,
        "GroundStation26 lists the SEDS boards"
    );
    let mut empty = status();
    empty.boards.clear();
    assert_eq!(
        empty.board_ids(),
        BOARD_IDS,
        "built-in only while the station lists none"
    );

    let mut s = all_boards();
    let ab = s.board("AB").unwrap().clone();
    s.boards = ["EB", "AB", "TB"]
        .into_iter()
        .map(|id| {
            let mut b = ab.clone();
            b.id = id.into();
            b
        })
        .collect();
    assert_eq!(s.board_ids(), ["EB", "AB", "TB"]);
    let mut c = challenge();
    c.targets = vec!["EB".into(), "AB".into(), "TB".into()];
    c.confirmation = "RESET STARTUP EB AB TB".into();
    s.confirmation = Some(identity(&c));
    assert!(
        c.matches(&s, "reset_startup", None, None),
        "another vehicle's boards are not refused"
    );
    c.confirmation = format!("RESET STARTUP {}", BOARD_IDS.join(" "));
    assert!(
        !c.matches(&s, "reset_startup", None, None),
        "the SEDS phrase is not this station's"
    );
    let mut op: Operation = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/board-recovery/operation-example.json"
    ))
    .unwrap();
    op.action = "reset_startup".into();
    op.completed = true;
    op.success = Some(true);
    op.reset_applied_state = Some(0);
    op.targets = vec!["EB".into(), "AB".into(), "TB".into()];
    assert_eq!(op.label(&s.board_ids()), "Confirmed by board readbacks");
    assert_eq!(op.label(&BOARD_IDS), "Reset result is not confirmed");
    op.targets = vec!["AB".into(), "EB".into(), "TB".into()];
    assert_eq!(
        op.label(&s.board_ids()),
        "Reset result is not confirmed",
        "out of the station's order"
    );
}

#[test]
fn server_commission_phrase_is_preserved_and_bound_to_exact_target_identity() {
    let mut s = all_boards();
    let mut c = challenge();
    c.confirmation = format!("RESET STARTUP {} COMMISSION", BOARD_IDS.join(" "));
    assert!(c.matches(&s, "reset_startup", None, None));
    let phrase = c.confirmation.clone();
    s.boards[0].state = None;
    assert!(c.matches(&s, "reset_startup", None, None));
    assert_eq!(
        c.confirmation, phrase,
        "Never substitute a new confirmation string"
    );
    s.confirmation.as_mut().unwrap().targets.pop();
    assert!(!c.matches(&s, "reset_startup", None, None));
}

#[test]
fn all_compiled_modes_can_reset_without_optimistic_mode_switch_or_clock_claim() {
    for mode in ["normal", "hitl", "test_fire", "testing"] {
        let mut s = all_boards();
        s.mode_capability.current = mode.into();
        s.mode_capability.build_mode = mode.into();
        s.mode_capability.supported_modes = vec![mode.into()];
        assert!(s.reset_reason(0).is_none());
        assert!(!s.mode_capability.runtime_switch_supported);
        assert!(s.mode_reason("hitl").is_some());
    }
}

#[test]
fn the_reset_policy_mode_is_an_opaque_key_the_station_lists() {
    let policy = |mode: &str| -> ResetStartupPolicy {
        serde_json::from_value(serde_json::json!({
            "version":1,"global_startup_best_effort":true,"mode":mode,
            "base_required_boards":[],"optional_proofs":true
        }))
        .unwrap()
    };
    let capability = |current: &str, supported: &[&str]| ModeCapability {
        current: current.into(),
        build_mode: current.into(),
        supported_modes: supported.iter().map(|m| (*m).into()).collect(),
        ..Default::default()
    };
    // A mode this UI has never heard of: valid when the station lists it.
    assert!(
        policy("cold_flow_bench").valid_for(&capability("cold_flow_bench", &["cold_flow_bench"]))
    );
    // A familiar id the station does not list as supported: not valid.
    assert!(
        !policy("integrated_ground_test")
            .valid_for(&capability("integrated_ground_test", &["normal"]))
    );
    assert!(!policy("hitl").valid_for(&capability("normal", &["normal", "hitl"])));
    assert!(!policy("").valid_for(&capability("", &[""])));
}

pub(super) fn scoped_reset(mode: &str) -> (Status, Challenge) {
    let mut status = all_boards();
    status.mode_capability.current = mode.into();
    status.mode_capability.build_mode = mode.into();
    status.mode_capability.supported_modes = vec![mode.into()];
    let required: Vec<String> = match mode {
        "normal" | "testing" => BOARD_IDS.iter().map(|x| (*x).into()).collect(),
        "test_fire" => ["AB", "VB", "GB", "DAQ"]
            .iter()
            .map(|x| (*x).into())
            .collect(),
        "hitl" => vec![],
        _ => panic!("test mode"),
    };
    status.reset_startup_policy = Some(
        serde_json::from_value(serde_json::json!({
            "version":1,"global_startup_best_effort":true,"mode":mode,
            "base_required_boards":[],"optional_proofs":true
        }))
        .unwrap(),
    );
    let mut ticket = challenge();
    ticket.targets = required.clone();
    ticket.global_startup_best_effort = Some(true);
    ticket.required_proof_boards = Some(Vec::new());
    ticket.unselected_board_verification = Some("unverified_best_effort".into());
    ticket.confirmation = format!(
        "RESET ALL STARTUP; VERIFY {}",
        if ticket.targets.is_empty() {
            "NONE".into()
        } else {
            ticket.targets.join(" ")
        }
    );
    status.confirmation.as_mut().unwrap().targets = ticket.targets.clone();
    (status, ticket)
}

#[test]
fn recovery_notice_requires_explicit_server_metadata_not_age_state_or_health() {
    let mut board = status().board("VB").unwrap().clone();
    board.state = Some(15);
    board.abort_latched = Some(true);
    board.age_ms = Some(u64::MAX);
    board.network.healthy = false;
    assert!(board.recovery_notice().is_none());
    board.recovery_required = true;
    board.recovery_reason = Some("abort_latched".into());
    assert!(board.recovery_notice().unwrap().contains("reports Abort"));
    board.recovery_reason = Some("unfinished_recovery".into());
    assert!(board.recovery_notice().unwrap().contains("incomplete"));
    board.recovery_required = false;
    assert!(board.recovery_notice().is_none());
}

#[test]
fn global_station_state_does_not_require_a_board_identity_or_other_board_agreement() {
    let mut current = status();
    current.boards.clear();
    current.flight_state = Some(7);
    assert_eq!(current.global_state_label(), "Launch");
    current.flight_state = Some(1);
    assert_eq!(current.global_state_label(), "Idle");
    current.flight_state = Some(255);
    assert_eq!(current.global_state_label(), "Unknown");
}

#[test]
fn server_granted_launch_reset_keeps_review_and_confirmation_available() {
    let (mut current, ticket) = scoped_reset("hitl");
    current.flight_state = Some(7);
    assert!(current.reset_reason(0).is_none());
    assert!(ticket.matches(&current, "reset_startup", None, None));
    assert!(ticket.context_unchanged(&current, &current));
    // A grant to reset host metadata is not a grant for targeted recovery.
    assert!(
        current
            .prepare_board_reason(current.board("VB").unwrap(), "recover_abort", 0)
            .is_some()
    );
    let original = current.clone();
    current.permissions.reset_startup = false;
    assert!(current.reset_reason(0).is_some());
    assert!(!ticket.matches(&current, "reset_startup", None, None));
    assert!(!ticket.context_unchanged(&original, &current));
}

#[test]
fn background_queries_do_not_lock_preparation_but_real_mutations_do() {
    let (mut status, ticket) = scoped_reset("hitl");
    let original = status.clone();
    status.boards[0].operation = Some(Operation {
        action: "query".into(),
        phase: "querying".into(),
        ..Default::default()
    });
    status.operation = status.boards[0].operation.clone();
    assert!(!status.mutating_pending());
    assert!(status.reset_reason(20_000).is_none());
    let board = status
        .boards
        .iter_mut()
        .find(|board| board.id == "AB")
        .unwrap();
    board.capabilities.prepare_recover = Some(true);
    assert!(
        status
            .prepare_board_reason(status.board("AB").unwrap(), "recover_abort", 0)
            .is_none()
    );
    assert!(ticket.context_unchanged(&original, &status));
    status.operation.as_mut().unwrap().action = "recover_abort".into();
    assert!(status.mutating_pending());
    assert!(status.reset_reason(0).is_some());
    assert!(
        status
            .prepare_board_reason(status.board("AB").unwrap(), "recover_abort", 0)
            .is_some()
    );
    assert!(!ticket.context_unchanged(&original, &status));
    status.operation = None;
    status.boards[0].operation.as_mut().unwrap().action = "reset_startup".into();
    assert!(status.mutating_pending());
}

#[test]
fn explicit_mode_policy_allows_preparation_then_exact_scoped_confirmation() {
    for mode in ["normal", "test_fire", "hitl", "testing"] {
        let (mut status, ticket) = scoped_reset(mode);
        for board in &mut status.boards {
            board.age_ms = None;
            board.readback_valid_for_ms = None;
            board.capabilities.reset_startup = None;
        }
        assert!(
            status.reset_reason(0).is_none(),
            "prepare queries must be allowed under explicit {mode} capability"
        );
        assert!(
            status.reset_reason(20_000).is_none(),
            "server permission and scoped policy govern preparation, not a client age threshold"
        );
        assert!(ticket.matches(&status, "reset_startup", None, None));
        assert!(ticket.context_unchanged(&status, &status));
    }
    let mut legacy = all_boards();
    legacy.boards[0].age_ms = None;
    legacy.boards[0].readback_valid_for_ms = None;
    assert!(
        legacy.reset_reason(0).is_some(),
        "legacy all-seven freshness stays required"
    );
}

#[test]
fn scoped_optional_abort_proofs_are_exact_unique_canonical_supersets() {
    let (mut status, mut ticket) = scoped_reset("test_fire");
    ticket.targets = vec![
        "FC".into(),
        "AB".into(),
        "VB".into(),
        "GB".into(),
        "DAQ".into(),
    ];
    status.confirmation.as_mut().unwrap().targets = ticket.targets.clone();
    ticket.confirmation = format!("RESET ALL STARTUP; VERIFY {}", ticket.targets.join(" "));
    assert!(ticket.matches(&status, "reset_startup", None, None));
    for targets in [
        vec!["AB", "VB", "GB", "DAQ", "DAQ"],
        vec!["VB", "AB", "GB", "DAQ"],
        vec!["AB", "VB", "GB", "UNKNOWN"],
    ] {
        ticket.targets = targets.into_iter().map(str::to_string).collect();
        status.confirmation.as_mut().unwrap().targets = ticket.targets.clone();
        ticket.confirmation = format!("RESET ALL STARTUP; VERIFY {}", ticket.targets.join(" "));
        assert!(!ticket.matches(&status, "reset_startup", None, None));
    }
}

#[test]
fn incomplete_or_changed_policy_never_falls_back_to_legacy() {
    for change in 0..9 {
        let (mut status, mut ticket) = scoped_reset("normal");
        match change {
            0 => status.reset_startup_policy.as_mut().unwrap().version = 2,
            1 => {
                status
                    .reset_startup_policy
                    .as_mut()
                    .unwrap()
                    .global_startup_best_effort = false
            }
            2 => {
                status
                    .reset_startup_policy
                    .as_mut()
                    .unwrap()
                    .optional_proofs = false
            }
            3 => status.reset_startup_policy.as_mut().unwrap().mode = "unknown".into(),
            4 => {
                status
                    .reset_startup_policy
                    .as_mut()
                    .unwrap()
                    .base_required_boards
                    .push("AB".into());
            }
            5 => status.mode_capability.build_mode = "hitl".into(),
            6 => ticket.global_startup_best_effort = None,
            7 => ticket.required_proof_boards = None,
            _ => ticket.unselected_board_verification = Some("verified".into()),
        }
        assert!(
            !ticket.matches(&status, "reset_startup", None, None),
            "mutation {change}"
        );
    }
    let (status, mut ticket) = scoped_reset("normal");
    for phrase in [
        "RESET ALL STARTUP",
        "RESET STARTUP RF FC PB AB VB GB DAQ",
        "RESET ALL STARTUP; VERIFY NONE",
        "RESET ALL STARTUP; VERIFY RF FC PB AB VB GB DAQ EXTRA",
    ] {
        ticket.confirmation = phrase.into();
        assert!(!ticket.matches(&status, "reset_startup", None, None));
    }
}

#[test]
fn empty_scope_is_only_explicit_hitl_none_and_no_phantom_c11_space() {
    let (status, mut ticket) = scoped_reset("hitl");
    assert!(ticket.matches(&status, "reset_startup", None, None));
    for phrase in [
        "RESET ALL STARTUP; VERIFY ",
        "RESET ALL STARTUP; VERIFY",
        "RESET ALL STARTUP; VERIFY NONE COMMISSION",
        "anything",
    ] {
        ticket.confirmation = phrase.into();
        assert!(!ticket.matches(&status, "reset_startup", None, None));
    }
    let (mut status, mut ticket) = scoped_reset("hitl");
    status.reset_startup_policy = None;
    assert!(!ticket.matches(&status, "reset_startup", None, None));
    ticket.global_startup_best_effort = None;
    ticket.required_proof_boards = None;
    ticket.unselected_board_verification = None;
    ticket.confirmation = "RESET ALL STARTUP".into();
    assert!(!ticket.matches(&status, "reset_startup", None, None));
}

#[test]
fn scoped_policy_remains_bound_to_current_identity_auth_mode_and_safe_state() {
    let (original, ticket) = scoped_reset("test_fire");
    for change in 0..7 {
        let mut current = original.clone();
        match change {
            0 => current.backend_instance = "ffffffffffffffffffffffffffffffff".into(),
            1 => current.principal.context = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            2 => current.reset_epoch = "0000000000000002".into(),
            3 => current.permissions.reset_startup = false,
            4 => current.mode_capability.current = "normal".into(),
            5 => {
                current
                    .reset_startup_policy
                    .as_mut()
                    .unwrap()
                    .optional_proofs = false
            }
            _ => {
                current.flight_state = Some(8);
                current.permissions.reset_startup = false;
            }
        }
        assert!(!ticket.matches(&current, "reset_startup", None, None));
        assert!(!ticket.context_unchanged(&original, &current));
    }
}

#[test]
fn host_only_and_selected_results_never_claim_unselected_board_readbacks() {
    let mut operation: Operation = serde_json::from_value(serde_json::json!({
        "action":"reset_startup","completed":true,"success":true,"phase":"completed",
        "targets":[],"reset_applied_state":0,"global_startup_best_effort":true,
        "selected_proof_count":0,"unselected_board_verification":"unverified_best_effort"
    }))
    .unwrap();
    assert_eq!(
        operation.label(&BOARD_IDS),
        "Host Startup reset; no board proof"
    );
    operation.targets = vec!["AB".into(), "VB".into(), "GB".into(), "DAQ".into()];
    operation.selected_proof_count = Some(4);
    assert_eq!(
        operation.label(&BOARD_IDS),
        "Selected boards verified; global broadcast best effort"
    );
    operation.selected_proof_count = Some(0);
    assert_eq!(operation.label(&BOARD_IDS), "Reset result is not confirmed");
    operation.targets.clear();
    operation.global_startup_best_effort = None;
    operation.selected_proof_count = None;
    operation.unselected_board_verification = None;
    assert_eq!(operation.label(&BOARD_IDS), "Reset result is not confirmed");
}

#[test]
fn present_hitl_capability_requires_every_field_without_guessing_empty_base() {
    let complete = serde_json::json!({"version":1,"global_startup_best_effort":true,"mode":"hitl","base_required_boards":[],"optional_proofs":true});
    for field in [
        "base_required_boards",
        "version",
        "global_startup_best_effort",
        "mode",
        "optional_proofs",
    ] {
        let mut partial = complete.clone();
        partial.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ResetStartupPolicy>(partial).is_err(),
            "present capability must explicitly include {field}"
        );
    }
}

pub(super) fn fc_status() -> Status {
    let mut s = all_boards();
    let fc = s.boards.iter_mut().find(|b| b.id == "FC").unwrap();
    fc.capabilities.reset_startup_any_state = Some(true);
    s
}

#[test]
fn station_state_shows_network_state_with_fill_step_or_fc_phase() {
    let mut s: Status = serde_json::from_value({
        let mut value = serde_json::to_value(serde_json::from_str::<serde_json::Value>(include_str!(
            "../../../../../tests/fixtures/board-recovery/status-example.json"
        )).unwrap()).unwrap();
        value["flight_state"] = 16.into();
        value["flight_state_label"] = "In flight".into();
        value["fill_phase"] = serde_json::Value::Null;
        let fc = value["boards"].as_array_mut().unwrap().iter_mut().find(|b| b["id"] == "FC").unwrap();
        fc["fc_phase"] = serde_json::json!({"value":11,"label":"Descent","source":"fc_state_report","age_ms":1200});
        value
    }).unwrap();
    assert_eq!(s.global_state_label(), "In flight · Descent");
    s.flight_state = Some(2);
    s.fill_phase = Some("NitrousFill".into());
    s.fill_phase_label = Some("Nitrous fill".into());
    assert_eq!(s.global_state_label(), "Fill · Nitrous fill");
    s.flight_state = Some(13);
    s.boards.iter_mut().find(|b| b.id == "FC").unwrap().fc_phase =
        Some(super::super::super::mission_phase::FcPhase {
            value: Some(14),
            label: "Recovery".into(),
            ..Default::default()
        });
    assert_eq!(s.global_state_label(), "Landed · Recovery");
    // Retired values from an older station map to their network state.
    s.flight_state = Some(9);
    s.boards.iter_mut().find(|b| b.id == "FC").unwrap().fc_phase = None;
    assert_eq!(s.global_state_label(), "In flight");
    s.flight_state = Some(4);
    s.fill_phase = None;
    s.fill_phase_label = None;
    assert_eq!(s.global_state_label(), "Fill");
    s.flight_state = Some(15);
    assert_eq!(s.global_state_label(), "Aborted");
}

#[test]
fn fc_reset_from_any_state_follows_the_station_capability_not_the_flight_state() {
    let mut s = fc_status();
    for state in [0, 1, 2, 6, 7, 13, 15, 16] {
        s.flight_state = Some(state);
        let fc = s.board("FC").unwrap().clone();
        assert!(s.fc_reset_advertised(&fc));
        assert_eq!(s.fc_reset_reason(&fc), None, "state {state}");
        assert_eq!(
            s.prepare_board_reason(&fc, FC_RESET_ACTION, 0),
            None,
            "state {state}"
        );
    }
    // The station's reason is shown as given.
    let fc = s.boards.iter_mut().find(|b| b.id == "FC").unwrap();
    fc.capabilities.reset_startup_any_state = Some(false);
    fc.reset_startup_any_state_blocked_reason = Some("A recovery charge is firing.".into());
    let fc = s.board("FC").unwrap().clone();
    assert_eq!(
        s.fc_reset_reason(&fc).as_deref(),
        Some("A recovery charge is firing.")
    );
    let fc = s.boards.iter_mut().find(|b| b.id == "FC").unwrap();
    fc.reset_startup_any_state_blocked_reason = None;
    fc.blocked_reasons.reset_startup_any_state = Some("FC firmware lacks the reset.".into());
    let fc = s.board("FC").unwrap().clone();
    assert_eq!(
        s.fc_reset_reason(&fc).as_deref(),
        Some("FC firmware lacks the reset.")
    );
    // FC firmware without the reset keeps abort recovery while that is offered;
    // with neither, the reset is shown with the station's reason.
    let mut legacy = fc_status();
    let fc = legacy.boards.iter_mut().find(|b| b.id == "FC").unwrap();
    fc.capabilities.reset_startup_any_state = Some(false);
    fc.capabilities.prepare_recover = Some(true);
    assert!(legacy.abort_recovery_shown(legacy.board("FC").unwrap()));
    legacy
        .boards
        .iter_mut()
        .find(|b| b.id == "FC")
        .unwrap()
        .capabilities
        .prepare_recover = Some(false);
    assert!(!legacy.abort_recovery_shown(legacy.board("FC").unwrap()));
    let mut current = fc_status();
    current
        .boards
        .iter_mut()
        .find(|b| b.id == "FC")
        .unwrap()
        .capabilities
        .prepare_recover = Some(true);
    assert!(
        !current.abort_recovery_shown(current.board("FC").unwrap()),
        "one FC button while the reset is available"
    );
    // Every row carries the field, but only the FC has the reset.
    let mut ab_row = fc_status();
    ab_row
        .boards
        .iter_mut()
        .find(|b| b.id == "AB")
        .unwrap()
        .capabilities
        .reset_startup_any_state = Some(false);
    assert!(!ab_row.fc_reset_advertised(ab_row.board("AB").unwrap()));
    assert!(ab_row.abort_recovery_shown(ab_row.board("AB").unwrap()));
    // A station without the reset never shows it.
    let mut old = fc_status();
    old.boards
        .iter_mut()
        .find(|b| b.id == "FC")
        .unwrap()
        .capabilities
        .reset_startup_any_state = None;
    assert!(!old.fc_reset_advertised(old.board("FC").unwrap()));
    // A pending mutation still owns admission.
    let mut busy = fc_status();
    busy.operation = Some(Operation {
        action: "recover_abort".into(),
        phase: "applying".into(),
        ..Default::default()
    });
    assert_eq!(
        busy.fc_reset_reason(busy.board("FC").unwrap()).as_deref(),
        Some("Another operation is pending.")
    );
}

#[test]
fn fc_reset_challenge_binds_the_fc_and_the_single_station_phrase() {
    let s = fc_status();
    let mut c = challenge();
    c.action = FC_RESET_ACTION.into();
    c.targets = vec!["FC".into()];
    c.confirmation = FC_RESET_PHRASE.into();
    let mut s = s;
    s.confirmation = Some(identity(&c));
    assert!(c.matches(&s, FC_RESET_ACTION, Some("FC"), None));
    assert!(!c.matches(&s, FC_RESET_ACTION, Some("AB"), None));
    assert!(!c.matches(&s, "recover_abort", Some("FC"), None));
    let mut wrong = c.clone();
    wrong.confirmation = "RECOVER FC".into();
    assert!(!wrong.matches(&s, FC_RESET_ACTION, Some("FC"), None));
    let mut wide = c.clone();
    wide.targets = vec!["FC".into(), "AB".into()];
    s.confirmation = Some(identity(&wide));
    assert!(!wide.matches(&s, FC_RESET_ACTION, Some("FC"), None));
}

#[test]
fn station_blocked_reasons_replace_generic_text() {
    let mut s = all_boards();
    let ab = s.boards.iter_mut().find(|b| b.id == "AB").unwrap();
    ab.capabilities.query = Some(false);
    ab.capabilities.prepare_recover = Some(false);
    ab.capabilities.resync = Some(false);
    ab.blocked_reasons = BlockedReasons {
        query: Some("Board is powered off.".into()),
        prepare_recover: Some("Board is powered off.".into()),
        resync: Some("Not available on this board.".into()),
        ..Default::default()
    };
    s.flight_state = Some(1);
    s.permissions.recover = true;
    s.permissions.query = true;
    let ab = s.board("AB").unwrap().clone();
    assert_eq!(
        s.query_reason(&ab).as_deref(),
        Some("Board is powered off.")
    );
    assert_eq!(
        s.prepare_board_reason(&ab, "recover_abort", 0).as_deref(),
        Some("Board is powered off.")
    );
    assert_eq!(
        s.resync_reason(&ab).as_deref(),
        Some("Not available on this board.")
    );
    // Without the station's words, a short generic reason is still given.
    let mut plain = s.clone();
    plain
        .boards
        .iter_mut()
        .for_each(|b| b.blocked_reasons = BlockedReasons::default());
    let ab = plain.board("AB").unwrap().clone();
    assert_eq!(
        plain.query_reason(&ab).as_deref(),
        Some("No verified dedicated recovery endpoint.")
    );
}

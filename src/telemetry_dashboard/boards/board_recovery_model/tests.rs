use super::*;

mod reset_and_policy;

#[test]
fn finish_without_absent_is_offered_only_for_absent_boards_once_the_rest_are_healthy() {
    let mut s = status();
    assert_eq!(s.finish_without_absent(true), FinishWithoutAbsent::None);
    s.host_recovery = Some(HostRecovery {
        pending: true,
        targets: vec!["FC".into(), "AB".into(), "DAQ".into()],
        unsatisfied: vec!["FC".into(), "DAQ".into()],
        absent: vec!["FC".into()],
        ..Default::default()
    });
    // DAQ is on the network and still unhealthy.
    assert_eq!(
        s.finish_without_absent(true),
        FinishWithoutAbsent::Blocked {
            absent: vec!["FC".into()],
            reason: "DAQ on the network still needs recovery. Recover it first.".into()
        }
    );
    s.host_recovery.as_mut().unwrap().unsatisfied = vec!["FC".into()];
    assert_eq!(
        s.finish_without_absent(true),
        FinishWithoutAbsent::Ready {
            absent: vec!["FC".into()]
        }
    );
    assert!(
        matches!(s.finish_without_absent(false), FinishWithoutAbsent::Blocked { reason, .. } if reason.contains("administrator"))
    );
    // Nothing absent, or the recovery already published: nothing offered.
    s.host_recovery.as_mut().unwrap().absent.clear();
    assert_eq!(s.finish_without_absent(true), FinishWithoutAbsent::None);
    s.host_recovery.as_mut().unwrap().absent = vec!["FC".into()];
    s.host_recovery.as_mut().unwrap().publication_acknowledged = true;
    assert_eq!(s.finish_without_absent(true), FinishWithoutAbsent::None);
}
#[test]
fn host_recovery_reads_unsatisfied_and_absent_boards_and_tolerates_older_servers() {
    let new: HostRecovery = serde_json::from_value(serde_json::json!({"pending":true,"verified":false,"publication_acknowledged":false,"targets":["FC","AB"],"unsatisfied":["FC"],"absent":["FC"]})).unwrap();
    assert_eq!(
        (new.unsatisfied, new.absent),
        (vec!["FC".to_string()], vec!["FC".to_string()])
    );
    let old: HostRecovery = serde_json::from_value(serde_json::json!({"pending":true,"verified":false,"publication_acknowledged":false,"targets":["FC"]})).unwrap();
    assert!(old.absent.is_empty() && old.unsatisfied.is_empty());
}
fn status() -> Status {
    serde_json::from_str(include_str!(
        "../../../../tests/fixtures/board-recovery/status-example.json"
    ))
    .unwrap()
}
fn challenge() -> Challenge {
    serde_json::from_str(include_str!(
        "../../../../tests/fixtures/board-recovery/prepare-example.json"
    ))
    .unwrap()
}
#[test]
fn the_av_bay_query_pause_reason_is_read_from_status() {
    assert_eq!(status().av_bay_status_queries_paused, None);
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/board-recovery/status-example.json"
    ))
    .unwrap();
    value["av_bay_status_queries_paused"] = "an AV-bay status query went unanswered".into();
    let paused: Status = serde_json::from_value(value).unwrap();
    assert_eq!(
        paused.av_bay_status_queries_paused.as_deref(),
        Some("an AV-bay status query went unanswered")
    );
}
#[test]
fn targeted_recovery_labels_and_confirmation_remain_exact_board_scopes() {
    for id in BOARD_IDS {
        let (label, description) = targeted_recovery_label(id).unwrap();
        match id {
            "AB" | "VB" => assert_eq!(label, "Recover to Idle…"),
            "FC" => {
                assert_eq!(label, "Recover to Startup…");
                assert!(description.contains("history is preserved"));
            }
            _ => {
                assert_eq!(label, "Reset metadata to Startup…");
                assert!(description.contains("no physical recovery"));
            }
        }
        let mut status = all_boards();
        let mut ticket = challenge();
        ticket.action = "recover_abort".into();
        ticket.targets = vec![id.into()];
        ticket.confirmation = format!("RECOVER {id}");
        let identity = status.confirmation.as_mut().unwrap();
        identity.action = ticket.action.clone();
        identity.targets = ticket.targets.clone();
        assert!(ticket.matches(&status, "recover_abort", Some(id), None));
        assert!(!ticket.matches(&status, "recover_abort", Some("GS"), None));
        ticket.confirmation.push_str(" COMMISSION");
        assert!(ticket.matches(&status, "recover_abort", Some(id), None));
        ticket.targets.push("AB".into());
        assert!(!ticket.matches(&status, "recover_abort", Some(id), None));
    }
    for id in ["GS", "GW", "DAQB", "", "fc", "unknown"] {
        assert!(targeted_recovery_label(id).is_none());
    }
}

/// Resync follows the server's own window and reason, not the Startup/Idle/
/// Aborted recovery permission, and accepts only a phrase naming the board
/// and the frozen phase with the no-output promise.
#[test]
fn resync_uses_server_reason_and_phase_bound_phrase() {
    let mut s = all_boards();
    s.flight_state = Some(5);
    s.permissions.recover = false;
    s.resync_target_state = Some(5);
    s.resync_target_label = Some("NitrousFill".into());
    let ab = s.board("AB").unwrap().clone();
    assert_eq!(s.prepare_board_reason(&ab, "resync", 0), None);
    let mut blocked = ab.clone();
    blocked.resync_blocked_reason =
        Some("A tank overpressure is latched; use Review recovery or Reset all boards.".into());
    assert_eq!(
        s.prepare_board_reason(&blocked, "resync", 0).as_deref(),
        Some("A tank overpressure is latched; use Review recovery or Reset all boards.")
    );
    let mut unsupported = ab.clone();
    unsupported.capabilities.resync = Some(false);
    assert!(
        s.prepare_board_reason(&unsupported, "resync", 0)
            .unwrap()
            .contains("does not support Resync")
    );
    let mut idle = s.clone();
    idle.resync_target_state = None;
    assert!(
        idle.prepare_board_reason(&ab, "resync", 0)
            .unwrap()
            .contains("current phase")
    );
    let mut station_idle = s.clone();
    station_idle.resync_target_state = Some(1);
    station_idle.resync_target_label = Some("Idle".into());
    assert_eq!(
        station_idle.prepare_board_reason(&ab, "resync", 0),
        None,
        "Resync to Idle is offered"
    );

    let mut ticket = challenge();
    ticket.action = "resync".into();
    ticket.targets = vec!["AB".into()];
    ticket.confirmation = "RESYNC AB TO NITROUSFILL".into();
    ticket.resync_target_state = Some(5);
    ticket.resync_target_label = Some("NitrousFill".into());
    ticket.outputs_unchanged = Some(true);
    let identity = s.confirmation.as_mut().unwrap();
    identity.action = ticket.action.clone();
    identity.targets = ticket.targets.clone();
    assert!(ticket.matches(&s, "resync", Some("AB"), None));
    let mut other = ticket.clone();
    other.confirmation = "RESYNC AB".into();
    assert!(
        !other.matches(&s, "resync", Some("AB"), None),
        "phrase must name the phase"
    );
    let mut other = ticket.clone();
    other.outputs_unchanged = None;
    assert!(
        !other.matches(&s, "resync", Some("AB"), None),
        "no-output promise required"
    );
    let mut moved = s.clone();
    moved.resync_target_state = Some(6);
    assert!(
        !ticket.matches(&moved, "resync", Some("AB"), None),
        "station left the reviewed phase"
    );
    assert!(!ticket.matches(&s, "resync", Some("VB"), None));
}

#[test]
fn preparation_capability_refreshes_stale_proof_without_authorizing_recovery() {
    let mut s = status();
    let board = s.boards.iter_mut().find(|b| b.id == "AB").unwrap();
    board.capabilities.prepare_recover = Some(true);
    board.capabilities.recover = Some(false);
    board.age_ms = Some(20_000);
    board.readback_valid_for_ms = Some(0);
    let board = s.board("AB").unwrap();
    assert!(!board.fresh(60_000));
    assert!(
        s.prepare_board_reason(board, "recover_abort", 60_000)
            .is_none()
    );
    assert!(s.board_reason(board, "recover_abort", 0).is_some());
    assert!(s.prepare_board_reason(board, "resync", 0).is_some());
    assert!(
        s.confirmation.is_none(),
        "Preparation capability is not a challenge/ticket"
    );
}

#[test]
fn missing_or_denied_preparation_capability_stays_closed_even_with_fresh_recovery() {
    for capability in [None, Some(false)] {
        let mut s = status();
        let board = s.boards.iter_mut().find(|b| b.id == "AB").unwrap();
        board.capabilities.prepare_recover = capability;
        assert!(board.fresh(0));
        assert_eq!(board.capabilities.recover, Some(true));
        assert!(
            s.prepare_board_reason(s.board("AB").unwrap(), "recover_abort", 0)
                .is_some()
        );
    }
}

#[test]
fn preparation_capability_retains_session_permission_safe_state_and_query_guards() {
    for rejected in 0..7 {
        let mut s = status();
        s.boards
            .iter_mut()
            .find(|b| b.id == "AB")
            .unwrap()
            .capabilities
            .prepare_recover = Some(true);
        match rejected {
            0 => s.permissions.recover = false,
            1 => s.flight_state = Some(8),
            2 => s.backend_instance = "0".repeat(32),
            3 => {
                s.boards
                    .iter_mut()
                    .find(|b| b.id == "AB")
                    .unwrap()
                    .capabilities
                    .endpoint_verified = false
            }
            4 => {
                s.boards
                    .iter_mut()
                    .find(|b| b.id == "AB")
                    .unwrap()
                    .capabilities
                    .query = Some(false)
            }
            5 => {
                s.host_recovery = Some(HostRecovery {
                    pending: true,
                    verified: false,
                    publication_acknowledged: false,
                    targets: vec!["AB".into(), "VB".into()],
                    ..Default::default()
                });
                s.boards
                    .iter_mut()
                    .find(|b| b.id == "VB")
                    .unwrap()
                    .recovery_reason = Some("unfinished_recovery".into());
            }
            _ => {
                s.operation = Some(Operation {
                    action: "recover_abort".into(),
                    phase: "querying".into(),
                    ..Default::default()
                })
            }
        }
        assert!(
            s.prepare_board_reason(s.board("AB").unwrap(), "recover_abort", 0)
                .is_some(),
            "guard {rejected}"
        );
    }
}

#[test]
fn actual_v1_unknown_boards_do_not_inherit_global_startup_or_capabilities() {
    let s = status();
    assert!(s.valid());
    assert_eq!(s.boards.len(), 7);
    assert_eq!(s.flight_state, Some(0));
    let rf = s.board("RF").unwrap();
    assert!(rf.state.is_none());
    assert!(!rf.known_context());
    assert!(!rf.query_allowed());
    assert!(s.board("AB").unwrap().query_allowed());
    assert!(s.board("AB").unwrap().fresh(4949));
    assert!(!s.board("AB").unwrap().fresh(4950));
    assert!(s.reset_reason(0).unwrap().contains("RF"));
    assert!(!serde_json::from_str::<Status>("{}").unwrap().valid());
}
#[test]
fn board_readback_uses_only_the_server_issued_remaining_lease() {
    let mut board = status().board("AB").unwrap().clone();
    board.readback_valid_for_ms = Some(123);
    assert!(board.fresh(122));
    assert!(!board.fresh(123));
    // The server owns TTL and transport-age accounting; the browser must
    // neither impose its own fixed window nor re-add diagnostic age.
    board.age_ms = Some(90_000);
    board.readback_valid_for_ms = Some(12_345);
    assert!(board.fresh(12_344));
    assert!(!board.fresh(12_345));
    board.readback_valid_for_ms = Some(0);
    assert!(!board.fresh(0));
    board.readback_valid_for_ms = None;
    assert!(!board.fresh(0));
    board.readback_valid_for_ms = Some(u64::MAX);
    assert!(!board.fresh(u64::MAX));
}

#[test]
fn unpublished_or_invalid_board_identity_never_authorizes_recovery() {
    let original = status().board("AB").unwrap().clone();
    assert!(original.known_context());
    for invalid in [
        Board {
            boot: Some("0".repeat(16)),
            ..original.clone()
        },
        Board {
            nonce: Some("0".repeat(16)),
            ..original.clone()
        },
        Board {
            epoch: Some(0),
            ..original.clone()
        },
        Board {
            state: Some(255),
            ..original.clone()
        },
    ] {
        assert!(!invalid.known_context());
        assert!(!invalid.fresh(0));
        assert!(
            status()
                .board_reason(&invalid, "recover_abort", 0)
                .is_some()
        );
    }
    let mut invalid = status();
    invalid.reset_epoch = "0".repeat(16);
    assert!(!invalid.valid());
    invalid = status();
    invalid.backend_instance = "0".repeat(32);
    assert!(!invalid.valid());
}

#[test]
fn query_requires_dedicated_endpoint_and_explicit_advertisement() {
    let mut b = status().board("AB").unwrap().clone();
    assert!(b.query_allowed());
    b.capabilities.endpoint_verified = false;
    assert!(!b.query_allowed());
    b.capabilities.endpoint_verified = true;
    b.capabilities.query = None;
    assert!(!b.query_allowed());
    b.capabilities.query = Some(false);
    assert!(!b.query_allowed());
}
#[test]
fn mode_capabilities_never_relabel_compiled_normal_as_hitl() {
    let mut s = status();
    assert!(s.mode_reason("hitl").is_some());
    assert!(s.mode_reason("normal").is_some());
    s.mode_capability.supported_modes.push("testing".into());
    assert!(s.mode_reason("testing").is_some());
    s.mode_capability.runtime_switch_supported = true;
    assert!(s.mode_reason("testing").is_none());
    s.permissions.change_mode = false;
    assert!(s.mode_reason("testing").is_some());
}
fn all_boards() -> Status {
    let mut s = status();
    let ab = s.board("AB").unwrap().clone();
    s.boards = BOARD_IDS
        .into_iter()
        .map(|id| {
            let mut b = ab.clone();
            b.id = id.into();
            b
        })
        .collect();
    s.confirmation = Some(identity(&challenge()));
    s
}
fn identity(c: &Challenge) -> ConfirmationIdentity {
    ConfirmationIdentity {
        ticket: c.ticket.clone(),
        backend_instance: c.backend_instance.clone(),
        principal_context: c.principal_context.clone(),
        reset_epoch: c.reset_epoch.clone(),
        action: c.action.clone(),
        targets: c.targets.clone(),
        expires_in_ms: c.expires_in_ms,
    }
}
#[test]
fn reset_all_requires_every_board_actual_context_not_partial_ack() {
    let mut s = all_boards();
    assert!(s.reset_reason(0).is_none());
    s.boards[0].nonce = None;
    assert!(s.reset_reason(0).is_some());
    s = all_boards();
    s.boards[3].age_ms = Some(5001);
    s.boards[3].readback_valid_for_ms = Some(0);
    assert!(s.reset_reason(0).is_some());
    s = all_boards();
    s.boards[1].capabilities.endpoint_verified = false;
    assert!(s.reset_reason(0).is_some());
    s = all_boards();
    s.boards[1].capabilities.reset_startup = None;
    assert!(s.boards[1].query_allowed());
    assert!(s.reset_reason(0).is_some());
    s.boards[1].capabilities.reset_startup = Some(false);
    assert!(s.reset_reason(0).is_some());
}
#[test]
fn confirmation_rejects_server_ticket_identity_auth_and_generation_changes() {
    let original = all_boards();
    let c = challenge();
    assert!(c.matches(&original, "reset_startup", None, None));
    assert!(c.context_unchanged(&original, &original));
    let mut changed = original.clone();
    changed.backend_instance = "ffffffffffffffffffffffffffffffff".into();
    assert!(!c.context_unchanged(&original, &changed));
    changed = original.clone();
    changed.principal.context = "ffffffffffffffffffffffffffffffff".into();
    assert!(!c.context_unchanged(&original, &changed));
    changed = original.clone();
    changed.reset_epoch = "0000000000000002".into();
    assert!(!c.context_unchanged(&original, &changed));
    for field in 0..6 {
        changed = original.clone();
        let ticket = changed.confirmation.as_mut().unwrap();
        match field {
            0 => ticket.ticket = "f".repeat(32),
            1 => ticket.action = "recover_abort".into(),
            2 => ticket.targets = vec!["AB".into()],
            3 => ticket.expires_in_ms = 0,
            4 => ticket.expires_in_ms = 30_001,
            _ => {
                changed.confirmation = None;
            }
        }
        assert!(!c.context_unchanged(&original, &changed), "field {field}");
    }
    changed = original.clone();
    changed.permissions.reset_startup = false;
    assert!(!c.context_unchanged(&original, &changed));
}
#[test]
fn thirty_second_confirmation_does_not_claim_expired_readback_stays_fresh() {
    let original = all_boards();
    let c = challenge();
    let mut later = original.clone();
    for board in &mut later.boards {
        board.age_ms = Some(15_000);
        board.readback_valid_for_ms = Some(0);
        board.state = None;
        board.abort_latched = None;
        board.safe_outputs = None;
        board.commanded_outputs = None;
        board.result = None;
        board.capabilities.recover = Some(false);
        board.capabilities.reset_startup = Some(false);
    }
    assert!(!later.board("AB").unwrap().fresh(0));
    assert!(c.context_unchanged(&original, &later));
    // Server must issue a new query/revalidate after Confirm; UI ticket
    // identity validity does not certify this stale output readback.
    assert!(super::super::board_recovery_guard::challenge_unexpired(
        100.0, 30_000, 30_099.0
    ));
    assert!(!super::super::board_recovery_guard::challenge_unexpired(
        100.0, 30_000, 30_100.0
    ));
}
#[test]
fn all_declared_modes_require_actual_runtime_capability_and_frozen_phrase() {
    for mode in ["normal", "hitl", "test_fire", "testing"] {
        let mut s = all_boards();
        s.mode_capability.current = if mode == "normal" {
            "testing"
        } else {
            "normal"
        }
        .into();
        s.mode_capability.supported_modes = ["normal", "hitl", "test_fire", "testing"]
            .map(str::to_owned)
            .into();
        assert!(s.mode_reason(mode).is_some());
        s.mode_capability.runtime_switch_supported = true;
        assert!(s.mode_reason(mode).is_none());
        let mut c = challenge();
        c.action = "change_mode".into();
        c.confirmation = format!("CHANGE MODE {}", mode.to_ascii_uppercase());
        s.confirmation = Some(identity(&c));
        assert!(c.matches(&s, "change_mode", None, Some(mode)));
        c.confirmation = "CHANGE MODE UNSUPPORTED".into();
        assert!(!c.matches(&s, "change_mode", None, Some(mode)));
    }
}
#[test]
fn server_challenge_cannot_silently_retarget_or_change_action() {
    let s = all_boards();
    let mut c = challenge();
    c.targets.pop();
    assert!(!c.matches(&s, "reset_startup", None, None));
    c = challenge();
    c.action = "recover_abort".into();
    assert!(!c.matches(&s, "reset_startup", None, None));
    c = challenge();
    c.confirmation = "ABORT".into();
    assert!(!c.matches(&s, "reset_startup", None, None));
    c = challenge();
    c.expires_in_ms = 30_001;
    assert!(!c.matches(&s, "reset_startup", None, None));
}
#[test]
fn confirm_body_contains_only_frozen_ticket_context_and_phrase() {
    let c = challenge();
    let body = Confirm {
        ticket: &c.ticket,
        backend_instance: &c.backend_instance,
        principal_context: &c.principal_context,
        reset_epoch: &c.reset_epoch,
        confirmation: &c.confirmation,
    };
    let json = serde_json::to_value(body).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 5);
    assert!(json.get("board").is_none());
    assert!(json.get("mode").is_none());
    assert!(json.get("action").is_none());
}
#[test]
fn acceptance_and_pending_never_claim_confirmed_safe_outputs() {
    let mut op: Operation = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/board-recovery/operation-example.json"
    ))
    .unwrap();
    assert!(op.pending());
    assert_eq!(op.label(&BOARD_IDS), "Pending / not confirmed");
    op.completed = true;
    assert_eq!(op.label(&BOARD_IDS), "Pending / not confirmed");
    op.success = Some(true);
    assert_eq!(op.label(&BOARD_IDS), "Reset result is not confirmed");
    op.reset_applied_state = Some(0);
    assert_eq!(op.label(&BOARD_IDS), "Confirmed by board readbacks");
    op.phase = "cancelled".into();
    assert_eq!(op.label(&BOARD_IDS), "Cancelled");
}
#[test]
fn actual_server_readback_expiry_must_not_cancel_live_confirmation_identity() {
    let original = all_boards();
    let c = challenge();
    let mut later = original.clone();
    for board in &mut later.boards {
        board.age_ms = Some(15_000);
        board.readback_valid_for_ms = Some(0);
        board.state = None;
        board.abort_latched = None;
        board.safe_outputs = None;
        board.commanded_outputs = None;
        board.capabilities.recover = Some(false);
        board.capabilities.reset_startup = Some(false);
    }
    assert!(!later.board("AB").unwrap().fresh(0));
    assert!(
        c.context_unchanged(&original, &later),
        "Transient actual readback expiry is not a change to the server-owned 30s ticket"
    );
}
#[test]
fn commissioning_sentinel_is_explicit_and_never_an_ordinary_boot_proof() {
    let mut b = status().board("AB").unwrap().clone();
    b.boot = Some("ffffffffffffffff".into());
    assert!(!b.known_context());
    b.identity_kind = "commissioning_sentinel".into();
    b.result = Some(7);
    b.commissioning_required = true;
    b.capabilities.hardened_transport = Some(true);
    b.state = None;
    assert!(b.commissioning_context());
    assert!(b.known_context());
    assert!(b.fresh(0));
    for field in 0..6 {
        let mut bad = b.clone();
        match field {
            0 => bad.result = Some(0),
            1 => bad.commissioning_required = false,
            2 => bad.capabilities.hardened_transport = None,
            3 => bad.boot = Some("0000000000000000".into()),
            4 => bad.epoch = Some(u32::MAX),
            _ => bad.identity_kind = "unknown".into(),
        }
        assert!(!bad.known_context(), "field {field}");
    }
}

#[test]
fn zero_generation_needs_explicit_retained_first_binding_and_never_becomes_normal() {
    let mut b = status().board("AB").unwrap().clone();
    b.boot = Some("0000000000000000".into());
    b.result = Some(7);
    b.commissioning_required = true;
    b.capabilities.hardened_transport = Some(true);
    b.identity_kind = "retained_first_uncertainty".into();
    b.state = None;
    assert!(!b.known_context());
    b.first_uncertainty_reconcilable = true;
    assert!(b.known_context());
    assert!(b.first_uncertainty_context());
    assert!(!b.commissioning_context());
    assert!(b.fresh(0));
    assert!(b.fresh(4_949));
    assert!(!b.fresh(4_950));
    for field in 0..5 {
        let mut bad = b.clone();
        match field {
            0 => bad.result = Some(0),
            1 => bad.identity_kind = "unknown".into(),
            2 => bad.commissioning_required = false,
            3 => bad.capabilities.hardened_transport = None,
            _ => bad.nonce = None,
        }
        assert!(!bad.known_context(), "field {field}");
    }
}

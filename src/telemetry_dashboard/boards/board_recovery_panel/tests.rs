use super::*;
#[test]
fn finish_without_absent_shows_the_station_refusal_text() {
    assert_eq!(
        server_refusal(
            r#"HTTP 409: {"error":"finish_without_absent_refused","message":"The absent boards are now FC, RF. Review and confirm again."}"#
        ),
        "The absent boards are now FC, RF. Review and confirm again."
    );
    assert_eq!(server_refusal("HTTP 403: Forbidden"), "HTTP 403: Forbidden");
    assert_eq!(server_refusal("connection refused"), "connection refused");
    let body = serde_json::to_value(FinishWithoutAbsentBody {
        boards: &["FC".to_string()],
        confirm: true,
    })
    .unwrap();
    assert_eq!(body, serde_json::json!({"boards":["FC"],"confirm":true}));
}
fn reviewed_challenge() -> Challenge {
    serde_json::from_value(serde_json::json!({"ticket":"a","backend_instance":"b","principal_context":"p","reset_epoch":"e",
        "expires_in_ms":5000,"action":"reset_startup","targets":["AB","VB"],"summary":"s","confirmation":"RESET ALL STARTUP; VERIFY AB VB"})).unwrap()
}
#[test]
fn confirm_reprepare_accepts_only_the_reviewed_intent() {
    let reviewed = reviewed_challenge();
    let mut fresh = reviewed_challenge();
    fresh.ticket = "new-ticket".into();
    fresh.reset_epoch = "e2".into();
    assert!(
        same_reviewed_intent(&reviewed, &fresh),
        "new ticket/epoch for the same intent is allowed"
    );
    let mut other = fresh.clone();
    other.targets = vec!["AB".into()];
    assert!(!same_reviewed_intent(&reviewed, &other));
    let mut other = fresh.clone();
    other.confirmation = "RESET ALL STARTUP; VERIFY AB".into();
    assert!(!same_reviewed_intent(&reviewed, &other));
    let mut other = fresh.clone();
    other.action = "recover_abort".into();
    assert!(!same_reviewed_intent(&reviewed, &other));
    let mut other = fresh;
    other.backend_instance = "restarted".into();
    assert!(!same_reviewed_intent(&reviewed, &other));
}
fn resync_challenge() -> Challenge {
    serde_json::from_value(serde_json::json!({"ticket":"a","backend_instance":"b","principal_context":"p","reset_epoch":"e",
        "expires_in_ms":5000,"action":"resync","targets":["AB"],"summary":"Resync AB to NitrousFill.","confirmation":"RESYNC AB TO NITROUSFILL",
        "resync_target_state":5,"resync_target_label":"NitrousFill","outputs_unchanged":true})).unwrap()
}
fn resync_scope() -> Element {
    challenge_scope_view(&resync_challenge())
}
#[test]
fn resync_review_names_board_and_phase_and_says_no_outputs_move() {
    assert_eq!(
        confirm_title(&resync_challenge()),
        "Resync AB to NitrousFill"
    );
    assert_eq!(
        confirm_title(&reviewed_challenge()),
        "Confirm operator recovery action"
    );
    let html = render(resync_scope);
    assert!(html.contains("No outputs move."), "{html}");
    assert!(html.contains("command any output explicitly"));
    // A re-prepared ticket for another phase is a different intent.
    let mut moved = resync_challenge();
    moved.ticket = "new".into();
    moved.confirmation = "RESYNC AB TO ARMED".into();
    assert!(!same_reviewed_intent(&resync_challenge(), &moved));
}
fn fc_reset_challenge() -> Challenge {
    serde_json::from_value(serde_json::json!({"ticket":"a","backend_instance":"b","principal_context":"p","reset_epoch":"e",
        "expires_in_ms":5000,"action":"reset_fc_startup","targets":["FC"],"summary":"Reset the FC to Startup.",
        "confirmation":"RESET FC TO STARTUP"})).unwrap()
}
fn fc_reset_scope() -> Element {
    challenge_scope_view(&fc_reset_challenge())
}
#[test]
fn fc_reset_review_is_one_titled_confirmation_that_keeps_history() {
    assert_eq!(confirm_title(&fc_reset_challenge()), "Reset FC to Startup");
    let html = render(fc_reset_scope);
    assert!(html.contains("Deployment history is kept."), "{html}");
    assert!(html.contains("without an Abort"), "{html}");
    assert!(
        !html.contains("Valve position"),
        "FC reset has no valve readbacks: {html}"
    );
    assert!(!html.contains("Outputs move."), "{html}");
}
#[cfg(not(target_arch = "wasm32"))]
mod refresh_native_tests {
    include!("../board_recovery_refresh_native_tests.rs");
}
#[test]
fn older_status_cannot_rewind_post_prepare_context_but_authority_change_is_seen() {
    let status: Status = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/board-recovery/status-example.json"
    ))
    .unwrap();
    let binding = ConnectionBinding {
        backend: "https://fixture.invalid".into(),
        token: Some("fake-confirmation-token".into()),
        principal: Some("fixture".into()),
    };
    let current = Snapshot {
        read_context: None,
        policy_owner: Err("test has no operation owner".into()),
        status: std::sync::Arc::new(status.clone()),
        received: 200.,
        binding: binding.clone(),
    };
    let mut incoming = Snapshot {
        read_context: None,
        policy_owner: Err("test has no operation owner".into()),
        status: std::sync::Arc::new(status),
        received: 100.,
        binding,
    };
    assert!(older_same_authority(&incoming, &current));
    incoming.received = 201.;
    assert!(!older_same_authority(&incoming, &current));
    incoming.received = 100.;
    std::sync::Arc::make_mut(&mut incoming.status).reset_epoch = "different".into();
    assert!(!older_same_authority(&incoming, &current));
    incoming.status = current.status.clone();
    incoming.binding.token = Some("other-fake-token".into());
    assert!(!older_same_authority(&incoming, &current));
}
fn result(host_only: bool) -> Operation {
    serde_json::from_value(serde_json::json!({
        "action":"reset_startup","completed":true,"success":true,"phase":"completed",
        "targets":if host_only {vec![]} else {vec!["AB","VB","GB","DAQ"]},
        "reset_applied_state":0,"global_startup_best_effort":true,
        "selected_proof_count":if host_only {0} else {4},
        "unselected_board_verification":"unverified_best_effort"
    }))
    .unwrap()
}
fn host_result() -> Element {
    operation_view(&result(true), &BOARD_IDS)
}
fn selected_result() -> Element {
    operation_view(&result(false), &BOARD_IDS)
}
fn host_scope() -> Element {
    let ticket: Challenge = serde_json::from_value(serde_json::json!({
        "ticket":"a","backend_instance":"b","principal_context":"c","reset_epoch":"d",
        "expires_in_ms":30000,"action":"reset_startup","targets":[],"summary":"Fixture only",
        "confirmation":"RESET ALL STARTUP; VERIFY NONE","global_startup_best_effort":true,
        "required_proof_boards":[],"unselected_board_verification":"unverified_best_effort"
    }))
    .unwrap();
    challenge_scope_view(&ticket)
}
fn render(component: fn() -> Element) -> String {
    let mut dom = VirtualDom::new(component);
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}
fn finish_ready() -> Element {
    rsx! {FinishWithoutAbsentControl{offer:FinishWithoutAbsent::Ready{absent:vec!["FC".into(),"RF".into()]},connected:true,controls_busy:false}}
}
fn finish_blocked() -> Element {
    rsx! {FinishWithoutAbsentControl{offer:FinishWithoutAbsent::Blocked{absent:vec!["FC".into()],reason:"DAQ on the network still needs recovery. Recover it first.".into()},connected:true,controls_busy:false}}
}
#[test]
fn finish_without_absent_control_names_the_boards_and_explains_when_unavailable() {
    let ready = render(finish_ready);
    assert!(
        ready.contains("Finish without absent boards")
            && ready.contains("without FC, RF, which are not on the network"),
        "{ready}"
    );
    assert!(!ready.contains("disabled"), "{ready}");
    let blocked = render(finish_blocked);
    assert!(
        blocked.contains("disabled")
            && blocked.contains("Unavailable: DAQ on the network still needs recovery"),
        "{blocked}"
    );
    assert!(
        blocked.contains("without FC, which is not on the network"),
        "{blocked}"
    );
}
#[test]
fn state_line_never_calls_an_aborted_stale_or_paused_board_healthy() {
    use super::super::network_health::board_display::Health;
    assert_eq!(
        state_health("Idle", true, Some(false), false, false, false),
        (Health::Healthy, "Idle".into())
    );
    assert_eq!(
        state_health("Aborted", true, Some(true), false, false, false).0,
        Health::Unhealthy
    );
    assert_eq!(
        state_health("Startup", true, Some(true), false, false, false),
        (Health::Unhealthy, "Startup · abort latched".into())
    );
    assert_eq!(
        state_health("Idle", true, Some(false), false, true, false).0,
        Health::Unhealthy,
        "an Abort push is unhealthy"
    );
    assert_eq!(
        state_health("Idle", true, Some(false), true, false, false).0,
        Health::Unhealthy,
        "a required recovery is unhealthy"
    );
    assert_eq!(
        state_health("Idle", false, Some(false), false, false, false).0,
        Health::Stale,
        "a readback that is not fresh is stale"
    );
    assert_eq!(
        state_health("Idle", true, Some(false), false, false, true).0,
        Health::Stale,
        "paused AV-bay queries are stale"
    );
    assert_eq!(
        state_health("", true, None, false, false, false),
        (Health::Stale, "Unknown".into())
    );
    // An Abort outranks staleness: a stale aborted board is still unhealthy.
    assert_eq!(
        state_health("Aborted", false, Some(true), false, false, true).0,
        Health::Unhealthy
    );
}
#[test]
fn network_health_follows_server_policy_not_displayed_age() {
    let mut network = Network {
        healthy: true,
        age_ms: 30000,
        ..Default::default()
    };
    assert!(network_healthy(true, network.healthy));
    assert!(!network_healthy(false, network.healthy));
    network.healthy = false;
    assert!(!network_healthy(true, network.healthy));
}
fn healthy_badge() -> Element {
    health_badge(true)
}
fn unhealthy_badge() -> Element {
    health_badge(false)
}
#[test]
fn actual_network_health_badges_are_explicit_and_distinct() {
    let healthy = render(healthy_badge);
    let unhealthy = render(unhealthy_badge);
    assert!(healthy.contains("Healthy"));
    assert!(healthy.contains("#86efac"));
    assert!(!healthy.contains("Unhealthy"));
    assert!(unhealthy.contains("Unhealthy"));
    assert!(unhealthy.contains("#fecaca"));
}
#[test]
fn actual_host_only_result_never_renders_board_readback_confirmation() {
    let html = render(host_result);
    assert!(html.contains("Host Startup reset; no board proof"));
    assert!(html.contains("unselected boards remain unverified"));
    assert!(!html.contains("Confirmed by board readbacks"));
}
#[test]
fn actual_selected_result_keeps_global_request_separate_from_selected_proof() {
    let html = render(selected_result);
    assert!(html.contains("Selected boards verified; global broadcast best effort"));
    assert!(html.contains("Selected proof targets: AB, VB, GB, DAQ"));
    assert!(html.contains("unselected boards remain unverified"));
}
#[test]
fn actual_confirmation_scope_discloses_global_best_effort_and_host_only_none() {
    let html = render(host_scope);
    assert!(html.contains("GLOBAL Startup request targets ALL boards"));
    assert!(html.contains("NONE (explicit HITL host-only policy)"));
    assert!(!html.contains("Only the frozen targets above are requested"));
    assert!(html.contains("does not prove unselected outputs changed"));
}
#[test]
fn acceptance_copy_never_promises_board_proof_for_host_only_reset() {
    let mut accepted: Accepted =
        serde_json::from_value(serde_json::json!({"accepted":true,"message":"fixture"})).unwrap();
    accepted.operation = Some(result(true));
    assert_eq!(
        acceptance_message(&accepted),
        "Request accepted for host reset; no board proof requested."
    );
    accepted.operation = Some(result(false));
    assert_eq!(
        acceptance_message(&accepted),
        "Request accepted; selected board proof is required. Global broadcast is best effort."
    );
    accepted.operation = None;
    assert_eq!(
        acceptance_message(&accepted),
        "Request accepted; awaiting fresh device confirmation."
    );
    accepted.accepted = false;
    assert_eq!(
        acceptance_message(&accepted),
        "Request refused / not confirmed."
    );
}

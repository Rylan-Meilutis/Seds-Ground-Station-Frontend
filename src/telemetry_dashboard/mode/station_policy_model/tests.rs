use super::*;
fn snapshot() -> ModeFacts {
    ModeFacts {
        backend_instance: "process-A".into(),
        authority_id: "custom-station".into(),
        principal_context: "operator-session".into(),
        policy_epoch: Some("owner-A:epoch-1".into()),
        authority_current: true,
        valid_for_ms: 5000,
        epoch_fencing_supported: true,
        control_origin_required: false,
        control_origin: None,
        admissions_open: true,
        current: Some(ModePair {
            id: "payload-live".into(),
            mode_id: "payload/checkout".into(),
            simulation: false,
        }),
    }
}
#[test]
fn first_reuse_conflict_is_detected_after_epoch_and_lineage_round_trips() {
    for other_lineage in [false, true] {
        let mut c = Context::default();
        let mut original = snapshot();
        original.current.as_mut().unwrap().simulation = false;
        c.observe("station", original.clone(), 0., 0.);
        let mut intermediate = original.clone();
        if other_lineage {
            intermediate.backend_instance = "different-backend".into();
        } else {
            intermediate.policy_epoch = Some("owner-A:intermediate-coherent-epoch".into());
        }
        c.observe("station", intermediate, 1., 1.);
        assert!(c.protocol_error.is_none());
        assert_eq!(
            c.epoch_bindings.len(),
            2,
            "history retains both coherent identities"
        );
        let mut reused = original.clone();
        reused.current.as_mut().unwrap().simulation = true;
        c.observe("station", reused, 2., 2.);
        assert!(
            c.protocol_error.is_some(),
            "the FIRST conflict must be detected even after another epoch/lineage"
        );
        assert!(c.applied.is_none());
        assert!(c.capture("station", 3.).is_err());
        c.observe("station", original.clone(), 4., 4.);
        assert!(
            c.protocol_error.is_some(),
            "restoration cannot remint known reused epoch"
        );
        original.policy_epoch = Some("owner-A:never-seen-coherent-recovery".into());
        c.observe("station", original, 5., 5.);
        assert!(c.protocol_error.is_none());
        assert!(c.capture("station", 6.).is_ok());
    }
}
#[test]
fn same_epoch_domain_reuse_is_quarantined_until_a_genuinely_new_epoch() {
    let mut c = Context::default();
    let mut s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let old = c.capture("station", 1.).unwrap();
    let seal = c.applied.clone().unwrap();
    let original_pair = s.current.clone();
    let original_simulation = s.current.as_ref().unwrap().simulation;
    s.current.as_mut().unwrap().simulation = !original_simulation;
    c.observe("station", s.clone(), 2., 2.);
    assert!(c.protocol_error.is_some());
    assert!(c.applied.is_none());
    assert!(!c.current(&old, "station", 3.));
    assert!(c.capture("station", 3.).is_err());
    s.current = original_pair;
    c.observe("station", s.clone(), 4., 4.);
    assert!(
        c.protocol_error.is_some(),
        "restoring the descriptor cannot rehabilitate reused epoch"
    );
    assert!(c.capture("station", 5.).is_err());
    s.current = None;
    s.policy_epoch = None;
    c.observe("station", s.clone(), 6., 6.);
    assert!(
        c.protocol_error.is_some(),
        "partial status does not clear quarantine"
    );
    let mut fresh = snapshot();
    fresh.policy_epoch = Some("owner-A:coherent-new-epoch".into());
    c.observe("station", fresh, 7., 7.);
    assert!(c.protocol_error.is_none());
    assert!(c.capture("station", 8.).is_ok());
    assert_ne!(c.applied.as_ref(), Some(&seal));
    c.observe("station", snapshot(), 9., 9.);
    assert!(
        c.protocol_error.is_some(),
        "old quarantined epoch never returns after new epoch"
    );
}
#[test]
fn nullable_current_preserves_readonly_seal_but_ordinary_intent_never_revives() {
    let mut c = Context::default();
    let s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let ordinary = c.capture("station", 1.).unwrap();
    let seal = c.applied.clone().unwrap();
    let mut partial = s.clone();
    partial.current = None;
    c.observe("station", partial, 2., 2.);
    assert_eq!(c.applied.as_ref(), Some(&seal));
    assert!(c.capture("station", 3.).is_err());
    c.observe("station", s, 4., 4.);
    assert!(!c.current(&ordinary, "station", 5.));
    assert!(c.capture("station", 5.).is_ok());
}
#[test]
fn quarantine_survives_lineage_round_trip_and_capacity_never_falls_back() {
    let mut c = Context::default();
    let original = snapshot();
    c.observe("station", original.clone(), 0., 0.);
    let mut changed = original.clone();
    changed.current.as_mut().unwrap().id = "different-pair".into();
    c.observe("station", changed, 1., 1.);
    assert!(c.protocol_error.is_some());
    let mut other = original.clone();
    other.authority_id = "fresh-authority".into();
    c.observe("station", other, 2., 2.);
    assert!(c.protocol_error.is_none());
    c.observe("station", original.clone(), 3., 3.);
    assert!(c.protocol_error.is_some());
    let mut bounded = Context::default();
    bounded.observe("station", original.clone(), 0., 0.);
    for n in 0..MAX_RETAINED_EPOCH_BINDINGS - 1 {
        bounded.epoch_bindings.insert(
            (
                "other".into(),
                "process".into(),
                "authority".into(),
                n.to_string(),
            ),
            EpochBinding {
                pair: PairIdentity {
                    target: "safe".into(),
                    mode: "safe".into(),
                    simulation: true,
                },
                incoherent: false,
            },
        );
    }
    let original_key = (
        "station".to_owned(),
        original.backend_instance.clone(),
        original.authority_id.clone(),
        original.policy_epoch.clone().unwrap(),
    );
    let mut new_epoch = original;
    new_epoch.policy_epoch = Some("genuinely-new-after-capacity".into());
    bounded.observe("station", new_epoch, 1., 1.);
    assert!(bounded.protocol_exhausted);
    assert_eq!(
        bounded.epoch_bindings.len(),
        MAX_RETAINED_EPOCH_BINDINGS,
        "known proof is never silently evicted"
    );
    assert!(bounded.applied.is_none());
    assert!(
        bounded.epoch_bindings.contains_key(&original_key),
        "overflow retains the original known descriptor"
    );
    assert!(
        bounded.capture("new-legacy-origin", 2.).is_err(),
        "capacity exhaustion never silently forgets a known epoch"
    );
}
#[test]
fn applied_identity_survives_closure_expiry_and_unknown_probe_but_not_commit_or_aba() {
    let mut c = Context::default();
    let mut s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let original = c.applied.clone().unwrap();
    let ordinary = c.capture("station", 1.).unwrap();
    s.admissions_open = false;
    c.observe("station", s.clone(), 2., 2.);
    assert_eq!(c.applied.as_ref(), Some(&original));
    assert!(!c.current(&ordinary, "station", 3.));
    c.tick(10000.);
    c.unavailable("station");
    assert_eq!(c.applied.as_ref(), Some(&original));
    let mut unknown = s.clone();
    unknown.policy_epoch = None;
    c.observe("station", unknown, 10001., 10001.);
    assert_eq!(c.applied.as_ref(), Some(&original));
    s.policy_epoch = Some("owner-A:epoch-2".into());
    c.observe("station", s.clone(), 10002., 10002.);
    assert_ne!(c.applied.as_ref(), Some(&original));
    s.policy_epoch = Some(original.epoch().into());
    c.observe("station", s, 10003., 10003.);
    assert_ne!(c.applied.as_ref(), Some(&original));
}
#[test]
fn retired_observer_proof_cannot_reissue_the_same_stamp_in_a_new_ui_runtime() {
    let mut c = Context::default();
    let s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let old = c.applied.clone().unwrap();
    // The observer retires missing/retired original Rc proof BEFORE accepting
    // a fresh response, even when the backend repeats the same identity.
    c.retire_applied();
    c.observe("station", s, 1., 1.);
    assert_ne!(c.applied.as_ref(), Some(&old));
    assert_eq!(c.applied.as_ref().unwrap().epoch(), old.epoch());
}
#[test]
fn applied_partial_known_authority_change_retires_without_minting_unknown_seal() {
    let mut c = Context::default();
    let mut s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    s.principal_context = "new-principal".into();
    s.policy_epoch = None;
    c.observe("station", s, 1., 1.);
    assert!(c.applied.is_none());
    c.applied_generation = u64::MAX;
    c.retire_applied();
    c.observe("station", snapshot(), 2., 2.);
    assert!(c.applied_exhausted && c.applied.is_none());
}
#[test]
fn observation_revision_changes_even_for_same_epoch_new_snapshot_and_closure() {
    let mut c = Context::default();
    let mut s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let before = c.observation_revision;
    c.observe("station", s.clone(), 1., 1.);
    assert_ne!(c.observation_revision, before);
    let before = c.observation_revision;
    s.admissions_open = false;
    c.observe("station", s, 2., 2.);
    assert_ne!(c.observation_revision, before);
}
#[test]
fn ordinary_owners_never_revive_after_closure_or_expiry() {
    let mut c = Context::default();
    let s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let lease = c.capture("station", 1.).unwrap();
    assert_eq!(lease.epoch(), Some("owner-A:epoch-1"));
    let mut closed = s.clone();
    closed.admissions_open = false;
    c.observe("station", closed, 10., 10.);
    assert!(!c.current(&lease, "station", 11.));
    c.observe("station", s.clone(), 12., 12.);
    assert!(!c.current(&lease, "station", 13.));
    let renewed = c.capture("station", 13.).unwrap();
    c.tick(10000.);
    c.observe("station", s, 10001., 10001.);
    assert!(!c.current(&renewed, "station", 10002.));
}
#[test]
fn supported_authority_never_downgrades_after_reconnect_error() {
    let mut c = Context::default();
    c.unavailable("station");
    let legacy = c.capture("station", 0.).unwrap();
    assert_eq!(legacy.epoch(), None);
    let s = snapshot();
    c.observe("station", s.clone(), 1., 1.);
    assert!(!c.current(&legacy, "station", 2.));
    c.unavailable("station");
    assert!(c.capture("station", 3.).is_err());
    let mut downgrade = s;
    downgrade.epoch_fencing_supported = false;
    downgrade.policy_epoch = None;
    c.observe("station", downgrade, 4., 4.);
    assert!(c.capture("station", 5.).is_err());
}
#[test]
fn supported_unknown_epoch_stays_closed_after_missing_capability() {
    let mut c = Context::default();
    let mut s = snapshot();
    s.policy_epoch = None;
    c.observe("station", s, 0., 0.);
    assert!(c.capture("station", 1.).is_err());
    c.unavailable("station");
    assert!(c.capture("station", 2.).is_err());
}
#[test]
fn malformed_first_declaration_refines_without_legacy_fallback() {
    let mut c = Context::default();
    let legacy = c.capture("station", 0.).unwrap();
    c.declare_supported("station", None);
    assert!(c.capture("station", 1.).is_err());
    c.unavailable("station");
    assert!(c.capture("station", 2.).is_err());
    let mut legacy_report = snapshot();
    legacy_report.epoch_fencing_supported = false;
    legacy_report.policy_epoch = None;
    c.observe("station", legacy_report.clone(), 3., 3.);
    assert!(c.capture("station", 4.).is_err());
    assert!(!c.current(&legacy, "station", 4.));
    // A proven different authority is an explicit new lineage, not an auth
    // refresh. An unrelated origin can also remain a genuine legacy backend.
    legacy_report.authority_id = "explicit-other-authority".into();
    c.observe("station", legacy_report, 5., 5.);
    assert_eq!(c.capture("station", 6.).unwrap().epoch(), None);
    assert_eq!(c.capture("other-origin", 7.).unwrap().epoch(), None);
    c.capture("station", 8.).unwrap();
}
#[test]
fn principal_context_retirement_is_independent_of_token_and_epoch() {
    let mut c = Context::default();
    let mut s = snapshot();
    c.observe("station", s.clone(), 0., 0.);
    let old = c.capture("station", 1.).unwrap();
    s.principal_context = "same-token-new-permissions".into();
    c.observe("station", s, 2., 2.);
    assert!(!c.current(&old, "station", 3.));
    assert_eq!(
        c.capture("station", 3.).unwrap().epoch(),
        Some("owner-A:epoch-1")
    );
}
#[test]
fn view_identity_is_read_only_stable_for_legacy_and_distinct_after_coalesced_reopen() {
    let mut c = Context::default();
    let legacy_key = c.generation_label("station");
    c.capture("station", 0.).unwrap();
    assert_eq!(c.generation_label("station"), legacy_key);
    let mut s = snapshot();
    c.observe("station", s.clone(), 1., 1.);
    let before = c.generation_label("station");
    let generation = c.generation;
    assert_eq!(c.generation_label("station"), before);
    assert_eq!(c.generation, generation);
    s.admissions_open = false;
    c.observe("station", s.clone(), 2., 2.);
    s.admissions_open = true;
    c.observe("station", s, 3., 3.);
    assert_ne!(c.generation_label("station"), before);
    c.generation = u64::MAX;
    c.retire();
    assert!(c.generation_label("station").ends_with(":true"));
    assert!(c.capture("station", 4.).is_err());
}

#[test]
fn same_descriptor_roundtrip_is_valid_but_old_owner_never_resurrects() {
    for other_lineage in [false, true] {
        let mut c = Context::default();
        let original = snapshot();
        c.observe("station", original.clone(), 0., 0.);
        let first = c.capture("station", 1.).unwrap();
        let first_stamp = c.applied_stamp().unwrap();
        c.observe("station", original.clone(), 2., 2.);
        assert!(c.current(&first, "station", 3.));
        assert_eq!(c.applied_stamp(), Some(first_stamp.clone()));
        let mut middle = original.clone();
        if other_lineage {
            middle.backend_instance = "other-backend".into();
        } else {
            middle.policy_epoch = Some("owner-A:other-epoch".into());
        }
        c.observe("station", middle, 4., 4.);
        c.observe("station", original, 5., 5.);
        assert!(c.protocol_error().is_none());
        assert!(c.capture("station", 6.).is_ok());
        assert!(!c.current(&first, "station", 6.));
        assert_ne!(c.applied_stamp(), Some(first_stamp));
    }
}
#[test]
fn origins_do_not_share_descriptor_or_quarantine_authority() {
    let mut c = Context::default();
    let a = snapshot();
    let mut b = a.clone();
    b.current.as_mut().unwrap().simulation = true;
    c.observe("origin-A", a.clone(), 0., 0.);
    let old_a = c.capture("origin-A", 1.).unwrap();
    c.observe("origin-B", b.clone(), 2., 2.);
    assert!(c.protocol_error().is_none());
    assert!(c.capture("origin-B", 3.).is_ok());
    b.current.as_mut().unwrap().simulation = false;
    c.observe("origin-B", b, 4., 4.);
    assert!(c.protocol_error().is_some());
    c.observe("origin-A", a, 5., 5.);
    assert!(c.protocol_error().is_none());
    assert!(c.capture("origin-A", 6.).is_ok());
    assert!(!c.current(&old_a, "origin-A", 6.));
}
#[test]
fn actual_observation_predicate_requires_latest_owner_verified_fresh_context() {
    let base = ObservationFacts {
        verified: true,
        original_owner_current: true,
        authority_current: true,
        valid_for_ms: 5000,
        epoch_fencing_supported: true,
        epoch_known: true,
        current_known: true,
    };
    assert!(observation_is_current(base, 10., 5010., || true));
    assert!(!observation_is_current(base, 10., 5010.001, || true));
    assert!(!observation_is_current(base, 10., 9.999, || true));
    assert!(!observation_is_current(base, 10., f64::NAN, || true));
    for index in 0..6 {
        let mut facts = base;
        match index {
            0 => facts.verified = false,
            1 => facts.original_owner_current = false,
            2 => facts.authority_current = false,
            3 => facts.epoch_fencing_supported = false,
            4 => facts.epoch_known = false,
            _ => facts.current_known = false,
        }
        assert!(
            !observation_is_current(facts, 10., 11., || true),
            "no raw snapshot TTL can replace a missing original observation proof"
        );
    }
    let calls = std::cell::Cell::new(0);
    let mut retired = base;
    retired.original_owner_current = false;
    assert!(!observation_is_current(retired, 10., 11., || {
        calls.set(calls.get() + 1);
        true
    }));
    assert_eq!(
        calls.get(),
        0,
        "retired observation cannot query/rebind a fresh policy scope"
    );
    let mut legacy = base;
    legacy.epoch_fencing_supported = false;
    legacy.epoch_known = false;
    legacy.current_known = false;
    assert!(
        observation_is_current(legacy, 10., 11., || false),
        "never-supported readonly legacy observation remains separate"
    );
}
#[test]
fn pure_adapter_queries_preserve_original_ticket_and_applied_context() {
    fn require_send_sync<T: Send + Sync>() {}
    require_send_sync::<AppliedStamp>();
    require_send_sync::<Lease>();
    require_send_sync::<ObservationTicket>();
    let mut c = Context::default();
    let ticket = c.observation_ticket("station").unwrap();
    assert!(c.observation_current(&ticket, "station"));
    c.observe("station", snapshot(), 0., 0.);
    assert!(!c.observation_current(&ticket, "station"));
    let stamp = c.applied_stamp().unwrap();
    assert_eq!(stamp.origin(), "station");
    assert!(c.matches_installed(&stamp));
    assert_eq!(
        c.observed_epoch("station").as_deref(),
        Some("owner-A:epoch-1")
    );
    assert!(c.observed_epoch("other").is_none());
    assert!(c.required_for("station"));
    assert!(!c.required_for("other"));
    let incoming = c.ingress_context("station");
    assert!(incoming.required);
    assert_eq!(incoming.applied, Some(stamp.clone()));
    c.retire_applied_owner();
    assert!(!c.matches_installed(&stamp));
    assert!(c.applied_stamp().is_none());
}
#[test]
fn actual_observation_path_reaches_capacity_without_eviction_or_reopening() {
    let mut c = Context::default();
    for n in 0..MAX_RETAINED_EPOCH_BINDINGS {
        let mut facts = snapshot();
        facts.policy_epoch = Some(format!("owner-A:epoch-{n}"));
        c.observe("station", facts, n as f64, n as f64);
        assert!(c.protocol_error().is_none());
        assert!(c.capture("station", n as f64).is_ok());
    }
    let keys: Vec<_> = c.epoch_bindings.keys().cloned().collect();
    let mut extra = snapshot();
    extra.policy_epoch = Some("owner-A:epoch-overflow".into());
    c.observe("station", extra, 2000., 2000.);
    assert!(c.protocol_error().is_some());
    assert!(c.applied_stamp().is_none());
    assert!(c.capture("station", 2001.).is_err());
    assert_eq!(c.epoch_bindings.keys().cloned().collect::<Vec<_>>(), keys);
    c.observe("station", snapshot(), 2002., 2002.);
    assert!(c.protocol_error().is_some());
    assert!(c.capture("station", 2003.).is_err());
    assert!(c.applied_stamp().is_none());
}
#[test]
fn ordinary_origin_rotation_never_revives_old_lease_or_retires_applied_read_seal() {
    let mut c = Context::default();
    let mut s = snapshot();
    s.control_origin_required = true;
    s.control_origin = Some("form-origin-A".into());
    c.observe("station", s.clone(), 0., 0.);
    let old = c.capture("station", 1.).unwrap();
    let seal = c.applied_stamp().unwrap();
    assert_eq!(old.control_origin(), Some("form-origin-A"));
    old.check_form_origin(true).unwrap();
    c.observe("station", s.clone(), 2., 2.);
    assert!(c.current(&old, "station", 3.));
    s.control_origin = Some("form-origin-B".into());
    c.observe("station", s.clone(), 4., 4.);
    assert!(!c.current(&old, "station", 5.));
    assert_eq!(c.applied_stamp(), Some(seal.clone()));
    s.control_origin = Some("form-origin-A".into());
    c.observe("station", s, 6., 6.);
    assert!(
        !c.current(&old, "station", 7.),
        "same opaque token text cannot revive old operation generation"
    );
    assert_eq!(c.applied_stamp(), Some(seal));
}
#[test]
fn required_null_form_origin_does_not_block_epoch_commands_or_readonly_context() {
    let mut c = Context::default();
    let mut s = snapshot();
    s.control_origin_required = true;
    c.observe("station", s, 0., 0.);
    let command_epoch = c.capture("station", 1.).unwrap();
    assert!(c.current(&command_epoch, "station", 2.));
    assert!(c.applied_stamp().is_some());
    assert!(c.control_origin_required_for("station"));
    assert!(
        command_epoch.check_form_origin(true).is_err(),
        "only ordinary form capture requires GET origin"
    );
    assert_eq!(
        command_epoch.control_origin(),
        None,
        "GET origin is never synthesized from a command seal"
    );
}
#[test]
fn required_origin_stays_sticky_through_unknown_and_false_reports_per_lineage() {
    let mut c = Context::default();
    let mut s = snapshot();
    s.control_origin_required = true;
    s.control_origin = Some("form-A".into());
    c.observe("station", s.clone(), 0., 0.);
    let old = c.capture("station", 1.).unwrap();
    c.unavailable("station");
    assert!(c.control_origin_required_for("station"));
    s.control_origin_required = false;
    s.control_origin = None;
    c.observe("station", s.clone(), 2., 2.);
    assert!(c.control_origin_required_for("station"));
    assert!(!c.current(&old, "station", 3.));
    assert!(
        c.capture("station", 3.)
            .unwrap()
            .check_form_origin(c.control_origin_required_for("station"))
            .is_err()
    );
    let mut other = s.clone();
    other.authority_id = "different-authority".into();
    other.epoch_fencing_supported = false;
    c.observe("station", other, 4., 4.);
    assert!(!c.control_origin_required_for("station"));
    assert!(
        c.capture("station", 5.)
            .unwrap()
            .check_form_origin(false)
            .is_ok()
    );
    c.observe("station", s, 6., 6.);
    assert!(c.control_origin_required_for("station"));
    assert!(!c.control_origin_required_for("other-origin"));
}
#[test]
fn malformed_origin_declaration_only_tightens_support_and_fences_old_ticket() {
    let mut c = Context::default();
    let old = c.capture("station", 0.).unwrap();
    let ticket = c.observation_ticket("station").unwrap();
    c.declare_control_origin_required("station", None);
    assert!(c.required_for("station"));
    assert!(c.control_origin_required_for("station"));
    assert!(!c.observation_current(&ticket, "station"));
    assert!(!c.current(&old, "station", 1.));
    assert!(c.applied_stamp().is_none());
    c.observe("station", snapshot(), 2., 2.);
    assert!(
        c.control_origin_required_for("station"),
        "first valid refinement cannot erase unbound required origin"
    );
    let epoch = c.capture("station", 3.).unwrap();
    assert!(epoch.check_form_origin(true).is_err());
}
#[test]
fn required_origin_activation_retires_previously_missing_or_optional_lease() {
    for token in [None, Some("stable-form-token".to_string())] {
        let mut c = Context::default();
        let mut s = snapshot();
        s.control_origin = token;
        c.observe("station", s.clone(), 0., 0.);
        let old = c.capture("station", 1.).unwrap();
        c.declare_control_origin_required("station", Some(&s.authority_id));
        s.control_origin_required = true;
        c.observe("station", s, 2., 2.);
        assert!(!c.current(&old, "station", 3.));
    }
}
/// `admission` answers what `capture` would at that moment, without
/// capturing; the pair is checked at each step (admission first, as a
/// screen reads it before a press captures).
#[test]
fn admission_predicts_capture_without_capturing() {
    fn agree(c: &mut Context, origin: &str, now: f64) -> Result<(), String> {
        let predicted = c.admission(origin, now);
        let generation = c.generation;
        let again = c.admission(origin, now);
        assert_eq!(predicted, again, "admission changes nothing");
        assert_eq!(c.generation, generation);
        let captured = c.capture(origin, now).map(|_| ());
        assert_eq!(predicted, captured, "{origin} at {now}");
        predicted
    }
    let mut c = Context::default();
    // Legacy station: taken.
    assert!(agree(&mut c, "station", 0.).is_ok());
    // Supported, nothing observed yet: refused.
    c.declare_supported("station", None);
    assert!(agree(&mut c, "station", 1.).is_err());
    // Observed and fresh: taken; another legacy origin too.
    let s = snapshot();
    c.observe("station", s.clone(), 2., 2.);
    assert!(agree(&mut c, "station", 3.).is_ok());
    assert!(agree(&mut c, "other-origin", 4.).is_ok());
    // Back on a supported origin after a switch: nothing observed there.
    assert!(agree(&mut c, "station", 5.).is_err());
    c.observe("station", s.clone(), 6., 6.);
    assert!(agree(&mut c, "station", 7.).is_ok());
    // Stale: refused, before and after the tick that capture makes.
    c.observe("station", s.clone(), 8., 8.);
    assert!(agree(&mut c, "station", 9000.).is_err());
    assert!(agree(&mut c, "station", 9001.).is_err());
    // Admissions closed, then an unknown epoch: refused.
    let mut closed = s.clone();
    closed.admissions_open = false;
    c.observe("station", closed, 9002., 9002.);
    assert!(agree(&mut c, "station", 9003.).is_err());
    c.observe("station", s, 9004., 9004.);
    assert!(agree(&mut c, "station", 9005.).is_ok());
    let mut unknown = snapshot();
    unknown.policy_epoch = None;
    c.observe("station", unknown, 9006., 9006.);
    assert!(agree(&mut c, "station", 9007.).is_err());
}

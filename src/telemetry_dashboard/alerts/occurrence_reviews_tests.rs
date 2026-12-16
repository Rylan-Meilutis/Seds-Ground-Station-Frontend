//! Synthetic occurrences reviewed by two invented viewers.
use super::*;
use crate::telemetry_dashboard::alert_conditions::Severity;

fn record(id: &str, state: ConditionState, key: &str) -> Record {
    Record {
        key: key.into(),
        occurrence_id: format!("desk:{id}"),
        authority: "desk".into(),
        cause_id: None,
        severity: Severity::Error,
        source: "desk".into(),
        message: "Notebook needs review".into(),
        state,
        raised_at_ms: 1,
        updated_at_ms: 1,
        resolved_at_ms: (state == ConditionState::Resolved).then_some(2),
    }
}

fn station(reviews: Vec<Review>) -> Shared {
    Shared {
        can_review: true,
        can_review_outages: false,
        reviews,
    }
}

fn by(who: &str, row: &Record, action: Action) -> Review {
    Review {
        authority: row.authority.clone(),
        occurrence_id: row.occurrence_id.clone(),
        action,
        reviewed_by: who.into(),
        reviewed_at_ms: 50,
    }
}

#[test]
fn another_viewers_acknowledgement_applies_here_and_a_recurrence_alerts_again() {
    let first = record("1", ConditionState::Active, "binder");
    let shared = station(vec![by("Archivist", &first, Action::Acknowledge)]);
    let shown = reviewed(Some(&shared), &[], true, &first, Action::Acknowledge).unwrap();
    assert_eq!(shown.by.as_deref(), Some("Archivist"));
    assert_eq!(shown.at_ms, 50);
    let recurrence = record("2", ConditionState::Active, "binder");
    assert!(reviewed(Some(&shared), &[], true, &recurrence, Action::Acknowledge).is_none());
    // Another station's occurrence with the same number is not this one.
    let mut foreign = first.clone();
    foreign.authority = "other".into();
    assert!(reviewed(Some(&shared), &[], true, &foreign, Action::Acknowledge).is_none());
}

#[test]
fn a_client_that_ignores_remote_reviews_keeps_only_its_own() {
    let row = record("1", ConditionState::Active, "binder");
    let shared = station(vec![by("Archivist", &row, Action::Acknowledge)]);
    assert!(reviewed(Some(&shared), &[], false, &row, Action::Acknowledge).is_none());
    let own = vec![(local_id(&row, Action::Acknowledge), 7)];
    let shown = reviewed(Some(&shared), &own, false, &row, Action::Acknowledge).unwrap();
    assert_eq!(shown.by, None, "this device's own review");
    assert_eq!(shown.at_ms, 7);
    assert!(reviewed(None, &own, true, &row, Action::Dismiss).is_none());
}

#[test]
fn only_signed_in_reviewers_share_and_the_keep_local_setting_keeps_it_here() {
    let row = record("1", ConditionState::Active, "binder");
    let shared = station(Vec::new());
    assert!(shares(Some(&shared), false, &row, Action::Acknowledge));
    assert!(!shares(Some(&shared), true, &row, Action::Acknowledge));
    assert!(
        !shares(None, false, &row, Action::Acknowledge),
        "an older station keeps it on this device"
    );
    let viewer = Shared {
        can_review: false,
        ..shared.clone()
    };
    assert!(!shares(Some(&viewer), false, &row, Action::Acknowledge));
    // Board outages keep the administrator rule; dismissing resolved history does not need it.
    let outage = record("3", ConditionState::Active, "board_offline:desk");
    assert!(!shares(Some(&shared), false, &outage, Action::Acknowledge));
    assert!(shares(Some(&shared), false, &outage, Action::Dismiss));
    let admin = Shared {
        can_review_outages: true,
        ..shared
    };
    assert!(shares(Some(&admin), false, &outage, Action::Acknowledge));
}

#[test]
fn local_reviews_survive_a_restart_and_stay_bounded_by_the_line_format() {
    let row = record("1", ConditionState::Resolved, "binder");
    let text = format!("{}\t42\nbroken line\n", local_id(&row, Action::Dismiss));
    let parsed = parse_local(&text);
    assert_eq!(parsed, vec![(local_id(&row, Action::Dismiss), 42)]);
}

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
        change: 0,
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
        run_authority: "desk".into(),
        authority: row.authority.clone(),
        occurrence_id: row.occurrence_id.clone(),
        action,
        change: row.change,
        reviewed_by: who.into(),
        reviewed_at_ms: 50,
    }
}

#[test]
fn another_viewers_acknowledgement_applies_here_and_a_recurrence_alerts_again() {
    let first = record("1", ConditionState::Active, "binder");
    let shared = station(vec![by("Archivist", &first, Action::Acknowledge)]);
    let shown = reviewed(
        Some(&shared),
        &[],
        true,
        "desk",
        &first,
        Action::Acknowledge,
    )
    .unwrap();
    assert_eq!(shown.by.as_deref(), Some("Archivist"));
    assert_eq!(shown.at_ms, 50);
    let recurrence = record("2", ConditionState::Active, "binder");
    assert!(
        reviewed(
            Some(&shared),
            &[],
            true,
            "desk",
            &recurrence,
            Action::Acknowledge
        )
        .is_none()
    );
    // Another station's occurrence with the same number is not this one.
    let mut foreign = first.clone();
    foreign.authority = "other".into();
    assert!(
        reviewed(
            Some(&shared),
            &[],
            true,
            "desk",
            &foreign,
            Action::Acknowledge
        )
        .is_none()
    );
}

#[test]
fn a_client_that_ignores_remote_reviews_keeps_only_its_own() {
    let row = record("1", ConditionState::Active, "binder");
    let shared = station(vec![by("Archivist", &row, Action::Acknowledge)]);
    assert!(reviewed(Some(&shared), &[], false, "desk", &row, Action::Acknowledge).is_none());
    let own = vec![(local_id("desk", &row, Action::Acknowledge), 7)];
    let shown = reviewed(
        Some(&shared),
        &own,
        false,
        "desk",
        &row,
        Action::Acknowledge,
    )
    .unwrap();
    assert_eq!(shown.by, None, "this device's own review");
    assert_eq!(shown.at_ms, 7);
    assert!(reviewed(None, &own, true, "desk", &row, Action::Dismiss).is_none());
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
    let text = format!(
        "{}\t42\nbroken line\n",
        local_id("desk", &row, Action::Dismiss)
    );
    let parsed = parse_local(&text);
    assert_eq!(parsed, vec![(local_id("desk", &row, Action::Dismiss), 42)]);
}

#[test]
fn a_review_from_an_earlier_station_run_does_not_silence_the_restored_row() {
    // The row keeps its earlier authority ("desk"); the station now runs as "desk-2".
    let restored = record("1", ConditionState::Unknown, "binder");
    let earlier = station(vec![by("Archivist", &restored, Action::Acknowledge)]);
    let own = vec![(local_id("desk", &restored, Action::Acknowledge), 7)];
    assert!(
        reviewed(
            Some(&earlier),
            &own,
            true,
            "desk-2",
            &restored,
            Action::Acknowledge
        )
        .is_none()
    );
    let mut fresh = by("Archivist", &restored, Action::Acknowledge);
    fresh.run_authority = "desk-2".into();
    let now = station(vec![fresh]);
    let shown = reviewed(
        Some(&now),
        &[],
        true,
        "desk-2",
        &restored,
        Action::Acknowledge,
    )
    .unwrap();
    assert_eq!(shown.by.as_deref(), Some("Archivist"));
    let here = vec![(local_id("desk-2", &restored, Action::Acknowledge), 9)];
    assert!(reviewed(None, &here, true, "desk-2", &restored, Action::Acknowledge).is_some());
}

#[test]
fn an_acknowledged_error_under_a_dismissed_abort_leaves_another_error_blinking() {
    let acked = record("1", ConditionState::Active, "board_abort:VB");
    let other = record("2", ConditionState::Active, "binder");
    let resolved = record("3", ConditionState::Resolved, "binder");
    let rows = [acked.clone(), other, resolved];
    let acknowledged = BTreeSet::from([acked.occurrence_id.as_str()]);
    let dismissed_aborts = BTreeSet::from([acked.occurrence_id.as_str()]);
    assert_eq!(
        attention(&rows, Severity::Error, &[&acknowledged, &dismissed_aborts]),
        1,
        "the unacknowledged error still blinks"
    );
    assert_eq!(attention(&rows, Severity::Warning, &[]), 0);
    let both = BTreeSet::from(["desk:1", "desk:2"]);
    assert_eq!(attention(&rows, Severity::Error, &[&both]), 0);
}

#[test]
fn without_the_actions_permission_no_row_offers_acknowledge_or_dismiss() {
    let active = record("1", ConditionState::Active, "binder");
    let unknown = record("2", ConditionState::Unknown, "binder");
    let resolved = record("3", ConditionState::Resolved, "binder");
    let outage = record("4", ConditionState::Active, "board_offline:Shelf");
    for row in [&active, &unknown, &resolved, &outage] {
        assert_eq!(offer(row, false, true, false, false), None, "{}", row.key);
    }
    assert_eq!(
        offer(&active, true, false, false, false),
        Some(Action::Acknowledge)
    );
    assert_eq!(
        offer(&unknown, true, false, false, false),
        Some(Action::Acknowledge)
    );
    assert_eq!(
        offer(&resolved, true, false, false, false),
        Some(Action::Dismiss)
    );
    assert_eq!(offer(&outage, true, false, false, false), None);
    assert_eq!(
        offer(&outage, true, true, false, false),
        Some(Action::Acknowledge)
    );
    assert_eq!(offer(&active, true, false, true, false), None);
    assert_eq!(offer(&resolved, true, false, false, true), None);
}

fn counts(records: &[Record], acknowledged: &[&str]) -> CardCounts {
    let acknowledged: BTreeSet<&str> = acknowledged.iter().copied().collect();
    card_counts(
        records,
        &[],
        &acknowledged,
        &BTreeSet::new(),
        &BTreeSet::new(),
        0,
        |_| false,
    )
}

/// Rylan msg358/359: an acknowledged error leaves "Errors: N" (the block hides
/// at 0) while it stays listed; a recurrence counts again.
#[test]
fn acknowledged_conditions_leave_the_card_counts_and_a_recurrence_counts_again() {
    let unknown = record("1", ConditionState::Unknown, "tank");
    assert_eq!(counts(&[unknown.clone()], &[]).errors, 1);
    assert_eq!(
        counts(&[unknown.clone()], &["desk:1"]),
        CardCounts {
            errors: 0,
            warnings: 0
        }
    );
    let mut warning = record("2", ConditionState::Active, "gateway");
    warning.severity = Severity::Warning;
    assert_eq!(counts(&[warning.clone()], &[]).warnings, 1);
    assert_eq!(counts(&[warning.clone()], &["desk:2"]).warnings, 0);
    // The cause cleared and came back: a new occurrence, not acknowledged.
    let mut cleared = unknown.clone();
    cleared.state = ConditionState::Resolved;
    cleared.resolved_at_ms = Some(3);
    let again = record("3", ConditionState::Active, "tank");
    assert_eq!(counts(&[cleared, again], &["desk:1"]).errors, 1);
}

#[test]
fn board_aborts_and_awaited_evidence_keep_their_counts() {
    let abort = record("4", ConditionState::Active, "board_abort:AB");
    let none = BTreeSet::new();
    let acknowledged: BTreeSet<&str> = ["desk:4"].into();
    let count = |acknowledged: &BTreeSet<&str>, dismissed: &BTreeSet<&str>, board| {
        card_counts(
            std::slice::from_ref(&abort),
            &["gateway".to_string()],
            acknowledged,
            dismissed,
            &none,
            board,
            |r| r.key == "board_abort:AB",
        )
    };
    // The Abort and its condition are one error.
    assert_eq!(count(&none, &none, 1).errors, 1);
    // The board Abort keeps its own count until it is dismissed.
    assert_eq!(count(&acknowledged, &none, 1).errors, 1);
    // A dismissed Abort: as before, nothing.
    assert_eq!(count(&acknowledged, &acknowledged, 0).errors, 0);
    assert_eq!(count(&none, &none, 1).warnings, 1, "awaited, no row yet");
}

/// What the card counts for `row` given the reviews found for it: only a
/// station review that still covers it leaves the count.
fn counted_errors(shared: Option<&Shared>, local: &[(String, i64)], row: &Record) -> usize {
    let review = in_force(
        reviewed(shared, local, true, "desk", row, Action::Acknowledge),
        row,
    );
    let shared_ack: Vec<&str> = review
        .filter(|review| review.by.is_some())
        .map(|_| row.occurrence_id.as_str())
        .into_iter()
        .collect();
    counts(std::slice::from_ref(row), &shared_ack).errors
}

/// Review msg360 item 1: a review kept on this device stops the blinking but
/// the item stays counted (Status stays "Attention"); a shared one is not.
#[test]
fn a_device_local_review_stays_counted_and_a_shared_one_does_not() {
    let row = record("1", ConditionState::Active, "tank");
    let own = vec![(local_id("desk", &row, Action::Acknowledge), 7)];
    let local = in_force(
        reviewed(None, &own, true, "desk", &row, Action::Acknowledge),
        &row,
    );
    assert_eq!(
        local.as_ref().map(|r| r.by.clone()),
        Some(None),
        "quiet here"
    );
    assert_eq!(counted_errors(None, &own, &row), 1, "still counted");
    let shared = station(vec![by("Archivist", &row, Action::Acknowledge)]);
    assert_eq!(counted_errors(Some(&shared), &own, &row), 0);
}

/// Review msg360/361: the reason changes during a fill after the
/// acknowledgement (the station moves `change`); the same occurrence counts and
/// is offered again, and only a review at the new version covers it.
#[test]
fn a_new_reason_after_the_acknowledgement_counts_again() {
    let mut row = record("1", ConditionState::Active, "tank");
    row.change = 1;
    let shared = station(vec![by("Archivist", &row, Action::Acknowledge)]);
    assert_eq!(counted_errors(Some(&shared), &[], &row), 0);
    row.message = "Tank pressure reading stale during fill".into();
    row.change = 2;
    assert_eq!(counted_errors(Some(&shared), &[], &row), 1);
    let ack = in_force(
        reviewed(Some(&shared), &[], true, "desk", &row, Action::Acknowledge),
        &row,
    );
    assert!(ack.is_none());
    assert_eq!(
        offer(&row, true, false, ack.is_some(), false),
        Some(Action::Acknowledge)
    );
    let again = station(vec![
        by(
            "Archivist",
            &record("1", ConditionState::Active, "tank"),
            Action::Acknowledge,
        ),
        by("Steward", &row, Action::Acknowledge),
    ]);
    assert_eq!(
        counted_errors(Some(&again), &[], &row),
        0,
        "acknowledged at version 2"
    );
}

/// Review msg360/361: a restored Unknown row acknowledged in this run goes
/// Active (a new version): it counts and flashes again.
#[test]
fn an_acknowledged_restored_unknown_that_goes_active_counts_again() {
    let mut row = record("8", ConditionState::Unknown, "tank");
    row.authority = "earlier".into();
    row.change = 4;
    let mut review = by("Archivist", &row, Action::Acknowledge);
    review.run_authority = "desk".into();
    let shared = station(vec![review]);
    assert_eq!(counted_errors(Some(&shared), &[], &row), 0);
    row.state = ConditionState::Active;
    row.change = 5;
    assert_eq!(counted_errors(Some(&shared), &[], &row), 1);
}

/// Review msg361: coverage compares versions, never clocks. A review stamped
/// long after the escalation (station clock stepped back, or a device clock
/// far ahead) still does not cover the escalated version.
#[test]
fn no_clock_makes_an_escalation_look_acknowledged() {
    let mut row = record("1", ConditionState::Active, "tank");
    row.change = 1;
    row.updated_at_ms = 5_000;
    let mut review = by("Archivist", &row, Action::Acknowledge);
    review.reviewed_at_ms = i64::MAX / 2;
    let shared = station(vec![review]);
    row.change = 2;
    row.updated_at_ms = 10;
    assert_eq!(counted_errors(Some(&shared), &[], &row), 1);
}

/// Review msg361: a review on this device (whatever its clock says) is keyed
/// by the version it saw and covers only that version.
#[test]
fn a_local_review_on_a_skewed_clock_covers_only_its_version() {
    let mut row = record("1", ConditionState::Active, "tank");
    row.change = 3;
    let ahead = vec![(local_id("desk", &row, Action::Acknowledge), i64::MAX / 2)];
    let quiet = |row: &Record| {
        in_force(
            reviewed(None, &ahead, true, "desk", row, Action::Acknowledge),
            row,
        )
    };
    assert_eq!(quiet(&row).map(|r| r.change), Some(3));
    row.change = 4;
    assert!(
        quiet(&row).is_none(),
        "a device clock ahead covers no later version"
    );
    let behind = vec![(local_id("desk", &row, Action::Acknowledge), 1)];
    assert!(
        in_force(
            reviewed(None, &behind, true, "desk", &row, Action::Acknowledge),
            &row
        )
        .is_some()
    );
}

/// Review msg361: the station's "changed" refusal shows one plain sentence.
#[test]
fn a_changed_alert_refusal_reads_plainly() {
    assert_eq!(
        station_reason(409, r#"{"code":"occurrence_changed","reason":"x"}"#),
        CHANGED
    );
    assert_eq!(
        station_reason(403, r#"{"code":"actions_required","reason":"No."}"#),
        "No."
    );
}

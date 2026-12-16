//! Ordinary conditions from two independent library instruments.
use crate::telemetry_dashboard::alert_conditions::{Ingest, Snapshot, View};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn observation(station: &str, revision: u64, display: Option<Value>) -> Snapshot {
    let rows = [
        ("desk", 1, "warning", "shared"),
        ("binder", 2, "error", "shared"),
        ("clock", 3, "warning", "separate"),
    ];
    let records:Vec<_>=rows.into_iter().map(|(source, index,severity,cause)|json!({
        "authority":station,"key":source,"occurrence_id":format!("{station}:{index}"),"cause_id":cause,
        "severity":severity,"source":source,"state":"active","message":"Notebook item needs review",
        "raised_at_ms":1700000000000_i64,"updated_at_ms":1700000000001_i64,"resolved_at_ms":null
    })).collect();
    let mut wire = json!({"version":1,"authority":station,"revision":revision,"complete":true,"records":records,
        "evaluated":records.iter().map(|r|json!({"key":r["key"],"source":r["source"]})).collect::<Vec<_>>(),"awaiting_evidence":[],"persistence_error":null});
    if let Some(list) = display {
        wire["active_display_occurrence_ids"] = list;
    }
    serde_json::from_value(wire).unwrap()
}

#[test]
fn station_display_membership_alone_controls_known_warning_duplicates() {
    let mut view = View::default();
    let epoch = view.begin_connection();
    let observe = |v: &mut View, rev, ids| {
        assert_eq!(
            v.ingest(epoch, observation("desk", rev, ids)),
            Ingest::Accepted
        )
    };
    observe(&mut view, 1, None);
    assert!(
        view.lower_priority_warnings().is_empty(),
        "Old stations must keep all ordinary warnings visible"
    );
    observe(&mut view, 2, Some(json!(["desk:1", "desk:2", "desk:3"])));
    assert!(
        view.lower_priority_warnings().is_empty(),
        "Use the station list even when two cause strings coincide"
    );
    observe(&mut view, 3, Some(json!(["desk:2", "desk:3"])));
    assert_eq!(view.lower_priority_warnings(), BTreeSet::from(["desk:1"]));
    for (offset, invalid) in [
        json!("oops"),
        json!(["desk:1"]),
        json!(["missing:12", "desk:2"]),
        json!(["desk:2", "desk:2"]),
        json!([null]),
    ]
    .into_iter()
    .enumerate()
    {
        observe(&mut view, 4 + offset as u64, Some(invalid));
        assert!(
            view.lower_priority_warnings().is_empty(),
            "Malformed or contradictory display membership must preserve rows"
        );
    }
}

#[test]
fn previous_connection_or_unevaluated_occurrence_never_loses_a_warning_row() {
    let mut view = View::default();
    let old = view.begin_connection();
    view.ingest(
        old,
        observation("archive-a", 1, Some(json!(["archive-a:2", "archive-a:3"]))),
    );
    view.disconnect(old);
    assert!(view.lower_priority_warnings().is_empty());
    let current = view.begin_connection();
    let mut snapshot = observation("archive-b", 1, Some(json!(["archive-b:2", "archive-b:3"])));
    snapshot.complete = false;
    snapshot.evaluated.retain(|r| r.source != "desk");
    snapshot.awaiting_evidence.push("desk".into());
    assert_eq!(view.ingest(current, snapshot), Ingest::Accepted);
    assert!(view.lower_priority_warnings().is_empty());
    assert_eq!(
        view.ingest(old, observation("archive-a", 8, None)),
        Ingest::IgnoredStale
    );
    assert_eq!(view.snapshot().unwrap().authority, "archive-b");
}

#[test]
fn visible_error_can_review_only_the_explicit_independently_current_warning() {
    let mut snapshot =
        serde_json::to_value(observation("desk", 1, Some(json!(["desk:2", "desk:3"])))).unwrap();
    snapshot["records"][0]["key"] = json!("board_offline:desk");
    snapshot["evaluated"][0]["key"] = json!("board_offline:desk");
    snapshot["records"][1]["source"] = json!("desk");
    snapshot["evaluated"][1]["source"] = json!("desk");
    let link = json!({"condition_authority":"desk","condition_occurrence_id":"desk:2","outage_authority":"desk","outage_occurrence_id":"desk:1","source":"desk"});
    let target = |document: Value, index: usize| {
        let mut view = View::default();
        let epoch = view.begin_connection();
        assert_eq!(
            view.ingest(epoch, serde_json::from_value(document).unwrap()),
            Ingest::Accepted
        );
        view.board_outage_for(&view.snapshot().unwrap().records[index])
            .map(|r| r.occurrence_id.clone())
    };
    assert_eq!(target(snapshot.clone(), 0).as_deref(), Some("desk:1"));
    assert_eq!(target(snapshot.clone(), 1), None);
    snapshot["outage_ack_targets"] = json!([&link]);
    assert_eq!(target(snapshot.clone(), 1).as_deref(), Some("desk:1"));
    assert_eq!(target(snapshot.clone(), 2), None);
    for key in ["board_offline:desk", "binder"] {
        let mut contradictory = snapshot.clone();
        contradictory["complete"] = json!(false);
        contradictory["awaiting_evidence"] = json!([key]);
        assert_eq!(
            target(contradictory, 1),
            None,
            "Awaiting evidence prevents review for {key}"
        );
    }

    let mut unrelated = snapshot.clone();
    unrelated["records"][1]["source"] = json!("other archive");
    unrelated["evaluated"][1]["source"] = json!("other archive");
    assert_eq!(
        target(unrelated, 1),
        None,
        "An Error from another source cannot review this outage"
    );
    for (field, value) in [
        ("source", "other"),
        ("outage_occurrence_id", "desk:99"),
        ("outage_authority", "other"),
        ("condition_authority", "stale"),
    ] {
        let mut changed = snapshot.clone();
        changed["outage_ack_targets"][0][field] = json!(value);
        assert_eq!(target(changed, 1), None, "{field}");
    }
    let mut duplicate = snapshot.clone();
    duplicate["outage_ack_targets"] = json!([&link, &link]);
    assert_eq!(target(duplicate, 1), None);
    let mut cleared = snapshot.clone();
    cleared["records"][0]["state"] = json!("resolved");
    cleared["records"][0]["resolved_at_ms"] = json!(20);
    assert_eq!(target(cleared, 1), None);
    snapshot["records"][0]["state"] = json!("unknown");
    assert_eq!(target(snapshot, 1), None);
}

#[test]
fn warning_awaiting_its_own_evidence_stays_visible_in_a_partly_evaluated_snapshot() {
    let mut view = View::default();
    let epoch = view.begin_connection();
    let mut snapshot = observation("desk", 1, Some(json!(["desk:2", "desk:3"])));
    snapshot.complete = false;
    snapshot.awaiting_evidence.push("desk".into());
    assert_eq!(view.ingest(epoch, snapshot), Ingest::Accepted);
    assert!(
        view.lower_priority_warnings().is_empty(),
        "Keep a warning awaiting this exact source's evidence"
    );
}

/// The error a station restores from before its restart (state Unknown) with no
/// board_offline row: the fixed station names it the board's outage and links it
/// to itself; an older station says nothing, and this device offers its own review.
#[test]
fn a_restored_error_without_an_offline_row_can_be_acknowledged_on_both_stations() {
    let mut fixed = serde_json::to_value(observation("desk", 1, Some(json!([])))).unwrap();
    fixed["records"][1]["source"] = json!("VB");
    fixed["records"][1]["key"] = json!("tank_overpressure_protection_degraded:VB");
    fixed["records"][1]["state"] = json!("unknown");
    fixed["records"][1]["cause_id"] = json!("board_offline:VB");
    fixed["outage_ack_targets"] = json!([{"condition_authority":"desk","condition_occurrence_id":"desk:2",
        "outage_authority":"desk","outage_occurrence_id":"desk:2","source":"VB"}]);
    let ingest = |document: Value| {
        let mut view = View::default();
        let epoch = view.begin_connection();
        assert_eq!(
            view.ingest(epoch, serde_json::from_value(document).unwrap()),
            Ingest::Accepted
        );
        view
    };
    let view = ingest(fixed.clone());
    let error = view.snapshot().unwrap().records[1].clone();
    assert_eq!(
        view.board_outage_for(&error)
            .map(|r| r.occurrence_id.as_str()),
        Some("desk:2"),
        "the self-linked restored error is the outage to review"
    );
    assert!(view.unlinked_outage(&error).is_none());
    assert!(!view.lower_priority_warnings().contains("desk:2"));
    // Another board's target or an abort never reviews it.
    let mut other = fixed.clone();
    other["outage_ack_targets"][0]["source"] = json!("FC");
    assert!(ingest(other).board_outage_for(&error).is_none());

    // The current station: no cause, no links, no display list.
    let mut older = fixed.clone();
    for field in ["outage_ack_targets", "active_display_occurrence_ids"] {
        older.as_object_mut().unwrap().remove(field);
    }
    older["records"][1]["cause_id"] = Value::Null;
    let view = ingest(older.clone());
    let error = view.snapshot().unwrap().records[1].clone();
    assert!(view.board_outage_for(&error).is_none());
    assert_eq!(
        view.unlinked_outage(&error)
            .map(|r| r.occurrence_id.as_str()),
        Some("desk:2"),
        "the restored error is its own item to acknowledge on this device"
    );
    older["records"][1]["key"] = json!("board_abort:VB");
    let view = ingest(older);
    assert!(
        view.unlinked_outage(&view.snapshot().unwrap().records[1])
            .is_none()
    );
}

/// The real restart case: the station restores the Valve Board error with the
/// identity it was raised with (the earlier session's authority), the snapshot
/// carries the new session's authority, and it awaits evidence for that key.
/// The error must be the one acknowledgeable item, with no second warning.
#[test]
fn an_error_restored_under_the_earlier_session_authority_is_one_acknowledgeable_item() {
    let key = "tank_overpressure_protection_degraded:VB";
    let document = json!({"version":1,"authority":"session-b","revision":4,"complete":false,
        "evaluated":[{"key":"station_heartbeat_enqueue","source":"station"}],
        "awaiting_evidence":[key],"persistence_error":null,
        "active_display_occurrence_ids":[],
        "outage_ack_targets":[{"condition_authority":"session-a","condition_occurrence_id":"session-a:8",
            "outage_authority":"session-a","outage_occurrence_id":"session-a:8","source":"VB"}],
        "records":[
            {"key":key,"cause_id":"board_offline:VB","occurrence_id":"session-a:8","authority":"session-a",
             "severity":"error","source":"VB","message":"Tank pressure not trusted","state":"unknown",
             "raised_at_ms":10,"updated_at_ms":10,"resolved_at_ms":null},
            {"key":key,"occurrence_id":"session-a:7","authority":"session-a","severity":"error","source":"VB",
             "message":"Tank pressure trusted again","state":"resolved","raised_at_ms":5,"updated_at_ms":6,"resolved_at_ms":6}]});
    let mut view = View::default();
    let epoch = view.begin_connection();
    assert_eq!(
        view.ingest(epoch, serde_json::from_value(document.clone()).unwrap()),
        Ingest::Accepted
    );
    let error = view.snapshot().unwrap().records[0].clone();
    assert_eq!(
        view.board_outage_for(&error)
            .map(|r| r.occurrence_id.as_str()),
        Some("session-a:8"),
        "the self-linked restored error is the outage to acknowledge"
    );
    let summary = view.summary(false, false);
    assert_eq!(summary.unknown_errors, 1);
    assert_eq!(
        summary.unknown_warnings, 0,
        "no second item for the same cause"
    );
    assert!(!summary.snapshot_current);
    assert!(
        summary.status_represented,
        "the awaited key is listed as the State unknown error: no separate warning"
    );
    assert!(!summary.nominal, "an unconfirmed error is never nominal");
    assert!(!view.typed_history_unconfirmed());

    // An awaited key with no row of its own is still a warning, and a
    // journal failure still leaves the status unconfirmed.
    let mut unlisted = document.clone();
    unlisted["awaiting_evidence"] = json!([key, "gateway_low_voltage:GB"]);
    unlisted["revision"] = json!(5);
    assert_eq!(
        view.ingest(epoch, serde_json::from_value(unlisted).unwrap()),
        Ingest::Accepted
    );
    assert!(!view.summary(false, false).status_represented);
    let mut failed = document;
    failed["persistence_error"] = json!("Journal unavailable");
    failed["revision"] = json!(6);
    assert_eq!(
        view.ingest(epoch, serde_json::from_value(failed).unwrap()),
        Ingest::Accepted
    );
    assert!(!view.summary(false, false).status_represented);
    assert!(view.typed_history_unconfirmed());
    view.disconnect(epoch);
    assert!(!view.summary(false, false).status_represented);
}

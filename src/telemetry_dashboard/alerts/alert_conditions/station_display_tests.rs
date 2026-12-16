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

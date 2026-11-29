use super::*;

#[test]
fn only_live_events_create_popups_even_for_legacy_persistent_flags() {
    let mut notice = PersistentNotification {
        id: 42,
        timestamp_ms: 1000,
        message: "T clock reset".into(),
        persistent: false,
        action_label: None,
        action_cmd: None,
    };
    let empty = HashSet::new();
    let seen = HashSet::from([notification_identity(&notice)]);
    for persistent in [false, true] {
        notice.persistent = persistent;
        assert!(
            !notification_visible_on_snapshot(&notice, &empty, &empty, false),
            "first load and new clients restore only history"
        );
        assert!(
            !notification_visible_on_snapshot(&notice, &seen, &empty, false),
            "reconnects never replay popups"
        );
        assert!(
            notification_visible_on_snapshot(&notice, &empty, &empty, true),
            "new live events appear"
        );
        assert!(
            !notification_visible_on_snapshot(&notice, &seen, &empty, true),
            "duplicate live events do not replay"
        );
        assert!(
            !notification_visible_on_snapshot(&notice, &empty, &seen, true),
            "dismissed events stay dismissed"
        );
    }
    notice.timestamp_ms += 1;
    assert!(notification_visible_on_snapshot(
        &notice, &seen, &empty, true
    ));
}

#[test]
fn repeated_history_snapshots_do_not_duplicate_entries() {
    let notice = PersistentNotification {
        id: 42,
        timestamp_ms: 1000,
        message: "GSE state changed".into(),
        persistent: false,
        action_label: None,
        action_cmd: None,
    };
    let mut history = Vec::new();
    merge_notification_history(&mut history, &[notice.clone(), notice.clone()]);
    merge_notification_history(&mut history, &[notice]);
    assert_eq!(history.len(), 1);
}

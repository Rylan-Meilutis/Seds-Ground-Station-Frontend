use super::super::recovery_search::{
    Failure, Mode, OptInRequest, Outbox, Status, Thinner, You, mode, record_fixes,
};
use super::*;
use serde_json::json;

fn status(active: bool, session: Option<&str>, you: Option<You>) -> Status {
    Status {
        active,
        session_id: session.map(Into::into),
        accepting_uploads: session.is_some(),
        you,
        ..Status::default()
    }
}

fn on() -> ShareSetting {
    ShareSetting {
        on: true,
        sweep_m: 20,
    }
}

#[test]
fn the_setting_is_off_by_default_and_keeps_only_preset_widths() {
    assert_eq!(ShareSetting::parse(None), ShareSetting::default());
    assert!(!ShareSetting::default().on);
    assert_eq!(ShareSetting::default().sweep_m, 20);
    assert_eq!(
        ShareSetting::parse(Some("garbage")),
        ShareSetting::default()
    );
    let saved = ShareSetting {
        on: true,
        sweep_m: 50,
    };
    assert_eq!(ShareSetting::parse(Some(&saved.to_json())), saved);
    let odd = ShareSetting::parse(Some(r#"{"on":true,"sweep_m":7}"#));
    assert_eq!((odd.on, odd.sweep_m), (true, DEFAULT_SWEEP_M));
    // More than three presets: the settings page must use a select.
    assert!(SWEEP_PRESETS_M.len() > 3);
    assert!(SWEEP_PRESETS_M.contains(&DEFAULT_SWEEP_M));
}

#[test]
fn the_opt_in_carries_the_sweep_width_only_when_sharing() {
    let request = |sharing| OptInRequest {
        device_id: "d".into(),
        device_name: "n".into(),
        platform: "ios".into(),
        sharing,
        delete_my_track: false,
    };
    let share = serde_json::to_value(OptInWithWidth::new(request(true), on())).unwrap();
    assert_eq!(share["swath_width_m"], 20.0);
    assert_eq!(share["sharing"], true);
    assert_eq!(share["device_id"], "d");
    let stop = serde_json::to_value(OptInWithWidth::new(request(false), on())).unwrap();
    assert!(stop.get("swath_width_m").is_none(), "{stop}");
}

#[test]
fn location_access_gates_the_setting_with_a_reason() {
    use super::super::proximity_lock::Permission;
    assert_eq!(
        LocationAccess::from_native(Permission::Foreground),
        LocationAccess::Granted
    );
    assert_eq!(
        LocationAccess::from_native(Permission::NotDetermined),
        LocationAccess::Prompt
    );
    assert_eq!(LocationAccess::from_web("denied"), LocationAccess::Denied);
    assert_eq!(LocationAccess::from_web("granted"), LocationAccess::Granted);
    assert_eq!(LocationAccess::from_web("?"), LocationAccess::Unknown);
    assert!(
        unavailable_reason(LocationAccess::Denied)
            .unwrap()
            .contains("denied")
    );
    assert!(unavailable_reason(LocationAccess::Unsupported).is_some());
    for ok in [
        LocationAccess::Granted,
        LocationAccess::Prompt,
        LocationAccess::Unknown,
    ] {
        assert!(unavailable_reason(ok).is_none());
    }
}

#[test]
fn the_setting_opts_in_only_while_recovery_is_active() {
    let outbox = Outbox::new("gs|ada", "dev");
    let running = status(true, Some("rs-1"), None);
    let granted = LocationAccess::Granted;
    assert!(auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&running),
        &outbox
    ));
    // Off by default; never during normal operations.
    assert!(!auto_opt_in_due(
        ShareSetting::default(),
        granted,
        true,
        Some(&running),
        &outbox
    ));
    assert!(!auto_opt_in_due(on(), granted, true, None, &outbox));
    assert!(!auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&status(false, None, None)),
        &outbox
    ));
    let stopped = Status {
        active: false,
        ..running.clone()
    };
    assert!(!auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&stopped),
        &outbox
    ));
    // No location prompt from here, nothing while signed out.
    for access in [
        LocationAccess::Prompt,
        LocationAccess::Denied,
        LocationAccess::Unknown,
    ] {
        assert!(!auto_opt_in_due(
            on(),
            access,
            true,
            Some(&running),
            &outbox
        ));
    }
    assert!(!auto_opt_in_due(
        on(),
        granted,
        false,
        Some(&running),
        &outbox
    ));
    // Already sharing (here or as the station says).
    let mut armed = outbox.clone();
    armed.arm("rs-1", "opt", None);
    assert!(!auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&running),
        &armed
    ));
    let station = status(
        true,
        Some("rs-1"),
        Some(You {
            sharing: true,
            ..You::default()
        }),
    );
    assert!(!auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&station),
        &outbox
    ));
    // The user pressed Stop sharing in this search: not again until the next.
    let mut stopped_here = outbox.clone();
    stopped_here.opted_out_session = Some("rs-1".into());
    assert!(!auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&running),
        &stopped_here
    ));
    let next = status(true, Some("rs-2"), None);
    assert!(auto_opt_in_due(
        on(),
        granted,
        true,
        Some(&next),
        &stopped_here
    ));
}

/// Fixes walking north 6 m apart, 4 s apart.
fn walk(n: usize, t0: i64) -> Vec<(f64, f64, Option<f64>, i64)> {
    (0..n)
        .map(|i| {
            (
                31.0 + i as f64 * 6.0 / 111_000.0,
                -102.0,
                Some(5.0),
                t0 + i as i64 * 4_000,
            )
        })
        .collect()
}

#[test]
fn the_track_is_thinned_buffered_and_queued_while_offline_then_replayed_once() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    let running = status(true, Some("rs-1"), None);
    outbox.arm("rs-1", "opt", None);
    let mut thinner = Thinner::new();
    let m = mode(Some(&running), &outbox, false);
    assert_eq!(m, Mode::Sharing);
    // Duplicate fixes (no movement within 30 s) are thinned away.
    let mut fixes = walk(10, 1_000);
    fixes.insert(1, fixes[0]);
    assert!(record_fixes(m, &mut outbox, &mut thinner, None, &fixes));
    assert_eq!(outbox.pending.len(), 10);
    // Out of range: the upload fails and everything stays queued.
    let batch = outbox.batch(100_000).unwrap();
    assert_eq!(batch.points.len(), 10);
    assert_eq!(
        outbox.failed(&batch, "network error: offline", 100_000),
        Failure::Retry
    );
    assert_eq!(outbox.pending.len(), 10);
    assert!(outbox.batch(100_001).is_none(), "backs off before retrying");
    // More fixes while offline, and the queue survives an app restart.
    record_fixes(m, &mut outbox, &mut thinner, None, &walk(5, 200_000));
    let saved = serde_json::to_string(&outbox).unwrap();
    let mut outbox = Outbox::parse(&saved).unwrap();
    assert_eq!(outbox.pending.len(), 15);
    // Back in range: one batch, the station stores it, the queue empties.
    let batch = outbox.batch(400_000).unwrap();
    let seqs: Vec<u64> = batch.points.iter().map(|p| p.seq).collect();
    assert_eq!(
        seqs,
        (1..=15).collect::<Vec<_>>(),
        "sequence numbers in order, no gaps"
    );
    outbox.sent(&batch);
    assert!(outbox.pending.is_empty());
    assert_eq!(outbox.uploaded, 15);
    // A replayed batch would be a duplicate on the station (same seq), and
    // new fixes continue the numbering.
    record_fixes(m, &mut outbox, &mut thinner, None, &walk(1, 500_000));
    assert_eq!(outbox.pending[0].seq, 16);
}

#[test]
fn the_queue_is_bounded() {
    use super::super::recovery_search::MAX_PENDING;
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", None);
    for i in 0..MAX_PENDING as i64 + 5 {
        outbox.push(i, 31.0, -102.0, None);
    }
    assert_eq!(outbox.pending.len(), MAX_PENDING);
    assert_eq!(outbox.dropped, 5);
    assert_eq!(outbox.pending[0].seq, 6, "the oldest are dropped first");
}

#[test]
fn nothing_is_recorded_when_recovery_ends() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", None);
    let ended = Status {
        active: false,
        session_id: Some("rs-1".into()),
        accepting_uploads: true,
        ..Status::default()
    };
    let m = mode(Some(&ended), &outbox, false);
    assert_eq!(m, Mode::Off);
    assert!(!record_fixes(
        m,
        &mut outbox,
        &mut Thinner::new(),
        None,
        &walk(3, 0)
    ));
    assert!(outbox.pending.is_empty());
    // Once the station stops taking late uploads the device disarms.
    outbox.reconcile(&Status {
        accepting_uploads: false,
        ..ended
    });
    assert!(!outbox.armed());
}

fn fixture() -> SearchedArea {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/backend-contract/recovery-search/searched-area.json"
    ))
    .expect("searched-area fixture")
}

#[test]
fn the_station_layer_decodes_with_a_colour_and_label_per_user() {
    let area = fixture();
    assert_eq!(area.format, "gs26.searched_area");
    assert_eq!(area.users.len(), 2);
    assert_ne!(area.users[0].color, area.users[1].color);
    assert_eq!(area.overlay["id"], OVERLAY_ID);
    let now = area.users[0].last_ms.unwrap() + 3 * 60_000 + 5_000;
    let overlay = map_overlay(&area, now).unwrap();
    let labels: Vec<&str> = overlay["areas"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["label"].as_str())
        .filter(|l| !l.is_empty())
        .collect();
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("Searched by ") && l.ends_with(", 3 min ago")),
        "{labels:?}"
    );
    assert!(
        overlay["areas"][0]["color"]
            .as_str()
            .unwrap()
            .starts_with('#')
    );
    // Nothing to draw: no overlay.
    let empty = SearchedArea {
        overlay: json!({"id": "searched_area", "areas": []}),
        ..SearchedArea::default()
    };
    assert!(map_overlay(&empty, now).is_none());
    let js = overlays_js(&[overlay]);
    assert!(js.contains("\"searched_area\"") && js.contains("setGroundMapOverlays"));
}

#[test]
fn ago_text_reads_naturally() {
    assert_eq!(ago_text(100_000, Some(90_000)), "just now");
    assert_eq!(ago_text(200_000, Some(90_000)), "1 min ago");
    assert_eq!(
        ago_text(90_000 + 125 * 60_000, Some(90_000)),
        "2 h 5 min ago"
    );
    assert_eq!(
        ago_text(0, Some(90_000)),
        "just now",
        "a device clock ahead"
    );
    assert_eq!(ago_text(0, None), "nothing yet");
    assert_eq!(
        tooltip("Searched by ada", 200_000, Some(90_000)),
        "Searched by ada, 1 min ago"
    );
}

#[test]
fn a_clear_names_its_scope_and_never_guesses_an_id() {
    let tracks = "/api/recovery_search/tracks";
    assert_eq!(
        ClearTarget::Own.path(Some("23327d0acc85")),
        Some(format!("{tracks}?user=23327d0acc85"))
    );
    assert_eq!(ClearTarget::Own.path(None), None, "own id unknown");
    assert_eq!(ClearTarget::Own.path(Some("a&b=c")), None, "not an id");
    let bob = ClearTarget::User {
        id: "3cf105295f91".into(),
        username: "bob".into(),
    };
    assert_eq!(bob.path(None), Some(format!("{tracks}?user=3cf105295f91")));
    assert_eq!(ClearTarget::All.path(None), Some(tracks.to_owned()));
    assert!(bob.title().contains("bob's") && bob.confirm_label().contains("bob"));
    assert!(
        ClearTarget::All
            .lines()
            .join(" ")
            .contains("cannot be undone")
    );
    assert!(ClearTarget::Own.lines()[0].contains("all your devices"));
    assert!(RECONNECT_TO_CLEAR.starts_with("Reconnect to clear"));
}

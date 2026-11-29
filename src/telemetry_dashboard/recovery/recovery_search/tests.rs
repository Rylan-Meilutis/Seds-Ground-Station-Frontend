use super::*;

fn status(active: bool, session: Option<&str>, you: Option<You>) -> Status {
    Status {
        active,
        session_id: session.map(Into::into),
        accepting_uploads: session.is_some(),
        you,
        overlay: json!({"id": "search_coverage:x", "kind": "search_coverage", "tracks": [], "areas": [], "markers": []}),
        ..Status::default()
    }
}

fn sharing_you(id: &str, max_seq: Option<u64>) -> Option<You> {
    Some(You {
        device_id: "d".into(),
        sharing: true,
        opt_in_id: Some(id.into()),
        max_seq,
        ..You::default()
    })
}

#[test]
fn nothing_is_buffered_or_sent_without_an_opt_in_and_a_running_search() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    assert_eq!(
        outbox.push(1, 31.0, -102.0, Some(5.0)),
        None,
        "not opted in"
    );
    assert!(outbox.batch(0).is_none());
    // Station off: local only at most.
    assert_eq!(mode(None, &outbox, false), Mode::Off);
    assert_eq!(
        mode(Some(&status(false, None, None)), &outbox, true),
        Mode::LocalOnly
    );
    // A running search but no opt-in: still not shared.
    let running = status(true, Some("rs-1"), None);
    outbox.reconcile(&running);
    assert_eq!(mode(Some(&running), &outbox, true), Mode::LocalOnly);
    assert_eq!(outbox.push(2, 31.0, -102.0, None), None);
    // Opted in: shared.
    outbox.arm("rs-1", "opt", None);
    assert_eq!(mode(Some(&running), &outbox, false), Mode::Sharing);
    assert_eq!(outbox.push(3, 31.0, -102.0, None), Some(1));
    // The search stops: no more recording for sharing (uploads may finish).
    let stopped = Status {
        active: false,
        accepting_uploads: true,
        ..running.clone()
    };
    assert_eq!(mode(Some(&stopped), &outbox, false), Mode::Off);
    assert!(
        outbox.batch(0).is_some(),
        "buffered fixes still go during the late grace"
    );
    // The grace ends: the buffer is discarded.
    outbox.reconcile(&Status {
        accepting_uploads: false,
        ..stopped
    });
    assert!(!outbox.armed() && outbox.pending.is_empty());
}

#[test]
fn opting_out_or_a_refusal_discards_the_buffer() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", None);
    for i in 0..5 {
        outbox.push(i, 31.0 + i as f64 * 1e-4, -102.0, None);
    }
    let batch = outbox.batch(0).unwrap();
    assert_eq!(
        outbox.failed(
            &batch,
            r#"HTTP 403: {"code":"not_opted_in","error":"x"}"#,
            0
        ),
        Failure::Refused
    );
    assert!(!outbox.armed() && outbox.pending.is_empty());
    // The station no longer lists the device as sharing.
    outbox.arm("rs-1", "opt", None);
    outbox.push(9, 31.0, -102.0, None);
    outbox.reconcile(&status(
        true,
        Some("rs-1"),
        Some(You {
            sharing: false,
            ..You::default()
        }),
    ));
    assert!(!outbox.armed() && outbox.pending.is_empty());
    // A new session never inherits an opt-in.
    outbox.arm("rs-1", "opt", None);
    outbox.reconcile(&status(true, Some("rs-2"), sharing_you("opt", None)));
    assert!(!outbox.armed());
}

#[test]
fn offline_fixes_are_kept_retried_with_backoff_and_sent_in_order() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", None);
    for i in 0..450 {
        outbox.push(1_000 + i, 31.0 + i as f64 * 1e-4, -102.0, Some(4.0));
    }
    let first = outbox.batch(0).unwrap();
    assert_eq!(first.points.len(), MAX_BATCH);
    assert_eq!(first.points.first().unwrap().seq, 1);
    // Offline: kept, retried after 2 s, then 4 s.
    assert_eq!(
        outbox.failed(&first, "error sending request: connection refused", 10_000),
        Failure::Retry
    );
    assert!(outbox.batch(11_000).is_none());
    let again = outbox.batch(12_000).unwrap();
    assert_eq!(again, first, "the same fixes, the same sequence numbers");
    assert_eq!(
        outbox.failed(&again, "HTTP 503: busy", 12_000),
        Failure::Retry
    );
    assert!(outbox.batch(15_999).is_none() && outbox.batch(16_000).is_some());
    assert_eq!(backoff_ms(10), 60_000);
    // Back in range: everything goes, oldest first.
    outbox.sent(&again);
    let second = outbox.batch(16_000).unwrap();
    assert_eq!(second.points.first().unwrap().seq, 201);
    outbox.sent(&second);
    let third = outbox.batch(16_000).unwrap();
    assert_eq!(third.points.len(), 50);
    outbox.sent(&third);
    assert!(outbox.pending.is_empty() && outbox.uploaded == 450);
}

#[test]
fn the_buffer_is_bounded_and_survives_a_reload() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", Some(41));
    assert_eq!(
        outbox.push(0, 31.0, -102.0, None),
        Some(42),
        "continues after the station's last seq"
    );
    for i in 0..MAX_PENDING as i64 + 10 {
        outbox.push(i, 31.0, -102.0, None);
    }
    assert_eq!(outbox.pending.len(), MAX_PENDING);
    assert_eq!(outbox.dropped, 11);
    let raw = serde_json::to_string(&outbox).unwrap();
    let back = Outbox::parse(&raw).unwrap();
    assert_eq!(back, outbox);
    // A reload that re-reads the station's opt-in keeps the buffer and
    // never reuses a sequence number.
    let mut back = back;
    back.reconcile(&status(true, Some("rs-1"), sharing_you("opt", Some(10))));
    assert_eq!(back.pending.len(), MAX_PENDING);
    assert!(back.push(1, 31.0, -102.0, None).unwrap() > outbox.pending.back().unwrap().seq);
}

#[test]
fn an_invalid_batch_is_dropped_but_sharing_continues() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", None);
    outbox.push(1, 31.0, -102.0, None);
    let batch = outbox.batch(0).unwrap();
    assert_eq!(
        outbox.failed(&batch, r#"HTTP 400: {"code":"invalid"}"#, 0),
        Failure::BadBatch
    );
    assert!(outbox.armed() && outbox.pending.is_empty());
}

#[test]
fn an_offline_opt_out_is_resent() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    outbox.arm("rs-1", "opt", None);
    outbox.disarm();
    outbox.opted_out_session = Some("rs-1".into());
    let still = status(true, Some("rs-1"), sharing_you("opt", None));
    assert!(outbox.opt_out_due(&still));
    outbox.reconcile(&still);
    assert!(
        !outbox.armed(),
        "a pending opt-out is never undone by the station's stale state"
    );
}

#[test]
fn background_recording_needs_sharing_support_and_a_permission() {
    use super::super::proximity_lock::Permission;
    let granted = [Permission::Foreground, Permission::Background];
    let refused = [
        Permission::NotDetermined,
        Permission::Denied,
        Permission::Unsupported,
    ];
    for permission in granted {
        assert!(background_recording(Mode::Sharing, true, permission));
        assert!(
            !background_recording(Mode::Sharing, false, permission),
            "desktop and web never"
        );
        assert!(
            !background_recording(Mode::LocalOnly, true, permission),
            "a local-only track never"
        );
        assert!(!background_recording(Mode::Off, true, permission));
    }
    for permission in refused {
        assert!(
            !background_recording(Mode::Sharing, true, permission),
            "{permission:?}"
        );
    }
}

#[test]
fn background_recording_follows_the_opt_in_and_the_search() {
    use super::super::proximity_lock::Permission;
    let bg = |status: &Status, outbox: &Outbox| {
        background_recording(
            mode(Some(status), outbox, true),
            true,
            Permission::Foreground,
        )
    };
    let mut outbox = Outbox::new("gs|ada", "dev");
    let running = status(true, Some("rs-1"), None);
    outbox.reconcile(&running);
    assert!(
        !bg(&running, &outbox),
        "a running search alone never starts it"
    );
    outbox.arm("rs-1", "opt", None);
    assert!(bg(&running, &outbox), "opted in to the running search");
    // The search ends: off at once, even while late uploads continue.
    let stopped = Status {
        active: false,
        accepting_uploads: true,
        ..running.clone()
    };
    assert!(!bg(&stopped, &outbox));
    // Opting out: off.
    outbox.disarm();
    assert!(!bg(&running, &outbox));
    // A new session: off until the user opts in again.
    outbox.arm("rs-1", "opt", None);
    let next = status(true, Some("rs-2"), sharing_you("opt", None));
    outbox.reconcile(&next);
    assert!(!bg(&next, &outbox));
    // Without the station's status (offline from the start): off.
    assert!(!background_recording(
        mode(None, &outbox, true),
        true,
        Permission::Background
    ));
}

#[test]
fn background_notes() {
    use super::super::proximity_lock::Permission;
    assert_eq!(
        background_note(Mode::LocalOnly, true, Permission::Foreground),
        None
    );
    assert!(
        background_note(Mode::Sharing, true, Permission::Foreground)
            .unwrap()
            .contains("in the background until")
    );
    assert!(
        background_note(Mode::Sharing, true, Permission::Denied)
            .unwrap()
            .starts_with("Allow location")
    );
    assert!(
        background_note(Mode::Sharing, false, Permission::Foreground)
            .unwrap()
            .contains("only while")
    );
}

#[test]
fn background_fixes_take_the_foreground_path() {
    let mut outbox = Outbox::new("gs|ada", "dev");
    let mut thinner = Thinner::new();
    let mut local = LocalTrack::default();
    let fixes: Vec<RawFix> = (0..5)
        .map(|i| (31.0 + i as f64 * 1e-4, -102.0, Some(5.0), 1_000 + i * 1_000))
        .collect();
    // Not opted in: nothing is buffered, whatever the native layer queued.
    assert!(!record_fixes(
        Mode::Off,
        &mut outbox,
        &mut thinner,
        Some(&mut local),
        &fixes
    ));
    assert!(local.points.is_empty());
    assert!(!record_fixes(
        Mode::LocalOnly,
        &mut outbox,
        &mut thinner,
        Some(&mut local),
        &fixes
    ));
    assert!(outbox.pending.is_empty() && local.points.len() == 5);
    // Sharing: the same thinning, sequence numbers and buffer as a
    // foreground fix.
    outbox.arm("rs-1", "opt", None);
    thinner.reset();
    let later: Vec<RawFix> = fixes
        .iter()
        .map(|f| (f.0, f.1, f.2, f.3 + 10_000))
        .collect();
    let mut with_dupe = later.clone();
    with_dupe.push((31.0004, -102.0, Some(5.0), 15_500));
    assert!(record_fixes(
        Mode::Sharing,
        &mut outbox,
        &mut thinner,
        None,
        &with_dupe
    ));
    assert_eq!(
        outbox.pending.iter().map(|f| f.seq).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5]
    );
    assert_eq!(outbox.batch(0).unwrap().points[0].t_ms, 11_000);
}

#[test]
fn thinning_keeps_movement_and_a_heartbeat() {
    let mut thin = Thinner::default();
    assert!(thin.keep(31.0, -102.0, 0, Some(5.0)));
    assert!(!thin.keep(31.00001, -102.0, 1_000, Some(5.0)), "1 m");
    assert!(thin.keep(31.0001, -102.0, 2_000, Some(5.0)), "11 m");
    assert!(!thin.keep(31.0001, -102.0, 20_000, None));
    assert!(thin.keep(31.0001, -102.0, 32_000, None), "30 s heartbeat");
    assert!(
        !thin.keep(31.01, -102.0, 40_000, Some(250.0)),
        "poor accuracy"
    );
    assert!(!thin.keep(0.0, 0.0, 50_000, None), "null island");
    assert!(
        !thin.keep(31.01, -102.0, 1_000, None),
        "older than the last fix"
    );
}

#[test]
fn overlays_hold_the_station_layer_and_the_local_track() {
    let mut local = LocalTrack::default();
    assert!(local_overlay(&local).is_none());
    local.push(31.0, -102.0, 0);
    local.push(31.001, -102.0, 1);
    assert!((local.distance_m() - 111.2).abs() < 1.0);
    let st = status(true, Some("rs-1"), None);
    let list = overlays(Some(&st), local_overlay(&local));
    assert_eq!(list.len(), 2);
    assert_eq!(list[1]["tracks"][0]["style"], "local");
    assert_eq!(
        overlays(Some(&status(false, None, None)), None),
        Vec::<Value>::new()
    );
    let js = overlays_js(&list);
    assert!(
        js.starts_with("window.setGroundMapOverlays?.(\"search\", ["),
        "{js}"
    );
    assert_eq!(
        overlays_js(&[]),
        "window.setGroundMapOverlays?.(\"search\", []);"
    );
    for _ in 0..MAX_LOCAL + 5 {
        local.push(31.0, -102.0, 2);
    }
    assert_eq!(local.points.len(), MAX_LOCAL);
}

#[test]
fn landing_polygons_come_from_the_prediction_or_a_plan() {
    let los = json!({"overlay": {"areas": [
        {"kind": "position_uncertainty", "polygon": [[1, 1], [1, 2], [2, 2]]},
        {"kind": "landing_ellipse", "polygon": [[31.76, -102.03], [31.761, -102.031], [31.762, -102.03]]}]}});
    assert_eq!(los_landing_polygon(&los).unwrap()[0], [31.76, -102.03]);
    assert!(los_landing_polygon(&json!({"overlay": null})).is_none());
    let plan = json!({"dispersion": {"landing_ellipse": {"polygon": [[1.0, 2.0], [1.0, 3.0], [2.0, 3.0]]}}});
    assert_eq!(plan_landing_polygon(&plan).unwrap().len(), 3);
    assert!(plan_landing_polygon(&json!({"dispersion": null})).is_none());
}

#[test]
fn swath_and_labels() {
    assert_eq!(parse_swath(" 30 "), Ok(30.0));
    assert!(parse_swath("1").is_err() && parse_swath("x").is_err() && parse_swath("501").is_err());
    assert_eq!(area_text(5_000.0), "5000 m²");
    assert_eq!(area_text(250_000.0), "0.25 km²");
    assert_eq!(
        classify("HTTP 409: {\"code\":\"search_off\"}"),
        Failure::Refused
    );
    assert_eq!(classify("HTTP 429: slow down"), Failure::Retry);
}

use super::*;
use serde_json::{Value, json};

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn haversine_vectors() {
    // Spherical (IUGG mean radius) haversine, the same function the watch
    // compass uses (watch/test-vectors.json "geodesy").
    for ((a, b), want, tol) in [
        (((0.0, 0.0), (0.0, 1.0)), 111_195.080, 0.01),
        (((42.0, -78.0), (42.001, -78.0)), 111.195, 0.001),
        (((42.0, -78.0), (42.0, -77.999)), 82.634, 0.001),
        (((32.99, -106.975), (32.9905, -106.9745)), 72.565, 0.001),
        (((0.0, 179.9995), (0.0, -179.9995)), 111.195, 0.001),
        (
            ((51.5007, -0.1246), (40.6892, -74.0445)),
            5_574_848.157,
            1.0,
        ),
        (((42.0, -78.0), (42.0, -78.0)), 0.0, 1e-9),
    ] {
        let d = distance_m(LatLon::new(a.0, a.1), LatLon::new(b.0, b.1)).unwrap();
        assert!(close(d, want, tol), "{a:?} -> {b:?}: {d} vs {want}");
    }
    assert!(distance_m(LatLon::new(91.0, 0.0), LatLon::new(0.0, 0.0)).is_none());
    assert!(distance_m(LatLon::new(f64::NAN, 0.0), LatLon::new(0.0, 0.0)).is_none());
}

const FENCE: Geofence = Geofence {
    radius_m: 150.0,
    exit_margin_m: 30.0,
};

#[test]
fn hysteresis_enters_at_the_radius_and_leaves_beyond_the_margin() {
    let acc = Some(0.0);
    // From out of range (or first fix): in at <= radius.
    for previous in [None, Some(false)] {
        assert!(FENCE.in_range(previous, 150.0, acc));
        assert!(FENCE.in_range(previous, 10.0, acc));
        assert!(!FENCE.in_range(previous, 150.1, acc));
        assert!(
            !FENCE.in_range(previous, 175.0, acc),
            "between radius and exit: stays out"
        );
    }
    // From in range: stays in up to radius + margin.
    assert!(FENCE.in_range(Some(true), 175.0, acc));
    assert!(FENCE.in_range(Some(true), 180.0, acc));
    assert!(!FENCE.in_range(Some(true), 180.1, acc));
    // Walking out and back: no flapping in the band.
    let walk = [
        100.0, 149.0, 160.0, 170.0, 179.0, 170.0, 185.0, 175.0, 160.0, 150.0, 140.0,
    ];
    let expected = [
        true, true, true, true, true, true, false, false, false, true, true,
    ];
    let mut previous = None;
    for (d, want) in walk.iter().zip(expected) {
        let now = FENCE.in_range(previous, *d, acc);
        assert_eq!(now, want, "at {d} m from {previous:?}");
        previous = Some(now);
    }
}

#[test]
fn poor_accuracy_counts_as_in_range_when_its_circle_reaches_the_radius() {
    // 200 m away, accurate to 5 m: out. Accurate to 60 m: the circle reaches
    // 140 m, inside 150 m: in.
    assert!(!FENCE.in_range(None, 200.0, Some(5.0)));
    assert!(FENCE.in_range(None, 200.0, Some(60.0)));
    assert!(
        FENCE.in_range(None, 200.0, Some(50.0)),
        "exactly touching counts"
    );
    assert!(!FENCE.in_range(None, 200.0, Some(49.9)));
    // Leaving needs the whole circle beyond radius + margin.
    assert!(FENCE.in_range(Some(true), 250.0, Some(70.0)));
    assert!(!FENCE.in_range(Some(true), 250.0, Some(69.0)));
    // An unknown or nonsense accuracy is taken as 100 m.
    assert!(FENCE.in_range(None, 250.0, None));
    assert!(!FENCE.in_range(None, 250.1, None));
    assert!(FENCE.in_range(None, 250.0, Some(f64::NAN)));
    assert!(FENCE.in_range(None, 250.0, Some(-1.0)));
    assert_eq!(accuracy_class(Some(5.0)), Accuracy::High);
    assert_eq!(accuracy_class(Some(20.0)), Accuracy::High);
    assert_eq!(accuracy_class(Some(65.0)), Accuracy::Medium);
    assert_eq!(accuracy_class(Some(100.1)), Accuracy::Low);
    assert_eq!(accuracy_class(None), Accuracy::Low);
}

#[test]
fn the_reference_is_the_pad_only() {
    let pad = Some(Pad {
        lat_deg: 42.0,
        lon_deg: -78.0,
    });
    assert_eq!(
        choose_reference(pad),
        ReferencePoint::Pad(LatLon::new(42.0, -78.0))
    );
    assert_eq!(choose_reference(pad).kind(), Some(Reference::Pad));
    // No pad: nothing to measure against (never the rocket's position).
    assert_eq!(choose_reference(None), ReferencePoint::None);
    for bad in [(0.0, 0.0), (95.0, 0.0)] {
        assert_eq!(
            choose_reference(Some(Pad {
                lat_deg: bad.0,
                lon_deg: bad.1
            })),
            ReferencePoint::None
        );
    }
    // The wire has one reference kind.
    assert!(serde_json::from_value::<Reference>(json!("rocket")).is_err());
    assert_eq!(serde_json::to_value(Reference::Pad).unwrap(), json!("pad"));
}

#[test]
fn evaluation_needs_a_fresh_fix_and_a_reference() {
    let now = 2_000_000_000;
    let reference = ReferencePoint::Pad(LatLon::new(42.0, -78.0));
    let near = OwnFix {
        lat: 42.001,
        lon: -78.0,
        accuracy_m: Some(5.0),
        at_ms: now - 2_000,
    };
    let far = OwnFix {
        lat: 42.01,
        lon: -78.0,
        accuracy_m: Some(5.0),
        at_ms: now - 2_000,
    };
    assert_eq!(evaluate(&FENCE, None, Some(near), reference, now), Ok(true));
    assert_eq!(evaluate(&FENCE, None, Some(far), reference, now), Ok(false));
    assert_eq!(
        evaluate(&FENCE, None, None, reference, now),
        Err(Unknown::NoFix)
    );
    let old = OwnFix {
        at_ms: now - OWN_FIX_FRESH_MS - 1,
        ..near
    };
    assert_eq!(
        evaluate(&FENCE, None, Some(old), reference, now),
        Err(Unknown::NoFix)
    );
    assert_eq!(
        evaluate(&FENCE, None, Some(near), ReferencePoint::None, now),
        Err(Unknown::NoReference)
    );
}

#[test]
fn the_map_fix_counts_when_the_proximity_source_has_none() {
    // iOS: the proximity shim's location runs only while the reporter asks
    // for background location; the dashboard's own fix (the map's viewer dot)
    // is the same device's position and is judged by the same freshness.
    let now = 2_000_000_000;
    let reference = ReferencePoint::Pad(LatLon::new(43.0008, -78.789));
    let map = OwnFix {
        lat: 43.0009,
        lon: -78.789,
        accuracy_m: Some(5.0),
        at_ms: now - 3_000,
    };
    assert_eq!(newest_fix(None, Some(map)), Some(map));
    assert_eq!(
        evaluate(&FENCE, None, newest_fix(None, Some(map)), reference, now),
        Ok(true)
    );
    let shim_old = OwnFix {
        lat: 43.1,
        at_ms: now - 60_000,
        ..map
    };
    assert_eq!(
        newest_fix(Some(shim_old), Some(map)),
        Some(map),
        "the newer fix wins"
    );
    assert_eq!(newest_fix(Some(map), Some(shim_old)), Some(map));
    let zero = OwnFix {
        lat: 0.0,
        lon: 0.0,
        ..map
    };
    assert_eq!(newest_fix(Some(zero), None), None, "0,0 is no fix");
    let stale = OwnFix {
        at_ms: now - OWN_FIX_FRESH_MS - 1,
        ..map
    };
    assert_eq!(
        evaluate(&FENCE, None, newest_fix(None, Some(stale)), reference, now),
        Err(Unknown::NoFix),
        "the map's fix is held to the same freshness"
    );
}

#[test]
fn participation_follows_station_sign_in_opt_out_and_permission() {
    use Participation as P;
    use Permission as Pm;
    assert_eq!(P::of(false, true, false, Pm::Background), P::StationOff);
    assert_eq!(P::of(true, false, false, Pm::Background), P::SignedOut);
    assert_eq!(P::of(true, true, true, Pm::Background), P::OptedOut);
    assert_eq!(P::of(true, true, false, Pm::Denied), P::PermissionDenied);
    assert_eq!(P::of(true, true, false, Pm::Unsupported), P::Unsupported);
    assert_eq!(
        P::of(true, true, false, Pm::NotDetermined),
        P::AwaitingPermission
    );
    assert_eq!(P::of(true, true, false, Pm::Foreground), P::Participating);
    assert_eq!(P::of(true, true, false, Pm::Background), P::Participating);
    // Opting out wins over any permission; denial counts as opting out.
    assert_eq!(
        P::of(true, true, true, Pm::Denied).opt_out(),
        Some(OptOut::User)
    );
    assert_eq!(
        P::PermissionDenied.opt_out(),
        Some(OptOut::PermissionDenied)
    );
    assert!(!P::StationOff.reports() && !P::SignedOut.reports());
    assert!(P::OptedOut.reports() && !P::OptedOut.participating());
    assert!(P::AwaitingPermission.participating());
}

fn sample_report(participation: Participation, result: Option<Result<bool, Unknown>>) -> Report {
    let fix = OwnFix {
        lat: 42.123456,
        lon: -78.654321,
        accuracy_m: Some(7.5),
        at_ms: 1_700_000_000_000,
    };
    build_report(
        "prox-1",
        "Alex's iPhone",
        Platform::Ios,
        participation,
        result,
        Some(fix),
        ReferencePoint::Pad(LatLon::new(42.124, -78.655)),
        true,
        7,
        1_700_000_000_500,
    )
}

#[test]
fn the_serialized_report_carries_no_coordinates_distance_or_bearing() {
    let report = sample_report(Participation::Participating, Some(Ok(true)));
    let text = serde_json::to_string(&report).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    let keys: std::collections::BTreeSet<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "accuracy",
            "background",
            "device_id",
            "device_name",
            "in_range",
            "opt_out",
            "participating",
            "platform",
            "reference",
            "seq",
            "sent_ms",
            "v",
        ]
        .into()
    );
    for key in &keys {
        for word in [
            "lat", "lon", "dist", "bearing", "coord", "position", "location", "heading",
        ] {
            assert!(
                *key == "platform" || !key.contains(word),
                "{key} looks like a place"
            );
        }
        assert!(
            !key.ends_with("_m") && !key.ends_with("_deg"),
            "{key} looks like a measurement"
        );
    }
    for word in ["latitude", "longitude", "distance", "bearing", "coord"] {
        assert!(!text.to_lowercase().contains(word), "{word} in {text}");
    }
    // Neither the device's nor the rocket's coordinates appear in any form.
    for number in [
        "42.12", "78.65", "42.124", "78.655", "7.5", "123456", "654321",
    ] {
        assert!(!text.contains(number), "{number} in {text}");
    }
    // Every numeric field is a counter, a version or a time.
    for (key, v) in value.as_object().unwrap() {
        if v.is_number() {
            assert!(matches!(key.as_str(), "v" | "seq" | "sent_ms"), "{key}");
        }
        if let Some(f) = v.as_f64() {
            assert_eq!(f.fract(), 0.0, "{key} is not an integer");
        }
    }
    assert_eq!(
        value,
        json!({
            "v": 1, "device_id": "prox-1", "device_name": "Alex's iPhone", "platform": "ios",
            "participating": true, "in_range": true, "accuracy": "high", "reference": "pad",
            "background": true, "opt_out": null, "seq": 7, "sent_ms": 1_700_000_000_500i64,
        })
    );
}

#[test]
fn a_non_participating_report_says_only_why() {
    for (participation, why) in [
        (Participation::OptedOut, "user"),
        (Participation::PermissionDenied, "permission_denied"),
        (Participation::Unsupported, "unsupported"),
    ] {
        let value = serde_json::to_value(sample_report(participation, Some(Ok(true)))).unwrap();
        assert_eq!(value["participating"], false);
        assert_eq!(value["opt_out"], why);
        for empty in ["in_range", "accuracy", "reference"] {
            assert!(value[empty].is_null(), "{empty} with {participation:?}");
        }
        assert_eq!(value["background"], false);
    }
    // Participating but cannot tell: null, which the station treats as unknown.
    let value = serde_json::to_value(sample_report(
        Participation::AwaitingPermission,
        Some(Err(Unknown::NoFix)),
    ))
    .unwrap();
    assert_eq!(
        (
            value["participating"].as_bool(),
            value["in_range"].is_null()
        ),
        (Some(true), true)
    );
    assert_eq!(value["cannot_tell"], "awaiting_permission");
}

#[test]
fn a_report_that_cannot_tell_says_why() {
    // Field report (build 41): the station listed an iPhone as "not reporting
    // or cannot tell" while it reported every 15 s with in_range null: it had
    // no rocket fix and no launch site to measure against. The reason now
    // travels with the report so the station can say so.
    for (result, why) in [
        (Some(Err(Unknown::NoReference)), "no_reference"),
        (Some(Err(Unknown::NoFix)), "no_fix"),
        (None, "no_fix"),
    ] {
        let value =
            serde_json::to_value(sample_report(Participation::Participating, result)).unwrap();
        assert!(value["in_range"].is_null());
        assert_eq!(value["cannot_tell"], why, "{result:?}");
    }
    // A definite answer, or a device that does not take part, sends no reason
    // (and the key stays out of the report).
    for report in [
        sample_report(Participation::Participating, Some(Ok(false))),
        sample_report(Participation::OptedOut, Some(Err(Unknown::NoFix))),
    ] {
        assert_eq!(report.cannot_tell, None);
        assert!(
            serde_json::to_value(&report)
                .unwrap()
                .get("cannot_tell")
                .is_none()
        );
    }
    // A change of reason is sent at once.
    let a = sample_report(
        Participation::Participating,
        Some(Err(Unknown::NoReference)),
    );
    let b = sample_report(Participation::Participating, Some(Err(Unknown::NoFix)));
    assert!(report_due(Some((&a, 1_000)), &b, 1_001));
}

#[test]
fn unknown_devices_decode_the_station_reason() {
    let device: DeviceView = serde_json::from_value(json!({
        "id": "e2d72b9eee72", "name": "rylan's iPhone", "user": "rylan", "platform": "ios", "state": "unknown",
        "background": true, "cannot_tell": "no_reference",
        "unknown_reason": "cannot tell: no fresh rocket GPS fix and no launch site configured at the station",
        "last_report_ms": 1795895237325i64,
    }))
    .unwrap();
    assert_eq!(device.cannot_tell, Some(CannotTell::NoReference));
    assert!(
        device
            .unknown_reason
            .as_deref()
            .unwrap()
            .contains("no launch site")
    );
    // The live station's shape before the reason existed still decodes.
    let old: DeviceView = serde_json::from_value(json!({
        "id": "e2d72b9eee72", "name": "rylan's iPhone", "user": "rylan", "platform": "ios", "state": "unknown",
        "background": true, "last_report_ms": 1795895237325i64,
    }))
    .unwrap();
    assert_eq!((old.cannot_tell, old.unknown_reason), (None, None));
}

#[test]
fn reports_go_out_on_change_and_on_the_heartbeat() {
    let first = sample_report(Participation::Participating, Some(Ok(false)));
    assert!(report_due(None, &first, 0));
    let mut again = first.clone();
    again.seq += 1;
    again.sent_ms += 1;
    assert!(!report_due(Some((&first, 1_000)), &again, 2_000));
    assert!(report_due(
        Some((&first, 1_000)),
        &again,
        1_000 + HEARTBEAT_MS
    ));
    let entered = sample_report(Participation::Participating, Some(Ok(true)));
    assert!(
        report_due(Some((&first, 1_000)), &entered, 1_001),
        "a change is sent at once"
    );
    let out = sample_report(Participation::OptedOut, None);
    assert!(report_due(Some((&first, 1_000)), &out, 1_001));
}

#[test]
fn status_decodes_the_station_contract() {
    let status: Status = serde_json::from_value(json!({
        "settings": {"enabled": true, "radius_m": 150, "exit_margin_m": 30,
            "blocks": {"arming": true, "fill": true, "launch": false}, "stale_policy": "block", "heartbeat_timeout_s": 60},
        "heartbeat_interval_s": 15, "active": true, "condition": true,
        "reason": "Proximity lock: 1 person within 150 m of the pad (Alex's iPhone)",
        "summary": "Proximity lock: 4 devices reporting, 1 in range (Alex's iPhone), 2 opted out",
        "counts": {"reporting": 4, "in_range": 1, "unknown": 0, "opted_out": 2},
        "devices": [{"id": "abc", "name": "Alex's iPhone", "user": "alex", "platform": "ios", "state": "in_range",
            "accuracy": "high", "reference": "pad", "background": true, "last_report_ms": 5,
            "ignored": {"by": "admin", "reason": "stuck", "expires_ms": 9, "remaining_s": 60}}],
        "pad": {"lat_deg": 42.0, "lon_deg": -78.0},
        "blocked_commands": ["G1", "G2"],
        "allowed_commands": ["A1"],
        "gateable_commands": ["G1", "G2", "G3"],
        "override": {"by": "admin", "reason": "pad crew", "expires_ms": 99, "remaining_s": 60},
    }))
    .unwrap();
    assert_eq!(status.settings.stale_policy, StalePolicy::Block);
    assert!(!status.settings.blocks.launch);
    assert_eq!(
        status.names(DeviceState::InRange),
        vec!["Alex's iPhone".to_string()]
    );
    assert_eq!(status.override_view.as_ref().unwrap().by, "admin");
    assert_eq!(status.devices[0].ignored.as_ref().unwrap().reason, "stuck");
    assert_eq!(status.allowed_commands, ["A1"]);
    assert_eq!(status.gateable_commands.len(), 3);
    assert_eq!(
        serde_json::from_value::<Status>(json!({})).unwrap(),
        Status::default()
    );
}

fn on() -> Status {
    Status {
        settings: Settings {
            enabled: true,
            ..Settings::default()
        },
        pad: Some(Pad {
            lat_deg: 42.0,
            lon_deg: -78.0,
        }),
        summary: "Proximity lock: 2 devices reporting, 0 opted out".into(),
        ..Status::default()
    }
}

fn keys(list: &[(ProblemKey, String, i64)]) -> Vec<ProblemKey> {
    list.iter().map(|(k, _, _)| *k).collect()
}

#[test]
fn problems_name_the_reason_and_nothing_shows_while_quiet() {
    let p = Participation::Participating;
    // Off, or on with nothing wrong: no warning at all (no permanent badge).
    assert!(problems(None, p, None, None).is_empty());
    assert!(problems(Some(&Status::default()), p, Some(Ok(true)), None).is_empty());
    assert!(problems(Some(&on()), p, Some(Ok(false)), None).is_empty());
    // Each distinct reason.
    let mut no_pad = on();
    no_pad.pad = None;
    let list = problems(Some(&no_pad), p, Some(Err(Unknown::NoReference)), None);
    assert_eq!(keys(&list), [ProblemKey::PadNotSet]);
    assert!(
        list[0].1.contains("no pad location")
            && list[0].1.contains("distance can't be checked")
            && list[0].1.contains("warning only"),
        "{}",
        list[0].1
    );
    // The station warns about it too: still one warning, not two.
    no_pad.warning = Some("Proximity lock: no pad location is set at the station".into());
    assert_eq!(
        keys(&problems(
            Some(&no_pad),
            p,
            Some(Err(Unknown::NoReference)),
            None
        )),
        [ProblemKey::PadNotSet]
    );
    assert_eq!(
        keys(&problems(
            Some(&on()),
            Participation::PermissionDenied,
            None,
            None
        )),
        [ProblemKey::PermissionOff]
    );
    assert_eq!(
        keys(&problems(
            Some(&on()),
            Participation::Unsupported,
            None,
            None
        )),
        [ProblemKey::NoLocation]
    );
    let no_fix = problems(Some(&on()), p, Some(Err(Unknown::NoFix)), None);
    assert_eq!(keys(&no_fix), [ProblemKey::NoFix]);
    assert_eq!(
        no_fix[0].2, DEVICE_PROBLEM_GRACE_MS,
        "a first fix gets time"
    );
    let inside = problems(Some(&on()), p, Some(Ok(true)), None);
    assert_eq!(keys(&inside), [ProblemKey::InsideGeofence]);
    assert!(inside[0].1.contains("within 150 m of the pad"));
    let failing = problems(Some(&on()), p, Some(Ok(false)), Some("HTTP 503"));
    assert_eq!(keys(&failing), [ProblemKey::NotReporting]);
    assert!(failing[0].1.contains("HTTP 503"));
    let mut active = on();
    active.active = true;
    active.reason = Some("Proximity lock: 1 person within 150 m of the pad (Bo)".into());
    let list = problems(Some(&active), p, Some(Ok(false)), None);
    assert_eq!(keys(&list), [ProblemKey::LockActive]);
    assert!(list[0].1.starts_with("Proximity lock: 1 person"));
    let mut overridden = on();
    overridden.override_view = Some(OverrideView {
        by: "admin".into(),
        reason: "pad team".into(),
        expires_ms: 1,
        remaining_s: 1,
    });
    assert_eq!(
        keys(&problems(Some(&overridden), p, Some(Ok(false)), None)),
        [ProblemKey::Overridden]
    );
    assert_eq!(remaining_text(125_000, 0), "2:05");
    assert_eq!(remaining_text(0, 10), "0:00");
}

#[test]
fn each_reason_is_shown_once_and_again_only_after_it_clears() {
    let mut one = OneShot::default();
    let pad = (ProblemKey::PadNotSet, "no pad".to_string(), 0);
    let fix = (ProblemKey::NoFix, "no fix".to_string(), 20_000);
    let (show, _) = one.update(&[pad.clone()], 0);
    assert_eq!(show, [(ProblemKey::PadNotSet, "no pad".into())]);
    // Still there: not again, however often it is evaluated.
    for t in 1..50 {
        assert!(one.update(&[pad.clone()], t * 1000).0.is_empty());
    }
    // A grace period: shown only once it held long enough.
    assert!(one.update(&[pad.clone(), fix.clone()], 60_000).0.is_empty());
    assert!(one.update(&[pad.clone(), fix.clone()], 70_000).0.is_empty());
    assert_eq!(
        one.update(&[pad.clone(), fix.clone()], 80_000).0,
        [(ProblemKey::NoFix, "no fix".into())]
    );
    // A fix that comes back within the grace is never shown.
    let mut quick = OneShot::default();
    assert!(quick.update(&[fix.clone()], 0).0.is_empty());
    assert!(quick.update(&[], 5_000).0.is_empty());
    assert!(quick.update(&[fix.clone()], 6_000).0.is_empty());
    // Cleared, then back: shown again.
    let (show, cleared) = one.update(&[fix.clone()], 81_000);
    assert!(show.is_empty());
    assert_eq!(cleared, [ProblemKey::PadNotSet]);
    assert_eq!(
        one.update(&[pad.clone(), fix.clone()], 82_000).0,
        [(ProblemKey::PadNotSet, "no pad".into())]
    );
}

#[test]
fn the_command_lists_come_from_the_station() {
    let mut status = on();
    assert!(command_lists_text(&status).is_empty());
    status.blocked_commands = vec!["G1".into(), "G2".into()];
    status.allowed_commands = vec!["A1".into()];
    assert_eq!(
        command_lists_text(&status),
        ["Refused while active: G1, G2.", "Always allowed: A1."]
    );
}

#[test]
fn settings_and_override_requests() {
    let current = Settings::default();
    let next = Settings {
        enabled: true,
        radius_m: 300,
        ..current.clone()
    };
    let update = SettingsUpdate::between(&current, &next);
    assert_eq!(
        serde_json::to_value(&update).unwrap(),
        json!({"enabled": true, "radius_m": 300})
    );
    assert!(SettingsUpdate::between(&current, &current).is_empty());
    assert!(validate_settings(&next).is_ok());
    for bad in [
        Settings {
            radius_m: 24,
            ..next.clone()
        },
        Settings {
            radius_m: 2001,
            ..next.clone()
        },
        Settings {
            exit_margin_m: 4,
            ..next.clone()
        },
        Settings {
            heartbeat_timeout_s: 29,
            ..next.clone()
        },
        Settings {
            blocks: Blocks {
                arming: false,
                fill: false,
                launch: false,
                manual_valves: false,
            },
            ..next.clone()
        },
    ] {
        assert!(validate_settings(&bad).is_err(), "{bad:?}");
    }
    assert_eq!(
        serde_json::to_value(validate_override(10, " pad crew filling ").unwrap()).unwrap(),
        json!({"minutes": 10, "reason": "pad crew filling", "confirm": true})
    );
    assert!(validate_override(0, "pad crew").is_err());
    assert!(validate_override(31, "pad crew").is_err());
    assert!(validate_override(5, "ok").is_err());
    // Exemptions and the automatic pause travel as the station's fields.
    let exempt = Settings {
        exempt_commands: vec!["G1".into()],
        auto_pause_fill: false,
        ..current.clone()
    };
    assert_eq!(
        serde_json::to_value(SettingsUpdate::between(&current, &exempt)).unwrap(),
        json!({"exempt_commands": ["G1"], "auto_pause_fill": false})
    );
    // Ignoring one device: confirmed, with the same limits as the override.
    assert_eq!(
        serde_json::to_value(validate_ignore("abc", 5, " stuck phone ").unwrap()).unwrap(),
        json!({"id": "abc", "minutes": 5, "reason": "stuck phone", "confirm": true})
    );
    assert!(validate_ignore("abc", 31, "stuck phone").is_err());
    assert!(validate_ignore("abc", 5, "x").is_err());
}

#[test]
fn local_preferences_and_names() {
    let prefs = Prefs::parse(
        r#"{"accounts":{"https://gs|alex":{"opted_out":true,"device_name":"Field phone"}}}"#,
    );
    assert!(prefs.account("https://gs|alex").opted_out);
    assert_eq!(
        prefs.account("https://gs|alex").device_name.as_deref(),
        Some("Field phone")
    );
    assert!(
        !prefs.account("https://gs|bo").opted_out,
        "participating by default"
    );
    assert_eq!(Prefs::parse("garbage"), Prefs::default());
    assert_eq!(default_device_name("alex", Platform::Ios), "alex's iPhone");
    assert_eq!(default_device_name("bo", Platform::Web), "bo's browser");
    assert!(valid_device_name("Alex's iPhone"));
    assert!(!valid_device_name("   "));
    assert!(!valid_device_name(&"x".repeat(49)));
    assert!(!valid_device_name("a\nb"));
    assert_eq!(new_device_id(255), "prox-000000000000000000000000000000ff");
    assert!(background_capable(
        Platform::Android,
        Permission::Background
    ));
    assert!(!background_capable(
        Platform::Android,
        Permission::Foreground
    ));
    assert!(!background_capable(Platform::Web, Permission::Background));
}

#[test]
fn own_state_lines() {
    let pad = ReferencePoint::Pad(LatLon::new(1.0, 1.0));
    assert_eq!(
        own_state_text(Participation::Participating, Some(Ok(true)), pad),
        "In range of the pad."
    );
    assert_eq!(
        own_state_text(Participation::Participating, Some(Ok(false)), pad),
        "Out of range of the pad."
    );
    assert!(
        own_state_text(Participation::PermissionDenied, None, pad).contains("counts as opting out")
    );
    assert!(own_state_text(Participation::OptedOut, None, pad).starts_with("Not participating"));
    assert!(
        own_state_text(
            Participation::Participating,
            Some(Err(Unknown::NoReference)),
            ReferencePoint::None
        )
        .contains("no pad location")
    );
}

/// The station's status with one participating device made unknown (no
/// recent fix), as the Actions tab receives it.
fn status_with_stale_phone() -> Status {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/backend-contract/proximity/status-active.json"
    ))
    .unwrap();
    let devices = value["devices"].as_array_mut().unwrap();
    devices[1]["state"] = json!("unknown");
    devices[1]["name"] = json!("rylan's iPhone");
    devices[1]["user"] = json!("rylan");
    devices[1]["unknown_reason"] = json!("cannot tell: no recent location fix on the device");
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_stale_device_is_one_short_line_for_those_who_act_on_it() {
    let status = status_with_stale_phone();
    let viewer = |admin, send_commands, username: Option<&str>| Viewer {
        admin,
        send_commands,
        username: username.map(str::to_owned),
    };
    // A view-only account sees nothing; a command-capable account, an
    // administrator and the device's own user see the line.
    assert!(stale_devices(Some(&status), &viewer(false, false, Some("viewer"))).is_empty());
    for who in [
        viewer(false, true, Some("operator")),
        viewer(true, false, Some("admin")),
        viewer(false, false, Some("rylan")),
    ] {
        let lines = stale_devices(Some(&status), &who);
        assert_eq!(lines.len(), 1, "{who:?}");
        assert_eq!(
            lines[0].text,
            "Proximity lock: rylan's iPhone location is stale and won't be used."
        );
        // No reason or policy in the line itself; it is behind the (i).
        assert!(!lines[0].text.contains("cannot tell") && !lines[0].text.contains("warn"));
        assert!(
            lines[0]
                .detail
                .contains("cannot tell: no recent location fix on the device")
        );
        assert!(lines[0].detail.contains("belongs to rylan"));
    }
    // It goes away by itself when the station has a fresh fix again.
    let mut fresh = status.clone();
    fresh.devices[1].state = DeviceState::OutOfRange;
    fresh.devices[1].unknown_reason = None;
    assert!(stale_devices(Some(&fresh), &viewer(true, true, None)).is_empty());
    // Ignored by an operator, lock off, or no status: nothing.
    let mut off = status.clone();
    off.settings.enabled = false;
    assert!(stale_devices(Some(&off), &viewer(true, true, None)).is_empty());
    assert!(stale_devices(None, &viewer(true, true, None)).is_empty());
}

#[test]
fn this_devices_own_stale_warning_is_short() {
    let status = status_with_stale_phone();
    let problems = problems(
        Some(&status),
        Participation::Participating,
        Some(Err(Unknown::NoFix)),
        None,
    );
    let (_, text, _) = problems
        .iter()
        .find(|(key, _, _)| *key == ProblemKey::NoFix)
        .unwrap();
    assert_eq!(
        text,
        "Proximity lock: this device's location is stale and won't be used."
    );
}

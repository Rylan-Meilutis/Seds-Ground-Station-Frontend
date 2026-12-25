use super::*;

fn render(status: Option<Status>, own: OwnView) -> String {
    let mut dom = VirtualDom::new_with_props(
        |(status, own): (Option<Status>, OwnView)| {
            *PROXIMITY_STATUS.write() = status;
            *OWN.write() = own;
            rsx! { ProximityBanner {} }
        },
        (status, own),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn enabled() -> Status {
    Status {
        settings: Settings {
            enabled: true,
            ..Settings::default()
        },
        summary: "Proximity lock: 4 devices reporting, 1 in range (Alex's iPhone), 2 opted out"
            .into(),
        ..Status::default()
    }
}

fn render_status(status: Option<Status>) -> String {
    let mut dom = VirtualDom::new_with_props(
        |status: Option<Status>| {
            *PROXIMITY_STATUS.write() = status;
            rsx! { ProximityStatusPanel {} }
        },
        status,
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn device(name: &str, state: DeviceState) -> DeviceView {
    DeviceView {
        id: format!("id-{name}"),
        name: name.into(),
        user: "u".into(),
        platform: Platform::Ios,
        state,
        accuracy: None,
        reference: None,
        background: true,
        opt_out: None,
        cannot_tell: None,
        unknown_reason: None,
        ignored: None,
        last_report_ms: 0,
    }
}

#[test]
fn no_badge_takes_space_on_any_view() {
    // The former banner renders nothing for any lock state: no indicator,
    // no active / override / warning badge.
    let active = Status {
        active: true,
        condition: true,
        reason: Some("Proximity lock: 1 person within 150 m of the pad (Alex's iPhone)".into()),
        warning: Some("unknown".into()),
        ..enabled()
    };
    let overridden = Status {
        active: false,
        override_view: Some(OverrideView {
            by: "admin".into(),
            reason: "pad team".into(),
            expires_ms: i64::MAX / 2,
            remaining_s: 0,
        }),
        ..active.clone()
    };
    for status in [None, Some(enabled()), Some(active), Some(overridden)] {
        let page = render(status, OwnView::default());
        assert!(!page.contains("data-proximity-banner"), "{page}");
        assert!(!page.contains("PROXIMITY LOCK"), "{page}");
        assert!(!page.contains("aside"), "{page}");
    }
}

#[test]
fn the_status_is_always_shown_in_settings() {
    // Settings > Ground Station > Safety says how the lock stands even when
    // nothing is wrong, and where the pad is.
    let page = render_status(None);
    assert!(
        page.contains("data-proximity-state=\"unavailable\""),
        "{page}"
    );
    let off = Status {
        pad: Some(Pad {
            lat_deg: 31.0,
            lon_deg: -102.0,
        }),
        ..Status::default()
    };
    let page = render_status(Some(off));
    assert!(page.contains("data-proximity-state=\"off\""), "{page}");
    assert!(
        page.contains("data-proximity-pad=\"set\"") && page.contains("31.00000, -102.00000"),
        "{page}"
    );
    let page = render_status(Some(enabled()));
    assert!(page.contains("data-proximity-state=\"clear\""), "{page}");
    assert!(page.contains("within 150 m of the pad"), "{page}");
    assert!(
        page.contains("data-proximity-pad=\"unset\"") && page.contains("not set"),
        "{page}"
    );
    assert!(
        page.contains("4 devices reporting"),
        "the station's summary: {page}"
    );
}

#[test]
fn the_status_shows_the_reason_and_the_stations_lists() {
    let mut status = Status {
        active: true,
        condition: true,
        reason: Some("Proximity lock: 1 person within 150 m of the pad (Alex's iPhone)".into()),
        blocked_commands: vec!["G1".into(), "G2".into()],
        allowed_commands: vec!["A1".into(), "A2".into()],
        ..enabled()
    };
    status.devices = vec![device("Alex's iPhone", DeviceState::InRange)];
    let page = render_status(Some(status.clone()));
    assert!(page.contains("data-proximity-state=\"active\""), "{page}");
    assert!(page.contains("1 person within 150 m of the pad"), "{page}");
    assert!(page.contains("Refused while active: G1, G2."), "{page}");
    assert!(page.contains("Always allowed: A1, A2."), "{page}");
    assert!(page.contains("data-proximity-device-list"), "{page}");
    // An ignored device is listed with who ignored it and why.
    let mut ignored = device("Bo's Pixel", DeviceState::InRange);
    ignored.ignored = Some(OverrideView {
        by: "admin".into(),
        reason: "phone crashed".into(),
        expires_ms: i64::MAX / 2,
        remaining_s: 300,
    });
    status.devices.push(ignored);
    let page = render_status(Some(status));
    assert!(
        page.contains("data-proximity-ignored=\"Bo&#39;s Pixel\"")
            && page.contains("phone crashed"),
        "{page}"
    );
}

#[test]
fn exemptions_toggle_one_name_and_keep_the_rest() {
    let mut list = vec!["A1".to_string(), "G1".to_string()];
    set_exempt(&mut list, "G2", true);
    set_exempt(&mut list, "G2", true);
    assert_eq!(list, ["A1", "G1", "G2"]);
    set_exempt(&mut list, "G1", false);
    assert_eq!(list, ["A1", "G2"]);
}

#[test]
fn the_permission_request_explains_what_is_sent() {
    let own = OwnView {
        participation: Participation::AwaitingPermission,
        ..OwnView::default()
    };
    let page = render(Some(enabled()), own);
    assert!(
        page.contains("data-proximity-ask") && page.contains("never leaves this device"),
        "{page}"
    );
    assert!(page.contains("Opt out on this device"));
    assert!(
        !render(
            Some(enabled()),
            OwnView {
                participation: Participation::OptedOut,
                ..OwnView::default()
            }
        )
        .contains("data-proximity-ask")
    );
}

fn render_settings(status: Option<Status>, admin_view: bool) -> String {
    let mut dom = VirtualDom::new_with_props(
        |(status, user): (Option<Status>, bool)| {
            *PROXIMITY_STATUS.write() = status;
            rsx! {
                if user {
                    ProximityUserSettings {}
                } else {
                    ProximityAdminSettings { theme: ThemeConfig::default() }
                }
            }
        },
        (status, !admin_view),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn settings_flows_render_for_users_and_non_admins() {
    // Not signed in: the user section says so. The session is process
    // wide and other tests leave theirs behind, so clear it under the lock.
    crate::auth::hold_station_identity_for_test();
    crate::auth::clear_current_session();
    let page = render_settings(Some(enabled()), false);
    assert!(page.contains("Sign in to take part"), "{page}");
    // Non-administrators see the settings read-only, with the summary.
    let mut status = enabled();
    status.devices = vec![DeviceView {
        id: "a1".into(),
        name: "Bo's Pixel".into(),
        user: "bo".into(),
        platform: Platform::Android,
        state: DeviceState::Unknown,
        accuracy: None,
        reference: None,
        background: true,
        opt_out: None,
        cannot_tell: None,
        unknown_reason: None,
        ignored: None,
        last_report_ms: 0,
    }];
    let page = render_settings(Some(status.clone()), true);
    assert!(page.contains("Settings (administrator only)"), "{page}");
    assert!(page.contains("<fieldset disabled"), "{page}");
    // The devices and the summary are in the status, readable by everyone;
    // only administrators remove a device.
    let status_page = render_status(Some(status));
    assert!(
        status_page.contains("2 opted out")
            && status_page.contains("Bo&#39;s Pixel")
            && status_page.contains("unknown"),
        "{status_page}"
    );
    assert!(
        !status_page.contains(">Remove<"),
        "only administrators remove devices"
    );
    assert!(
        !status_page.contains("data-proximity-set-pad"),
        "only administrators open Station locations"
    );
    assert!(
        status_page.contains("An administrator sets it in"),
        "{status_page}"
    );
    assert!(page.contains("only warns") && !page.contains("Blocks (safest)"));
    // The exemptions offered are the station's gateable commands.
    let mut status = enabled();
    status.gateable_commands = vec!["G1".into(), "G2".into()];
    status.settings.exempt_commands = vec!["G2".into()];
    let page = render_settings(Some(status), true);
    assert!(
        page.contains("data-exempt=\"G1\"") && page.contains("data-exempt=\"G2\""),
        "{page}"
    );
    assert!(page.contains("data-proximity-auto-pause"), "{page}");
}

#[test]
fn the_explanation_comes_before_any_prompt() {
    let own = |participation, permission| OwnView {
        participation,
        permission,
        ..OwnView::default()
    };
    let waiting = own(Participation::AwaitingPermission, Permission::NotDetermined);
    assert!(show_ask(&waiting, false));
    // On desktop/web the explanation is answered once; a phone keeps
    // asking until the OS answers.
    assert_eq!(show_ask(&waiting, true), native::NATIVE_MOBILE);
    let foreground = own(Participation::Participating, Permission::Foreground);
    assert_eq!(
        show_ask(&foreground, false),
        native::NATIVE_MOBILE,
        "background upgrade on phones only"
    );
    assert!(!show_ask(&foreground, true));
    assert!(!show_ask(
        &own(Participation::OptedOut, Permission::Background),
        false
    ));
    assert!(!show_ask(
        &own(Participation::PermissionDenied, Permission::Denied),
        false
    ));
}

#[test]
fn confirm_lines_name_each_change() {
    let current = Settings::default();
    let next = Settings {
        enabled: true,
        radius_m: 300,
        exempt_commands: vec!["G1".into()],
        auto_pause_fill: false,
        ..current.clone()
    };
    let lines = settings_confirm_lines(&current, &next).join("\n");
    assert!(
        lines.contains("Turn the lock ON") && lines.contains("300 m"),
        "{lines}"
    );
    assert!(lines.contains("Radius 150 m -> 300 m"));
    assert!(lines.contains("Always allowed: G1."), "{lines}");
    assert!(lines.contains("no longer pauses"), "{lines}");
    assert!(lines.contains("logged with your name"));
}

#[test]
fn heartbeats_follow_participation() {
    let base = Report {
        v: 1,
        device_id: "d".into(),
        device_name: "n".into(),
        platform: Platform::Web,
        participating: false,
        in_range: None,
        accuracy: None,
        reference: None,
        background: false,
        opt_out: Some(OptOut::User),
        cannot_tell: None,
        seq: 1,
        sent_ms: 0,
    };
    assert!(report_due_every(None, &base, 0, 300_000));
    assert!(
        !report_due_every(Some((&base, 0)), &base, 20_000, 300_000),
        "opted out: no 15 s heartbeat"
    );
    assert!(report_due_every(Some((&base, 0)), &base, 300_000, 300_000));
    let participating = Report {
        participating: true,
        opt_out: None,
        in_range: Some(false),
        ..base.clone()
    };
    assert!(
        report_due_every(Some((&base, 0)), &participating, 1_000, HEARTBEAT_MS),
        "a change goes at once"
    );
    assert!(!report_due_every(
        Some((&participating, 0)),
        &participating,
        14_000,
        HEARTBEAT_MS
    ));
    assert!(report_due_every(
        Some((&participating, 0)),
        &participating,
        15_000,
        HEARTBEAT_MS
    ));
}

#[test]
fn location_keeps_running_without_a_reference() {
    // Field report (build 41): with no reference (now: no pad set) the
    // phone stopped location entirely, so iOS suspended it in the
    // background and it never had a fix when a reference appeared.
    let fence = Geofence {
        radius_m: 150.0,
        exit_margin_m: 30.0,
    };
    let pad = ReferencePoint::Pad(super::super::watch_companion::geodesy::LatLon::new(
        42.0, -78.0,
    ));
    let want = |native, participation, permission, reference| {
        background_want(
            native,
            participation,
            permission,
            Some(1_000),
            reference,
            &fence,
        )
    };
    assert_eq!(
        want(
            true,
            Participation::Participating,
            Permission::Background,
            ReferencePoint::None
        ),
        Background::Location(None)
    );
    assert_eq!(
        want(
            true,
            Participation::Participating,
            Permission::Foreground,
            pad
        ),
        Background::Location(Some(Fence {
            lat: 42.0,
            lon: -78.0,
            radius_m: 180.0
        }))
    );
    for (native, participation, permission) in [
        (false, Participation::Participating, Permission::Background),
        (true, Participation::OptedOut, Permission::Background),
        (
            true,
            Participation::AwaitingPermission,
            Permission::NotDetermined,
        ),
        (true, Participation::PermissionDenied, Permission::Denied),
        (true, Participation::StationOff, Permission::Background),
    ] {
        assert_eq!(
            want(native, participation, permission, pad),
            Background::Off,
            "{participation:?}"
        );
    }
}

#[test]
fn the_device_table_shows_the_station_reason() {
    let device = DeviceView {
        id: "e2d72b9eee72".into(),
        name: "rylan's iPhone".into(),
        user: "rylan".into(),
        platform: Platform::Ios,
        state: DeviceState::Unknown,
        accuracy: None,
        reference: None,
        background: true,
        opt_out: None,
        cannot_tell: Some(CannotTell::NoReference),
        unknown_reason: Some("cannot tell: no pad location set at the station".into()),
        ignored: None,
        last_report_ms: 0,
    };
    let mut dom = VirtualDom::new_with_props(
        |devices: Vec<DeviceView>| rsx! { DeviceTable { devices, admin: false } },
        vec![device],
    );
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("data-proximity-unknown-reason"), "{html}");
    assert!(
        html.contains("no pad location set at the station"),
        "{html}"
    );
}

#[test]
fn background_location_only_while_the_station_answers_and_this_device_takes_part() {
    // docs/proximity-lock.md, "In the background": background location (the
    // only thing that keeps the app running in the background) needs a
    // participating, signed-in device with a granted permission and a
    // station that has the lock on and answered within 30 minutes.
    let fence = Geofence {
        radius_m: 150.0,
        exit_margin_m: 30.0,
    };
    let pad = ReferencePoint::Pad(super::super::watch_companion::geodesy::LatLon::new(
        42.0, -78.0,
    ));
    let want = |participation, heard| {
        background_want(
            true,
            participation,
            Permission::Background,
            heard,
            pad,
            &fence,
        )
    };
    assert!(matches!(
        want(Participation::Participating, Some(0)),
        Background::Location(Some(_))
    ));
    assert!(matches!(
        want(
            Participation::Participating,
            Some(STATION_SILENT_STOP_MS - 1)
        ),
        Background::Location(Some(_))
    ));
    // No station answer yet in this process (just launched, no station).
    assert_eq!(want(Participation::Participating, None), Background::Off);
    // The station went silent: reports cannot reach it.
    assert_eq!(
        want(Participation::Participating, Some(STATION_SILENT_STOP_MS)),
        Background::Off
    );
    // Signed out, opted out, the lock off at the station.
    for participation in [
        Participation::SignedOut,
        Participation::OptedOut,
        Participation::StationOff,
        Participation::PermissionDenied,
        Participation::Unsupported,
        Participation::AwaitingPermission,
    ] {
        assert_eq!(
            want(participation, Some(0)),
            Background::Off,
            "{participation:?}"
        );
    }
}

#[test]
fn the_reporter_applies_its_first_decision_and_stops_location_with_the_runtime() {
    // The first tick always tells the native layer (a fresh process must
    // not assume something is or is not running), and unmounting the
    // runtime (sign-out, leaving the dashboard) turns background location
    // off instead of leaving it running without a reporter.
    let source = include_str!("../proximity_lock_view.rs");
    assert!(source.contains("background: None,"));
    assert!(source.contains("!r.background.is_some_and(|b| b.same_as(&want, 25.0))"));
    assert!(source.contains("use_drop(|| native::set_background(Background::Off));"));
    assert!(!source.contains("take_wake"), "no OS wake-ups are used");
}

/// Stale is warn only: a participating device without a current fix is not
/// a silent unlock on that device. After a short grace it shows a warning
/// that the station cannot tell and does not block; a current fix clears it.
#[test]
fn a_device_without_a_current_fix_warns_on_screen() {
    let t0 = 1_700_000_000_000;
    // A run of "no fix" keeps its start; a fix (or not taking part) ends it.
    let since = no_fix_since(None, Some(Err(Unknown::NoFix)), t0);
    assert_eq!(since, Some(t0));
    assert_eq!(
        no_fix_since(since, Some(Err(Unknown::NoFix)), t0 + 60_000),
        Some(t0)
    );
    assert_eq!(no_fix_since(since, Some(Ok(false)), t0 + 61_000), None);
    assert_eq!(
        no_fix_since(since, Some(Err(Unknown::NoReference)), t0 + 61_000),
        None
    );
    assert_eq!(no_fix_since(since, None, t0 + 61_000), None);
    let own = OwnView {
        participation: Participation::Participating,
        permission: Permission::Background,
        result: Some(Err(Unknown::NoFix)),
        location_warning: true,
        ..OwnView::default()
    };
    let text = own_location_warning(&own).expect("warning");
    assert!(
        text.contains("no current location fix") && text.contains("does not block"),
        "{text}"
    );
    let page = render(Some(enabled()), own.clone());
    assert!(page.contains("data-proximity-own-stale"), "{page}");
    // Not before the grace, and not on a device that does not take part.
    let fresh = OwnView {
        location_warning: false,
        ..own.clone()
    };
    assert_eq!(own_location_warning(&fresh), None);
    assert!(!render(Some(enabled()), fresh).contains("data-proximity-own-stale"));
    let opted_out = OwnView {
        participation: Participation::OptedOut,
        ..own
    };
    assert_eq!(own_location_warning(&opted_out), None);
}

#[test]
fn a_device_that_stops_reporting_only_warns_and_there_is_no_block_choice() {
    // Rylan 2026-12-24: an offline phone never blocks arming, fill or Launch.
    let page = render_settings(Some(enabled()), true);
    assert!(!page.contains("gs26-proximity-stale"), "{page}");
    assert!(!page.contains("Blocks (safest)"), "{page}");
    assert!(page.contains("data-proximity-stale-warn-only"), "{page}");
    assert!(page.contains("only warns"), "{page}");
}

#[test]
fn the_stale_warning_goes_away_with_the_station_status_that_drops_it() {
    // The warning is the station's live status: the next status without it
    // (the phone reported again) clears it; nothing keeps it on screen.
    let mut status = enabled();
    status.warning = Some("Proximity lock: 1 participating device not reporting (Bo's Pixel); unknown devices only warn".into());
    assert_eq!(LockState::of(Some(&status)).key(), "warning");
    status.warning = None;
    assert_eq!(LockState::of(Some(&status)).key(), "clear");
}

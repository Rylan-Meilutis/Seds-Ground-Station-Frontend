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

#[test]
fn the_banner_shows_the_lock_the_override_and_the_indicator() {
    assert!(!render(None, OwnView::default()).contains("data-proximity-banner"));
    let quiet = render(Some(enabled()), OwnView::default());
    assert!(
        quiet.contains("data-proximity-banner=\"indicator\"") && quiet.contains("2 opted out"),
        "{quiet}"
    );
    let active = Status {
        active: true,
        condition: true,
        reason: Some("Proximity lock: 1 person within 150 m of the rocket (Alex's iPhone)".into()),
        ..enabled()
    };
    let page = render(Some(active.clone()), OwnView::default());
    assert!(
        page.contains("PROXIMITY LOCK")
            && page.contains("1 person within 150 m of the rocket (Alex&#39;s iPhone)"),
        "{page}"
    );
    assert!(page.contains("safing is not"));
    let overridden = Status {
        active: false,
        override_view: Some(OverrideView {
            by: "admin".into(),
            reason: "pad crew".into(),
            expires_ms: i64::MAX / 2,
            remaining_s: 0,
        }),
        ..active
    };
    let page = render(Some(overridden), OwnView::default());
    assert!(
        page.contains("PROXIMITY LOCK OVERRIDDEN") && page.contains("pad crew"),
        "{page}"
    );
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
                    ProximityUserSettings { theme: ThemeConfig::default() }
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
        last_report_ms: 0,
    }];
    let page = render_settings(Some(status), true);
    assert!(page.contains("Settings (administrator only)"), "{page}");
    assert!(page.contains("<fieldset disabled"), "{page}");
    assert!(
        page.contains("2 opted out") && page.contains("Bo&#39;s Pixel") && page.contains("unknown"),
        "{page}"
    );
    assert!(
        !page.contains(">Remove<"),
        "only administrators remove devices"
    );
    assert!(page.contains("Warns (recommended)") && page.contains("Blocks (safest)"));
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
        stale_policy: StalePolicy::Block,
        ..current
    };
    let lines = settings_confirm_lines(&current, &next).join("\n");
    assert!(
        lines.contains("Turn the lock ON") && lines.contains("300 m"),
        "{lines}"
    );
    assert!(lines.contains("Radius 150 m -> 300 m"));
    assert!(lines.contains("BLOCK until"));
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
    // Field report (build 41): with no rocket fix and no launch site the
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
        background_want(native, participation, permission, reference, &fence)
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
        unknown_reason: Some(
            "cannot tell: no fresh rocket GPS fix and no launch site configured at the station"
                .into(),
        ),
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
        html.contains("no launch site configured at the station"),
        "{html}"
    );
}

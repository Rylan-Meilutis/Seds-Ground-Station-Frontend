use super::*;

#[test]
fn media_tabs_roundtrip_and_customization_hides_optional_tools() {
    let layout: LayoutConfig = serde_json::from_str(include_str!(
        "../../../docs/api-examples/layout.minimal.json"
    ))
    .unwrap();
    for tab in [MainTab::VoiceChat, MainTab::Media, MainTab::StreamManager] {
        assert!(main_tab_from_str(main_tab_to_str(tab)) == tab);
    }
    let customization = DashboardCustomization {
        order: vec!["my-dashboard".into(), "mission".into()],
        hidden: vec!["crew-voice".into(), "media".into(), "state".into()],
        ..Default::default()
    };
    let viewer = auth::PageAccess::from_session(&viewer_session());
    let tabs = configured_main_tabs(&layout, false, None, &customization, viewer);
    assert!(tabs[0] == MainTab::State);
    assert!(tabs[1] == MainTab::Mission);
    assert!(!tabs.contains(&MainTab::VoiceChat));
    assert!(!tabs.contains(&MainTab::Media));
    let editor_tabs = _ordered_available_main_tabs(&layout, false, None, &customization, viewer);
    assert!(editor_tabs[0] == MainTab::State);
    assert!(editor_tabs[1] == MainTab::Mission);
    assert!(
        !editor_tabs.contains(&MainTab::Media),
        "Customization cannot grant camera permissions"
    );
}

#[test]
fn every_page_starts_on_and_old_layout_fields_are_ignored() {
    let fresh = DashboardCustomization::default();
    for tab in [
        MainTab::State,
        MainTab::Actions,
        MainTab::Data,
        MainTab::Map,
        MainTab::Checklists,
        MainTab::Warnings,
        MainTab::Mission,
        MainTab::RawStreams,
        MainTab::NetworkTopology,
        MainTab::Detailed,
        MainTab::LiveDiagrams,
        MainTab::FlightReview,
        MainTab::Simulator,
        MainTab::FlightForge,
    ] {
        assert!(!fresh.is_hidden(tab), "{} starts on", main_tab_to_str(tab));
    }
    // A layout saved by a build with the More menu: its top-bar list,
    // off-by-default list and version are ignored; only `hidden` hides.
    let saved: DashboardCustomization = serde_json::from_str(
        r#"{"order":["map","state"],"hidden":["errors"],"primary":["state","map"],"shown":["raw-streams"],"version":1}"#,
    )
    .unwrap();
    assert_eq!(saved.order, ["map", "state"]);
    assert!(saved.is_hidden(MainTab::Errors));
    assert!(!saved.is_hidden(MainTab::NetworkTopology) && !saved.is_hidden(MainTab::Checklists));
    // Turning a page back on sticks.
    let mut next = saved.clone();
    next.show(MainTab::Errors);
    assert!(!next.is_hidden(MainTab::Errors));
    let roundtrip: DashboardCustomization =
        serde_json::from_str(&serde_json::to_string(&next).unwrap()).unwrap();
    assert_eq!(roundtrip, next);
    // The dashboard can never be hidden.
    let odd = DashboardCustomization {
        hidden: vec!["state".into()],
        ..Default::default()
    };
    assert!(!odd.is_hidden(MainTab::State));
}

#[test]
fn replay_renames_the_page_and_preserves_old_layouts() {
    // Page titles read the current language from a Dioxus global signal.
    VirtualDom::new(|| rsx! {}).in_runtime(check_replay_labels);
}

fn check_replay_labels() {
    let mut layout: LayoutConfig = serde_json::from_str(include_str!(
        "../../../docs/api-examples/layout.minimal.json"
    ))
    .unwrap();
    let tab = MainTab::Vehicle;
    let expected = default_main_tab_label(tab);
    assert!(["Replay", "Repetición", "Relecture"].contains(&expected.as_str()));
    assert_eq!(main_tab_to_str(tab), "replay");
    for id in ["vehicle", "3d-replay", "replay"] {
        assert!(main_tab_from_str(id) == tab);
        layout.main_tabs = vec!["state".into(), id.into()];
        layout
            .branding
            .tab_labels
            .insert(id.into(), "Old title".into());
        layout.validate().unwrap();
        assert_eq!(main_tab_label(&layout, tab), expected);
        assert!(layout_main_tab_enabled(&layout, tab));
        let mut personal = DashboardCustomization {
            hidden: vec![id.into(), "custom".into()],
            ..Default::default()
        };
        assert!(personal.is_hidden(tab));
        personal.show(tab);
        assert_eq!(personal.hidden, ["custom"]);
    }
    layout.main_tabs = vec!["vehicle".into(), "replay".into()];
    let viewer = auth::PageAccess::from_session(&viewer_session());
    let tabs = available_main_tabs(&layout, false, None, viewer);
    assert_eq!(tabs.iter().filter(|&&item| item == tab).count(), 1);
}

fn viewer_session() -> auth::SessionStatus {
    auth::SessionStatus {
        authenticated: true,
        permissions: auth::Permissions {
            view_data: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn every_saved_page_obeys_the_same_signed_out_viewer_and_admin_rules() {
    let viewer = viewer_session();
    let guest = auth::SessionStatus {
        authenticated: false,
        anonymous: true,
        ..viewer.clone()
    };
    let admin = auth::SessionStatus {
        roles: vec!["admin".into()],
        permissions: auth::Permissions::default(),
        ..viewer.clone()
    }
    .with_role_authority();
    let profiles = [&guest, &viewer, &admin].map(auth::PageAccess::from_session);
    let everyone = [true, true, true];
    let signed_in = [false, true, true];
    let restricted = [false, false, true];
    for (id, expected) in [
        ("state", everyone),
        ("my-dashboard", everyone),
        ("connection-status", everyone),
        ("detailed", everyone),
        ("network-topology", everyone),
        ("map", everyone),
        ("checklists", signed_in),
        ("actions", restricted),
        ("firmware-update", restricted),
        ("calibration", restricted),
        ("mission", everyone),
        ("live-stream", everyone),
        ("crew-voice", restricted),
        ("media", restricted),
        ("stream-manager", restricted),
        ("vehicle", everyone),
        ("replay", everyone),
        ("messages", everyone),
        ("notifications", everyone),
        ("warnings", everyone),
        ("errors", everyone),
        ("data", everyone),
        ("data-export", everyone),
        ("sequence-history", everyone),
        ("live-diagrams", everyone),
        ("system-overview", everyone),
        ("raw-streams", everyone),
        ("flight-review", everyone),
        ("simulator", everyone),
        ("flightforge", everyone),
    ] {
        let tab = main_tab_from_str(id);
        let canonical = match id {
            "vehicle" => "replay",
            "system-overview" => "live-diagrams",
            "live-stream" => "mission",
            "my-dashboard" => "state",
            other => other,
        };
        assert_eq!(main_tab_to_str(tab), canonical);
        assert_eq!(
            profiles.map(|grants| page_allowed(tab, grants)),
            expected,
            "{id}"
        );
    }
}

#[test]
fn additional_grants_enable_only_the_corresponding_pages() {
    let allows = |status: &auth::SessionStatus, tab| {
        page_allowed(tab, auth::PageAccess::from_session(status))
    };
    let mut viewer = viewer_session();
    viewer.permissions.voice_transmit = true;
    assert!(allows(&viewer, MainTab::VoiceChat));
    assert!(!allows(&viewer, MainTab::Media));
    viewer.permissions.camera_publish = true;
    assert!(allows(&viewer, MainTab::Media));
    assert!(!allows(&viewer, MainTab::StreamManager));
    viewer.permissions.camera_publish = false;
    viewer.roles = vec!["stream_master".into()];
    assert!(allows(&viewer, MainTab::StreamManager));
    assert!(allows(&viewer, MainTab::Media));
    viewer.roles = vec!["stream_viewer".into()];
    assert!(!allows(&viewer, MainTab::StreamManager));
    assert!(!allows(&viewer, MainTab::Media));
    viewer.roles.clear();
    viewer.permissions.send_commands = true;
    viewer.allowed_commands = vec!["FirmwareUpdate".into()];
    assert!(allows(&viewer, MainTab::FirmwareUpdate));
    viewer.allowed_commands = vec!["Unrelated".into()];
    assert!(!allows(&viewer, MainTab::FirmwareUpdate));
    assert!(!allows(&viewer, MainTab::Calibration));
    viewer.can_view_calibration = Some(true);
    assert!(allows(&viewer, MainTab::Calibration));
    viewer.can_view_calibration = Some(false);
    assert!(!allows(&viewer, MainTab::Calibration));
}

#[test]
fn checklist_read_requires_both_identity_and_data_but_no_signoff_privilege() {
    let mut viewer = viewer_session();
    for authenticated in [false, true] {
        for anonymous in [false, true] {
            for view_data in [false, true] {
                for sign in [false, true] {
                    viewer.anonymous = anonymous;
                    viewer.authenticated = authenticated;
                    viewer.permissions.view_data = view_data;
                    viewer.permissions.sign_checklists = sign;
                    let access = auth::PageAccess::from_session(&viewer);
                    assert_eq!(
                        page_allowed(MainTab::Checklists, access),
                        authenticated && !anonymous && view_data
                    );
                    for tab in [
                        MainTab::SequenceHistory,
                        MainTab::RawStreams,
                        MainTab::LiveDiagrams,
                        MainTab::FlightReview,
                        MainTab::Simulator,
                        MainTab::FlightForge,
                    ] {
                        assert_eq!(
                            page_allowed(tab, access),
                            view_data,
                            "{}",
                            main_tab_to_str(tab)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn layout_and_customization_cannot_add_an_ungranted_checklist() {
    let mut layout: LayoutConfig = serde_json::from_str(include_str!(
        "../../../docs/api-examples/layout.minimal.json"
    ))
    .unwrap();
    let viewer = viewer_session();
    let guest = auth::PageAccess::from_session(&auth::SessionStatus {
        authenticated: false,
        anonymous: true,
        ..viewer.clone()
    });
    let viewer = auth::PageAccess::from_session(&viewer);
    let preferences = DashboardCustomization {
        order: vec!["checklists".into(), "checklists".into()],
        ..Default::default()
    };
    for ids in [
        vec![],
        vec!["checklists".to_owned(), "checklists".to_owned()],
    ] {
        layout.main_tabs = ids;
        // A grant arriving and then going away must take effect without a
        // change to the saved layout or the user's preferences.
        for (access, expected) in [(guest, 0), (viewer, 1), (guest, 0)] {
            for tabs in [
                configured_main_tabs(&layout, false, None, &preferences, access),
                available_main_tabs(&layout, false, None, access),
                _ordered_available_main_tabs(&layout, false, None, &preferences, access),
            ] {
                assert_eq!(
                    tabs.iter().filter(|t| **t == MainTab::Checklists).count(),
                    expected
                );
                assert!(tabs.first() == Some(&MainTab::State));
            }
        }
    }
}

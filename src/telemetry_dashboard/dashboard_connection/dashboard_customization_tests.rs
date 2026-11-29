use super::*;

#[test]
fn media_tabs_roundtrip_and_customization_hides_optional_tools() {
    let layout: LayoutConfig = serde_json::from_str(include_str!(
        "../../../docs/api-examples/layout.minimal.json"
    ))
    .unwrap();
    for tab in [MainTab::VoiceChat, MainTab::Media, MainTab::StreamManager] {
        assert!(_main_tab_from_str(_main_tab_to_str(tab)) == tab);
    }
    let customization = DashboardCustomization {
        order: vec!["my-dashboard".into(), "mission".into()],
        hidden: vec!["crew-voice".into(), "media".into(), "state".into()],
        ..Default::default()
    };
    let tabs = _configured_main_tabs(&layout, false, None, &customization);
    assert!(tabs[0] == MainTab::State);
    assert!(tabs[1] == MainTab::Mission);
    assert!(!tabs.contains(&MainTab::VoiceChat));
    assert!(!tabs.contains(&MainTab::Media));
    let editor_tabs = _ordered_available_main_tabs(&layout, false, None, &customization);
    assert!(editor_tabs[0] == MainTab::State);
    assert!(editor_tabs[1] == MainTab::Mission);
    assert!(
        !editor_tabs.contains(&MainTab::Media),
        "Customization cannot grant camera permissions"
    );
}

#[test]
fn fresh_layouts_start_small_and_saved_layouts_keep_their_pages() {
    let fresh = DashboardCustomization::default();
    for tab in [
        MainTab::State,
        MainTab::Actions,
        MainTab::Data,
        MainTab::Map,
    ] {
        assert!(fresh.is_primary(tab) && !fresh.is_hidden(tab));
    }
    for tab in [MainTab::Checklists, MainTab::Warnings, MainTab::Mission] {
        assert!(
            !fresh.is_primary(tab) && !fresh.is_hidden(tab),
            "{} is under More",
            _main_tab_to_str(tab)
        );
    }
    for tab in [
        MainTab::RawStreams,
        MainTab::NetworkTopology,
        MainTab::Detailed,
        MainTab::LiveDiagrams,
    ] {
        assert!(fresh.is_hidden(tab), "{} starts off", _main_tab_to_str(tab));
    }
    // A layout saved before this change has no version: nothing new is hidden.
    let legacy: DashboardCustomization =
        serde_json::from_str(r#"{"order":["map","state"],"hidden":["errors"]}"#).unwrap();
    assert_eq!(legacy.version, 0);
    assert!(!legacy.is_hidden(MainTab::RawStreams) && !legacy.is_hidden(MainTab::NetworkTopology));
    assert!(legacy.is_hidden(MainTab::Errors));
    assert!(legacy.is_primary(MainTab::Map) && !legacy.is_primary(MainTab::Checklists));
    // Turning an off-by-default page on sticks.
    let mut next = fresh.clone();
    next.show(MainTab::RawStreams);
    assert!(!next.is_hidden(MainTab::RawStreams));
    let roundtrip: DashboardCustomization =
        serde_json::from_str(&serde_json::to_string(&next).unwrap()).unwrap();
    assert_eq!(roundtrip, next);
    // The dashboard can never be hidden or leave the top bar.
    let odd = DashboardCustomization {
        hidden: vec!["state".into()],
        primary: vec!["map".into()],
        ..Default::default()
    };
    assert!(!odd.is_hidden(MainTab::State) && odd.is_primary(MainTab::State));
}

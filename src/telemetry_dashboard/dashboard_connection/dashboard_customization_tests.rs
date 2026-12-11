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
    let tabs = configured_main_tabs(&layout, false, None, &customization);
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

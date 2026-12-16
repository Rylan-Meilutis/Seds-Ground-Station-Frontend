use super::*;
fn ids(tabs: Vec<MainTab>) -> Vec<&'static str> {
    tabs.into_iter().map(main_tab_to_str).collect()
}
#[test]
fn distinct_configured_views_and_mobile_single_pane() {
    let available = [MainTab::Data, MainTab::Actions, MainTab::Map];
    assert_eq!(
        ids(resolve(MainTab::Data, "actions", &available, true)),
        ["data", "actions"]
    );
    assert_eq!(
        ids(resolve(MainTab::Actions, "actions", &available, true)),
        ["actions", "data"]
    );
    assert_eq!(
        ids(resolve(MainTab::Data, "actions", &available, false)),
        ["data"]
    );
}
#[test]
fn losing_a_checklist_grant_blocks_both_saved_panes_on_resize() {
    let available = [MainTab::State, MainTab::Data];
    for wide in [false, true] {
        let primary = resolve(MainTab::Checklists, "data", &available, wide);
        assert!(primary[0] == MainTab::State);
        assert!(!primary.contains(&MainTab::Checklists));
        let secondary = resolve(MainTab::Data, "checklists", &available, wide);
        assert!(secondary[0] == MainTab::Data);
        assert!(!secondary.contains(&MainTab::Checklists));
    }
}

#[test]
fn permission_or_configuration_removal_never_mounts_retired_secondary() {
    assert_eq!(
        ids(resolve(
            MainTab::Data,
            "actions",
            &[MainTab::Data, MainTab::Map],
            true
        )),
        ["data", "map"]
    );
    assert_eq!(
        ids(resolve(MainTab::Actions, "data", &[MainTab::Data], true)),
        ["data"]
    );
}
#[test]
fn singleton_editors_stay_out_of_secondary_and_commands_can_sit_beside_any_data_view() {
    assert_eq!(
        ids(resolve(
            MainTab::State,
            "actions",
            &[MainTab::State, MainTab::Actions, MainTab::Data],
            true
        )),
        ["state", "actions"]
    );
    assert_eq!(
        ids(resolve(
            MainTab::Actions,
            "checklists",
            &[MainTab::Actions, MainTab::Checklists, MainTab::Data],
            true
        )),
        ["actions", "checklists"]
    );
    assert_eq!(
        ids(resolve(
            MainTab::Data,
            "calibration",
            &[MainTab::Data, MainTab::Calibration],
            true
        )),
        ["data"]
    );
}

#[test]
fn reverse_duplicate_prefers_actions_over_an_earlier_configured_connection_view() {
    let available = [
        MainTab::State,
        MainTab::ConnectionStatus,
        MainTab::Actions,
        MainTab::Data,
    ];
    assert_eq!(
        ids(resolve(MainTab::Data, "data", &available, true)),
        ["data", "actions"]
    );
}

#[test]
fn choosing_the_second_view_as_first_swaps_instead_of_dropping_the_first() {
    let available = [MainTab::Actions, MainTab::Map, MainTab::Data];
    let shown = [MainTab::Actions, MainTab::Map];
    let secondary = secondary_choice(&shown, MainTab::Map, "map");
    assert_eq!(secondary, "actions");
    assert_eq!(
        ids(resolve(MainTab::Map, &secondary, &available, true)),
        ["map", "actions"]
    );
    // An unrelated first-pane choice keeps the saved second pane.
    assert_eq!(secondary_choice(&shown, MainTab::Data, "map"), "map");
    assert_eq!(
        secondary_choice(&[MainTab::Map], MainTab::Map, "map"),
        "map"
    );
}

#[test]
fn a_late_wide_layout_keeps_the_requested_replay() {
    let available = [MainTab::State, MainTab::Data, MainTab::Vehicle];
    assert!(restore_primary(MainTab::Vehicle, "data", &available).is_none());
    assert!(restore_primary(MainTab::State, "vehicle", &available) == Some(MainTab::Vehicle));
    assert!(restore_primary(MainTab::Data, "replay", &available) == Some(MainTab::Vehicle));
    assert!(restore_primary(MainTab::State, "data", &available) == Some(MainTab::Data));
    assert!(restore_primary(MainTab::Data, "replay", &available[..2]).is_none());
}

#[test]
fn replay_never_shares_a_dashboard_split_with_live_pages() {
    for live in [
        MainTab::Data,
        MainTab::Actions,
        MainTab::Map,
        MainTab::State,
    ] {
        let pages = [live, MainTab::Vehicle];
        assert!(!split_primary(MainTab::Vehicle));
        assert_eq!(
            ids(resolve(
                MainTab::Vehicle,
                main_tab_to_str(live),
                &pages,
                true
            )),
            ["replay"]
        );
        for saved in ["vehicle", "replay", "3d-replay"] {
            assert_eq!(
                ids(resolve(live, saved, &pages, true)),
                [main_tab_to_str(live)]
            );
        }
    }
}

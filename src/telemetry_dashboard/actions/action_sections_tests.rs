//! Section arrangement from the profiles the backend serves
//! (contract fixture `station-modes/snapshot`): each mode keeps exactly the
//! order, defaults and Ground test placement it had when the UI still kept
//! per-mode tables, and a mode the UI has never heard of follows its profile.
use super::*;
use crate::telemetry_dashboard::mode_profile::test_support;

fn served(id: &str) -> OperatingMode {
    OperatingMode::new(id, test_support::served(id))
}
fn normal() -> OperatingMode {
    served("normal")
}
fn hitl() -> OperatingMode {
    served("hitl")
}
fn test_fire() -> OperatingMode {
    served("test_fire")
}
fn testing() -> OperatingMode {
    served("testing")
}
fn igt() -> OperatingMode {
    served("integrated_ground_test")
}
fn all_modes() -> [OperatingMode; 5] {
    [normal(), hitl(), test_fire(), testing(), igt()]
}

fn present(sections: &[ActionSection]) -> BTreeSet<ActionSection> {
    sections.iter().copied().collect()
}

fn every_section() -> BTreeSet<ActionSection> {
    ActionSection::ALL
        .iter()
        .copied()
        .filter(|s| *s != ActionSection::Safety)
        .collect()
}

fn order(mode: &OperatingMode, sections: &BTreeSet<ActionSection>) -> Vec<ActionSection> {
    arrange(mode, sections)
        .into_iter()
        .map(|(section, _)| section)
        .collect()
}

#[test]
fn every_served_mode_lists_each_section_once_and_never_safety() {
    for mode in all_modes() {
        let listed: Vec<_> = mode.sections().map(|(s, _)| s).collect();
        let unique: BTreeSet<_> = listed.iter().copied().collect();
        assert_eq!(unique.len(), listed.len(), "{mode:?} lists a section twice");
        assert!(!unique.contains(&ActionSection::Safety));
        for section in ActionSection::ALL {
            if section == ActionSection::GroundTest {
                assert_eq!(
                    unique.contains(&section),
                    mode.profile.ground_test == GroundTest::Always,
                    "{mode:?}"
                );
            } else if !matches!(section, ActionSection::Safety | ActionSection::Other) {
                assert!(unique.contains(&section), "{mode:?} omits {section:?}");
            }
        }
    }
}

#[test]
fn modes_lead_with_their_relevant_sections() {
    use ActionSection::*;
    let all = every_section();
    assert_eq!(
        order(&test_fire(), &all)[..5],
        [Safety, Sequences, FillSystem, Recovery, FlightComputer]
    );
    assert_eq!(
        order(&normal(), &all)[..7],
        [
            Safety,
            Sequences,
            FlightComputer,
            FillSystem,
            AvBay,
            Recovery,
            Testing
        ]
    );
    // Test fire: FC and AV bay start closed, after the fire-relevant groups.
    for (section, open) in &arrange(&test_fire(), &all) {
        assert_eq!(
            *open,
            !matches!(section, FlightComputer | AvBay | Testing),
            "{section:?}"
        );
    }
    // Normal: only the simulator controls start closed.
    for (section, open) in &arrange(&normal(), &all) {
        assert_eq!(*open, *section != Testing, "{section:?}");
    }
    // HITL: every section, open.
    let hitl = arrange(&hitl(), &all);
    assert_eq!(
        hitl.len(),
        ActionSection::ALL.len() - 1,
        "every section but Ground test"
    );
    assert!(hitl.iter().all(|(_, open)| *open));
    assert_eq!(
        order(&testing(), &all),
        [
            Safety,
            Testing,
            Sequences,
            FlightComputer,
            FillSystem,
            AvBay,
            Recovery,
            Other
        ]
    );
    assert!(arrange(&testing(), &all).iter().all(|(_, open)| *open));
}

#[test]
fn ground_test_leads_in_igt_and_is_absent_elsewhere() {
    use ActionSection::*;
    let all = every_section();
    let igt_order = arrange(&igt(), &all);
    assert_eq!(igt_order[0], (Safety, true), "Abort still leads");
    assert_eq!(
        igt_order[1],
        (GroundTest, true),
        "Ground test first after Abort, open"
    );
    assert_eq!(
        order(&igt(), &all)[..6],
        [
            Safety,
            GroundTest,
            Sequences,
            FillSystem,
            FlightComputer,
            AvBay
        ],
        "fill/fire like a test fire, AV bay like flight"
    );
    assert_eq!(
        *igt_order.iter().find(|(s, _)| *s == Testing).unwrap(),
        (Testing, false)
    );
    for mode in [normal(), hitl(), test_fire(), testing()] {
        assert!(!order(&mode, &all).contains(&GroundTest), "{mode:?}");
    }
    assert_eq!(GroundTest.label(), "Ground test");
    let parsed: ActionSection = serde_json::from_value(serde_json::json!("ground_test")).unwrap();
    assert_eq!(
        parsed, GroundTest,
        "backend ControlSection::GroundTest in snake_case"
    );
}

#[test]
fn ground_test_section_follows_igt_active_in_hitl() {
    use ActionSection::*;
    let all = every_section();
    let none = BTreeSet::new();
    // IGT: shown even with no ground-test control in the layout.
    assert_eq!(
        arrange_for(&igt(), &none, false),
        [(Safety, true), (GroundTest, true)]
    );
    // HITL with the replay on: leads, open.
    let on = arrange_for(&hitl(), &all, true);
    assert_eq!(on[1], (GroundTest, true));
    assert_eq!(on.iter().filter(|(s, _)| *s == GroundTest).count(), 1);
    // HITL with it off: last and closed, for the setting.
    let off = arrange_for(&hitl(), &all, false);
    assert_eq!(*off.last().unwrap(), (GroundTest, false));
    assert_eq!(off.iter().filter(|(s, _)| *s == GroundTest).count(), 1);
    assert!(ground_test_controls_shown(&igt(), false));
    assert!(
        ground_test_controls_shown(&hitl(), true) && !ground_test_controls_shown(&hitl(), false)
    );
    for mode in [normal(), test_fire(), testing()] {
        assert!(!ground_test_controls_shown(&mode, true));
        for igt_active in [false, true] {
            assert!(
                !arrange_for(&mode, &all, igt_active)
                    .iter()
                    .any(|(s, _)| *s == GroundTest),
                "{mode:?}"
            );
        }
    }
}

#[test]
fn a_mode_the_ui_does_not_know_follows_its_served_profile() {
    use ActionSection::*;
    let all = every_section();
    // A new station mode: its id means nothing here, its properties decide.
    let bench = OperatingMode::from_snapshot(&serde_json::json!({
        "effective_mode": "cold_flow_bench",
        "mode_profile": {"label": "Cold-flow bench", "ground_test": "with_replay",
            "ground_test_settings": ["hitl_replay"], "primary_interlocks": true,
            "action_sections": [{"section": "fill_system", "open": true},
                {"section": "testing", "open": false}, {"section": "sequences", "open": true}]}
    }))
    .unwrap();
    assert_eq!(bench.id(), "cold_flow_bench");
    assert_eq!(
        arrange_for(
            &bench,
            &present(&[Sequences, FillSystem, Testing, AvBay]),
            false
        ),
        [
            (Safety, true),
            (FillSystem, true),
            (Testing, false),
            (Sequences, true),
            (AvBay, true),
            (GroundTest, false)
        ]
    );
    assert_eq!(arrange_for(&bench, &all, true)[1], (GroundTest, true));
    assert!(ground_test_controls_shown(&bench, true) && !ground_test_controls_shown(&bench, false));
    // The same id with an "always" profile shows Ground test always, and an
    // existing id with a "never" profile never does: only the profile counts.
    let mut always = bench.clone();
    always.profile.ground_test = super::GroundTest::Always;
    assert_eq!(
        arrange_for(&always, &BTreeSet::new(), false)[1],
        (GroundTest, true)
    );
    let mut igt_never = igt();
    igt_never.profile.ground_test = super::GroundTest::Never;
    assert!(!order(&igt_never, &all).contains(&GroundTest));
    assert!(!ground_test_controls_shown(&igt_never, true));
    // An effective mode with no served profile is not a mode this page can
    // arrange; it falls back to the last mode or the unknown-mode order.
    assert_eq!(
        OperatingMode::from_snapshot(&serde_json::json!({"effective_mode": "hitl"})),
        None
    );
}

#[test]
fn empty_sections_are_hidden_but_safety_always_shows_first() {
    use ActionSection::*;
    assert_eq!(order(&normal(), &BTreeSet::new()), [Safety]);
    assert_eq!(
        order(
            &test_fire(),
            &present(&[FlightComputer, FillSystem, Sequences])
        ),
        [Safety, Sequences, FillSystem, FlightComputer]
    );
    // A control with no known section still shows, open, at the end.
    let with_other = arrange(&normal(), &present(&[Other, FillSystem]));
    assert_eq!(
        with_other,
        [(Safety, true), (FillSystem, true), (Other, true)]
    );
    for mode in all_modes() {
        for section in ActionSection::ALL {
            let shown = order(&mode, &present(&[section]));
            assert_eq!(shown[0], Safety);
            if section == GroundTest && mode.profile.ground_test != super::GroundTest::Always {
                assert!(!shown.contains(&section), "{mode:?} shows Ground test");
            } else {
                assert!(shown.contains(&section), "{mode:?} drops {section:?}");
            }
        }
    }
}

#[test]
fn safety_is_never_collapsed_even_by_a_stored_choice() {
    let user = Some("safety-test");
    let mode = normal();
    assert!(is_open(ActionSection::Safety, false, Some(false), false));
    super::super::remembered_details::save(
        &section_id(user, mode.id(), ActionSection::Safety),
        false,
    );
    assert_eq!(explicit(user, mode.id(), ActionSection::Safety), None);
    toggle(user, mode.id(), ActionSection::Safety, true);
    assert_eq!(explicit(user, mode.id(), ActionSection::Safety), None);
    assert!(!ActionSection::Safety.collapsible());
    assert!(
        ActionSection::ALL
            .iter()
            .filter(|s| !s.collapsible())
            .eq([&ActionSection::Safety])
    );
    // A served profile listing Safety cannot move it from the top.
    let mut odd = normal();
    odd.profile.action_sections.insert(
        0,
        SectionDefault {
            section: ActionSection::Safety,
            open: false,
        },
    );
    assert_eq!(
        arrange(&odd, &every_section())[0],
        (ActionSection::Safety, true)
    );
    assert_eq!(
        arrange(&odd, &every_section())
            .iter()
            .filter(|(s, _)| *s == ActionSection::Safety)
            .count(),
        1
    );
}

#[test]
fn an_active_section_is_never_collapsed_by_defaults() {
    use ActionSection::FillSystem;
    // Default closed, but a QD retraction is running: shown open.
    assert!(is_open(FillSystem, false, None, true));
    assert!(!is_open(FillSystem, false, None, false));
    // The operator's own collapse stands; the header badge still signals.
    assert!(!is_open(FillSystem, true, Some(false), true));
    let mut summary = SectionSummary::default();
    summary.add(ControlActivity {
        enabled: true,
        ..Default::default()
    });
    assert!(!summary.active());
    assert_eq!(summary.badge(), None);
    summary.add(ControlActivity {
        busy: true,
        ..Default::default()
    });
    assert!(summary.active());
    assert_eq!(summary.badge(), Some("In progress"));
    summary.add(ControlActivity {
        attention: true,
        ..Default::default()
    });
    assert_eq!(summary.badge(), Some("Attention"));
    assert_eq!(summary.count_label(), "1 of 3 enabled");
    let prompted = SectionSummary {
        prompt: true,
        ..Default::default()
    };
    assert!(prompted.active());
    assert_eq!(prompted.badge(), Some("Action prompted"));
}

#[test]
fn choices_persist_per_operator_and_mode() {
    use ActionSection::{AvBay, FillSystem, FlightComputer};
    assert_ne!(
        section_id(Some("alice"), "hitl", FillSystem),
        section_id(Some("bob"), "hitl", FillSystem)
    );
    assert_ne!(
        section_id(Some("alice"), "hitl", FillSystem),
        section_id(Some("alice"), "test_fire", FillSystem)
    );
    assert_eq!(
        section_id(None, "normal", FillSystem),
        section_id(Some("  "), "normal", FillSystem)
    );
    // The same inputs give the same id every render (the stored key format
    // is unchanged, so earlier choices still apply).
    assert_eq!(
        section_id(Some("carol"), test_fire().id(), AvBay),
        "actions.user_carol.mode_test_fire.av_bay"
    );
    let (user, mode) = (Some("persist-test"), "test_fire");
    let open = is_open(
        FlightComputer,
        false,
        explicit(user, mode, FlightComputer),
        false,
    );
    toggle(user, mode, FlightComputer, open);
    toggle(user, mode, FillSystem, true);
    assert_eq!(explicit(user, mode, FlightComputer), Some(true));
    assert_eq!(explicit(user, mode, FillSystem), Some(false));
    assert_eq!(explicit(user, mode, AvBay), None);
    // Another mode and another operator keep their own.
    assert_eq!(explicit(user, "hitl", FillSystem), None);
    assert_eq!(explicit(Some("other"), mode, FillSystem), None);
    // A corrupt stored value reads as no choice (the default).
    crate::telemetry_dashboard::persist::set_string(
        &super::super::remembered_details::storage_key(&section_id(user, mode, AvBay)),
        "not a choice",
    );
    crate::telemetry_dashboard::persist::remove_prefix("unrelated-prefix-to-refresh-cache");
    assert_eq!(explicit(user, mode, AvBay), None);
}

#[test]
fn signing_in_after_the_first_render_reads_the_operators_choices() {
    use ActionSection::FillSystem;
    let mode = "hitl";
    toggle(Some("dave"), mode, FillSystem, true);
    // First render: the session is not known yet, the anonymous id is
    // read and shows the default.
    assert_eq!(explicit(None, mode, FillSystem), None);
    // The next render, with the operator known, shows their choice.
    assert_eq!(explicit(Some("dave"), mode, FillSystem), Some(false));
}

#[test]
fn an_unknown_mode_uses_the_stations_last_mode() {
    use ActionSection::FillSystem;
    let station = "http://display-mode-test.invalid:3000";
    let null = serde_json::Value::Null;
    // Never seen: the unknown-mode order, which is the flight order.
    let first = display_mode(station, &null);
    assert_eq!(first, OperatingMode::unknown());
    assert_eq!(
        arrange(&first, &every_section()),
        arrange(&normal(), &every_section())
    );
    // The station reports test fire; the operator collapses Fill system.
    let mode = display_mode(station, &test_support::snapshot("test_fire"));
    assert_eq!(mode, test_fire());
    toggle(Some("erin"), mode.id(), FillSystem, true);
    // Relaunch: before the first mode poll answers, the page shows test
    // fire again (its served profile), with the operator's choice.
    LAST_MODE.with(|slot| *slot.borrow_mut() = None);
    let before_poll = display_mode(station, &null);
    assert_eq!(before_poll, test_fire());
    assert_eq!(
        explicit(Some("erin"), before_poll.id(), FillSystem),
        Some(false)
    );
    // A mode change is recorded; another station is not affected.
    assert_eq!(
        display_mode(station, &test_support::snapshot("hitl")),
        hitl()
    );
    LAST_MODE.with(|slot| *slot.borrow_mut() = None);
    assert_eq!(display_mode(station, &null), hitl());
    assert_eq!(
        display_mode("http://other-station.invalid", &null),
        OperatingMode::unknown()
    );
}

#[test]
fn backend_section_names_deserialize_and_unknown_ones_become_other() {
    for section in ActionSection::ALL
        .iter()
        .filter(|s| **s != ActionSection::Other)
    {
        let parsed: ActionSection =
            serde_json::from_value(serde_json::json!(section.id())).unwrap();
        assert_eq!(parsed, *section);
    }
    let future: ActionSection =
        serde_json::from_value(serde_json::json!("station_network")).unwrap();
    assert_eq!(future, ActionSection::Other);
}

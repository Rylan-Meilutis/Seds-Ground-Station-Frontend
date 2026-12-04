//! Actions-tab sections. The backend layout gives each action its section
//! (GroundStation `sequences::control_section`, beside the per-mode command
//! catalogs); this module only decides, per operating mode, which sections
//! lead, which start open, and remembers each operator's own open/closed
//! choices. Presentation only: it never enables, gates or sends a command.
use std::collections::BTreeSet;

pub use super::layout::ActionSection;

impl ActionSection {
    #[cfg(test)]
    pub const ALL: [Self; 9] = [
        Self::Safety,
        Self::GroundTest,
        Self::FillSystem,
        Self::Sequences,
        Self::FlightComputer,
        Self::AvBay,
        Self::Recovery,
        Self::Testing,
        Self::Other,
    ];

    pub fn of(section: Option<Self>) -> Self {
        section.unwrap_or(Self::Other)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Safety => "Safety / Abort",
            Self::FillSystem => "Fill system",
            Self::Sequences => "Sequences & launch",
            Self::FlightComputer => "Flight computer",
            Self::AvBay => "AV bay",
            Self::Recovery => "Recovery / reset",
            Self::Testing => "Testing / HITL",
            Self::GroundTest => "Ground test",
            Self::Other => "Other controls",
        }
    }

    /// Stable storage and DOM id.
    pub fn id(self) -> &'static str {
        match self {
            Self::Safety => "safety",
            Self::FillSystem => "fill_system",
            Self::Sequences => "sequences",
            Self::FlightComputer => "flight_computer",
            Self::AvBay => "av_bay",
            Self::Recovery => "recovery",
            Self::Testing => "testing",
            Self::GroundTest => "ground_test",
            Self::Other => "other",
        }
    }

    /// Safety (Abort and the abort/recovery status) is never collapsible.
    pub fn collapsible(self) -> bool {
        self != Self::Safety
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatingMode {
    Normal,
    Hitl,
    TestFire,
    Testing,
    IntegratedGroundTest,
}

impl OperatingMode {
    /// The station's effective mode; when it is unknown, the served layout's
    /// test-fire flag, else Normal.
    pub fn from_effective(effective_mode: Option<&str>, test_fire_layout: bool) -> Self {
        match effective_mode {
            Some("hitl") => Self::Hitl,
            Some("test_fire") => Self::TestFire,
            Some("testing") => Self::Testing,
            Some(super::igt::MODE) => Self::IntegratedGroundTest,
            Some("normal") => Self::Normal,
            _ if test_fire_layout => Self::TestFire,
            _ => Self::Normal,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Hitl => "hitl",
            Self::TestFire => "test_fire",
            Self::Testing => "testing",
            Self::IntegratedGroundTest => super::igt::MODE,
        }
    }

    /// Section order and default open state after Safety, which always leads.
    pub fn sections(self) -> &'static [(ActionSection, bool)] {
        use ActionSection::*;
        match self {
            // Flight: launch path first, then the FC, then the fill system.
            Self::Normal => &[
                (Sequences, true),
                (FlightComputer, true),
                (FillSystem, true),
                (AvBay, true),
                (Recovery, true),
                (Testing, false),
            ],
            // Test fire has no flight computer: FC and AV bay go last, closed.
            Self::TestFire => &[
                (Sequences, true),
                (FillSystem, true),
                (Recovery, true),
                (FlightComputer, false),
                (AvBay, false),
                (Testing, false),
            ],
            // HITL bench: everything, open, grouped.
            Self::Hitl => &[
                (Sequences, true),
                (FillSystem, true),
                (FlightComputer, true),
                (AvBay, true),
                (Recovery, true),
                (Testing, true),
            ],
            // Integrated ground test: the ground-test controls lead, then the
            // fill/fire path as in a test fire, then the AV bay as in flight.
            Self::IntegratedGroundTest => &[
                (GroundTest, true),
                (Sequences, true),
                (FillSystem, true),
                (FlightComputer, true),
                (AvBay, true),
                (Recovery, true),
                (Testing, false),
            ],
            // Simulator: the simulator controls lead.
            Self::Testing => &[
                (Testing, true),
                (Sequences, true),
                (FlightComputer, true),
                (FillSystem, true),
                (AvBay, true),
                (Recovery, true),
            ],
        }
    }
}

/// The sections to show, in order, with their default open state: Safety
/// first, always; every other section only when it holds a control. A
/// section the mode table does not list is appended open, so no control is
/// ever hidden by the mode. The one exception is Ground test, which exists
/// only in the integrated ground test (the station refuses its commands in
/// every other mode).
pub fn arrange(
    mode: OperatingMode,
    present: &BTreeSet<ActionSection>,
) -> Vec<(ActionSection, bool)> {
    let mut out = vec![(ActionSection::Safety, true)];
    for &(section, open) in mode.sections() {
        if present.contains(&section) {
            out.push((section, open));
        }
    }
    for &section in present {
        if section == ActionSection::GroundTest && mode != OperatingMode::IntegratedGroundTest {
            continue;
        }
        if !out.iter().any(|(listed, _)| *listed == section) {
            out.push((section, true));
        }
    }
    out
}

/// [`arrange`] with the Ground test section where it applies. In the
/// integrated ground test it always shows (its settings and the FC SD state
/// hold even without a control). In HITL it shows for the HITL ground-test
/// replay setting: leading and open while the replay is on (`igt_active`),
/// last and closed otherwise. Every other mode never shows it.
pub fn arrange_for(
    mode: OperatingMode,
    present: &BTreeSet<ActionSection>,
    igt_active: bool,
) -> Vec<(ActionSection, bool)> {
    match mode {
        OperatingMode::IntegratedGroundTest => {
            let mut present = present.clone();
            present.insert(ActionSection::GroundTest);
            arrange(mode, &present)
        }
        OperatingMode::Hitl => {
            let mut out = arrange(mode, present);
            if igt_active {
                out.insert(1, (ActionSection::GroundTest, true));
            } else {
                out.push((ActionSection::GroundTest, false));
            }
            out
        }
        _ => arrange(mode, present),
    }
}

/// Whether the Ground test section lists its commands: always in the
/// integrated ground test; in HITL only with the replay on.
pub fn ground_test_controls_shown(mode: OperatingMode, igt_active: bool) -> bool {
    match mode {
        OperatingMode::IntegratedGroundTest => true,
        OperatingMode::Hitl => igt_active,
        _ => false,
    }
}

/// Whether a section renders open. Safety always is. An operator's explicit
/// choice wins; otherwise the mode default, except that a section holding a
/// control that is running, pending or prompting (now or earlier this
/// session) is never collapsed on its own.
pub fn is_open(
    section: ActionSection,
    default_open: bool,
    explicit: Option<bool>,
    active: bool,
) -> bool {
    if !section.collapsible() {
        return true;
    }
    explicit.unwrap_or(default_open || active)
}

/// One control's contribution to its section header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ControlActivity {
    pub enabled: bool,
    /// Running, pending a confirmation or a sent press, or a backend-timed
    /// operation (the QD retraction pulse).
    pub busy: bool,
    /// The backend is prompting this control (blinking).
    pub prompt: bool,
    /// Blocked or failed: a failed/unconfirmed operation or a rejected request.
    pub attention: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SectionSummary {
    pub total: usize,
    pub enabled: usize,
    pub busy: bool,
    pub prompt: bool,
    pub attention: bool,
}

impl SectionSummary {
    pub fn add(&mut self, control: ControlActivity) {
        self.total += 1;
        self.enabled += usize::from(control.enabled);
        self.busy |= control.busy;
        self.prompt |= control.prompt;
        self.attention |= control.attention;
    }

    /// Never auto-collapse while any of these holds.
    pub fn active(&self) -> bool {
        self.busy || self.prompt || self.attention
    }

    /// The header's warning badge, most urgent first.
    pub fn badge(&self) -> Option<&'static str> {
        if self.attention {
            Some("Attention")
        } else if self.busy {
            Some("In progress")
        } else if self.prompt {
            Some("Action prompted")
        } else {
            None
        }
    }

    pub fn count_label(&self) -> String {
        format!("{} of {} enabled", self.enabled, self.total)
    }
}

/// The Actions sections' open/closed choices use the app's one remembered
/// section mechanism (`remembered_details`), keyed per operator and per mode:
/// the sections, their order and their defaults differ by mode, and each
/// operator keeps their own layout. The id is
/// `actions.user_<operator>.mode_<mode>.<section>`; a station without
/// accounts (no username) uses `anonymous`.
pub fn section_id(user: Option<&str>, mode: OperatingMode, section: ActionSection) -> String {
    let user = user
        .map(str::trim)
        .filter(|user| !user.is_empty())
        .unwrap_or("anonymous");
    format!("actions.user_{user}.mode_{}.{}", mode.id(), section.id())
}

/// The operator's explicit choice for a section in a mode. Safety has none:
/// no stored value can collapse it.
pub fn explicit(user: Option<&str>, mode: OperatingMode, section: ActionSection) -> Option<bool> {
    if !section.collapsible() {
        return None;
    }
    super::remembered_details::choice(&section_id(user, mode, section))
}

/// A header click: flips what the operator currently sees and records it.
pub fn toggle(
    user: Option<&str>,
    mode: OperatingMode,
    section: ActionSection,
    currently_open: bool,
) {
    if section.collapsible() {
        super::remembered_details::save(&section_id(user, mode, section), !currently_open);
    }
}

/// The last operating mode a station reported, kept so that after a relaunch
/// (or a reconnect) the Actions page shows that mode's sections and the
/// operator's choices for it straight away, instead of Normal's until the
/// first mode poll answers. A choice made in that window is recorded for the
/// mode the page shows. Presentation only.
const LAST_MODE_PREFIX: &str = "gs26_actions_last_mode_v1.";

fn last_mode_key(station: &str) -> String {
    super::remembered_details::storage_key(station).replacen(
        super::remembered_details::STORAGE_PREFIX,
        LAST_MODE_PREFIX,
        1,
    )
}

fn mode_from_id(id: &str) -> Option<OperatingMode> {
    [
        OperatingMode::Normal,
        OperatingMode::Hitl,
        OperatingMode::TestFire,
        OperatingMode::Testing,
        OperatingMode::IntegratedGroundTest,
    ]
    .into_iter()
    .find(|mode| mode.id() == id)
}

thread_local! {
    /// (persist generation, station, mode) last read or written.
    static LAST_MODE: std::cell::RefCell<Option<(u64, String, Option<OperatingMode>)>> =
        const { std::cell::RefCell::new(None) };
}

fn remembered_mode(station: &str) -> Option<OperatingMode> {
    let generation = super::persist::generation();
    if let Some(mode) = LAST_MODE.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|(g, s, _)| *g == generation && s == station)
            .map(|(_, _, mode)| *mode)
    }) {
        return mode;
    }
    let key = last_mode_key(station);
    let mode = std::panic::catch_unwind(|| super::persist::get_string(&key))
        .ok()
        .flatten()
        .as_deref()
        .and_then(mode_from_id);
    LAST_MODE.with(|slot| *slot.borrow_mut() = Some((generation, station.to_owned(), mode)));
    mode
}

fn remember_mode(station: &str, mode: OperatingMode) {
    if remembered_mode(station) == Some(mode) {
        return;
    }
    let key = last_mode_key(station);
    let _ = std::panic::catch_unwind(|| super::persist::set_string(&key, mode.id()));
    let generation = super::persist::generation();
    LAST_MODE.with(|slot| *slot.borrow_mut() = Some((generation, station.to_owned(), Some(mode))));
}

/// The mode the Actions page arranges and remembers its sections for: the
/// station's effective mode once known (and recorded as the station's last
/// mode), else the station's last recorded mode, else Normal.
pub fn display_mode(station: &str, effective_mode: Option<&str>) -> OperatingMode {
    match effective_mode {
        Some(effective) => {
            let mode = OperatingMode::from_effective(Some(effective), false);
            remember_mode(station, mode);
            mode
        }
        None => remembered_mode(station).unwrap_or(OperatingMode::Normal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn order(mode: OperatingMode, sections: &BTreeSet<ActionSection>) -> Vec<ActionSection> {
        arrange(mode, sections)
            .into_iter()
            .map(|(section, _)| section)
            .collect()
    }

    #[test]
    fn every_mode_table_lists_each_section_once_and_never_safety() {
        for mode in [
            OperatingMode::Normal,
            OperatingMode::Hitl,
            OperatingMode::TestFire,
            OperatingMode::Testing,
            OperatingMode::IntegratedGroundTest,
        ] {
            let listed: Vec<_> = mode.sections().iter().map(|(s, _)| *s).collect();
            let unique: BTreeSet<_> = listed.iter().copied().collect();
            assert_eq!(unique.len(), listed.len(), "{mode:?} lists a section twice");
            assert!(!unique.contains(&ActionSection::Safety));
            for section in ActionSection::ALL {
                if section == ActionSection::GroundTest {
                    assert_eq!(
                        unique.contains(&section),
                        mode == OperatingMode::IntegratedGroundTest,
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
            order(OperatingMode::TestFire, &all)[..5],
            [Safety, Sequences, FillSystem, Recovery, FlightComputer]
        );
        assert_eq!(
            order(OperatingMode::Normal, &all)[..7],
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
        let test_fire = arrange(OperatingMode::TestFire, &all);
        for (section, open) in &test_fire {
            assert_eq!(
                *open,
                !matches!(section, FlightComputer | AvBay | Testing),
                "{section:?}"
            );
        }
        // HITL: every section, open.
        let hitl = arrange(OperatingMode::Hitl, &all);
        assert_eq!(
            hitl.len(),
            ActionSection::ALL.len() - 1,
            "every section but Ground test"
        );
        assert!(hitl.iter().all(|(_, open)| *open));
        assert_eq!(order(OperatingMode::Testing, &all)[..2], [Safety, Testing]);
    }

    #[test]
    fn ground_test_leads_in_igt_and_is_absent_elsewhere() {
        use ActionSection::*;
        let all = every_section();
        let igt = arrange(OperatingMode::IntegratedGroundTest, &all);
        assert_eq!(igt[0], (Safety, true), "Abort still leads");
        assert_eq!(
            igt[1],
            (GroundTest, true),
            "Ground test first after Abort, open"
        );
        assert_eq!(
            order(OperatingMode::IntegratedGroundTest, &all)[..6],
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
        for mode in [
            OperatingMode::Normal,
            OperatingMode::Hitl,
            OperatingMode::TestFire,
            OperatingMode::Testing,
        ] {
            assert!(!order(mode, &all).contains(&GroundTest), "{mode:?}");
        }
        assert_eq!(
            OperatingMode::from_effective(Some("integrated_ground_test"), true),
            OperatingMode::IntegratedGroundTest
        );
        assert_eq!(
            OperatingMode::IntegratedGroundTest.id(),
            "integrated_ground_test"
        );
        assert_eq!(GroundTest.label(), "Ground test");
        let parsed: ActionSection =
            serde_json::from_value(serde_json::json!("ground_test")).unwrap();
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
            arrange_for(OperatingMode::IntegratedGroundTest, &none, false),
            [(Safety, true), (GroundTest, true)]
        );
        // HITL with the replay on: leads, open.
        let on = arrange_for(OperatingMode::Hitl, &all, true);
        assert_eq!(on[1], (GroundTest, true));
        assert_eq!(on.iter().filter(|(s, _)| *s == GroundTest).count(), 1);
        // HITL with it off: last and closed, for the setting.
        let off = arrange_for(OperatingMode::Hitl, &all, false);
        assert_eq!(*off.last().unwrap(), (GroundTest, false));
        assert_eq!(off.iter().filter(|(s, _)| *s == GroundTest).count(), 1);
        assert!(ground_test_controls_shown(
            OperatingMode::IntegratedGroundTest,
            false
        ));
        assert!(
            ground_test_controls_shown(OperatingMode::Hitl, true)
                && !ground_test_controls_shown(OperatingMode::Hitl, false)
        );
        for mode in [
            OperatingMode::Normal,
            OperatingMode::TestFire,
            OperatingMode::Testing,
        ] {
            assert!(!ground_test_controls_shown(mode, true));
            for igt_active in [false, true] {
                assert!(
                    !arrange_for(mode, &all, igt_active)
                        .iter()
                        .any(|(s, _)| *s == GroundTest),
                    "{mode:?}"
                );
            }
        }
    }

    #[test]
    fn empty_sections_are_hidden_but_safety_always_shows_first() {
        use ActionSection::*;
        assert_eq!(order(OperatingMode::Normal, &BTreeSet::new()), [Safety]);
        assert_eq!(
            order(
                OperatingMode::TestFire,
                &present(&[FlightComputer, FillSystem, Sequences])
            ),
            [Safety, Sequences, FillSystem, FlightComputer]
        );
        // A control with no known section still shows, open, at the end.
        let with_other = arrange(OperatingMode::Normal, &present(&[Other, FillSystem]));
        assert_eq!(
            with_other,
            [(Safety, true), (FillSystem, true), (Other, true)]
        );
        for mode in [
            OperatingMode::Normal,
            OperatingMode::Hitl,
            OperatingMode::TestFire,
            OperatingMode::Testing,
            OperatingMode::IntegratedGroundTest,
        ] {
            for section in ActionSection::ALL {
                let shown = order(mode, &present(&[section]));
                assert_eq!(shown[0], Safety);
                if section == GroundTest && mode != OperatingMode::IntegratedGroundTest {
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
        assert!(is_open(ActionSection::Safety, false, Some(false), false));
        super::super::remembered_details::save(
            &section_id(user, OperatingMode::Normal, ActionSection::Safety),
            false,
        );
        assert_eq!(
            explicit(user, OperatingMode::Normal, ActionSection::Safety),
            None
        );
        toggle(user, OperatingMode::Normal, ActionSection::Safety, true);
        assert_eq!(
            explicit(user, OperatingMode::Normal, ActionSection::Safety),
            None
        );
        assert!(!ActionSection::Safety.collapsible());
        assert!(
            ActionSection::ALL
                .iter()
                .filter(|s| !s.collapsible())
                .eq([&ActionSection::Safety])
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
            section_id(Some("alice"), OperatingMode::Hitl, FillSystem),
            section_id(Some("bob"), OperatingMode::Hitl, FillSystem)
        );
        assert_ne!(
            section_id(Some("alice"), OperatingMode::Hitl, FillSystem),
            section_id(Some("alice"), OperatingMode::TestFire, FillSystem)
        );
        assert_eq!(
            section_id(None, OperatingMode::Normal, FillSystem),
            section_id(Some("  "), OperatingMode::Normal, FillSystem)
        );
        // The same inputs give the same id every render.
        assert_eq!(
            section_id(Some("carol"), OperatingMode::TestFire, AvBay),
            "actions.user_carol.mode_test_fire.av_bay"
        );
        let (user, mode) = (Some("persist-test"), OperatingMode::TestFire);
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
        assert_eq!(explicit(user, OperatingMode::Hitl, FillSystem), None);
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
        let mode = OperatingMode::Hitl;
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
        // Never seen: Normal.
        assert_eq!(display_mode(station, None), OperatingMode::Normal);
        // The station reports test fire; the operator collapses Fill system.
        let mode = display_mode(station, Some("test_fire"));
        assert_eq!(mode, OperatingMode::TestFire);
        toggle(Some("erin"), mode, FillSystem, true);
        // Relaunch: before the first mode poll answers, the page shows test
        // fire again, with the operator's choice, not Normal's defaults.
        LAST_MODE.with(|slot| *slot.borrow_mut() = None);
        let before_poll = display_mode(station, None);
        assert_eq!(before_poll, OperatingMode::TestFire);
        assert_eq!(explicit(Some("erin"), before_poll, FillSystem), Some(false));
        // A mode change is recorded; another station is not affected.
        assert_eq!(display_mode(station, Some("hitl")), OperatingMode::Hitl);
        LAST_MODE.with(|slot| *slot.borrow_mut() = None);
        assert_eq!(display_mode(station, None), OperatingMode::Hitl);
        assert_eq!(
            display_mode("http://other-station.invalid", None),
            OperatingMode::Normal
        );
    }

    #[test]
    fn mode_comes_from_the_station_then_the_layout() {
        assert_eq!(
            OperatingMode::from_effective(Some("hitl"), true),
            OperatingMode::Hitl
        );
        assert_eq!(
            OperatingMode::from_effective(Some("test_fire"), false),
            OperatingMode::TestFire
        );
        assert_eq!(
            OperatingMode::from_effective(Some("testing"), false),
            OperatingMode::Testing
        );
        assert_eq!(
            OperatingMode::from_effective(None, true),
            OperatingMode::TestFire
        );
        assert_eq!(
            OperatingMode::from_effective(Some("unknown"), false),
            OperatingMode::Normal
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
}

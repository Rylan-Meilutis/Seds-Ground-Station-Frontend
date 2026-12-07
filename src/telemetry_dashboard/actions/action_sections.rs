//! Actions-tab sections. The backend layout gives each action its section
//! (GroundStation `sequences::control_section`, beside the per-mode command
//! catalogs); this module only decides, from the properties the station
//! serves for its mode (`mode_profile`), which sections lead, which start
//! open, and remembers each operator's own open/closed choices. It never
//! branches on a mode id. Presentation only: it never enables, gates or sends
//! a command.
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

    /// Fallback only: the label shown when the station served none
    /// (`mode_profile.section_labels`, `section_label` on an action). Every
    /// client shows the station's label ([`ModeProfile::section_label`]).
    pub fn label(self) -> &'static str {
        match self {
            Self::Safety => "Safety / Abort",
            Self::FillSystem => "Fill system",
            Self::Sequences => "Launch",
            Self::FlightComputer => "FC",
            Self::AvBay => "AV bay",
            Self::Recovery => "Recovery",
            Self::Testing => "Testing",
            Self::GroundTest => "Ground test",
            Self::Other => "Other",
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

pub use super::mode_profile::{GroundTest, ModeProfile, SectionDefault};

/// The mode the Actions page arranges itself for: the station's mode id, an
/// opaque key for the operator's remembered choices, and the properties the
/// station serves for it ([`ModeProfile`]), which decide everything shown.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OperatingMode {
    id: String,
    pub profile: ModeProfile,
}

/// Section order before any mode was read from the station (a first
/// connection, before the auth handover's mode arrives): every section open
/// except the simulator controls, launch path first.
const UNKNOWN_MODE_SECTIONS: [(ActionSection, bool); 6] = [
    (ActionSection::Sequences, true),
    (ActionSection::FlightComputer, true),
    (ActionSection::FillSystem, true),
    (ActionSection::AvBay, true),
    (ActionSection::Recovery, true),
    (ActionSection::Testing, false),
];

impl OperatingMode {
    pub fn new(id: impl Into<String>, profile: ModeProfile) -> Self {
        Self {
            id: id.into(),
            profile,
        }
    }

    /// The station's effective mode with its served profile, if both are known.
    pub fn from_snapshot(snapshot: &serde_json::Value) -> Option<Self> {
        let id = snapshot["effective_mode"].as_str()?;
        Some(Self::new(id, ModeProfile::of_snapshot(snapshot)?))
    }

    /// No mode read from the station yet.
    pub fn unknown() -> Self {
        Self::new(
            "unknown",
            ModeProfile {
                action_sections: UNKNOWN_MODE_SECTIONS
                    .iter()
                    .map(|&(section, open)| SectionDefault { section, open })
                    .collect(),
                ..ModeProfile::default()
            },
        )
    }

    /// The opaque mode key (remembered choices, latches).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Section order and default open state after Safety, which always leads.
    pub fn sections(&self) -> impl Iterator<Item = (ActionSection, bool)> + '_ {
        self.profile
            .action_sections
            .iter()
            .filter(|entry| entry.section != ActionSection::Safety)
            .map(|entry| (entry.section, entry.open))
    }
}

/// The sections to show, in order, with their default open state: Safety
/// first, always; every other section only when it holds a control. A
/// section the mode's served order does not list is appended open, so no
/// control is ever hidden by the mode. The one exception is Ground test,
/// which shows only where the mode serves `ground_test: always` (the station
/// refuses its commands elsewhere).
pub fn arrange(
    mode: &OperatingMode,
    present: &BTreeSet<ActionSection>,
) -> Vec<(ActionSection, bool)> {
    let mut out = vec![(ActionSection::Safety, true)];
    let ground_test_listed = mode.profile.ground_test == GroundTest::Always;
    for (section, open) in mode.sections() {
        if section == ActionSection::GroundTest && !ground_test_listed {
            continue;
        }
        if present.contains(&section) && !out.iter().any(|(listed, _)| *listed == section) {
            out.push((section, open));
        }
    }
    for &section in present {
        if section == ActionSection::GroundTest && !ground_test_listed {
            continue;
        }
        if !out.iter().any(|(listed, _)| *listed == section) {
            out.push((section, true));
        }
    }
    out
}

/// [`arrange`] with the Ground test section where the mode's served
/// `ground_test` puts it. `always`: it always shows (its settings and the FC
/// SD state hold even without a control). `with_replay`: it shows for the
/// ground-test replay setting, leading and open while the replay is on
/// (`igt_active`), last and closed otherwise. `never`: it never shows.
pub fn arrange_for(
    mode: &OperatingMode,
    present: &BTreeSet<ActionSection>,
    igt_active: bool,
) -> Vec<(ActionSection, bool)> {
    match mode.profile.ground_test {
        GroundTest::Always => {
            let mut present = present.clone();
            present.insert(ActionSection::GroundTest);
            arrange(mode, &present)
        }
        GroundTest::WithReplay => {
            let mut out = arrange(mode, present);
            if igt_active {
                out.insert(1, (ActionSection::GroundTest, true));
            } else {
                out.push((ActionSection::GroundTest, false));
            }
            out
        }
        GroundTest::Never => arrange(mode, present),
    }
}

/// Whether the Ground test section lists its commands: where the mode's
/// ground-test presentation applies (`always`, or `with_replay` with the
/// replay on).
pub fn ground_test_controls_shown(mode: &OperatingMode, igt_active: bool) -> bool {
    mode.profile.ground_test_applies(igt_active)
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
pub fn section_id(user: Option<&str>, mode: &str, section: ActionSection) -> String {
    let user = user
        .map(str::trim)
        .filter(|user| !user.is_empty())
        .unwrap_or("anonymous");
    format!("actions.user_{user}.mode_{mode}.{}", section.id())
}

/// The operator's explicit choice for a section in a mode. Safety has none:
/// no stored value can collapse it.
pub fn explicit(user: Option<&str>, mode: &str, section: ActionSection) -> Option<bool> {
    if !section.collapsible() {
        return None;
    }
    super::remembered_details::choice(&section_id(user, mode, section))
}

/// A header click: flips what the operator currently sees and records it.
pub fn toggle(user: Option<&str>, mode: &str, section: ActionSection, currently_open: bool) {
    if section.collapsible() {
        super::remembered_details::save(&section_id(user, mode, section), !currently_open);
    }
}

/// The last operating mode a station reported (its id and served profile),
/// kept so that after a relaunch (or a reconnect) the Actions page shows that
/// mode's sections and the operator's choices for it straight away, instead
/// of the unknown-mode order until the first mode poll answers. A choice made
/// in that window is recorded for the mode the page shows. Presentation only.
const LAST_MODE_PREFIX: &str = "gs26_actions_last_mode_v2.";

fn last_mode_key(station: &str) -> String {
    super::remembered_details::storage_key(station).replacen(
        super::remembered_details::STORAGE_PREFIX,
        LAST_MODE_PREFIX,
        1,
    )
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
            .map(|(_, _, mode)| mode.clone())
    }) {
        return mode;
    }
    let key = last_mode_key(station);
    let mode = std::panic::catch_unwind(|| super::persist::get_string(&key))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str::<OperatingMode>(&text).ok());
    LAST_MODE
        .with(|slot| *slot.borrow_mut() = Some((generation, station.to_owned(), mode.clone())));
    mode
}

fn remember_mode(station: &str, mode: &OperatingMode) {
    if remembered_mode(station).as_ref() == Some(mode) {
        return;
    }
    let key = last_mode_key(station);
    if let Ok(text) = serde_json::to_string(mode) {
        let _ = std::panic::catch_unwind(|| super::persist::set_string(&key, &text));
    }
    let generation = super::persist::generation();
    LAST_MODE.with(|slot| {
        *slot.borrow_mut() = Some((generation, station.to_owned(), Some(mode.clone())))
    });
}

/// The mode the Actions page arranges and remembers its sections for: the
/// station's effective mode with its served profile once known (and recorded
/// as the station's last mode), else the station's last recorded mode, else
/// [`OperatingMode::unknown`].
pub fn display_mode(station: &str, snapshot: &serde_json::Value) -> OperatingMode {
    match OperatingMode::from_snapshot(snapshot) {
        Some(mode) => {
            remember_mode(station, &mode);
            mode
        }
        None => remembered_mode(station).unwrap_or_else(OperatingMode::unknown),
    }
}

#[cfg(test)]
#[path = "action_sections_tests.rs"]
mod tests;

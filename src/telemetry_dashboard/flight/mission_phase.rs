//! Mission phase (Startup, Idle, Fill, Launch, In flight, Landed) from the
//! ground station, current-flight maxima, per-phase dashboard profiles and the
//! one-shot "switch to Map after landing" decision.
//!
//! Phase and flight state are one concept: the operator sees one state, the
//! phase, with the detailed flight state only as its secondary detail
//! ("Fill · Nitrous fill"). `StateView::resolve` is the single place that turns
//! the station's `MissionPhase` message (or, from a station without it, the
//! bare detailed state) into what every view shows.
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Startup,
    Idle,
    Fill,
    Launch,
    InFlight,
    Landed,
}

impl Phase {
    pub(crate) const ALL: [Phase; 6] = [
        Phase::Startup,
        Phase::Idle,
        Phase::Fill,
        Phase::Launch,
        Phase::InFlight,
        Phase::Landed,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Phase::Startup => "Startup",
            Phase::Idle => "Idle",
            Phase::Fill => "Fill",
            Phase::Launch => "Launch",
            Phase::InFlight => "In flight",
            Phase::Landed => "Landed",
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Phase::Startup => "startup",
            Phase::Idle => "idle",
            Phase::Fill => "fill",
            Phase::Launch => "launch",
            Phase::InFlight => "in_flight",
            Phase::Landed => "landed",
        }
    }
    pub(crate) fn from_key(key: &str) -> Option<Phase> {
        Phase::ALL.into_iter().find(|phase| phase.key() == key)
    }
    /// The phase of a flight state name, with no station context. Retired
    /// names from older stations map as the network contract says.
    /// Aborted keeps a previous In flight or Landed, otherwise reads Idle.
    pub(crate) fn of_detailed(detailed: &str, previous: Option<Phase>) -> Option<Phase> {
        Some(match network_state(detailed)?.0 {
            "Startup" => Phase::Startup,
            "Idle" => Phase::Idle,
            "Fill" | "Armed" => Phase::Fill,
            "Launch" => Phase::Launch,
            "InFlight" => Phase::InFlight,
            "Landed" => Phase::Landed,
            _ => match previous {
                Some(Phase::InFlight) => Phase::InFlight,
                Some(Phase::Landed) => Phase::Landed,
                _ => Phase::Idle,
            },
        })
    }
}

/// The network FLIGHT_STATE values the station may report, by number.
pub(crate) const NETWORK_STATES: [(u8, &str); 8] = [
    (0, "Startup"),
    (1, "Idle"),
    (2, "Fill"),
    (6, "Armed"),
    (7, "Launch"),
    (13, "Landed"),
    (15, "Aborted"),
    (16, "InFlight"),
];

/// A flight state name as its network state, plus the retired detailed name
/// it came from. Retired names (older stations) map to the nearest network
/// value: fill steps to Fill, Ascent..Reefing to InFlight, Recovery to Landed.
pub(crate) fn network_state(name: &str) -> Option<(&'static str, Option<&'static str>)> {
    if let Some((_, network)) = NETWORK_STATES.iter().find(|(_, network)| *network == name) {
        return Some((network, None));
    }
    let (network, retired) = match name {
        "PreFill" => ("Fill", "PreFill"),
        "FillTest" => ("Fill", "FillTest"),
        "NitrogenFill" => ("Fill", "NitrogenFill"),
        "NitrousFill" => ("Fill", "NitrousFill"),
        "Ascent" => ("InFlight", "Ascent"),
        "Coast" => ("InFlight", "Coast"),
        "Apogee" => ("InFlight", "Apogee"),
        "Descent" => ("InFlight", "Descent"),
        "ParachuteDeploy" => ("InFlight", "Descent"),
        "Reefing" => ("InFlight", "Reefing"),
        "Recovery" => ("Landed", "Recovery"),
        _ => return None,
    };
    note_retired_state(name);
    Some((network, Some(retired)))
}

/// The network state of a FLIGHT_STATE number, retired numbers mapped as
/// [`network_state`] maps their names.
pub(crate) fn network_state_value(value: u8) -> Option<&'static str> {
    const RETIRED: [(u8, &str); 9] = [
        (3, "FillTest"),
        (4, "NitrogenFill"),
        (5, "NitrousFill"),
        (8, "Ascent"),
        (9, "Coast"),
        (10, "Apogee"),
        (11, "Descent"),
        (12, "Reefing"),
        (14, "Recovery"),
    ];
    if let Some((_, network)) = NETWORK_STATES.iter().find(|(number, _)| *number == value) {
        return Some(network);
    }
    let (_, name) = RETIRED.iter().find(|(number, _)| *number == value)?;
    network_state(name).map(|(network, _)| network)
}

/// Retired values are a contract violation by the station; log each once.
fn note_retired_state(name: &str) {
    if name == "PreFill" {
        // The old name of network value 2 (now Fill), not a retired value.
        return;
    }
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let Ok(mut seen) = SEEN.lock() else { return };
    if seen.iter().any(|known| known == name) {
        return;
    }
    seen.push(name.to_string());
    crate::debug_log::append(&format!(
        "Flight state contract violation: the station reported retired state {name}; shown as its network state."
    ));
}

/// Operator label of a flight state name. Matches the station's labels.
pub(crate) fn detailed_label(detailed: &str) -> String {
    match detailed {
        "InFlight" => "In flight".into(),
        "PreFill" => "Pre-fill".into(),
        "FillTest" => "Fill test".into(),
        "NitrogenFill" => "Nitrogen fill".into(),
        "NitrousFill" => "Nitrous fill".into(),
        "ParachuteDeploy" => "Descent".into(),
        other => super::types::display_flight_state(other),
    }
}

/// The FC's own detailed phase, from its state report or flight state.
#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct FcPhase {
    #[serde(default)]
    pub value: Option<u8>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub age_ms: Option<u64>,
}

/// Secondary detail the station sends with the network state: the GS fill
/// sub-phase and the FC's detailed phase. Absent from older stations.
#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct StateDetail {
    #[serde(default)]
    pub fill_phase: Option<String>,
    #[serde(default)]
    pub fill_phase_label: Option<String>,
    #[serde(default)]
    pub fc_phase: Option<FcPhase>,
    /// Integrated ground test: the FC's flight state comes from a replayed
    /// flight (FC IGT mode Sim, or Done after a replay). Shown as SIMULATED.
    #[serde(default)]
    pub simulated: bool,
}

impl StateDetail {
    fn fill_label(&self) -> Option<String> {
        self.fill_phase_label
            .clone()
            .filter(|label| !label.trim().is_empty())
            .or_else(|| {
                self.fill_phase
                    .as_deref()
                    .filter(|p| !p.is_empty())
                    .map(detailed_label)
            })
    }
    fn fc_label(&self) -> Option<String> {
        self.fc_phase
            .as_ref()
            .map(|phase| phase.label.clone())
            .filter(|label| !label.trim().is_empty())
    }
    fn is_empty(&self) -> bool {
        self.fill_label().is_none() && self.fc_label().is_none()
    }
}

/// The detail from the WS `FlightState` message, beside the state signal.
pub(crate) static FLIGHT_STATE_DETAIL: GlobalSignal<StateDetail> =
    Signal::global(StateDetail::default);

#[derive(Deserialize)]
pub(crate) struct FlightStateWire {
    state: String,
    #[serde(default, flatten)]
    detail: StateDetail,
}

/// `GET /flightstate`: `{state, label, fill_phase, fill_phase_label, fc_phase}`,
/// or a bare state name from an older station.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum FlightStateReply {
    Wire(FlightStateWire),
    Bare(String),
}

impl FlightStateReply {
    /// The state name and, from a current station, its detail.
    pub(crate) fn into_parts(self) -> (String, Option<StateDetail>) {
        match self {
            FlightStateReply::Wire(wire) => (wire.state, Some(wire.detail)),
            FlightStateReply::Bare(state) => (state, None),
        }
    }
}

/// Keep the detail signal in step with a `/flightstate` reply.
pub(crate) fn apply_state_detail(detail: Option<StateDetail>) {
    let detail = detail.unwrap_or_default();
    if *FLIGHT_STATE_DETAIL.peek() != detail {
        *FLIGHT_STATE_DETAIL.write() = detail;
    }
}

/// The one operator-visible state: the network state plus optional secondary
/// detail ("In flight · Descent", "Fill · Nitrous fill", "Landed · Recovery").
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StateView {
    pub phase: Option<Phase>,
    /// Network state name ("InFlight", "Fill", "Aborted"), empty when unknown.
    pub detailed: String,
    /// The fill sub-phase or FC phase shown beside the state.
    pub detail: Option<String>,
    pub aborted: bool,
    pub comms_loss_landed: bool,
    /// The flight state comes from an integrated ground test replay.
    pub simulated: bool,
}

impl StateView {
    /// Prefer the station's `MissionPhase` message; its detailed state and
    /// detail fields win over the separate state signal. A station without
    /// the message (or before its first one) gets the bare state and the
    /// `FlightState` message's detail.
    pub(crate) fn resolve(
        message: Option<&MissionPhaseView>,
        flight_state: &str,
        signal_detail: &StateDetail,
    ) -> StateView {
        let simulated =
            signal_detail.simulated || message.is_some_and(|m| m.state_detail.simulated);
        let (phase, raw, detail_fields, aborted, comms_loss_landed) = match message {
            Some(message) => {
                let raw = if message.detailed.is_empty() {
                    flight_state
                } else {
                    &message.detailed
                };
                let fields = if message.state_detail.is_empty() {
                    signal_detail
                } else {
                    &message.state_detail
                };
                (
                    Some(message.phase),
                    raw,
                    fields,
                    message.aborted || raw == "Aborted",
                    message.comms_loss_landed,
                )
            }
            None => (
                Phase::of_detailed(flight_state, None),
                flight_state,
                signal_detail,
                flight_state == "Aborted",
                false,
            ),
        };
        let (detailed, detail) = match network_state(raw) {
            Some((network, retired)) => {
                let sent = match network {
                    "Fill" => detail_fields.fill_label(),
                    "InFlight" => detail_fields.fc_label(),
                    // Recovery is the FC's detail of Landed.
                    "Landed" => detail_fields.fc_label().filter(|label| label != "Landed"),
                    _ => None,
                };
                let composed = message
                    .and_then(|message| message.detail.as_deref())
                    .and_then(|detail| detail.split_once(" · "))
                    .map(|(_, detail)| detail.to_string());
                let detail = match network {
                    "Fill" | "InFlight" | "Landed" => {
                        sent.or(retired.map(detailed_label)).or(composed)
                    }
                    _ => None,
                };
                (network.to_string(), detail)
            }
            None => (raw.to_string(), None),
        };
        StateView {
            phase,
            detailed,
            detail,
            aborted,
            comms_loss_landed,
            simulated,
        }
    }

    /// The network state as the operator reads it ("In flight") or "Unknown".
    pub(crate) fn label(&self) -> String {
        match self.detailed.as_str() {
            "" | "Unknown" => "Unknown".into(),
            detailed => detailed_label(detailed),
        }
    }

    /// The state with its detail: "In flight · Descent", "Aborted";
    /// "SIMULATED · In flight · Descent" from a ground-test replay.
    pub(crate) fn text(&self) -> String {
        let text = match &self.detail {
            Some(detail) => format!("{} · {detail}", self.label()),
            None => self.label(),
        };
        if self.simulated {
            super::igt::tag_simulated(&text)
        } else {
            text
        }
    }

    /// Mark a replayed flight from the station's IGT status when the phase
    /// message carries no flag: In flight / Landed while the FC replays (Sim)
    /// or has replayed (Done) during an integrated ground test.
    pub(crate) fn with_igt_fallback(mut self, simulated_flight: bool) -> StateView {
        if simulated_flight && matches!(self.phase, Some(Phase::InFlight | Phase::Landed)) {
            self.simulated = true;
        }
        self
    }
}

/// The current operator state from the global phase message, the state
/// signal and the `FlightState` message's detail.
pub(crate) fn current_state(flight_state: &str) -> StateView {
    StateView::resolve(
        MISSION_PHASE.read().as_ref(),
        flight_state,
        &FLIGHT_STATE_DETAIL.read(),
    )
    .with_igt_fallback(super::igt::current_simulated_flight())
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct MissionPhaseView {
    pub phase: Phase,
    #[serde(default)]
    pub label: String,
    /// Composed operator string ("Fill · Nitrous fill"); absent from older stations.
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub detailed: String,
    #[serde(default, flatten)]
    pub state_detail: StateDetail,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub manual_only: bool,
    #[serde(default)]
    pub aborted: bool,
    #[serde(default)]
    pub fill_activity: bool,
    #[serde(default)]
    pub disconnect_aborts_armed: bool,
    #[serde(default)]
    pub comms_loss_landed: bool,
    #[serde(default)]
    pub since_ms: i64,
}

pub(crate) static MISSION_PHASE: GlobalSignal<Option<MissionPhaseView>> = Signal::global(|| None);

/// No sequence runs: the station's mission phase is Startup, Idle or Landed,
/// not aborted and without fill activity. The station counts GSE work and
/// loaded propellant (Armed) as Fill, so a fill, an armed vehicle, Launch and
/// flight all read false, and so does an unknown phase (None). Settings that
/// need the Actions unlock only while a sequence runs (fill targets, GSE
/// limits) use it; the station's own refusals still apply.
pub(crate) fn no_sequence_running(view: Option<&MissionPhaseView>) -> bool {
    settings_gate(view) == SettingsGate::Quiet
}

/// Why a setting saved only in a quiet ground phase without the Actions
/// unlock (fill targets, GSE limits) needs the unlock now. The station
/// decides the same from its own state and refuses a save without
/// `actions_unlocked: true` outside a quiet phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsGate {
    /// Startup, Idle or Landed, not aborted, no fill activity.
    Quiet,
    /// Fill (GSE work or loaded propellant).
    Running,
    /// The vehicle is aborted.
    Aborted,
    /// Launch or flight.
    Flight,
    /// No phase from the station (not connected yet, link lost, new station).
    Unknown,
}

impl SettingsGate {
    /// The short reason the save needs the Actions unlock; None when quiet.
    pub(crate) fn needs_unlock_reason(self) -> Option<&'static str> {
        match self {
            SettingsGate::Quiet => None,
            SettingsGate::Running => Some("A sequence is running"),
            SettingsGate::Aborted => Some("The vehicle is aborted"),
            SettingsGate::Flight => Some("Launch or flight is under way"),
            SettingsGate::Unknown => Some("The station's phase is not known yet"),
        }
    }
}

pub(crate) fn settings_gate(view: Option<&MissionPhaseView>) -> SettingsGate {
    let Some(view) = view else {
        return SettingsGate::Unknown;
    };
    if view.aborted {
        return SettingsGate::Aborted;
    }
    match view.phase {
        Phase::Launch | Phase::InFlight => SettingsGate::Flight,
        _ if view.fill_activity => SettingsGate::Running,
        Phase::Startup | Phase::Idle | Phase::Landed => SettingsGate::Quiet,
        _ => SettingsGate::Running,
    }
}

/// Forgets the station's phase: on a websocket disconnect, a new epoch and a
/// station change. Until the station reports again, quiet-phase settings
/// are back behind the Actions unlock.
pub(crate) fn forget_mission_phase() {
    if MISSION_PHASE.peek().is_some() {
        *MISSION_PHASE.write() = None;
    }
}

/// Cancels an open confirmation for `setting` when the quiet-phase gate
/// changes (a sequence starts, the link drops), so a dialog opened in Idle
/// cannot be confirmed into a running sequence.
pub(crate) fn use_cancel_confirm_on_gate_change(setting: &'static str) {
    use_on_gate_change(move || {
        crate::telemetry_dashboard::setting_confirm::cancel_pending(setting)
    });
}

/// Runs `on_change` each time the quiet-phase gate changes after mount (not
/// at mount): a component's own confirmation closes with it.
pub(crate) fn use_on_gate_change(mut on_change: impl FnMut() + 'static) {
    let mut last = use_signal(|| None::<SettingsGate>);
    use_effect(move || {
        let now = settings_gate(MISSION_PHASE.read().as_ref());
        let before = *last.peek();
        if before.is_some_and(|before| before != now) {
            on_change();
        }
        if before != Some(now) {
            last.set(Some(now));
        }
    });
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Extreme {
    pub value: f64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub t_plus_ms: Option<i64>,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct FlightMaximaView {
    #[serde(default)]
    pub tracking: bool,
    #[serde(default)]
    pub altitude: Vec<Extreme>,
    #[serde(default)]
    pub speed: Vec<Extreme>,
    #[serde(default)]
    pub acceleration: Vec<Extreme>,
    #[serde(default)]
    pub fc_altitude: Option<Extreme>,
    #[serde(default)]
    pub fc_speed: Option<Extreme>,
    #[serde(default)]
    pub fc_acceleration: Option<Extreme>,
}

pub(crate) static FLIGHT_MAXIMA: GlobalSignal<FlightMaximaView> =
    Signal::global(FlightMaximaView::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MaxQuantity {
    Altitude,
    Speed,
    Acceleration,
}

impl MaxQuantity {
    pub(crate) fn from_index(index: usize) -> MaxQuantity {
        match index {
            0 => MaxQuantity::Altitude,
            1 => MaxQuantity::Speed,
            _ => MaxQuantity::Acceleration,
        }
    }
}

/// One display line: "2810 m · T+25.0 s · FC Kalman altitude".
pub(crate) fn format_extreme(quantity: MaxQuantity, extreme: &Extreme) -> String {
    let value = match quantity {
        MaxQuantity::Altitude => format!("{:.0} m", extreme.value),
        MaxQuantity::Speed => format!("{:.1} m/s", extreme.value),
        MaxQuantity::Acceleration => format!(
            "{:.1} m/s² ({:.1} g)",
            extreme.value,
            extreme.value / 9.80665
        ),
    };
    let t_plus = extreme
        .t_plus_ms
        .map(|ms| format!(" · T+{:.1} s", ms as f64 / 1000.0))
        .unwrap_or_default();
    format!("{value}{t_plus} · {}", extreme.source)
}

impl FlightMaximaView {
    /// (authoritative FC value, GS values preferred first).
    pub(crate) fn quantity(&self, quantity: MaxQuantity) -> (Option<&Extreme>, &[Extreme]) {
        match quantity {
            MaxQuantity::Altitude => (self.fc_altitude.as_ref(), &self.altitude),
            MaxQuantity::Speed => (self.fc_speed.as_ref(), &self.speed),
            MaxQuantity::Acceleration => (self.fc_acceleration.as_ref(), &self.acceleration),
        }
    }
}

// ---------------------------------------------------------------------------
// Per-phase dashboard profiles
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct PhaseProfile {
    /// Card ids shown first, in this order, whatever their base visibility.
    #[serde(default)]
    pub top: Vec<String>,
    /// Card ids hidden in this phase.
    #[serde(default)]
    pub hidden: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct PhaseProfiles {
    #[serde(default = "default_true")]
    pub auto_switch: bool,
    #[serde(default)]
    pub profiles: BTreeMap<String, PhaseProfile>,
}

fn default_true() -> bool {
    true
}

pub(crate) const FLIGHT_CARD_IDS: [&str; 10] = [
    "flight-altitude",
    "flight-speed",
    "flight-accel",
    "flight-gyro-x",
    "flight-gyro-y",
    "flight-gyro-z",
    "flight-max-altitude",
    "flight-max-speed",
    "flight-max-accel",
    "flight-mini-map",
];

impl Default for PhaseProfiles {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            Phase::InFlight.key().to_string(),
            PhaseProfile {
                top: FLIGHT_CARD_IDS.iter().map(|id| id.to_string()).collect(),
                hidden: Vec::new(),
            },
        );
        profiles.insert(
            Phase::Landed.key().to_string(),
            PhaseProfile {
                top: [
                    "flight-mini-map",
                    "flight-max-altitude",
                    "flight-max-speed",
                    "flight-max-accel",
                ]
                .iter()
                .map(|id| id.to_string())
                .collect(),
                hidden: Vec::new(),
            },
        );
        Self {
            auto_switch: true,
            profiles,
        }
    }
}

impl PhaseProfiles {
    pub(crate) fn profile(&self, phase: Phase) -> Option<&PhaseProfile> {
        self.profiles.get(phase.key())
    }
    pub(crate) fn profile_mut(&mut self, phase: Phase) -> &mut PhaseProfile {
        self.profiles.entry(phase.key().to_string()).or_default()
    }
    pub(crate) fn valid(&self) -> bool {
        self.profiles.len() <= Phase::ALL.len()
            && self
                .profiles
                .keys()
                .all(|key| Phase::from_key(key).is_some())
            && self
                .profiles
                .values()
                .all(|p| p.top.len() <= 32 && p.hidden.len() <= 32)
    }
}

/// Display order for one phase: profile `top` cards first (forced visible),
/// then every other card in base order with base visibility unless hidden in
/// this phase. Returns (base index, visible).
pub(crate) fn profile_order(
    ids: &[&str],
    base_visible: &[bool],
    profile: Option<&PhaseProfile>,
) -> Vec<(usize, bool)> {
    let mut out = Vec::with_capacity(ids.len());
    let mut used = vec![false; ids.len()];
    if let Some(profile) = profile {
        for id in &profile.top {
            if let Some(index) = ids.iter().position(|card| card == id)
                && !used[index]
            {
                used[index] = true;
                out.push((index, true));
            }
        }
    }
    for (index, id) in ids.iter().enumerate() {
        if used[index] {
            continue;
        }
        let hidden = profile.is_some_and(|p| p.hidden.iter().any(|h| h == id));
        out.push((index, base_visible[index] && !hidden));
    }
    out
}

// ---------------------------------------------------------------------------
// Switch to Map after landing
// ---------------------------------------------------------------------------

/// Switch exactly once per landing episode (keyed by the phase's `since_ms`),
/// only on a live transition into Landed seen while the dashboard is open.
pub(crate) fn should_switch_to_map(
    previous: Option<Phase>,
    current: &MissionPhaseView,
    setting_enabled: bool,
    dashboard_open: bool,
    already_switched_for: Option<i64>,
) -> bool {
    setting_enabled
        && dashboard_open
        && current.phase == Phase::Landed
        && previous.is_some_and(|p| p != Phase::Landed)
        && already_switched_for != Some(current.since_ms)
}

#[cfg(test)]
mod tests;

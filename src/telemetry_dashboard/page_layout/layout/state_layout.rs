//! Actions and state tab layouts.
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionsTabLayout {
    #[serde(default)]
    pub disable_actions_by_default: bool,
    #[serde(default = "default_show_flight_setup")]
    pub show_flight_setup: bool,
    #[serde(default = "default_show_fill_targets")]
    pub show_fill_targets: bool,
    #[serde(default = "default_fill_targets_require_actions_enabled")]
    pub fill_targets_require_actions_enabled: bool,
    pub actions: Vec<ActionSpec>,
    /// Names of controls that are not buttons here (the HITL interlocks).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<ControlLabel>,
    /// The fill-target fluids to edit, in order, with their names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fill_target_fluids: Vec<FillTargetFluidSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlLabel {
    pub cmd: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FillTargetFluidSpec {
    /// The fluid's key in `/api/fill_targets`.
    pub id: String,
    pub label: String,
}

pub(super) fn default_show_flight_setup() -> bool {
    true
}

pub(super) fn default_show_fill_targets() -> bool {
    true
}

pub(super) fn default_fill_targets_require_actions_enabled() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSpec {
    #[serde(default)]
    pub group: String,
    pub label: String,
    pub cmd: String,
    pub border: String,
    pub bg: String,
    pub fg: String,
    #[serde(default)]
    pub illuminated: bool,
    #[serde(default)]
    pub spacer_before: bool,
    #[serde(default)]
    pub spacer_after: bool,
    #[serde(default)]
    pub new_row_before: bool,
    #[serde(default)]
    pub new_row_after: bool,
    #[serde(default)]
    pub spacer_row_before: bool,
    #[serde(default)]
    pub spacer_row_after: bool,
    /// Actions-tab section the backend assigns this command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<ActionSection>,
    /// The section's operator label the backend serves with it (the watch
    /// header); `None` from an older station.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_label: Option<String>,
    /// The button's colour role the backend serves (GroundStation
    /// `sequences::control_role`); the colours come from the shared table
    /// `watch/action-roles.json` (`actions::tile_style`). `None` from an
    /// older station: the section's role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The confirmation the backend asks for before this command is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<ActionConfirm>,
}

/// A backend-supplied confirmation dialog (GroundStation `layout::ActionConfirm`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionConfirm {
    pub title: String,
    pub message: String,
    pub button: String,
}

/// Actions-tab section (GroundStation `sequences::ControlSection`); see
/// `action_sections` for per-mode order and collapsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionSection {
    Safety,
    FillSystem,
    Sequences,
    FlightComputer,
    AvBay,
    Recovery,
    Testing,
    /// Integrated ground test (IgtEnter, IgtLivePyro, IgtDryRun, IgtExit).
    GroundTest,
    /// An action the layout gave no known section (a custom or older layout,
    /// or a section this client does not know). Never dropped: shown open.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateTabLayout {
    pub states: Vec<StateLayout>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateLayout {
    pub states: Vec<String>,
    pub sections: Vec<StateSection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateSection {
    pub title: Option<String>,
    pub widgets: Vec<StateWidget>,
    pub style: Option<StateSectionStyle>,
    #[serde(default)]
    pub value_layout: StateSectionValueLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StateSectionValueLayout {
    #[default]
    Auto,
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateWidget {
    pub kind: StateWidgetKind,
    pub data_type: Option<String>,
    pub chart_series: Option<Vec<ChartSeriesSpec>>,
    pub items: Option<Vec<SummaryItem>>,
    pub chart_title: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    #[serde(default)]
    pub full_width: bool,
    #[serde(default)]
    pub width_fraction: Option<f64>,
    pub actions: Option<Vec<String>>,
    pub valves: Option<Vec<SummaryItem>>,
    pub valve_colors: Option<ValveColorSet>,
    pub boolean_labels: Option<BooleanLabels>,
    pub valve_labels: Option<Vec<BooleanLabels>>,
    pub summary_style: Option<SummaryCardStyle>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSeriesSpec {
    pub data_type: String,
    pub index: usize,
    pub sender_id: Option<String>,
    pub label: Option<String>,
    #[serde(default)]
    pub display_filter: Option<DataDisplayFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BooleanLabels {
    pub true_label: String,
    pub false_label: String,
    pub unknown_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValveColor {
    pub bg: String,
    pub border: String,
    pub fg: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValveColorSet {
    pub open: Option<ValveColor>,
    pub closed: Option<ValveColor>,
    pub unknown: Option<ValveColor>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummaryItem {
    pub label: String,
    pub index: usize,
    pub formatter: Option<ValueFormatter>,
    /// A fluid id of `/api/fill_targets` (any propellant name decodes).
    #[serde(default)]
    pub fill_target_fluid: Option<String>,
    #[serde(default)]
    pub fill_target_kind: Option<FillTargetValueKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateSectionStyle {
    pub background: Option<String>,
    pub border: Option<String>,
    pub title_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummaryCardStyle {
    pub background: Option<String>,
    pub border: Option<String>,
    pub label_color: Option<String>,
    pub value_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValueFormatter {
    pub kind: Option<ValueFormatKind>,
    pub precision: Option<usize>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ValueFormatKind {
    #[default]
    Number,
    Integer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillTargetValueKind {
    MassKg,
    PressurePsi,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum StateWidgetKind {
    BoardStatus,
    Summary,
    Chart,
    ValveState,
    Map,
    Actions,
}

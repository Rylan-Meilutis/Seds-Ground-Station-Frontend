use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutConfig {
    #[serde(default, skip_serializing_if = "phase_version_is_legacy")]
    pub flight_phase_version: u8,
    #[serde(default)]
    pub test_fire_mode: bool,
    /// The live-diagram view for the station's mode (GroundStation resolves
    /// the layout's `live_diagrams` map); absent from older stations and
    /// replay bundles (`live_diagrams::mode_view` falls back to the mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_diagram: Option<String>,
    pub version: u32,
    #[serde(default)]
    pub branding: BrandingConfig,
    #[serde(default)]
    pub theme: ThemeConfig,
    #[serde(default = "default_main_tabs")]
    pub main_tabs: Vec<String>,
    pub connection_tab: ConnectionTabLayout,
    #[serde(default)]
    pub network_tab: NetworkTabLayout,
    pub actions_tab: ActionsTabLayout,
    pub data_tab: DataTabLayout,
    pub state_tab: StateTabLayout,
    #[serde(default)]
    pub battery: BatteryLayoutConfig,
    /// Which rows are GPS fixes and where latitude, longitude and altitude
    /// sit in them; omitted: [`super::vehicle_bindings`]' built-in types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps: Option<GpsLayout>,
    /// Watch item channels by item id; an item not listed keeps its
    /// built-in channels (`watch_companion::registry`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch_items: Vec<WatchItemBinding>,
    /// The readings the station chose for the phone's lock-screen live
    /// status (`super::live_activity`); omitted: none are shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_summary: Vec<LiveSummaryItem>,
}

/// One lock-screen reading: the newest finite value of `channels`, shown as
/// `label value unit` with `decimals` (GroundStation `layout.rs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveSummaryItem {
    pub label: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default = "default_live_summary_decimals")]
    pub decimals: u8,
    pub channels: Vec<WatchChannel>,
}

fn default_live_summary_decimals() -> u8 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpsLayout {
    /// Data types carrying a fix, in preference order.
    pub data_types: Vec<String>,
    #[serde(default)]
    pub lat_index: usize,
    #[serde(default = "default_gps_lon_index")]
    pub lon_index: usize,
    #[serde(default = "default_gps_alt_index")]
    pub alt_index: usize,
}

fn default_gps_lon_index() -> usize {
    1
}

fn default_gps_alt_index() -> usize {
    2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchItemBinding {
    pub id: String,
    pub channels: Vec<WatchChannel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchChannel {
    pub data_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<String>,
    #[serde(default)]
    pub index: usize,
}

fn phase_version_is_legacy(version: &u8) -> bool {
    *version == 0
}

fn default_main_tabs() -> Vec<String> {
    vec![
        "state".to_string(),
        "connection-status".to_string(),
        "map".to_string(),
        "actions".to_string(),
        "firmware-update".to_string(),
        "calibration".to_string(),
        "mission".to_string(),
        "crew-voice".to_string(),
        "stream-manager".to_string(),
        "media".to_string(),
        "vehicle".to_string(),
        "notifications".to_string(),
        "warnings".to_string(),
        "errors".to_string(),
        "data".to_string(),
        "network-topology".to_string(),
        "detailed".to_string(),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BrandingConfig {
    pub app_name: Option<String>,
    pub dashboard_title: Option<String>,
    #[serde(default)]
    pub tab_labels: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ThemePresetLabel {
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub es: String,
    #[serde(default)]
    pub fr: String,
}

impl ThemePresetLabel {
    pub fn localized(&self, language: &str, fallback: &str) -> String {
        let candidate = match language {
            "es" if !self.es.trim().is_empty() => self.es.trim(),
            "fr" if !self.fr.trim().is_empty() => self.fr.trim(),
            _ if !self.en.trim().is_empty() => self.en.trim(),
            _ => fallback,
        };
        candidate.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemePresetDefinition {
    pub id: String,
    #[serde(default)]
    pub label: ThemePresetLabel,
    #[serde(default)]
    pub theme: ThemeConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ThemePresetCatalog {
    #[serde(default)]
    pub presets: Vec<ThemePresetDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeConfig {
    #[serde(default = "default_app_background")]
    pub app_background: String,
    #[serde(default = "default_panel_background")]
    pub panel_background: String,
    #[serde(default = "default_panel_background_alt")]
    pub panel_background_alt: String,
    #[serde(default = "default_overlay_background")]
    pub overlay_background: String,
    #[serde(default = "default_border")]
    pub border: String,
    #[serde(default = "default_border_strong")]
    pub border_strong: String,
    #[serde(default = "default_border_soft")]
    pub border_soft: String,
    #[serde(default = "default_text_primary")]
    pub text_primary: String,
    #[serde(default = "default_text_secondary")]
    pub text_secondary: String,
    #[serde(default = "default_text_muted")]
    pub text_muted: String,
    #[serde(default = "default_text_soft")]
    pub text_soft: String,
    #[serde(default = "default_button_background")]
    pub button_background: String,
    #[serde(default = "default_button_border")]
    pub button_border: String,
    #[serde(default = "default_button_text")]
    pub button_text: String,
    #[serde(default = "default_tab_shell_background")]
    pub tab_shell_background: String,
    #[serde(default = "default_tab_shell_border")]
    pub tab_shell_border: String,
    #[serde(default = "default_info_accent")]
    pub info_accent: String,
    #[serde(default = "default_info_background")]
    pub info_background: String,
    #[serde(default = "default_info_text")]
    pub info_text: String,
    #[serde(default = "default_success_text")]
    pub success_text: String,
    #[serde(default = "default_warning_background")]
    pub warning_background: String,
    #[serde(default = "default_warning_border")]
    pub warning_border: String,
    #[serde(default = "default_warning_text")]
    pub warning_text: String,
    #[serde(default = "default_error_background")]
    pub error_background: String,
    #[serde(default = "default_error_border")]
    pub error_border: String,
    #[serde(default = "default_error_text")]
    pub error_text: String,
    #[serde(default = "default_notification_background")]
    pub notification_background: String,
    #[serde(default = "default_notification_border")]
    pub notification_border: String,
    #[serde(default = "default_notification_text")]
    pub notification_text: String,
    #[serde(default = "default_main_tab_accents")]
    pub main_tab_accents: HashMap<String, String>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            app_background: default_app_background(),
            panel_background: default_panel_background(),
            panel_background_alt: default_panel_background_alt(),
            overlay_background: default_overlay_background(),
            border: default_border(),
            border_strong: default_border_strong(),
            border_soft: default_border_soft(),
            text_primary: default_text_primary(),
            text_secondary: default_text_secondary(),
            text_muted: default_text_muted(),
            text_soft: default_text_soft(),
            button_background: default_button_background(),
            button_border: default_button_border(),
            button_text: default_button_text(),
            tab_shell_background: default_tab_shell_background(),
            tab_shell_border: default_tab_shell_border(),
            info_accent: default_info_accent(),
            info_background: default_info_background(),
            info_text: default_info_text(),
            success_text: default_success_text(),
            warning_background: default_warning_background(),
            warning_border: default_warning_border(),
            warning_text: default_warning_text(),
            error_background: default_error_background(),
            error_border: default_error_border(),
            error_text: default_error_text(),
            notification_background: default_notification_background(),
            notification_border: default_notification_border(),
            notification_text: default_notification_text(),
            main_tab_accents: default_main_tab_accents(),
        }
    }
}

fn default_app_background() -> String {
    "#030712".to_string()
}
fn default_panel_background() -> String {
    "#0b1628".to_string()
}
fn default_panel_background_alt() -> String {
    "#142033".to_string()
}
fn default_overlay_background() -> String {
    "#030712ee".to_string()
}
fn default_border() -> String {
    "#314156".to_string()
}
fn default_border_strong() -> String {
    "#50627c".to_string()
}
fn default_border_soft() -> String {
    "#1a2638".to_string()
}
fn default_text_primary() -> String {
    "#edf3ff".to_string()
}
fn default_text_secondary() -> String {
    "#d3def1".to_string()
}
fn default_text_muted() -> String {
    "#9fb0c7".to_string()
}
fn default_text_soft() -> String {
    "#7f94b2".to_string()
}
fn default_button_background() -> String {
    "#162235".to_string()
}
fn default_button_border() -> String {
    "#42536d".to_string()
}
fn default_button_text() -> String {
    "#f3f7ff".to_string()
}
fn default_tab_shell_background() -> String {
    "#08111dee".to_string()
}
fn default_tab_shell_border() -> String {
    "#42536d".to_string()
}
fn default_info_accent() -> String {
    "#7cc6ff".to_string()
}
fn default_info_background() -> String {
    "#11233a".to_string()
}
fn default_info_text() -> String {
    "#d8eeff".to_string()
}
fn default_success_text() -> String {
    "#6ee7b7".to_string()
}
fn default_warning_background() -> String {
    "#3a2a0f".to_string()
}
fn default_warning_border() -> String {
    "#f4b860".to_string()
}
fn default_warning_text() -> String {
    "#fde7b0".to_string()
}
fn default_error_background() -> String {
    "#3a1620".to_string()
}
fn default_error_border() -> String {
    "#f07c96".to_string()
}
fn default_error_text() -> String {
    "#ffd1db".to_string()
}
fn default_notification_background() -> String {
    "#102748".to_string()
}
fn default_notification_border() -> String {
    "#4b8bff".to_string()
}
fn default_notification_text() -> String {
    "#d9ebff".to_string()
}
fn default_main_tab_accents() -> HashMap<String, String> {
    HashMap::from([
        ("state".to_string(), "#67c8ff".to_string()),
        ("connection-status".to_string(), "#3ccfdc".to_string()),
        ("detailed".to_string(), "#4ab4ff".to_string()),
        ("map".to_string(), "#58d68d".to_string()),
        ("actions".to_string(), "#b8a0ff".to_string()),
        ("firmware-update".to_string(), "#22d3ee".to_string()),
        ("calibration".to_string(), "#40d4c4".to_string()),
        ("mission".to_string(), "#ef4444".to_string()),
        ("vehicle".to_string(), "#38bdf8".to_string()),
        ("notifications".to_string(), "#63a4ff".to_string()),
        ("warnings".to_string(), "#f3c969".to_string()),
        ("errors".to_string(), "#ff8ca1".to_string()),
        ("data".to_string(), "#ff9b5c".to_string()),
        ("network-topology".to_string(), "#9f7cff".to_string()),
    ])
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionTabLayout {
    pub sections: Vec<ConnectionSection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionSection {
    pub kind: ConnectionSectionKind,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct NetworkTabLayout {
    #[serde(default)]
    pub enabled: bool,
    pub title: Option<String>,
    #[serde(default)]
    pub expected_boards: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionSectionKind {
    BoardStatus,
    Latency,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataTabLayout {
    pub tabs: Vec<DataTabSpec>,
    #[serde(default)]
    pub sender_split_data_types: Vec<String>,
    #[serde(default)]
    pub default_display_filter: Option<DataDisplayFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataTabSpec {
    pub id: String,
    pub label: String,
    pub channels: Vec<String>,
    pub chart: Option<DataTabChart>,
    pub chart_groups: Option<Vec<DataChartGroup>>,
    pub subtabs: Option<Vec<DataSubtabSpec>>,
    pub boolean_labels: Option<BooleanLabels>,
    pub channel_boolean_labels: Option<Vec<BooleanLabels>>,
    pub channel_formatters: Option<Vec<ValueFormatter>>,
    pub show_min_max: Option<bool>,
    #[serde(default)]
    pub display_filter: Option<DataDisplayFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataSubtabSpec {
    pub id: String,
    pub label: String,
    pub data_type: Option<String>,
    pub sender_id: Option<String>,
    pub channels: Option<Vec<String>>,
    pub chart: Option<DataTabChart>,
    pub chart_groups: Option<Vec<DataChartGroup>>,
    pub summary_items: Option<Vec<DataSummaryItem>>,
    pub boolean_labels: Option<BooleanLabels>,
    pub channel_boolean_labels: Option<Vec<BooleanLabels>>,
    pub channel_formatters: Option<Vec<ValueFormatter>>,
    pub show_min_max: Option<bool>,
    #[serde(default)]
    pub display_filter: Option<DataDisplayFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataChartGroup {
    pub title: Option<String>,
    pub data_type: Option<String>,
    pub sender_id: Option<String>,
    pub labels: Option<Vec<String>>,
    pub channels: Vec<usize>,
    pub chart_series: Option<Vec<ChartSeriesSpec>>,
    pub scale_mode: Option<DataChartScaleMode>,
    #[serde(default)]
    pub display_filter: Option<DataDisplayFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataChartScaleMode {
    Shared,
    PerSeries,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataSummaryItem {
    pub label: String,
    pub data_type: String,
    pub index: usize,
    pub sender_id: Option<String>,
    pub formatter: Option<ValueFormatter>,
    pub boolean_labels: Option<BooleanLabels>,
    pub show_min_max: Option<bool>,
    #[serde(default)]
    pub display_filter: Option<DataDisplayFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataDisplayFilter {
    #[serde(default = "default_data_display_filter_enabled")]
    pub enabled: bool,
    pub kind: DataDisplayFilterKind,
    #[serde(default)]
    pub window_ms: Option<u64>,
    #[serde(default)]
    pub cutoff_hz: Option<f32>,
    #[serde(default)]
    pub alpha: Option<f32>,
    #[serde(default)]
    pub deadband: Option<f32>,
    #[serde(default)]
    pub max_rate_per_sec: Option<f32>,
}

fn default_data_display_filter_enabled() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataDisplayFilterKind {
    Raw,
    TimeAverage,
    LowPass,
    HighPass,
    ExponentialAverage,
    Median,
    MinMax,
    Deadband,
    RateLimit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BatteryLayoutConfig {
    #[serde(default)]
    pub estimator: BatteryEstimatorConfig,
    #[serde(default)]
    pub sources: Vec<BatterySourceConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatteryEstimatorConfig {
    #[serde(default = "default_battery_window_seconds")]
    pub window_seconds: u64,
    #[serde(default = "default_battery_min_drop_rate_v_per_min")]
    pub min_drop_rate_v_per_min: f32,
}

impl Default for BatteryEstimatorConfig {
    fn default() -> Self {
        Self {
            window_seconds: default_battery_window_seconds(),
            min_drop_rate_v_per_min: default_battery_min_drop_rate_v_per_min(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatterySourceConfig {
    pub id: String,
    pub label: String,
    pub sender_id: String,
    #[serde(default = "default_battery_input_data_type")]
    pub input_data_type: String,
    pub percent_data_type: String,
    pub drop_rate_data_type: String,
    pub remaining_minutes_data_type: String,
    pub empty_voltage: f32,
    pub full_voltage: f32,
    #[serde(default = "default_battery_curve_exponent")]
    pub curve_exponent: f32,
}

fn default_battery_window_seconds() -> u64 {
    300
}

fn default_battery_min_drop_rate_v_per_min() -> f32 {
    0.005
}

fn default_battery_input_data_type() -> String {
    String::new()
}

fn default_battery_curve_exponent() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataTabChart {
    pub enabled: bool,
}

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

fn default_show_flight_setup() -> bool {
    true
}

fn default_show_fill_targets() -> bool {
    true
}

fn default_fill_targets_require_actions_enabled() -> bool {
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

impl LayoutConfig {
    pub fn validate(&self) -> Result<(), String> {
        let mut main_tab_ids = HashSet::new();
        for tab in &self.main_tabs {
            let trimmed = tab.trim();
            if trimmed.is_empty() {
                return Err("layout contains an empty main tab id".to_string());
            }
            let known = matches!(
                trimmed,
                "state"
                    | "connection-status"
                    | "map"
                    | "actions"
                    | "firmware-update"
                    | "calibration"
                    | "mission"
                    | "crew-voice"
                    | "stream-manager"
                    | "my-dashboard"
                    | "media"
                    | "live-stream"
                    | "vehicle"
                    | "messages"
                    | "notifications"
                    | "warnings"
                    | "errors"
                    | "data"
                    | "detailed"
                    | "network-topology"
            );
            if !known {
                return Err(format!("layout contains unknown main tab id '{trimmed}'"));
            }
            if !main_tab_ids.insert(trimmed.to_string()) {
                return Err(format!("layout contains duplicate main tab id '{trimmed}'"));
            }
        }

        let mut tab_ids = HashSet::new();
        let mut tab_channel_counts = HashMap::new();
        for tab in &self.data_tab.tabs {
            if tab.id.trim().is_empty() {
                return Err("layout contains a data tab with an empty id".to_string());
            }
            if !tab_ids.insert(tab.id.clone()) {
                return Err(format!(
                    "layout contains duplicate data tab id '{}'",
                    tab.id
                ));
            }
            if tab.label.trim().is_empty() {
                return Err(format!("data tab '{}' has an empty label", tab.id));
            }
            tab_channel_counts.insert(tab.id.clone(), tab.channels.len());
            if let Some(channel_labels) = &tab.channel_boolean_labels
                && channel_labels.len() > tab.channels.len()
            {
                return Err(format!(
                    "data tab '{}' has more channel boolean labels than channels",
                    tab.id
                ));
            }
            if let Some(channel_formatters) = &tab.channel_formatters
                && channel_formatters.len() > tab.channels.len()
            {
                return Err(format!(
                    "data tab '{}' has more channel formatters than channels",
                    tab.id
                ));
            }

            if let Some(chart_groups) = &tab.chart_groups {
                for (group_idx, group) in chart_groups.iter().enumerate() {
                    let group_channel_count = group
                        .data_type
                        .as_ref()
                        .and_then(|data_type| tab_channel_counts.get(data_type).copied())
                        .unwrap_or(tab.channels.len());
                    if group.data_type.is_none()
                        && group
                            .channels
                            .iter()
                            .any(|index| *index >= group_channel_count)
                    {
                        return Err(format!(
                            "data tab '{}' chart group {group_idx} references a channel index outside the tab channel list",
                            tab.id
                        ));
                    }
                    validate_chart_series(
                        group.chart_series.as_deref(),
                        &tab_channel_counts,
                        &format!("data tab '{}' chart group {group_idx}", tab.id),
                    )?;
                }
            }

            if let Some(subtabs) = &tab.subtabs {
                for (subtab_idx, subtab) in subtabs.iter().enumerate() {
                    let subtab_channel_count = subtab.channels.as_ref().map_or(
                        subtab
                            .data_type
                            .as_ref()
                            .and_then(|data_type| tab_channel_counts.get(data_type).copied())
                            .unwrap_or(tab.channels.len()),
                        Vec::len,
                    );
                    if let Some(chart_groups) = &subtab.chart_groups {
                        for (group_idx, group) in chart_groups.iter().enumerate() {
                            if group.data_type.is_none()
                                && group
                                    .channels
                                    .iter()
                                    .any(|index| *index >= subtab_channel_count)
                            {
                                return Err(format!(
                                    "data tab '{}' subtab {subtab_idx} chart group {group_idx} references a channel index outside the subtab channel list",
                                    tab.id
                                ));
                            }
                            validate_chart_series(
                                group.chart_series.as_deref(),
                                &tab_channel_counts,
                                &format!(
                                    "data tab '{}' subtab {subtab_idx} chart group {group_idx}",
                                    tab.id
                                ),
                            )?;
                        }
                    }
                }
            }
        }

        for (state_idx, state) in self.state_tab.states.iter().enumerate() {
            for (section_idx, section) in state.sections.iter().enumerate() {
                for (widget_idx, widget) in section.widgets.iter().enumerate() {
                    if matches!(widget.kind, StateWidgetKind::Summary)
                        && widget.items.as_ref().is_none_or(Vec::is_empty)
                    {
                        return Err(format!(
                            "state layout entry {state_idx}, section {section_idx}, widget {widget_idx} is a summary with no items"
                        ));
                    }
                    if matches!(widget.kind, StateWidgetKind::Summary)
                        && widget.items.as_ref().is_some_and(|items| {
                            items.iter().any(|item| {
                                item.fill_target_fluid.is_some() != item.fill_target_kind.is_some()
                            })
                        })
                    {
                        return Err(format!(
                            "state layout entry {state_idx}, section {section_idx}, widget {widget_idx} has summary items with incomplete fill target source metadata"
                        ));
                    }
                    validate_chart_series(
                        widget.chart_series.as_deref(),
                        &tab_channel_counts,
                        &format!(
                            "state layout entry {state_idx}, section {section_idx}, widget {widget_idx}"
                        ),
                    )?;
                }
            }
        }

        for board_id in &self.network_tab.expected_boards {
            let trimmed = board_id.trim();
            if trimmed.is_empty() {
                return Err("layout contains an empty expected board id".to_string());
            }
        }

        Ok(())
    }
}

fn validate_chart_series(
    series: Option<&[ChartSeriesSpec]>,
    tab_channel_counts: &HashMap<String, usize>,
    context: &str,
) -> Result<(), String> {
    let Some(series) = series else {
        return Ok(());
    };

    for (series_idx, spec) in series.iter().enumerate() {
        if spec.data_type.trim().is_empty() {
            return Err(format!(
                "{context} chart series {series_idx} has an empty data_type"
            ));
        }
        if let Some(channel_count) = tab_channel_counts.get(&spec.data_type)
            && spec.index >= *channel_count
        {
            return Err(format!(
                "{context} chart series {series_idx} references index {} outside data type '{}' channel count {channel_count}",
                spec.index, spec.data_type
            ));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::LayoutConfig;

    #[test]
    fn parses_layout_endpoint_payload() {
        let payload = r##"{
            "version": 1,
            "connection_tab": {
                "sections": [
                    { "kind": "board_status", "title": "Board Status" }
                ]
            },
            "actions_tab": {
                "actions": [
                    {
                        "label": "Launch",
                        "cmd": "Launch",
                        "border": "#22c55e",
                        "bg": "#022c22",
                        "fg": "#bbf7d0"
                    }
                ]
            },
            "data_tab": {
                "tabs": [
                    {
                        "id": "GYRO_DATA",
                        "label": "GYRO_DATA",
                        "channels": ["Roll", "Pitch", "Yaw"],
                        "chart": { "enabled": true }
                    }
                ]
            },
            "state_tab": {
                "states": [
                    {
                        "states": ["Startup"],
                        "sections": [
                            {
                                "title": "Connected Devices",
                                "widgets": [
                                    { "kind": "board_status" }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"##;

        let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout payload");

        assert_eq!(layout.version, 1);
        assert_eq!(layout.connection_tab.sections.len(), 1);
        assert_eq!(layout.actions_tab.actions.len(), 1);
        assert_eq!(layout.data_tab.tabs[0].channels.len(), 3);
        assert_eq!(layout.state_tab.states.len(), 1);
    }

    #[test]
    fn validates_documented_full_layout_example() {
        let payload = include_str!("../../../docs/api-examples/layout.full.json");
        let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout json");

        layout
            .validate()
            .expect("documented layout should validate");
    }

    #[test]
    fn parses_chart_series_sender_id() {
        let payload = r##"{
            "version": 1,
            "connection_tab": { "sections": [{ "kind": "board_status", "title": "Board Status" }] },
            "actions_tab": { "actions": [] },
            "data_tab": {
                "tabs": [
                    {
                        "id": "BATTERY_VOLTAGE",
                        "label": "Battery",
                        "channels": ["Voltage"],
                        "chart": { "enabled": true }
                    }
                ]
            },
            "state_tab": {
                "states": [
                    {
                        "states": ["Startup"],
                        "sections": [
                            {
                                "title": "Power",
                                "widgets": [
                                    {
                                        "kind": "chart",
                                        "chart_series": [
                                            {
                                                "data_type": "BATTERY_VOLTAGE",
                                                "index": 0,
                                                "sender_id": "PB",
                                                "label": "AV Bay"
                                            }
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"##;

        let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout payload");
        let series = layout.state_tab.states[0].sections[0].widgets[0]
            .chart_series
            .as_ref()
            .expect("chart series");

        assert_eq!(series[0].sender_id.as_deref(), Some("PB"));
        layout
            .validate()
            .expect("sender-aware chart series validates");
    }

    #[test]
    fn rejects_known_chart_series_index_outside_channel_count() {
        let payload = r##"{
            "version": 1,
            "connection_tab": { "sections": [{ "kind": "board_status", "title": "Board Status" }] },
            "actions_tab": { "actions": [] },
            "data_tab": {
                "tabs": [
                    {
                        "id": "BATTERY_VOLTAGE",
                        "label": "Battery",
                        "channels": ["Voltage"],
                        "chart": { "enabled": true }
                    }
                ]
            },
            "state_tab": {
                "states": [
                    {
                        "states": ["Startup"],
                        "sections": [
                            {
                                "title": "Power",
                                "widgets": [
                                    {
                                        "kind": "chart",
                                        "chart_series": [
                                            {
                                                "data_type": "BATTERY_VOLTAGE",
                                                "index": 3,
                                                "label": "Bad"
                                            }
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"##;

        let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout payload");
        let err = layout
            .validate()
            .expect_err("invalid series index should fail");

        assert!(err.contains("outside data type 'BATTERY_VOLTAGE' channel count 1"));
    }
}

#[cfg(test)]
mod chamber_layout_contract {
    #[test]
    fn chamber_documented_layout_decodes_with_psig_units() {
        let layout: super::LayoutConfig =
            serde_json::from_str(include_str!("../../../docs/api-examples/layout.full.json"))
                .unwrap();
        layout.validate().unwrap();
        let pressure = layout
            .data_tab
            .tabs
            .iter()
            .find(|x| x.id == "COMBUSTION_CHAMBER_PRESSURE")
            .unwrap();
        assert_eq!(
            pressure.channel_formatters.as_ref().unwrap()[0]
                .suffix
                .as_deref(),
            Some(" psig")
        );
    }
}

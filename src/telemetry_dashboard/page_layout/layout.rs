use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[path = "layout/theme.rs"]
mod theme;
pub use theme::*;
#[path = "layout/data_layout.rs"]
mod data_layout;
pub use data_layout::*;
#[path = "layout/state_layout.rs"]
mod state_layout;
pub use state_layout::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutConfig {
    #[serde(default, skip_serializing_if = "phase_version_is_legacy")]
    pub flight_phase_version: u8,
    #[serde(default)]
    pub test_fire_mode: bool,
    /// How long after the launch-clock anchor the dashboard keeps its launch
    /// capture, in ms (GroundStation `layout.launch_capture_window_ms`);
    /// absent from older stations and saved layouts:
    /// [`LayoutConfig::launch_capture_window_ms`] falls back to the mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_capture_window_ms: Option<u32>,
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
    /// Channels another board also measures (GroundStation `layout.rs`
    /// `StandIn`): while `channel` has no fresh finite value the UI shows
    /// `source`'s, with the source's sender (`telemetry_runtime::stand_in`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stand_ins: Vec<StandIn>,
    /// Status channels that stand in for a reading ("No sensor"); see
    /// `super::super::sensor_freshness`. Omitted: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_statuses: Vec<ChannelStatusBinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StandIn {
    pub channel: WatchChannel,
    pub source: WatchChannel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_ms: Option<u64>,
}

/// A reading and the status channel whose labelled values replace it
/// (GroundStation `layout.rs` `ChannelStatusBinding`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelStatusBinding {
    pub data_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<String>,
    #[serde(default)]
    pub index: usize,
    pub status: WatchChannel,
    /// Status value as an integer in text (`"1"`) to the label shown.
    #[serde(default)]
    pub labels: std::collections::BTreeMap<String, String>,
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
        "replay".to_string(),
        "notifications".to_string(),
        "warnings".to_string(),
        "errors".to_string(),
        "data".to_string(),
        "network-topology".to_string(),
        "detailed".to_string(),
    ]
}

impl LayoutConfig {
    /// The dashboard's launch capture window: the station's, else 30 s in a
    /// test fire and 10 min otherwise (what the app used before stations
    /// served it).
    pub fn launch_capture_window_ms(&self) -> i64 {
        self.launch_capture_window_ms
            .map(i64::from)
            .unwrap_or(if self.test_fire_mode { 30_000 } else { 600_000 })
    }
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
                    | "replay"
                    | "3d-replay"
                    | "vehicle"
                    | "messages"
                    | "notifications"
                    | "warnings"
                    | "errors"
                    | "data"
                    | "detailed"
                    | "simulator"
                    | "flightforge"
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
#[path = "layout/tests.rs"]
mod tests;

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

#[cfg(test)]
mod flightforge_layout_tests {
    use super::*;

    #[test]
    fn a_station_can_list_both_simulation_pages() {
        let mut layout: LayoutConfig = serde_json::from_str(include_str!(
            "../../../docs/api-examples/layout.minimal.json"
        ))
        .unwrap();
        layout.main_tabs = vec!["simulator".into(), "flightforge".into()];
        assert_eq!(layout.validate(), Ok(()));
        layout.main_tabs.push("unknown-page".into());
        assert!(layout.validate().is_err());
    }
}

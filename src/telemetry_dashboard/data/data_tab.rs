/// label, min, max, (value, stale last-value note), colour.
type SummaryCardValues = (
    String,
    Option<String>,
    Option<String>,
    (String, Option<String>),
    &'static str,
);
use super::layout::{
    BooleanLabels, ChartSeriesSpec, DataChartGroup, DataChartScaleMode, DataSubtabSpec,
    DataSummaryItem, DataTabLayout, DataTabSpec, ThemeConfig, ValueFormatKind, ValueFormatter,
};
use dioxus::prelude::*;
use dioxus_signals::{Signal, WritableExt};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::data_chart::{
    CHART_GRID_BOTTOM_PAD, CHART_GRID_LEFT, CHART_GRID_RIGHT_PAD, CHART_GRID_TOP,
    CHART_Y_LABEL_LEFT, CHART_Y_LABEL_MAX_WIDTH, ChartCanvas, SeriesSwatch, charts_cache_get,
    charts_cache_get_multi_series_per_series_with_grid, charts_cache_get_subset,
    charts_cache_get_subset_per_series_with_grid, charts_cache_source_generation,
    charts_cache_source_generation_multi, sender_scoped_chart_key, series_color,
    use_chart_panel_visibility,
};
use super::{
    CHART_RENDER_EPOCH, TELEMETRY_RENDER_EPOCH, latest_telemetry_row, latest_telemetry_value,
    persist, reseed_note_banner, reseed_status_note, telemetry_channel_minmax, translate_text,
};

mod effective;
use effective::*;
mod panels;
use panels::*;
mod chart_group;
use chart_group::*;
mod summary;
pub(in crate::telemetry_dashboard) use summary::*;

/// One Data tab view whose chart panels the viewer arranges in Settings →
/// Layout. Views that draw from the same source share one arrangement.
#[derive(Clone, PartialEq, Debug)]
pub(in crate::telemetry_dashboard) struct DataPanelPage {
    /// The panel store's page name (`data-<chart key>`).
    pub page: String,
    /// "Tab › Subtab".
    pub title: String,
    /// Panel id and title, in the layout's order.
    pub panels: Vec<(String, String)>,
}

/// Every Data tab view with charts, as the Data tab draws them: the same
/// layout adjustments, chart keys and panel ids.
pub(in crate::telemetry_dashboard) fn data_panel_pages(
    layout: DataTabLayout,
    fill_source: Option<&str>,
) -> Vec<DataPanelPage> {
    let mut layout = super::data_groups::with_grouped_views(layout_for_fill_source(
        super::igniter_sense_panel::with_tab(layout),
        fill_source,
    ));
    super::igt::label_simulated_series(&mut layout);
    let mut pages: Vec<DataPanelPage> = Vec::new();
    for tab in &layout.tabs {
        let subtabs: Vec<Option<&DataSubtabSpec>> = match tab.subtabs.as_ref() {
            Some(subtabs) if !subtabs.is_empty() => subtabs.iter().map(Some).collect(),
            _ => vec![None],
        };
        for subtab in subtabs {
            let chart_enabled = subtab
                .and_then(|subtab| subtab.chart.as_ref().map(|c| c.enabled))
                .or_else(|| tab.chart.as_ref().map(|c| c.enabled))
                .unwrap_or(true);
            if !chart_enabled {
                continue;
            }
            let labels = effective_labels(Some(tab), subtab);
            let summary_count = subtab
                .and_then(|subtab| subtab.summary_items.as_ref())
                .map_or(0, Vec::len);
            let groups = effective_chart_groups(Some(tab), subtab, labels.len(), summary_count);
            let chart_key = effective_source(Some(tab), subtab)
                .as_ref()
                .map(chart_key_for_source)
                .unwrap_or_else(|| tab.id.clone());
            let page = format!("data-{chart_key}");
            let title = match subtab {
                Some(subtab) => format!(
                    "{} › {}",
                    translate_text(&tab.label),
                    translate_text(&subtab.label)
                ),
                None => translate_text(&tab.label),
            };
            let panels: Vec<(String, String)> = groups
                .iter()
                .enumerate()
                .map(|(index, group)| chart_panel_id(group, index, &chart_key))
                .collect();
            if let Some(existing) = pages.iter_mut().find(|other| other.page == page) {
                for panel in panels {
                    if !existing.panels.contains(&panel) {
                        existing.panels.push(panel);
                    }
                }
            } else {
                pages.push(DataPanelPage {
                    page,
                    title,
                    panels,
                });
            }
        }
    }
    pages
}

const ACTIVE_SUBTAB_STORAGE_KEY_PREFIX: &str = "gs26_active_data_subtab::";
const DATA_TAB_RESPONSIVE_CSS: &str = r#"
.gs26-data-tab-shell, .gs26-data-subtab-shell { min-width: 0; width:100%; align-self:stretch; box-sizing:border-box; }
.gs26-data-tab-toggle, .gs26-data-subtab-toggle { display:none; }
.gs26-data-subtab-shell {
  margin-top:6px;
  padding:12px 10px 10px;
  border-top:1px solid var(--gs26-data-toggle-border);
  background:var(--gs26-data-toggle-background);
  border-radius:0 0 10px 10px;
}
.gs26-data-tab-nav button, .gs26-data-subtab-nav button {
  min-height:44px;
  touch-action:manipulation;
}
.gs26-data-subtab-nav button { border-radius:8px !important; font-size:13px !important; padding:9px 12px !important; }
.gs26-data-subtab-nav button[aria-pressed="true"] { font-weight:700; }
.gs26-data-tab-nav button:focus-visible, .gs26-data-subtab-nav button:focus-visible,
.gs26-data-tab-toggle:focus-visible, .gs26-data-subtab-toggle:focus-visible {
  outline:2px solid currentColor;
  outline-offset:3px;
}
.gs26-data-tab-nav, .gs26-data-subtab-nav { display:flex; gap:6px; flex-wrap:wrap; align-items:center; min-width:0; width:100%; box-sizing:border-box; }
.gs26-data-subtab-nav { gap:8px; }
.gs26-data-tab-nav button, .gs26-data-subtab-nav button,
.gs26-data-tab-toggle, .gs26-data-subtab-toggle {
  box-sizing:border-box;
  align-items:center;
  justify-content:center;
  text-align:center;
}
@media (max-width: 720px), (max-height: 780px) {
  .gs26-data-tab-shell, .gs26-data-subtab-shell {
    display:grid;
    grid-template-columns:1fr;
    gap:0.45rem;
    width:100%;
  }
  .gs26-data-tab-shell > .gs26-data-tab-toggle,
  .gs26-data-subtab-shell > .gs26-data-subtab-toggle {
    display:inline-flex;
    height:auto !important;
    align-items:center;
    justify-content:center;
    justify-self:stretch;
    width:100%;
    max-width:100%;
    padding:0.25rem 0.65rem 0.3rem 0.65rem;
    border-radius:0.65rem;
    border:1px solid var(--gs26-data-toggle-border);
    background:var(--gs26-data-toggle-background);
    color:var(--gs26-data-toggle-text);
    font:inherit;
    min-height:44px;
    font-size:0.82rem;
    font-weight:800;
    line-height:1.25 !important;
    cursor:pointer;
    white-space:normal;
    overflow-wrap:anywhere;
    word-break:break-word;
  }
  .gs26-data-tab-nav, .gs26-data-subtab-nav { display:none; width:100%; }
  .gs26-data-tab-shell[data-expanded="true"] .gs26-data-tab-nav,
  .gs26-data-subtab-shell[data-expanded="true"] .gs26-data-subtab-nav {
    display:grid;
    grid-template-columns:repeat(2, minmax(0, 1fr));
    align-items:stretch;
    justify-items:stretch;
    justify-content:stretch;
    align-self:stretch;
    width:100%;
    min-width:100%;
    box-sizing:border-box;
  }
  .gs26-data-tab-nav button, .gs26-data-subtab-nav button {
    width:100%;
    min-height:44px;
  }
}
@media (max-width: 980px) {
  .gs26-data-graph-groups,
  .gs26-data-graph-groups-fullscreen {
    grid-template-columns:minmax(0, 1fr) !important;
  }
}
@media (max-width: 360px) {
  .gs26-data-tab-shell[data-expanded="true"] .gs26-data-tab-nav,
  .gs26-data-subtab-shell[data-expanded="true"] .gs26-data-subtab-nav {
    grid-template-columns:1fr;
  }
}
"#;
const DATA_CHART_NORMALIZED_GRID_LEFT: f32 = 18.0;
const DATA_CHART_NORMALIZED_GRID_RIGHT_PAD: f32 = 12.0;
const DATA_CHART_PER_SERIES_LABEL_ROW_GAP: f64 = 18.0;
const DATA_CHART_VERTICAL_SCALE_LABEL_RAIL_GAP: f64 = 6.0;

#[derive(Clone)]
struct ScaleLabelPlacement {
    series_index: usize,
    target_y: f64,
    label_y: f64,
    rail_column: usize,
    text: String,
}

#[derive(Clone)]
struct DataChartRenderPayload {
    filtered_chunks: Rc<Vec<super::data_chart::ChartRenderChunk>>,
    y_min: f32,
    y_max: f32,
    span_min: f32,
    legend_labels: Vec<String>,
    per_series_scales: Rc<Vec<Option<(f32, f32)>>>,
    scale_label_placements: Vec<ScaleLabelPlacement>,
}

thread_local! {
    static DATA_CHART_RENDER_CACHE: RefCell<HashMap<u64, DataChartRenderPayload>> = RefCell::new(HashMap::new());
}

fn chart_axis_label(value: f32, min: f32, max: f32) -> String {
    if value != 0.0 && (value.abs() < 0.0001 || value.abs() >= 1e6) {
        return format!("{value:.3e}");
    }
    let span = (max - min).abs();
    let decimals = if span > 0.0 {
        (2.0 - span.log10().floor()).clamp(2.0, 9.0) as usize
    } else {
        2
    };
    format!("{value:.decimals$}")
}

#[cfg(test)]
#[test]
fn microvolt_axis_labels_remain_distinct() {
    assert_ne!(
        chart_axis_label(0.0000276, 0.0000276, 0.0000278),
        chart_axis_label(0.0000278, 0.0000276, 0.0000278)
    );
    assert_eq!(chart_axis_label(10.0, 0.0, 100.0), "10.00");
}

fn subtab_storage_key(tab_id: &str) -> String {
    format!("{ACTIVE_SUBTAB_STORAGE_KEY_PREFIX}{tab_id}")
}

fn retain_recent_chart_cache_entries<T>(cache: &mut HashMap<u64, T>) {
    if cache.len() > 256 {
        cache.clear();
    }
}

fn hash_chart_series_specs(
    hasher: &mut std::collections::hash_map::DefaultHasher,
    specs: &[ChartSeriesSpec],
) {
    for spec in specs {
        spec.data_type.hash(hasher);
        spec.index.hash(hasher);
        spec.sender_id.hash(hasher);
        spec.label.hash(hasher);
    }
}

fn chart_render_source_generation(
    chart_key: &str,
    multi_series: Option<&[ChartSeriesSpec]>,
) -> u64 {
    if let Some(series) = multi_series {
        let cache_series = series
            .iter()
            .map(|spec| {
                let chart_key = spec
                    .sender_id
                    .as_deref()
                    .map(|sender_id| sender_scoped_chart_key(&spec.data_type, sender_id))
                    .unwrap_or_else(|| spec.data_type.clone());
                (chart_key, spec.index)
            })
            .collect::<Vec<_>>();
        charts_cache_source_generation_multi(&cache_series)
    } else {
        charts_cache_source_generation(chart_key)
    }
}

fn chart_canvas_identity_key(
    chart_key: &str,
    group: &DataChartGroup,
    fallback_labels: &[String],
    legend_labels: &[String],
    multi_series: Option<&[ChartSeriesSpec]>,
) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    chart_key.hash(&mut hasher);
    group.title.hash(&mut hasher);
    group.data_type.hash(&mut hasher);
    group.sender_id.hash(&mut hasher);
    group.labels.hash(&mut hasher);
    group.channels.hash(&mut hasher);
    group.scale_mode.hash(&mut hasher);
    fallback_labels.hash(&mut hasher);
    legend_labels.hash(&mut hasher);
    if let Some(series) = multi_series {
        hash_chart_series_specs(&mut hasher, series);
    }
    format!("data-chart::{:016x}", hasher.finish())
}

// Older station layouts attach the shared fill series to KG1000. Relocate the
// configured readout and chart together, including copies under the DAQ tab.
fn layout_for_fill_source(mut layout: DataTabLayout, source: Option<&str>) -> DataTabLayout {
    let selected = match source {
        Some("kg50") => Some("KG50"),
        Some("kg1000_absolute") => Some("KG1000"),
        _ => None,
    };
    for tab in &mut layout.tabs {
        let Some(subtabs) = tab.subtabs.as_mut() else {
            continue;
        };
        let is_loadcell = |subtab: &DataSubtabSpec| {
            matches!(subtab.data_type.as_deref(), Some("KG50" | "KG1000"))
        };
        let chart = subtabs
            .iter()
            .filter(|s| is_loadcell(s))
            .flat_map(|s| s.chart_groups.iter().flatten())
            .find(|g| g.data_type.as_deref() == Some("LOADCELL_FILL_PERCENT"))
            .cloned();
        let summary = subtabs
            .iter()
            .filter(|s| is_loadcell(s))
            .flat_map(|s| s.summary_items.iter().flatten())
            .find(|i| i.data_type == "LOADCELL_FILL_PERCENT")
            .cloned();
        for subtab in subtabs.iter_mut().filter(|s| is_loadcell(s)) {
            if let Some(groups) = &mut subtab.chart_groups {
                groups.retain(|g| g.data_type.as_deref() != Some("LOADCELL_FILL_PERCENT"));
            }
            if let Some(items) = &mut subtab.summary_items {
                items.retain(|i| i.data_type != "LOADCELL_FILL_PERCENT");
            }
            if selected.is_some() && subtab.data_type.as_deref() == selected {
                if let Some(chart) = &chart {
                    subtab
                        .chart_groups
                        .get_or_insert_default()
                        .push(chart.clone());
                }
                if let Some(summary) = &summary {
                    subtab
                        .summary_items
                        .get_or_insert_default()
                        .push(summary.clone());
                }
            }
        }
    }
    layout
}

#[component]
pub fn DataTab(
    active_tab: Signal<String>,
    layout: DataTabLayout,
    fill_targets: Signal<Option<super::FillTargetsConfig>>,
    #[props(default = false)] state_chart_labels_vertical: bool,
    theme: ThemeConfig,
) -> Element {
    // WebSocket snapshots keep this signal current after another operator
    // changes the source; fetch once if the initial snapshot has not arrived.
    use_effect(move || {
        if fill_targets.read().is_none() {
            spawn(async move {
                if let Ok(targets) =
                    super::http_get_json::<super::FillTargetsConfig>("/api/fill_targets").await
                {
                    let mut fill_targets = fill_targets;
                    if fill_targets.peek().is_none() {
                        fill_targets.set(Some(targets));
                    }
                }
            });
        }
    });
    let mut layout = super::data_groups::with_grouped_views(layout_for_fill_source(
        super::igniter_sense_panel::with_tab(layout),
        fill_targets
            .read()
            .as_ref()
            .map(|cfg| cfg.fill_source.as_str()),
    ));
    // Integrated ground test: replayed (SIM_SAMPLE) series say SIMULATED.
    super::igt::label_simulated_series(&mut layout);
    let is_fullscreen = use_signal(|| false);
    let show_chart = use_signal(|| true);
    let active_subtabs = use_signal(HashMap::<String, String>::new);
    let tabs_expanded = use_signal(|| false);
    let subtabs_expanded = use_signal(|| false);
    let did_restore_subtabs = use_signal(|| false);
    let last_saved_subtab = use_signal(String::new);

    use_effect({
        let layout_tabs = layout.tabs.clone();
        let mut active_subtabs = active_subtabs;
        let mut did_restore_subtabs = did_restore_subtabs;
        move || {
            if *did_restore_subtabs.read() {
                return;
            }
            did_restore_subtabs.set(true);

            let mut restored = active_subtabs.read().clone();
            for tab in &layout_tabs {
                let Some(subtabs) = tab.subtabs.as_ref() else {
                    continue;
                };
                if subtabs.is_empty() {
                    continue;
                }
                if let Some(saved) = persist::get_string(&subtab_storage_key(&tab.id))
                    .filter(|saved| subtabs.iter().any(|subtab| subtab.id == *saved))
                {
                    restored.insert(tab.id.clone(), saved);
                }
            }
            active_subtabs.set(restored);
        }
    });

    // Layout-defined data types (for buttons)
    let types = layout.tabs.clone();
    let current = active_tab.read().clone();
    let current_tab = types.iter().find(|t| t.id == current);
    let current_subtabs = current_tab
        .and_then(|tab| tab.subtabs.as_ref())
        .cloned()
        .unwrap_or_default();
    let selected_subtab_id = active_subtabs
        .read()
        .get(&current)
        .cloned()
        .unwrap_or_default();
    let selected_subtab = if current_subtabs.is_empty() {
        None
    } else {
        current_subtabs
            .iter()
            .find(|subtab| subtab.id == selected_subtab_id)
            .cloned()
            .or_else(|| current_subtabs.first().cloned())
    };

    use_effect({
        let current_tab_id = current.clone();
        let current_subtabs = current_subtabs.clone();
        let mut active_subtabs = active_subtabs;
        move || {
            if current_tab_id.is_empty() || current_subtabs.is_empty() {
                return;
            }
            let current_selection = active_subtabs.read().get(&current_tab_id).cloned();
            if current_selection
                .as_ref()
                .is_some_and(|selected| current_subtabs.iter().any(|subtab| subtab.id == *selected))
            {
                return;
            }
            let persisted = persist::get_string(&subtab_storage_key(&current_tab_id));
            if let Some(saved) =
                persisted.filter(|saved| current_subtabs.iter().any(|subtab| subtab.id == *saved))
            {
                active_subtabs.write().insert(current_tab_id.clone(), saved);
                return;
            }

            if let Some(first) = current_subtabs.first() {
                active_subtabs
                    .write()
                    .insert(current_tab_id.clone(), first.id.clone());
            }
        }
    });

    use_effect({
        let current_tab_id = current.clone();
        let current_subtabs = current_subtabs.clone();
        let active_subtabs = active_subtabs;
        let mut last_saved_subtab = last_saved_subtab;
        move || {
            if current_tab_id.is_empty() || current_subtabs.is_empty() {
                return;
            }
            let subtab = active_subtabs
                .read()
                .get(&current_tab_id)
                .cloned()
                .unwrap_or_default();
            if subtab.is_empty() {
                return;
            }
            if !current_subtabs
                .iter()
                .any(|candidate| candidate.id == subtab)
            {
                return;
            }
            let cache_marker = format!("{current_tab_id}:{subtab}");
            if *last_saved_subtab.read() == cache_marker {
                return;
            }
            last_saved_subtab.set(cache_marker);
            persist::set_string(&subtab_storage_key(&current_tab_id), &subtab);
        }
    });

    let data_tabs_toggle_label = if *tabs_expanded.read() {
        "Hide data tabs".to_string()
    } else {
        let label = current_tab
            .map(|tab| translate_text(&tab.label))
            .unwrap_or_else(|| translate_text("Data tabs"));
        format!("Show data tabs ({label})")
    };
    let data_subtabs_toggle_label = if *subtabs_expanded.read() {
        "Hide subtabs".to_string()
    } else {
        let label = selected_subtab
            .as_ref()
            .map(|subtab| translate_text(&subtab.label))
            .unwrap_or_else(|| translate_text("Subtabs"));
        format!("Show subtabs ({label})")
    };
    let current_tab_snapshot = current_tab.cloned();
    let selected_subtab_snapshot = selected_subtab.clone();
    // The rocket's and the stations' positions: on the GPS category (a data type of the layout's
    // `gps` binding, or a built-in GPS type), else on the first category.
    let gps_types = super::vehicle_bindings::gps_types();
    let positions_tab = types
        .iter()
        .find(|t| {
            gps_types.iter().any(|g| *g == t.id)
                || super::vehicle_bindings::BUILT_IN_GPS_TYPES.contains(&t.id.as_str())
        })
        .or_else(|| types.first());
    let show_positions = positions_tab.is_some_and(|t| t.id == current);

    rsx! {
        style {
            "{DATA_TAB_RESPONSIVE_CSS}"
        }
        div {
            style: "padding:8px 0 8px 0; height:100%; width:100%; max-width:100%; min-width:0; box-sizing:border-box; overflow-y:auto; overflow-x:hidden; -webkit-overflow-scrolling:auto; display:flex; flex-direction:column; gap:8px; --gs26-data-toggle-background:{theme.tab_shell_background}; --gs26-data-toggle-border:{theme.tab_shell_border}; --gs26-data-toggle-text:{theme.button_text};",

            if show_positions {
                super::positions_card::PositionsCard { theme: theme.clone() }
            }
            if current == "IGNITER_SENSE_SIGNAL" {
                super::igniter_sense_panel::IgniterSensePanel {theme:theme.clone()}
            }
            if current == "DAQ_ANALOG" {
                super::daq_dac_panel::DaqDacPanel {theme:theme.clone()}
            }
            div { style: "display:flex; flex-direction:column; gap:6px; width:100%; min-width:0; align-self:stretch;",

                div {
                    class: "gs26-data-tab-shell",
                    "data-expanded": if *tabs_expanded.read() { "true" } else { "false" },
                    button {
                        class: "gs26-data-tab-toggle",
                        onclick: {
                            let mut tabs_expanded = tabs_expanded;
                            move |_| {
                                let next = {
                                    let current = *tabs_expanded.read();
                                    !current
                                };
                                tabs_expanded.set(next);
                            }
                        },
                        "{data_tabs_toggle_label}"
                    }
                div { class: "gs26-data-tab-nav", role: "group", "aria-label": "Data categories",
                    for t in types.iter().take(32) {
                        button {
                            "aria-pressed": t.id == current,
                            style: if t.id == current {
                                {
                                    let accent = theme
                                        .main_tab_accents
                                        .get("data")
                                        .map(String::as_str)
                                        .unwrap_or("#f97316");
                                    format!(
                                        "padding:4px 8px; border-radius:999px; border:1px solid {accent}; background:{}; color:{accent}; cursor:pointer;\
                                         display:inline-flex; align-items:center; justify-content:center;\
                                         font:inherit; font-size:12px;\
                                         min-width:0; max-width:100%; text-align:center; line-height:1.2;\
                                         white-space:normal; overflow-wrap:anywhere; word-break:break-word;",
                                        theme.button_background
                                    )
                                }
                            } else {
                                format!(
                                    "padding:4px 8px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;\
                                     display:inline-flex; align-items:center; justify-content:center;\
                                     font:inherit; font-size:12px;\
                                     min-width:0; max-width:100%; text-align:center; line-height:1.2;\
                                     white-space:normal; overflow-wrap:anywhere; word-break:break-word;",
                                    theme.border, theme.panel_background, theme.text_primary
                                )
                            },
                            onclick: {
                                let t = t.id.clone();
                                let mut active_tab2 = active_tab;
                                let mut tabs_expanded = tabs_expanded;
                                let mut subtabs_expanded = subtabs_expanded;
                                move |_| {
                                    active_tab2.set(t.clone());
                                    tabs_expanded.set(false);
                                    subtabs_expanded.set(false);
                                }
                            },
                            "{translate_text(&t.label)}"
                        }
                    }
                }
                }

                if current_subtabs.len() > 1 {
                    div {
                        class: "gs26-data-subtab-shell",
                        "data-expanded": if *subtabs_expanded.read() { "true" } else { "false" },
                        button {
                            class: "gs26-data-subtab-toggle",
                            onclick: {
                                let mut subtabs_expanded = subtabs_expanded;
                                move |_| {
                                    let next = {
                                        let current = *subtabs_expanded.read();
                                        !current
                                    };
                                    subtabs_expanded.set(next);
                                }
                            },
                            "{data_subtabs_toggle_label}"
                        }
                    div { class: "gs26-data-subtab-nav", role: "group", "aria-label": "Data views",
                        for subtab in current_subtabs.iter() {
                            button {
                                "aria-pressed": selected_subtab.as_ref().is_some_and(|active| active.id == subtab.id),
                                style: if selected_subtab.as_ref().is_some_and(|active| active.id == subtab.id) {
                                    {
                                        let accent = theme
                                            .main_tab_accents
                                            .get("data")
                                            .map(String::as_str)
                                            .unwrap_or("#f97316");
                                        format!(
                                            "padding:4px 8px; border-radius:999px; border:1px solid {accent}; background:{}; color:{accent}; cursor:pointer; font-size:11px;\
                                             display:inline-flex; align-items:center; justify-content:center;\
                                             font-family:inherit;\
                                             min-width:0; max-width:100%; text-align:center; line-height:1.2;\
                                             white-space:normal; overflow-wrap:anywhere; word-break:break-word;",
                                            theme.button_background
                                        )
                                    }
                                } else {
                                    format!(
                                        "padding:4px 8px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer; font-size:11px;\
                                         display:inline-flex; align-items:center; justify-content:center;\
                                         font-family:inherit;\
                                         min-width:0; max-width:100%; text-align:center; line-height:1.2;\
                                         white-space:normal; overflow-wrap:anywhere; word-break:break-word;",
                                        theme.border_soft, theme.panel_background, theme.text_secondary
                                    )
                                },
                                onclick: {
                                    let id = subtab.id.clone();
                                    let current_tab_id = current.clone();
                                    let mut active_subtabs = active_subtabs;
                                    let mut subtabs_expanded = subtabs_expanded;
                                    move |_| {
                                        active_subtabs.write().insert(current_tab_id.clone(), id.clone());
                                        subtabs_expanded.set(false);
                                    }
                                },
                                "{translate_text(&subtab.label)}"
                            }
                        }
                    }
                    }
                }

                if selected_subtab_snapshot.as_ref().and_then(|s| s.data_type.clone()).or_else(|| current_tab_snapshot.as_ref().map(|t| t.id.clone())).is_some_and(|t| super::igt::is_simulated_type(&t)) {
                    p { class: "gs26-data-simulated", "data-simulated": "true", style: "margin:0;padding:6px 10px;border-radius:8px;border:2px dashed #e879f9;color:#f5d0fe;background:#3b0764;font-size:12px;font-weight:800;",
                        "SIMULATED: replayed flight data from the FC's SD card (integrated ground test), not sensor measurements."
                    }
                }
                if selected_subtab_snapshot.as_ref().is_some_and(|s| s.data_type.as_deref() == Some("KG50")) {
                    p { style: "font-size:12px;color:{theme.text_muted};", "50 kg input: Settings → Ground Station → Loadcells." }
                }
                div {
                    key: format!(
                        "data-live-{current}-{}",
                        selected_subtab_snapshot
                            .as_ref()
                            .map(|subtab| subtab.id.as_str())
                            .unwrap_or("__none__")
                    ),
                    DataLivePanel {
                        current_tab: current_tab_snapshot,
                        selected_subtab: selected_subtab_snapshot,
                        current_tab_id: current.clone(),
                        state_chart_labels_vertical: state_chart_labels_vertical,
                        theme: theme.clone(),
                        is_fullscreen: is_fullscreen,
                        show_chart: show_chart,
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

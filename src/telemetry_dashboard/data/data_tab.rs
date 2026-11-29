type SummaryCardValues = (String, Option<String>, Option<String>, String, &'static str);
use super::layout::{
    BooleanLabels, ChartSeriesSpec, DataChartGroup, DataChartScaleMode, DataSubtabSpec,
    DataSummaryItem, DataTabLayout, DataTabSpec, ThemeConfig, ValueFormatKind, ValueFormatter,
};
// frontend/src/telemetry_dashboard/data_tab.rs
use dioxus::prelude::*;
use dioxus_signals::{Signal, WritableExt};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::data_chart::{
    CHART_GRID_BOTTOM_PAD, CHART_GRID_LEFT, CHART_GRID_RIGHT_PAD, CHART_GRID_TOP,
    CHART_X_LABEL_BOTTOM, CHART_X_LABEL_LEFT_INSET, CHART_Y_LABEL_LEFT, CHART_Y_LABEL_MAX_WIDTH,
    ChartCanvas, SeriesSwatch, charts_cache_get,
    charts_cache_get_multi_series_per_series_with_grid, charts_cache_get_subset,
    charts_cache_get_subset_per_series_with_grid, charts_cache_source_generation,
    charts_cache_source_generation_multi, sender_scoped_chart_key, series_color,
    use_chart_panel_visibility,
};
use super::{
    CHART_RENDER_EPOCH, TELEMETRY_RENDER_EPOCH, latest_telemetry_row, latest_telemetry_value,
    persist, reseed_note_banner, reseed_status_note, telemetry_channel_minmax, translate_text,
};

const _ACTIVE_SUBTAB_STORAGE_KEY_PREFIX: &str = "gs26_active_data_subtab::";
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
  .gs26-data-tab-toggle, .gs26-data-subtab-toggle {
    display:inline-flex;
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
    line-height:1.12;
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
    format!("{_ACTIVE_SUBTAB_STORAGE_KEY_PREFIX}{tab_id}")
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

    rsx! {
        style {
            "{DATA_TAB_RESPONSIVE_CSS}"
        }
        div {
            style: "padding:8px 0 8px 0; height:100%; width:100%; max-width:100%; min-width:0; box-sizing:border-box; overflow-y:auto; overflow-x:hidden; -webkit-overflow-scrolling:auto; display:flex; flex-direction:column; gap:8px; --gs26-data-toggle-background:{theme.tab_shell_background}; --gs26-data-toggle-border:{theme.tab_shell_border}; --gs26-data-toggle-text:{theme.button_text};",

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

fn summary_color(i: usize) -> &'static str {
    series_color(i)
}

fn effective_source(
    tab: Option<&DataTabSpec>,
    subtab: Option<&DataSubtabSpec>,
) -> Option<DataSource> {
    let data_type = subtab
        .and_then(|subtab| subtab.data_type.clone())
        .or_else(|| tab.map(|tab| tab.id.clone()))?;
    let sender_id = subtab.and_then(|subtab| subtab.sender_id.clone());
    Some(DataSource {
        data_type,
        sender_id,
    })
}

fn effective_labels(tab: Option<&DataTabSpec>, subtab: Option<&DataSubtabSpec>) -> Vec<String> {
    if let Some(channels) = subtab.and_then(|subtab| subtab.channels.as_ref()) {
        return channels.iter().map(|label| translate_text(label)).collect();
    }
    tab.map(|tab| {
        tab.channels
            .iter()
            .map(|label| translate_text(label))
            .collect()
    })
    .unwrap_or_default()
}

fn effective_channel_formatters<'a>(
    tab: Option<&'a DataTabSpec>,
    subtab: Option<&'a DataSubtabSpec>,
) -> Option<&'a Vec<ValueFormatter>> {
    subtab
        .and_then(|subtab| subtab.channel_formatters.as_ref())
        .or_else(|| tab.and_then(|tab| tab.channel_formatters.as_ref()))
}

fn effective_boolean_labels<'a>(
    tab: Option<&'a DataTabSpec>,
    subtab: Option<&'a DataSubtabSpec>,
) -> Option<&'a BooleanLabels> {
    subtab
        .and_then(|subtab| subtab.boolean_labels.as_ref())
        .or_else(|| tab.and_then(|tab| tab.boolean_labels.as_ref()))
}

fn effective_channel_boolean_labels<'a>(
    tab: Option<&'a DataTabSpec>,
    subtab: Option<&'a DataSubtabSpec>,
) -> Option<&'a Vec<BooleanLabels>> {
    subtab
        .and_then(|subtab| subtab.channel_boolean_labels.as_ref())
        .or_else(|| tab.and_then(|tab| tab.channel_boolean_labels.as_ref()))
}

fn effective_chart_groups(
    tab: Option<&DataTabSpec>,
    subtab: Option<&DataSubtabSpec>,
    channel_count: usize,
    summary_item_count: usize,
) -> Vec<DataChartGroup> {
    let inferred_channel_count = channel_count.max(summary_item_count);
    subtab
        .and_then(|subtab| subtab.chart_groups.as_ref())
        .or_else(|| tab.and_then(|tab| tab.chart_groups.as_ref()))
        .cloned()
        .unwrap_or_else(|| {
            vec![DataChartGroup {
                title: None,
                data_type: None,
                sender_id: None,
                labels: None,
                channels: (0..inferred_channel_count).collect(),
                chart_series: None,
                scale_mode: None,
                display_filter: None,
            }]
        })
}

fn chart_groups_have_graph_source(
    chart_groups: &[DataChartGroup],
    summary_items: &[DataSummaryItem],
    fallback_labels: &[String],
) -> bool {
    chart_groups.iter().any(|group| {
        group.data_type.is_some()
            || group
                .chart_series
                .as_ref()
                .is_some_and(|series| !series.is_empty())
            || chart_series_for_group(group, summary_items, fallback_labels)
                .is_some_and(|series| !series.is_empty())
            || (!group.channels.is_empty() && !fallback_labels.is_empty())
    })
}

fn chart_key_for_group(group: &DataChartGroup, fallback: &str) -> String {
    if let Some(data_type) = group.data_type.as_deref() {
        if let Some(sender_id) = group.sender_id.as_deref() {
            return sender_scoped_chart_key(data_type, sender_id);
        }
        return data_type.to_string();
    }
    fallback.to_string()
}

fn chart_key_for_source(source: &DataSource) -> String {
    source
        .sender_id
        .as_deref()
        .map(|sender_id| sender_scoped_chart_key(&source.data_type, sender_id))
        .unwrap_or_else(|| source.data_type.clone())
}

fn chart_series_for_group(
    group: &DataChartGroup,
    summary_items: &[DataSummaryItem],
    fallback_labels: &[String],
) -> Option<Vec<ChartSeriesSpec>> {
    if let Some(series) = group.chart_series.as_ref()
        && !series.is_empty()
    {
        return Some(series.clone());
    }

    if summary_items.is_empty() {
        return None;
    }

    let legend_source = group.labels.as_deref().unwrap_or(fallback_labels);
    let mut series = Vec::new();
    for (group_idx, channel_idx) in group.channels.iter().enumerate() {
        let label = legend_source
            .get(*channel_idx)
            .or_else(|| legend_source.get(group_idx));
        let item = label
            .and_then(|label| {
                summary_items
                    .iter()
                    .find(|item| item.label.eq_ignore_ascii_case(label))
            })
            .or_else(|| summary_items.get(*channel_idx))
            .or_else(|| summary_items.get(group_idx));
        let Some(item) = item else {
            continue;
        };
        series.push(ChartSeriesSpec {
            data_type: item.data_type.clone(),
            index: item.index,
            sender_id: item.sender_id.clone(),
            label: Some(item.label.clone()),
            display_filter: item.display_filter.clone(),
        });
    }

    if series.is_empty() {
        None
    } else {
        Some(series)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fill_percentage_follows_selected_loadcell_in_sensor_and_daq_tabs() {
        let fixture = serde_json::json!({"tabs": (["LOADCELL", "DAQ"].map(|id| serde_json::json!({
            "id": id, "label": id, "channels": [], "subtabs": [
                {"id": "large", "label": "1000kg", "data_type": "KG1000",
                 "chart_groups": [{"title": "Calibrated", "data_type": "LOADCELL_WEIGHT_KG", "channels": [0]},
                    {"title": "Fill %", "data_type": "LOADCELL_FILL_PERCENT", "channels": [0]}],
                 "summary_items": [{"label": "Fill %", "data_type": "LOADCELL_FILL_PERCENT", "index": 0}]},
                {"id": "small", "label": "50kg", "data_type": "KG50",
                 "chart_groups": [{"title": "Calibrated", "data_type": "LOADCELL_50_WEIGHT_KG", "channels": [0]}],
                 "summary_items": [{"label": "Mass", "data_type": "LOADCELL_50_WEIGHT_KG", "index": 0}]}
            ]
        })))});
        let original: super::DataTabLayout = serde_json::from_value(fixture).unwrap();
        for (source, selected) in [
            (Some("kg50"), Some("KG50")),
            (Some("kg1000_absolute"), Some("KG1000")),
            (None, None),
            (Some("invalid"), None),
        ] {
            let layout = super::layout_for_fill_source(original.clone(), source);
            assert_eq!(original.tabs.len(), layout.tabs.len());
            for tab in &layout.tabs {
                for subtab in tab.subtabs.as_ref().unwrap() {
                    let expected =
                        usize::from(selected.is_some() && subtab.data_type.as_deref() == selected);
                    assert_eq!(
                        subtab
                            .chart_groups
                            .as_ref()
                            .unwrap()
                            .iter()
                            .filter(|g| g.data_type.as_deref() == Some("LOADCELL_FILL_PERCENT"))
                            .count(),
                        expected,
                        "{} {} charts",
                        tab.id,
                        subtab.id
                    );
                    assert_eq!(
                        subtab
                            .summary_items
                            .as_ref()
                            .unwrap()
                            .iter()
                            .filter(|i| i.data_type == "LOADCELL_FILL_PERCENT")
                            .count(),
                        expected,
                        "{} {} summaries",
                        tab.id,
                        subtab.id
                    );
                    assert!(
                        subtab
                            .chart_groups
                            .as_ref()
                            .unwrap()
                            .iter()
                            .any(|g| g.title.as_deref() == Some("Calibrated"))
                    );
                }
            }
            assert_eq!(
                super::layout_for_fill_source(layout.clone(), source),
                layout,
                "rerender must not duplicate fill widgets"
            );
        }
        let small = super::layout_for_fill_source(original.clone(), Some("kg50"));
        assert_eq!(
            super::layout_for_fill_source(small, Some("kg1000_absolute")),
            super::layout_for_fill_source(original, Some("kg1000_absolute"))
        );
    }

    use super::{
        DataChartGroup, DataSource, DataSummaryItem, chart_groups_have_graph_source,
        chart_series_for_group, data_live_panel_has_telemetry, effective_chart_groups,
    };
    use crate::telemetry_dashboard::{TelemetryRow, reset_latest_telemetry};
    use once_cell::sync::Lazy;
    use std::sync::Mutex;

    static DATA_TAB_TEST_GUARD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

    #[test]
    fn inferred_chart_series_preserves_summary_sender_id() {
        let group = DataChartGroup {
            title: Some("Battery".to_string()),
            data_type: None,
            sender_id: None,
            labels: Some(vec!["Battery".to_string()]),
            channels: vec![0],
            chart_series: None,
            scale_mode: None,
            display_filter: None,
        };
        let summary_items = vec![DataSummaryItem {
            label: "Battery".to_string(),
            data_type: "BATTERY_VOLTAGE".to_string(),
            index: 0,
            sender_id: Some("PB".to_string()),
            formatter: None,
            boolean_labels: None,
            show_min_max: None,
            display_filter: None,
        }];

        let series = chart_series_for_group(&group, &summary_items, &[])
            .expect("summary items should infer chart series");

        assert_eq!(series.len(), 1);
        assert_eq!(series[0].data_type, "BATTERY_VOLTAGE");
        assert_eq!(series[0].sender_id.as_deref(), Some("PB"));
    }

    #[test]
    fn summary_only_subtab_builds_default_chart_group_channels() {
        let groups = effective_chart_groups(None, None, 0, 2);

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].channels, vec![0, 1]);
    }

    #[test]
    fn summary_only_subtab_has_graph_source_from_inferred_series() {
        let group = DataChartGroup {
            title: None,
            data_type: None,
            sender_id: None,
            labels: None,
            channels: vec![0],
            chart_series: None,
            scale_mode: None,
            display_filter: None,
        };
        let summary_items = vec![DataSummaryItem {
            label: "AV Bay".to_string(),
            data_type: "BATTERY_VOLTAGE".to_string(),
            index: 0,
            sender_id: Some("PB".to_string()),
            formatter: None,
            boolean_labels: None,
            show_min_max: None,
            display_filter: None,
        }];

        assert!(chart_groups_have_graph_source(
            &[group],
            &summary_items,
            &[]
        ));
    }

    #[test]
    #[ignore = "uses shared latest-telemetry globals and is flaky under parallel cargo test"]
    fn sender_scoped_chart_group_counts_as_live_telemetry() {
        let _guard = DATA_TAB_TEST_GUARD.lock().unwrap();
        reset_latest_telemetry(&[]);
        reset_latest_telemetry(&[TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: None,
            timestamp_ms: 1_700_000_050_000,
            received_timestamp_ms: 1_700_000_050_000,
            data_type: "BATTERY_VOLTAGE".to_string(),
            data_type_id: Default::default(),
            sender_id: "PB".to_string(),
            sender_id_id: Default::default(),
            values: vec![Some(12.4)],
        }]);

        let group = DataChartGroup {
            title: Some("Battery".to_string()),
            data_type: None,
            sender_id: None,
            labels: Some(vec!["Battery".to_string()]),
            channels: vec![0],
            chart_series: None,
            scale_mode: None,
            display_filter: None,
        };
        let summary_items = vec![DataSummaryItem {
            label: "Battery".to_string(),
            data_type: "BATTERY_VOLTAGE".to_string(),
            index: 0,
            sender_id: Some("PB".to_string()),
            formatter: None,
            boolean_labels: None,
            show_min_max: None,
            display_filter: None,
        }];

        assert!(data_live_panel_has_telemetry(
            Some(&DataSource {
                data_type: "BATTERY_VOLTAGE".to_string(),
                sender_id: None,
            }),
            &summary_items,
            &[group],
            &["Battery".to_string()],
        ));

        reset_latest_telemetry(&[]);
    }
}

fn summary_item_has_value(item: &DataSummaryItem) -> bool {
    // An over-range channel is telemetry too: it shows OVR, not "waiting".
    super::latest_telemetry_reading(&item.data_type, item.sender_id.as_deref(), item.index)
        != super::over_range::Reading::Missing
}

fn summary_item_value(item: &DataSummaryItem) -> String {
    let reading =
        super::latest_telemetry_reading(&item.data_type, item.sender_id.as_deref(), item.index);
    if let Some(state) = reading.over_range() {
        return state.text().to_string();
    }
    let value = reading.value();
    if item.boolean_labels.is_some() {
        boolean_value_text(value, item.boolean_labels.as_ref())
    } else {
        format_value(value, item.formatter.as_ref())
    }
}

fn effective_show_min_max(
    current_tab: Option<&DataTabSpec>,
    selected_subtab: Option<&DataSubtabSpec>,
) -> bool {
    selected_subtab
        .and_then(|subtab| subtab.show_min_max)
        .or_else(|| current_tab.and_then(|tab| tab.show_min_max))
        .unwrap_or(true)
}

fn summary_item_show_min_max(
    item: &DataSummaryItem,
    current_tab: Option<&DataTabSpec>,
    selected_subtab: Option<&DataSubtabSpec>,
) -> bool {
    item.show_min_max
        .unwrap_or_else(|| effective_show_min_max(current_tab, selected_subtab))
}

#[derive(Clone, PartialEq, Eq)]
struct DataSource {
    data_type: String,
    sender_id: Option<String>,
}

#[component]
#[allow(clippy::too_many_arguments)]
fn DataLivePanel(
    current_tab: Option<DataTabSpec>,
    selected_subtab: Option<DataSubtabSpec>,
    current_tab_id: String,
    state_chart_labels_vertical: bool,
    theme: ThemeConfig,
    is_fullscreen: Signal<bool>,
    show_chart: Signal<bool>,
) -> Element {
    let current_tab_ref = current_tab.as_ref();
    let selected_subtab_ref = selected_subtab.as_ref();
    let effective_source = effective_source(current_tab_ref, selected_subtab_ref);
    let labels = effective_labels(current_tab_ref, selected_subtab_ref);
    let channel_formatters = effective_channel_formatters(current_tab_ref, selected_subtab_ref);
    let boolean_labels = effective_boolean_labels(current_tab_ref, selected_subtab_ref);
    let channel_boolean_labels =
        effective_channel_boolean_labels(current_tab_ref, selected_subtab_ref);
    let show_min_max = effective_show_min_max(current_tab_ref, selected_subtab_ref);

    let chart_enabled = selected_subtab_ref
        .and_then(|subtab| subtab.chart.as_ref().map(|c| c.enabled))
        .or_else(|| current_tab_ref.and_then(|tab| tab.chart.as_ref().map(|c| c.enabled)))
        .unwrap_or(true);
    let summary_items = selected_subtab_ref
        .and_then(|subtab| subtab.summary_items.as_ref())
        .cloned()
        .unwrap_or_default();

    let chart_groups = effective_chart_groups(
        current_tab_ref,
        selected_subtab_ref,
        labels.len(),
        summary_items.len(),
    );
    let has_chart_source = effective_source.is_some()
        || !summary_items.is_empty()
        || chart_groups_have_graph_source(&chart_groups, &summary_items, &labels);
    let _has_telemetry = data_live_panel_has_telemetry(
        effective_source.as_ref(),
        &summary_items,
        &chart_groups,
        &labels,
    );
    let is_graph_allowed = chart_enabled && has_chart_source;

    let view_w = 1200.0_f64;
    let view_h = 360.0_f64;
    let view_h_full = fullscreen_view_height().max(260.0);
    let left = CHART_GRID_LEFT;
    let right = view_w - CHART_GRID_RIGHT_PAD;
    let pad_top = CHART_GRID_TOP;
    let pad_bottom = CHART_GRID_BOTTOM_PAD;
    let inner_h = view_h - pad_top - pad_bottom;
    let inner_h_full = view_h_full - pad_top - pad_bottom;

    let chart_key = effective_source
        .as_ref()
        .map(chart_key_for_source)
        .unwrap_or_else(|| current_tab_id.clone());
    rsx! {
        DataSummarySection {
            theme: theme.clone(),
            summary_items: summary_items.clone(),
            current_tab: current_tab.clone(),
            selected_subtab: selected_subtab.clone(),
            effective_source: effective_source.clone(),
            labels: labels.clone(),
            channel_formatters: channel_formatters.cloned(),
            boolean_labels: boolean_labels.cloned(),
            channel_boolean_labels: channel_boolean_labels.cloned(),
            show_min_max: show_min_max,
        }
        if is_graph_allowed {
            DataGraphPanel {
                theme: theme.clone(),
                chart_groups: chart_groups.clone(),
                chart_key: chart_key.clone(),
                labels: labels.clone(),
                summary_items: summary_items.clone(),
                state_chart_labels_vertical: state_chart_labels_vertical,
                view_w: view_w,
                view_h: view_h,
                view_h_full: view_h_full,
                left: left,
                right: right,
                pad_top: pad_top,
                pad_bottom: pad_bottom,
                inner_h: inner_h,
                inner_h_full: inner_h_full,
                is_fullscreen: is_fullscreen,
                show_chart: show_chart,
            }
        }
    }
}

fn data_live_panel_has_telemetry(
    effective_source: Option<&DataSource>,
    summary_items: &[DataSummaryItem],
    chart_groups: &[DataChartGroup],
    fallback_labels: &[String],
) -> bool {
    if !summary_items.is_empty() && summary_items.iter().any(summary_item_has_value) {
        return true;
    }

    if effective_source
        .and_then(|source| latest_telemetry_row(&source.data_type, source.sender_id.as_deref()))
        .is_some()
    {
        return true;
    }

    chart_groups.iter().any(|group| {
        if let Some(data_type) = group.data_type.as_deref() {
            return latest_telemetry_row(data_type, group.sender_id.as_deref()).is_some();
        }

        chart_series_for_group(group, summary_items, fallback_labels).is_some_and(|series| {
            series.iter().any(|spec| {
                latest_telemetry_value(&spec.data_type, spec.sender_id.as_deref(), spec.index)
                    .is_some()
            })
        }) || (!group.channels.is_empty()
            && effective_source.is_some_and(|source| {
                latest_telemetry_row(&source.data_type, source.sender_id.as_deref()).is_some()
            }))
    })
}

#[component]
#[allow(clippy::too_many_arguments)]
fn DataSummarySection(
    theme: ThemeConfig,
    summary_items: Vec<DataSummaryItem>,
    current_tab: Option<DataTabSpec>,
    selected_subtab: Option<DataSubtabSpec>,
    effective_source: Option<DataSource>,
    labels: Vec<String>,
    channel_formatters: Option<Vec<ValueFormatter>>,
    boolean_labels: Option<BooleanLabels>,
    channel_boolean_labels: Option<Vec<BooleanLabels>>,
    show_min_max: bool,
) -> Element {
    let _ = *TELEMETRY_RENDER_EPOCH.read();

    let latest_row = effective_source
        .as_ref()
        .and_then(|source| latest_telemetry_row(&source.data_type, source.sender_id.as_deref()));

    if !summary_items.is_empty() {
        let grid_style = summary_grid_style(summary_items.len());
        let summary_cards: Vec<SummaryCardValues> = summary_items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let min_max = if summary_item_show_min_max(
                    item,
                    current_tab.as_ref(),
                    selected_subtab.as_ref(),
                ) {
                    telemetry_channel_minmax(&item.data_type, item.sender_id.as_deref(), item.index)
                } else {
                    None
                };
                (
                    translate_text(&item.label),
                    min_max.map(|(min, _)| format_value(Some(min), item.formatter.as_ref())),
                    min_max.map(|(_, max)| format_value(Some(max), item.formatter.as_ref())),
                    summary_item_value(item),
                    summary_color(i),
                )
            })
            .collect();
        return rsx! {
            div {
                style: "{grid_style}",
                for (label, min, max, value, color) in summary_cards {
                    SummaryCard {
                        label: label,
                        min: min,
                        max: max,
                        value: value,
                        color: color,
                        theme: theme.clone(),
                    }
                }
            }
        };
    }

    let Some(row) = latest_row else {
        return rsx! {
            div { style: "color:{theme.text_muted}; padding:2px 2px;", "{translate_text(\"Waiting for telemetry…\")}" }
        };
    };

    let vals = &row.values;
    let visible_label_count = labels.iter().filter(|label| !label.is_empty()).count();
    let grid_style = summary_grid_style(visible_label_count);
    let row_cards: Vec<SummaryCardValues> = labels
        .iter()
        .enumerate()
        .filter(|(_, label)| !label.is_empty())
        .map(|(i, label)| {
            let min_max = if show_min_max {
                effective_source.as_ref().and_then(|source| {
                    telemetry_channel_minmax(&source.data_type, source.sender_id.as_deref(), i)
                })
            } else {
                None
            };
            let value = if let Some(state) = row.over_range_at(i) {
                state.text().to_string()
            } else if let Some(lbls) = channel_boolean_labels.as_ref().and_then(|list| list.get(i))
            {
                boolean_value_text(vals.get(i).copied().flatten(), Some(lbls))
            } else if boolean_labels.is_some() {
                boolean_value_text(vals.get(i).copied().flatten(), boolean_labels.as_ref())
            } else {
                format_value(
                    vals.get(i).copied().flatten(),
                    channel_formatters.as_ref().and_then(|list| list.get(i)),
                )
            };
            (
                label.clone(),
                min_max.map(|(min, _)| {
                    format_value(
                        Some(min),
                        channel_formatters.as_ref().and_then(|list| list.get(i)),
                    )
                }),
                min_max.map(|(_, max)| {
                    format_value(
                        Some(max),
                        channel_formatters.as_ref().and_then(|list| list.get(i)),
                    )
                }),
                value,
                summary_color(i),
            )
        })
        .collect();
    rsx! {
        div {
            style: "{grid_style}",
            for (label, min, max, value, color) in row_cards {
                    SummaryCard {
                        label: label,
                        min: min,
                        max: max,
                        value: value,
                        color: color,
                        theme: theme.clone(),
                    }
            }
        }
    }
}

#[component]
#[allow(clippy::too_many_arguments)]
fn DataGraphPanel(
    theme: ThemeConfig,
    chart_groups: Vec<DataChartGroup>,
    chart_key: String,
    labels: Vec<String>,
    summary_items: Vec<DataSummaryItem>,
    state_chart_labels_vertical: bool,
    view_w: f64,
    view_h: f64,
    view_h_full: f64,
    left: f64,
    right: f64,
    pad_top: f64,
    pad_bottom: f64,
    inner_h: f64,
    inner_h_full: f64,
    is_fullscreen: Signal<bool>,
    show_chart: Signal<bool>,
) -> Element {
    let charts_enabled = *show_chart.read();
    let fullscreen = *is_fullscreen.read();
    let (panel_id, _) = use_chart_panel_visibility(charts_enabled && !fullscreen);
    if charts_enabled || fullscreen {
        let _ = *CHART_RENDER_EPOCH.read();
    }
    let x_pct = |x: f64, total: f64| format!("{:.4}%", (x / total) * 100.0);
    let y_pct = |y: f64, total: f64| format!("{:.4}%", (y / total) * 100.0);
    let on_toggle_fullscreen = move |_: Event<MouseData>| {
        let next = {
            let current = *is_fullscreen.read();
            !current
        };
        is_fullscreen.set(next);
    };
    let on_toggle_chart = move |_: Event<MouseData>| {
        let next = {
            let current = *show_chart.read();
            !current
        };
        show_chart.set(next);
    };

    rsx! {
        div { id: "{panel_id}", style: "flex:0; width:100%; margin-top:6px;",
            div { style: "width:100%;",
                div { style: "display:flex; justify-content:flex-end; gap:8px; margin-bottom:6px;",
                    button {
                        style: "padding:6px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:0.85rem; cursor:pointer;",
                        onclick: on_toggle_chart,
                        if *show_chart.read() {
                            "{translate_text(\"Collapse\")}"
                        } else {
                            "{translate_text(\"Expand\")}"
                        }
                    }
                    button {
                        style: "padding:6px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:0.85rem; cursor:pointer;",
                        onclick: on_toggle_fullscreen,
                        "{translate_text(\"Fullscreen\")}"
                    }
                }

                if *show_chart.read() {
                    div { style: "width:100%;",
                        div { class:"gs26-data-graph-groups",
            {let panels=chart_groups.iter().enumerate().map(|(index,group)| {
                let title=group.title.clone().unwrap_or_else(||format!("Chart {}",index+1));
                let id=format!("{}:{:?}:{}",chart_key_for_group(group,&chart_key),group.channels,title);
                super::info_panels::InfoPanel::new(&id,&title,"Charts",render_chart_group(
                                group,
                                &chart_key,
                                &labels,
                                &summary_items,
                                state_chart_labels_vertical,
                                view_w,
                                view_h,
                                left,
                                right,
                                pad_top,
                                pad_bottom,
                                inner_h,
                                &x_pct,
                                &y_pct,
                                &theme,
                            ))
            }).collect();
            rsx! {super::info_panels::InfoPanels {key:"data-{chart_key}",page:format!("data-{chart_key}"),panels,wide:true}}}
        }
                    }
                }
            }
        }

        if *is_fullscreen.read() {
            {
                let (_chunks_full, _y_min2, _y_max2, _span_min2) =
                    charts_cache_get(&chart_key, view_w as f32, view_h_full as f32);

                rsx! {
                    div { style: "position:fixed; inset:0; z-index:9998; padding:16px; background:{theme.app_background}; display:flex; flex-direction:column; gap:12px;",
                        div { style: "display:flex; align-items:center; justify-content:space-between; gap:12px;",
                            h2 { style: "margin:0; color:{theme.main_tab_accents.get(\"data\").map(String::as_str).unwrap_or(\"#f97316\")};", "{translate_text(\"Data Graph\")}" }
                            button {
                                style: "padding:6px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:0.85rem; cursor:pointer;",
                                onclick: on_toggle_fullscreen,
                                "{translate_text(\"Exit Fullscreen\")}"
                            }
                        }

                        div {
                            style: "flex:1; min-height:0; width:100%; overflow-y:auto;",
                            div { class:"gs26-data-graph-groups-fullscreen",
            {let panels=chart_groups.iter().enumerate().map(|(index,group)| {
                let title=group.title.clone().unwrap_or_else(||format!("Chart {}",index+1));
                let id=format!("{}:{:?}:{}",chart_key_for_group(group,&chart_key),group.channels,title);
                super::info_panels::InfoPanel::new(&id,&title,"Charts",render_chart_group(
                                    group,
                                    &chart_key,
                                    &labels,
                                    &summary_items,
                                    state_chart_labels_vertical,
                                    view_w,
                                    view_h_full,
                                    left,
                                    right,
                                    pad_top,
                                    pad_bottom,
                                    inner_h_full,
                                    &x_pct,
                                    &y_pct,
                                    &theme,
                                ))
            }).collect();
            rsx! {super::info_panels::InfoPanels {key:"data-{chart_key}",page:format!("data-{chart_key}"),panels,wide:true}}}
        }
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_chart_group(
    group: &DataChartGroup,
    fallback_chart_key: &str,
    fallback_labels: &[String],
    summary_items: &[DataSummaryItem],
    state_chart_labels_vertical: bool,
    view_w: f64,
    view_h: f64,
    left: f64,
    right: f64,
    pad_top: f64,
    pad_bottom: f64,
    inner_h: f64,
    x_pct: &dyn Fn(f64, f64) -> String,
    y_pct: &dyn Fn(f64, f64) -> String,
    theme: &ThemeConfig,
) -> Element {
    let chart_key = chart_key_for_group(group, fallback_chart_key);
    let per_series_scale = matches!(group.scale_mode, Some(DataChartScaleMode::PerSeries));
    let multi_series = chart_series_for_group(group, summary_items, fallback_labels);
    let normalize_multi_series = multi_series.as_ref().is_some_and(|series| series.len() > 1);
    let use_per_series_scale = per_series_scale || normalize_multi_series;
    let chart_left = if use_per_series_scale {
        DATA_CHART_NORMALIZED_GRID_LEFT as f64
    } else {
        left
    };
    let chart_right = if use_per_series_scale {
        view_w - DATA_CHART_NORMALIZED_GRID_RIGHT_PAD as f64
    } else {
        right
    };
    let DataChartRenderPayload {
        filtered_chunks,
        y_min,
        y_max,
        span_min,
        legend_labels,
        per_series_scales,
        scale_label_placements,
    } = chart_group_render_payload_cached(
        group,
        &chart_key,
        fallback_labels,
        multi_series.as_deref(),
        view_w,
        view_h,
        chart_left,
        chart_right,
        pad_top,
        pad_bottom,
        inner_h,
        state_chart_labels_vertical,
    );
    let canvas_identity_key = chart_canvas_identity_key(
        &chart_key,
        group,
        fallback_labels,
        &legend_labels,
        multi_series.as_deref(),
    );
    let reseed_note = reseed_status_note();
    if filtered_chunks.is_empty() {
        return rsx! {
            div { style: "width:100%; background:{theme.app_background}; border-radius:14px; border:1px solid {theme.border}; padding:12px; display:flex; flex-direction:column; gap:8px;",
                if let Some(title) = group.title.as_ref() {
                    div { style: "font-size:13px; font-weight:600; color:{theme.text_primary};", "{translate_text(title)}" }
                }
                if let Some((kind, note)) = reseed_note.as_ref() {
                    {reseed_note_banner(kind, note, theme, false)}
                }
                div { style: "color:{theme.text_muted}; font-size:12px;", "{translate_text(\"No chart data yet.\")}" }
            }
        };
    }
    let x_left_s = fmt_span(span_min);
    let x_mid_s = fmt_span(span_min * 0.5);
    let y_mid = (y_min + y_max) * 0.5;
    let y_max_s = chart_axis_label(y_max, y_min, y_max);
    let y_mid_s = chart_axis_label(y_mid, y_min, y_max);
    let y_min_s = chart_axis_label(y_min, y_min, y_max);
    let x_label_top = view_h - pad_bottom + CHART_X_LABEL_BOTTOM;
    let legend_rows: Vec<(usize, &str)> = legend_labels
        .iter()
        .enumerate()
        .filter(|(_, label)| !label.is_empty())
        .map(|(idx, label)| (idx, label.as_str()))
        .collect();
    let scale_entries = if use_per_series_scale {
        per_series_scales
            .iter()
            .enumerate()
            .filter_map(|(i, scale)| {
                scale.map(|(series_min, series_max)| {
                    [
                        (i, chart_axis_label(series_max, series_min, series_max)),
                        (
                            i,
                            chart_axis_label(
                                (series_min + series_max) * 0.5,
                                series_min,
                                series_max,
                            ),
                        ),
                        (i, chart_axis_label(series_min, series_min, series_max)),
                    ]
                })
            })
            .flatten()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let widest_scale_label_chars = if state_chart_labels_vertical {
        scale_label_placements
            .iter()
            .map(|entry| entry.text.len())
            .max()
            .unwrap_or(5)
    } else {
        scale_entries
            .iter()
            .map(|(_, text)| text.len())
            .max()
            .unwrap_or(5)
    };
    let scale_chip_width = (widest_scale_label_chars as f64 * 5.8 + 13.0).clamp(38.0, 74.0);
    let per_series_label_width = if use_per_series_scale && state_chart_labels_vertical {
        let columns = scale_label_placements
            .iter()
            .map(|entry| entry.rail_column)
            .max()
            .unwrap_or(0)
            + 1;
        (columns as f64 * scale_chip_width)
            + (columns.saturating_sub(1) as f64 * DATA_CHART_VERTICAL_SCALE_LABEL_RAIL_GAP)
    } else if use_per_series_scale {
        let count = per_series_scales
            .iter()
            .filter(|scale| scale.is_some())
            .count()
            .max(1);
        count as f64 * scale_chip_width + count.saturating_sub(1) as f64 * 4.0
    } else {
        0.0
    };
    let rendered_chart_height = if use_per_series_scale && state_chart_labels_vertical {
        view_h
    } else if use_per_series_scale {
        let rows = scale_entries.len().max(1);
        (CHART_GRID_TOP
            + CHART_GRID_BOTTOM_PAD
            + 28.0
            + rows.saturating_sub(1) as f64 * DATA_CHART_PER_SERIES_LABEL_ROW_GAP)
            .max(view_h)
    } else {
        view_h
    };
    let chart_shell_size_style = if use_per_series_scale {
        format!("height:{rendered_chart_height}px;")
    } else {
        format!("aspect-ratio:{view_w}/{view_h};")
    };
    let per_series_chip_style = |i: usize| {
        format!(
            "box-sizing:border-box; min-width:{scale_chip_width}px; max-width:{scale_chip_width}px; padding:0 4px; line-height:1.1; font-size:clamp(8px, 1.8vw, 10px); text-align:center; font-variant-numeric:tabular-nums; border-radius:999px; border:1px solid {border}; background:{bg}; color:{fg}; \
             box-shadow: inset 0 0 0 1px rgba(255,255,255,0.04); text-shadow:0 1px 1px rgba(2,6,23,0.85);",
            border = series_color(i),
            bg = theme.panel_background,
            fg = series_color(i),
            scale_chip_width = scale_chip_width,
        )
    };
    rsx! {
        div { style: "box-sizing:border-box; min-width:0; width:100%; background:{theme.app_background}; border-radius:14px; border:1px solid {theme.border}; padding:12px; display:flex; flex-direction:column; gap:8px;",
            if let Some(title) = group.title.as_ref() {
                div { style: "font-size:13px; font-weight:600; color:{theme.text_primary};", "{translate_text(title)}" }
            }
            if let Some((kind, note)) = reseed_note.as_ref() {
                {reseed_note_banner(kind, note, theme, false)}
            }
            if let Some(note) = super::data_chart::accel_filter_note(&chart_key) {
                div { style: "font-size:12px; opacity:0.8; padding:4px 0;", "{note}" }
            }
            div { style: "display:flex; gap:6px; align-items:stretch; width:100%; min-width:0; overflow-x:auto; padding-bottom:12px; {chart_shell_size_style}",
                if use_per_series_scale {
                    {normalized_scale_labels_side(
                        &legend_labels,
                        &per_series_scales,
                        per_series_label_width,
                        pad_top,
                        inner_h,
                        rendered_chart_height,
                        state_chart_labels_vertical,
                        &scale_label_placements,
                        scale_chip_width,
                        &per_series_chip_style,
                    )}
                }
                div { style: "position:relative; flex:1 0 160px; min-width:160px; height:100%;",
                    ChartCanvas {
                        key: canvas_identity_key.clone(),
                        identity_key: canvas_identity_key.clone(),
                        view_w: view_w,
                        view_h: view_h,
                        chunks: filtered_chunks,
                        grid_left: Some(chart_left),
                        grid_right: Some(chart_right),
                        grid_top: Some(pad_top),
                        grid_bottom: Some(view_h - pad_bottom),
                        style: "position:absolute; inset:0; width:100%; height:100%; display:block;".to_string(),
                    }
                    div { style: "position:absolute; inset:0; pointer-events:none; font-size:clamp(8px, 1.8vw, 10px); color:{theme.text_muted};",
                        if !use_per_series_scale {
                            span { style: "position:absolute; left:{CHART_Y_LABEL_LEFT}px; top:{y_pct(pad_top + 6.0, view_h)}; max-width:{CHART_Y_LABEL_MAX_WIDTH}px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;", "{y_max_s}" }
                            span { style: "position:absolute; left:{CHART_Y_LABEL_LEFT}px; top:{y_pct(pad_top + inner_h / 2.0 + 4.0, view_h)}; transform:translateY(-50%); max-width:{CHART_Y_LABEL_MAX_WIDTH}px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;", "{y_mid_s}" }
                            span { style: "position:absolute; left:{CHART_Y_LABEL_LEFT}px; top:{y_pct(view_h - pad_bottom + 1.0, view_h)}; transform:translateY(-100%); max-width:{CHART_Y_LABEL_MAX_WIDTH}px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;", "{y_min_s}" }
                        }
                        span { style: "position:absolute; left:{x_pct(chart_left + CHART_X_LABEL_LEFT_INSET, view_w)}; top:{y_pct(x_label_top, view_h)};", "{x_left_s}" }
                        span { style: "position:absolute; left:{x_pct(view_w * 0.5, view_w)}; top:{y_pct(x_label_top, view_h)}; transform:translateX(-50%);", "{x_mid_s}" }
                        span { style: "position:absolute; left:{x_pct(chart_right - 52.0, view_w)}; top:{y_pct(x_label_top, view_h)};", "{translate_text(\"now\")}" }
                    }
                    if use_per_series_scale && state_chart_labels_vertical {
                        {normalized_scale_connector_overlay(
                            &scale_label_placements,
                            chart_left,
                            DATA_CHART_VERTICAL_SCALE_LABEL_RAIL_GAP,
                            scale_chip_width,
                            view_w,
                            rendered_chart_height,
                        )}
                    }
                }
            }
            if !legend_rows.is_empty() {
                div { style: "display:flex; flex-wrap:wrap; gap:8px; padding:6px 10px; background:rgba(2,6,23,0.75); border:1px solid {theme.border_soft}; border-radius:10px;",
                    for (i, label) in legend_rows.iter() {
                        div { style: "display:flex; align-items:center; gap:6px; font-size:12px; color:{theme.text_secondary};",
                            SeriesSwatch { index: *i }
                            "{translate_text(label)}"
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn chart_group_render_payload_cached(
    group: &DataChartGroup,
    chart_key: &str,
    fallback_labels: &[String],
    multi_series: Option<&[ChartSeriesSpec]>,
    view_w: f64,
    view_h: f64,
    chart_left: f64,
    chart_right: f64,
    pad_top: f64,
    pad_bottom: f64,
    inner_h: f64,
    state_chart_labels_vertical: bool,
) -> DataChartRenderPayload {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    chart_render_source_generation(chart_key, multi_series).hash(&mut hasher);
    chart_key.hash(&mut hasher);
    group.title.hash(&mut hasher);
    group.data_type.hash(&mut hasher);
    group.sender_id.hash(&mut hasher);
    group.labels.hash(&mut hasher);
    group.channels.hash(&mut hasher);
    group.scale_mode.hash(&mut hasher);
    fallback_labels.hash(&mut hasher);
    view_w.to_bits().hash(&mut hasher);
    view_h.to_bits().hash(&mut hasher);
    chart_left.to_bits().hash(&mut hasher);
    chart_right.to_bits().hash(&mut hasher);
    pad_top.to_bits().hash(&mut hasher);
    pad_bottom.to_bits().hash(&mut hasher);
    inner_h.to_bits().hash(&mut hasher);
    state_chart_labels_vertical.hash(&mut hasher);
    if let Some(series) = multi_series {
        hash_chart_series_specs(&mut hasher, series);
    }
    let key = hasher.finish();

    if let Some(payload) = DATA_CHART_RENDER_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return payload;
    }

    let legend_labels = if let Some(series) = multi_series {
        series
            .iter()
            .map(|spec| {
                spec.label
                    .clone()
                    .unwrap_or_else(|| format!("{}[{}]", spec.data_type, spec.index))
            })
            .collect::<Vec<_>>()
    } else {
        let legend_source = group.labels.as_deref().unwrap_or(fallback_labels);
        group
            .channels
            .iter()
            .enumerate()
            .filter_map(|(group_idx, idx)| {
                legend_source
                    .get(*idx)
                    .or_else(|| legend_source.get(group_idx))
                    .cloned()
            })
            .collect::<Vec<_>>()
    };

    let use_per_series_scale = matches!(group.scale_mode, Some(DataChartScaleMode::PerSeries))
        || multi_series.is_some_and(|series| series.len() > 1);
    let (filtered_chunks, y_min, y_max, span_min, per_series_scales) =
        if let Some(series) = multi_series {
            if series.len() == 1 {
                let spec = &series[0];
                let single_chart_key = spec
                    .sender_id
                    .as_deref()
                    .map(|sender_id| sender_scoped_chart_key(&spec.data_type, sender_id))
                    .unwrap_or_else(|| spec.data_type.clone());
                let single_channel = [spec.index];
                if use_per_series_scale {
                    let (chunks, scales, span_min) = charts_cache_get_subset_per_series_with_grid(
                        &single_chart_key,
                        &single_channel,
                        view_w as f32,
                        view_h as f32,
                        chart_left as f32,
                        (view_w - chart_right) as f32,
                        pad_top as f32,
                        pad_bottom as f32,
                    );
                    let overall_min = scales
                        .iter()
                        .flatten()
                        .map(|(min, _)| *min)
                        .fold(f32::INFINITY, f32::min);
                    let overall_max = scales
                        .iter()
                        .flatten()
                        .map(|(_, max)| *max)
                        .fold(f32::NEG_INFINITY, f32::max);
                    (
                        chunks,
                        if overall_min.is_finite() {
                            overall_min
                        } else {
                            0.0
                        },
                        if overall_max.is_finite() {
                            overall_max
                        } else {
                            1.0
                        },
                        span_min,
                        scales,
                    )
                } else {
                    let (chunks, y_min, y_max, span_min) = charts_cache_get_subset(
                        &single_chart_key,
                        &single_channel,
                        view_w as f32,
                        view_h as f32,
                    );
                    (chunks, y_min, y_max, span_min, Rc::new(Vec::new()))
                }
            } else {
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
                let (chunks, scales, span_min) = charts_cache_get_multi_series_per_series_with_grid(
                    &cache_series,
                    view_w as f32,
                    view_h as f32,
                    chart_left as f32,
                    (view_w - chart_right) as f32,
                    pad_top as f32,
                    pad_bottom as f32,
                );
                let overall_min = scales
                    .iter()
                    .flatten()
                    .map(|(min, _)| *min)
                    .fold(f32::INFINITY, f32::min);
                let overall_max = scales
                    .iter()
                    .flatten()
                    .map(|(_, max)| *max)
                    .fold(f32::NEG_INFINITY, f32::max);
                (
                    chunks,
                    if overall_min.is_finite() {
                        overall_min
                    } else {
                        0.0
                    },
                    if overall_max.is_finite() {
                        overall_max
                    } else {
                        1.0
                    },
                    span_min,
                    scales,
                )
            }
        } else if use_per_series_scale {
            let (chunks, scales, span_min) = charts_cache_get_subset_per_series_with_grid(
                chart_key,
                &group.channels,
                view_w as f32,
                view_h as f32,
                chart_left as f32,
                (view_w - chart_right) as f32,
                pad_top as f32,
                pad_bottom as f32,
            );
            let overall_min = scales
                .iter()
                .flatten()
                .map(|(min, _)| *min)
                .fold(f32::INFINITY, f32::min);
            let overall_max = scales
                .iter()
                .flatten()
                .map(|(_, max)| *max)
                .fold(f32::NEG_INFINITY, f32::max);
            (
                chunks,
                if overall_min.is_finite() {
                    overall_min
                } else {
                    0.0
                },
                if overall_max.is_finite() {
                    overall_max
                } else {
                    1.0
                },
                span_min,
                scales,
            )
        } else {
            let (chunks, y_min, y_max, span_min) =
                charts_cache_get_subset(chart_key, &group.channels, view_w as f32, view_h as f32);
            (chunks, y_min, y_max, span_min, Rc::new(Vec::new()))
        };
    let scale_label_placements = if use_per_series_scale && state_chart_labels_vertical {
        stacked_scale_label_placements(&per_series_scales, pad_top, inner_h, view_h)
    } else {
        Vec::new()
    };

    let payload = DataChartRenderPayload {
        filtered_chunks,
        y_min,
        y_max,
        span_min,
        legend_labels,
        per_series_scales,
        scale_label_placements,
    };
    DATA_CHART_RENDER_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        retain_recent_chart_cache_entries(&mut cache);
        cache.insert(key, payload.clone());
    });
    payload
}

fn stacked_scale_label_placements(
    series_scales: &[Option<(f32, f32)>],
    top: f64,
    inner_h: f64,
    view_h: f64,
) -> Vec<ScaleLabelPlacement> {
    let mut entries = Vec::new();
    let top_y = top + 8.0;
    let mid_y = top + inner_h * 0.5;
    let bottom_y = top + inner_h - 8.0;

    for (series_index, scale) in series_scales.iter().enumerate() {
        let Some((series_min, series_max)) = scale else {
            continue;
        };
        entries.push(ScaleLabelPlacement {
            series_index,
            target_y: top_y,
            label_y: top_y,
            rail_column: 0,
            text: chart_axis_label(*series_max, *series_min, *series_max),
        });
        entries.push(ScaleLabelPlacement {
            series_index,
            target_y: mid_y,
            label_y: mid_y,
            rail_column: 0,
            text: chart_axis_label((series_min + series_max) * 0.5, *series_min, *series_max),
        });
        entries.push(ScaleLabelPlacement {
            series_index,
            target_y: bottom_y,
            label_y: bottom_y,
            rail_column: 0,
            text: chart_axis_label(*series_min, *series_min, *series_max),
        });
    }

    entries.sort_by(|a, b| {
        a.target_y
            .partial_cmp(&b.target_y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.series_index.cmp(&b.series_index))
    });

    let min_y = top_y;
    let max_y = (view_h - CHART_GRID_BOTTOM_PAD - 8.0).max(min_y);
    let row_gap = DATA_CHART_PER_SERIES_LABEL_ROW_GAP;
    let rows_per_column = (((max_y - min_y) / row_gap).floor() as usize + 1).max(1);
    let columns = entries.len().div_ceil(rows_per_column).max(1);
    let rows_in_column = entries.len().div_ceil(columns).max(1);
    let effective_gap = if rows_in_column > 1 {
        row_gap.max((max_y - min_y) / (rows_in_column as f64 - 1.0))
    } else {
        row_gap
    };

    for (idx, entry) in entries.iter_mut().enumerate() {
        let column = idx / rows_in_column;
        let row = idx % rows_in_column;
        entry.rail_column = column;
        entry.label_y = (min_y + row as f64 * effective_gap).clamp(min_y, max_y);
    }

    entries
}

#[allow(clippy::too_many_arguments)]
fn normalized_scale_labels_side<F>(
    labels: &[String],
    series_scales: &[Option<(f32, f32)>],
    label_width: f64,
    top: f64,
    inner_h: f64,
    view_h: f64,
    vertical_mode: bool,
    vertical_placements: &[ScaleLabelPlacement],
    scale_chip_width: f64,
    scale_chip_style: &F,
) -> Element
where
    F: Fn(usize) -> String,
{
    let cols = labels
        .iter()
        .enumerate()
        .filter_map(|(i, _)| {
            series_scales
                .get(i)
                .and_then(|scale| scale.map(|pair| (i, pair)))
        })
        .collect::<Vec<_>>();
    let pct = |value: f64, total: f64| format!("{:.4}%", (value / total) * 100.0);
    let row_style = |y: f64, transform: &str| {
        format!(
            "position:absolute; right:0; top:{}; display:flex; align-items:center; gap:clamp(2px, 0.35vw, 4px); \
             transform:{transform}; pointer-events:none; white-space:nowrap;",
            pct(y, view_h)
        )
    };
    let top_row_style = row_style(top + 6.0, "");
    let mid_row_style = row_style(top + inner_h * 0.5, "translateY(-50%)");
    let bottom_row_style = row_style(top + inner_h - 6.0, "translateY(-100%)");

    rsx! {
        div { style: "position:relative; flex:0 0 {label_width}px; width:{label_width}px; min-width:{label_width}px; height:100%; overflow:hidden; container-type:inline-size;",
            if vertical_mode {
                for entry in vertical_placements.iter() {
                    div {
                        style: "position:absolute; right:{entry.rail_column as f64 * (scale_chip_width + DATA_CHART_VERTICAL_SCALE_LABEL_RAIL_GAP)}px; top:{pct(entry.label_y, view_h)}; transform:translateY(-50%); pointer-events:none; max-width:{scale_chip_width}px;",
                        div { style: "{scale_chip_style(entry.series_index)}", "{entry.text}" }
                    }
                }
            } else {
                div { style: "{top_row_style}",
                    for (i, (series_min, series_max)) in cols.iter().copied() {
                        div { style: "{scale_chip_style(i)}", {chart_axis_label(series_max, series_min, series_max)} }
                    }
                }
                div { style: "{mid_row_style}",
                    for (i, (series_min, series_max)) in cols.iter().copied() {
                        div { style: "{scale_chip_style(i)}", {chart_axis_label((series_min + series_max) * 0.5, series_min, series_max)} }
                    }
                }
                div { style: "{bottom_row_style}",
                    for (i, (series_min, series_max)) in cols.iter().copied() {
                        div { style: "{scale_chip_style(i)}", {chart_axis_label(series_min, series_min, series_max)} }
                    }
                }
            }
        }
    }
}

fn normalized_scale_connector_overlay(
    placements: &[ScaleLabelPlacement],
    y_axis_x: f64,
    rail_gap: f64,
    scale_chip_width: f64,
    view_w: f64,
    view_h: f64,
) -> Element {
    rsx! {
        svg {
            style: "position:absolute; inset:0; width:100%; height:100%; pointer-events:none; overflow:visible;",
            view_box: "0 0 {view_w} {view_h}",
            preserve_aspect_ratio: "none",
            for entry in placements.iter() {
                line {
                    x1: "{-(rail_gap + entry.rail_column as f64 * (scale_chip_width + DATA_CHART_VERTICAL_SCALE_LABEL_RAIL_GAP))}",
                    y1: "{entry.label_y}",
                    x2: "{y_axis_x}",
                    y2: "{entry.target_y}",
                    stroke: "#fbbf24",
                    stroke_width: "1.2",
                    stroke_opacity: "0.72",
                    vector_effect: "non-scaling-stroke",
                }
                circle {
                    cx: "{y_axis_x}",
                    cy: "{entry.target_y}",
                    r: "1.4",
                    fill: "#fbbf24",
                    opacity: "0.86",
                }
            }
        }
    }
}

#[component]
fn SummaryCard(
    label: String,
    value: String,
    min: Option<String>,
    max: Option<String>,
    color: &'static str,
    theme: ThemeConfig,
) -> Element {
    let mm = match (min.as_deref(), max.as_deref()) {
        (Some(mi), Some(ma)) => Some(format!(
            "{} {mi} • {} {ma}",
            translate_text("min"),
            translate_text("max")
        )),
        _ => None,
    };

    rsx! {
        div { style: "padding:10px; border-radius:12px; background:{theme.panel_background_alt}; border:1px solid {theme.border}; width:100%; min-width:0; box-sizing:border-box;",
            div { style: "font-size:12px; color:{color}; line-height:1.15; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{label}" }
            div { style: "font-size:18px; color:{theme.text_primary}; line-height:1.1; min-width:0; overflow-wrap:anywhere; word-break:break-word;", super::over_range::ValueText { text: value } }
            if let Some(t) = mm {
                div { style: "font-size:11px; color:{theme.text_muted}; margin-top:4px; line-height:1.2; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{t}" }
            }
        }
    }
}

fn summary_grid_style(item_count: usize) -> String {
    if item_count <= 1 {
        "display:grid; gap:10px; align-items:stretch; grid-template-columns:minmax(0, min(220px, 100%)); justify-content:start; width:100%; min-width:0;".to_string()
    } else {
        "display:grid; gap:10px; align-items:stretch; grid-template-columns:repeat(auto-fit, minmax(min(100%, 128px), 1fr)); width:100%; min-width:0;".to_string()
    }
}

fn format_value(v: Option<f32>, formatter: Option<&ValueFormatter>) -> String {
    match v {
        Some(x) => {
            let kind = formatter
                .and_then(|formatter| formatter.kind.clone())
                .unwrap_or(ValueFormatKind::Number);
            let precision = formatter.and_then(|formatter| formatter.precision);
            let prefix = formatter
                .and_then(|formatter| formatter.prefix.as_deref())
                .unwrap_or("");
            let suffix = formatter
                .and_then(|formatter| formatter.suffix.as_deref())
                .unwrap_or("");
            let value = match kind {
                ValueFormatKind::Number => format!("{x:.prec$}", prec = precision.unwrap_or(4)),
                ValueFormatKind::Integer => format!("{}", x.round() as i64),
            };
            format!("{prefix}{value}{suffix}")
        }
        None => "-".to_string(),
    }
}

fn boolean_value_text(v: Option<f32>, labels: Option<&BooleanLabels>) -> String {
    let true_label = labels.map(|l| l.true_label.as_str()).unwrap_or("Open");
    let false_label = labels.map(|l| l.false_label.as_str()).unwrap_or("Closed");
    let unknown_label = labels
        .and_then(|l| l.unknown_label.as_deref())
        .unwrap_or("Unknown");
    match v {
        Some(val) if val >= 0.5 => translate_text(true_label),
        Some(_) => translate_text(false_label),
        None => translate_text(unknown_label),
    }
}

fn fullscreen_view_height() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        let h = web_sys::window()
            .and_then(|w| w.inner_height().ok())
            .and_then(|v| v.as_f64())
            .unwrap_or(700.0);
        (h - 140.0).max(360.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        600.0
    }
}

fn fmt_span(span_min: f32) -> String {
    if !span_min.is_finite() || span_min <= 0.0 {
        "-0 s".to_string()
    } else if span_min < 1.0 {
        format!("-{:.0} s", span_min * 60.0)
    } else {
        format!("-{:.1} min", span_min)
    }
}

/// Shared by the data and calibration tabs. The backend owns this setting and
/// drives the DAQ's managed input variable; this is not a local chart remap.
#[component]
pub(in crate::telemetry_dashboard) fn Kg50InputSelector(
    theme: ThemeConfig,
    selection: super::settings_navigation::CalibrationContext,
    #[props(default = false)] disabled: bool,
    /// Why the selector is disabled, shown so it never greys out unexplained.
    #[props(default)]
    disabled_reason: Option<String>,
) -> Element {
    use super::settings_navigation::InputSelectionStatus;
    // Every write trigger must retain this mounted form's original owner
    // before the parent may capture the explicit operation. No stale-view rebind.
    let settings_owner = super::station_settings_request::use_factory();
    let mut input = use_signal(|| None::<String>);
    let mut message = use_signal(String::new);
    let mut board = use_signal(|| None::<super::settings_navigation::Kg50BoardStatus>);
    use_future(move || async move {
        loop {
            // The board's own report, read even while a selection is in flight.
            let readback_epoch = *selection.input_epoch.peek();
            let status = settings_owner
                .get::<super::settings_navigation::Kg50BoardStatus>("/api/calibration/kg50_input")
                .await
                .ok();
            // A refused or unconfirmed write is settled by the station's own
            // saved selection once the DAQ reports the same input.
            if let Some(status) = &status
                && let Some(confirmed) = selection.settle_from_readback(readback_epoch, status)
            {
                input.set(Some(confirmed));
            }
            board.set(status);
            let original_epoch = *selection.input_epoch.peek();
            if !selection.selection.peek().pending()
                && let Ok(cfg) = settings_owner
                    .get::<serde_json::Value>("/api/calibration")
                    .await
                && *selection.input_epoch.peek() == original_epoch
                && !selection.selection.peek().pending()
            {
                let loaded = cfg
                    .get("kg50_input")
                    .and_then(|v| v.as_str())
                    .filter(|value| super::settings_navigation::known_input(value));
                input.set(loaded.map(str::to_owned));
                message.set(if loaded.is_none() {
                    "Input selection is unavailable on this station; no source was assumed.".into()
                } else {
                    String::new()
                });
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(2000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    use_effect(move || {
        let input_loaded = input.with_peek(Option::is_some);
        if let InputSelectionStatus::Confirmed(confirmed) = &*selection.selection.read()
            && input_loaded
            && selection.owner_current()
        {
            input.set(Some(confirmed.clone()));
        }
    });
    let status = selection.selection.read().clone();
    let busy = status.pending();
    let selected = input.read().clone().unwrap_or_default();
    let board_status = board.read().clone();
    let board_confirmed = board_status
        .as_ref()
        .is_some_and(|status| status.state == "synced");
    let board_attribute = board_status
        .as_ref()
        .map(|status| {
            format!(
                "{}:{}",
                status.board_input.as_deref().unwrap_or("unknown"),
                status.state
            )
        })
        .unwrap_or_default();
    let board_text = board_status
        .as_ref()
        .map(super::settings_navigation::Kg50BoardStatus::text);
    let epoch = *selection.input_epoch.read();
    rsx! {
        section { style: "padding:12px; border:1px solid {theme.border_soft}; border-radius:10px; background:{theme.panel_background}; display:flex; flex-direction:column; gap:8px;",
            label { r#for: "kg50-input", style: "font-weight:700; color:{theme.text_primary};", "50 kg input" }
            // Recreated per operation: a refused choice must not stay on screen
            // as if it were the station's input.
            for view in [format!("{selected}-{epoch}")] {
            select {
                key: "{view}",
                id: "kg50-input",value:"{selected}",
                disabled:disabled||busy||input.read().is_none(),
                style:"padding:8px;border-radius:6px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;max-width:100%;",
                onchange:move |event|{
                    let requested=event.value();
                    if !settings_owner.current()||disabled||busy||input.peek().is_none(){return;}
                    selection.request.call(requested);
                },
                if selected.is_empty() {option {value:"",disabled:true,"Input selection unavailable"}}
                option {value:"amp2",selected:selected=="amp2","Normal · AMP2 / P8"}
                option {value:"p6_differential",selected:selected=="p6_differential","P6 · pin 3 (+) − pin 4 (−)"}
            }
            }
            if let Some(reason)=disabled_reason {
                p {role:"status",style:"margin:0;font-size:12px;color:{theme.text_secondary};","{reason}"}
            }
            if selection.can_enable_actions() {
                button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;align-self:flex-start;",onclick:move |_|selection.enable_actions(),"Enable actions"}
            }
            if let Some(text)=board_text {
                p {role:"status","data-kg50-board":"{board_attribute}",style:"margin:0;font-size:12px;font-weight:700;color:{theme.text_primary};","{text}"}
            }
            p {style:"margin:0;font-size:12px;color:{theme.text_muted};","Selected input uses the fast load-cell scan with a 250 Hz reporting target. Each input keeps its own calibration."}
            if selected=="p6_differential" {p {style:"margin:0;font-size:12px;color:{theme.text_secondary};","P6 raw readings are differential volts. Calibrate this input on the Calibration page before using kilograms. SD records retain differential ADC samples in volts."}}
            match status {
                InputSelectionStatus::Pending(requested)=>rsx!{p {role:"status",title:"Requested input: {requested}","Saving input selection… Calibration remains unavailable until the station confirms it."}},
                InputSelectionStatus::Confirmed(_)=>rsx!{if !board_confirmed {p {role:"status","Selection saved. Waiting for fresh readings from the selected input."}}},
                InputSelectionStatus::Unconfirmed{requested,detail}=>rsx!{
                    p {role:"status","{detail}"}
                    button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;",disabled,onclick:move |_|{if settings_owner.current(){selection.request.call(requested.clone());}},"Confirm selected input again"}
                },
                InputSelectionStatus::Retired(detail)=>rsx!{
                    p {role:"status","{detail}"}
                    button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;",disabled:disabled||input.read().is_none(),onclick:move |_|{if settings_owner.current()&&let Some(desired)=input.peek().clone(){selection.request.call(desired);}},"Confirm current station input"}
                },
                InputSelectionStatus::Ready=>rsx!{},
            }
            if !message.read().is_empty() {p {role:"status","{message}"}}
        }
    }
}

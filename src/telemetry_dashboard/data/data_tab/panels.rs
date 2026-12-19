//! Live, summary and graph panels.
use super::*;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct DataSource {
    pub(super) data_type: String,
    pub(super) sender_id: Option<String>,
}

#[component]
#[allow(clippy::too_many_arguments)]
pub(super) fn DataLivePanel(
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
    // The station layout places an external board's live ingest status card.
    let live_ingest_status = selected_subtab_ref.and_then(|s| s.live_ingest_status.clone());
    rsx! {
        if let Some(board) = live_ingest_status {
            // Remounted after a reconnect: its request owner retires with the
            // old connection and a fresh one keeps polling.
            for view_key in [crate::telemetry_dashboard::station_mode_observer::connection_view_key()] {
                crate::telemetry_dashboard::data::live_ingest_status::LiveIngestStatusCard { key: "{board}-{view_key}", board: board.clone() }
            }
        }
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
            charts_show_empty: is_graph_allowed,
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
                channel_formatters: channel_formatters.cloned(),
            }
        }
    }
}

pub(super) fn data_live_panel_has_telemetry(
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
pub(super) fn DataSummarySection(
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
    /// The charts below already show the empty state; say it once.
    #[props(default = false)]
    charts_show_empty: bool,
) -> Element {
    let _ = *TELEMETRY_RENDER_EPOCH.read();

    // As displayed: through the group's display filter.
    let latest_row = effective_source.as_ref().and_then(|source| {
        super::super::display_filter::display_latest_row(
            &source.data_type,
            source.sender_id.as_deref(),
        )
    });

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
                for (label, min, max, (value, note), color) in summary_cards {
                    SummaryCard {
                        label: label,
                        min: min,
                        max: max,
                        value: value,
                        note: note,
                        color: color,
                        theme: theme.clone(),
                    }
                }
            }
        };
    }

    let Some(row) = latest_row else {
        if charts_show_empty {
            return rsx! {};
        }
        return rsx! {
            div { class: "gs-empty", style: "padding:2px 2px;", "{translate_text(\"Waiting for telemetry…\")}" }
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
            let shown = match effective_source.as_ref() {
                Some(source) => super::super::sensor_freshness::apply_row(
                    &row,
                    &source.data_type,
                    source.sender_id.as_deref(),
                    i,
                    value,
                ),
                None => super::super::sensor_freshness::shown(
                    &value,
                    None,
                    super::super::sensor_freshness::SENSOR_STALE_MS,
                ),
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
                (shown.main, shown.note),
                summary_color(i),
            )
        })
        .collect();
    rsx! {
        div {
            style: "{grid_style}",
            for (label, min, max, (value, note), color) in row_cards {
                    SummaryCard {
                        label: label,
                        min: min,
                        max: max,
                        value: value,
                        note: note,
                        color: color,
                        theme: theme.clone(),
                    }
            }
        }
    }
}

/// A chart panel's id and title (Settings → Layout arranges them by id).
pub(super) fn chart_panel_id(
    group: &DataChartGroup,
    index: usize,
    chart_key: &str,
) -> (String, String) {
    let title = group
        .title
        .clone()
        .unwrap_or_else(|| format!("Chart {}", index + 1));
    let id = format!(
        "{}:{:?}:{}",
        chart_key_for_group(group, chart_key),
        group.channels,
        title
    );
    (id, title)
}

#[component]
#[allow(clippy::too_many_arguments)]
pub(super) fn DataGraphPanel(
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
    /// The tab's channel formatters: the graph readout's units when no summary item gives one.
    #[props(default)]
    channel_formatters: Option<Vec<ValueFormatter>>,
) -> Element {
    let charts_enabled = *show_chart.read();
    let fullscreen = *is_fullscreen.read();
    let (panel_id, _) = use_chart_panel_visibility(charts_enabled && !fullscreen);
    if charts_enabled || fullscreen {
        let _ = *CHART_RENDER_EPOCH.read();
    }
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
                div { class: "gs26-time-tools gs26-data-graph-tools", style: "justify-content:flex-end; margin-bottom:6px;",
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
                        "{translate_text(\"Full screen\")}"
                    }
                }

                if *show_chart.read() {
                    div { style: "width:100%;",
                        div { class:"gs26-data-graph-groups",
            {let panels=chart_groups.iter().enumerate().map(|(index,group)| {
                let (id,title)=chart_panel_id(group,index,&chart_key);
                super::super::info_panels::InfoPanel::new(&id,&title,"Charts",render_chart_group(
                                group,
                                &chart_key,
                                &labels,
                                &summary_items,
                                channel_formatters.as_deref().unwrap_or_default(),
                                state_chart_labels_vertical,
                                view_w,
                                view_h,
                                left,
                                right,
                                pad_top,
                                pad_bottom,
                                inner_h,
                                &y_pct,
                                &theme,
                            ))
            }).collect();
            rsx! {super::super::info_panels::InfoPanels {key:"data-{chart_key}",page:format!("data-{chart_key}"),panels,wide:true,arranged_in_settings:true}}}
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
                        div { class: "gs26-time-tools gs26-data-graph-tools", style: "justify-content:space-between; gap:12px;",
                            h2 { style: "margin:0; color:{theme.main_tab_accents.get(\"data\").map(String::as_str).unwrap_or(\"#f97316\")};", "{translate_text(\"Data Graph\")}" }
                            button {
                                style: "padding:6px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:0.85rem; cursor:pointer;",
                                onclick: on_toggle_fullscreen,
                                "{translate_text(\"Exit full screen\")}"
                            }
                        }

                        div {
                            style: "flex:1; min-height:0; width:100%; overflow-y:auto;",
                            div { class:"gs26-data-graph-groups-fullscreen",
            {let panels=chart_groups.iter().enumerate().map(|(index,group)| {
                let (id,title)=chart_panel_id(group,index,&chart_key);
                super::super::info_panels::InfoPanel::new(&id,&title,"Charts",render_chart_group(
                                    group,
                                    &chart_key,
                                    &labels,
                                    &summary_items,
                                    channel_formatters.as_deref().unwrap_or_default(),
                                    state_chart_labels_vertical,
                                    view_w,
                                    view_h_full,
                                    left,
                                    right,
                                    pad_top,
                                    pad_bottom,
                                    inner_h_full,
                                    &y_pct,
                                    &theme,
                                ))
            }).collect();
            rsx! {super::super::info_panels::InfoPanels {key:"data-{chart_key}",page:format!("data-{chart_key}"),panels,wide:true,arranged_in_settings:true}}}
        }
                        }
                    }
                }
            }
        }
    }
}

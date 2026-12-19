//! Chart group rendering and scale labels.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_chart_group(
    group: &DataChartGroup,
    fallback_chart_key: &str,
    fallback_labels: &[String],
    summary_items: &[DataSummaryItem],
    channel_formatters: &[ValueFormatter],
    state_chart_labels_vertical: bool,
    view_w: f64,
    view_h: f64,
    left: f64,
    right: f64,
    pad_top: f64,
    pad_bottom: f64,
    inner_h: f64,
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
                div { class: "gs-empty", style: "font-size:12px;", "{translate_text(\"No chart data yet.\")}" }
            }
        };
    }
    let y_mid = (y_min + y_max) * 0.5;
    let y_max_s = chart_axis_label(y_max, y_min, y_max);
    let y_mid_s = chart_axis_label(y_mid, y_min, y_max);
    let y_min_s = chart_axis_label(y_min, y_min, y_max);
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
        format!("height:{rendered_chart_height}px; padding-bottom:var(--gs-space-3);")
    } else {
        format!("aspect-ratio:{view_w}/{view_h};")
    };
    let drawing_size = if use_per_series_scale {
        "flex:1 0 160px; min-width:160px;"
    } else {
        "flex:1 1 auto; min-width:0;"
    };
    let axis_inset = if use_per_series_scale {
        per_series_label_width + 6.0
    } else {
        0.0
    };
    let readout_source = live_readout_source(
        group,
        &chart_key,
        multi_series.as_deref(),
        (summary_items, fallback_chart_key, channel_formatters),
        &legend_labels,
        if use_per_series_scale {
            Some(per_series_scales.as_slice())
        } else {
            None
        },
        (y_min, y_max),
        (view_h, pad_top, pad_bottom),
    );
    let window_end_ms = match &readout_source {
        crate::telemetry_dashboard::graph_readout::ReadoutSource::Live(live) => {
            live.window_end_ms()
        }
        _ => None,
    };
    let zoom_label = group
        .title
        .as_ref()
        .map(|title| translate_text(title))
        .unwrap_or_else(|| legend_labels.join(", "));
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
        div { class:"gs26-time-plot", "data-time-plot":"", style: "box-sizing:border-box; min-width:0; width:100%; background:{theme.app_background}; border-radius:14px; border:1px solid {theme.border}; padding:12px; display:flex; flex-direction:column; gap:8px;",
            if let Some(title) = group.title.as_ref() {
                div { style: "font-size:13px; font-weight:600; color:{theme.text_primary};", "{translate_text(title)}" }
            }
            if let Some((kind, note)) = reseed_note.as_ref() {
                {reseed_note_banner(kind, note, theme, false)}
            }
            if let Some(note) = super::super::data_chart::accel_filter_note(&chart_key) {
                div { style: "font-size:12px; opacity:0.8; padding:4px 0;", "{note}" }
            }
            div { class: if use_per_series_scale {"gs26-series-scales"} else {"gs26-value-chart"},
                if !use_per_series_scale {
                    div { class:"gs26-value-scale",
                        span { style:"top:{y_pct(pad_top + 6.0, view_h)};", "{y_max_s}" }
                        span { style:"top:{y_pct(pad_top + inner_h / 2.0 + 4.0, view_h)}; transform:translateY(-50%);", "{y_mid_s}" }
                        span { style:"top:{y_pct(view_h - pad_bottom + 1.0, view_h)}; transform:translateY(-100%);", "{y_min_s}" }
                    }
                }
                div { class:"gs26-time-canvas-row", style: "display:flex; gap:6px; align-items:stretch; width:100%; min-width:0; overflow-x:auto; {chart_shell_size_style}",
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
                    div { class:"gs26-time-drawing", style: "position:relative; {drawing_size} height:100%;",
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
                        {crate::telemetry_dashboard::time_axis::cursor_line(chart_left, chart_right, view_w)}
                        crate::telemetry_dashboard::graph_readout::GraphReadout { source: readout_source }
                        // All live data charts share network time: they zoom and pan together.
                        crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "data.live", label: zoom_label }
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
                if span_min.is_finite() && span_min > 0.0 {
                    div { class:"gs26-chart-time", style: "margin-left:{axis_inset}px;",
                        crate::telemetry_dashboard::time_axis::TimeAxis {
                            source_id: format!("data.{chart_key}"),
                            duration_ms: (f64::from(span_min) * 60_000.0).round() as i64,
                            end_ms: window_end_ms,
                            plot_left: chart_left, plot_right: chart_right, view_width: view_w
                        }
                    }
                }
            }
            if !legend_rows.is_empty() {
                div { style: "display:flex; flex-wrap:wrap; gap:8px; padding:6px 10px; background:var(--gs-surface-2); border:1px solid {theme.border_soft}; border-radius:10px;",
                    for (i, label) in legend_rows.iter() {
                        div { style: "display:flex; align-items:center; gap:6px; font-size:12px; color:var(--gs-text);",
                            SeriesSwatch { index: *i }
                            "{translate_text(label)}"
                        }
                    }
                }
            }
        }
    }
}

/// The graph readout's view of a chart group: each drawn line's cache key,
/// channel, legend label, colour, scale and the station's unit for it.
#[allow(clippy::too_many_arguments)]
fn live_readout_source(
    group: &DataChartGroup,
    chart_key: &str,
    multi_series: Option<&[ChartSeriesSpec]>,
    (summary_items, tab_data_type, channel_formatters): (
        &[DataSummaryItem],
        &str,
        &[ValueFormatter],
    ),
    legend_labels: &[String],
    per_series_scales: Option<&[Option<(f32, f32)>]>,
    shared_scale: (f32, f32),
    (view_h, pad_top, pad_bottom): (f64, f64, f64),
) -> crate::telemetry_dashboard::graph_readout::ReadoutSource {
    use super::super::data_chart::{LiveReadout, LiveReadoutSeries};
    let lines: Vec<(String, &str, Option<&str>, usize)> = match multi_series {
        Some(series) => series
            .iter()
            .map(|spec| {
                let key = spec
                    .sender_id
                    .as_deref()
                    .map(|sender| sender_scoped_chart_key(&spec.data_type, sender))
                    .unwrap_or_else(|| spec.data_type.clone());
                (
                    key,
                    spec.data_type.as_str(),
                    spec.sender_id.as_deref(),
                    spec.index,
                )
            })
            .collect(),
        None => group
            .channels
            .iter()
            .map(|channel| {
                (
                    chart_key.to_string(),
                    group.data_type.as_deref().unwrap_or(chart_key),
                    group.sender_id.as_deref(),
                    *channel,
                )
            })
            .collect(),
    };
    let series = lines
        .into_iter()
        .enumerate()
        .filter_map(|(i, (key, data_type, sender, channel))| {
            let scale = match per_series_scales {
                Some(scales) => scales.get(i).copied().flatten()?,
                None => shared_scale,
            };
            let formatter = summary_items
                .iter()
                .find(|item| {
                    item.data_type == data_type
                        && item.index == channel
                        && (sender.is_none() || item.sender_id.as_deref() == sender)
                })
                .and_then(|item| item.formatter.as_ref())
                // Otherwise the tab's own channel formatter, as its value cards use.
                .or_else(|| {
                    (data_type == tab_data_type)
                        .then(|| channel_formatters.get(channel))
                        .flatten()
                });
            Some(LiveReadoutSeries {
                chart_key: key,
                channel,
                label: legend_labels
                    .get(i)
                    .map(|label| translate_text(label))
                    .unwrap_or_default(),
                prefix: formatter.and_then(|f| f.prefix.clone()).unwrap_or_default(),
                suffix: formatter.and_then(|f| f.suffix.clone()).unwrap_or_default(),
                color: series_color(i).to_string(),
                scale,
            })
        })
        .collect();
    crate::telemetry_dashboard::graph_readout::ReadoutSource::Live(std::rc::Rc::new(LiveReadout {
        series,
        view_h,
        pad_top,
        pad_bottom,
    }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn chart_group_render_payload_cached(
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

pub(super) fn stacked_scale_label_placements(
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
pub(super) fn normalized_scale_labels_side<F>(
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

pub(super) fn normalized_scale_connector_overlay(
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

/// The live readout a chart group builds, with a shared scale (tests).
#[cfg(test)]
pub(super) fn live_readout_source_for_tests(
    group: &DataChartGroup,
    tab_data_type: &str,
    channel_formatters: &[ValueFormatter],
    legend_labels: &[String],
) -> crate::telemetry_dashboard::graph_readout::ReadoutSource {
    live_readout_source(
        group,
        group.data_type.as_deref().unwrap_or(tab_data_type),
        None,
        (&[], tab_data_type, channel_formatters),
        legend_labels,
        None,
        (0.0, 100.0),
        (100.0, 4.0, 4.0),
    )
}

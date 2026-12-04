//! Effective sources, labels, chart groups and summary values for a data tab.
use super::*;

pub(super) fn summary_color(i: usize) -> &'static str {
    series_color(i)
}

pub(super) fn effective_source(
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

pub(super) fn effective_labels(
    tab: Option<&DataTabSpec>,
    subtab: Option<&DataSubtabSpec>,
) -> Vec<String> {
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

pub(super) fn effective_channel_formatters<'a>(
    tab: Option<&'a DataTabSpec>,
    subtab: Option<&'a DataSubtabSpec>,
) -> Option<&'a Vec<ValueFormatter>> {
    subtab
        .and_then(|subtab| subtab.channel_formatters.as_ref())
        .or_else(|| tab.and_then(|tab| tab.channel_formatters.as_ref()))
}

pub(super) fn effective_boolean_labels<'a>(
    tab: Option<&'a DataTabSpec>,
    subtab: Option<&'a DataSubtabSpec>,
) -> Option<&'a BooleanLabels> {
    subtab
        .and_then(|subtab| subtab.boolean_labels.as_ref())
        .or_else(|| tab.and_then(|tab| tab.boolean_labels.as_ref()))
}

pub(super) fn effective_channel_boolean_labels<'a>(
    tab: Option<&'a DataTabSpec>,
    subtab: Option<&'a DataSubtabSpec>,
) -> Option<&'a Vec<BooleanLabels>> {
    subtab
        .and_then(|subtab| subtab.channel_boolean_labels.as_ref())
        .or_else(|| tab.and_then(|tab| tab.channel_boolean_labels.as_ref()))
}

pub(super) fn effective_chart_groups(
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

pub(super) fn chart_groups_have_graph_source(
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

pub(super) fn chart_key_for_group(group: &DataChartGroup, fallback: &str) -> String {
    if let Some(data_type) = group.data_type.as_deref() {
        if let Some(sender_id) = group.sender_id.as_deref() {
            return sender_scoped_chart_key(data_type, sender_id);
        }
        return data_type.to_string();
    }
    fallback.to_string()
}

pub(super) fn chart_key_for_source(source: &DataSource) -> String {
    source
        .sender_id
        .as_deref()
        .map(|sender_id| sender_scoped_chart_key(&source.data_type, sender_id))
        .unwrap_or_else(|| source.data_type.clone())
}

pub(super) fn chart_series_for_group(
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

pub(super) fn summary_item_has_value(item: &DataSummaryItem) -> bool {
    // An over-range channel is telemetry too: it shows OVR, not "waiting".
    super::super::latest_telemetry_reading(&item.data_type, item.sender_id.as_deref(), item.index)
        != super::super::over_range::Reading::Missing
}

/// A summary item's value and, when stale, its last-value note (the shared
/// sensor rule, `sensor_freshness`).
pub(super) fn summary_item_value(item: &DataSummaryItem) -> (String, Option<String>) {
    let shown = super::super::sensor_freshness::apply_latest(
        &item.data_type,
        item.sender_id.as_deref(),
        item.index,
        summary_item_text(item),
    );
    (shown.main, shown.note)
}

fn summary_item_text(item: &DataSummaryItem) -> String {
    let reading = super::super::display_filter::display_reading(
        &item.data_type,
        item.sender_id.as_deref(),
        item.index,
    );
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

pub(super) fn effective_show_min_max(
    current_tab: Option<&DataTabSpec>,
    selected_subtab: Option<&DataSubtabSpec>,
) -> bool {
    selected_subtab
        .and_then(|subtab| subtab.show_min_max)
        .or_else(|| current_tab.and_then(|tab| tab.show_min_max))
        .unwrap_or(true)
}

pub(super) fn summary_item_show_min_max(
    item: &DataSummaryItem,
    current_tab: Option<&DataTabSpec>,
    selected_subtab: Option<&DataSubtabSpec>,
) -> bool {
    item.show_min_max
        .unwrap_or_else(|| effective_show_min_max(current_tab, selected_subtab))
}

//! Data-type choices, ranges and channels for a card.
use super::*;

/// Base indices with visibility for the dashboard shown in `phase`.
pub(super) fn phase_view(
    cards: &[Card],
    profiles: &super::super::mission_phase::PhaseProfiles,
    phase: Option<super::super::mission_phase::Phase>,
) -> Vec<(usize, bool)> {
    let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
    let visible: Vec<bool> = cards.iter().map(|card| card.visible).collect();
    super::super::mission_phase::profile_order(
        &ids,
        &visible,
        phase.and_then(|phase| profiles.profile(phase)),
    )
}

pub(super) fn data_type_choices(
    layout: &super::super::layout::DataTabLayout,
    cards: &[Card],
    observed: impl IntoIterator<Item = String>,
) -> Vec<(String, String)> {
    let mut types = std::collections::BTreeMap::<String, String>::new();
    for id in defaults()
        .into_iter()
        .chain(cards.iter().cloned())
        .map(|card| card.data_type)
        .chain(observed)
    {
        if !id.is_empty() {
            types.entry(id.clone()).or_insert(id);
        }
    }
    let mut insert = |id: &str, label: &str| {
        if !id.is_empty() {
            let entry = types
                .entry(id.to_string())
                .or_insert_with(|| label.to_string());
            if entry == id {
                *entry = label.to_string();
            }
        }
    };
    for tab in &layout.tabs {
        if !tab.channels.is_empty() {
            insert(&tab.id, &tab.label);
        }
        for group in tab.chart_groups.iter().flatten() {
            if let Some(id) = &group.data_type {
                insert(id, group.title.as_deref().unwrap_or(id));
            }
            for series in group.chart_series.iter().flatten() {
                insert(
                    &series.data_type,
                    series.label.as_deref().unwrap_or(&series.data_type),
                );
            }
        }
        for subtab in tab.subtabs.iter().flatten() {
            if let Some(id) = subtab
                .data_type
                .as_deref()
                .or_else(|| (!tab.channels.is_empty()).then_some(tab.id.as_str()))
            {
                insert(id, &subtab.label);
            }
            for group in subtab.chart_groups.iter().flatten() {
                if let Some(id) = &group.data_type {
                    insert(id, group.title.as_deref().unwrap_or(id));
                }
                for series in group.chart_series.iter().flatten() {
                    insert(
                        &series.data_type,
                        series.label.as_deref().unwrap_or(&series.data_type),
                    );
                }
            }
            for item in subtab.summary_items.iter().flatten() {
                insert(&item.data_type, &item.label);
            }
        }
    }
    types
        .into_iter()
        .map(|(id, label)| {
            let text = if id == label {
                id.clone()
            } else {
                format!("{label} ({id})")
            };
            (id, text)
        })
        .collect()
}

pub(super) fn choice_strings(values: impl IntoIterator<Item = String>) -> Vec<String> {
    values
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn card_ranges(card: &Card) -> Vec<(f32, f32)> {
    let mut ranges = vec![
        (0., 1.),
        (0., 5.),
        (0., 10.),
        (0., 20.),
        (0., 50.),
        (0., 100.),
        (0., 500.),
        (0., 1000.),
        (0., 5000.),
        (0., 10000.),
        (-1., 1.),
        (-10., 10.),
        (-50., 50.),
        (-100., 100.),
        (-1000., 1000.),
    ];
    for range in defaults()
        .iter()
        .map(|card| (card.min, card.max))
        .chain([(card.min, card.max)])
    {
        if !ranges.contains(&range) {
            ranges.push(range);
        }
    }
    ranges
}

pub(super) fn card_channels(
    layout: &super::super::layout::DataTabLayout,
    data_type: &str,
    saved_index: usize,
    observed_count: usize,
) -> Vec<(usize, String)> {
    use std::collections::BTreeMap;
    fn labels(map: &mut BTreeMap<usize, String>, names: &[String]) {
        for (index, name) in names.iter().take(128).enumerate() {
            map.entry(index).or_insert_with(|| name.clone());
        }
    }
    fn group(
        map: &mut BTreeMap<usize, String>,
        group: &super::super::layout::DataChartGroup,
        inherited: &str,
        data_type: &str,
    ) {
        if group.data_type.as_deref().unwrap_or(inherited) == data_type {
            for (position, index) in group
                .channels
                .iter()
                .copied()
                .filter(|i| *i < 128)
                .enumerate()
            {
                let label = group
                    .labels
                    .as_ref()
                    .and_then(|names| names.get(position))
                    .cloned()
                    .unwrap_or_else(|| format!("Channel {index}"));
                map.entry(index).or_insert(label);
            }
        }
        for series in group
            .chart_series
            .iter()
            .flatten()
            .filter(|s| s.data_type == data_type && s.index < 128)
        {
            map.entry(series.index).or_insert_with(|| {
                series
                    .label
                    .clone()
                    .unwrap_or_else(|| format!("Channel {}", series.index))
            });
        }
    }
    let mut channels = BTreeMap::new();
    for tab in &layout.tabs {
        if tab.id == data_type {
            labels(&mut channels, &tab.channels);
        }
        for chart in tab.chart_groups.iter().flatten() {
            group(&mut channels, chart, &tab.id, data_type);
        }
        for subtab in tab.subtabs.iter().flatten() {
            let source = subtab.data_type.as_deref().unwrap_or(&tab.id);
            if source == data_type {
                labels(
                    &mut channels,
                    subtab.channels.as_deref().unwrap_or(&tab.channels),
                );
            }
            for chart in subtab.chart_groups.iter().flatten() {
                group(&mut channels, chart, source, data_type);
            }
            for item in subtab
                .summary_items
                .iter()
                .flatten()
                .filter(|item| item.data_type == data_type && item.index < 128)
            {
                channels
                    .entry(item.index)
                    .or_insert_with(|| item.label.clone());
            }
        }
    }
    for source in defaults()
        .into_iter()
        .filter(|source| source.data_type == data_type)
    {
        channels.entry(source.index).or_insert(source.label);
    }
    for index in 0..observed_count.min(128) {
        channels
            .entry(index)
            .or_insert_with(|| format!("Channel {index}"));
    }
    channels
        .entry(saved_index)
        .or_insert_with(|| format!("Saved channel {saved_index}"));
    channels
        .into_iter()
        .map(|(index, label)| (index, format!("{label} [{index}]")))
        .collect()
}

pub(super) fn card_with_source(mut card: Card, data_type: String) -> Card {
    card.data_type = data_type;
    card.index = 0;
    if let Some(source) = defaults()
        .into_iter()
        .find(|source| source.data_type == card.data_type)
    {
        card.sender = source.sender;
        card.unit = source.unit;
        card.min = source.min;
        card.max = source.max;
    } else {
        card.sender.clear();
        card.unit.clear();
        card.min = 0.;
        card.max = 100.;
    }
    card
}

pub(super) fn display_card(mut card: Card, test_fire: bool) -> Card {
    if test_fire && card.data_type == "LOADCELL_WEIGHT_KG" {
        card.label = "Thrust".into();
        card.unit = "N".into();
        card.max *= 9.80665;
        card.min *= 9.80665;
    }
    card
}

//! Flight cards and defaults derived from the station layout.
use super::*;

/// BAROMETER_DATA is the FC's `baro { alt, prs, tmp }`: altitude is element 0.
pub(super) const BARO_ALTITUDE_INDEX: usize = 0;

/// Flight cards: hidden in the base dashboard, shown on top by the default
/// In flight and Landed phase profiles.
pub(super) fn flight_cards() -> Vec<Card> {
    let card = |id: &str,
                label: &str,
                data_type: &str,
                index: usize,
                unit: &str,
                min: f32,
                max: f32,
                display: &str| Card {
        id: id.into(),
        pinned: false,
        stream_id: String::new(),
        width: default_width(),
        precision: 1,
        label: label.into(),
        section: "Flight".into(),
        data_type: data_type.into(),
        sender: if matches!(display, "map" | "maxima") || data_type == "VEHICLE_SPEED" {
            String::new()
        } else {
            "FC".into()
        },
        index,
        unit: unit.into(),
        display: display.into(),
        min,
        max,
        visible: false,
    };
    vec![
        card(
            "flight-altitude",
            "Altitude",
            "BAROMETER_DATA",
            BARO_ALTITUDE_INDEX,
            "m",
            0.0,
            5000.0,
            "trend",
        ),
        card(
            "flight-speed",
            "Vertical speed",
            "VEHICLE_SPEED",
            0,
            "m/s",
            -500.0,
            500.0,
            "trend",
        ),
        card(
            "flight-accel",
            "Acceleration (Z)",
            "ACCEL_DATA",
            2,
            "m/s²",
            -200.0,
            200.0,
            "trend",
        ),
        card(
            "flight-gyro-x",
            "Gyro roll",
            "GYRO_DATA",
            0,
            "deg/s",
            -1000.0,
            1000.0,
            "trend",
        ),
        card(
            "flight-gyro-y",
            "Gyro pitch",
            "GYRO_DATA",
            1,
            "deg/s",
            -1000.0,
            1000.0,
            "trend",
        ),
        card(
            "flight-gyro-z",
            "Gyro yaw",
            "GYRO_DATA",
            2,
            "deg/s",
            -1000.0,
            1000.0,
            "trend",
        ),
        card(
            "flight-max-altitude",
            "Max altitude",
            "FLIGHT_MAXIMA",
            0,
            "m",
            0.0,
            1.0,
            "maxima",
        ),
        card(
            "flight-max-speed",
            "Max speed",
            "FLIGHT_MAXIMA",
            1,
            "m/s",
            0.0,
            1.0,
            "maxima",
        ),
        card(
            "flight-max-accel",
            "Max acceleration",
            "FLIGHT_MAXIMA",
            2,
            "m/s²",
            0.0,
            1.0,
            "maxima",
        ),
        {
            let mut map = card(
                "flight-mini-map",
                "Rocket position",
                "MINI_MAP",
                0,
                "",
                0.0,
                1.0,
                "map",
            );
            map.width = "wide".into();
            map
        },
    ]
}

/// Data types the station's data tab names (tabs with channels, subtab
/// sources, chart groups, chart series and summary items).
pub(super) fn layout_data_types(
    layout: &super::super::layout::DataTabLayout,
) -> std::collections::BTreeSet<String> {
    let mut types = std::collections::BTreeSet::new();
    let groups = |types: &mut std::collections::BTreeSet<String>,
                  groups: Option<&Vec<super::super::layout::DataChartGroup>>| {
        for group in groups.into_iter().flatten() {
            types.extend(group.data_type.clone());
            types.extend(
                group
                    .chart_series
                    .iter()
                    .flatten()
                    .map(|series| series.data_type.clone()),
            );
        }
    };
    for tab in &layout.tabs {
        if !tab.channels.is_empty() {
            types.insert(tab.id.clone());
        }
        groups(&mut types, tab.chart_groups.as_ref());
        for subtab in tab.subtabs.iter().flatten() {
            if let Some(id) = subtab
                .data_type
                .as_deref()
                .or_else(|| (!tab.channels.is_empty()).then_some(tab.id.as_str()))
            {
                types.insert(id.to_string());
            }
            groups(&mut types, subtab.chart_groups.as_ref());
            types.extend(
                subtab
                    .summary_items
                    .iter()
                    .flatten()
                    .map(|item| item.data_type.clone()),
            );
        }
    }
    types.retain(|id| !id.is_empty());
    types
}

/// The valves the layout's state view shows (`state_tab` `valve_state`
/// widgets for VALVE_STATE): (index, display label), first widget wins per
/// index, in index order. The data tab's channel names are identifiers
/// ("NormallyOpen"), not what an operator reads.
pub(in crate::telemetry_dashboard) fn layout_valve_labels(
    state: &super::super::layout::StateTabLayout,
) -> Vec<(usize, String)> {
    let mut out = std::collections::BTreeMap::new();
    for widget in state
        .states
        .iter()
        .flat_map(|s| &s.sections)
        .flat_map(|s| &s.widgets)
    {
        if !matches!(
            widget.kind,
            super::super::layout::StateWidgetKind::ValveState
        ) || widget
            .data_type
            .as_deref()
            .is_some_and(|t| t != "VALVE_STATE")
        {
            continue;
        }
        for valve in widget.valves.iter().flatten() {
            let label = valve.label.trim();
            if !label.is_empty() {
                out.entry(valve.index)
                    .or_insert_with(|| label.chars().take(120).collect::<String>());
            }
        }
    }
    out.into_iter().collect()
}

/// The unit the data tab's formatter suffix gives a channel (" psig" -> "psig").
pub(super) fn layout_channel_unit(
    layout: &super::super::layout::DataTabLayout,
    data_type: &str,
    index: usize,
) -> Option<String> {
    let unit = |formatter: Option<&super::super::layout::ValueFormatter>| {
        formatter
            .and_then(|f| f.suffix.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    for tab in &layout.tabs {
        if tab.id == data_type
            && let Some(found) = unit(tab.channel_formatters.as_ref().and_then(|f| f.get(index)))
        {
            return Some(found);
        }
        for subtab in tab.subtabs.iter().flatten() {
            if subtab.data_type.as_deref().unwrap_or(&tab.id) == data_type
                && let Some(found) = unit(
                    subtab
                        .channel_formatters
                        .as_ref()
                        .and_then(|f| f.get(index)),
                )
            {
                return Some(found);
            }
            for item in subtab
                .summary_items
                .iter()
                .flatten()
                .filter(|item| item.data_type == data_type && item.index == index)
            {
                if let Some(found) = unit(item.formatter.as_ref()) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Default cards for the station's layout. The built-in list stays the
/// fallback when the layout has no data tab. Otherwise a built-in card is kept
/// only when the data tab names its data type; valve labels and units come
/// from the data tab and battery gauges top out at the matching battery
/// source's full voltage. A layout sharing none of the built-in fill or
/// avionics types gets one card per data-tab tab instead. Card ids stay those
/// of the built-in list so phase profiles keep working.
pub(super) fn layout_defaults(
    layout: &super::super::layout::DataTabLayout,
    battery: &super::super::layout::BatteryLayoutConfig,
    valves: &[(usize, String)],
) -> Vec<Card> {
    let builtin = defaults();
    if layout.tabs.is_empty() {
        return builtin;
    }
    let types = layout_data_types(layout);
    let (flight, base): (Vec<Card>, Vec<Card>) = builtin
        .into_iter()
        .partition(|card| card.section == "Flight");
    let mut cards = base
        .into_iter()
        .filter(|card| types.contains(&card.data_type))
        .map(|mut card| {
            if let Some(unit) = layout_channel_unit(layout, &card.data_type, card.index) {
                card.unit = unit;
            }
            if let Some(source) = battery.sources.iter().find(|source| {
                source.sender_id == card.sender
                    && (source.input_data_type.is_empty()
                        || source.input_data_type == card.data_type)
                    && card.data_type == "BATTERY_VOLTAGE"
            }) && source.full_voltage.is_finite()
                && source.full_voltage > card.min
            {
                card.max = source.full_voltage;
            }
            card
        })
        .collect::<Vec<_>>();
    // One valve card per valve the layout's state view shows, with its label;
    // the built-in valve cards keep their ids (and phase profiles).
    if !valves.is_empty()
        && let Some(at) = cards
            .iter()
            .position(|card| card.data_type == "VALVE_STATE")
    {
        let builtin: Vec<Card> = cards
            .iter()
            .filter(|card| card.data_type == "VALVE_STATE")
            .cloned()
            .collect();
        cards.retain(|card| card.data_type != "VALVE_STATE");
        let section = builtin[0].section.clone();
        let laid_out = valves.iter().map(|(index, label)| {
            let mut card = builtin
                .iter()
                .find(|card| card.index == *index)
                .cloned()
                .unwrap_or_else(|| Card {
                    id: default_card_id(&section, label, "VALVE_STATE", *index),
                    index: *index,
                    ..builtin[0].clone()
                });
            card.label = label.clone();
            card
        });
        cards.splice(at..at, laid_out);
    }
    if cards.is_empty() {
        cards = layout
            .tabs
            .iter()
            .filter(|tab| !tab.channels.is_empty())
            .take(16)
            .map(|tab| Card {
                id: default_card_id("Data", &tab.label, &tab.id, 0),
                pinned: false,
                stream_id: String::new(),
                width: default_width(),
                precision: default_precision(),
                label: tab.label.chars().take(120).collect(),
                section: "Data".into(),
                data_type: tab.id.clone(),
                sender: String::new(),
                index: 0,
                unit: layout_channel_unit(layout, &tab.id, 0)
                    .filter(|unit| unit.len() < 32)
                    .unwrap_or_default(),
                display: "number".into(),
                min: 0.0,
                max: 100.0,
                visible: true,
            })
            .collect();
    }
    cards.extend(flight);
    if valid(&cards) { cards } else { defaults() }
}

/// The layout's defaults for an untouched built-in dashboard; `None` when the
/// operator has customised the dashboard or nothing changes.
pub(super) fn untouched_layout_defaults(
    current: &[Card],
    layout: &super::super::layout::DataTabLayout,
    valves: &[(usize, String)],
    battery: &super::super::layout::BatteryLayoutConfig,
) -> Option<Vec<Card>> {
    if current != defaults().as_slice() {
        return None;
    }
    let next = layout_defaults(layout, battery, valves);
    (next.as_slice() != current).then_some(next)
}

/// Replaces an untouched built-in dashboard with the layout's defaults once
/// the station layout is known, saving and returning the new cards.
pub(in crate::telemetry_dashboard) fn adopt_layout_defaults(
    current: &[Card],
    layout: &super::super::layout::DataTabLayout,
    valves: &[(usize, String)],
    battery: &super::super::layout::BatteryLayoutConfig,
) -> Option<Vec<Card>> {
    let next = untouched_layout_defaults(current, layout, valves, battery)?;
    save(&next);
    Some(next)
}

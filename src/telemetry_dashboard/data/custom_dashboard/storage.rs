//! Card ids, migrations and saved cards/profiles.
use super::*;

/// Telemetry readouts can be pinned to the header; maps, maxima and cameras cannot.
pub(super) fn pinnable(card: &Card) -> bool {
    !matches!(card.display.as_str(), "camera" | "map" | "maxima")
}

/// Give every card a unique stable id (older saved cards have none).
pub(super) fn ensure_ids(cards: &mut [Card]) {
    let mut seen = std::collections::HashSet::new();
    for card in cards.iter_mut() {
        if card.id.is_empty() || seen.contains(&card.id) {
            let base = default_card_id(&card.section, &card.label, &card.data_type, card.index);
            let mut id = base.clone();
            let mut n = 2;
            while seen.contains(&id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            card.id = id;
        }
        seen.insert(card.id.clone());
    }
}

pub(super) fn new_card_id(cards: &[Card], base: &str) -> String {
    let mut n = cards.len() + 1;
    loop {
        let id = format!("{base}-{n}");
        if !cards.iter().any(|card| card.id == id) {
            return id;
        }
        n += 1;
    }
}

/// Saved dashboards get the hidden flight cards appended once (version 4),
/// without touching their order or visibility.
pub(super) fn migrate_flight_cards(cards: &mut Vec<Card>) {
    for card in flight_cards() {
        if cards.len() >= 32 {
            break;
        }
        if !cards.iter().any(|existing| existing.id == card.id) {
            cards.push(card);
        }
    }
}

/// Dashboards saved before version 5 read the altitude card from element 2
/// (the barometer's temperature). Point the default card back at altitude.
pub(super) fn migrate_flight_altitude_index(cards: &mut [Card]) {
    for card in cards {
        if card.id == "flight-altitude" && card.data_type == "BAROMETER_DATA" && card.index == 2 {
            card.index = BARO_ALTITUDE_INDEX;
        }
    }
}

pub(super) fn valid(cards: &[Card]) -> bool {
    cards.iter().filter(|c| c.pinned).count() <= 8
        && !cards.is_empty()
        && cards.len() <= 32
        && cards.iter().all(|c| {
            !c.section.trim().is_empty()
                && c.section.len() < 64
                && c.precision <= 6
                && [
                    "number", "bar", "gauge", "trend", "state", "camera", "map", "maxima",
                ]
                .contains(&c.display.as_str())
                && ["normal", "wide", "full"].contains(&c.width.as_str())
                && c.stream_id.len() <= 64
                && (pinnable(c) || !c.pinned)
                && c.id.len() <= 128
                && c.min.is_finite()
                && c.max.is_finite()
                && c.max > c.min
                && c.index < 128
                && !c.data_type.trim().is_empty()
                && c.data_type.len() < 128
                && c.label.len() < 128
                && c.sender.len() < 128
                && c.unit.len() < 32
        })
}

pub(in crate::telemetry_dashboard) fn storage_key() -> String {
    let user = crate::auth::current_session()
        .and_then(|s| s.session.username)
        .unwrap_or_else(|| "anonymous".into());
    format!(
        "{}_cards_v1_{}",
        super::super::dashboard_customization_key(),
        user
    )
}

pub(super) fn save(cards: &[Card]) {
    if valid(cards)
        && let Ok(json) = serde_json::to_string(cards)
    {
        persist::set_string(&storage_key(), &json);
        persist::set_string(&format!("{}_defaults_version", storage_key()), "5");
    }
}

pub(super) fn migrate_default_loadcell_trend(cards: &mut [Card]) {
    let mut legacy = defaults()[0].clone();
    legacy.display = "number".into();
    for card in cards {
        let mut candidate = card.clone();
        candidate.pinned = false;
        if candidate == legacy {
            card.display = "trend".into();
        }
    }
}

pub(super) fn migrate_default_pressure_cards(cards: &mut Vec<Card>) {
    let default_cards = defaults();
    // A custom dashboard gets no new cards. Recognize the original fill dashboard
    // from its existing named loadcells and tank-pressure source.
    let legacy_default_layout = [
        "LOADCELL_50_WEIGHT_KG",
        "LOADCELL_WEIGHT_KG",
        "OX_TANK_PRESSURE",
    ]
    .iter()
    .all(|kind| {
        default_cards
            .iter()
            .find(|card| card.data_type == *kind)
            .is_some_and(|default| {
                cards.iter().any(|card| {
                    card.data_type == default.data_type
                        && card.label == default.label
                        && card.sender == default.sender
                        && card.section == default.section
                })
            })
    });
    if legacy_default_layout
        && cards.len() < 32
        && !cards
            .iter()
            .any(|card| card.data_type == "COMBUSTION_CHAMBER_PRESSURE")
    {
        let chamber = default_cards
            .iter()
            .find(|card| card.data_type == "COMBUSTION_CHAMBER_PRESSURE")
            .unwrap()
            .clone();
        let index = cards
            .iter()
            .position(|card| card.data_type == "OX_TANK_PRESSURE")
            .unwrap_or(cards.len());
        cards.insert(index, chamber);
    }
}

/// A dashboard saved before the ox tank PT rename names FUEL_TANK_PRESSURE.
/// Its cards follow the canonical type; the default card's old label (or a
/// "fuel" label, which was never accurate) becomes the ox tank label. Runs
/// before the default-layout migrations, which compare against `defaults()`.
pub(super) fn migrate_ox_tank_pressure(cards: &mut [Card]) -> bool {
    let mut changed = false;
    for card in cards.iter_mut() {
        if card.data_type != super::super::types::LEGACY_FUEL_TANK_PRESSURE {
            continue;
        }
        card.data_type = super::super::types::OX_TANK_PRESSURE.into();
        if matches!(
            card.label.as_str(),
            "Tank pressure" | "Fuel tank pressure" | "Fuel Tank Pressure"
        ) {
            card.label = "Ox tank pressure".into();
        }
        changed = true;
    }
    changed
}

pub(in crate::telemetry_dashboard) fn load_cards() -> Vec<Card> {
    let mut cards = persist::get_string(&storage_key())
        .and_then(|raw| serde_json::from_str::<Vec<Card>>(&raw).ok())
        .filter(|cards| valid(cards))
        .unwrap_or_else(defaults);
    let version = persist::get_string(&format!("{}_defaults_version", storage_key()));
    ensure_ids(&mut cards);
    if migrate_ox_tank_pressure(&mut cards) {
        save(&cards);
    }
    if version.as_deref() != Some("5") {
        if version.as_deref() != Some("4") {
            if version.as_deref() != Some("3") {
                // Version2 already migrated the loadcell. Preserve later explicit choices.
                if version.as_deref() != Some("2") {
                    migrate_default_loadcell_trend(&mut cards);
                }
                migrate_default_pressure_cards(&mut cards);
            }
            migrate_flight_cards(&mut cards);
        }
        migrate_flight_altitude_index(&mut cards);
        save(&cards);
    }
    cards
}

pub(super) fn profiles_key() -> String {
    format!("{}_phase_profiles_v1", storage_key())
}

/// Per-phase card profiles, saved with the dashboard card layout.
pub(in crate::telemetry_dashboard::data) fn load_profiles()
-> super::super::mission_phase::PhaseProfiles {
    persist::get_string(&profiles_key())
        .and_then(|raw| {
            serde_json::from_str::<super::super::mission_phase::PhaseProfiles>(&raw).ok()
        })
        .filter(|profiles| profiles.valid())
        .unwrap_or_default()
}

pub(super) fn save_profiles(profiles: &super::super::mission_phase::PhaseProfiles) {
    if profiles.valid()
        && let Ok(json) = serde_json::to_string(profiles)
    {
        persist::set_string(&profiles_key(), &json);
    }
}

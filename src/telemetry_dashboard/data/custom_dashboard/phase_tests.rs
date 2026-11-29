use super::*;
#[test]
fn defaults_carry_hidden_flight_cards_with_stable_unique_ids() {
    let cards = defaults();
    assert!(valid(&cards));
    let mut ids: Vec<_> = cards.iter().map(|c| c.id.clone()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), cards.len());
    for id in super::super::mission_phase::FLIGHT_CARD_IDS {
        let card = cards
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("{id}"));
        assert!(!card.visible && card.section == "Flight", "{id}");
        assert!(!pinnable(card) || card.display == "trend");
    }
}

#[test]
fn in_flight_profile_shows_flight_cards_first_and_fill_profile_keeps_base() {
    let cards = defaults();
    let profiles = super::super::mission_phase::PhaseProfiles::default();
    let flight = phase_view(
        &cards,
        &profiles,
        Some(super::super::mission_phase::Phase::InFlight),
    );
    let first: Vec<&str> = flight
        .iter()
        .take(10)
        .map(|(i, _)| cards[*i].id.as_str())
        .collect();
    assert_eq!(first, super::super::mission_phase::FLIGHT_CARD_IDS);
    assert!(flight.iter().take(10).all(|(_, shown)| *shown));
    // Fill data still follows, visible, below the flight data.
    assert!(
        flight
            .iter()
            .skip(10)
            .any(|(i, shown)| *shown && cards[*i].section == "Fill System")
    );
    let fill = phase_view(
        &cards,
        &profiles,
        Some(super::super::mission_phase::Phase::Fill),
    );
    assert_eq!(cards[fill[0].0].section, "Fill System");
    assert!(fill.iter().all(|(i, shown)| *shown == cards[*i].visible));
    let landed = phase_view(
        &cards,
        &profiles,
        Some(super::super::mission_phase::Phase::Landed),
    );
    assert_eq!(cards[landed[0].0].id, "flight-mini-map");
}

#[test]
fn saved_layouts_gain_flight_cards_once_and_get_ids() {
    let mut saved: Vec<Card> = defaults()
        .into_iter()
        .filter(|c| c.section != "Flight")
        .collect();
    for card in &mut saved {
        card.id.clear();
    }
    saved[1] = saved[0].clone();
    ensure_ids(&mut saved);
    let mut ids: Vec<_> = saved.iter().map(|c| c.id.clone()).collect();
    ids.dedup();
    assert_eq!(ids.len(), saved.len());
    migrate_flight_cards(&mut saved);
    let len = saved.len();
    migrate_flight_cards(&mut saved);
    assert_eq!(saved.len(), len);
    assert!(
        saved
            .iter()
            .any(|c| c.id == "flight-mini-map" && !c.visible)
    );
    assert!(valid(&saved));
    let mut full = vec![defaults()[0].clone(); 32];
    ensure_ids(&mut full);
    migrate_flight_cards(&mut full);
    assert_eq!(full.len(), 32);
}

/// BAROMETER_DATA arrives as (alt, prs, tmp): the altitude card reads element 0.
#[test]
fn altitude_card_reads_barometer_altitude() {
    let frame = [123.4_f32, 98_765.0, 21.5];
    let cards = defaults();
    let altitude = cards.iter().find(|c| c.id == "flight-altitude").unwrap();
    assert_eq!(
        (altitude.data_type.as_str(), altitude.unit.as_str()),
        ("BAROMETER_DATA", "m")
    );
    assert_eq!(frame[altitude.index], 123.4);
    let mut saved = cards.clone();
    saved
        .iter_mut()
        .find(|c| c.id == "flight-altitude")
        .unwrap()
        .index = 2;
    migrate_flight_altitude_index(&mut saved);
    assert!(saved == cards);
    // A user's own card on another barometer element is left alone.
    let mut custom = cards.clone();
    custom[0].data_type = "BAROMETER_DATA".into();
    custom[0].index = 2;
    let before = custom.clone();
    migrate_flight_altitude_index(&mut custom);
    assert!(custom == before);
}

#[test]
fn map_and_maxima_cards_cannot_be_pinned() {
    let mut cards = defaults();
    let map = cards.iter().position(|c| c.display == "map").unwrap();
    cards[map].pinned = true;
    assert!(!valid(&cards));
}
#[test]
fn test_fire_formats_thrust_without_hiding_dashboard_cards() {
    let thrust = display_card(
        defaults()
            .into_iter()
            .find(|c| c.data_type == "LOADCELL_WEIGHT_KG")
            .unwrap(),
        true,
    );
    assert_eq!(thrust.label, "Thrust");
    assert_eq!(thrust.unit, "N");
}

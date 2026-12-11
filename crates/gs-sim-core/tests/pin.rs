// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Quick set buttons: no fix, old fix, a rocket in flight, and one's own location in a run. All places are invented.

use gs_sim_core::pin::{Button, Fix, Pin};
use gs_sim_core::site::Source;
use serde_json::json;

const THEN: &str = "2026-12-10T06:00:00Z";
const NOW: &str = "2026-12-10T07:00:00Z";

fn fix(age_s: Option<u64>) -> Fix {
    Fix {
        latitude: 41.123_456,
        longitude: -100.765_432,
        accuracy_m: Some(8.0),
        time: THEN.into(),
        age_s,
        stale: false,
    }
}

#[test]
fn without_a_fix_the_button_is_off_and_says_why() {
    let at = |latitude, longitude| Fix {
        latitude,
        longitude,
        ..fix(Some(1))
    };
    for bad in [
        None,
        Some(at(0.0, 0.0)),
        Some(at(f64::NAN, 1.0)),
        Some(at(91.0, 1.0)),
    ] {
        let button = Button::new("Rocket", Source::Rocket, bad);
        assert!(!button.enabled() && button.press(NOW).is_none());
        assert_eq!(button.note, "No GPS fix");
    }
}

#[test]
fn an_old_position_is_never_shown_as_the_present_one() {
    let note = |f: Fix| {
        let b = Button::new("Rocket", Source::Rocket, Some(f));
        (b.note, b.old)
    };
    assert_eq!(note(fix(Some(5))), ("GPS, 5 s ago".into(), false));
    assert_eq!(note(fix(Some(720))), ("Last fix, 12 min ago".into(), true));
    assert!(
        note(Fix {
            stale: true,
            ..fix(Some(20))
        })
        .1
    );
    assert_eq!(note(fix(None)), ("Typed on the station".into(), false));
}

#[test]
fn a_rocket_in_flight_does_not_move_the_pin_and_gives_no_altitude() {
    let mut rocket = fix(Some(0));
    let pin = Button::new("Rocket", Source::Rocket, Some(rocket.clone()))
        .press(NOW)
        .unwrap();
    rocket.latitude += 0.05;
    let place = serde_json::to_value(pin.stored()).unwrap();
    let expected = json!({"latitude": 41.1235, "longitude": -100.7654, "name": "Rocket", "source": "rocket",
        "accuracy_m": 8.0, "time": THEN, "fetched": NOW});
    assert_eq!(place, expected);
}

#[test]
fn my_location_is_kept_only_roughly_and_without_a_name() {
    let hidden = |pin: &Pin, what: &str| {
        let place = serde_json::to_value(pin.stored()).unwrap();
        assert_eq!(
            (&place["latitude"], &place["longitude"]),
            (&json!(41.1), &json!(-100.8)),
            "{what}"
        );
        assert_eq!(place["source"], "device", "{what}");
        assert!(
            place.get("name").is_none() && place.get("accuracy_m").is_none(),
            "{what}"
        );
    };
    let mut pin = Button::new("My location", Source::Device, Some(fix(Some(0))))
        .press(NOW)
        .unwrap();
    hidden(&pin, "pressed");
    pin.drag(41.1236, -100.7655, NOW);
    hidden(&pin, "dragged a little");
    pin.drag(41.1237, -100.7656, NOW);
    hidden(&pin, "dragged twice");
    assert_eq!(pin.weather(), (41.12, -100.77));
    assert_eq!(pin.altitude_m(893.4), 890.0);
}

#[test]
fn another_choice_ends_the_privacy_of_the_pin() {
    let pin = Pin::chosen(41.5, -100.25, Some("Field".into()), Source::SavedSite, NOW);
    assert_eq!(pin.stored().name.as_deref(), Some("Field"));
    assert_eq!(pin.altitude_m(893.4), 893.4);
}

#[test]
fn a_rough_position_is_marked() {
    let press = |m| {
        Button::new(
            "My location",
            Source::Device,
            Some(Fix {
                accuracy_m: m,
                ..fix(Some(0))
            }),
        )
        .press(NOW)
        .unwrap()
    };
    assert!(press(Some(3000.0)).rough());
    assert!(!press(Some(8.0)).rough() && !press(None).rough());
}

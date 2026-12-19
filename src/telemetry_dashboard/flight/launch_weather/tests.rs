use super::*;
use serde_json::json;

const METRIC: FieldUnits = FieldUnits { metric: true };
const IMPERIAL: FieldUnits = FieldUnits { metric: false };

/// An invented view in the station's shape (backend `launch_weather.rs`):
/// an archive day at the FC launch site with a typed wind.
fn sample(status: &str, can_edit: bool) -> serde_json::Value {
    json!({
        "plan": {"time": "2026-08-15T10:00:00-05:00", "time_zone": "America/Chicago",
            "site": {"saved": "launch_site"},
            "overrides": {"temperature_c": null, "pressure_psia": null, "wind_m_s": 6.5, "wind_from_deg": null, "relative_humidity_pct": null}},
        "revision": 3, "updated_at_ms": 1_787_000_000_000_i64, "updated_by": "ui-test",
        "weather": {
            "plan": {"time": "2026-08-15T10:00:00-05:00", "time_zone": "America/Chicago",
                "site": {"saved": "launch_site"},
                "overrides": {"temperature_c": null, "pressure_psia": null, "wind_m_s": 6.5, "wind_from_deg": null, "relative_humidity_pct": null}},
            "launch_time_ms": 1_786_806_000_000_i64, "hour_utc": "2026-08-15T15:00",
            "place": {"latitude": 31.758, "longitude": -102.046, "name": "FC launch site", "source": "launch_site", "time": "2026-08-15T15:00:00Z"},
            "altitude_m": {"value": 890.0, "source": "launch_site", "time": "2026-08-15T15:00:00Z"},
            "endpoint": "archive", "service": "Open-Meteo.com", "model": "Open-Meteo historical weather (reanalysis)",
            "valid_time": "2026-08-15T15:00:00Z", "model_run_ms": null,
            "fetched_ms": 1_797_000_000_000_i64, "checked_ms": 1_797_000_000_000_i64,
            "status": status,
            "note": if status == "cached" { serde_json::Value::Null } else { json!("No forecast exists that far ahead yet: the standard atmosphere and the typed values are flown.") },
            "request": "https://archive-api.open-meteo.com/v1/archive?latitude=31.76&longitude=-102.05&elevation=890",
            "conditions": {
                "pressure_psia": {"value": 13.21, "source": "weather_service", "time": "2026-08-15T15:00:00Z"},
                "temperature_c": {"value": 29.4, "source": "weather_service", "time": "2026-08-15T15:00:00Z"},
                "wind_m_s": {"value": 6.5, "source": "typed", "time": "2026-08-15T15:00:00Z"},
                "wind_from_deg": {"value": 165.0, "source": "weather_service", "time": "2026-08-15T15:00:00Z"},
                "relative_humidity_pct": {"value": 41.0, "source": "weather_service", "time": "2026-08-15T15:00:00Z"}
            },
            "wind_profile": [{"height_agl_m": 100.0, "speed_m_s": 8.1, "from_deg": 170.0}],
            "wind_profile_note": "Archive: the 100 m wind only; above it the wind is extrapolated.",
            "advisory": "Advisory: predictions only."
        },
        "label": "launch weather: Open-Meteo archive for 2026-08-15T15:00 UTC, fetched 2 min ago",
        "age_s": 120,
        "places": {"now_ms": 0,
            "launch_site": {"label": "FC launch site", "latitude": 31.758, "longitude": -102.046, "altitude_m": 890.0, "configured": true},
            "pad": null,
            "ground_station": {"label": "Ground station", "latitude": 31.7601, "longitude": -102.0442, "altitude_m": null, "altitude_reference": "ellipsoid", "reported_altitude_m": 862.0, "accuracy_m": 4.0, "age_ms": 1200, "time_ms": 0, "stale": false, "manual": false, "source": "gps"},
            "rocket": null},
        "saved_sites": ["launch_site", "pad", "ground_station", "rocket"],
        "provider_enabled": true,
        "rules": {"service": "Open-Meteo.com", "archive_after_days": 90, "forecast_days_ahead": 16, "forecast_cache_s": 1800,
            "sent": "Only the position rounded to 0.01°, the altitude and the hour (or day) are sent."},
        "limits": {"temperature_c": [-60.0, 60.0], "pressure_psia": [5.0, 16.0], "wind_m_s": [0.0, 60.0],
            "wind_from_deg": [0.0, 360.0], "relative_humidity_pct": [0.0, 100.0], "altitude_m": [-500.0, 9000.0]},
        "advisory": "Advisory: predictions only. It never feeds Launch, ABORT, deployment, valves or any command.",
        "can_edit": can_edit, "edit_permission": "simulator_settings", "now_ms": 1_797_000_120_000_i64
    })
}

fn view(status: &str, can_edit: bool) -> View {
    serde_json::from_value(sample(status, can_edit)).unwrap()
}

fn chicago(_: &str, _: &str) -> Option<i32> {
    Some(-360)
}

#[test]
fn a_plan_round_trips_through_the_draft_in_either_unit() {
    let v = view("cached", true);
    let plan = v.plan.clone().unwrap();
    for units in [METRIC, IMPERIAL] {
        let d = Draft::from_plan(Some(&plan), units);
        assert_eq!((d.date.as_str(), d.clock.as_str()), ("2026-08-15", "10:00"));
        assert_eq!(d.kept_offset, Some(-300), "the plan's own offset is kept");
        let back = d.build(units, &v.limits, chicago, None).unwrap();
        assert_eq!(back.time, "2026-08-15T10:00:00-05:00");
        assert_eq!(back.time_zone.as_deref(), Some("America/Chicago"));
        assert_eq!(back.site, plan.site);
        let wind = back.overrides.wind_m_s.unwrap();
        assert!((wind - 6.5).abs() < 0.05, "{wind}");
        assert_eq!(
            back.overrides.temperature_c, None,
            "empty stays the service's"
        );
    }
    let d = Draft::from_plan(Some(&plan), IMPERIAL);
    assert_eq!(d.wind, "14.5", "m/s shown as mph");
}

#[test]
fn a_new_date_takes_the_devices_offset_for_that_date() {
    let v = view("cached", true);
    let mut d = Draft::from_plan(v.plan.as_ref(), METRIC);
    d.date = "2027-01-16".into();
    d.clock = "09:30".into();
    d.kept_offset = None;
    d.kept_zone = None;
    let plan = d
        .build(METRIC, &v.limits, chicago, Some("America/Chicago".into()))
        .unwrap();
    assert_eq!(plan.time, "2027-01-16T09:30:00-06:00");
    assert_eq!(plan.time_zone.as_deref(), Some("America/Chicago"));
    let east = |_: &str, _: &str| Some(330);
    assert_eq!(
        d.build(METRIC, &v.limits, east, None).unwrap().time,
        "2027-01-16T09:30:00+05:30"
    );
    assert!(
        d.build(METRIC, &v.limits, |_: &str, _: &str| None, None)
            .unwrap_err()
            .contains("time zone")
    );
    // What is sent is what the station's contract asks for.
    let body = serde_json::to_value(Update {
        expected_revision: 3,
        plan: Some(plan),
    })
    .unwrap();
    assert_eq!(body["plan"]["site"], json!({"saved": "launch_site"}));
    assert!(body["plan"]["overrides"]["temperature_c"].is_null());
    assert_eq!(
        serde_json::to_value(Update {
            expected_revision: 3,
            plan: None
        })
        .unwrap(),
        json!({"expected_revision": 3, "plan": null})
    );
}

#[test]
fn typed_fields_are_checked_against_the_stations_limits() {
    let v = view("cached", true);
    let mut d = Draft::from_plan(None, IMPERIAL);
    assert_eq!(
        d.build(IMPERIAL, &v.limits, chicago, None).unwrap_err(),
        "Enter the launch date and time."
    );
    d.date = "2027-01-16".into();
    d.clock = "09:30".into();
    d.temperature = "150".into();
    assert_eq!(
        d.build(IMPERIAL, &v.limits, chicago, None).unwrap_err(),
        "Temperature must be -76–140 °F."
    );
    d.temperature = "68".into();
    d.pressure_psia = "twelve".into();
    assert!(
        d.build(IMPERIAL, &v.limits, chicago, None)
            .unwrap_err()
            .contains("is not a number")
    );
    d.pressure_psia = "13.2".into();
    d.place = TYPED.into();
    d.latitude = "31.758".into();
    d.longitude = "-102.046".into();
    assert!(
        d.build(IMPERIAL, &v.limits, chicago, None)
            .unwrap_err()
            .contains("altitude")
    );
    d.altitude = "2920".into();
    let plan = d.build(IMPERIAL, &v.limits, chicago, None).unwrap();
    let Site::Typed { altitude_m, .. } = plan.site else {
        panic!("typed coordinates")
    };
    assert!((altitude_m - 890.0).abs() < 1.0, "{altitude_m}");
    assert!((plan.overrides.temperature_c.unwrap() - 20.0).abs() < 1e-9);
}

#[test]
fn saved_places_without_a_position_or_altitude_are_disabled_with_the_reason() {
    let v = view("cached", true);
    let options = place_options(&v);
    let labels: Vec<(&str, &str, bool)> = options
        .iter()
        .map(|(k, l, d)| (k.as_str(), l.as_str(), *d))
        .collect();
    assert_eq!(
        labels,
        vec![
            ("launch_site", "FC launch site", false),
            ("pad", "Pad (not saved)", true),
            ("ground_station", "Ground station (no altitude)", true),
            ("rocket", "Rocket (latest GPS fix) (no position)", true),
            ("typed", "Typed coordinates", false),
        ]
    );
}

#[test]
fn words_for_sources_statuses_times_and_refusals() {
    assert_eq!(source_label("typed"), "typed");
    assert_eq!(source_label("weather_service"), "weather service");
    assert_eq!(source_label("standard_atmosphere"), "standard atmosphere");
    assert_eq!(status_label("out_of_range").0, "too far ahead");
    assert!(note_warns("offline") && note_warns("pending") && !note_warns("fetched"));
    assert_eq!(
        utc_hour_text("2027-01-16T15:00:00Z"),
        "2027-01-16 15:00 UTC"
    );
    assert_eq!(utc_hour_text("2027-01-16T15:00"), "2027-01-16 15:00 UTC");
    assert_eq!(offset_text(-360), "UTC-06:00");
    assert_eq!(offset_text(330), "UTC+05:30");
    assert_eq!(
        launch_time_text(&view("cached", true).plan.unwrap()),
        "2026-08-15 10:00 America/Chicago (UTC-05:00)"
    );
    assert_eq!(
        permission_words("simulator_settings"),
        "the simulator settings permission"
    );
    let conflict = json!({"error": "The launch plan changed since you loaded it; reload and try again.", "current": sample("cached", true)}).to_string();
    assert_eq!(
        refusal_text(409, &conflict),
        "The launch plan changed since you loaded it; reload and try again."
    );
    assert_eq!(refusal_text(403, ""), "HTTP 403");
}

fn render(v: View) -> String {
    let mut dom = VirtualDom::new_with_props(
        |v: View| {
            rsx! { LaunchWeatherCard { theme: super::super::layout::ThemeConfig::default(), initial: Some(v) } }
        },
        v,
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn the_card_shows_sources_notes_and_inputs_only_to_editors() {
    let editor = render(view("cached", true));
    assert!(editor.contains("data-launch-weather-save"), "{editor}");
    assert!(editor.contains("Clear plan"));
    assert!(editor.contains(">typed<"), "the typed wind shows as typed");
    assert!(editor.contains(">weather service<"));
    assert!(
        !editor.contains("data-launch-weather-note"),
        "no note when cached"
    );
    assert!(editor.contains("Open-Meteo historical weather (reanalysis)"));
    assert!(editor.contains("launch weather: Open-Meteo archive for 2026-08-15T15:00 UTC"));
    assert!(editor.contains("Wind by height above ground"));
    assert_eq!(
        editor
            .matches("Advisory: predictions only. It never")
            .count(),
        1,
        "the advisory once"
    );

    let viewer = render(view("out_of_range", false));
    assert!(!viewer.contains("<input"), "no inputs for a viewer");
    assert!(!viewer.contains("<button type=\"button\" class=\"gs-btn"));
    assert!(viewer.contains("needs the simulator settings permission"));
    assert!(viewer.contains("data-launch-weather-note"));
    assert!(viewer.contains("No forecast exists that far ahead yet"));

    let mut empty = view("cached", true);
    empty.plan = None;
    empty.weather = None;
    let empty = render(empty);
    assert!(empty.contains("data-launch-weather-empty"));
    assert!(!empty.contains("Clear plan"), "nothing to clear");
}

/// The station's own answers (backend contract fixtures) decode with the
/// card's types and carry what the card shows.
#[test]
fn decodes_the_backend_fixtures() {
    use crate::backend_contract::decode;
    let empty: View = decode("launch-weather/view-empty");
    assert!(empty.plan.is_none() && empty.weather.is_none());
    assert!(!empty.can_edit, "the fixture's viewer");
    assert_eq!(empty.edit_permission, "simulator_settings");
    assert_eq!(empty.saved_sites.len(), 4);
    assert_eq!(place_options(&empty).len(), 5);

    let archive: View = decode("launch-weather/view-archive-typed");
    let w = archive.weather.as_ref().unwrap();
    assert_eq!(w.status, "cached");
    assert_eq!(w.endpoint.as_deref(), Some("archive"));
    assert!(w.note.is_none());
    assert_eq!(w.conditions.wind_m_s.as_ref().unwrap().source, "typed");
    assert_eq!(
        w.conditions.temperature_c.as_ref().unwrap().source,
        "weather_service"
    );
    assert!(!w.wind_profile.is_empty() && !w.wind_profile_note.is_empty());
    let plan = archive.plan.clone().unwrap();
    assert!(matches!(plan.site, Site::Typed { .. }));
    // The draft gives back the plan the station holds.
    let d = Draft::from_plan(Some(&plan), METRIC);
    let back = d.build(METRIC, &archive.limits, chicago, None).unwrap();
    assert_eq!(back, plan);
    assert!(archive.limits.contains_key("altitude_m"));

    let ahead: View = decode("launch-weather/view-out-of-range");
    let w = ahead.weather.as_ref().unwrap();
    assert_eq!(w.status, "out_of_range");
    assert!(note_warns(&w.status) && w.note.is_some());
    assert!(w.wind_profile.is_empty());
    assert_eq!(
        w.conditions.pressure_psia.as_ref().unwrap().source,
        "standard_atmosphere"
    );

    let places: PlacesView = decode("launch-weather/places");
    assert!(places.now_ms > 0);
    assert!(places.places.launch_site.is_some() && places.places.rocket.is_some());
}

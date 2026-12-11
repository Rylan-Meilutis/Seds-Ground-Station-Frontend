// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Invented weather reports for one hour at two elevations.
//! At sea level the pressure is the same in both, so a mix-up cannot pass.

use gs_sim_core::site::*;

const HOUR: &str = "2026-12-10T07:00";
const FETCHED: &str = "2026-12-10T07:04:00Z";
const LOW: &str = r#"{"elevation": 182, "hourly_units": {"surface_pressure": "hPa", "pressure_msl": "hPa", "temperature_2m": "°C", "wind_speed_10m": "m/s", "wind_direction_10m": "°"}, "hourly": {"time": ["2026-12-10T07:00"], "surface_pressure": [1017.61], "pressure_msl": [1040.0], "temperature_2m": [12.0], "wind_speed_10m": [3.0], "wind_direction_10m": [40]}}"#;
const HIGH: &str = r#"{"elevation": 890, "hourly_units": {"surface_pressure": "hPa", "pressure_msl": "hPa", "temperature_2m": "°C", "wind_speed_10m": "m/s", "wind_direction_10m": "°"}, "hourly": {"time": ["2026-12-10T07:00"], "surface_pressure": [935.81], "pressure_msl": [1040.0], "temperature_2m": [12.0], "wind_speed_10m": [3.0], "wind_direction_10m": [40]}}"#;

const LOW_PSIA: f64 = 14.759;
const HIGH_PSIA: f64 = 13.573;

fn pressure(body: &str, altitude_m: f64) -> f64 {
    read_weather(body, altitude_m, HOUR, FETCHED)
        .unwrap()
        .pressure_psia
        .unwrap()
        .value
}

/// The answer without one of its fields.
fn without(body: &str, field: &str) -> String {
    let mut answer: serde_json::Value = serde_json::from_str(body).unwrap();
    answer["hourly"]
        .as_object_mut()
        .unwrap()
        .remove(field)
        .unwrap();
    answer.to_string()
}

#[test]
fn the_pressure_is_the_one_at_the_site() {
    let (low, high) = (pressure(LOW, 182.0), pressure(HIGH, 890.0));
    assert!((low - LOW_PSIA).abs() < 0.002, "{low}");
    assert!((high - HIGH_PSIA).abs() < 0.002, "{high}");
    assert!((low - high) * HPA_PER_PSI > 80.0);
}

#[test]
fn sea_level_pressure_alone_is_converted() {
    for (body, altitude, psia) in [(LOW, 182.0, LOW_PSIA), (HIGH, 890.0, HIGH_PSIA)] {
        let converted = pressure(&without(body, "surface_pressure"), altitude);
        assert!(
            (converted - psia).abs() < 0.002,
            "{altitude} m: {converted}"
        );
    }
}

#[test]
fn sea_level_pressure_without_a_temperature_is_not_used() {
    let body = without(&without(HIGH, "surface_pressure"), "temperature_2m");
    assert!(read_weather(&body, 890.0, HOUR, FETCHED).is_err());
}

#[test]
fn an_answer_for_another_altitude_or_hour_is_refused() {
    assert!(read_weather(LOW, 890.0, HOUR, FETCHED).is_err());
    assert!(read_weather(LOW, 182.0, "2026-12-10T08:00", FETCHED).is_err());
}

#[test]
fn standard_atmosphere_for_both_altitudes() {
    for (altitude, psia) in [(0.0, 14.696), (182.0, 14.382), (890.0, 13.210)] {
        let estimate = standard(altitude, FETCHED);
        let pressure = estimate.pressure_psia.unwrap();
        assert!(
            (pressure.value - psia).abs() < 0.001,
            "{altitude} m: {}",
            pressure.value
        );
        assert_eq!(pressure.source, Source::StandardAtmosphere);
        assert!(estimate.wind_m_s.is_none());
    }
}

#[test]
fn what_was_typed_stays() {
    let mut form = read_weather(LOW, 182.0, HOUR, FETCHED).unwrap();
    let typed = Value {
        value: 13.25,
        source: Source::Typed,
        from: None,
        time: FETCHED.into(),
        fetched: None,
    };
    form.pressure_psia = Some(typed.clone());
    form.update(read_weather(HIGH, 890.0, HOUR, FETCHED).unwrap());
    assert_eq!(form.pressure_psia, Some(typed));
    form.update(standard(890.0, FETCHED));
    assert_eq!(
        form.temperature_c.unwrap().source,
        Source::StandardAtmosphere
    );
    assert!(
        form.wind_m_s.is_none(),
        "wind of another place must not stay"
    );
}

#[test]
fn requests_hold_altitude_hour_and_a_rounded_position() {
    for archive in [false, true] {
        let url = weather_url(41.123456, -100.765432, 890.0, HOUR, archive);
        assert!(
            url.contains("latitude=41.12&longitude=-100.77&elevation=890&"),
            "{url}"
        );
        assert!(url.contains("2026-12-10"), "{url}");
    }
}

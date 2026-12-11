// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Place and weather of a run. The pressure is always the one AT the site.
//!
//! Weather services mostly show pressure reduced to sea level. Used as an input it
//! would put every site at sea level, so it is converted or not used at all.

use serde::{Deserialize, Serialize};

pub const HPA_PER_PSI: f64 = 68.947_57;
const SEA_LEVEL_HPA: f64 = 1013.25;
/// Cooling with height in K/m, and the exponent that belongs to it.
const LAPSE: f64 = 0.0065;
const EXPONENT: f64 = 5.255_88;
const SERVICE: &str = "Open-Meteo.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Typed,
    Map,
    Device,
    SavedSite,
    GroundStation,
    Rocket,
    LaunchSite,
    OtherStation,
    /// Measured by the station, for values other than the place.
    Station,
    ElevationService,
    WeatherService,
    StandardAtmosphere,
}

/// A value with where it comes from. `time` is what it is for, `fetched` when it was fetched (UTC, 2026-12-10T07:00:00Z).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub value: f64,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub time: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuracy_m: Option<f64>,
    pub time: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched: Option<String>,
}

/// The block `conditions` of `job.submit` and `runs.get`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conditions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub altitude_m: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure_psia: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_c: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind_m_s: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind_from_deg: Option<Value>,
}

impl Conditions {
    /// Takes over new weather. What a person typed stays.
    pub fn update(&mut self, new: Conditions) {
        for (old, new) in [
            (&mut self.pressure_psia, new.pressure_psia),
            (&mut self.temperature_c, new.temperature_c),
            (&mut self.wind_m_s, new.wind_m_s),
            (&mut self.wind_from_deg, new.wind_from_deg),
        ] {
            if old.as_ref().is_none_or(|v| v.source != Source::Typed) {
                // Also when there is no new value: the old one was for another place or hour.
                *old = new;
            }
        }
    }
}

/// Pressure at the site from pressure reduced to sea level, with the air temperature at the site.
pub fn from_sea_level_hpa(sea_level_hpa: f64, altitude_m: f64, air_c: f64) -> f64 {
    let drop = LAPSE * altitude_m;
    sea_level_hpa * (1.0 - drop / (air_c + 273.15 + drop)).powf(EXPONENT)
}

/// Without weather: standard atmosphere, an estimate. It has no wind.
pub fn standard(altitude_m: f64, hour: &str) -> Conditions {
    let value = |value| {
        Some(Value {
            value,
            source: Source::StandardAtmosphere,
            from: None,
            time: hour.into(),
            fetched: None,
        })
    };
    Conditions {
        pressure_psia: value(
            from_sea_level_hpa(SEA_LEVEL_HPA, altitude_m, 15.0 - LAPSE * altitude_m) / HPA_PER_PSI,
        ),
        temperature_c: value(15.0 - LAPSE * altitude_m),
        ..Conditions::default()
    }
}

/// The weather request for one hour (UTC, 2026-12-10T07:00). It holds the position rounded to about 1 km,
/// the altitude and the hour, nothing else. The altitude is always sent: it decides the pressure.
/// `archive`: for days more than about 90 days ago.
pub fn weather_url(
    latitude: f64,
    longitude: f64,
    altitude_m: f64,
    hour: &str,
    archive: bool,
) -> String {
    const FIELDS: &str =
        "temperature_2m,surface_pressure,pressure_msl,wind_speed_10m,wind_direction_10m";
    let base = if archive {
        "https://archive-api.open-meteo.com/v1/archive"
    } else {
        "https://api.open-meteo.com/v1/forecast"
    };
    let when = if archive {
        let day = hour.split('T').next().unwrap_or(hour);
        format!("start_date={day}&end_date={day}")
    } else {
        format!("start_hour={hour}&end_hour={hour}")
    };
    format!(
        "{base}?latitude={latitude:.2}&longitude={longitude:.2}&elevation={altitude_m:.0}&hourly={FIELDS}&wind_speed_unit=ms&timezone=GMT&{when}"
    )
}

/// Reads the answer to [`weather_url`]. The error is a text for the user.
pub fn read_weather(
    body: &str,
    altitude_m: f64,
    hour: &str,
    fetched: &str,
) -> Result<Conditions, String> {
    let answer: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "The weather service sent an unreadable answer.".to_string())?;
    if let Some(reason) = answer["reason"].as_str() {
        return Err(format!("The weather service refused the request: {reason}"));
    }
    let same_altitude = answer["elevation"]
        .as_f64()
        .is_some_and(|m| (m - altitude_m).abs() <= 1.0);
    if !same_altitude {
        return Err("The weather service answered for another altitude.".into());
    }
    let hourly = &answer["hourly"];
    let at = hourly["time"]
        .as_array()
        .and_then(|times| times.iter().position(|t| t.as_str() == Some(hour)))
        .ok_or("The weather service has no values for this hour.")?;
    let get = |name: &str, unit: &str| {
        (answer["hourly_units"][name].as_str() == Some(unit))
            .then(|| hourly[name][at].as_f64())
            .flatten()
    };
    let air = get("temperature_2m", "°C");
    let pressure = get("surface_pressure", "hPa")
        .or_else(|| {
            Some(from_sea_level_hpa(
                get("pressure_msl", "hPa")?,
                altitude_m,
                air?,
            ))
        })
        .ok_or("The weather service has no pressure for this hour.")?;
    let value = |value: Option<f64>| {
        value.map(|value| Value {
            value,
            source: Source::WeatherService,
            from: Some(SERVICE.into()),
            time: format!("{hour}:00Z"),
            fetched: Some(fetched.into()),
        })
    };
    Ok(Conditions {
        pressure_psia: value(Some(pressure / HPA_PER_PSI)),
        temperature_c: value(air),
        wind_m_s: value(get("wind_speed_10m", "m/s")),
        wind_from_deg: value(get("wind_direction_10m", "°")),
        ..Conditions::default()
    })
}

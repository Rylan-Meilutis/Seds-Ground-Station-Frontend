//! Launch weather as the station serves it (`GET /api/launch_weather`) and
//! the editor's draft of a plan (`PUT /api/launch_weather`). Every value,
//! source, status and note is the station's; the app converts units for
//! display and turns the typed fields into the plan JSON.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) const PATH: &str = "/api/launch_weather";

/// The four saved places the station knows, in its order, when an older
/// view leaves `saved_sites` out.
const SAVED_SITES: [&str; 4] = ["launch_site", "pad", "ground_station", "rocket"];
/// The place select's value for typed coordinates.
pub(crate) const TYPED: &str = "typed";

// ------------------------------------------------------------------ wire

/// Where the plan's weather is asked for: a saved place or typed coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Site {
    Saved {
        saved: String,
    },
    Typed {
        latitude: f64,
        longitude: f64,
        altitude_m: f64,
    },
}

/// Typed values; each one set wins over the fetched value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Overrides {
    pub temperature_c: Option<f64>,
    pub pressure_psia: Option<f64>,
    pub wind_m_s: Option<f64>,
    pub wind_from_deg: Option<f64>,
    pub relative_humidity_pct: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Plan {
    /// RFC 3339 with its offset: `2027-01-16T09:30:00-06:00`.
    pub time: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    pub site: Site,
    #[serde(default)]
    pub overrides: Overrides,
}

/// `PUT /api/launch_weather`: `plan` null clears it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Update {
    pub expected_revision: u64,
    pub plan: Option<Plan>,
}

/// One value with where it came from.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct Sourced {
    pub value: f64,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Conditions {
    pub pressure_psia: Option<Sourced>,
    pub temperature_c: Option<Sourced>,
    pub wind_m_s: Option<Sourced>,
    pub wind_from_deg: Option<Sourced>,
    pub relative_humidity_pct: Option<Sourced>,
    pub wind_gust_m_s: Option<Sourced>,
}

/// One level of the wind profile above the site.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct Level {
    pub height_agl_m: f64,
    pub speed_m_s: f64,
    pub from_deg: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct ResultPlace {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub name: Option<String>,
}

/// The station's result for the plan.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct Weather {
    pub plan: Plan,
    pub hour_utc: String,
    pub place: ResultPlace,
    pub altitude_m: Sourced,
    pub endpoint: Option<String>,
    pub service: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub valid_time: Option<String>,
    #[serde(default)]
    pub fetched_ms: Option<i64>,
    pub status: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub conditions: Conditions,
    #[serde(default)]
    pub wind_profile: Vec<Level>,
    #[serde(default)]
    pub wind_profile_note: String,
}

/// A saved place (`places.*`): null when the station has none.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct SavedPlace {
    #[serde(default)]
    pub label: String,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub altitude_m: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Places {
    pub launch_site: Option<SavedPlace>,
    pub pad: Option<SavedPlace>,
    pub ground_station: Option<SavedPlace>,
    pub rocket: Option<SavedPlace>,
}

impl Places {
    pub(crate) fn get(&self, key: &str) -> Option<&SavedPlace> {
        match key {
            "launch_site" => self.launch_site.as_ref(),
            "pad" => self.pad.as_ref(),
            "ground_station" => self.ground_station.as_ref(),
            "rocket" => self.rocket.as_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Rules {
    pub service: String,
    pub archive_after_days: i64,
    pub forecast_days_ahead: i64,
    pub sent: String,
}

/// `GET /api/launch_weather`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct View {
    pub plan: Option<Plan>,
    pub revision: u64,
    pub updated_at_ms: Option<i64>,
    pub updated_by: Option<String>,
    pub weather: Option<Weather>,
    pub label: Option<String>,
    pub age_s: Option<i64>,
    pub places: Places,
    pub saved_sites: Vec<String>,
    pub provider_enabled: bool,
    pub rules: Rules,
    /// `[min, max]` of each typed value and of `altitude_m` (metric).
    pub limits: BTreeMap<String, [f64; 2]>,
    pub advisory: String,
    pub can_edit: bool,
    pub edit_permission: String,
    pub now_ms: i64,
}

/// `GET /api/launch_weather/places` (the same block as `View::places`).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct PlacesView {
    pub now_ms: i64,
    #[serde(flatten)]
    pub places: Places,
}

// ------------------------------------------------------------------ units

/// Units of the typed fields: the user's metric/imperial setting for
/// temperature, wind and altitude; psia, degrees and percent as they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldUnits {
    pub metric: bool,
}

impl FieldUnits {
    pub(crate) fn temperature(self) -> &'static str {
        if self.metric { "°C" } else { "°F" }
    }
    pub(crate) fn wind(self) -> &'static str {
        if self.metric { "m/s" } else { "mph" }
    }
    pub(crate) fn altitude(self) -> &'static str {
        if self.metric { "m" } else { "ft" }
    }
    fn temperature_in(self, c: f64) -> f64 {
        if self.metric { c } else { c * 9.0 / 5.0 + 32.0 }
    }
    fn temperature_out(self, shown: f64) -> f64 {
        if self.metric {
            shown
        } else {
            (shown - 32.0) * 5.0 / 9.0
        }
    }
    fn wind_in(self, mps: f64) -> f64 {
        if self.metric { mps } else { mps * 2.236_936 }
    }
    fn wind_out(self, shown: f64) -> f64 {
        if self.metric {
            shown
        } else {
            shown / 2.236_936
        }
    }
    fn altitude_in(self, m: f64) -> f64 {
        if self.metric { m } else { m / 0.3048 }
    }
    fn altitude_out(self, shown: f64) -> f64 {
        if self.metric { shown } else { shown * 0.3048 }
    }
}

fn number_text(x: f64, digits: usize) -> String {
    let t = format!("{x:.digits$}");
    if t.contains('.') {
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        t
    }
}

fn opt_text(x: Option<f64>, digits: usize) -> String {
    x.filter(|v| v.is_finite())
        .map(|v| number_text(v, digits))
        .unwrap_or_default()
}

// ------------------------------------------------------------------ time

/// `2027-01-16T09:30:00-06:00` → (`2027-01-16`, `09:30`, offset minutes).
pub(crate) fn split_time(text: &str) -> Option<(String, String, i32)> {
    let t =
        time::OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).ok()?;
    let date = t
        .date()
        .format(time::macros::format_description!("[year]-[month]-[day]"))
        .ok()?;
    let clock = t
        .time()
        .format(time::macros::format_description!("[hour]:[minute]"))
        .ok()?;
    Some((date, clock, i32::from(t.offset().whole_minutes())))
}

/// `UTC-06:00`.
pub(crate) fn offset_text(minutes: i32) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let m = minutes.unsigned_abs();
    format!("UTC{sign}{:02}:{:02}", m / 60, m % 60)
}

fn parse_date(text: &str) -> Option<time::Date> {
    time::Date::parse(
        text.trim(),
        time::macros::format_description!("[year]-[month]-[day]"),
    )
    .ok()
}

fn parse_clock(text: &str) -> Option<time::Time> {
    let t = text.trim();
    // A time input may add ":00" seconds.
    let t = if t.len() == 8 {
        t.strip_suffix(":00").unwrap_or(t)
    } else {
        t
    };
    time::Time::parse(t, time::macros::format_description!("[hour]:[minute]")).ok()
}

/// The device's UTC offset (minutes east) for a local date and time, with
/// its daylight-saving rule.
pub(crate) fn device_offset_minutes(date: &str, clock: &str) -> Option<i32> {
    let (d, t) = (parse_date(date)?, parse_clock(clock)?);
    #[cfg(target_arch = "wasm32")]
    {
        let js = js_sys::Date::new_with_year_month_day_hr_min(
            u32::try_from(d.year()).ok()?,
            i32::from(u8::from(d.month())) - 1,
            i32::from(d.day()),
            i32::from(t.hour()),
            i32::from(t.minute()),
        );
        let west = js.get_timezone_offset();
        if !west.is_finite() {
            return None;
        }
        Some(-(west as i32))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use chrono::{Local, TimeZone};
        Local
            .with_ymd_and_hms(
                d.year(),
                u32::from(u8::from(d.month())),
                u32::from(d.day()),
                u32::from(t.hour()),
                u32::from(t.minute()),
                0,
            )
            .earliest()
            .map(|local| local.offset().local_minus_utc() / 60)
    }
}

/// The device's IANA time zone name, when it can tell.
pub(crate) fn device_time_zone() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::eval(
            "(function(){try{return Intl.DateTimeFormat().resolvedOptions().timeZone||''}catch(e){return ''}})()",
        )
        .ok()?
        .as_string()
        .filter(|z| !z.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("TZ")
            .ok()
            .filter(|z| z.contains('/'))
            .or_else(|| {
                let link = std::fs::read_link("/etc/localtime").ok()?;
                let text = link.to_string_lossy().into_owned();
                text.split_once("zoneinfo/").map(|(_, z)| z.to_string())
            })
    }
}

/// `2027-01-16 09:30 America/Chicago (UTC-06:00)`; the text as sent when it
/// does not parse.
pub(crate) fn launch_time_text(plan: &Plan) -> String {
    match split_time(&plan.time) {
        Some((date, clock, offset)) => match &plan.time_zone {
            Some(zone) => format!("{date} {clock} {zone} ({})", offset_text(offset)),
            None => format!("{date} {clock} ({})", offset_text(offset)),
        },
        None => plan.time.clone(),
    }
}

/// `2027-01-16T15:00:00Z` or `2027-01-16T15:00` → `2027-01-16 15:00 UTC`.
pub(crate) fn utc_hour_text(text: &str) -> String {
    let t = text.trim_end_matches('Z');
    let t = t.strip_suffix(":00").filter(|s| s.len() == 16).unwrap_or(t);
    format!("{} UTC", t.replacen('T', " ", 1))
}

/// A station time (ms) as `2027-01-13 15:02 UTC`.
pub(crate) fn utc_ms_text(ms: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000))
        .ok()
        .and_then(|t| {
            t.format(time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] UTC"
            ))
            .ok()
        })
        .unwrap_or_default()
}

// ------------------------------------------------------------------ words

/// A value's source in plain words for its badge.
pub(crate) fn source_label(source: &str) -> String {
    match source {
        "typed" => "typed".into(),
        "weather_service" => "weather service".into(),
        "standard_atmosphere" => "standard atmosphere".into(),
        "launch_site" => "FC launch site".into(),
        "saved_site" => "saved place".into(),
        "ground_station" => "ground station".into(),
        "rocket" => "rocket GPS".into(),
        "elevation_service" => "elevation service".into(),
        "other_station" => "other station".into(),
        other => other.replace('_', " "),
    }
}

/// The badge class of a source: typed values stand out, the standard
/// atmosphere is an estimate.
pub(crate) fn source_badge(source: &str) -> &'static str {
    match source {
        "typed" => "gs-badge gs-badge--info",
        "weather_service" => "gs-badge gs-badge--ok",
        "standard_atmosphere" => "gs-badge gs-badge--warn",
        _ => "gs-badge",
    }
}

/// The result's status in plain words, with its badge class.
pub(crate) fn status_label(status: &str) -> (&'static str, &'static str) {
    match status {
        "fetched" => ("fetched", "gs-badge gs-badge--ok"),
        "cached" => ("cached", "gs-badge gs-badge--ok"),
        "stale_cache" => ("older copy", "gs-badge gs-badge--warn"),
        "offline" => ("offline", "gs-badge gs-badge--warn"),
        "failed" => ("failed", "gs-badge gs-badge--danger"),
        "disabled" => ("weather off", "gs-badge gs-badge--warn"),
        "out_of_range" => ("too far ahead", "gs-badge gs-badge--warn"),
        "pending" => ("not fetched yet", "gs-badge"),
        _ => ("unknown", "gs-badge"),
    }
}

/// The station's `note` is shown as a warning for these statuses.
pub(crate) fn note_warns(status: &str) -> bool {
    matches!(
        status,
        "offline" | "failed" | "disabled" | "out_of_range" | "stale_cache" | "pending"
    )
}

fn fallback_label(key: &str) -> &'static str {
    match key {
        "launch_site" => "FC launch site",
        "pad" => "Pad",
        "ground_station" => "Ground station",
        "rocket" => "Rocket (latest GPS fix)",
        _ => "Saved place",
    }
}

/// A saved place's name: the station's label, else a plain name.
pub(crate) fn place_label(places: &Places, key: &str) -> String {
    places
        .get(key)
        .map(|p| p.label.clone())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| fallback_label(key).to_string())
}

/// The place select: the station's saved places (an unusable one disabled,
/// its label saying why), then typed coordinates.
pub(crate) fn place_options(view: &View) -> Vec<(String, String, bool)> {
    let keys: Vec<String> = if view.saved_sites.is_empty() {
        SAVED_SITES.iter().map(|k| k.to_string()).collect()
    } else {
        view.saved_sites.clone()
    };
    let mut options: Vec<(String, String, bool)> = keys
        .iter()
        .map(|key| {
            let label = place_label(&view.places, key);
            match view.places.get(key) {
                None if key == "pad" => (key.clone(), format!("{label} (not saved)"), true),
                None => (key.clone(), format!("{label} (no position)"), true),
                Some(p) if p.altitude_m.is_none() => {
                    (key.clone(), format!("{label} (no altitude)"), true)
                }
                Some(_) => (key.clone(), label, false),
            }
        })
        .collect();
    options.push((TYPED.into(), "Typed coordinates".into(), false));
    options
}

/// "simulator_settings" → "simulator settings".
pub(crate) fn permission_words(permission: &str) -> String {
    if permission.is_empty() {
        "the right".into()
    } else {
        format!("the {} permission", permission.replace('_', " "))
    }
}

// ------------------------------------------------------------------ draft

/// What the editor has typed, in the user's units.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    pub date: String,
    pub clock: String,
    /// The loaded plan's offset and zone, kept until the date or time is
    /// changed (then the device's offset for the new date is used).
    pub kept_offset: Option<i32>,
    pub kept_zone: Option<String>,
    pub place: String,
    pub latitude: String,
    pub longitude: String,
    pub altitude: String,
    pub temperature: String,
    pub pressure_psia: String,
    pub wind: String,
    pub wind_from: String,
    pub humidity: String,
}

impl Draft {
    pub(crate) fn from_plan(plan: Option<&Plan>, units: FieldUnits) -> Self {
        let Some(plan) = plan else {
            return Self {
                place: "launch_site".into(),
                ..Self::default()
            };
        };
        let mut d = Self::default();
        if let Some((date, clock, offset)) = split_time(&plan.time) {
            d.date = date;
            d.clock = clock;
            d.kept_offset = Some(offset);
            d.kept_zone = plan.time_zone.clone();
        }
        match &plan.site {
            Site::Saved { saved } => d.place = saved.clone(),
            Site::Typed {
                latitude,
                longitude,
                altitude_m,
            } => {
                d.place = TYPED.into();
                d.latitude = number_text(*latitude, 5);
                d.longitude = number_text(*longitude, 5);
                d.altitude = number_text(units.altitude_in(*altitude_m), 0);
            }
        }
        let o = &plan.overrides;
        d.temperature = opt_text(o.temperature_c.map(|c| units.temperature_in(c)), 1);
        d.pressure_psia = opt_text(o.pressure_psia, 2);
        d.wind = opt_text(o.wind_m_s.map(|w| units.wind_in(w)), 1);
        d.wind_from = opt_text(o.wind_from_deg, 0);
        d.humidity = opt_text(o.relative_humidity_pct, 0);
        d
    }

    /// The offset the plan's time will carry, and the zone name shown.
    pub(crate) fn offset(
        &self,
        device: impl Fn(&str, &str) -> Option<i32>,
        device_zone: Option<String>,
    ) -> Option<(i32, Option<String>)> {
        match self.kept_offset {
            Some(o) => Some((o, self.kept_zone.clone())),
            None => device(&self.date, &self.clock).map(|o| (o, device_zone)),
        }
    }

    /// The plan for `PUT`, checked against the station's `limits`.
    pub(crate) fn build(
        &self,
        units: FieldUnits,
        limits: &BTreeMap<String, [f64; 2]>,
        device: impl Fn(&str, &str) -> Option<i32>,
        device_zone: Option<String>,
    ) -> Result<Plan, String> {
        let (Some(date), Some(clock)) = (parse_date(&self.date), parse_clock(&self.clock)) else {
            return Err("Enter the launch date and time.".into());
        };
        let Some((offset, zone)) = self.offset(device, device_zone) else {
            return Err("This device cannot tell its time zone for that date.".into());
        };
        let m = offset.unsigned_abs();
        let time = format!(
            "{}T{:02}:{:02}:00{}{:02}:{:02}",
            date.format(time::macros::format_description!("[year]-[month]-[day]"))
                .unwrap_or_default(),
            clock.hour(),
            clock.minute(),
            if offset < 0 { '-' } else { '+' },
            m / 60,
            m % 60
        );
        let limit = |key: &str| limits.get(key).copied();
        let site = if self.place == TYPED {
            let latitude = field("Latitude", &self.latitude, |v| v, "°", Some([-90.0, 90.0]))?
                .ok_or("Enter the latitude.")?;
            let longitude = field(
                "Longitude",
                &self.longitude,
                |v| v,
                "°",
                Some([-180.0, 180.0]),
            )?
            .ok_or("Enter the longitude.")?;
            let altitude_m = shown_field(
                "Altitude",
                &self.altitude,
                |v| units.altitude_out(v),
                |v| units.altitude_in(v),
                units.altitude(),
                limit("altitude_m"),
            )?
            .ok_or("Enter the altitude above sea level: it decides the pressure.")?;
            Site::Typed {
                latitude,
                longitude,
                altitude_m,
            }
        } else {
            Site::Saved {
                saved: self.place.clone(),
            }
        };
        let overrides = Overrides {
            temperature_c: shown_field(
                "Temperature",
                &self.temperature,
                |v| units.temperature_out(v),
                |v| units.temperature_in(v),
                units.temperature(),
                limit("temperature_c"),
            )?,
            pressure_psia: field(
                "Site pressure",
                &self.pressure_psia,
                |v| v,
                "psia",
                limit("pressure_psia"),
            )?,
            wind_m_s: shown_field(
                "Wind speed",
                &self.wind,
                |v| units.wind_out(v),
                |v| units.wind_in(v),
                units.wind(),
                limit("wind_m_s"),
            )?,
            wind_from_deg: field(
                "Wind direction",
                &self.wind_from,
                |v| v,
                "°",
                limit("wind_from_deg"),
            )?,
            relative_humidity_pct: field(
                "Relative humidity",
                &self.humidity,
                |v| v,
                "%",
                limit("relative_humidity_pct"),
            )?,
        };
        Ok(Plan {
            time,
            time_zone: zone,
            site,
            overrides,
        })
    }
}

/// A typed number in the station's unit (no conversion for display).
fn field(
    label: &str,
    text: &str,
    to_station: impl Fn(f64) -> f64,
    unit: &str,
    limit: Option<[f64; 2]>,
) -> Result<Option<f64>, String> {
    shown_field(label, text, to_station, |v| v, unit, limit)
}

/// A typed number in the user's unit: converted to the station's unit and
/// checked against the station's limit (shown in the user's unit).
fn shown_field(
    label: &str,
    text: &str,
    to_station: impl Fn(f64) -> f64,
    to_shown: impl Fn(f64) -> f64,
    unit: &str,
    limit: Option<[f64; 2]>,
) -> Result<Option<f64>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let shown: f64 = t
        .parse()
        .map_err(|_| format!("{label}: “{t}” is not a number."))?;
    let value = to_station(shown);
    if !value.is_finite() {
        return Err(format!("{label}: “{t}” is not a number."));
    }
    if let Some([lo, hi]) = limit
        && (value < lo || value > hi)
    {
        let (a, b) = (to_shown(lo), to_shown(hi));
        let (a, b) = (a.min(b), a.max(b));
        return Err(format!(
            "{label} must be {}–{} {unit}.",
            number_text(a, 1),
            number_text(b, 1)
        ));
    }
    Ok(Some(value))
}

/// The station's refusal text from a failed write: its `error`, else the
/// start of the body.
pub(crate) fn refusal_text(status: u16, body: &str) -> String {
    let reason = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
        .unwrap_or_else(|| {
            let start: String = body.chars().take(200).collect();
            if start.trim().is_empty() {
                format!("HTTP {status}")
            } else {
                start
            }
        });
    reason.chars().filter(|c| !c.is_control()).collect()
}

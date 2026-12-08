//! Builds watch snapshots from phone state. `build` is pure so the exact
//! output is unit tested; the publisher gathers the inputs.
use super::geodesy;
use super::protocol::*;
use super::registry::{self, Quantity, Source};
use super::settings::WatchSettings;
use serde::Deserialize;
use std::collections::BTreeMap;

/// One fix from `GET /api/antenna/status`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct StationFix {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub altitude_m: Option<f64>,
    #[serde(default)]
    pub age_ms: u64,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct AntennaStatus {
    #[serde(default)]
    pub rocket: Option<StationFix>,
    #[serde(default)]
    pub ground_station: Option<StationFix>,
    #[serde(default)]
    pub rrls: Option<StationFix>,
}

/// `GET /api/los_prediction`, read leniently: only what the watch needs,
/// every field optional (older stations do not have the route at all).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct LosPrediction {
    /// `idle`, `armed`, `predicting` or `resolved`.
    pub state: Option<String>,
    pub label: Option<String>,
    pub since_fix_s: Option<f64>,
    pub predicted_now: Option<LosPoint>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct LosPoint {
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub alt_msl_m: Option<f64>,
}

/// Label of the predicted rocket target when the station sends none.
pub const PREDICTED_LABEL: &str = "Predicted: no signal";
/// Id of the predicted rocket target (shown when `rocket` is selected).
pub const PREDICTED_ROCKET_ID: &str = "rocket_predicted";

/// The station's predicted rocket position while the rocket is silent.
#[derive(Clone, Debug, PartialEq)]
pub struct PredictedFix {
    pub lat: f64,
    pub lon: f64,
    pub alt_m: Option<f64>,
    /// Time since the last real rocket fix, at send time.
    pub since_fix_ms: i64,
    pub label: String,
}

impl LosPrediction {
    /// The predicted position, only while the station is `predicting` and
    /// `predicted_now` is a valid position. `extra_age_ms` is how long ago
    /// the phone received this status.
    pub fn predicted_fix(&self, extra_age_ms: i64) -> Option<PredictedFix> {
        if self.state.as_deref() != Some("predicting") {
            return None;
        }
        let p = self.predicted_now.as_ref()?;
        let (lat, lon) = (p.lat_deg?, p.lon_deg?);
        if !geodesy::LatLon::new(lat, lon).valid() {
            return None;
        }
        let since_fix_ms = self
            .since_fix_s
            .filter(|s| s.is_finite())
            .map(|s| (s.max(0.0) * 1000.0).round() as i64)
            .unwrap_or(0);
        Some(PredictedFix {
            lat,
            lon,
            alt_m: p.alt_msl_m.filter(|a| a.is_finite()),
            since_fix_ms: since_fix_ms.saturating_add(extra_age_ms.max(0)),
            label: self
                .label
                .as_deref()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .unwrap_or(PREDICTED_LABEL)
                .to_string(),
        })
    }
}

/// A telemetry sample: value and wall-clock receive time.
pub type Sample = (f64, i64);

pub struct Inputs<'a> {
    pub mode: Mode,
    pub seq: u64,
    pub now_ms: i64,
    pub station: Station,
    pub account: Account,
    /// The one operator state, already formatted ("In flight · Descent").
    pub flight_state: &'a str,
    pub clock: Option<Clock>,
    /// `(seen, total)`
    pub boards: Option<(usize, usize)>,
    pub telemetry: &'a dyn Fn(&str, Option<&str>, usize) -> Option<Sample>,
    /// Antenna status plus how long ago (ms) the phone received it.
    pub antenna: Option<(&'a AntennaStatus, i64)>,
    /// Rocket position from the phone's own telemetry store, as a fallback
    /// when antenna status is unavailable: `(lat, lon, alt, received_ms)`.
    pub rocket_from_telemetry: Option<(f64, f64, Option<f64>, i64)>,
    /// The station's loss-of-signal prediction while it is `predicting`;
    /// sent as `rocket_predicted` right after `rocket` when `rocket` is a
    /// compass target.
    pub rocket_predicted: Option<PredictedFix>,
    /// The rocket's heading and its source ([`rocket_heading`]).
    pub rocket_heading: Option<(f64, &'static str)>,
    pub settings: &'a WatchSettings,
    /// The GS's watch action list for this account; empty shows no actions.
    pub catalog: &'a super::actions::ActionCatalog,
    /// Live action policy for the page actions' enable state.
    pub policy: Option<&'a crate::telemetry_dashboard::ActionPolicyMsg>,
    /// The GSE sequence indicators the Actions tab shows (their badges and
    /// lit state go to the watch with each action's state).
    pub sequence: crate::telemetry_dashboard::actions_tab::SequenceIndicators,
    /// The station's motor prediction numbers (`motor_prediction.summary`:
    /// required impulse and margin, liquid and vapour burn), when the phone
    /// has the live predictor's status.
    pub motor: Option<serde_json::Value>,
    /// The phone's own GPS fix, for the watch map while the watch has none.
    pub phone_fix: Option<PhoneFix>,
}

pub const LINK_TIMEOUT_S: u64 = 15;

fn fmt_number(value: f64, precision: usize) -> String {
    let text = format!("{value:.precision$}");
    // Avoid "-0".
    if text
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        text.trim_start_matches('-').to_string()
    } else {
        text
    }
}

/// The T-clock item's text, in whole seconds like the header
/// (`launch_clock_display`): `T- 00:10` idle (the countdown length the
/// station sends with its idle clock), `T- mm:ss` counting down, `T+ mm:ss`
/// from T-0; `T- --:--` for an idle clock without a length.
pub fn clock_text(clock: &Clock) -> String {
    let magnitude = clock.ms.max(0).unsigned_abs();
    match clock.kind {
        "tminus" => crate::telemetry_dashboard::tclock::format_tclock(true, magnitude, 0),
        "tplus" => crate::telemetry_dashboard::tclock::format_tclock(false, magnitude, 0),
        _ if clock.ms > 0 => crate::telemetry_dashboard::tclock::format_tclock(true, magnitude, 0),
        _ => crate::telemetry_dashboard::tclock::no_launch_clock_text(),
    }
}

fn unknown(label: &'static str) -> ItemValue {
    ItemValue {
        label,
        text: "--".into(),
        value: None,
        unit: "",
        age_ms: None,
        stale: false,
        level: Level::Unknown,
        clock: None,
    }
}

fn item_value(def: &registry::ItemDef, input: &Inputs<'_>, rocket: Option<&Target>) -> ItemValue {
    let metric = input.settings.metric();
    match def.source {
        // A GPS altitude without a live rocket fix (a no-fix receiver sends
        // zeros) is no altitude; GroundStation26 watch.rs does the same.
        Source::Telemetry { .. }
            if def.id == "gps_altitude" && !rocket.is_some_and(|t| !t.fallback) =>
        {
            ItemValue {
                text: crate::geo_position::NO_FIX_TEXT.into(),
                ..unknown(def.label)
            }
        }
        Source::FlightState => {
            if input.flight_state.is_empty() {
                return unknown(def.label);
            }
            ItemValue {
                text: input.flight_state.to_string(),
                level: Level::Normal,
                age_ms: Some(0),
                ..unknown(def.label)
            }
        }
        Source::LaunchClock => match &input.clock {
            Some(clock) => ItemValue {
                text: clock_text(clock),
                level: Level::Normal,
                age_ms: Some(0),
                clock: Some(clock.clone()),
                ..unknown(def.label)
            },
            // No launch clock from the station yet: dashes, as the header.
            None => ItemValue {
                text: crate::telemetry_dashboard::tclock::no_launch_clock_text(),
                ..unknown(def.label)
            },
        },
        Source::StationLink => {
            let level = match input.station.link {
                "connected" => Level::Normal,
                "reconnecting" => Level::Warn,
                _ => Level::Alert,
            };
            let text = match (input.station.link, input.station.telemetry_age_ms) {
                ("connected", Some(age)) => format!("OK · {}", geodesy::format_age(age)),
                ("connected", None) => "OK".into(),
                ("reconnecting", _) => "Reconnecting".into(),
                _ => "Offline".into(),
            };
            ItemValue {
                text,
                level,
                age_ms: Some(0),
                ..unknown(def.label)
            }
        }
        Source::Boards => match input.boards {
            Some((seen, total)) if total > 0 => ItemValue {
                text: format!("{seen}/{total}"),
                value: Some(seen as f64),
                level: if seen == total {
                    Level::Normal
                } else {
                    Level::Warn
                },
                age_ms: Some(0),
                ..unknown(def.label)
            },
            _ => unknown(def.label),
        },
        Source::RocketFixAge => match rocket {
            Some(t) => ItemValue {
                text: geodesy::format_age(t.age_ms),
                value: Some(t.age_ms as f64 / 1000.0),
                unit: "s",
                age_ms: Some(t.age_ms),
                stale: t.stale,
                level: if t.stale { Level::Warn } else { Level::Normal },
                ..unknown(def.label)
            },
            None => unknown(def.label),
        },
        Source::Telemetry {
            quantity,
            precision,
            stale_after_ms,
            ..
        } => {
            let channels = registry::telemetry_channels(def).unwrap_or_default();
            let newest = channels
                .iter()
                .filter_map(|(dt, sender, index)| (input.telemetry)(dt, sender.as_deref(), *index))
                .filter(|(v, _)| v.is_finite())
                .max_by_key(|(_, received)| *received);
            let Some((raw, received)) = newest else {
                return unknown(def.label);
            };
            let (value, unit) = quantity.display(raw, metric);
            let age = input.now_ms.saturating_sub(received).max(0);
            let stale = crate::telemetry_dashboard::sensor_freshness::is_stale(age, stale_after_ms);
            if stale {
                // The shared sensor rule: no data, never the old number
                // (GroundStation `watch.rs` sends the same).
                return ItemValue {
                    label: def.label,
                    text: crate::telemetry_dashboard::sensor_freshness::NO_DATA_TEXT.into(),
                    value: None,
                    unit: "",
                    age_ms: Some(age),
                    stale,
                    level: Level::Warn,
                    clock: None,
                };
            }
            ItemValue {
                label: def.label,
                text: fmt_number(
                    value,
                    if quantity == Quantity::Count {
                        0
                    } else {
                        precision
                    },
                ),
                value: Some(value),
                unit,
                age_ms: Some(age),
                stale,
                level: if stale { Level::Warn } else { Level::Normal },
                clock: None,
            }
        }
    }
}

fn station_target(
    id: &'static str,
    label: &str,
    fix: &StationFix,
    extra_age_ms: i64,
    stale_after_ms: i64,
) -> Option<Target> {
    if !geodesy::LatLon::new(fix.latitude, fix.longitude).valid() {
        return None;
    }
    // Saved positions do not age; live fixes age from the backend's report.
    let age_ms = if fix.manual {
        0
    } else {
        (fix.age_ms as i64).saturating_add(extra_age_ms.max(0))
    };
    Some(Target {
        id,
        // The name alone; a saved position is marked by `fallback` (the
        // watches show the name alone and do not age it).
        label: label.to_string(),
        lat: fix.latitude,
        lon: fix.longitude,
        alt_m: fix.altitude_m.filter(|a| a.is_finite()),
        age_ms,
        stale: !fix.manual && (fix.stale || age_ms > stale_after_ms),
        source: if fix.source.is_empty() {
            label.to_string()
        } else {
            fix.source.clone()
        },
        fallback: fix.manual,
        predicted: false,
        demo_offset: None,
        heading_deg: None,
        heading_source: None,
    })
}

fn predicted_target(fix: &PredictedFix) -> Target {
    Target {
        id: PREDICTED_ROCKET_ID,
        label: fix.label.clone(),
        lat: fix.lat,
        lon: fix.lon,
        alt_m: fix.alt_m,
        age_ms: fix.since_fix_ms.max(0),
        // A prediction is never stale by age: its age is the time since
        // the last fix, which is exactly why it exists.
        stale: false,
        source: "Prediction".into(),
        fallback: false,
        predicted: true,
        demo_offset: None,
        heading_deg: None,
        heading_source: None,
    }
}

pub fn targets(input: &Inputs<'_>) -> Vec<Target> {
    let stale_after_ms = input.settings.compass.stale_after_s as i64 * 1000;
    let mut out = Vec::new();
    for (id, label) in registry::TARGETS {
        if !input.settings.compass.targets.iter().any(|t| t == id) {
            continue;
        }
        let from_antenna = input.antenna.and_then(|(status, extra)| {
            let fix = match *id {
                "rocket" => status.rocket.as_ref(),
                "ground_station" => status.ground_station.as_ref(),
                "rrls" => status.rrls.as_ref(),
                _ => None,
            }?;
            station_target(id, label, fix, extra, stale_after_ms)
        });
        let target = from_antenna.or_else(|| {
            if *id != "rocket" {
                return None;
            }
            let (lat, lon, alt, received) = input.rocket_from_telemetry?;
            let fix = StationFix {
                latitude: lat,
                longitude: lon,
                altitude_m: alt,
                age_ms: 0,
                stale: false,
                manual: false,
                source: "Rocket GPS (phone telemetry)".into(),
            };
            station_target(
                id,
                label,
                &fix,
                input.now_ms.saturating_sub(received),
                stale_after_ms,
            )
        });
        // The live rocket's arrow (a saved position has no attitude).
        let target = target.map(|mut t| {
            if *id == "rocket" && !t.fallback {
                t.heading_deg = input.rocket_heading.map(|(deg, _)| deg);
                t.heading_source = input.rocket_heading.map(|(_, source)| source);
            }
            t
        });
        out.extend(target);
        if *id == "rocket" {
            out.extend(input.rocket_predicted.as_ref().map(predicted_target));
        }
    }
    out
}

/// Least ground speed (m/s) and greatest age (ms) of a GPS course.
const GPS_COURSE_MIN_SPEED_MPS: f64 = 1.0;
const GPS_COURSE_MAX_AGE_MS: i64 = 10_000;

/// The rocket's heading for the watch, as GroundStation `vehicle_attitude::rocket_heading`:
/// the station's attitude heading whenever there is one, else the course of a
/// fresh GPS_NAV ground velocity `(north, east, received_ms)` of at least 1 m/s.
pub fn rocket_heading(
    attitude_heading_deg: Option<f64>,
    gps_velocity: Option<(f64, f64, i64)>,
    now_ms: i64,
) -> Option<(f64, &'static str)> {
    if let Some(deg) = attitude_heading_deg.filter(|d| d.is_finite()) {
        return Some((deg.rem_euclid(360.0), "attitude"));
    }
    let (north, east, at) = gps_velocity?;
    (north.is_finite()
        && east.is_finite()
        && north.hypot(east) >= GPS_COURSE_MIN_SPEED_MPS
        && now_ms.saturating_sub(at) <= GPS_COURSE_MAX_AGE_MS)
        .then(|| {
            (
                east.atan2(north).to_degrees().rem_euclid(360.0),
                "gps_course",
            )
        })
}

pub fn build(input: &Inputs<'_>) -> Snapshot {
    let targets = targets(input);
    let pages = resolved_pages(input.settings, input.catalog);
    let actions = super::actions::states_with(
        &pages,
        input.policy,
        input.mode != Mode::NoStation,
        &|cmd| crate::telemetry_dashboard::actions_tab::sequence_for(&input.sequence, cmd),
    );
    let rocket = targets.iter().find(|t| t.id == "rocket");
    let items: BTreeMap<_, _> = registry::ITEMS
        .iter()
        .map(|def| (def.id, item_value(def, input, rocket)))
        .collect();
    Snapshot {
        v: PROTOCOL_VERSION,
        seq: input.seq,
        mode: input.mode,
        station: input.station.clone(),
        account: input.account.clone(),
        items,
        pages: pages.clone(),
        targets,
        settings: input.settings.clone(),
        catalog: catalog(input.catalog),
        actions,
        link_timeout_s: LINK_TIMEOUT_S,
        phone_fix: input.phone_fix.clone(),
        motor: input.motor.clone(),
    }
}

#[cfg(any(test, not(target_arch = "wasm32")))]
/// Example data for the offline preview. Every value is plainly fake and
/// the targets sit at fixed offsets from wherever the watch is.
#[cfg(test)]
pub fn demo(seq: u64, now_ms: i64, settings: &WatchSettings, account: Account) -> Snapshot {
    let t = (now_ms / 1000).rem_euclid(600);
    let demo_values = move |dt: &str, _: Option<&str>, index: usize| -> Option<Sample> {
        let v = match (dt, index) {
            ("DESCENT_STATE", 2) => 1500.0 - (t as f64) * 2.4,
            ("DESCENT_STATE", 3) => -6.1,
            ("GPS_DATA", 2) => 1480.0 - (t as f64) * 2.4,
            ("GPS_SATELLITE_NUMBER", 0) => 11.0,
            ("OX_TANK_PRESSURE", 0) => 12.0,
            ("COMBUSTION_CHAMBER_PRESSURE", 0) => 0.0,
            ("LOADCELL_WEIGHT_KG", 0) => 0.4,
            ("LOADCELL_FILL_PERCENT", 0) => 0.0,
            ("BATTERY_VOLTAGE", 0) => 15.9,
            _ => return None,
        };
        Some((v, now_ms - 400))
    };
    let input = Inputs {
        mode: Mode::Demo,
        seq,
        now_ms,
        station: Station {
            name: "Demo station".into(),
            role: "primary".into(),
            link: "connected",
            address: String::new(),
            base: String::new(),
            tls_sha256: String::new(),
            skip_tls: false,
            telemetry_age_ms: Some(400),
        },
        account,
        flight_state: "In flight · Descent",
        clock: Some(Clock {
            kind: "tplus",
            ms: 95_000 + t * 1000,
        }),
        boards: Some((6, 6)),
        telemetry: &demo_values,
        antenna: None,
        rocket_from_telemetry: None,
        rocket_heading: None,
        rocket_predicted: None,
        settings,
        catalog: &super::actions::NO_ACTIONS,
        policy: None,
        sequence: Default::default(),
        phone_fix: None,
        motor: None,
    };
    let mut snapshot = build(&input);
    let offsets = [
        ("rocket", "Rocket (demo)", 640.0, 410.0, 3_000),
        ("ground_station", "Ground station (demo)", -350.0, -900.0, 0),
        ("rrls", "RRLS (demo)", -1200.0, 300.0, 0),
    ];
    snapshot.targets = offsets
        .iter()
        .filter(|(id, ..)| settings.compass.targets.iter().any(|t| t == id))
        .map(|(id, label, n, e, age)| Target {
            id,
            label: (*label).into(),
            lat: 0.0,
            lon: 0.0,
            alt_m: None,
            age_ms: *age,
            stale: false,
            source: "Example data".into(),
            fallback: false,
            predicted: false,
            demo_offset: Some(DemoOffset {
                north_m: *n,
                east_m: *e,
            }),
            heading_deg: None,
            heading_source: None,
        })
        .collect();
    if let Some(item) = snapshot.items.get_mut("rocket_fix_age") {
        item.text = geodesy::format_age(3_000);
        item.level = Level::Normal;
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(
        settings: &'a WatchSettings,
        telemetry: &'a dyn Fn(&str, Option<&str>, usize) -> Option<Sample>,
        antenna: Option<(&'a AntennaStatus, i64)>,
    ) -> Inputs<'a> {
        Inputs {
            mode: Mode::Live,
            seq: 7,
            now_ms: 100_000,
            station: Station {
                name: "RRLS".into(),
                role: "rrls".into(),
                link: "connected",
                address: "rrls.local:3000".into(),
                base: "http://rrls.local:3000".into(),
                tls_sha256: String::new(),
                skip_tls: false,
                telemetry_age_ms: Some(500),
            },
            account: Account {
                signed_in: true,
                sync: "synced",
            },
            flight_state: "In flight · Descent",
            clock: Some(Clock {
                kind: "tplus",
                ms: 83_000,
            }),
            boards: Some((5, 6)),
            telemetry,
            antenna,
            rocket_from_telemetry: None,
            rocket_heading: None,
            rocket_predicted: None,
            settings,
            catalog: &super::super::actions::NO_ACTIONS,
            policy: None,
            sequence: Default::default(),
            phone_fix: None,
            motor: None,
        }
    }

    /// GroundStation26 `watch.rs` builds `/api/watch/status` from a mirror
    /// of this registry; its `status_matches_phone_snapshot_content` test
    /// uses these same inputs and expects these same values.
    #[test]
    fn direct_status_matches_gs_builder() {
        let telemetry = |dt: &str, _: Option<&str>, i: usize| match (dt, i) {
            ("DESCENT_STATE", 2) => Some((1234.4, 99_800)),
            ("DESCENT_STATE", 3) => Some((-6.15, 99_800)),
            ("OX_TANK_PRESSURE", 0) => Some((812.0, 50_000)),
            _ => None,
        };
        let settings = WatchSettings::default();
        let s = build(&input(&settings, &telemetry, None));
        let text = |id: &str| s.items[id].text.clone();
        assert_eq!(text("altitude"), "1234");
        assert_eq!(text("velocity"), "-6.2");
        // Past its stale limit: no data, never the old number.
        assert_eq!(text("tank_pressure"), "No data");
        assert_eq!(s.items["tank_pressure"].value, None);
        assert_eq!(s.items["tank_pressure"].age_ms, Some(50_000));
        assert!(s.items["tank_pressure"].stale && s.items["tank_pressure"].level == Level::Warn);
        assert_eq!(text("t_clock"), "T+ 01:23");
        assert_eq!(text("flight_state"), "In flight · Descent");
        assert_eq!(text("boards"), "5/6");
        assert_eq!(text("station_link"), "OK · 0s");
        assert_eq!(text("gps_sats"), "--");
        // No rocket fix: the GPS altitude says so instead of a number.
        assert_eq!(text("gps_altitude"), "No fix");
        assert_eq!(s.items["gps_altitude"].value, None);
        // Same ids, in the same order, as the GS mirror and the vectors.
        let raw = include_str!("../../../watch/test-vectors.json");
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        let ids: Vec<&str> = v["direct_status"]["item_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i.as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            registry::ITEMS.iter().map(|i| i.id).collect::<Vec<_>>()
        );
    }

    /// `page_layout` vectors: the pages the watch renders from settings are
    /// the pages the phone publishes for the same settings and permitted
    /// actions.
    #[test]
    fn page_layout_vectors_match_published_pages() {
        let raw = include_str!("../../../watch/test-vectors.json");
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        for case in v["page_layout"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let settings = WatchSettings::from_value(case["settings"].clone()).unwrap();
            let actions: Vec<super::super::actions::CatalogAction> = case["published"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["actions"].as_array().cloned().unwrap_or_default())
                .map(|a| super::super::actions::CatalogAction {
                    cmd: a["cmd"].as_str().unwrap().into(),
                    label: a["label"].as_str().unwrap().into(),
                    ..Default::default()
                })
                .collect();
            let catalog = super::super::actions::ActionCatalog {
                actions,
                ..Default::default()
            };
            let pages = resolved_pages(&settings, &catalog);
            // The vectors' catalog predates later registry pages (voice);
            // compare only the pages the case's catalog knows.
            let known: Vec<&str> = case["catalog_pages"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p["id"].as_str())
                .collect();
            let got: Vec<serde_json::Value> = pages
                .iter()
                .filter(|p| known.contains(&p.id))
                .map(|p| {
                    serde_json::json!({
                        "id": p.id, "kind": p.kind, "items": p.items,
                        "actions": p.actions.iter().map(|a| a.cmd.clone()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            assert_eq!(serde_json::Value::Array(got), case["expect"], "{name}");
        }
    }

    #[test]
    fn newest_channel_wins_and_units_follow_settings() {
        let telemetry = |dt: &str, _: Option<&str>, i: usize| match (dt, i) {
            ("ASCENT_STATE", 4) => Some((900.0, 90_000)),
            ("DESCENT_STATE", 2) => Some((1000.0, 99_000)),
            ("BAROMETER_DATA", 0) => Some((f64::NAN, 99_900)),
            ("OX_TANK_PRESSURE", 0) => Some((-0.2, 95_000)),
            ("COMBUSTION_CHAMBER_PRESSURE", 0) => Some((412.0, 50_000)),
            _ => None,
        };
        let mut settings = WatchSettings::default();
        let s = build(&input(&settings, &telemetry, None));
        let alt = &s.items["altitude"];
        assert_eq!(
            (alt.text.as_str(), alt.unit, alt.age_ms, alt.stale),
            ("1000", "m", Some(1000), false)
        );
        let tank = &s.items["tank_pressure"];
        assert_eq!(
            (tank.text.as_str(), tank.stale, tank.level),
            ("0", false, Level::Normal)
        );
        // Stale: no data, never the old number.
        let chamber = &s.items["chamber_pressure"];
        assert_eq!(
            (
                chamber.text.as_str(),
                chamber.value,
                chamber.stale,
                chamber.level
            ),
            ("No data", None, true, Level::Warn)
        );
        assert_eq!(s.items["velocity"].level, Level::Unknown);
        assert_eq!(s.items["boards"].text, "5/6");
        assert_eq!(s.items["t_clock"].text, "T+ 01:23");
        assert_eq!(s.items["station_link"].text, "OK · 0s");
        settings.units = super::super::settings::Units::Imperial;
        let s = build(&input(&settings, &telemetry, None));
        assert_eq!(
            (s.items["altitude"].text.as_str(), s.items["altitude"].unit),
            ("3281", "ft")
        );
    }

    #[test]
    fn targets_use_antenna_status_with_saved_fallback_labels_and_staleness() {
        let none = |_: &str, _: Option<&str>, _: usize| None;
        let status = AntennaStatus {
            rocket: Some(StationFix {
                latitude: 32.99,
                longitude: -106.97,
                altitude_m: Some(1400.0),
                age_ms: 25_000,
                stale: false,
                manual: false,
                source: "FC GPS".into(),
            }),
            ground_station: Some(StationFix {
                latitude: 32.98,
                longitude: -106.98,
                altitude_m: None,
                age_ms: 0,
                stale: false,
                manual: true,
                source: "Saved GroundStation (manual)".into(),
            }),
            rrls: Some(StationFix {
                latitude: 999.0,
                longitude: 0.0,
                ..StationFix::default()
            }),
        };
        let settings = WatchSettings::default();
        let s = build(&input(&settings, &none, Some((&status, 6_000))));
        assert_eq!(s.targets.len(), 2, "invalid RRLS fix is dropped");
        let rocket = &s.targets[0];
        assert_eq!(
            (rocket.age_ms, rocket.stale, rocket.fallback),
            (31_000, true, false)
        );
        let gs = &s.targets[1];
        assert_eq!(
            (gs.label.as_str(), gs.fallback, gs.stale, gs.age_ms),
            ("Ground station", true, false, 0)
        );
        assert_eq!(s.items["rocket_fix_age"].text, "31s");
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["mode"], "live");
        assert_eq!(json["targets"][1]["fallback"], true);
        assert!(json["targets"][0].get("demo_offset").is_none());
        // No heading known: no arrow keys.
        assert!(json["targets"][0].get("heading_deg").is_none());
        // With one, the live rocket carries it and the saved station does not.
        let mut i = input(&settings, &none, Some((&status, 6_000)));
        i.rocket_heading = Some((40.0, "attitude"));
        let json = serde_json::to_value(build(&i)).unwrap();
        assert_eq!(json["targets"][0]["heading_deg"], 40.0);
        assert_eq!(json["targets"][0]["heading_source"], "attitude");
        assert!(json["targets"][1].get("heading_deg").is_none());
    }

    #[test]
    fn the_rocket_heading_prefers_the_attitude_then_a_fresh_gps_course() {
        // The attitude even at rest (no velocity at all).
        assert_eq!(
            rocket_heading(Some(370.0), None, 0),
            Some((10.0, "attitude"))
        );
        assert_eq!(
            rocket_heading(Some(10.0), Some((0.0, 5.0, 0)), 0),
            Some((10.0, "attitude"))
        );
        let (deg, source) = rocket_heading(None, Some((0.0, 5.0, 1_000)), 2_000).unwrap();
        assert!((deg - 90.0).abs() < 1e-9 && source == "gps_course");
        // Too slow or too old: none.
        assert_eq!(rocket_heading(None, Some((0.3, 0.3, 1_000)), 2_000), None);
        assert_eq!(rocket_heading(None, Some((0.0, 5.0, 1_000)), 12_000), None);
        assert_eq!(rocket_heading(None, None, 0), None);
    }

    #[test]
    fn phone_fix_is_relayed_only_when_known() {
        let none = |_: &str, _: Option<&str>, _: usize| None;
        let settings = WatchSettings::default();
        let mut i = input(&settings, &none, None);
        let json = serde_json::to_value(build(&i)).unwrap();
        assert!(json.get("phone_fix").is_none());
        i.phone_fix = Some(PhoneFix {
            lat: 32.99,
            lon: -106.97,
            age_ms: 1_500,
        });
        let json = serde_json::to_value(build(&i)).unwrap();
        assert_eq!(
            json["phone_fix"],
            serde_json::json!({"lat": 32.99, "lon": -106.97, "age_ms": 1500})
        );
    }

    #[test]
    fn rocket_falls_back_to_phone_telemetry_and_targets_follow_settings() {
        let none = |_: &str, _: Option<&str>, _: usize| None;
        let mut settings = WatchSettings::default();
        let mut i = input(&settings, &none, None);
        i.rocket_from_telemetry = Some((32.99, -106.97, None, 98_000));
        let s = build(&i);
        assert_eq!(s.targets.len(), 1);
        assert_eq!((s.targets[0].age_ms, s.targets[0].stale), (2_000, false));
        settings.compass.targets = vec!["ground_station".into()];
        let mut i = input(&settings, &none, None);
        i.rocket_from_telemetry = Some((32.99, -106.97, None, 98_000));
        assert!(build(&i).targets.is_empty());
    }

    /// `predicted_target` vectors: the phone relays the station's
    /// loss-of-signal prediction as the same `rocket_predicted` target the
    /// GS puts in `/api/watch/status`, right after the rocket.
    #[test]
    fn predicted_target_vectors_match_relayed_prediction() {
        let raw = include_str!("../../../watch/test-vectors.json");
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        let p = &v["predicted_target"];
        let los: LosPrediction = serde_json::from_value(p["los_prediction"].clone()).unwrap();
        for case in p["not_predicting"].as_array().unwrap() {
            let other: LosPrediction = serde_json::from_value(case.clone()).unwrap();
            assert_eq!(other.predicted_fix(0), None, "{case}");
        }
        let none = |_: &str, _: Option<&str>, _: usize| None;
        let status = AntennaStatus {
            rocket: Some(StationFix {
                latitude: 32.99,
                longitude: -106.97,
                altitude_m: Some(2500.0),
                age_ms: 12_300,
                stale: false,
                manual: false,
                source: "FC GPS".into(),
            }),
            ..AntennaStatus::default()
        };
        let settings = WatchSettings::default();
        let mut i = input(&settings, &none, Some((&status, 0)));
        i.rocket_predicted = los.predicted_fix(0);
        let s = build(&i);
        let ids: Vec<_> = s.targets.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["rocket", PREDICTED_ROCKET_ID]);
        let json = serde_json::to_value(&s.targets).unwrap();
        assert_eq!(json[1], p["expect_target"]);
        assert_eq!(json[0]["predicted"], false, "always serialized");
        // The rocket item still reads the real fix.
        assert_eq!(s.items["rocket_fix_age"].text, "12s");

        // The prediction rides on the rocket target selection.
        let mut settings = WatchSettings::default();
        settings.compass.targets = vec!["ground_station".into()];
        let mut i = input(&settings, &none, Some((&status, 0)));
        i.rocket_predicted = los.predicted_fix(0);
        assert!(build(&i).targets.is_empty());
    }

    #[test]
    fn prediction_is_lenient_and_defaults_its_label() {
        let los: LosPrediction = serde_json::from_str(
            r#"{"state":"predicting","label":null,"since_fix_s":null,"unknown":1,
                "predicted_now":{"lat_deg":32.99,"lon_deg":-106.97,"alt_msl_m":null}}"#,
        )
        .unwrap();
        let fix = los.predicted_fix(2_000).unwrap();
        assert_eq!(
            (fix.label.as_str(), fix.since_fix_ms, fix.alt_m),
            (PREDICTED_LABEL, 2_000, None)
        );
        // Without a rocket fix the prediction still shows (it is all there is).
        let none = |_: &str, _: Option<&str>, _: usize| None;
        let settings = WatchSettings::default();
        let mut i = input(&settings, &none, None);
        i.rocket_predicted = Some(fix);
        let s = build(&i);
        assert_eq!(s.targets.len(), 1);
        assert!(s.targets[0].predicted && !s.targets[0].stale);
        assert_eq!(s.items["rocket_fix_age"].text, "--");
    }

    #[test]
    fn demo_is_marked_and_offsets_targets() {
        let s = demo(
            1,
            1_000_000,
            &WatchSettings::default(),
            Account {
                signed_in: false,
                sync: "local_only",
            },
        );
        assert_eq!(s.mode, Mode::Demo);
        assert!(
            s.targets
                .iter()
                .all(|t| t.demo_offset.is_some() && t.label.contains("demo"))
        );
        assert_eq!(s.items["flight_state"].text, "In flight · Descent");
        assert!(serde_json::to_vec(&s).unwrap().len() < MAX_MESSAGE_BYTES);
    }

    /// A full Actions page (the token's maximum, each with a long
    /// confirmation and a disabled reason) still fits one message.
    #[test]
    fn a_full_actions_page_fits_one_message() {
        use super::super::actions::{ActionCatalog, CatalogAction};
        use crate::telemetry_dashboard::layout::ActionConfirm;
        let actions: Vec<CatalogAction> = (0..super::super::actions::MAX_TOKEN_COMMANDS)
            .map(|i| CatalogAction {
                cmd: format!("SomeLongerCommandName{i}"),
                label: format!("Some longer action label {i}"),
                section: Some("fill_system".into()),
                enabled: false,
                reason: Some("x".repeat(80)),
                confirm: Some(ActionConfirm {
                    title: "Confirm this action".into(),
                    message: "m".repeat(160),
                    button: "Send".into(),
                }),
                ..CatalogAction::default()
            })
            .collect();
        let catalog = ActionCatalog {
            actions,
            ..ActionCatalog::default()
        };
        let settings = WatchSettings::default();
        let none = |_: &str, _: Option<&str>, _: usize| None;
        let mut i = input(&settings, &none, None);
        i.catalog = &catalog;
        let policy = crate::telemetry_dashboard::ActionPolicyMsg::default_locked();
        i.policy = Some(&policy);
        let s = build(&i);
        assert_eq!(
            s.pages
                .iter()
                .find(|p| p.id == "actions")
                .unwrap()
                .actions
                .len(),
            64
        );
        assert_eq!(s.actions.len(), 64);
        // The full copy is too large; the slimmed one (what the publisher
        // then sends) fits and keeps every command, label and confirm title.
        assert!(serde_json::to_vec(&s).unwrap().len() > MAX_MESSAGE_BYTES);
        let slim = s.clone().slimmed();
        let len = serde_json::to_vec(&slim).unwrap().len();
        assert!(len < MAX_MESSAGE_BYTES, "{len}");
        let page = slim.pages.iter().find(|p| p.id == "actions").unwrap();
        assert_eq!(page.actions.len(), 64);
        let confirm = page.actions[0].confirm.as_ref().unwrap();
        assert_eq!(confirm.title, "Confirm this action");
        assert_eq!(confirm.message.chars().count(), 100);
        // A normal station (about twenty actions) sends the full copy.
        let mut few = catalog.clone();
        few.actions.truncate(20);
        i.catalog = &few;
        assert!(serde_json::to_vec(&build(&i)).unwrap().len() < MAX_MESSAGE_BYTES);
    }

    /// Every watch action of a station with output states (`output`),
    /// badges, roles, reasons and confirmations, every item with a value:
    /// what the publisher sends (the full copy, else the slimmed one) stays
    /// under [`MAX_MESSAGE_BYTES`], so a snapshot is never silently dropped.
    #[test]
    fn a_full_station_with_output_states_fits_one_message() {
        use super::super::actions::{ActionCatalog, CatalogAction};
        use crate::telemetry_dashboard::layout::ActionConfirm;
        let n = super::super::actions::MAX_TOKEN_COMMANDS;
        let cmd = |i: usize| format!("SomeLongerCommandName{i}");
        let actions: Vec<CatalogAction> = (0..n)
            .map(|i| CatalogAction {
                cmd: cmd(i),
                label: format!("Some longer action label {i}"),
                section: Some("fill_system".into()),
                section_label: Some("Fill system".into()),
                role: Some("valve_nitrous".into()),
                enabled: false,
                reason: Some("x".repeat(80)),
                confirm: Some(ActionConfirm {
                    title: "Confirm this action".into(),
                    message: "m".repeat(160),
                    button: "Send".into(),
                }),
                ..CatalogAction::default()
            })
            .collect();
        let catalog = ActionCatalog {
            actions,
            ..ActionCatalog::default()
        };
        // Every control reports a state: open, closed or unknown.
        let controls: Vec<serde_json::Value> = (0..n)
            .map(|i| {
                let actuated = [Some(true), Some(false), None][i % 3];
                serde_json::json!({
                    "cmd": cmd(i), "enabled": false, "blink": "none",
                    "actuated": actuated,
                    "disabled_reason": "r".repeat(80),
                })
            })
            .collect();
        let policy: crate::telemetry_dashboard::ActionPolicyMsg =
            serde_json::from_value(serde_json::json!({"key_enabled": true, "controls": controls}))
                .unwrap();
        let telemetry = |_: &str, _: Option<&str>, _: usize| Some((-12345.678, 99_900));
        let settings = WatchSettings::default();
        let mut i = input(&settings, &telemetry, None);
        i.catalog = &catalog;
        i.policy = Some(&policy);
        let s = build(&i);
        assert_eq!(s.actions.len(), n);
        assert!(s.actions.values().any(|a| a.output == Some("open")));
        assert!(s.actions.values().any(|a| a.output == Some("closed")));
        // The full copy (about 48 KB) and the first slimmed one (about
        // 35 KB) are too large; the publisher then sends the further
        // slimmed one, which keeps every command, label and state.
        let full = serde_json::to_vec(&s).unwrap().len();
        let slim = serde_json::to_vec(&s.clone().slimmed()).unwrap().len();
        let further = s.clone().slimmed_further();
        let last = serde_json::to_vec(&further).unwrap().len();
        assert!(
            last <= MAX_MESSAGE_BYTES,
            "full {full} B, slimmed {slim} B, further {last} B"
        );
        assert_eq!(further.actions.len(), n);
        assert_eq!(further.actions[&cmd(0)].output, Some("open"));
        let page = further.pages.iter().find(|p| p.id == "actions").unwrap();
        assert_eq!(page.actions.len(), n);
        assert_eq!(
            page.actions[0].confirm.as_ref().unwrap().title,
            "Confirm this action"
        );
        // A normal station (about twenty-five actions, these with long
        // confirmations and reasons) sends the full copy.
        let mut few = catalog.clone();
        few.actions.truncate(25);
        i.catalog = &few;
        let len = serde_json::to_vec(&build(&i)).unwrap().len();
        assert!(len <= MAX_MESSAGE_BYTES, "{len}");
    }

    /// Every key path of `value` ("a.b[].c"; map keys of `items` and
    /// `actions` collapsed to `*`).
    fn key_paths(
        value: &serde_json::Value,
        at: &str,
        out: &mut std::collections::BTreeSet<String>,
    ) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    let key = if at == "items" || at == "actions" {
                        "*"
                    } else {
                        k.as_str()
                    };
                    let path = if at.is_empty() {
                        key.to_string()
                    } else {
                        format!("{at}.{key}")
                    };
                    out.insert(path.clone());
                    key_paths(v, &path, out);
                }
            }
            serde_json::Value::Array(items) => {
                for v in items {
                    key_paths(v, &format!("{at}[]"), out);
                }
            }
            _ => {}
        }
    }

    /// `watch/phone-snapshot-sample.json` is a snapshot this phone builds,
    /// with every field it can send (roles, output states, badges, the
    /// station's pin, the phone's fix, the motor numbers). WatchCore
    /// `ModelTests.testPhoneSnapshotSampleDecodes` and the Wear core
    /// `ModelTest.phoneSnapshotSampleDecodes` decode it, so a field the
    /// watches cannot read fails there, not as a watch that drops every
    /// snapshot. A new field must be added to the sample
    /// (`GS26_WRITE_SNAPSHOT_SAMPLE=1 cargo test phone_snapshot_sample`).
    #[test]
    fn phone_snapshot_sample_has_every_field_the_phone_sends() {
        use super::super::actions::{ActionCatalog, CatalogAction};
        use crate::telemetry_dashboard::layout::ActionConfirm;
        let action = |cmd: &str, label: &str, role: &str, abort: bool| CatalogAction {
            cmd: cmd.into(),
            label: label.into(),
            section: Some(if abort { "safety" } else { "fill_system" }.into()),
            section_label: Some(if abort { "Safety" } else { "Fill system" }.into()),
            role: Some(role.into()),
            abort,
            enabled: true,
            confirm: (!abort).then(|| ActionConfirm {
                title: format!("{label}?"),
                message: "The valve moves now.".into(),
                button: label.into(),
            }),
            ..CatalogAction::default()
        };
        let catalog = ActionCatalog {
            actions: vec![
                action("Abort", "Abort", "danger", true),
                action("Dump", "Dump", "valve_dump", false),
                action("NormallyOpen", "Vent", "valve_vent", false),
                action("Nitrous", "Nitrous", "valve_nitrous", false),
            ],
            ..ActionCatalog::default()
        };
        let policy: crate::telemetry_dashboard::ActionPolicyMsg =
            serde_json::from_value(serde_json::json!({
                "key_enabled": true,
                "controls": [
                    {"cmd": "Abort", "enabled": true, "blink": "none", "actuated": null},
                    {"cmd": "Dump", "enabled": true, "blink": "none", "actuated": true},
                    {"cmd": "NormallyOpen", "enabled": true, "blink": "none", "actuated": false},
                    {"cmd": "Nitrous", "enabled": false, "blink": "none", "actuated": null,
                     "disabled_reason": "Fill is not armed."},
                ],
            }))
            .unwrap();
        let status = AntennaStatus {
            rocket: Some(StationFix {
                latitude: 32.99,
                longitude: -106.97,
                altitude_m: Some(1400.0),
                age_ms: 2_000,
                source: "FC GPS".into(),
                ..StationFix::default()
            }),
            ..AntennaStatus::default()
        };
        let telemetry = |_: &str, _: Option<&str>, _: usize| Some((812.5, 99_800));
        let mut settings = WatchSettings::default();
        settings.pages.iter_mut().for_each(|p| p.enabled = true);
        let mut i = input(&settings, &telemetry, Some((&status, 1_000)));
        i.catalog = &catalog;
        i.policy = Some(&policy);
        i.station.base = "https://jupiter:3443".into();
        i.station.address = "jupiter:3443".into();
        i.station.tls_sha256 =
            "0c7ebdafc7607ca5a3aa37133d45158a6d1637ffdab838f1a740e1269f639c47".into();
        i.phone_fix = Some(PhoneFix {
            lat: 32.98,
            lon: -106.98,
            age_ms: 4_000,
        });
        i.motor =
            Some(serde_json::json!({"label": "Prediction (model estimate)", "margin_pct": 0.5}));
        // The rocket's arrow (heading_deg, heading_source).
        i.rocket_heading = Some((40.0, "attitude"));
        let built = serde_json::to_value(build(&i)).unwrap();
        let states = &built["actions"];
        assert_eq!(states["Dump"]["output"], "open");
        assert_eq!(states["NormallyOpen"]["output"], "closed");
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/watch/phone-snapshot-sample.json"
        );
        if std::env::var_os("GS26_WRITE_SNAPSHOT_SAMPLE").is_some() {
            let text = serde_json::to_string_pretty(&built).unwrap() + "\n";
            std::fs::write(path, text).unwrap();
        }
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut want, mut have) = Default::default();
        key_paths(&built, "", &mut want);
        key_paths(&saved, "", &mut have);
        let missing: Vec<_> = want.difference(&have).collect();
        assert!(
            missing.is_empty(),
            "watch/phone-snapshot-sample.json lacks {missing:?}: regenerate it \
             (GS26_WRITE_SNAPSHOT_SAMPLE=1) and run the watch decode tests"
        );
        assert!(serde_json::to_vec(&saved).unwrap().len() <= MAX_MESSAGE_BYTES);
    }

    #[test]
    fn clock_text_formats() {
        assert_eq!(
            clock_text(&Clock {
                kind: "tminus",
                ms: 9_500
            }),
            "T- 00:09"
        );
        assert_eq!(
            clock_text(&Clock {
                kind: "tminus",
                ms: -5
            }),
            "T- 00:00"
        );
        assert_eq!(
            clock_text(&Clock {
                kind: "tplus",
                ms: 6_000_000
            }),
            "T+ 1:40:00"
        );
        assert_eq!(
            clock_text(&Clock {
                kind: "tplus",
                ms: i64::MAX
            }),
            "T+ 106751991167:07:12:55"
        );
        // Idle: the station's countdown length; dashes only without one.
        assert_eq!(
            clock_text(&Clock {
                kind: "idle",
                ms: 10_000
            }),
            "T- 00:10"
        );
        assert_eq!(
            clock_text(&Clock {
                kind: "idle",
                ms: 0
            }),
            "T- --:--"
        );
    }
}

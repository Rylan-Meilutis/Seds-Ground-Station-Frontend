//! GroundStation26 `motor_provider.rs`: the motor setup a burn report carries
//! (`Setup`, `MotorFile`) and the `motor_setup_mismatch` check (`mismatch`).
//!
//! The station's reports carry the recording's setup: the capture's stamp,
//! else the station's setup for the recording's purpose (GroundStation26
//! `motor_provider::review_setup`). Offline there is no station
//! configuration: the bundle's `derived/review_inputs.json` carries that
//! setup (`motor_setup`) and why the station could not predict for the
//! recording's purpose (`prediction_refusal`) as they were at export. A
//! bundle from before those keys falls back to the setup in its own review
//! (`derived/flight_review.json` `motor.report.motor_setup`) and that
//! setup's refusal; a bundle with neither gives reports without
//! `motor_setup`, as a report saved before setups existed reads.
use super::burn::Predicted;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

/// A motor file `{name, sha256, sha256_short}` (+ `derived_from` when the
/// built-in model's file names the motor file it was written from).
/// `sha256_short` is the first [`SHORT_SHA_CHARS`] characters of `sha256`,
/// for display; it is not read back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct MotorFile {
    pub name: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub derived_from: Option<Box<MotorFile>>,
}

/// Characters of [`MotorFile::sha256_short`].
pub const SHORT_SHA_CHARS: usize = 12;

impl MotorFile {
    /// The first [`SHORT_SHA_CHARS`] characters of the hash, for display.
    pub fn sha256_short(&self) -> Option<&str> {
        self.sha256
            .as_deref()
            .map(|h| h.get(..SHORT_SHA_CHARS).unwrap_or(h))
    }
}

impl Serialize for MotorFile {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("MotorFile", 4)?;
        st.serialize_field("name", &self.name)?;
        st.serialize_field("sha256", &self.sha256)?;
        st.serialize_field("sha256_short", &self.sha256_short())?;
        match &self.derived_from {
            Some(from) => st.serialize_field("derived_from", from)?,
            None => st.skip_field("derived_from")?,
        }
        st.end()
    }
}

/// The motor setup a prediction uses: provider, motor file and grain, or why
/// there is none (`refusal`). Every field is the station's value as given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub provider: String,
    pub provider_label: String,
    pub motor: Option<MotorFile>,
    pub grain: Option<String>,
    /// The grain's plain label, else its name.
    pub grain_label: Option<String>,
    pub grain_source: Option<String>,
    /// The purpose of the station mode (`static_fire` or `flight`).
    pub purpose: Option<String>,
    /// Where the motor came from: `setting`, `station_default` or `only_motor`.
    pub motor_source: Option<String>,
    /// Why this motor, for the operator.
    pub motor_reason: Option<String>,
    /// Why no prediction can be made with this setup.
    pub refusal: Option<String>,
}

/// The setup in a station review document (`motor.report.motor_setup`), if
/// it has one.
pub(crate) fn from_review(review: &serde_json::Value) -> Option<Setup> {
    serde_json::from_value(review.pointer("/motor/report/motor_setup")?.clone()).ok()
}

/// What the station that made a bundle says about the motor of a review of
/// its recording.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Station {
    /// The setup its burn reports carry (GroundStation26 `review_setup`).
    pub setup: Option<Setup>,
    /// Why its motor provider could not predict for the recording's purpose
    /// (None: it could).
    pub prediction_refusal: Option<String>,
    /// The rated loads of its DAQ and HTFP 1000 kg cells (kg), its station
    /// parameters `kg1000_rated_kg` and `htfp_kg1000_rated_kg` at export
    /// (`config/station/station_parameters.json`); None: not in the bundle.
    pub kg1000_rated_kg: Option<f64>,
    pub htfp_kg1000_rated_kg: Option<f64>,
    /// The KG1000 spike test's share and floor (`kg1000_spike_ratio`,
    /// `kg1000_spike_floor_kg`) at export; None in older bundles.
    pub kg1000_spike_ratio: Option<f64>,
    pub kg1000_spike_floor_kg: Option<f64>,
    /// The marks of unreliable load-cell readings of the bundle's fire
    /// archive records (`derived/fire_archive.json`, GroundStation26
    /// `fire_archive::marks`); empty in older bundles.
    pub marks: Vec<super::marks::FireMarks>,
}

/// A station parameter's value from `GET /api/station/parameters`.
fn parameter(parameters: Option<&serde_json::Value>, id: &str) -> Option<f64> {
    parameters?["parameters"]
        .as_array()?
        .iter()
        .find(|p| p["id"] == id)?["value"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
}

impl Station {
    /// With the marks of the bundle's fire archive records
    /// (`derived/fire_archive.json`): records with an ignition time and
    /// `unreliable_readings`.
    pub(crate) fn with_fire_archive(mut self, fire_archive: Option<&[u8]>) -> Self {
        let records = fire_archive
            .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(b).ok())
            .unwrap_or_default();
        self.marks = records
            .iter()
            .filter_map(|r| {
                let readings: Vec<super::marks::UnreliableReadings> =
                    serde_json::from_value(r.get("unreliable_readings")?.clone()).ok()?;
                Some(super::marks::FireMarks {
                    fire_id: r["id"].as_str()?.to_owned(),
                    ignition_ms: r["ignition_ms"].as_i64()?,
                    readings,
                })
            })
            .filter(|m| !m.readings.is_empty())
            .collect();
        self
    }
    /// From the review inputs (`motor_setup`, `prediction_refusal`); a bundle
    /// from before those keys: the bundle's own review (`review`) and its
    /// setup's refusal.
    pub(crate) fn from_bundle(
        inputs: &serde_json::Value,
        review: Option<&[u8]>,
        parameters: Option<&[u8]>,
    ) -> Self {
        let parameters =
            parameters.and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok());
        let kg1000_rated_kg = parameter(parameters.as_ref(), "kg1000_rated_kg");
        let htfp_kg1000_rated_kg = parameter(parameters.as_ref(), "htfp_kg1000_rated_kg");
        let kg1000_spike_ratio = parameter(parameters.as_ref(), "kg1000_spike_ratio");
        let kg1000_spike_floor_kg = parameter(parameters.as_ref(), "kg1000_spike_floor_kg");
        if inputs.get("motor_setup").is_some_and(|v| !v.is_null()) {
            return Self {
                setup: serde_json::from_value(inputs["motor_setup"].clone()).ok(),
                prediction_refusal: inputs["prediction_refusal"].as_str().map(str::to_owned),
                kg1000_rated_kg,
                htfp_kg1000_rated_kg,
                kg1000_spike_ratio,
                kg1000_spike_floor_kg,
                marks: Vec::new(),
            };
        }
        let setup = review
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
            .and_then(|v| from_review(&v));
        Self {
            prediction_refusal: setup.as_ref().and_then(|s| s.refusal.clone()),
            setup,
            kg1000_rated_kg,
            htfp_kg1000_rated_kg,
            kg1000_spike_ratio,
            kg1000_spike_floor_kg,
            marks: Vec::new(),
        }
    }
}

thread_local! {
    static STATION: RefCell<Option<Rc<Station>>> = const { RefCell::new(None) };
}

/// Sets what the reports computed on this thread take from the station
/// (GroundStation26 `review_setup` and its provider's refusal).
pub(crate) fn use_station(station: Option<Rc<Station>>) {
    STATION.with(|s| *s.borrow_mut() = station);
}

/// The setup set by [`use_station`], if any.
pub(crate) fn current_setup() -> Option<Setup> {
    STATION.with(|s| s.borrow().as_ref().and_then(|s| s.setup.clone()))
}

/// The 1000 kg cells' ratings set by [`use_station`] (DAQ, HTFP).
pub(crate) fn kg1000_ratings() -> (Option<f64>, Option<f64>) {
    STATION.with(|s| {
        s.borrow().as_ref().map_or((None, None), |s| {
            (s.kg1000_rated_kg, s.htfp_kg1000_rated_kg)
        })
    })
}

/// The KG1000 spike test's share and floor set by [`use_station`].
pub(crate) fn kg1000_spike_test() -> (Option<f64>, Option<f64>) {
    STATION.with(|s| {
        s.borrow().as_ref().map_or((None, None), |s| {
            (s.kg1000_spike_ratio, s.kg1000_spike_floor_kg)
        })
    })
}

/// The fire archive's marks set by [`use_station`].
pub(crate) fn fire_marks() -> Vec<super::marks::FireMarks> {
    STATION.with(|s| {
        s.borrow()
            .as_ref()
            .map(|s| s.marks.clone())
            .unwrap_or_default()
    })
}

/// The refusal set by [`use_station`], if any.
pub(crate) fn prediction_refusal() -> Option<String> {
    STATION.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|s| s.prediction_refusal.clone())
    })
}

/// Why a prediction does not match the stamped setup (another provider,
/// motor file or motor file version, or grain), or `None`.
pub fn mismatch(stamped: &Setup, p: &Predicted) -> Option<String> {
    let mut diffs = Vec::new();
    if let Some(provider) = p.provider.as_deref()
        && !stamped.provider.is_empty()
        && stamped.provider != provider
    {
        diffs.push(format!(
            "provider {} at the capture, {} for the prediction",
            stamped.provider_label,
            p.provider_label.as_deref().unwrap_or(provider)
        ));
    }
    if let (Some(a), Some(b)) = (&stamped.motor, &p.motor_file) {
        if a.name != b.name {
            diffs.push(format!(
                "motor file {} at the capture, {} for the prediction",
                a.name, b.name
            ));
        } else if a.sha256.is_some() && b.sha256.is_some() && a.sha256 != b.sha256 {
            diffs.push(format!(
                "motor file {} changed since the capture (version {} then, {} now)",
                a.name,
                short(a.sha256.as_deref()),
                short(b.sha256.as_deref())
            ));
        }
    }
    if let Some(g) = &stamped.grain
        && g != &p.grain
    {
        diffs.push(format!(
            "grain {g} at the capture, {} for the prediction",
            p.grain
        ));
    }
    (!diffs.is_empty()).then(|| {
        format!(
            "The prediction does not use the motor setup of the capture: {}.",
            diffs.join("; ")
        )
    })
}

fn short(sha: Option<&str>) -> &str {
    sha.and_then(|s| s.get(..12)).unwrap_or("unknown")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 1000 kg cells' ratings are the station's parameters at export; an
    /// older bundle without them gives none.
    #[test]
    fn the_cells_ratings_come_from_the_station_parameters_at_export() {
        let parameters = br#"{"parameters":[{"id":"n2_bottle_psi","value":2200.0},{"id":"kg1000_rated_kg","value":1200.0},{"id":"htfp_kg1000_rated_kg","value":900.0},{"id":"kg1000_spike_ratio","value":0.75},{"id":"kg1000_spike_floor_kg","value":40.0}]}"#;
        let station = Station::from_bundle(&serde_json::json!({}), None, Some(parameters));
        assert_eq!(
            (station.kg1000_rated_kg, station.htfp_kg1000_rated_kg),
            (Some(1200.0), Some(900.0))
        );
        let older = Station::from_bundle(&serde_json::json!({}), None, None);
        assert_eq!(
            (older.kg1000_rated_kg, older.htfp_kg1000_rated_kg),
            (None, None)
        );
        use_station(Some(Rc::new(station)));
        assert_eq!(kg1000_ratings(), (Some(1200.0), Some(900.0)));
        assert_eq!(kg1000_spike_test(), (Some(0.75), Some(40.0)));
        use_station(None);
        assert_eq!(kg1000_ratings(), (None, None));
        assert_eq!(kg1000_spike_test(), (None, None));
    }

    /// The marks of unreliable readings come from the bundle's fire archive
    /// records; records without marks or an ignition time give none.
    #[test]
    fn the_fire_archive_records_give_the_marks() {
        let archive = br#"[
            {"id": "fire_a", "ignition_ms": 1000, "unreliable_readings": [
                {"channel": "kg1000", "from_s": 0.0, "to_s": 1.0, "reason": "open lead"}]},
            {"id": "fire_b", "ignition_ms": 5000},
            {"id": "fire_c", "ignition_ms": null, "unreliable_readings": [
                {"channel": "kg1000", "from_s": 0.0, "to_s": 1.0, "reason": "x"}]}
        ]"#;
        let station = Station::from_bundle(&serde_json::json!({}), None, None)
            .with_fire_archive(Some(archive));
        assert_eq!(station.marks.len(), 1);
        assert_eq!(station.marks[0].fire_id, "fire_a");
        assert_eq!(station.marks[0].ignition_ms, 1000);
        assert_eq!(station.marks[0].readings[0].reason, "open lead");
        use_station(Some(Rc::new(station)));
        let mut inputs = super::super::burn::Inputs::default();
        inputs.set_station_ratings();
        assert_eq!(inputs.marks.len(), 1);
        assert_eq!(
            inputs.thrust_config_at(1500).marked_kg1000,
            vec![(0.0, 1.0)]
        );
        assert!(
            inputs
                .thrust_config_at(1000 + 60_000)
                .marked_kg1000
                .is_empty()
        );
        use_station(None);
        let older =
            Station::from_bundle(&serde_json::json!({}), None, None).with_fire_archive(None);
        assert!(older.marks.is_empty());
    }
}

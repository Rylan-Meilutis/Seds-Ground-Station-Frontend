//! Port of GroundStation26 `backend/src/burn_report.rs`, the report
//! computation only (types, inputs, ignition, `compute`, the hybrid model's
//! prediction); the store and routes stay on the station. The hybrid model's
//! files come from the bundle ([`Model`]) instead of the station's build.
use super::chamber_source;
use super::channels;
use super::marks;
use super::merge::{self, Channel, Sample, Source};
use super::motor_setup;
use super::phases;
use super::tank_source;
use super::thrust::{self, Flag};
use ignition::{ignition, overloads};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

mod ignition;

/// The hybrid motor model a bundle of an earlier station carries (`models/hybrid_motor/*.json`).
pub(crate) struct Model {
    pub spec: serde_json::Value,
    pub data: super::hybrid::ModelData,
}

impl Model {
    pub(crate) fn from_json(spec: &str, cea: &str, grain: &str) -> Result<Self, String> {
        use super::hybrid::{AbsProfile, CeaTable, ModelData};
        Ok(Self {
            spec: serde_json::from_str(spec).map_err(|e| e.to_string())?,
            data: ModelData::new(CeaTable::from_json(cea)?, AbsProfile::from_json(grain)?),
        })
    }
    /// `hybrid::fire_grain`.
    fn fire_grain(&self) -> &str {
        self.spec["fire_grain_default"]
            .as_str()
            .unwrap_or("cylindrical_preset")
    }
}

thread_local! {
    static MODEL: RefCell<Option<Rc<Model>>> = const { RefCell::new(None) };
}

/// Sets the model the predictions on this thread use.
pub(crate) fn use_model(model: Option<Rc<Model>>) {
    MODEL.with(|m| *m.borrow_mut() = model);
}

const LIVE_AFTER_START_MS: i64 = 40_000;
/// Telemetry before the ignition reference used for the pre-burn level.
const PRE_MS: i64 = 10_000;
/// Telemetry after it (the post-burn KG50 level needs ~12-20 s).
const POST_MS: i64 = 30_000;
/// The flag of a report whose recording lacks a part of the burn.
pub(crate) const INCOMPLETE: &str = "burn_not_fully_recorded";
/// GroundStation26 `burn_report/missing.rs`: why a burn has no report.
pub(crate) const NO_BURN: &str = "no burn found (no valve open and no load-cell unloading)";
pub(crate) const NO_LOAD_CELLS: &str =
    "the main valve opened, but there is no usable load-cell data around it";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Provisional,
    Final,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chamber {
    pub valid: bool,
    pub peak_psi: f64,
    pub mean_psi: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coverage {
    pub daq_sd: bool,
    pub gs_telemetry: bool,
    pub daq_rows: usize,
    pub gs_rows: usize,
    /// An external board's (HTFP) SD launch file is merged.
    #[serde(default)]
    pub htfp_sd: bool,
    #[serde(default)]
    pub htfp_rows: usize,
    /// The HTFP live stream (`HTFP_LIVE`) supplied samples: only while no
    /// HTFP SD launch file is merged.
    #[serde(default)]
    pub htfp_live: bool,
    #[serde(default)]
    pub htfp_live_rows: usize,
}

/// Where each trace of a report came from, in this order:
/// `daq_sd`, `htfp_sd`, `daq_telemetry` / `valve_board_telemetry` (the
/// station's radio telemetry of that board), `htfp_live` (the HTFP's live
/// stream). Empty: no samples in the report window. `tank` and `chamber`
/// are the chosen PT's (`tank_pressure_source`, `chamber_pressure_source`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TraceSources {
    pub kg1000: Vec<String>,
    pub kg50: Vec<String>,
    pub tank: Vec<String>,
    pub chamber: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BurnReport {
    pub id: String,
    pub capture_id: Option<String>,
    pub capture_label: String,
    pub status: Status,
    pub simulated: bool,
    pub mode: String,
    pub created_ms: i64,
    /// Network time of the ignition reference (main valve open, or detected).
    pub ignition_ms: i64,
    pub ignition_source: String,
    pub total_impulse_ns: f64,
    pub burn_time_s: f64,
    pub peak_thrust_n: f64,
    pub average_thrust_n: f64,
    pub impulse_sigma_ns: f64,
    pub flags: Vec<String>,
    /// (t s from the ignition reference, thrust N).
    pub curve: Vec<[f64; 2]>,
    pub propellant_consumed_kg: Option<f64>,
    pub isp_s: Option<f64>,
    /// The KG50 reading just before ignition (the station's fill reading);
    /// absent with `kg50_absent`.
    pub fill_at_ignition_kg: Option<f64>,
    pub fill_after_kg: Option<f64>,
    pub tank_psi_at_ignition: Option<f64>,
    /// Tank PT just after the burn (median over burn end .. +1 s).
    #[serde(default)]
    pub tank_psi_end: Option<f64>,
    /// End of the burn (5 % of peak) from the ignition reference, s.
    #[serde(default)]
    pub burn_end_s: f64,
    /// N2O loaded (the KG50 fill reading at ignition, taken as all
    /// expelled), the fuel burnt (propellant consumed minus that) and their
    /// ratio. Estimates: absent when the masses do not support them.
    #[serde(default)]
    pub oxidizer_kg: Option<f64>,
    #[serde(default)]
    pub fuel_kg: Option<f64>,
    #[serde(default)]
    pub of_ratio: Option<f64>,
    pub chamber: Option<Chamber>,
    pub coverage: Coverage,
    pub quality_flags: Vec<Flag>,
    pub kg1000_impulse_ns: f64,
    pub kg50_term_ns: f64,
    pub startup_fill_impulse_ns: f64,
    pub archive_id: Option<String>,
    /// Ox tank pressure (psig) from the ignition reference, 0.1 s bin medians: the motor fit uses it.
    #[serde(default)]
    pub tank_curve: Vec<[f64; 2]>,
    /// Chamber pressure (psig) from the ignition reference, 0.1 s bin medians, when the PT read.
    #[serde(default)]
    pub chamber_curve: Vec<[f64; 2]>,
    /// The hybrid motor model's prediction for this fill and tank pressure, for the overlay.
    #[serde(default)]
    pub predicted: Option<Predicted>,
    /// Why there is no prediction (no fill reading, no tank pressure, the motor setup's refusal, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_unavailable: Option<String>,
    /// The recording's motor setup (provider, motor file, grain): the capture's stamp, else the station's setup
    /// for the recording's purpose, as the bundle's review inputs carry it (`motor_setup.rs`); absent when the
    /// bundle has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motor_setup: Option<motor_setup::Setup>,
    /// A thrust load cell was over range (beyond the ADC's full scale) for
    /// longer than can be bridged inside the burn: the impulse is a lower
    /// bound (above +full scale) or unknown there.
    #[serde(default)]
    pub impulse_lower_bound: bool,
    /// Why the report lacks a part of the burn (the data ended during it),
    /// for the top of the report: then `total_impulse_ns`, `burn_time_s` and
    /// `peak_thrust_n` are lower bounds, the curve stops at the last reading,
    /// nothing after the burn is given, and the burn never serves the motor
    /// fit (`impulse_lower_bound`). Absent: the whole burn was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incomplete: Option<String>,
    /// Total over-range time of the thrust load cells inside the analysed
    /// window that was not bridged, s.
    #[serde(default)]
    pub over_range_gap_s: f64,
    /// Highest ox tank pressure from 1.5 s before the ignition reference to
    /// the end of the burn (0.1 s medians), psig.
    #[serde(default)]
    pub tank_psi_max: Option<f64>,
    /// The burn's phases (`phases.rs`, a GroundStation26 copy).
    #[serde(default)]
    pub phases: Option<phases::BurnPhases>,
    /// The conditions at the fire.
    #[serde(default)]
    pub environment: Environment,
    /// Which tank PT `tank_curve` and the tank values come from, and why.
    #[serde(default)]
    pub tank_pressure_source: Option<tank_source::TankSource>,
    /// The other tank PT (`tank_pressure_source.secondary`), 0.1 s bin medians.
    #[serde(default)]
    pub tank_secondary_curve: Vec<[f64; 2]>,
    /// Which chamber PT `chamber`, `chamber_curve` and the chamber flags come
    /// from, and why.
    #[serde(default)]
    pub chamber_pressure_source: Option<chamber_source::ChamberSource>,
    /// The other chamber PT (`chamber_pressure_source.secondary`), 0.1 s bin
    /// medians.
    #[serde(default)]
    pub chamber_secondary_curve: Vec<[f64; 2]>,
    /// No KG50 data (an HTFP without a calibrated 50 kg cell): the thrust is
    /// g·KG1000 alone, and the fill reading, propellant consumed, Isp, O/F and
    /// the model prediction are absent (flag `kg50_absent` says why).
    #[serde(default)]
    pub kg50_absent: bool,
    /// Which data source each trace came from.
    #[serde(default)]
    pub trace_sources: TraceSources,
    /// Where the measured thrust comes from (`load_cell`) and its label.
    #[serde(default)]
    pub measured_thrust_source: String,
    #[serde(default)]
    pub measured_thrust_label: String,
    /// The model prediction against the measured burn, with the error.
    #[serde(default)]
    pub comparison: Vec<ComparisonRow>,
    /// Per channel: the rows each source supplied, the effective sample rate
    /// and the gaps no source covers (`channels.rs`).
    #[serde(default)]
    pub channels: Vec<channels::ChannelRecord>,
    /// Load-cell readings marked unreliable for this fire in the fire archive
    /// and left out (`marks.rs`, flag `readings_marked_unreliable`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreliable_readings: Vec<marks::UnreliableReadings>,
}

/// GroundStation26 `motor_prediction::ComparisonRow`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComparisonRow {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub predicted: Option<f64>,
    pub measured: Option<f64>,
    /// measured − predicted.
    pub error: Option<f64>,
    pub error_pct: Option<f64>,
}

fn round_to(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k
}

/// GroundStation26 `motor_prediction::measured::comparison_row`.
pub(crate) fn comparison_row(
    id: &str,
    label: &str,
    unit: &str,
    predicted: Option<f64>,
    measured: Option<f64>,
) -> ComparisonRow {
    let error = match (predicted, measured) {
        (Some(p), Some(m)) => Some(m - p),
        _ => None,
    };
    let digits = if unit == "s" { 2 } else { 0 };
    ComparisonRow {
        id: id.into(),
        label: label.into(),
        unit: unit.into(),
        predicted: predicted.map(|x| round_to(x, digits)),
        measured: measured.map(|x| round_to(x, digits)),
        error: error.map(|x| round_to(x, digits)),
        error_pct: match (error, predicted) {
            (Some(e), Some(p)) if p.abs() > 1e-9 => Some(round_to(100.0 * e / p, 1)),
            _ => None,
        },
    }
}

impl BurnReport {
    /// GroundStation26 `compute`'s `.with_motor_setup(review_setup(stamp, purpose))`: the setup set by
    /// `motor_setup::use_station` (the bundle's review inputs), if any.
    pub(crate) fn with_current_motor_setup(self) -> Self {
        match motor_setup::current_setup() {
            Some(setup) => self.with_motor_setup(setup),
            None => self,
        }
    }

    /// GroundStation26 `BurnReport::with_motor_setup`: stamps the motor setup
    /// and flags a prediction made with another provider, motor file version
    /// or grain (`motor_setup_mismatch`).
    pub(crate) fn with_motor_setup(mut self, setup: motor_setup::Setup) -> Self {
        const CODE: &str = "motor_setup_mismatch";
        self.quality_flags.retain(|f| f.code != CODE);
        self.flags.retain(|c| c != CODE);
        if let Some(why) = self
            .predicted
            .as_ref()
            .and_then(|p| motor_setup::mismatch(&setup, p))
        {
            self.quality_flags.push(Flag::new(CODE, "warn", why));
            self.flags.push(CODE.into());
        }
        self.motor_setup = Some(setup);
        self
    }

    /// GroundStation26 `BurnReport::with_comparison`: the measured-thrust
    /// label and the prediction against the measured burn.
    pub(crate) fn with_comparison(mut self) -> Self {
        // A lower bound is no measurement to hold a prediction against.
        let whole = |v: f64| self.incomplete.is_none().then_some(v);
        self.measured_thrust_source = "load_cell".into();
        self.measured_thrust_label = if self.kg50_absent {
            "Measured: 1000 kg thrust cell (KG1000 alone)".into()
        } else {
            "Measured: load cells (KG1000 and the KG50 unloading)".into()
        };
        let Some(p) = &self.predicted else {
            self.comparison = Vec::new();
            return self;
        };
        let ph = self.phases.as_ref();
        self.comparison = vec![
            comparison_row(
                "total_impulse_ns",
                "Total impulse",
                "N·s",
                Some(p.impulse_ns),
                whole(self.total_impulse_ns),
            ),
            comparison_row(
                "burn_time_s",
                "Burn time",
                "s",
                Some(p.burn_time_s),
                whole(self.burn_time_s),
            ),
            comparison_row(
                "liquid_burn_s",
                "Liquid burn",
                "s",
                p.liquid_burn_s,
                ph.and_then(|x| x.liquid_burn_s),
            ),
            comparison_row(
                "vapour_burn_s",
                "Vapour burn",
                "s",
                p.vapor_burn_s,
                ph.and_then(|x| x.vapor_burn_s),
            ),
            comparison_row(
                "transition_s",
                "Liquid → vapour (from ignition)",
                "s",
                p.transition_s,
                ph.and_then(|x| Some(x.transition_s? - x.ignition_s?)),
            ),
            comparison_row(
                "peak_thrust_n",
                "Peak thrust",
                "N",
                Some(p.peak_thrust_n),
                whole(self.peak_thrust_n),
            ),
        ];
        self
    }
}

/// GroundStation26 `model_learning::burn_phases`: the model burn's liquid and
/// vapour burn times, s (ignition and burnout at 5 % of peak thrust).
fn model_phases(burn: &super::hybrid::Burn) -> Option<(f64, f64)> {
    let s = &burn.samples;
    let peak = s.iter().map(|x| x.thrust).fold(0.0, f64::max);
    let on = s.iter().find(|x| x.thrust >= 0.05 * peak)?.t;
    let off = s.iter().rev().find(|x| x.thrust >= 0.05 * peak)?.t;
    let liquid_end = burn.summary.liquid_end_s;
    (peak > 0.0 && liquid_end > on && off >= liquid_end)
        .then(|| (liquid_end - on, off - liquid_end))
}

/// GroundStation26 `burn_report::Environment`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    pub fill_kg: Option<f64>,
    pub tank_psi_at_ignition: Option<f64>,
    pub n2o_temp_c: Option<f64>,
    pub n2o_temp_source: Option<String>,
    pub ambient_c: Option<f64>,
    pub ambient_pa: Option<f64>,
    pub ambient_source: Option<String>,
}

impl Environment {
    /// The fill and N2O state from a report's own values.
    pub(crate) fn from_burn(fill_kg: Option<f64>, tank_psig: Option<f64>) -> Self {
        let n2o = tank_psig.filter(|p| *p > 20.0).map(|p| {
            use super::hybrid;
            ((hybrid::tsat((p + 14.696) * hybrid::PSI) - 273.15) * 10.0).round() / 10.0
        });
        Self {
            fill_kg,
            tank_psi_at_ignition: tank_psig,
            n2o_temp_c: n2o,
            n2o_temp_source: n2o.map(|_| "saturation".into()),
            ..Default::default()
        }
    }
}

/// GroundStation26 `burn_report::detect_phases`.
pub(crate) fn detect_phases(
    curve: &[[f64; 2]],
    tank: &[[f64; 2]],
    chamber: &[[f64; 2]],
    thrust_trusted: bool,
) -> phases::BurnPhases {
    phases::detect(
        &phases::Channels {
            thrust: if thrust_trusted { curve } else { &[] },
            tank,
            chamber,
            valve_open_s: Some(0.0),
        },
        &phases::Params::default(),
    )
}

/// An over-range stretch this short is bridged by the curve (its samples are
/// left out and the neighbours carry the curve): at most this many samples
/// and this long. 2 samples / 5 ms at the DAQ's 1 kHz raw rate is a quarter
/// of the 20 ms publish bin and far below the motor's ~100 ms thrust rise,
/// so leaving it out changes the impulse by well under 0.1 %; anything
/// longer can hide the thrust peak and is reported as a gap instead.
pub(crate) const OVER_RANGE_BRIDGE_MAX_SAMPLES: usize = 2;
pub(crate) const OVER_RANGE_BRIDGE_MAX_MS: i64 = 5;

/// One over-range stretch of a channel: consecutive over-range samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OverRangeGap {
    pub start_ms: i64,
    pub end_ms: i64,
    pub samples: usize,
    pub low: bool,
}

impl OverRangeGap {
    pub(crate) fn bridged(&self) -> bool {
        self.samples <= OVER_RANGE_BRIDGE_MAX_SAMPLES
            && self.end_ms - self.start_ms <= OVER_RANGE_BRIDGE_MAX_MS
    }
}

/// Over-range stretches of a time-sorted series whose over-range samples are
/// ±Inf markers.
pub(crate) fn over_range_gaps(series: &[Sample]) -> Vec<OverRangeGap> {
    let mut gaps: Vec<OverRangeGap> = Vec::new();
    let mut open = false;
    for s in series {
        if s.value.is_infinite() {
            match gaps.last_mut() {
                Some(gap) if open => {
                    gap.end_ms = s.t_ms;
                    gap.samples += 1;
                    gap.low |= s.value < 0.0;
                }
                _ => gaps.push(OverRangeGap {
                    start_ms: s.t_ms,
                    end_ms: s.t_ms,
                    samples: 1,
                    low: s.value < 0.0,
                }),
            }
            open = true;
        } else {
            open = false;
        }
    }
    gaps
}

/// The motor provider's prediction of a burn (GroundStation26 `burn_report::Predicted`): offline, only the
/// hybrid motor model a bundle of an earlier station carries (docs/hybrid-motor-model.md section 7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Predicted {
    pub model: String,
    pub grain: String,
    pub fill_kg: f64,
    pub tank_c: f64,
    pub impulse_ns: f64,
    pub burn_time_s: f64,
    pub peak_thrust_n: f64,
    /// (t s, thrust N), (t s, tank psig), (t s, chamber psig) every 0.05 s.
    pub curve: Vec<[f64; 2]>,
    pub tank_curve: Vec<[f64; 2]>,
    pub chamber_curve: Vec<[f64; 2]>,
    /// The model's liquid and vapour burn times and the liquid→vapour
    /// transition from ignition (thrust 5 % of peak), s.
    #[serde(default)]
    pub liquid_burn_s: Option<f64>,
    #[serde(default)]
    pub vapor_burn_s: Option<f64>,
    #[serde(default)]
    pub transition_s: Option<f64>,
    /// `flightforge` or `built-in`, and its label ("FlightForge 0.1.0", "Built-in model"). Absent in reports saved
    /// before providers existed (the built-in model) and in the bundle model's predictions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_label: Option<String>,
    /// The motor file burned and the SHA-256 that identifies its version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motor_file: Option<motor_setup::MotorFile>,
    /// Where `grain` came from: `record`, `setting` or `motor_file_default`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain_source: Option<String>,
}

/// The calibrated model's burn for a fill reading and an ignition tank pressure (saturated N2O), or why there is
/// none (the station's words).
pub(crate) fn predict(fill_kg: f64, tank_psig: f64, ambient_pa: f64) -> Result<Predicted, String> {
    use super::hybrid;
    if !(tank_psig > 20.0) {
        return Err("No tank pressure at ignition for a prediction.".into());
    }
    let tank_c = hybrid::tsat((tank_psig + 14.696) * hybrid::PSI) - 273.15;
    predict_for(fill_kg, tank_c, 0.0, None, ambient_pa)
}

/// The calibrated model's burn for archived conditions: fill reading, tank temperature, supercharge and grain
/// (None = the spec's fire grain), or why there is none.
///
/// The station asks its motor provider for the recording's purpose (GroundStation26
/// `motor_provider::predict_with_purpose`); offline only a bundle of an earlier station has a model. Without it:
/// why the station's provider could not predict for that purpose at export (`prediction_refusal`, the provider's
/// own answer), else [`NEEDS_STATION`].
pub(crate) fn predict_for(
    fill_kg: f64,
    tank_c: f64,
    supercharge_psig: f64,
    grain: Option<&str>,
    ambient_pa: f64,
) -> Result<Predicted, String> {
    use super::hybrid;
    if !(fill_kg > 0.1 && tank_c.is_finite() && ambient_pa > 0.0) {
        return Err("No fill reading or tank state for a prediction.".into());
    }
    // Without the model: the measured burn with no predicted curve, as the station answers.
    let Some(model) = MODEL.with(|m| m.borrow().clone()) else {
        return Err(motor_setup::prediction_refusal().unwrap_or_else(|| NEEDS_STATION.into()));
    };
    let grain = grain
        .filter(|g| model.spec["grains"].get(*g).is_some())
        .unwrap_or(model.fire_grain());
    let p = hybrid::Params::from_spec(&model.spec, Some(grain), true)?;
    let b = hybrid::simulate(
        &p,
        &model.data,
        fill_kg,
        tank_c,
        supercharge_psig,
        ambient_pa,
        0.01,
    );
    let pick = |f: &dyn Fn(&hybrid::Sample) -> f64| -> Vec<[f64; 2]> {
        b.samples
            .iter()
            .step_by(5)
            .map(|s| {
                [
                    (s.t * 1000.0).round() / 1000.0,
                    (f(s) * 10.0).round() / 10.0,
                ]
            })
            .collect()
    };
    let phases = model_phases(&b);
    let r2 = |x: f64| (x * 100.0).round() / 100.0;
    Ok(Predicted {
        liquid_burn_s: phases.map(|p| r2(p.0)),
        vapor_burn_s: phases.map(|p| r2(p.1)),
        transition_s: phases.map(|p| r2(p.0)),
        model: "hybrid_motor (calibrated)".into(),
        grain: grain.into(),
        fill_kg,
        tank_c,
        impulse_ns: b.summary.impulse_ns,
        burn_time_s: b.summary.burn_time_s,
        peak_thrust_n: b.summary.peak_thrust_n,
        curve: pick(&|s| s.thrust),
        tank_curve: pick(&|s| s.p_tank / hybrid::PSI - 14.696),
        chamber_curve: pick(&|s| (s.pc - ambient_pa) / hybrid::PSI),
        provider: None,
        provider_label: None,
        motor_file: None,
        grain_source: None,
    })
}

/// `predicted_unavailable` of a window whose burn the station would predict with its motor provider: a bundle
/// carries no motor model (docs/replay-bundle.md, "Review of a custom window").
pub(crate) const NEEDS_STATION: &str = "The motor prediction of a custom window needs the station: a replay bundle carries no motor model.";

/// 0.1 s bin medians of (t, value) from 0 to `end` s.
fn binned(points: &[(f64, f64)], end: f64) -> Vec<[f64; 2]> {
    let mut bins: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    for (t, v) in points {
        if *t >= 0.0 && *t < end {
            bins.entry((*t / 0.1) as i64).or_default().push(*v);
        }
    }
    bins.into_iter()
        .filter_map(|(i, v)| {
            Some([
                ((i as f64 + 0.5) * 0.1 * 100.0).round() / 100.0,
                (median(v)? * 10.0).round() / 10.0,
            ])
        })
        .collect()
}

/// The four channels, on network time, with provenance.
#[derive(Clone, Debug, Default)]
pub(crate) struct Inputs {
    pub channels: HashMap<Channel, Vec<Sample>>,
    /// The station's raw load-cell rows (`KG1000` / `KG50` from the DAQ,
    /// ADC-pin volts) by source time: they give the capture's own volts-to-kg
    /// calibration ([`merge::VoltsMap`]) for DAQ SD volts records.
    pub telemetry_volts: HashMap<Channel, Vec<(i64, f64)>>,
    /// The calibration used for each channel's DAQ SD volts records.
    pub volts_maps: HashMap<Channel, merge::VoltsMap>,
    /// DAQ SD volts records left out because no linear station calibration
    /// could be fitted from the capture.
    pub volts_unmapped: HashMap<Channel, usize>,
    /// Main valve open (VB VALVE_STATE valve 0) times seen.
    pub valve_open_ms: Vec<i64>,
    /// An external board's (HTFP) tank PT: a second tank source.
    pub htfp_tank: Vec<Sample>,
    /// The external board's file says its PT is not the tank PT.
    pub htfp_tank_disabled: bool,
    /// An external board's (HTFP) chamber PT: a second chamber source.
    pub htfp_chamber: Vec<Sample>,
    /// The external board's file says its PT is not the chamber PT.
    pub htfp_chamber_disabled: bool,
    /// Valve Board tank PT sensor fault reports (F/S/I warnings) seen, network ms.
    pub vb_sensor_faults: Vec<i64>,
    /// The HTFP live stream's samples (`HTFP_LIVE`) per channel, held apart
    /// until [`Inputs::resolve_live`].
    pub htfp_live: HashMap<Channel, Vec<Sample>>,
    /// `HTFP_LIVE` rows without a KG50 value were seen (`kg50_absent`).
    pub htfp_live_kg50_missing: bool,
    /// An HTFP SD launch file with rows is merged: it replaces the live stream.
    pub htfp_sd_merged: bool,
    /// Why the HTFP SD file's KG50 counts as absent (`kg50_absent=1`, or no
    /// `kg50_v` rows), for the `kg50_absent` flag.
    pub kg50_absent_note: Option<String>,
    /// The load the DAQ's 1000 kg cell is rated for (kg), and the HTFP's
    /// (station parameters `kg1000_rated_kg`, `htfp_kg1000_rated_kg`). A
    /// reading above its cell's rating is left out and named; None: not
    /// known, no reading is left out for its height.
    pub kg1000_rated_kg: Option<f64>,
    pub htfp_kg1000_rated_kg: Option<f64>,
    /// The KG1000 spike test's share and floor (station parameters
    /// `kg1000_spike_ratio`, `kg1000_spike_floor_kg`); None: the defaults in
    /// [`thrust::Config`].
    pub kg1000_spike_ratio: Option<f64>,
    pub kg1000_spike_floor_kg: Option<f64>,
    /// The fire archive's marks of unreliable readings (`marks.rs`): those of
    /// the record whose ignition matches the burn's are applied.
    pub marks: Vec<marks::FireMarks>,
}

impl Inputs {
    fn series(&self, channel: Channel) -> &[Sample] {
        self.channels
            .get(&channel)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    /// The ratings of both 1000 kg cells as the station's parameters said at
    /// export (GroundStation26: as they say now; `motor_setup::kg1000_ratings`).
    pub(crate) fn set_station_ratings(&mut self) {
        (self.kg1000_rated_kg, self.htfp_kg1000_rated_kg) = motor_setup::kg1000_ratings();
        (self.kg1000_spike_ratio, self.kg1000_spike_floor_kg) = motor_setup::kg1000_spike_test();
        self.marks = motor_setup::fire_marks();
    }
    /// The thrust extraction's settings for these inputs: no upper end (the
    /// readings above a rating come marked +∞), the spike test's share and
    /// floor from the station's parameters.
    pub(crate) fn thrust_config(&self) -> thrust::Config {
        let d = thrust::Config::default();
        thrust::Config {
            kg1000_valid: (d.kg1000_valid.0, f64::INFINITY),
            spike_ratio: self.kg1000_spike_ratio.unwrap_or(d.spike_ratio),
            spike_floor_kg: self.kg1000_spike_floor_kg.unwrap_or(d.spike_floor_kg),
            ..d
        }
    }
    /// [`Inputs::thrust_config`] for the burn with ignition reference `t0`:
    /// with the KG1000 spans marked unreliable for that fire.
    pub(crate) fn thrust_config_at(&self, t0: i64) -> thrust::Config {
        let marks = marks::for_burn(&self.marks, t0);
        thrust::Config {
            marked_kg1000: marks::spans(&marks, marks::KG1000),
            ..self.thrust_config()
        }
    }
    /// The rated load of the 1000 kg cell a reading came from.
    pub(crate) fn kg1000_rating(&self, source: Source) -> Option<f64> {
        match source {
            Source::HtfpSd | Source::HtfpLive => self.htfp_kg1000_rated_kg,
            _ => self.kg1000_rated_kg,
        }
    }
    /// The KG1000 readings: finite and not above their cell's rating.
    fn kg1000_readings(&self) -> Vec<Sample> {
        self.series(Channel::Kg1000)
            .iter()
            .filter(|s| {
                s.value.is_finite() && self.kg1000_rating(s.source).is_none_or(|r| s.value <= r)
            })
            .copied()
            .collect()
    }
    /// Adds one station telemetry row (any type; others are ignored).
    /// `values` may carry ±Inf over-range markers (TelemetryRow::marked_values).
    pub(crate) fn push_gs(
        &mut self,
        t_ms: i64,
        data_type: &str,
        sender: &str,
        values: &[Option<f64>],
    ) {
        if data_type == "VALVE_STATE" && sender == "VB" {
            if values.first().copied().flatten() == Some(1.0) {
                self.valve_open_ms.push(t_ms);
            }
            return;
        }
        if data_type == merge::HTFP_LIVE_TYPE && sender == merge::HTFP_LIVE_SENDER {
            for (channel, i) in merge::HTFP_LIVE_INDEX {
                match values.get(i).copied().flatten().filter(|v| v.is_finite()) {
                    Some(value) => self.htfp_live.entry(channel).or_default().push(Sample {
                        t_ms,
                        value,
                        source: Source::HtfpLive,
                    }),
                    None if channel == Channel::Kg50 => self.htfp_live_kg50_missing = true,
                    None => {}
                }
            }
            return;
        }
        if sender == "DAQ" {
            let raw = match data_type {
                "KG1000" => Some(Channel::Kg1000),
                "KG50" => Some(Channel::Kg50),
                _ => None,
            };
            if let Some(channel) = raw {
                if let Some(v) = values.first().copied().flatten().filter(|v| v.is_finite()) {
                    self.telemetry_volts
                        .entry(channel)
                        .or_default()
                        .push((t_ms, v));
                }
                return;
            }
        }
        let Some(channel) = Channel::from_gs(data_type, sender) else {
            return;
        };
        // ±Inf is kept as the over-range marker (compute() never integrates it).
        if let Some(value) = values.first().copied().flatten().filter(|v| !v.is_nan()) {
            self.channels.entry(channel).or_default().push(Sample {
                t_ms,
                value,
                source: Source::GsTelemetry,
            });
        }
    }
    /// Folds the HTFP live stream in: its load cells as the lowest-priority
    /// source (filling only what every other source leaves uncovered), its PT
    /// as the HTFP tank or chamber trace. Nothing when an HTFP SD launch file
    /// is merged: the file replaces the live stream. Idempotent.
    pub(crate) fn resolve_live(&mut self) {
        let live = std::mem::take(&mut self.htfp_live);
        if self.htfp_sd_merged || live.is_empty() {
            return;
        }
        for channel in Channel::ALL {
            let Some(mut samples) = live.get(&channel).cloned() else {
                continue;
            };
            samples.sort_by_key(|s| s.t_ms);
            match channel {
                Channel::Tank => self.htfp_tank.extend(samples),
                Channel::Chamber => self.htfp_chamber.extend(samples),
                _ => {
                    let current = self.channels.remove(&channel).unwrap_or_default();
                    let merged = merge::merge(&current, &samples);
                    if !merged.is_empty() {
                        self.channels.insert(channel, merged);
                    }
                }
            }
        }
        self.htfp_tank.sort_by_key(|s| s.t_ms);
        self.htfp_chamber.sort_by_key(|s| s.t_ms);
        // The live PT carries one role: a chamber trace is no tank PT, and
        // the other way round.
        let (tank, chamber) = (
            live.contains_key(&Channel::Tank),
            live.contains_key(&Channel::Chamber),
        );
        self.htfp_tank_disabled |= chamber && !tank;
        self.htfp_chamber_disabled |= tank && !chamber;
    }
    /// Merges DAQ SD rows in, per channel, keeping the preferred source.
    pub(crate) fn merge_daq(&mut self, rows: Vec<(Channel, Sample)>) {
        let mut daq: HashMap<Channel, Vec<Sample>> = HashMap::new();
        for (channel, sample) in rows {
            daq.entry(channel).or_default().push(sample);
        }
        for channel in Channel::ALL {
            let gs = self.channels.remove(&channel).unwrap_or_default();
            let (volts, mut sd): (Vec<Sample>, Vec<Sample>) = daq
                .remove(&channel)
                .unwrap_or_default()
                .into_iter()
                .partition(|s| s.source == Source::DaqSdVolts);
            if !volts.is_empty() {
                let raw = self
                    .telemetry_volts
                    .get(&channel)
                    .map_or(&[][..], Vec::as_slice);
                match merge::VoltsMap::fit(raw, &gs) {
                    Some(map) => {
                        self.volts_maps.insert(channel, map);
                        sd.extend(volts.into_iter().map(|s| Sample {
                            value: map.apply(s.value),
                            source: Source::DaqSd,
                            ..s
                        }));
                    }
                    None => {
                        *self.volts_unmapped.entry(channel).or_default() += volts.len();
                    }
                }
            }
            let merged = if channel.preferred() == Source::DaqSd {
                merge::merge(&sd, &gs)
            } else {
                merge::merge(&gs, &sd)
            };
            if !merged.is_empty() {
                self.channels.insert(channel, merged);
            }
        }
    }
}

fn median(mut xs: Vec<f64>) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    Some(xs[xs.len() / 2])
}

#[derive(Clone)]
pub(crate) struct Meta {
    pub id: String,
    pub capture_id: Option<String>,
    pub capture_label: String,
    pub mode: String,
    pub simulated: bool,
    pub created_ms: i64,
}

/// Computes a report from the merged channels.
pub(crate) fn compute(inputs: &Inputs, meta: Meta) -> Result<BurnReport, String> {
    let resolved;
    let inputs = if inputs.htfp_live.is_empty() {
        inputs
    } else {
        resolved = {
            let mut copy = inputs.clone();
            copy.resolve_live();
            copy
        };
        &resolved
    };
    let (t0, ignition_source) = ignition(inputs).ok_or_else(|| {
        // Only the cells tell a fire from a valve test.
        let blind = inputs.series(Channel::Kg50).is_empty() && inputs.kg1000_readings().is_empty();
        if blind && !inputs.valve_open_ms.is_empty() {
            NO_LOAD_CELLS
        } else {
            NO_BURN
        }
    })?;
    // Over-range samples (±Inf markers) never enter the curve: a short
    // stretch is bridged by its neighbours, a longer one is a reported gap.
    let rel = |channel: Channel| -> Vec<(f64, f64)> {
        let mut v: Vec<(f64, f64)> = inputs
            .series(channel)
            .iter()
            .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS && s.value.is_finite())
            .map(|s| ((s.t_ms - t0) as f64 / 1000.0, s.value))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    };
    let gaps = |channel: Channel| -> Vec<OverRangeGap> {
        let mut series: Vec<Sample> = inputs
            .series(channel)
            .iter()
            .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS)
            .copied()
            .collect();
        series.sort_by_key(|s| s.t_ms);
        over_range_gaps(&series)
    };
    // KG1000 readings above their cell's rated load are not trusted: they go
    // to the curve as rails (+∞), left out like a clamp.
    let kg1000: Vec<(f64, f64, Option<f64>)> = {
        let mut v: Vec<(f64, f64, Option<f64>)> = inputs
            .series(Channel::Kg1000)
            .iter()
            .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS && s.value.is_finite())
            .map(|s| {
                let rated = inputs.kg1000_rating(s.source).filter(|r| s.value > *r);
                ((s.t_ms - t0) as f64 / 1000.0, s.value, rated)
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    };
    let above_rating = overloads(&kg1000);
    let kg1000: Vec<(f64, f64)> = kg1000
        .iter()
        .map(|&(t, v, above)| (t, if above.is_some() { f64::INFINITY } else { v }))
        .collect();
    // Readings marked unreliable for this fire (marks.rs) are left out.
    let unreliable_readings = marks::for_burn(&inputs.marks, t0);
    let kg50_marked = marks::spans(&unreliable_readings, marks::KG50);
    let mut kg50 = rel(Channel::Kg50);
    kg50.retain(|p| !marks::marked(&kg50_marked, p.0));
    if kg50.is_empty() && kg1000.is_empty() {
        return Err(NO_LOAD_CELLS.into());
    }
    let cfg = inputs.thrust_config_at(t0);
    let thrust = thrust::extract(&kg1000, &kg50, &cfg)?;
    let incomplete = (!thrust.incomplete.is_empty()).then(|| {
        format!(
            "Not the whole burn was recorded: {}. Total impulse, burn time and peak thrust are at least the values shown.",
            thrust.incomplete.join("; ")
        )
    });
    // First: it decides how everything below is read.
    let mut flags: Vec<Flag> = incomplete
        .iter()
        .map(|why| Flag::new(INCOMPLETE, "bad", why.clone()))
        .chain(thrust.flags.clone())
        .chain(marks::flag(
            &unreliable_readings,
            marks::not_applied(&inputs.marks, t0),
            |channel| {
                let series = if channel == marks::KG50 {
                    rel(Channel::Kg50)
                } else {
                    kg1000.clone()
                };
                series
                    .iter()
                    .map(|p| p.0)
                    .filter(|t| *t >= -1.0 && *t <= cfg.end_s)
                    .collect()
            },
        ))
        .collect();
    let kg50_absent = thrust.kg50_absent;
    if kg50_absent {
        let why = inputs.kg50_absent_note.clone().unwrap_or_else(|| {
            if inputs.htfp_live_kg50_missing {
                "the HTFP live stream has no KG50 (kg50_absent)".into()
            } else {
                "no KG50 samples around the burn".into()
            }
        });
        flags.push(Flag::new(
            "kg50_absent",
            "warn",
            format!("{why}: the thrust is g·KG1000 alone (no KG50 unloading term); the fill reading, propellant consumed, Isp, O/F and the model prediction are unavailable"),
        ));
    }
    let mut impulse_lower_bound = incomplete.is_some();
    if let Some(&(first, _, rated)) = above_rating.first() {
        let highest = above_rating.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let in_burn = above_rating
            .iter()
            .any(|p| p.0 >= 0.0 && p.0 <= thrust.burn_end_s);
        impulse_lower_bound |= in_burn;
        flags.push(Flag::new(
            "kg1000_above_rating",
            if in_burn { "bad" } else { "warn" },
            format!(
                "The load on the 1000 kg cell rose above its rated {rated:.0} kg: {} reading(s) above it were left out (highest {highest:.0} kg, first at T{first:+.2} s) because above its rating the cell's reading is not trusted (Settings > Ground Station, load cells){}",
                above_rating.len(),
                if in_burn { "; the total impulse and the peak thrust are lower bounds" } else { "" }
            ),
        ));
    }
    let mut over_range_gap_ms = 0i64;
    for (channel, name) in [(Channel::Kg1000, "KG1000"), (Channel::Kg50, "KG50")] {
        let gaps = gaps(channel);
        let bridged = gaps.iter().filter(|g| g.bridged()).count();
        if bridged > 0 {
            flags.push(Flag::new(
                &format!("{}_over_range_bridged", name.to_lowercase()),
                "info",
                format!("{name} was over range in {bridged} short stretch(es) (at most {OVER_RANGE_BRIDGE_MAX_SAMPLES} samples / {OVER_RANGE_BRIDGE_MAX_MS} ms each); the curve bridges them"),
            ));
        }
        let open: Vec<&OverRangeGap> = gaps.iter().filter(|g| !g.bridged()).collect();
        if !open.is_empty() {
            let ms: i64 = open.iter().map(|g| (g.end_ms - g.start_ms).max(1)).sum();
            over_range_gap_ms += ms;
            let high = open.iter().any(|g| !g.low);
            impulse_lower_bound |= high;
            let first = (open[0].start_ms - t0) as f64 / 1000.0;
            flags.push(Flag::new(
                &format!("{}_over_range", name.to_lowercase()),
                "bad",
                format!(
                    "{name} over range (beyond the ADC full scale) for {:.3} s in {} gap(s) from T{first:+.2} s: no data there{}",
                    ms as f64 / 1000.0,
                    open.len(),
                    if high { "; the total impulse is a lower bound" } else { "" }
                ),
            ));
        }
    }
    // One chamber PT per fire: the DAQ's when installed and healthy, else
    // the HTFP's (role chamber); the other is kept as the secondary trace.
    let with_markers = |series: &[Sample]| -> Vec<(f64, f64)> {
        let mut v: Vec<(f64, f64)> = series
            .iter()
            .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS && !s.value.is_nan())
            .map(|s| ((s.t_ms - t0) as f64 / 1000.0, s.value))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    };
    let chamber_choice = chamber_source::select(
        &with_markers(inputs.series(Channel::Chamber)),
        &with_markers(&inputs.htfp_chamber),
        inputs.htfp_chamber_disabled,
        thrust.burn_end_s,
    );
    let (chamber_series, secondary_chamber_series) =
        if chamber_choice.source == chamber_source::HTFP {
            (&inputs.htfp_chamber[..], inputs.series(Channel::Chamber))
        } else {
            (inputs.series(Channel::Chamber), &inputs.htfp_chamber[..])
        };
    let finite = |series: &[Sample]| -> Vec<(f64, f64)> {
        with_markers(series)
            .into_iter()
            .filter(|(_, v)| v.is_finite())
            .collect()
    };
    let chamber_secondary_curve = if chamber_choice.secondary.is_some() {
        binned(&finite(secondary_chamber_series), 12.0)
    } else {
        Vec::new()
    };
    if chamber_choice.source == chamber_source::HTFP {
        flags.push(Flag::new(
            "chamber_pt_htfp",
            "info",
            format!("chamber pressure from the HTFP: {}", chamber_choice.reason),
        ));
    } else if chamber_choice.chamber_pt_suspect {
        flags.push(Flag::new(
            "chamber_pt_suspect",
            "info",
            format!("chamber pressure: {}", chamber_choice.reason),
        ));
    }
    let chamber_gaps = {
        let mut series: Vec<Sample> = chamber_series
            .iter()
            .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS)
            .copied()
            .collect();
        series.sort_by_key(|s| s.t_ms);
        over_range_gaps(&series)
    };
    if !chamber_gaps.is_empty() {
        let ms: i64 = chamber_gaps
            .iter()
            .map(|g| (g.end_ms - g.start_ms).max(1))
            .sum();
        flags.push(Flag::new(
            "chamber_over_range",
            "bad",
            format!(
                "chamber PT over range for {:.3} s (overpressure or sensor fault): its peak is a lower bound",
                ms as f64 / 1000.0
            ),
        ));
    }
    // One tank PT per fire: the Valve Board's when present and healthy,
    // else the HTFP's; the other is kept as the secondary trace.
    let vb_tank = rel(Channel::Tank);
    let htfp_tank: Vec<(f64, f64)> = inputs
        .htfp_tank
        .iter()
        .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS && s.value.is_finite())
        .map(|s| ((s.t_ms - t0) as f64 / 1000.0, s.value))
        .collect();
    let vb_faults = inputs
        .vb_sensor_faults
        .iter()
        .filter(|t| tank_source::fault_counts(**t, t0))
        .count();
    let tank_choice = tank_source::select(
        &vb_tank,
        &htfp_tank,
        vb_faults,
        inputs.htfp_tank_disabled,
        thrust.burn_end_s,
    );
    let (tank, secondary_tank) = if tank_choice.source == tank_source::HTFP {
        (htfp_tank, vb_tank)
    } else {
        (vb_tank, htfp_tank)
    };
    let tank_secondary_curve = if tank_choice.secondary.is_some() {
        binned(&secondary_tank, 12.0)
    } else {
        Vec::new()
    };
    if tank_choice.source == tank_source::HTFP {
        flags.push(Flag::new(
            "tank_pt_htfp",
            "info",
            format!("tank pressure from the HTFP: {}", tank_choice.reason),
        ));
    } else if tank_choice.tank_pt_suspect {
        flags.push(Flag::new(
            "tank_pt_suspect",
            "warn",
            format!("tank pressure: {}", tank_choice.reason),
        ));
    }
    let tank_at = median(
        tank.iter()
            .filter(|(t, _)| *t >= -1.5 && *t <= -0.05)
            .map(|p| p.1)
            .collect(),
    );
    let chamber_rel = finite(chamber_series);
    let chamber = (!chamber_rel.is_empty()).then(|| {
        let base = median(
            chamber_rel
                .iter()
                .filter(|(t, _)| *t < 0.0)
                .map(|p| p.1)
                .collect(),
        )
        .unwrap_or(0.0);
        let burn: Vec<f64> = chamber_rel
            .iter()
            .filter(|(t, _)| *t >= 0.0 && *t <= thrust.burn_end_s)
            .map(|p| p.1)
            .collect();
        let peak = burn.iter().copied().fold(f64::MIN, f64::max);
        let mean = if burn.is_empty() {
            0.0
        } else {
            burn.iter().sum::<f64>() / burn.len() as f64
        };
        let valid = !burn.is_empty() && peak - base > 5.0;
        Chamber {
            valid,
            peak_psi: (peak.max(0.0) * 10.0).round() / 10.0,
            mean_psi: (mean * 10.0).round() / 10.0,
        }
    });
    if chamber.as_ref().is_some_and(|c| !c.valid) {
        flags.push(Flag::new(
            "chamber_pt_invalid",
            "info",
            "chamber PT shows no pressure rise (disconnected or dead)",
        ));
    }
    let chamber_valid = chamber.as_ref().is_some_and(|c| c.valid);
    let tank_curve = binned(&tank, 12.0);
    let chamber_curve = if chamber_valid {
        binned(&chamber_rel, 12.0)
    } else {
        Vec::new()
    };
    let curve: Vec<[f64; 2]> = thrust.curve.iter().map(|(t, f)| [*t, *f]).collect();
    let thrust_trusted = !thrust.flags.iter().any(|f| f.code == "kg1000_no_load");
    let mut phases = detect_phases(&curve, &tank_curve, &chamber_curve, thrust_trusted);
    if incomplete.is_some() {
        phases = without_end(phases);
    }
    let tank_psi_max = {
        let mut bins: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
        for (t, v) in tank
            .iter()
            .filter(|(t, _)| *t >= -1.5 && *t <= thrust.burn_end_s.max(0.5))
        {
            bins.entry((*t / 0.1).floor() as i64).or_default().push(*v);
        }
        bins.into_values()
            .filter_map(median)
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
            .map(|p| (p * 10.0).round() / 10.0)
    };
    // Without KG50 there is no fill reading: nothing derived from it.
    let fill_kg = (!kg50_absent).then_some((thrust.kg50_pre_kg * 1000.0).round() / 1000.0);
    let fill_after_kg = (!kg50_absent && !thrust.kg50_post_unmeasured)
        .then_some((thrust.kg50_post_kg * 1000.0).round() / 1000.0);
    // The stand's ambient is not measured here: a standard 99 kPa site (the spec's test_ambient_pa).
    let prediction = match tank_at {
        _ if kg50_absent => Err("No fill reading (no 50 kg cell) for a prediction.".to_owned()),
        Some(p) => predict(thrust.kg50_pre_kg, p, 99_000.0),
        None => Err("No tank pressure at ignition for a prediction.".to_owned()),
    };
    let (predicted, predicted_unavailable) = match prediction {
        Ok(p) => (Some(p), None),
        Err(why) => (None, Some(why)),
    };
    let consumed = thrust.kg50_pre_kg - thrust.kg50_post_kg;
    let consumed = (fill_after_kg.is_some() && consumed > 0.05)
        .then_some((consumed * 1000.0).round() / 1000.0);
    let isp = consumed
        .filter(|_| incomplete.is_none())
        .map(|m| (thrust.total_impulse_ns / (m * thrust::G) * 10.0).round() / 10.0);
    let tank_end = median(
        tank.iter()
            .filter(|(t, _)| {
                incomplete.is_none() && *t >= thrust.burn_end_s && *t <= thrust.burn_end_s + 1.0
            })
            .map(|p| p.1)
            .collect(),
    );
    let (oxidizer, fuel, of_ratio) = if kg50_absent {
        (None, None, None)
    } else {
        split_propellant(thrust.kg50_pre_kg, consumed)
    };
    let count = |source: Source| {
        inputs
            .channels
            .values()
            .flatten()
            .filter(|s| s.source == source && (s.t_ms - t0).abs() <= POST_MS)
            .count()
    };
    let htfp_count = |source: Source| {
        count(source)
            + inputs
                .htfp_tank
                .iter()
                .chain(&inputs.htfp_chamber)
                .filter(|s| s.source == source && (s.t_ms - t0).abs() <= POST_MS)
                .count()
    };
    let htfp_rows = htfp_count(Source::HtfpSd);
    let htfp_live_rows = htfp_count(Source::HtfpLive);
    let coverage = Coverage {
        daq_sd: count(Source::DaqSd) > 0,
        gs_telemetry: count(Source::GsTelemetry) > 0,
        daq_rows: count(Source::DaqSd),
        gs_rows: count(Source::GsTelemetry),
        htfp_sd: htfp_rows > 0,
        htfp_rows,
        htfp_live: htfp_live_rows > 0,
        htfp_live_rows,
    };
    if !coverage.daq_sd && !coverage.htfp_sd {
        if coverage.htfp_live {
            flags.push(Flag::new("telemetry_only", "info", "computed from the station's live data alone (the HTFP live stream and any station telemetry); no DAQ or HTFP SD launch file has been merged yet"));
        } else {
            flags.push(Flag::new("telemetry_only", "info", "computed from the station telemetry alone; the DAQ SD launch file has not been merged yet"));
        }
    }
    let labels = |channel: Channel, series: &[Sample]| -> Vec<String> {
        let mut seen = [false; 4];
        let order = [
            Source::DaqSd,
            Source::HtfpSd,
            Source::GsTelemetry,
            Source::HtfpLive,
        ];
        for s in series
            .iter()
            .filter(|s| s.t_ms >= t0 - PRE_MS && s.t_ms <= t0 + POST_MS)
        {
            if let Some(i) = order.iter().position(|o| *o == s.source) {
                seen[i] = true;
            }
        }
        order
            .iter()
            .zip(seen)
            .filter(|(_, seen)| *seen)
            .map(|(source, _)| source.label(channel).to_owned())
            .collect()
    };
    let tank_series: &[Sample] = match tank_choice.source.as_str() {
        tank_source::HTFP => &inputs.htfp_tank,
        "none" => &[],
        _ => inputs.series(Channel::Tank),
    };
    let trace_sources = TraceSources {
        kg1000: labels(Channel::Kg1000, inputs.series(Channel::Kg1000)),
        kg50: labels(Channel::Kg50, inputs.series(Channel::Kg50)),
        tank: labels(Channel::Tank, tank_series),
        chamber: labels(Channel::Chamber, chamber_series),
    };
    let window = (t0 - PRE_MS, t0 + POST_MS);
    let burn_window = (t0, t0 + (thrust.burn_end_s.max(0.5) * 1000.0) as i64);
    let merged: [(Channel, &[Sample]); 4] = [
        (Channel::Kg1000, inputs.series(Channel::Kg1000)),
        (Channel::Kg50, inputs.series(Channel::Kg50)),
        // A tank PT judged absent (a long hole) is still recorded, with its gaps.
        (
            Channel::Tank,
            if tank_series.is_empty() {
                inputs.series(Channel::Tank)
            } else {
                tank_series
            },
        ),
        (Channel::Chamber, chamber_series),
    ];
    let (channel_records, gap_flag) = channels::for_report(&merged, t0, window, burn_window);
    flags.extend(gap_flag);
    for (channel, n) in &inputs.volts_unmapped {
        flags.push(Flag::new(
            "sd_volts_uncalibrated",
            "info",
            format!(
                "{n} DAQ SD {} rows recorded as volts were left out: the capture has no linear station calibration to convert them",
                channels::label(*channel)
            ),
        ));
    }
    if meta.simulated {
        flags.push(Flag::new(
            "simulated",
            "info",
            "Simulated data source (simulated firmware or flight sim): excluded from the motor fit by default",
        ));
    }
    let status = if coverage.daq_sd || coverage.htfp_sd {
        Status::Final
    } else {
        Status::Provisional
    };
    Ok(BurnReport {
        id: meta.id,
        capture_id: meta.capture_id,
        capture_label: meta.capture_label,
        status,
        simulated: meta.simulated,
        mode: meta.mode,
        created_ms: meta.created_ms,
        ignition_ms: t0,
        ignition_source: ignition_source.into(),
        total_impulse_ns: thrust.total_impulse_ns,
        burn_time_s: thrust.burn_time_s,
        peak_thrust_n: thrust.peak_thrust_n,
        average_thrust_n: thrust.average_thrust_n,
        impulse_sigma_ns: thrust.impulse_sigma_ns,
        flags: flags
            .iter()
            .filter(|f| f.severity != "info")
            .map(|f| f.code.clone())
            .collect(),
        curve,
        propellant_consumed_kg: consumed,
        isp_s: isp,
        fill_at_ignition_kg: fill_kg,
        fill_after_kg,
        tank_psi_at_ignition: tank_at.map(|p| (p * 10.0).round() / 10.0),
        tank_psi_end: tank_end.map(|p| (p * 10.0).round() / 10.0),
        burn_end_s: (thrust.burn_end_s * 1000.0).round() / 1000.0,
        oxidizer_kg: oxidizer,
        fuel_kg: fuel,
        of_ratio,
        chamber,
        coverage,
        quality_flags: flags,
        kg1000_impulse_ns: thrust.kg1000_impulse_ns,
        kg50_term_ns: thrust.kg50_term_ns,
        startup_fill_impulse_ns: thrust.startup_fill_impulse_ns,
        archive_id: None,
        tank_curve,
        chamber_curve,
        predicted,
        predicted_unavailable,
        motor_setup: None,
        impulse_lower_bound,
        incomplete,
        over_range_gap_s: over_range_gap_ms as f64 / 1000.0,
        tank_psi_max,
        phases: Some(phases),
        environment: Environment::from_burn(fill_kg, tank_at.map(|p| (p * 10.0).round() / 10.0)),
        tank_pressure_source: Some(tank_choice),
        tank_secondary_curve,
        chamber_pressure_source: Some(chamber_choice),
        chamber_secondary_curve,
        kg50_absent,
        trace_sources,
        measured_thrust_source: String::new(),
        measured_thrust_label: String::new(),
        comparison: Vec::new(),
        channels: channel_records,
        unreliable_readings,
    }
    .with_current_motor_setup()
    .with_comparison())
}

/// The phases of a burn whose end was not recorded: nothing about its end.
pub(crate) fn without_end(mut p: phases::BurnPhases) -> phases::BurnPhases {
    p.burnout_s = None;
    p.total_burn_s = None;
    p.vapor_burn_s = None;
    p.vapor_impulse_ns = None;
    p.liquid_impulse_fraction = None;
    p.vapor_avg_thrust_n = None;
    p.markers.retain(|m| m.kind != "burnout");
    p.notes
        .push("the recording does not hold the whole burn: no burnout".into());
    p
}

/// (N2O, fuel, O/F) from the fill reading at ignition and the propellant
/// consumed: all the loaded N2O is taken as expelled, the rest of the mass
/// lost is fuel. Only a plausible split (fuel > 50 g, O/F 1..20) is given.
pub(crate) fn split_propellant(
    fill_kg: f64,
    consumed_kg: Option<f64>,
) -> (Option<f64>, Option<f64>, Option<f64>) {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let oxidizer = (fill_kg.is_finite() && fill_kg > 0.1).then_some(round(fill_kg));
    let Some((ox, consumed)) = oxidizer.zip(consumed_kg) else {
        return (oxidizer, None, None);
    };
    let fuel = consumed - ox;
    if fuel > 0.05 && (1.0..=20.0).contains(&(ox / fuel)) {
        (
            Some(ox),
            Some(round(fuel)),
            Some((ox / fuel * 100.0).round() / 100.0),
        )
    } else {
        (Some(ox), None, None)
    }
}

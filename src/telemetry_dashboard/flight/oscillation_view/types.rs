//! The load-cell FFT analysis as the station serves and takes it
//! (GroundStation26 `docs/loadcell-oscillation.md`). Names, units, windows,
//! labels and reasons come from the station and are shown as given.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Notch {
    pub freq_hz: f64,
    pub q: f64,
}

/// The analysis settings. The detection thresholds are the station's and
/// pass through unchanged.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Settings {
    pub window: String,
    pub custom_from_s: Option<f64>,
    pub custom_to_s: Option<f64>,
    /// `off`, `auto` (shown as "Recommended") or `manual`.
    pub mode: String,
    pub notches: Vec<Notch>,
    pub lowpass_hz: Option<f64>,
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    pub thresholds: serde_json::Value,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct WindowInfo {
    pub id: String,
    pub label: String,
    pub from_s: f64,
    pub to_s: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PeakRow {
    pub freq_hz: f64,
    pub amplitude: f64,
    pub floor: f64,
    pub prominence_db: f64,
    pub width_hz: Option<f64>,
    pub excess_width_hz: Option<f64>,
    pub q: Option<f64>,
    pub q_lower_bound: bool,
    pub narrow: bool,
    pub in_reference_window: Option<bool>,
    pub likely_stand_resonance: bool,
    pub notched: bool,
    pub suggested_notch: Notch,
    pub reasons: Vec<String>,
}

/// One analysis window's spectrum (quiet, burn, tail).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct WindowSpectrum {
    pub id: String,
    pub label: String,
    pub from_s: f64,
    pub to_s: f64,
    pub resolution_hz: Option<f64>,
    pub step_hz: Option<f64>,
    pub spectrum: Vec<[f64; 2]>,
}

/// dB per time column and frequency row.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Spectrogram {
    pub times_s: Vec<f64>,
    pub freqs_hz: Vec<f64>,
    pub db: Vec<Vec<f32>>,
    pub db_min: f64,
    pub db_max: f64,
    pub window: String,
    pub segment_s: f64,
    pub overlap: f64,
    pub resolution_hz: f64,
    pub enbw_bins: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ChannelResult {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub sources: Vec<String>,
    pub samples: usize,
    pub sample_rate_hz: Option<f64>,
    pub nyquist_hz: Option<f64>,
    pub resampled: bool,
    pub gaps: usize,
    pub max_gap_s: Option<f64>,
    pub over_range_samples: usize,
    pub window_name: String,
    pub detrend: String,
    pub fft_size: Option<usize>,
    pub resolution_hz: Option<f64>,
    pub enbw_bins: Option<f64>,
    pub effective_resolution_hz: Option<f64>,
    pub window_width_hz: Option<f64>,
    pub step_hz: Option<f64>,
    pub spectrum: Vec<[f64; 2]>,
    pub spectrum_filtered: Vec<[f64; 2]>,
    pub window_spectra: Vec<WindowSpectrum>,
    pub spectrogram: Option<Spectrogram>,
    pub peaks: Vec<PeakRow>,
    pub raw: Vec<[f64; 2]>,
    pub filtered: Vec<[f64; 2]>,
    pub filters_applied: Vec<String>,
    pub notes: Vec<String>,
    pub error: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct DerivedRow {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub raw: f64,
    pub filtered: f64,
    pub change: f64,
    pub change_pct: Option<f64>,
    pub flag: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Saved {
    pub saved_by: String,
    pub saved_ms: i64,
}

/// The station's recommended filter.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Recommendation {
    pub notches: Vec<Notch>,
    pub lowpass_hz: Option<f64>,
    pub envelope_bandwidth_hz: Option<f64>,
    pub notch_from_hz: Option<f64>,
    pub ripple_kg: Option<f64>,
    pub reasons: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Analysis {
    pub format: String,
    pub version: u32,
    pub source_id: String,
    pub label: String,
    pub simulated: bool,
    pub ignition_ms: i64,
    pub burn_end_s: f64,
    pub settings: Settings,
    pub settings_origin: String,
    pub saved: Option<Saved>,
    pub can_save: bool,
    pub windows: Vec<WindowInfo>,
    pub window: WindowInfo,
    pub reference_window: Option<WindowInfo>,
    pub channels: Vec<ChannelResult>,
    pub mode: String,
    pub mode_label: String,
    pub applied: bool,
    pub recommended: Recommendation,
    pub filter_label: String,
    pub impulse_change_pct: Option<f64>,
    pub derived: Vec<DerivedRow>,
    pub thrust_raw: Vec<[f64; 2]>,
    pub thrust_filtered: Vec<[f64; 2]>,
    pub suggested_notches: Vec<Notch>,
    pub fft: FftOptions,
    pub runs: Vec<SavedRun>,
    pub notes: Vec<String>,
}

// ------------------------------------------------------------ custom runs

/// One custom FFT run's settings. Every field is the station's; the app
/// fills them from its form and the station refuses impossible ones.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct RunSpec {
    pub label: String,
    pub signal: String,
    pub source: String,
    pub range: String,
    pub from_s: Option<f64>,
    pub to_s: Option<f64>,
    pub window: String,
    pub kaiser_beta: f64,
    pub sidelobe_db: f64,
    pub method: String,
    pub segment_s: f64,
    pub overlap_pct: f64,
    pub pad: u32,
    pub detrend: String,
    pub scale: String,
    pub nw: f64,
    pub tapers: u32,
    /// Multitaper weights: `adaptive`, `eigenvalue` or `unweighted`.
    pub weighting: String,
    pub confidence_pct: Option<f64>,
    pub adc_bits: f64,
    pub adc_span: Option<f64>,
    pub pre_floor: bool,
    pub cross_signal: Option<String>,
    pub zoom_from_hz: Option<f64>,
    pub zoom_to_hz: Option<f64>,
    pub zoom_points: u32,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct SourceInfo {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub reason: Option<String>,
    pub sample_rate_hz: Option<f64>,
    pub from_s: Option<f64>,
    pub to_s: Option<f64>,
    pub samples: usize,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct SignalInfo {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub sources: Vec<SourceInfo>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct WindowParameter {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct WindowOption {
    pub id: String,
    pub label: String,
    pub advanced: bool,
    pub coherent_gain: f64,
    pub enbw_bins: f64,
    pub half_power_bins: f64,
    pub parameter: Option<WindowParameter>,
}

/// What custom runs can use on this recording.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct FftOptions {
    pub signals: Vec<SignalInfo>,
    pub windows: Vec<WindowOption>,
    pub max_points: usize,
    pub defaults: RunSpec,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct SavedRun {
    pub id: String,
    pub spec: RunSpec,
    pub saved_by: String,
    pub saved_ms: i64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct SavedRuns {
    pub runs: Vec<SavedRun>,
}

/// A run's resolution, averages and bins, before or after running.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Plan {
    pub samples: usize,
    pub sample_rate_hz: f64,
    pub segment: usize,
    pub hop: usize,
    pub averages: usize,
    pub fft_size: usize,
    pub bins: usize,
    pub resolution_hz: f64,
    pub enbw_bins: f64,
    pub effective_resolution_hz: f64,
    pub step_hz: f64,
    pub coherent_gain: f64,
    pub half_power_bins: f64,
    pub dof: f64,
    pub window: String,
    pub method: String,
    pub detrend: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct PlanRequest {
    pub spec: RunSpec,
    pub sample_rate_hz: f64,
    pub samples: usize,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Confidence {
    pub level_pct: f64,
    pub dof: f64,
    pub lower: f64,
    pub upper: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct AdcLine {
    pub bits: f64,
    pub span: f64,
    pub lsb: f64,
    pub rms: f64,
    pub value: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct CrossResult {
    pub other_key: String,
    pub other_label: String,
    pub other_unit: String,
    pub transfer_unit: String,
    pub threshold: f64,
    pub averages: usize,
    pub effective_averages: f64,
    pub coherence: Vec<[f64; 2]>,
    pub phase_deg: Vec<[f64; 2]>,
    pub transfer: Vec<[f64; 2]>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ZoomResult {
    pub from_hz: f64,
    pub to_hz: f64,
    pub step_hz: f64,
    pub resolution_hz: f64,
    pub enbw_bins: f64,
    pub spectrum: Vec<[f64; 2]>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct RunResult {
    pub label: String,
    pub spec: RunSpec,
    pub signal_label: String,
    pub unit: String,
    pub value_unit: String,
    pub source_label: String,
    pub sources: Vec<String>,
    pub from_s: f64,
    pub to_s: f64,
    pub resampled: bool,
    pub plan: Plan,
    pub display_step_hz: f64,
    pub spectrum: Vec<[f64; 2]>,
    pub confidence: Option<Confidence>,
    pub adc_floor: Option<AdcLine>,
    pub pre_floor: Vec<[f64; 2]>,
    pub cross: Option<CrossResult>,
    pub zoom: Option<ZoomResult>,
    pub notes: Vec<String>,
}

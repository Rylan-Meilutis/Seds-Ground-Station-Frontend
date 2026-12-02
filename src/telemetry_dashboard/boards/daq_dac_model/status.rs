//! DAC status, validation and sweep report DTOs.
use super::*;

/// The station's name for DAC channel `index` (`GET /api/daq/dac` `channels[].label`:
/// the board output and its connector pin), or a generic one when the station sent none.
/// The UI never assumes which pin a channel index drives.
pub(in crate::telemetry_dashboard::boards) fn channel_label(
    channels: &[DacChannel],
    index: usize,
) -> String {
    channels
        .iter()
        .find(|c| c.channel as usize == index)
        .map(|c| c.label.trim())
        .filter(|label| !label.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("DAC channel {index}"))
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct DacChannel {
    #[serde(default)]
    pub channel: u8,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub desired: Option<Value>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub waveform: String,
    #[serde(default)]
    pub amplitude_v: f64,
    #[serde(default)]
    pub offset_v: f64,
    #[serde(default)]
    pub frequency_hz: f64,
    #[serde(default)]
    pub steps: u32,
    #[serde(default)]
    pub dwell_ms: u32,
    #[serde(default)]
    pub clamped: Vec<String>,
    #[serde(default)]
    pub output_v: Option<f64>,
    #[serde(default)]
    pub readback_v: Option<f64>,
    #[serde(default)]
    pub last_result: String,
    #[serde(default)]
    pub disable_reason: String,
    #[serde(default)]
    pub sequence: u32,
    #[serde(default)]
    pub update_hz: f64,
    #[serde(default)]
    pub samples: u32,
    #[serde(default)]
    pub phase_deg: f64,
    #[serde(default)]
    pub duty_pct: Option<f64>,
    #[serde(default)]
    pub ramp_down: bool,
    #[serde(default)]
    pub log_sweep: bool,
    #[serde(default)]
    pub table_len: u32,
    #[serde(default)]
    pub table_crc: String,
    #[serde(default)]
    pub table_crc_ok: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct DacTable {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub len: u32,
    #[serde(default)]
    pub shape_crc: String,
    #[serde(default)]
    pub computed_crc: String,
    #[serde(default)]
    pub chunks_received: u32,
    #[serde(default)]
    pub chunk_count: u32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct DacUpload {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub channel: Option<u8>,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub chunks_confirmed: u32,
    #[serde(default)]
    pub chunk_count: u32,
    #[serde(default)]
    pub resent_chunks: u32,
    #[serde(default)]
    pub shape_crc: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct DacInput {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub valid_range: Option<[f64; 2]>,
    #[serde(default)]
    pub stream_hz: Option<f64>,
    #[serde(default)]
    pub needs_attenuator: bool,
    #[serde(default)]
    pub model: String,
}

impl DacInput {
    pub(in crate::telemetry_dashboard::boards) fn is_load_cell(&self) -> bool {
        is_load_cell_target(&self.id)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct DacStatus {
    #[serde(default)]
    pub allowed: bool,
    #[serde(default)]
    pub refusal: Option<String>,
    #[serde(default)]
    pub flight_state: Option<String>,
    #[serde(default)]
    pub daq_flight_state: Option<u8>,
    #[serde(default)]
    pub status_age_ms: Option<u64>,
    #[serde(default)]
    pub status_fresh: bool,
    #[serde(default)]
    pub any_active: bool,
    #[serde(default)]
    pub buffer_gain: Option<f64>,
    #[serde(default)]
    pub dac_pin_range_v: Option<[f64; 2]>,
    #[serde(default)]
    pub connector_range_v: Option<[f64; 2]>,
    #[serde(default)]
    pub channels: Vec<DacChannel>,
    #[serde(default)]
    pub inputs: Vec<DacInput>,
    #[serde(default)]
    pub table: Option<DacTable>,
    #[serde(default)]
    pub upload: Option<DacUpload>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct ValidationSeries {
    #[serde(default)]
    pub t_ms: Vec<f64>,
    #[serde(default)]
    pub measured: Vec<Option<f64>>,
    #[serde(default)]
    pub expected: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct ValidationAnalysis {
    #[serde(default)]
    pub samples: u64,
    #[serde(default)]
    pub offset_error: Option<f64>,
    #[serde(default)]
    pub gain_error_pct: Option<f64>,
    #[serde(default)]
    pub noise_rms: Option<f64>,
    #[serde(default)]
    pub measured_amplitude: Option<f64>,
    #[serde(default)]
    pub expected_amplitude: Option<f64>,
    #[serde(default)]
    pub measured_frequency_hz: Option<f64>,
    #[serde(default)]
    pub expected_frequency_hz: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct Validation {
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub channel: Option<u8>,
    #[serde(default)]
    pub attenuation: Option<f64>,
    #[serde(default)]
    pub load_cell_polarity: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub series: ValidationSeries,
    #[serde(default)]
    pub analysis: Option<ValidationAnalysis>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct SweepProgress {
    #[serde(default)]
    pub step: u32,
    #[serde(default)]
    pub steps: u32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct SweepPoint {
    #[serde(default)]
    pub dac_pin_v: Option<f64>,
    #[serde(default)]
    pub expected: Option<f64>,
    #[serde(default)]
    pub measured_mean: Option<f64>,
    #[serde(default)]
    pub measured_std: Option<f64>,
    #[serde(default)]
    pub readback_v: Option<f64>,
    #[serde(default)]
    pub samples: u64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct SweepCheck {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub limit: Option<f64>,
    #[serde(default)]
    pub pass: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct SweepReport {
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub channel: Option<u8>,
    #[serde(default)]
    pub attenuation: Option<f64>,
    #[serde(default)]
    pub points: Vec<SweepPoint>,
    #[serde(default)]
    pub offset_error: Option<f64>,
    #[serde(default)]
    pub gain_error_pct: Option<f64>,
    #[serde(default)]
    pub max_nonlinearity_pct_fs: Option<f64>,
    #[serde(default)]
    pub noise_rms: Option<f64>,
    #[serde(default)]
    pub checks: Vec<SweepCheck>,
    #[serde(default)]
    pub pass: bool,
    #[serde(default)]
    pub saved_path: Option<String>,
    /// Frequency-response preset only.
    #[serde(default)]
    pub frequency_points: Vec<FrequencyPoint>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct FrequencyPoint {
    #[serde(default)]
    pub frequency_hz: Option<f64>,
    #[serde(default)]
    pub expected_amplitude: Option<f64>,
    #[serde(default)]
    pub measured_amplitude: Option<f64>,
    #[serde(default)]
    pub gain_db: Option<f64>,
    #[serde(default)]
    pub samples: u64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::boards) struct SweepStatus {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub progress: Option<SweepProgress>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub report: Option<SweepReport>,
}

impl SweepStatus {
    pub(in crate::telemetry_dashboard::boards) fn running(&self) -> bool {
        self.state == "running"
    }
}

/// "running · step 3 of 11", or the terminal state.
pub(in crate::telemetry_dashboard::boards) fn sweep_progress_text(status: &SweepStatus) -> String {
    let state = match status.state.as_str() {
        "" | "idle" => "No sweep running",
        "running" => "Sweep running",
        "done" => "Sweep finished",
        "failed" => "Sweep failed",
        "cancelled" => "Sweep cancelled",
        other => other,
    };
    match (&status.progress, status.running()) {
        (Some(progress), true) if progress.steps > 0 => {
            format!("{state} · step {} of {}", progress.step, progress.steps)
        }
        _ => state.to_string(),
    }
}

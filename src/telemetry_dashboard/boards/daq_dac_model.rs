//! Pure model for the DAQ signal generator / ADC validation panel.
//! Wire shapes follow the GS HTTP API (`/api/daq/dac*`). Volts are connector
//! volts at P10 unless a field says otherwise.
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) const CHANNEL_LABELS: [&str; 2] = [
    "DAC1 OUT1 (PA4) -> P10 pin 2",
    "DAC1 OUT2 (PA5) -> P10 pin 5",
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct DacChannel {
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
pub(super) struct DacTable {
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
pub(super) struct DacUpload {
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
pub(super) struct DacInput {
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
    pub(super) fn is_load_cell(&self) -> bool {
        is_load_cell_target(&self.id)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct DacStatus {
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
pub(super) struct ValidationSeries {
    #[serde(default)]
    pub t_ms: Vec<f64>,
    #[serde(default)]
    pub measured: Vec<Option<f64>>,
    #[serde(default)]
    pub expected: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct ValidationAnalysis {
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
pub(super) struct Validation {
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
pub(super) struct SweepProgress {
    #[serde(default)]
    pub step: u32,
    #[serde(default)]
    pub steps: u32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct SweepPoint {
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
pub(super) struct SweepCheck {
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
pub(super) struct SweepReport {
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
pub(super) struct FrequencyPoint {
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
pub(super) struct SweepStatus {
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
    pub(super) fn running(&self) -> bool {
        self.state == "running"
    }
}

/// "running · step 3 of 11", or the terminal state.
pub(super) fn sweep_progress_text(status: &SweepStatus) -> String {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Waveform {
    Dc,
    Square,
    Sine,
    Triangle,
    Sawtooth,
    Staircase,
    Chirp,
    Noise,
    Arbitrary,
}

impl Waveform {
    pub(super) const ALL: [Waveform; 9] = [
        Waveform::Dc,
        Waveform::Sine,
        Waveform::Square,
        Waveform::Triangle,
        Waveform::Sawtooth,
        Waveform::Staircase,
        Waveform::Chirp,
        Waveform::Noise,
        Waveform::Arbitrary,
    ];
    pub(super) fn wire(self) -> &'static str {
        match self {
            Waveform::Dc => "dc",
            Waveform::Square => "square",
            Waveform::Sine => "sine",
            Waveform::Triangle => "triangle",
            Waveform::Sawtooth => "sawtooth",
            Waveform::Staircase => "staircase",
            Waveform::Chirp => "chirp",
            Waveform::Noise => "noise",
            Waveform::Arbitrary => "arbitrary",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Waveform::Dc => "DC",
            Waveform::Square => "Square",
            Waveform::Sine => "Sine",
            Waveform::Triangle => "Triangle",
            Waveform::Sawtooth => "Sawtooth / ramp",
            Waveform::Staircase => "Staircase",
            Waveform::Chirp => "Chirp (frequency sweep)",
            Waveform::Noise => "Noise",
            Waveform::Arbitrary => "Custom (equation / WAV)",
        }
    }
    pub(super) fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.wire() == value)
    }
    /// Which inputs the operator fills for this waveform.
    pub(super) fn fields(self) -> WaveFields {
        let periodic = matches!(
            self,
            Waveform::Square | Waveform::Sine | Waveform::Triangle | Waveform::Sawtooth
        );
        WaveFields {
            amplitude: self != Waveform::Dc,
            offset: true,
            frequency: !matches!(self, Waveform::Dc | Waveform::Staircase),
            steps: self == Waveform::Staircase,
            dwell: self == Waveform::Staircase,
            phase: periodic || matches!(self, Waveform::Chirp | Waveform::Arbitrary),
            duty: self == Waveform::Square,
            ramp: self == Waveform::Sawtooth,
            chirp: self == Waveform::Chirp,
            custom: self == Waveform::Arbitrary,
        }
    }
    /// What the frequency field means for this waveform.
    pub(super) fn frequency_label(self) -> &'static str {
        match self {
            Waveform::Chirp => "Start frequency (Hz)",
            Waveform::Noise => "Sample rate (S/s)",
            Waveform::Arbitrary => "Frequency, periods/s (Hz)",
            _ => "Frequency (Hz)",
        }
    }
    pub(super) fn frequency_max(self) -> f64 {
        if self == Waveform::Noise {
            200_000.0
        } else {
            10_000.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WaveFields {
    pub amplitude: bool,
    pub offset: bool,
    pub frequency: bool,
    pub steps: bool,
    pub dwell: bool,
    pub phase: bool,
    pub duty: bool,
    pub ramp: bool,
    pub chirp: bool,
    pub custom: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CustomKind {
    #[default]
    Expression,
    Wav,
}

/// The custom-shape part of a draft. The shape is normalized (-1..1); the
/// amplitude, offset, phase and frequency fields scale and time it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct CustomDraft {
    pub kind: CustomKind,
    pub expression: String,
    /// Shape length; blank lets the GS choose.
    pub samples: String,
    pub wav_name: String,
    pub wav_base64: String,
    pub wav_normalize: bool,
    /// WAV playback rate (S/s); blank uses the file's rate.
    pub wav_rate: String,
}

impl Default for CustomDraft {
    fn default() -> Self {
        Self {
            kind: CustomKind::Expression,
            expression: "0.8*sin(2*pi*x) + 0.2*sign(sin(2*pi*5*x))".into(),
            samples: String::new(),
            wav_name: String::new(),
            wav_base64: String::new(),
            wav_normalize: true,
            wav_rate: String::new(),
        }
    }
}

/// Operator-entered configuration for one channel, kept as typed text.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ConfigDraft {
    pub waveform: Waveform,
    pub amplitude_v: String,
    pub offset_v: String,
    pub frequency_hz: String,
    pub steps: String,
    pub dwell_ms: String,
    pub phase_deg: String,
    pub duty_pct: String,
    pub ramp_down: bool,
    pub frequency_stop_hz: String,
    pub sweep_s: String,
    pub log_sweep: bool,
    pub custom: CustomDraft,
}

impl Default for ConfigDraft {
    fn default() -> Self {
        Self {
            waveform: Waveform::Dc,
            amplitude_v: "1.0".into(),
            offset_v: "2.0".into(),
            frequency_hz: "0.5".into(),
            steps: "8".into(),
            dwell_ms: "1000".into(),
            phase_deg: "0".into(),
            duty_pct: "50".into(),
            ramp_down: false,
            frequency_stop_hz: "100".into(),
            sweep_s: "10".into(),
            log_sweep: true,
            custom: CustomDraft::default(),
        }
    }
}

fn number_text(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-" {
        "0".into()
    } else {
        text.to_string()
    }
}

impl ConfigDraft {
    /// Start from what the GS keeps alive, else from the applied values.
    pub(super) fn from_channel(channel: &DacChannel) -> Self {
        let mut draft = Self::default();
        let num = |source: &Value, key: &str| source.get(key).and_then(Value::as_f64);
        if let Some(desired) = channel.desired.as_ref().filter(|v| v.is_object()) {
            if let Some(w) = desired
                .get("waveform")
                .and_then(Value::as_str)
                .and_then(Waveform::from_wire)
            {
                draft.waveform = w;
            }
            if let Some(v) = num(desired, "amplitude_v") {
                draft.amplitude_v = number_text(v);
            }
            if let Some(v) = num(desired, "offset_v") {
                draft.offset_v = number_text(v);
            }
            if let Some(v) = num(desired, "frequency_hz") {
                draft.frequency_hz = number_text(v);
            }
            if let Some(v) = num(desired, "steps") {
                draft.steps = number_text(v.round());
            }
            if let Some(v) = num(desired, "dwell_ms") {
                draft.dwell_ms = number_text(v.round());
            }
            if let Some(v) = num(desired, "phase_deg") {
                draft.phase_deg = number_text(v);
            }
            if let Some(v) = num(desired, "duty_pct") {
                draft.duty_pct = number_text(v);
            }
            if let Some(v) = num(desired, "frequency_stop_hz") {
                draft.frequency_stop_hz = number_text(v);
            }
            if let Some(v) = num(desired, "sweep_s") {
                draft.sweep_s = number_text(v);
            }
            draft.ramp_down = desired
                .get("ramp_down")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if let Some(v) = desired.get("log_sweep").and_then(Value::as_bool) {
                draft.log_sweep = v;
            }
            if let Some(custom) = desired.get("custom").filter(|c| c.is_object()) {
                match custom.get("kind").and_then(Value::as_str) {
                    Some("expression") => {
                        draft.custom.kind = CustomKind::Expression;
                        if let Some(e) = custom.get("expression").and_then(Value::as_str) {
                            draft.custom.expression = e.to_string();
                        }
                    }
                    // The station keeps no WAV data; re-open the file to change it.
                    Some("wav") => draft.custom.kind = CustomKind::Wav,
                    _ => {}
                }
            }
        } else if channel.active {
            if let Some(w) = Waveform::from_wire(&channel.waveform) {
                draft.waveform = w;
            }
            draft.amplitude_v = number_text(channel.amplitude_v);
            draft.offset_v = number_text(channel.offset_v);
            if channel.frequency_hz > 0.0 {
                draft.frequency_hz = number_text(channel.frequency_hz);
            }
            if channel.steps >= 2 {
                draft.steps = channel.steps.to_string();
            }
            if channel.dwell_ms > 0 {
                draft.dwell_ms = channel.dwell_ms.to_string();
            }
        }
        draft
    }
}

fn parse_finite(text: &str, name: &str) -> Result<f64, String> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("{name} must be a number"))?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{name} must be a number"))
    }
}

fn parse_whole(text: &str, name: &str, min: u32, max: u32) -> Result<u32, String> {
    let value: u32 = text
        .trim()
        .parse()
        .map_err(|_| format!("{name} must be a whole number"))?;
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{name} must be {min}..{max}"))
    }
}

/// Body for `POST /api/daq/dac/config` (and `/preview`). Range clamping is
/// the GS's job (it reports `clamped`); this only rejects text that is not a
/// usable number. Every key the waveform uses is sent.
pub(super) fn config_body(channel: u8, draft: &ConfigDraft) -> Result<Value, String> {
    let w = draft.waveform;
    let fields = w.fields();
    let offset = parse_finite(&draft.offset_v, "Offset")?;
    let amplitude = if fields.amplitude {
        let value = parse_finite(&draft.amplitude_v, "Amplitude")?;
        if value < 0.0 {
            return Err("Amplitude must not be negative".into());
        }
        value
    } else {
        0.0
    };
    // A WAV clip may leave the frequency blank: its playback rate sets it.
    let wav_without_rate = fields.custom
        && draft.custom.kind == CustomKind::Wav
        && draft.frequency_hz.trim().is_empty();
    let frequency = if fields.frequency && !wav_without_rate {
        let value = parse_finite(&draft.frequency_hz, "Frequency")?;
        if value <= 0.0 {
            return Err("Frequency must be above 0 Hz".into());
        }
        Some(value)
    } else {
        None
    };
    let mut body = json!({
        "channel": channel,
        "waveform": w.wire(),
        "amplitude_v": amplitude,
        "offset_v": offset,
    });
    match frequency {
        Some(f) => body["frequency_hz"] = json!(f),
        None if !fields.custom => body["frequency_hz"] = json!(0.0),
        None => {}
    }
    if !fields.custom {
        body["steps"] = json!(if fields.steps {
            parse_whole(&draft.steps, "Steps", 2, 256)?
        } else {
            2
        });
        body["dwell_ms"] = json!(if fields.dwell {
            parse_whole(&draft.dwell_ms, "Dwell", 10, 20_000)?
        } else {
            1000
        });
    }
    if fields.phase {
        body["phase_deg"] = json!(parse_finite(&draft.phase_deg, "Phase")?);
    }
    if fields.duty {
        let duty = parse_finite(&draft.duty_pct, "Duty")?;
        if !(1.0..=99.0).contains(&duty) {
            return Err("Duty must be 1..99 %".into());
        }
        body["duty_pct"] = json!(duty);
    }
    if fields.ramp && draft.ramp_down {
        body["ramp_down"] = json!(true);
    }
    if fields.chirp {
        let stop = parse_finite(&draft.frequency_stop_hz, "Stop frequency")?;
        if stop <= 0.0 {
            return Err("Stop frequency must be above 0 Hz".into());
        }
        let sweep = parse_finite(&draft.sweep_s, "Sweep time")?;
        if sweep <= 0.0 {
            return Err("Sweep time must be above 0 s".into());
        }
        body["frequency_stop_hz"] = json!(stop);
        body["sweep_s"] = json!(sweep);
        if draft.log_sweep {
            body["log_sweep"] = json!(true);
        }
    }
    if fields.custom {
        body["custom"] = custom_body(&draft.custom)?;
    }
    Ok(body)
}

fn custom_body(custom: &CustomDraft) -> Result<Value, String> {
    let samples = if custom.samples.trim().is_empty() {
        None
    } else {
        Some(parse_whole(&custom.samples, "Shape samples", 16, 512)?)
    };
    let mut body = match custom.kind {
        CustomKind::Expression => {
            let expression = custom.expression.trim();
            if expression.is_empty() {
                return Err("Enter an equation f(x), x in [0, 1)".into());
            }
            if expression.chars().count() > 512 {
                return Err("The equation is longer than 512 characters".into());
            }
            json!({ "kind": "expression", "expression": expression })
        }
        CustomKind::Wav => {
            if custom.wav_base64.is_empty() {
                return Err("Open a WAV file first".into());
            }
            let mut body = json!({
                "kind": "wav",
                "data_base64": custom.wav_base64,
                "normalize": custom.wav_normalize,
            });
            if !custom.wav_rate.trim().is_empty() {
                let rate = parse_finite(&custom.wav_rate, "Playback rate")?;
                if !(1.0..=200_000.0).contains(&rate) {
                    return Err("Playback rate must be 1..200000 S/s".into());
                }
                body["playback_rate_hz"] = json!(rate);
            }
            body
        }
    };
    if let Some(n) = samples {
        body["samples"] = json!(n);
    }
    Ok(body)
}

/// Local note when the requested span leaves the reachable connector range.
/// The GS still decides and reports what it clamped.
pub(super) fn range_hint(draft: &ConfigDraft, range: Option<[f64; 2]>) -> Option<String> {
    let [lo, hi] = range?;
    let offset = parse_finite(&draft.offset_v, "Offset").ok()?;
    let amplitude = if draft.waveform.fields().amplitude {
        parse_finite(&draft.amplitude_v, "Amplitude").ok()?.abs()
    } else {
        0.0
    };
    let (min, max) = (offset - amplitude, offset + amplitude);
    (min < lo - 1e-9 || max > hi + 1e-9).then(|| {
        format!(
            "Requested {} to {} V is outside the reachable {} to {} V at P10; the GS will clamp it.",
            number_text(min),
            number_text(max),
            number_text(lo),
            number_text(hi)
        )
    })
}

pub(super) fn disable_body(channel: Option<u8>) -> Value {
    match channel {
        Some(channel) => json!({ "channel": channel }),
        None => json!({ "channel": "all" }),
    }
}

pub(super) fn is_load_cell_target(id: &str) -> bool {
    id.starts_with("loadcell")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Polarity {
    SMinus,
    SPlus,
}

impl Polarity {
    pub(super) fn wire(self) -> &'static str {
        match self {
            Polarity::SMinus => "s_minus",
            Polarity::SPlus => "s_plus",
        }
    }
    pub(super) fn from_wire(value: &str) -> Self {
        if value == "s_plus" {
            Polarity::SPlus
        } else {
            Polarity::SMinus
        }
    }
}

pub(super) fn parse_attenuation(text: &str) -> Result<f64, String> {
    let value = parse_finite(text, "Attenuation")?;
    if value > 0.0 {
        Ok(value)
    } else {
        Err("Attenuation must be above 0".into())
    }
}

/// Body for `POST /api/daq/dac/validation`. `None` turns validation off.
pub(super) fn validation_body(
    target: Option<&str>,
    channel: u8,
    attenuation: &str,
    polarity: Polarity,
) -> Result<Value, String> {
    let Some(target) = target.filter(|t| !t.is_empty()) else {
        return Ok(json!({ "target": null }));
    };
    let mut body = json!({
        "target": target,
        "channel": channel,
        "attenuation": parse_attenuation(attenuation)?,
    });
    if is_load_cell_target(target) {
        body["load_cell_polarity"] = json!(polarity.wire());
    }
    Ok(body)
}

/// Body for `POST /api/daq/dac/sweep`. Blank steps/dwell use the GS default.
pub(super) fn sweep_body(
    target: &str,
    channel: u8,
    attenuation: &str,
    polarity: Polarity,
    steps: &str,
    dwell_ms: &str,
    preset: SweepPreset,
) -> Result<Value, String> {
    if target.is_empty() {
        return Err("Choose a target input first".into());
    }
    let mut body = validation_body(Some(target), channel, attenuation, polarity)?;
    body["preset"] = json!(preset.wire());
    if !steps.trim().is_empty() {
        body["steps"] = json!(parse_whole(steps, "Sweep steps", 2, 101)?);
    }
    if !dwell_ms.trim().is_empty() {
        body["dwell_ms"] = json!(parse_whole(dwell_ms, "Sweep dwell", 100, 60_000)?);
    }
    Ok(body)
}

/// Validation sweep presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SweepPreset {
    /// DC steps across the input's range, with a line fit.
    #[default]
    Linearity,
    /// Log-spaced sines up to a quarter of the stream rate, gain per point.
    FrequencyResponse,
}

impl SweepPreset {
    pub(super) const ALL: [SweepPreset; 2] =
        [SweepPreset::Linearity, SweepPreset::FrequencyResponse];
    pub(super) fn wire(self) -> &'static str {
        match self {
            SweepPreset::Linearity => "linearity",
            SweepPreset::FrequencyResponse => "frequency_response",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            SweepPreset::Linearity => "Step linearity (DC steps)",
            SweepPreset::FrequencyResponse => "Frequency response (sine steps)",
        }
    }
    pub(super) fn from_wire(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.wire() == value)
            .unwrap_or_default()
    }
}

/// Why enabling/configuring/sweeping is unavailable, or `None` when it may go.
/// Disable and cancel are not gated by this.
pub(super) fn enable_block_reason(
    status: Option<&DacStatus>,
    permitted: bool,
    rrls: bool,
) -> Option<String> {
    if rrls {
        return Some("RRLS is read-only.".into());
    }
    if !permitted {
        return Some("Your account cannot send DaqDacControl.".into());
    }
    let Some(status) = status else {
        return Some("DAQ DAC status has not loaded yet.".into());
    };
    if !status.allowed {
        return Some(
            status
                .refusal
                .clone()
                .filter(|r| !r.trim().is_empty())
                .unwrap_or_else(|| "DAC output is not allowed now.".into()),
        );
    }
    if !status.status_fresh {
        return Some("DAQ DAC status is stale.".into());
    }
    None
}

/// Disable/cancel stay usable unless the station cannot accept writes at all.
pub(super) fn disable_block_reason(permitted: bool, rrls: bool) -> Option<String> {
    if rrls {
        Some("RRLS is read-only.".into())
    } else if !permitted {
        Some("Your account cannot send DaqDacControl.".into())
    } else {
        None
    }
}

pub(super) fn status_age_text(status: &DacStatus) -> String {
    match status.status_age_ms {
        None => "No DAQ DAC status received".into(),
        Some(age) => {
            let age = if age < 10_000 {
                format!("{:.1} s", age as f64 / 1000.0)
            } else {
                format!("{} s", age / 1000)
            };
            if status.status_fresh {
                format!("DAQ status {age} old")
            } else {
                format!("DAQ status STALE ({age} old)")
            }
        }
    }
}

pub(super) fn daq_state_text(state: Option<u8>) -> String {
    match state {
        None => "no status".into(),
        Some(0) => "Startup (0)".into(),
        Some(1) => "Idle (1)".into(),
        Some(0xFF) => "unknown".into(),
        Some(other) => format!("state {other}"),
    }
}

pub(super) fn clamped_text(clamped: &[String]) -> Option<String> {
    (!clamped.is_empty()).then(|| format!("Clamped: {}", clamped.join(", ")))
}

pub(super) fn result_text(value: &str) -> &str {
    match value {
        "" | "ok" => "ok",
        "refused_state" => "refused (flight state)",
        "refused_unknown_state" => "refused (state unknown)",
        "bad_request" => "bad request",
        "hardware_error" => "hardware error",
        "not_ready" => "not ready",
        other => other,
    }
}

pub(super) fn disable_reason_text(value: &str) -> &str {
    match value {
        "" | "none" => "none",
        "commanded" => "commanded off",
        "flight_state" => "flight state left Startup/Idle",
        "abort" => "abort",
        "lease_expired" => "lease expired (GS link loss)",
        "hardware_error" => "hardware error",
        other => other,
    }
}

pub(super) fn fmt_opt(value: Option<f64>, precision: usize) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{v:.precision$}"),
        _ => "—".into(),
    }
}

/// The operator-readable reason from a failed request. The request helpers
/// format failures as "HTTP 409: {body}" or "Export request failed (409): {body}";
/// bodies are `{"error": "..."}` and may be cut short.
pub(super) fn operator_error(raw: &str) -> String {
    let Some(start) = raw.find('{') else {
        return raw.to_string();
    };
    let body = &raw[start..];
    if let Ok(value) = serde_json::from_str::<Value>(body)
        && let Some(error) = value.get("error").and_then(Value::as_str)
    {
        return error.to_string();
    }
    // Truncated JSON: take the string after "error":" up to its closing quote.
    if let Some(at) = body.find("\"error\"") {
        let rest = body[at + 7..]
            .trim_start()
            .trim_start_matches(':')
            .trim_start();
        if let Some(rest) = rest.strip_prefix('"') {
            let mut out = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(next) = chars.next() {
                            out.push(next);
                        }
                    }
                    '"' => return out,
                    c => out.push(c),
                }
            }
            return format!("{out}…");
        }
    }
    raw.to_string()
}

/// A 2xx reply with no body still means the station accepted the request.
pub(super) fn accepted_reply(result: Result<Value, String>) -> Result<Value, String> {
    match result {
        Err(error)
            if !error.starts_with("HTTP ")
                && error.starts_with("EOF while parsing a value at line 1 column 0") =>
        {
            Ok(Value::Null)
        }
        other => other.map_err(|error| operator_error(&error)),
    }
}

/// SVG paths for the expected-vs-measured plot.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlotGeometry {
    pub measured: String,
    pub expected: String,
    pub y_min: f64,
    pub y_max: f64,
    pub span_s: f64,
}

pub(super) fn plot_geometry(
    series: &ValidationSeries,
    width: f64,
    height: f64,
    pad: f64,
) -> Option<PlotGeometry> {
    let n = series.t_ms.len();
    if n < 2 {
        return None;
    }
    let value = |values: &[Option<f64>], i: usize| {
        values.get(i).copied().flatten().filter(|v| v.is_finite())
    };
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for i in 0..n {
        for v in [value(&series.measured, i), value(&series.expected, i)]
            .into_iter()
            .flatten()
        {
            y_min = y_min.min(v);
            y_max = y_max.max(v);
        }
    }
    if !y_min.is_finite() {
        return None;
    }
    if (y_max - y_min).abs() < 1e-9 {
        let pad_v = y_min.abs().max(1.0) * 0.05;
        y_min -= pad_v;
        y_max += pad_v;
    }
    let t0 = series.t_ms[0];
    let t1 = series.t_ms[n - 1];
    let span = (t1 - t0).max(1.0);
    let x = |i: usize| pad + (series.t_ms[i] - t0) / span * (width - 2.0 * pad);
    let y = |v: f64| height - pad - (v - y_min) / (y_max - y_min) * (height - 2.0 * pad);
    let path = |values: &[Option<f64>]| {
        let mut d = String::new();
        let mut pen_down = false;
        for i in 0..n {
            match value(values, i) {
                Some(v) => {
                    d.push_str(&format!(
                        "{}{:.1},{:.1} ",
                        if pen_down { "L" } else { "M" },
                        x(i),
                        y(v)
                    ));
                    pen_down = true;
                }
                None => pen_down = false,
            }
        }
        d.trim_end().to_string()
    };
    Some(PlotGeometry {
        measured: path(&series.measured),
        expected: path(&series.expected),
        y_min,
        y_max,
        span_s: span / 1000.0,
    })
}

#[cfg(test)]
mod tests;

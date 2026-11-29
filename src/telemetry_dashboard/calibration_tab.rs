#![allow(clippy::redundant_locals)]

use super::{
    TELEMETRY_RENDER_EPOCH, UrlConfig,
    layout::{ThemeConfig, ValueFormatter},
    persist, translate_text,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[path = "calibration_capture.rs"]
mod calibration_capture;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
struct ChannelLinear {
    m: Option<f32>,
    b: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
struct FitMeta {
    #[serde(rename = "type")]
    fit_type: Option<String>,
    a: Option<f32>,
    b: Option<f32>,
    c: Option<f32>,
    d: Option<f32>,
    e: Option<f32>,
    x0: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct CalibrationPoint {
    expected: f32,
    raw: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
struct GenericCalibrationChannel {
    #[serde(default)]
    linear: ChannelLinear,
    #[serde(default)]
    zero_raw: Option<f32>,
    #[serde(default)]
    points: Vec<CalibrationPoint>,
    #[serde(default)]
    fit: Option<FitMeta>,
}

/// Calibration file format: version 2 stores load-cell zeros, points and fits
/// against ADC-pin volts (kg = f(V)). The station migrates older files on load
/// and refuses a save that is not echoed back at this version.
const CALIBRATION_VERSION: u32 = 2;

fn legacy_calibration_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct CalibrationFile {
    /// Missing means a legacy (raw-scale) payload; never upgrade it silently.
    #[serde(default = "legacy_calibration_version")]
    version: u32,
    #[serde(default = "default_kg50_input")]
    kg50_input: String,
    #[serde(default)]
    noise: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    thermal: BTreeMap<String, ThermalCalibration>,
    #[serde(default)]
    temperature_captures: BTreeMap<String, Vec<TemperatureCapture>>,
    full_mass_kg: Option<f32>,
    #[serde(default)]
    weights_kg: Vec<f32>,
    #[serde(default, rename = "extra_channels")]
    channels: BTreeMap<String, GenericCalibrationChannel>,
    /// The station's revision of this document. A save names the revision it
    /// was edited from and the station refuses it once the calibration has
    /// moved on. Missing (a station or cached copy from before revisions): 0.
    #[serde(default)]
    revision: u64,
    /// The station's DAQ MCP3564R reference (V) the load-cell volts in this
    /// document are in; a save names it as the reference its fit was made at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mcp_vref_v: Option<f32>,
}

/// `POST /api/calibration`: the edited document plus where it came from.
#[derive(Serialize)]
struct CalibrationSaveRequest {
    channel: String,
    calibration: CalibrationFile,
    /// Revision of the station document the edit started from.
    revision: u64,
    /// Reference the edited points and fit were captured and fitted at: the
    /// one of the document they were captured into, never a newer setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    fitted_mcp_vref_v: Option<f32>,
}

impl CalibrationSaveRequest {
    fn new(channel: String, calibration: CalibrationFile) -> Self {
        Self {
            channel,
            revision: calibration.revision,
            fitted_mcp_vref_v: calibration.mcp_vref_v,
            calibration,
        }
    }
}

/// Why a save failed, as the editor reports it.
#[derive(Debug, Clone, PartialEq)]
enum SaveRefusal {
    /// The station's calibration is no longer the one this draft was edited
    /// from (another save, a capture, a DAQ input or reference change): the
    /// draft cannot be saved as it is; reload and re-apply.
    Stale(String),
    Failed(String),
}

/// Status and body of a settings request error (`HTTP 409: text`).
fn http_error(error: &str) -> Option<(u16, &str)> {
    let rest = error.strip_prefix("HTTP ")?;
    let (status, body) = rest.split_once(": ").unwrap_or((rest, ""));
    Some((status.trim().parse().ok()?, body))
}

/// Whether a refused save needs the station's current document to classify.
fn save_refusal_needs_station(error: &str) -> bool {
    matches!(http_error(error), Some((409, _)))
}

/// Classify a refused save. 428 means the station wants a revision this
/// client did not send. A 409 is stale only when the station's document is
/// really another one than the draft was edited from (other 409s, such as a
/// railed point or closed admission, keep the draft and are just reported).
fn save_refusal(
    error: &str,
    submitted: &CalibrationFile,
    station: Option<&CalibrationFile>,
) -> SaveRefusal {
    match http_error(error) {
        Some((428, body)) => SaveRefusal::Stale(body.to_string()),
        Some((409, body))
            if station.is_some_and(|station| {
                station.revision != submitted.revision
                    || station.mcp_vref_v != submitted.mcp_vref_v
                    || station.kg50_input != submitted.kg50_input
            }) =>
        {
            SaveRefusal::Stale(body.to_string())
        }
        _ => SaveRefusal::Failed(error.to_string()),
    }
}

/// Operator text for a stale save: the station's reason, then what to do.
fn stale_save_message(reason: &str) -> String {
    let reason = reason.trim();
    let reason = if reason.is_empty() {
        "The station calibration changed since it was loaded."
    } else {
        reason
    };
    format!("Not saved. {reason} Your unsaved changes are kept on this client until you reload.")
}

fn apply_manual_linear(
    cfg: &mut CalibrationFile,
    channel: &str,
    slope: f32,
    offset: f32,
) -> Result<(), String> {
    if !slope.is_finite() || slope == 0.0 || !offset.is_finite() {
        return Err("Enter a finite, nonzero slope and a finite offset".into());
    }
    let slot = cfg.channels.entry(channel.into()).or_default();
    slot.linear = ChannelLinear {
        m: Some(slope),
        b: Some(offset),
    };
    slot.fit = Some(FitMeta {
        fit_type: Some("linear".into()),
        ..Default::default()
    });
    slot.zero_raw = None; // Offset already defines zero for this explicit equation.
    Ok(())
}

fn default_kg50_input() -> String {
    "amp2".into()
}

impl Default for CalibrationFile {
    fn default() -> Self {
        Self {
            version: CALIBRATION_VERSION,
            kg50_input: default_kg50_input(),
            noise: BTreeMap::new(),
            thermal: BTreeMap::new(),
            temperature_captures: BTreeMap::new(),
            full_mass_kg: Some(10.0),
            weights_kg: Vec::new(),
            channels: BTreeMap::new(),
            revision: 0,
            mcp_vref_v: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct CalibrationTabLayout {
    #[serde(default = "default_capture_target_samples")]
    pub(crate) capture_target_samples: usize,
    #[serde(default)]
    pub(crate) fit_modes: Vec<String>,
    #[serde(default)]
    pub(crate) sensors: Vec<CalibrationSensorSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct CalibrationSensorSpec {
    id: String,
    label: String,
    data_type: String,
    channel: String,
    #[serde(default)]
    fit_color: String,
    #[serde(default)]
    raw_label: String,
    #[serde(default)]
    expected_label: String,
    #[serde(default)]
    fit_modes: Vec<String>,
    #[serde(default)]
    formatter: Option<ValueFormatter>,
    /// The board whose rows calibrate this sensor
    /// (`/api/calibration_config` `sensors[].sender_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sender_id: Option<String>,
}

impl CalibrationSensorSpec {
    /// The sender this sensor is read from: the station's `sender_id`; for a
    /// station that names none, [`LOAD_CELL_SENDER`] for a load cell and any
    /// sender otherwise. A named sender is read only while fresh (2 s).
    fn reading_sender(&self) -> Option<&str> {
        match self.sender_id.as_deref().map(str::trim) {
            Some(sender) if !sender.is_empty() => Some(sender),
            _ => is_load_cell(&self.data_type).then_some(LOAD_CELL_SENDER),
        }
    }
}

/// The load cells' board on a station whose calibration config names no
/// sender (before `sensors[].sender_id`).
const LOAD_CELL_SENDER: &str = "DAQ";

fn default_capture_target_samples() -> usize {
    200
}

const CALIBRATION_SELECTED_SENSOR_STORAGE_KEY: &str = "gs_calibration_selected_sensor";
const CALIBRATION_PRESERVE_REGRESSION_STORAGE_KEY: &str =
    "gs_calibration_preserve_regression_on_zero_change";
// v2: load cells are stored in volts. Older caches/drafts hold the legacy raw
// scale and must never be shown as volts or saved back.
const CALIBRATION_DRAFT_STORAGE_KEY_PREFIX: &str = "gs_calibration_draft_v2_";
const CALIBRATION_LAYOUT_CACHE_STORAGE_KEY_PREFIX: &str = "gs_calibration_layout_v2_";
const CALIBRATION_FILE_CACHE_STORAGE_KEY_PREFIX: &str = "gs_calibration_file_v2_";

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptureMode {
    SequenceZero,
    SequencePoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureDirection {
    Increasing,
    Decreasing,
}

// Direction is presentation state only: no calibration/dirty/save handle is
// accepted here. Also prevent an enclosing form or click handler from acting.
fn choose_capture_direction<T>(
    event: Event<T>,
    mut direction: Signal<CaptureDirection>,
    next: CaptureDirection,
) {
    event.prevent_default();
    event.stop_propagation();
    direction.set(next);
}

fn apply_sequence_capture(
    cfg: &mut CalibrationFile,
    channel: &str,
    mode: CaptureMode,
    weight: f32,
    raw: f32,
    replace_existing: bool,
) -> Result<(), String> {
    if !raw.is_finite()
        || (mode == CaptureMode::SequencePoint && (!weight.is_finite() || weight.abs() <= 1e-6))
    {
        return Err("Capture requires a finite reading and a non-zero point mass.".to_string());
    }
    // Replacement is an explicitly confirmed first capture, never a direction
    // change. Validation happens before touching the existing calibration.
    if replace_existing {
        reset_channel_by_key(cfg, channel);
    }
    if mode == CaptureMode::SequenceZero {
        // A sequence endpoint is a measured point, not a tare adjustment.
        set_zero_raw_by_key(cfg, channel, raw, false);
    } else {
        upsert_point_by_key(cfg, channel, weight, raw, false);
    }
    Ok(())
}

fn accept_calibration_save(
    current: &mut CalibrationFile,
    submitted: &CalibrationFile,
    saved: CalibrationFile,
) -> bool {
    if current != submitted {
        // Newer local edits were made on top of exactly what the station just
        // stored (it accepted the submitted revision and wrote the next one),
        // so they are now based on that revision. Anything else stays stale.
        if current.revision == submitted.revision
            && saved.revision == submitted.revision.wrapping_add(1)
            && saved.mcp_vref_v == submitted.mcp_vref_v
        {
            current.revision = saved.revision;
        }
        return false;
    }
    *current = saved;
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelectedCalibrationPoint {
    Zero,
    Weighted(usize),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct CalibrationDraft {
    calibration: CalibrationFile,
    fit_mode: String,
    preserve_regression_on_zero_change: bool,
}

fn calibration_storage_key_suffix() -> String {
    UrlConfig::base_http()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn calibration_draft_storage_key() -> String {
    format!(
        "{}{}",
        CALIBRATION_DRAFT_STORAGE_KEY_PREFIX,
        calibration_storage_key_suffix()
    )
}

fn load_calibration_draft() -> Option<CalibrationDraft> {
    let raw = persist::get_string(&calibration_draft_storage_key())?;
    let mut draft = serde_json::from_str::<CalibrationDraft>(&raw).ok()?;
    sanitize_calibration_file(&mut draft.calibration);
    Some(draft)
}

fn save_calibration_draft(draft: &CalibrationDraft) {
    let mut draft = draft.clone();
    sanitize_calibration_file(&mut draft.calibration);
    if let Ok(raw) = serde_json::to_string(&draft) {
        persist::set_string(&calibration_draft_storage_key(), &raw);
    }
}

fn clear_calibration_draft() {
    persist::_remove(&calibration_draft_storage_key());
}

fn calibration_layout_cache_storage_key() -> String {
    format!(
        "{}{}",
        CALIBRATION_LAYOUT_CACHE_STORAGE_KEY_PREFIX,
        calibration_storage_key_suffix()
    )
}

fn calibration_file_cache_storage_key() -> String {
    format!(
        "{}{}",
        CALIBRATION_FILE_CACHE_STORAGE_KEY_PREFIX,
        calibration_storage_key_suffix()
    )
}

fn load_cached_calibration_layout() -> Option<CalibrationTabLayout> {
    let raw = persist::get_string(&calibration_layout_cache_storage_key())?;
    let mut value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    // A cache written before the ox tank PT rename names its legacy type.
    super::types::canonicalize_legacy_type_names(&mut value);
    serde_json::from_value::<CalibrationTabLayout>(value).ok()
}

fn save_cached_calibration_layout(layout: &CalibrationTabLayout) {
    if let Ok(raw) = serde_json::to_string(layout) {
        persist::set_string(&calibration_layout_cache_storage_key(), &raw);
    }
}

fn load_cached_calibration_file() -> Option<CalibrationFile> {
    let raw = persist::get_string(&calibration_file_cache_storage_key())?;
    let mut cfg = serde_json::from_str::<CalibrationFile>(&raw).ok()?;
    sanitize_calibration_file(&mut cfg);
    Some(cfg)
}

fn save_cached_calibration_file(cfg: &CalibrationFile) {
    let mut cfg = cfg.clone();
    sanitize_calibration_file(&mut cfg);
    if let Ok(raw) = serde_json::to_string(&cfg) {
        persist::set_string(&calibration_file_cache_storage_key(), &raw);
    }
}

fn is_load_cell(data_type: &str) -> bool {
    matches!(data_type, "KG1000" | "KG50")
}

/// Live Raw must show only a current reading from the board being calibrated:
/// with a sender ([`CalibrationSensorSpec::reading_sender`]) only its rows
/// received within the last 2 s.
#[cfg(test)]
fn latest_raw(data_type: &str, sender: Option<&str>) -> Option<f32> {
    match sender {
        Some(sender) => super::fresh_calibration_value(data_type, sender, now_ms() as i64),
        None => super::latest_telemetry_value(data_type, None, 0),
    }
}

/// [`latest_raw`], but an ADC over-range reading is reported as such so the
/// view shows OVR instead of a number or "no reading".
fn latest_raw_reading(data_type: &str, sender: Option<&str>) -> super::over_range::Reading {
    match sender {
        Some(sender) => super::fresh_calibration_reading(data_type, sender, now_ms() as i64),
        None => super::latest_telemetry_reading(data_type, None, 0),
    }
}

/// A raw-derived metric's text: OVR while the raw reading is over range.
fn ovr_or(over: Option<super::over_range::OverRange>, text: String) -> String {
    over.map_or(text, |state| state.text().to_string())
}

async fn sleep_ms(millis: u64) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(millis as u32).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(millis)).await;
}

/// Result of a live capture: the robust average plus the spread the operator
/// should see, and the mean ADC temperature for load cells.
type CaptureResult = (calibration_capture::CaptureSummary, Option<f32>);

async fn capture_average_raw_sample<F>(
    data_type: String,
    sender: Option<String>,
    samples: usize,
    calibration: CalibrationFile,
    mut on_progress: F,
) -> Result<CaptureResult, String>
where
    F: FnMut(usize, usize),
{
    let target = samples.clamp(1, 5_000);
    let mut raw_samples = Vec::with_capacity(target);
    let mut captured_samples = Vec::with_capacity(target);
    let mut temperatures = Vec::with_capacity(target);
    let load_cell = is_load_cell(&data_type);
    let guard = calibration_capture::load_cell_capture_guard(&data_type, &calibration.kg50_input);
    let mut observations =
        calibration_capture::CaptureObservations::new(super::monotonic_now_ms() as u64);
    while captured_samples.len() < target {
        let now_mono_ms = super::monotonic_now_ms() as u64;
        if observations.stalled(now_mono_ms) {
            return Err(format!(
                "Capture stopped after {}/{} distinct samples: no new sensor reading for 2 seconds. Calibration was not changed.",
                captured_samples.len(),
                target,
            ));
        }
        let row = super::latest_telemetry_row(&data_type, sender.as_deref());
        let next_raw = if let Some(row) = row {
            if row.over_range_at(0).is_some()
                && now_ms() as i64 - super::telemetry_row_received_ms(&row) <= 2_000
            {
                return Err(format!(
                    "Capture stopped after {}/{} samples: the {data_type} ADC channel is over range, so its reading is not valid. Calibration was not changed.",
                    captured_samples.len(),
                    target,
                ));
            }
            let raw = row.values.first().copied().flatten();
            match raw {
                Some(raw)
                    if observations.accept(
                        &row.sender_id,
                        row.timestamp_ms,
                        row.received_timestamp_ms,
                        now_ms() as i64,
                        now_mono_ms,
                        raw,
                    )? =>
                {
                    Some(raw)
                }
                _ => None,
            }
        } else {
            None
        };
        let Some(raw) = next_raw else {
            sleep_ms(20).await;
            continue;
        };
        if load_cell {
            // Die temperature is only an input when a thermal correction is
            // configured for this channel; otherwise it is optional metadata,
            // so a stale temperature cannot block a load-cell capture.
            let temperature = fresh_temperature(sender.as_deref());
            if thermal_correction_enabled(&calibration, &data_type) && temperature.is_none() {
                return Err("Fresh ADC temperature required: a temperature correction is enabled for this load cell".to_string());
            }
            let corrected = thermal_raw(&calibration, &data_type, raw, temperature)
                .ok_or("Invalid thermal calibration")?;
            captured_samples.push(corrected);
            temperatures.extend(temperature);
        } else {
            captured_samples.push(raw);
        }
        raw_samples.push(raw);
        let completed = captured_samples.len();
        if completed == 1 || completed == target || completed % 5 == 0 {
            on_progress(completed, target);
        }
        if completed < target {
            sleep_ms(20).await;
        }
    }
    let summary =
        calibration_capture::summarize_capture(&raw_samples, &captured_samples, guard.as_ref())?;
    let temperature = (!temperatures.is_empty())
        .then(|| temperatures.iter().sum::<f32>() / temperatures.len() as f32);
    Ok((summary, temperature))
}

/// Manual point fields belong to the sensor they were entered or captured on.
#[derive(Clone, Copy)]
struct ManualEntrySignals {
    raw: Signal<String>,
    kg: Signal<String>,
    temperature: Signal<Option<f32>>,
    progress: Signal<String>,
    progress_epoch: Signal<u64>,
}

/// Clear them on a sensor switch so Add/Update Point cannot save one sensor's
/// raw reading (or its ADC temperature) on another sensor's channel.
fn clear_manual_entry(mut entry: ManualEntrySignals) {
    entry.raw.set(String::new());
    entry.kg.set(String::new());
    entry.temperature.set(None);
    entry.progress_epoch += 1;
    entry.progress.set(String::new());
}

fn fmt_fixed(v: Option<f32>, width: usize, prec: usize) -> String {
    match v {
        Some(x) => format!("{x:+width$.prec$}", width = width, prec = prec),
        None => "-".to_string(),
    }
}

fn sensor_raw_precision(sensor: Option<&CalibrationSensorSpec>, default_precision: usize) -> usize {
    sensor
        .and_then(|sensor| sensor.formatter.as_ref())
        .and_then(|formatter| formatter.precision)
        .unwrap_or(default_precision)
}

fn manual_entry_help(unit: calibration_capture::ReadingUnit) -> String {
    use calibration_capture::ReadingUnit;
    match unit {
        ReadingUnit::Volts => "Enter the known mass (kg) and the ADC-pin reading in volts (V), or capture a live reading. Add the point, then Save the selected sensor. The fit is kg vs V.".into(),
        ReadingUnit::Millivolts => "Enter the known mass (kg) and the P6 differential reading in millivolts (mV), or capture a live reading. Add the point, then Save the selected sensor. The fit is kg vs V; mV entries are converted to volts.".into(),
        ReadingUnit::Raw => "Enter the known value and raw reading directly, or capture a live reading. Add the point, then Save the selected sensor.".into(),
    }
}

fn manual_reading_placeholder(unit: calibration_capture::ReadingUnit) -> &'static str {
    use calibration_capture::ReadingUnit;
    match unit {
        ReadingUnit::Volts => "Measured reading (V)",
        ReadingUnit::Millivolts => "Measured reading (mV)",
        ReadingUnit::Raw => "Measured raw sensor value",
    }
}

/// A sensor reading with its unit: volts/millivolts for load cells, the
/// sensor's configured precision for unitless raw sensors.
fn format_reading(
    unit: calibration_capture::ReadingUnit,
    value: f32,
    sensor: Option<&CalibrationSensorSpec>,
) -> String {
    unit.format(value, sensor_raw_precision(sensor, 6))
}

fn format_raw_with_precision(value: f32, precision: usize) -> String {
    format!("{value:.precision$}")
}

fn sanitize_opt_f32(value: &mut Option<f32>) {
    if value.is_some_and(|value| !value.is_finite()) {
        *value = None;
    }
}

fn sanitize_calibration_file(cfg: &mut CalibrationFile) {
    sanitize_opt_f32(&mut cfg.full_mass_kg);
    cfg.weights_kg.retain(|value| value.is_finite());
    for channel in cfg.channels.values_mut() {
        sanitize_opt_f32(&mut channel.linear.m);
        sanitize_opt_f32(&mut channel.linear.b);
        sanitize_opt_f32(&mut channel.zero_raw);
        channel
            .points
            .retain(|point| point.expected.is_finite() && point.raw.is_finite());
        if let Some(fit) = channel.fit.as_mut() {
            sanitize_opt_f32(&mut fit.a);
            sanitize_opt_f32(&mut fit.b);
            sanitize_opt_f32(&mut fit.c);
            sanitize_opt_f32(&mut fit.d);
            sanitize_opt_f32(&mut fit.e);
            sanitize_opt_f32(&mut fit.x0);
        }
    }
}

fn sensors_from_layout(layout: &CalibrationTabLayout) -> Vec<CalibrationSensorSpec> {
    layout.sensors.clone()
}

fn channel_points_by_key(cfg: &CalibrationFile, channel: &str) -> Vec<(f32, f32)> {
    cfg.channels
        .get(channel)
        .map(|c| c.points.iter().map(|p| (p.raw, p.expected)).collect())
        .unwrap_or_default()
}

fn remove_point_by_key(cfg: &mut CalibrationFile, channel: &str, index: usize) -> bool {
    let removed = cfg
        .channels
        .get_mut(channel)
        .and_then(|c| (index < c.points.len()).then(|| c.points.remove(index)));
    if let Some(point) = removed.as_ref() {
        drop_temperature_capture(cfg, channel, point.expected);
    }
    removed.is_some()
}

/// A temperature capture is kept per calibration point; drop it with the point.
fn drop_temperature_capture(cfg: &mut CalibrationFile, channel: &str, expected: f32) {
    let sensor = thermal_sensor(channel);
    if let Some(captures) = cfg.temperature_captures.get_mut(sensor) {
        captures.retain(|capture| (capture.expected - expected).abs() >= 1e-6);
        if captures.is_empty() {
            cfg.temperature_captures.remove(sensor);
        }
    }
}

fn set_zero_raw_by_key(
    cfg: &mut CalibrationFile,
    channel: &str,
    raw: f32,
    preserve_regression: bool,
) {
    let channel = cfg.channels.entry(channel.to_string()).or_default();
    if preserve_regression && let Some(previous_zero_raw) = channel.zero_raw {
        let shift = raw - previous_zero_raw;
        if shift.abs() > f32::EPSILON {
            for point in &mut channel.points {
                point.raw += shift;
            }
        }
    }
    channel.zero_raw = Some(raw);
}

fn upsert_point_by_key(
    cfg: &mut CalibrationFile,
    channel: &str,
    expected: f32,
    raw: f32,
    preserve_regression_on_zero_change: bool,
) {
    if expected.abs() <= 1e-6 {
        set_zero_raw_by_key(cfg, channel, raw, preserve_regression_on_zero_change);
        return;
    }
    let channel = cfg.channels.entry(channel.to_string()).or_default();
    if let Some(p) = channel
        .points
        .iter_mut()
        .find(|p| (p.expected - expected).abs() < 1e-6)
    {
        p.raw = raw;
    } else {
        channel.points.push(CalibrationPoint { expected, raw });
    }
}

fn matching_point_idx(points: &[(f32, f32)], expected: f32) -> Option<usize> {
    points
        .iter()
        .position(|(_, point_expected)| (*point_expected - expected).abs() < 1e-4)
}

fn zero_raw_for_channel_key(cfg: &CalibrationFile, channel: &str) -> Option<f32> {
    cfg.channels.get(channel).and_then(|c| c.zero_raw)
}

fn remove_zero_by_key(cfg: &mut CalibrationFile, channel: &str) -> bool {
    let had_zero = cfg.channels.get_mut(channel).is_some_and(|c| {
        let had_zero = c.zero_raw.is_some();
        c.zero_raw = None;
        had_zero
    });
    if had_zero {
        drop_temperature_capture(cfg, channel, 0.0);
    }
    had_zero
}

fn clear_fit_preview_by_key(cfg: &mut CalibrationFile, channel: &str) {
    if let Some(channel) = cfg.channels.get_mut(channel) {
        channel.linear = ChannelLinear::default();
        channel.fit = None;
    }
}

fn refresh_local_fit_preview(
    cfg: &mut CalibrationFile,
    channel: &str,
    mode: &str,
) -> Result<(), String> {
    if points_for_channel_key(cfg, channel).len() < 2 {
        clear_fit_preview_by_key(cfg, channel);
        return Ok(());
    }
    local_refit_channel(cfg, channel, mode)
}

fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now().max(0.0) as u64
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::from_secs(0))
            .as_millis() as u64
    }
}

fn reset_channel_by_key(cfg: &mut CalibrationFile, channel: &str) {
    cfg.channels.remove(channel);
    cfg.temperature_captures.remove(thermal_sensor(channel));
}

fn points_for_channel_key(cfg: &CalibrationFile, channel: &str) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = cfg
        .channels
        .get(channel)
        .map(|channel| {
            channel
                .points
                .iter()
                .map(|p| (p.raw as f64, p.expected as f64))
                .collect()
        })
        .unwrap_or_default();
    if let Some(zero_raw) = zero_raw_for_channel_key(cfg, channel) {
        points.push((zero_raw as f64, 0.0));
    }
    points
}

fn fit_line(xs: &[f64], ys: &[f64]) -> Result<(f64, f64), String> {
    let n = xs.len() as f64;
    let sx: f64 = xs.iter().sum();
    let sy: f64 = ys.iter().sum();
    let sxx: f64 = xs.iter().map(|x| x * x).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let denom = n * sxx - sx * sx;
    if denom.abs() < 1e-18 {
        return Err("degenerate points for linear fit".to_string());
    }
    Ok(((n * sxy - sx * sy) / denom, (sy * sxx - sx * sxy) / denom))
}

fn fit_line_through_zero(xs: &[f64], ys: &[f64]) -> Result<f64, String> {
    let denom: f64 = xs.iter().map(|x| x * x).sum();
    if denom.abs() < 1e-18 {
        return Err("degenerate points for linear-zero fit".to_string());
    }
    Ok(xs.iter().zip(ys).map(|(x, y)| x * y).sum::<f64>() / denom)
}

fn solve_linear_system(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Result<Vec<f64>, String> {
    let n = a.len();
    if n == 0 || b.len() != n || a.iter().any(|row| row.len() != n) {
        return Err("invalid linear system dimensions".to_string());
    }
    for i in 0..n {
        let mut pivot = i;
        let mut max_abs = a[i][i].abs();
        for (r, row) in a.iter().enumerate().skip(i + 1) {
            if row[i].abs() > max_abs {
                max_abs = row[i].abs();
                pivot = r;
            }
        }
        if max_abs < 1e-18 {
            return Err("degenerate system".to_string());
        }
        if pivot != i {
            a.swap(i, pivot);
            b.swap(i, pivot);
        }
        let pivot_val = a[i][i];
        for item in a[i].iter_mut().skip(i) {
            *item /= pivot_val;
        }
        b[i] /= pivot_val;
        for r in 0..n {
            if r == i {
                continue;
            }
            let factor = a[r][i];
            if factor.abs() < 1e-18 {
                continue;
            }
            let pivot_tail = a[i][i..].to_vec();
            for (dest, pivot_entry) in a[r].iter_mut().skip(i).zip(pivot_tail.iter()) {
                *dest -= factor * *pivot_entry;
            }
            b[r] -= factor * b[i];
        }
    }
    Ok(b)
}

fn fit_poly2(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64), String> {
    let sx: f64 = xs.iter().sum();
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sy: f64 = ys.iter().sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let a = vec![
        vec![sx4, sx3, sx2],
        vec![sx3, sx2, sx],
        vec![sx2, sx, xs.len() as f64],
    ];
    let b = vec![sx2y, sxy, sy];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2]))
}

fn fit_poly2_through_zero(xs: &[f64], ys: &[f64]) -> Result<(f64, f64), String> {
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let det = sx4 * sx2 - sx3 * sx3;
    if det.abs() < 1e-18 {
        return Err("degenerate points for poly2-zero fit".to_string());
    }
    Ok((
        (sx2y * sx2 - sxy * sx3) / det,
        (sx4 * sxy - sx3 * sx2y) / det,
    ))
}

fn fit_poly3(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64, f64), String> {
    let sx: f64 = xs.iter().sum();
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sx5: f64 = xs.iter().map(|x| x * x * x * x * x).sum();
    let sx6: f64 = xs.iter().map(|x| x * x * x * x * x * x).sum();
    let sy: f64 = ys.iter().sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let sx3y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * x * y).sum();
    let a = vec![
        vec![sx6, sx5, sx4, sx3],
        vec![sx5, sx4, sx3, sx2],
        vec![sx4, sx3, sx2, sx],
        vec![sx3, sx2, sx, xs.len() as f64],
    ];
    let b = vec![sx3y, sx2y, sxy, sy];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2], sol[3]))
}

fn fit_poly3_through_zero(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64), String> {
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sx5: f64 = xs.iter().map(|x| x * x * x * x * x).sum();
    let sx6: f64 = xs.iter().map(|x| x * x * x * x * x * x).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let sx3y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * x * y).sum();
    let a = vec![
        vec![sx6, sx5, sx4],
        vec![sx5, sx4, sx3],
        vec![sx4, sx3, sx2],
    ];
    let b = vec![sx3y, sx2y, sxy];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2]))
}

fn fit_poly_degree(xs: &[f64], ys: &[f64], degree: usize) -> Result<Vec<f64>, String> {
    if xs.len() <= degree {
        return Err(format!(
            "need at least {} points for poly{degree} fit",
            degree + 1
        ));
    }
    let n = degree + 1;
    let mut a = vec![vec![0.0; n]; n];
    let mut b = vec![0.0; n];
    for (row, row_values) in a.iter_mut().enumerate().take(n) {
        for (col, slot) in row_values.iter_mut().enumerate().take(n) {
            let power = (2 * degree).saturating_sub(row + col) as i32;
            *slot = xs.iter().map(|x| x.powi(power)).sum();
        }
        let power = degree.saturating_sub(row) as i32;
        b[row] = xs.iter().zip(ys).map(|(x, y)| x.powi(power) * y).sum();
    }
    solve_linear_system(a, b)
}

fn fit_poly4(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64, f64, f64), String> {
    let sol = fit_poly_degree(xs, ys, 4)?;
    Ok((sol[0], sol[1], sol[2], sol[3], sol[4]))
}

fn fit_poly4_through_zero(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64, f64), String> {
    if xs.len() < 4 {
        return Err("need at least 4 points for poly4-zero fit".to_string());
    }
    let a = vec![
        vec![
            xs.iter().map(|x| x.powi(8)).sum(),
            xs.iter().map(|x| x.powi(7)).sum(),
            xs.iter().map(|x| x.powi(6)).sum(),
            xs.iter().map(|x| x.powi(5)).sum(),
        ],
        vec![
            xs.iter().map(|x| x.powi(7)).sum(),
            xs.iter().map(|x| x.powi(6)).sum(),
            xs.iter().map(|x| x.powi(5)).sum(),
            xs.iter().map(|x| x.powi(4)).sum(),
        ],
        vec![
            xs.iter().map(|x| x.powi(6)).sum(),
            xs.iter().map(|x| x.powi(5)).sum(),
            xs.iter().map(|x| x.powi(4)).sum(),
            xs.iter().map(|x| x.powi(3)).sum(),
        ],
        vec![
            xs.iter().map(|x| x.powi(5)).sum(),
            xs.iter().map(|x| x.powi(4)).sum(),
            xs.iter().map(|x| x.powi(3)).sum(),
            xs.iter().map(|x| x.powi(2)).sum(),
        ],
    ];
    let b = vec![
        xs.iter().zip(ys).map(|(x, y)| x.powi(4) * y).sum(),
        xs.iter().zip(ys).map(|(x, y)| x.powi(3) * y).sum(),
        xs.iter().zip(ys).map(|(x, y)| x.powi(2) * y).sum(),
        xs.iter().zip(ys).map(|(x, y)| x * y).sum(),
    ];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2], sol[3]))
}

fn sse_line(xs: &[f64], ys: &[f64], m: f64, b: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (m * x + b)).powi(2))
        .sum()
}

fn sse_poly2(xs: &[f64], ys: &[f64], a: f64, b: f64, c: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (a * x * x + b * x + c)).powi(2))
        .sum()
}

fn sse_poly3(xs: &[f64], ys: &[f64], a: f64, b: f64, c: f64, d: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (a * x.powi(3) + b * x * x + c * x + d)).powi(2))
        .sum()
}

fn sse_poly4(xs: &[f64], ys: &[f64], a: f64, b: f64, c: f64, d: f64, e0: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (a * x.powi(4) + b * x.powi(3) + c * x * x + d * x + e0)).powi(2))
        .sum()
}

fn aic(sse: f64, n: usize, k: usize) -> f64 {
    if n == 0 {
        return f64::INFINITY;
    }
    let s = sse.max(1e-18);
    (n as f64) * (s / n as f64).ln() + 2.0 * (k as f64)
}

fn local_refit_channel(cfg: &mut CalibrationFile, channel: &str, mode: &str) -> Result<(), String> {
    let pts = points_for_channel_key(cfg, channel);
    if pts.len() < 2 {
        return Err("need at least 2 points".to_string());
    }
    let xs: Vec<f64> = pts.iter().map(|(x, _)| *x).collect();
    let ys: Vec<f64> = pts.iter().map(|(_, y)| *y).collect();
    let zero_hint = zero_raw_for_channel_key(cfg, channel)
        .map(|v| v as f64)
        .or_else(|| pts.iter().find(|(_, y)| y.abs() < 1e-9).map(|(x, _)| *x));
    let chosen = if mode == "best" {
        let mut candidates: Vec<(&str, f64)> = Vec::new();
        if let Ok((lin_m, lin_b)) = fit_line(&xs, &ys) {
            candidates.push(("linear", aic(sse_line(&xs, &ys, lin_m, lin_b), xs.len(), 2)));
        }
        if let Some(x0) = zero_hint {
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            if let Ok(m) = fit_line_through_zero(&xs_shift, &ys) {
                candidates.push((
                    "linear_zero",
                    aic(sse_line(&xs_shift, &ys, m, 0.0), xs_shift.len(), 1),
                ));
            }
            if xs.len() >= 2
                && let Ok(v) = fit_poly2_through_zero(&xs_shift, &ys)
            {
                candidates.push((
                    "poly2_zero",
                    aic(sse_poly2(&xs_shift, &ys, v.0, v.1, 0.0), xs_shift.len(), 2),
                ));
            }
            if xs.len() >= 3
                && let Ok(v) = fit_poly3_through_zero(&xs_shift, &ys)
            {
                candidates.push((
                    "poly3_zero",
                    aic(
                        sse_poly3(&xs_shift, &ys, v.0, v.1, v.2, 0.0),
                        xs_shift.len(),
                        3,
                    ),
                ));
            }
            if xs.len() >= 4
                && let Ok(v) = fit_poly4_through_zero(&xs_shift, &ys)
            {
                candidates.push((
                    "poly4_zero",
                    aic(
                        sse_poly4(&xs_shift, &ys, v.0, v.1, v.2, v.3, 0.0),
                        xs_shift.len(),
                        4,
                    ),
                ));
            }
        }
        if xs.len() >= 3
            && let Ok(v) = fit_poly2(&xs, &ys)
        {
            candidates.push((
                "poly2",
                aic(sse_poly2(&xs, &ys, v.0, v.1, v.2), xs.len(), 3),
            ));
        }
        if xs.len() >= 4
            && let Ok(v) = fit_poly3(&xs, &ys)
        {
            candidates.push((
                "poly3",
                aic(sse_poly3(&xs, &ys, v.0, v.1, v.2, v.3), xs.len(), 4),
            ));
        }
        if xs.len() >= 5
            && let Ok(v) = fit_poly4(&xs, &ys)
        {
            candidates.push((
                "poly4",
                aic(sse_poly4(&xs, &ys, v.0, v.1, v.2, v.3, v.4), xs.len(), 5),
            ));
        }
        candidates
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| *m)
            .ok_or_else(|| "no fit candidates".to_string())?
    } else {
        mode
    };
    let channel_slot = cfg.channels.entry(channel.to_string()).or_default();
    match chosen {
        "linear" => {
            let (lin_m, lin_b) = fit_line(&xs, &ys)?;
            channel_slot.linear.m = Some(lin_m as f32);
            channel_slot.linear.b = Some(lin_b as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("linear".to_string()),
                x0: None,
                ..FitMeta::default()
            });
        }
        "linear_zero" => {
            let x0 = zero_hint.ok_or_else(|| "linear_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let m = fit_line_through_zero(&xs_shift, &ys)?;
            channel_slot.linear.m = Some(m as f32);
            channel_slot.linear.b = Some((-m * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("linear".to_string()),
                x0: Some(x0 as f32),
                ..FitMeta::default()
            });
        }
        "poly2" | "parabolic" | "quadratic" => {
            let (a, b, c) = fit_poly2(&xs, &ys)?;
            channel_slot.linear.m = Some(b as f32);
            channel_slot.linear.b = Some(c as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly2".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                ..FitMeta::default()
            });
        }
        "poly2_zero" | "parabolic_zero" | "quadratic_zero" => {
            let x0 = zero_hint.ok_or_else(|| "poly2_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let (a, b) = fit_poly2_through_zero(&xs_shift, &ys)?;
            let m_lin = a + b;
            channel_slot.linear.m = Some(m_lin as f32);
            channel_slot.linear.b = Some((-m_lin * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly2".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(0.0),
                d: Some(0.0),
                x0: Some(x0 as f32),
                ..FitMeta::default()
            });
        }
        "poly3" | "cubic" => {
            let (a, b, c, d) = fit_poly3(&xs, &ys)?;
            channel_slot.linear.m = Some(c as f32);
            channel_slot.linear.b = Some(d as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly3".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(d as f32),
                ..FitMeta::default()
            });
        }
        "poly3_zero" | "cubic_zero" => {
            let x0 = zero_hint.ok_or_else(|| "poly3_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let (a, b, c) = fit_poly3_through_zero(&xs_shift, &ys)?;
            channel_slot.linear.m = Some(c as f32);
            channel_slot.linear.b = Some((-c * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly3".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(0.0),
                x0: Some(x0 as f32),
                ..FitMeta::default()
            });
        }
        "poly4" | "quartic" => {
            let (a, b, c, d, e) = fit_poly4(&xs, &ys)?;
            channel_slot.linear.m = Some(d as f32);
            channel_slot.linear.b = Some(e as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly4".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(d as f32),
                e: Some(e as f32),
                x0: None,
            });
        }
        "poly4_zero" | "quartic_zero" => {
            let x0 = zero_hint.ok_or_else(|| "poly4_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let (a, b, c, d) = fit_poly4_through_zero(&xs_shift, &ys)?;
            channel_slot.linear.m = Some(d as f32);
            channel_slot.linear.b = Some((-d * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly4".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(d as f32),
                e: Some(0.0),
                x0: Some(x0 as f32),
            });
        }
        _ => return Err("invalid fit mode".to_string()),
    }
    Ok(())
}

fn fit_for_channel_key<'a>(cfg: &'a CalibrationFile, channel: &str) -> Option<&'a FitMeta> {
    cfg.channels.get(channel).and_then(|c| c.fit.as_ref())
}

fn fit_mode_candidates_from_meta(meta: &FitMeta) -> &'static [&'static str] {
    match meta.fit_type.as_deref().unwrap_or("linear") {
        "poly4" => {
            if meta.x0.is_some() {
                &["poly4_zero", "quartic_zero"]
            } else {
                &["poly4", "quartic"]
            }
        }
        "poly3" => {
            if meta.x0.is_some() {
                &["poly3_zero", "cubic_zero"]
            } else {
                &["poly3", "cubic"]
            }
        }
        "poly2" => {
            if meta.x0.is_some() {
                &["poly2_zero", "parabolic_zero", "quadratic_zero"]
            } else {
                &["poly2", "parabolic", "quadratic"]
            }
        }
        _ => {
            if meta.x0.is_some() {
                &["linear_zero"]
            } else {
                &["linear"]
            }
        }
    }
}

fn resolved_fit_mode_for_channel_key(
    cfg: &CalibrationFile,
    channel: &str,
    available_modes: &[String],
) -> Option<String> {
    let fit = fit_for_channel_key(cfg, channel)?;
    fit_mode_candidates_from_meta(fit)
        .iter()
        .find(|candidate| available_modes.iter().any(|mode| mode == **candidate))
        .map(|candidate| (*candidate).to_string())
        .or_else(|| fit.fit_type.clone())
}

fn linear_for_channel_key<'a>(
    cfg: &'a CalibrationFile,
    channel: &str,
) -> (&'a ChannelLinear, Option<&'a FitMeta>) {
    static DEFAULT_LINEAR: ChannelLinear = ChannelLinear {
        m: Some(1.0),
        b: Some(0.0),
    };
    cfg.channels
        .get(channel)
        .map(|c| (&c.linear, c.fit.as_ref()))
        .unwrap_or((&DEFAULT_LINEAR, None))
}

fn eval_fit_key(cfg: &CalibrationFile, channel: &str, raw: f32) -> Option<f32> {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    let value = eval_fit_parts(linear, fit, raw)?;
    let zero_raw = cfg
        .channels
        .get(channel)
        .and_then(|channel| channel.zero_raw);
    let zero_offset = zero_raw
        .and_then(|baseline_raw| eval_fit_parts(linear, fit, baseline_raw))
        .unwrap_or(0.0);
    Some(value - zero_offset)
}

fn eval_fit_parts(linear: &ChannelLinear, fit: Option<&FitMeta>, raw: f32) -> Option<f32> {
    let fit_type = fit.and_then(|f| f.fit_type.as_deref());
    if let Some(meta) = fit {
        let x = raw - meta.x0.unwrap_or(0.0);
        if fit_type == Some("poly4") {
            return Some(
                meta.a? * x.powi(4)
                    + meta.b? * x.powi(3)
                    + meta.c.unwrap_or(0.0) * x * x
                    + meta.d.unwrap_or(0.0) * x
                    + meta.e.unwrap_or(0.0),
            );
        }
        if fit_type == Some("poly3") {
            return Some(
                meta.a? * x * x * x
                    + meta.b? * x * x
                    + meta.c.unwrap_or(0.0) * x
                    + meta.d.unwrap_or(0.0),
            );
        }
        if fit_type == Some("poly2") {
            return Some(meta.a? * x * x + meta.b? * x + meta.c.unwrap_or(0.0));
        }
    }
    Some(linear.m? * raw + linear.b.unwrap_or(0.0))
}

fn fit_details_text_key(cfg: &CalibrationFile, channel: &str) -> Option<String> {
    fit_details_text_parts(linear_for_channel_key(cfg, channel))
}

fn fit_details_text_parts((linear, fit): (&ChannelLinear, Option<&FitMeta>)) -> Option<String> {
    let fit_type = fit.and_then(|f| f.fit_type.as_deref()).unwrap_or("linear");

    match fit_type {
        "poly4" => {
            let meta = fit?;
            Some(format!(
                "a={} b={} c={} d={} e={} x0={}",
                fmt_fixed(meta.a, 10, 4),
                fmt_fixed(meta.b, 10, 4),
                fmt_fixed(meta.c, 10, 4),
                fmt_fixed(meta.d, 10, 4),
                fmt_fixed(meta.e, 10, 4),
                fmt_fixed(meta.x0, 10, 4)
            ))
        }
        "poly3" => {
            let meta = fit?;
            Some(format!(
                "a={} b={} c={} d={} x0={}",
                fmt_fixed(meta.a, 10, 4),
                fmt_fixed(meta.b, 10, 4),
                fmt_fixed(meta.c, 10, 4),
                fmt_fixed(meta.d, 10, 4),
                fmt_fixed(meta.x0, 10, 4)
            ))
        }
        "poly2" => {
            let meta = fit?;
            Some(format!(
                "a={} b={} c={} x0={}",
                fmt_fixed(meta.a, 10, 4),
                fmt_fixed(meta.b, 10, 4),
                fmt_fixed(meta.c, 10, 4),
                fmt_fixed(meta.x0, 10, 4)
            ))
        }
        _ => {
            if linear.m.is_none() && linear.b.is_none() && fit.and_then(|f| f.x0).is_none() {
                return None;
            }
            Some(format!(
                "m={} b={} x0={}",
                fmt_fixed(linear.m, 10, 4),
                fmt_fixed(linear.b, 10, 4),
                fmt_fixed(fit.and_then(|f| f.x0), 10, 4)
            ))
        }
    }
}

/// Fit error at a calibration point: fitted kg minus the known kg.
fn point_residual_kg(
    cfg: &CalibrationFile,
    channel: &str,
    reading: f32,
    expected: f32,
) -> Option<f32> {
    eval_fit_key(cfg, channel, reading)
        .map(|fitted| fitted - expected)
        .filter(|value| value.is_finite())
}

/// Average sensitivity of the fit over the captured span (kg per stored
/// unit, i.e. kg/V for load cells): the secant between the lowest and highest
/// reading. Exact for linear fits; a summary for polynomial ones.
fn fit_span_slope(cfg: &CalibrationFile, channel: &str, readings: &[f32]) -> Option<f32> {
    let low = readings
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .min_by(f32::total_cmp)?;
    let high = readings
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .max_by(f32::total_cmp)?;
    if (high - low).abs() <= f32::EPSILON * high.abs().max(1.0) {
        return None;
    }
    let slope =
        (eval_fit_key(cfg, channel, high)? - eval_fit_key(cfg, channel, low)?) / (high - low);
    slope.is_finite().then_some(slope)
}

/// Load-cell fit summary in physical units: kg = f(V).
fn fit_details_text_voltage(
    cfg: &CalibrationFile,
    channel: &str,
    unit: calibration_capture::ReadingUnit,
) -> Option<String> {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    let fit_type = fit.and_then(|f| f.fit_type.as_deref()).unwrap_or("linear");
    let mut readings: Vec<f32> = channel_points_by_key(cfg, channel)
        .iter()
        .map(|(v, _)| *v)
        .collect();
    readings.extend(zero_raw_for_channel_key(cfg, channel));
    let zero = zero_raw_for_channel_key(cfg, channel)
        .or_else(|| fit.and_then(|f| f.x0))
        .map(|v| format!(", zero {}", unit.format(v, 6)))
        .unwrap_or_default();
    if matches!(fit_type, "poly2" | "poly3" | "poly4") {
        let coefficients = fit_details_text_parts((linear, fit))?;
        let slope = fit_span_slope(cfg, channel, &readings)
            .map(|m| format!("; mean slope {m:.4} kg/V over the points"))
            .unwrap_or_default();
        return Some(format!(
            "kg = {fit_type}(V): {coefficients} (x in V){slope}{zero}"
        ));
    }
    let m = linear.m?;
    Some(format!(
        "kg = m·V + b: slope {m:.4} kg/V, intercept {:+.4} kg{zero}",
        linear.b.unwrap_or(0.0)
    ))
}

#[cfg(test)]
#[path = "calibration_sequence_tests.rs"]
mod calibration_sequence_tests;

#[cfg(test)]
mod calibration_eval_tests {
    use super::{
        CalibrationFile, CalibrationPoint, ChannelLinear, GenericCalibrationChannel, eval_fit_key,
        local_refit_channel, set_zero_raw_by_key,
    };
    use std::collections::BTreeMap;

    #[test]
    fn zero_raw_offsets_linear_calibrated_value() {
        let mut channels = BTreeMap::new();
        channels.insert(
            "LOADCELL".to_string(),
            GenericCalibrationChannel {
                linear: ChannelLinear {
                    m: Some(2.0),
                    b: Some(1.0),
                },
                zero_raw: Some(3.0),
                ..Default::default()
            },
        );
        let cfg = CalibrationFile {
            channels,
            ..Default::default()
        };

        assert_eq!(eval_fit_key(&cfg, "LOADCELL", 3.0), Some(0.0));
        assert_eq!(eval_fit_key(&cfg, "LOADCELL", 4.5), Some(3.0));
    }

    #[test]
    fn changing_zero_raw_shifts_existing_points_by_same_delta() {
        let mut channels = BTreeMap::new();
        channels.insert(
            "LOADCELL".to_string(),
            GenericCalibrationChannel {
                zero_raw: Some(10.0),
                points: vec![
                    CalibrationPoint {
                        expected: 5.0,
                        raw: 15.0,
                    },
                    CalibrationPoint {
                        expected: 10.0,
                        raw: 20.0,
                    },
                ],
                ..Default::default()
            },
        );
        let mut cfg = CalibrationFile {
            channels,
            ..Default::default()
        };

        set_zero_raw_by_key(&mut cfg, "LOADCELL", 13.5, true);

        let channel = cfg.channels.get("LOADCELL").expect("channel should exist");
        assert_eq!(channel.zero_raw, Some(13.5));
        assert_eq!(channel.points[0].raw, 18.5);
        assert_eq!(channel.points[1].raw, 23.5);
    }

    #[test]
    fn local_linear_refit_supports_negative_point_values() {
        let mut channels = BTreeMap::new();
        channels.insert(
            "LOADCELL".to_string(),
            GenericCalibrationChannel {
                points: vec![
                    CalibrationPoint {
                        expected: -10.0,
                        raw: 1.0,
                    },
                    CalibrationPoint {
                        expected: 10.0,
                        raw: 3.0,
                    },
                ],
                ..Default::default()
            },
        );
        let mut cfg = CalibrationFile {
            channels,
            ..Default::default()
        };

        local_refit_channel(&mut cfg, "LOADCELL", "linear").expect("linear fit should succeed");

        let channel = cfg.channels.get("LOADCELL").expect("channel should exist");
        assert_eq!(channel.linear.m, Some(10.0));
        assert_eq!(channel.linear.b, Some(-20.0));
    }

    #[test]
    fn changing_zero_raw_without_preserving_regression_keeps_existing_points() {
        let mut channels = BTreeMap::new();
        channels.insert(
            "LOADCELL".to_string(),
            GenericCalibrationChannel {
                zero_raw: Some(10.0),
                points: vec![CalibrationPoint {
                    expected: 5.0,
                    raw: 15.0,
                }],
                ..Default::default()
            },
        );
        let mut cfg = CalibrationFile {
            channels,
            ..Default::default()
        };

        set_zero_raw_by_key(&mut cfg, "LOADCELL", 13.5, false);

        let channel = cfg.channels.get("LOADCELL").expect("channel should exist");
        assert_eq!(channel.zero_raw, Some(13.5));
        assert_eq!(channel.points[0].raw, 15.0);
    }
}

#[component]
pub fn CalibrationTab(
    theme: ThemeConfig,
    can_edit: bool,
    capture_sample_count: usize,
    #[props(default)] context_epoch: Option<Signal<u64>>,
    #[props(default)] on_context_locked: EventHandler<bool>,
    #[props(default)] view_owner: Option<(u64, u64)>,
    #[props(default)] on_context_retired: EventHandler<(u64, u64)>,
) -> Element {
    let original_epoch = context_epoch.map(|epoch| *epoch.peek());
    let settings_owner = super::station_settings_request::use_factory_selected(move || {
        context_epoch
            .zip(original_epoch)
            .is_none_or(|(epoch, original)| original != u64::MAX && *epoch.peek() == original)
    });
    // Immutable scope token: a late old GET/callback cannot retire a new editor.
    let original_view_owner = use_hook(|| view_owner);
    use_future(move || async move {
        let Some(original) = original_view_owner else {
            return;
        };
        loop {
            if !settings_owner.current() {
                on_context_retired.call(original);
                return;
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(250).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });
    let layout_cfg = use_signal(|| None::<CalibrationTabLayout>);
    let sensors = layout_cfg
        .read()
        .as_ref()
        .map(sensors_from_layout)
        .unwrap_or_default();
    let layout_capture_target = layout_cfg
        .read()
        .as_ref()
        .map(|v| v.capture_target_samples)
        .unwrap_or_else(default_capture_target_samples)
        .max(10);
    let effective_capture_sample_count = if capture_sample_count > 0 {
        capture_sample_count
    } else {
        layout_capture_target
    };

    let cfg = use_signal(|| None::<CalibrationFile>);
    let mut context_loaded = use_signal(|| false);
    let mut confirm_discard = use_signal(|| false);
    let can_edit = can_edit && (context_epoch.is_none() || context_loaded());
    let selected_sensor_id = use_signal(|| {
        persist::get_string(CALIBRATION_SELECTED_SENSOR_STORAGE_KEY).unwrap_or_default()
    });
    let fit_mode = use_signal(String::new);
    let known_kg = use_signal(|| "1.0".to_string());
    let manual_kg = use_signal(|| "1.0".to_string());
    let manual_raw = use_signal(String::new);
    let mut manual_temperature = use_signal(|| None::<f32>);
    let selected_point = use_signal(|| None::<SelectedCalibrationPoint>);
    let inspected_point_idx = use_signal(|| None::<SelectedCalibrationPoint>);
    let status = use_signal(|| "Loading calibration...".to_string());
    let dirty = use_signal(|| false);
    let preserve_regression_on_zero_change =
        use_signal(|| persist::get_or(CALIBRATION_PRESERVE_REGRESSION_STORAGE_KEY, "on") != "off");
    let mut manual_capture_busy = use_signal(|| false);
    let manual_capture_progress = use_signal(String::new);
    let manual_capture_progress_epoch = use_signal(|| 0u64);
    let last_sync_poll_ms = use_signal(now_ms);
    let sequence_dialog_open = use_signal(|| false);
    let sequence_dialog_mode = use_signal(|| CaptureMode::SequencePoint);
    let sequence_dialog_weight = use_signal(|| "1.0".to_string());
    let sequence_dialog_captured_raw = use_signal(String::new);
    let sequence_dialog_status = use_signal(String::new);
    let sequence_dialog_replace_existing = use_signal(|| false);
    let sequence_dialog_confirm_reset = use_signal(|| false);
    let sequence_direction = use_signal(|| CaptureDirection::Increasing);
    let sequence_capture_busy = use_signal(|| false);
    let calibration_save_busy = use_signal(|| false);
    // Set when the station refused a save because its calibration moved on.
    let mut stale_save = use_signal(|| None::<String>);
    use_effect(move || {
        on_context_locked.call(
            !context_loaded()
                || *dirty.read()
                || manual_capture_busy()
                || *sequence_capture_busy.read()
                || *calibration_save_busy.read(),
        )
    });

    {
        let mut layout_cfg = layout_cfg;
        let mut status = status;
        use_future(move || async move {
            if let Some(cached_layout) = load_cached_calibration_layout() {
                layout_cfg.set(Some(cached_layout));
            }
            match settings_owner
                .get::<CalibrationTabLayout>("/api/calibration_config")
                .await
            {
                Ok(v) => {
                    save_cached_calibration_layout(&v);
                    layout_cfg.set(Some(v));
                }
                Err(_) if !settings_owner.current() => {
                    if let Some(original) = original_view_owner {
                        on_context_retired.call(original);
                    }
                }
                Err(e) => {
                    if layout_cfg.read().is_some() {
                        status.set(format!(
                            "Backend disconnected. Showing cached calibration layout: {e}"
                        ));
                    } else {
                        status.set(format!(
                                "Failed to load calibration config and no cached layout is available: {e}"
                            ));
                    }
                }
            }
        });
    }

    {
        let sensors = sensors.clone();
        let layout_cfg = layout_cfg;
        let mut selected_sensor_id = selected_sensor_id;
        use_effect(move || {
            if layout_cfg.read().is_none() {
                return;
            }
            let cur = selected_sensor_id.read().clone();
            if sensors.iter().any(|s| s.id == cur) {
                return;
            }
            if let Some(first) = sensors.first() {
                selected_sensor_id.set(first.id.clone());
            } else if !cur.is_empty() {
                selected_sensor_id.set(String::new());
                persist::_remove(CALIBRATION_SELECTED_SENSOR_STORAGE_KEY);
            }
        });
    }
    {
        let selected_sensor_id = selected_sensor_id;
        use_effect(move || {
            let sensor_id = selected_sensor_id.read().clone();
            if sensor_id.trim().is_empty() {
                return;
            }
            persist::set_string(CALIBRATION_SELECTED_SENSOR_STORAGE_KEY, &sensor_id);
        });
    }

    {
        let mut cfg = cfg;
        let mut status = status;
        let mut dirty = dirty;
        let mut fit_mode = fit_mode;
        let mut preserve_regression_on_zero_change = preserve_regression_on_zero_change;
        use_future(move || async move {
            if let Some(cached_cfg) = load_cached_calibration_file() {
                cfg.set(Some(cached_cfg));
                if status.read().starts_with("Loading calibration") {
                    status.set("Showing cached calibration data".to_string());
                }
            }
            if let Some(draft) = load_calibration_draft() {
                cfg.set(Some(draft.calibration));
                fit_mode.set(draft.fit_mode);
                preserve_regression_on_zero_change.set(draft.preserve_regression_on_zero_change);
                dirty.set(true);
                status.set("Restored unsaved calibration changes from this device".to_string());
            }
            match settings_owner
                .get::<CalibrationFile>("/api/calibration")
                .await
            {
                Ok(mut v) => {
                    let input_mismatch = context_epoch.is_some()
                        && *dirty.peek()
                        && cfg
                            .peek()
                            .as_ref()
                            .is_some_and(|draft| draft.kg50_input != v.kg50_input);
                    context_loaded.set(!input_mismatch);
                    if input_mismatch {
                        status.set("The saved draft belongs to a different DAQ input. It was kept on this client. Discard and reload before capturing or saving this input.".into());
                        return;
                    }
                    sanitize_calibration_file(&mut v);
                    save_cached_calibration_file(&v);
                    if *dirty.read() {
                        if cfg.read().is_none() {
                            cfg.set(Some(v));
                        }
                        if status.read().starts_with("Loading calibration") {
                            status.set(
                                "Unsaved local calibration changes restored from this device"
                                    .to_string(),
                            );
                        }
                    } else {
                        cfg.set(Some(v));
                        status.set("Calibration loaded".to_string());
                    }
                }
                Err(_) if !settings_owner.current() => {
                    if let Some(original) = original_view_owner {
                        on_context_retired.call(original);
                    }
                }
                Err(e) => {
                    if cfg.read().is_some() {
                        if !*dirty.read() {
                            status.set(format!(
                                "Backend disconnected. Showing cached calibration data: {e}"
                            ));
                        }
                    } else {
                        status.set(format!("Failed to load: {e}"));
                    }
                }
            }
        });
    }

    {
        let mut manual_capture_progress = manual_capture_progress;
        let manual_capture_progress_epoch = manual_capture_progress_epoch;
        use_effect(move || {
            let message = manual_capture_progress.read().clone();
            // Never clear the live sample counter while a capture runs: only
            // the final result (or error) fades, 5 s after it last changed.
            if message.trim().is_empty() || manual_capture_busy() {
                return;
            }
            let epoch = *manual_capture_progress_epoch.read();
            spawn(async move {
                sleep_ms(5_000).await;
                if *manual_capture_progress_epoch.peek() == epoch
                    && !*manual_capture_busy.peek()
                    && *manual_capture_progress.peek() == message
                {
                    manual_capture_progress.set(String::new());
                }
            });
        });
    }

    {
        let preserve_regression_on_zero_change = preserve_regression_on_zero_change;
        use_effect(move || {
            persist::set_string(
                CALIBRATION_PRESERVE_REGRESSION_STORAGE_KEY,
                if *preserve_regression_on_zero_change.read() {
                    "on"
                } else {
                    "off"
                },
            );
        });
    }

    {
        let cfg = cfg;
        let dirty = dirty;
        let fit_mode = fit_mode;
        let preserve_regression_on_zero_change = preserve_regression_on_zero_change;
        use_effect(move || {
            if !settings_owner.current() {
                return;
            }
            if *dirty.read() {
                if let Some(calibration) = cfg.read().clone() {
                    save_calibration_draft(&CalibrationDraft {
                        calibration,
                        fit_mode: fit_mode.read().clone(),
                        preserve_regression_on_zero_change: *preserve_regression_on_zero_change
                            .read(),
                    });
                }
            } else {
                clear_calibration_draft();
            }
        });
    }

    {
        let mut cfg = cfg;
        let mut status = status;
        let mut last_sync_poll_ms = last_sync_poll_ms;
        let sequence_dialog_open = sequence_dialog_open;
        let dirty = dirty;
        use_effect(move || {
            if *sequence_dialog_open.read() || *dirty.read() {
                return;
            }
            let now = now_ms();
            let last = *last_sync_poll_ms.read();
            if now.saturating_sub(last) < 1_500 {
                return;
            }
            last_sync_poll_ms.set(now);
            let current_cfg = cfg.read().clone();
            spawn(async move {
                match settings_owner
                    .get::<CalibrationFile>("/api/calibration")
                    .await
                {
                    Ok(mut remote_cfg) => {
                        if *dirty.read()
                            || *sequence_dialog_open.read()
                            || cfg.read().as_ref() != current_cfg.as_ref()
                        {
                            return;
                        }
                        context_loaded.set(true);
                        sanitize_calibration_file(&mut remote_cfg);
                        if current_cfg.as_ref() != Some(&remote_cfg) {
                            save_cached_calibration_file(&remote_cfg);
                            cfg.set(Some(remote_cfg));
                            status.set("Calibration synced from backend".to_string());
                        }
                    }
                    Err(_) if !settings_owner.current() => (),
                    Err(err) => {
                        if current_cfg.is_none() {
                            status.set(format!("Failed to load: {err}"));
                        }
                    }
                }
            });
        });
    }

    let selected_id = selected_sensor_id.read().clone();
    let selected_sensor = sensors
        .iter()
        .find(|s| s.id == selected_id)
        .cloned()
        .or_else(|| sensors.first().cloned());
    let raw_precision = sensor_raw_precision(selected_sensor.as_ref(), 6);
    // Load cells are stored in volts; this only chooses V or mV for display/entry.
    let reading_unit = selected_sensor
        .as_ref()
        .map(|sensor| {
            let kg50_input = cfg
                .read()
                .as_ref()
                .map(|c| c.kg50_input.clone())
                .unwrap_or_else(default_kg50_input);
            calibration_capture::reading_unit(&sensor.data_type, &kg50_input)
        })
        .unwrap_or(calibration_capture::ReadingUnit::Raw);
    let channel_key = selected_sensor
        .as_ref()
        .map(|s| s.channel.clone())
        .unwrap_or_default();
    let effective_selected_sensor_id = selected_sensor
        .as_ref()
        .map(|s| s.id.clone())
        .unwrap_or_default();
    let fit_modes = selected_sensor
        .as_ref()
        .map(|s| {
            if s.fit_modes.is_empty() {
                layout_cfg
                    .read()
                    .as_ref()
                    .map(|layout| layout.fit_modes.clone())
                    .filter(|modes| !modes.is_empty())
                    .unwrap_or_default()
            } else {
                s.fit_modes.clone()
            }
        })
        .unwrap_or_default();
    {
        let fit_modes = fit_modes.clone();
        let cfg = cfg;
        let channel_key = channel_key.clone();
        let mut fit_mode = fit_mode;
        use_effect(move || {
            let current = fit_mode.read().clone();
            if fit_modes.iter().any(|m| m == &current) {
                return;
            }
            let seeded = cfg
                .read()
                .as_ref()
                .and_then(|cfg| resolved_fit_mode_for_channel_key(cfg, &channel_key, &fit_modes));
            if let Some(seeded_mode) =
                seeded.filter(|mode| fit_modes.iter().any(|candidate| candidate == mode))
            {
                fit_mode.set(seeded_mode);
                return;
            }
            if let Some(first) = fit_modes.first() {
                fit_mode.set(first.clone());
            }
        });
    }
    let points = cfg
        .read()
        .as_ref()
        .map(|c| channel_points_by_key(c, &channel_key))
        .unwrap_or_default();
    {
        let points = points.clone();
        let mut selected_point = selected_point;
        let manual_kg = manual_kg;
        let zero_raw = cfg
            .read()
            .as_ref()
            .and_then(|c| zero_raw_for_channel_key(c, &channel_key));
        use_effect(move || {
            let Some(selection) = *selected_point.read() else {
                return;
            };
            let expected = match selection {
                SelectedCalibrationPoint::Zero => {
                    if zero_raw.is_none() {
                        selected_point.set(None);
                        return;
                    }
                    0.0
                }
                SelectedCalibrationPoint::Weighted(idx) => {
                    let Some((_, expected)) = points.get(idx).copied() else {
                        selected_point.set(None);
                        return;
                    };
                    expected
                }
            };
            let kg_matches = manual_kg
                .read()
                .parse::<f32>()
                .ok()
                .is_some_and(|value| (value - expected).abs() <= 0.0001);
            if !kg_matches {
                selected_point.set(None);
            }
        });
    }
    {
        let points = points.clone();
        let manual_kg = manual_kg;
        let mut selected_point = selected_point;
        let zero_raw = cfg
            .read()
            .as_ref()
            .and_then(|c| zero_raw_for_channel_key(c, &channel_key));
        use_effect(move || {
            let Ok(kg) = manual_kg.read().parse::<f32>() else {
                return;
            };
            let next_selection = if kg.abs() <= 0.0001 && zero_raw.is_some() {
                Some(SelectedCalibrationPoint::Zero)
            } else {
                matching_point_idx(&points, kg).map(SelectedCalibrationPoint::Weighted)
            };
            if *selected_point.read() != next_selection {
                selected_point.set(next_selection);
            }
        });
    }
    let sequence_has_zero = cfg.read().as_ref().is_some_and(|c| {
        c.channels
            .get(&channel_key)
            .and_then(|channel| channel.zero_raw)
            .is_some()
    });
    let sequence_has_weighted_points = !points.is_empty();
    let fit_type_s = cfg
        .read()
        .as_ref()
        .and_then(|c| fit_for_channel_key(c, &channel_key))
        .and_then(|f| f.fit_type.clone())
        .unwrap_or_else(|| "linear".to_string());
    let fit_meta_text = cfg.read().as_ref().and_then(|c| {
        if reading_unit.is_voltage() {
            fit_details_text_voltage(c, &channel_key, reading_unit)
        } else {
            fit_details_text_key(c, &channel_key)
        }
    });
    let fit_equation_text = fit_meta_text
        .clone()
        .unwrap_or_else(|| format!("{}={}", translate_text("type"), translate_text(&fit_type_s)));
    let fit_color = selected_sensor
        .as_ref()
        .map(|sensor| sensor.fit_color.as_str())
        .filter(|color| !color.trim().is_empty())
        .unwrap_or("#22d3ee");
    let zero_raw = cfg
        .read()
        .as_ref()
        .and_then(|c| zero_raw_for_channel_key(c, &channel_key));
    let mut display_points = Vec::with_capacity(points.len() + usize::from(zero_raw.is_some()));
    if let Some(raw) = zero_raw {
        display_points.push((raw, 0.0, SelectedCalibrationPoint::Zero));
    }
    for (idx, (raw, expected)) in points.iter().copied().enumerate() {
        display_points.push((raw, expected, SelectedCalibrationPoint::Weighted(idx)));
    }

    let plot_w = 900.0_f32;
    let plot_h = 260.0_f32;
    let pad_l = 56.0_f32;
    let pad_r = 14.0_f32;
    let pad_t = 14.0_f32;
    let pad_b = 28.0_f32;
    let mut x_min = display_points
        .iter()
        .map(|(x, _, _)| *x)
        .min_by(f32::total_cmp)
        .unwrap_or(0.0);
    let mut x_max = display_points
        .iter()
        .map(|(x, _, _)| *x)
        .max_by(f32::total_cmp)
        .unwrap_or(1.0);
    let mut y_min = display_points
        .iter()
        .map(|(_, y, _)| *y)
        .min_by(f32::total_cmp)
        .unwrap_or(0.0);
    let mut y_max = display_points
        .iter()
        .map(|(_, y, _)| *y)
        .max_by(f32::total_cmp)
        .unwrap_or(1.0);
    if (x_max - x_min).abs() < 1e-6 {
        x_min -= 1.0;
        x_max += 1.0;
    }
    if (y_max - y_min).abs() < 1e-6 {
        y_min -= 1.0;
        y_max += 1.0;
    }
    let x_pad = (x_max - x_min) * 0.1;
    let y_pad = (y_max - y_min) * 0.15;
    x_min -= x_pad;
    x_max += x_pad;
    y_min -= y_pad;
    y_max += y_pad;
    let sx =
        |x: f32| pad_l + ((x - x_min) / (x_max - x_min)).clamp(0.0, 1.0) * (plot_w - pad_l - pad_r);
    let sy = |y: f32| {
        pad_t + (1.0 - ((y - y_min) / (y_max - y_min)).clamp(0.0, 1.0)) * (plot_h - pad_t - pad_b)
    };
    let scatter_xy: Vec<(f32, f32)> = display_points
        .iter()
        .map(|(x, y, _)| (sx(*x), sy(*y)))
        .collect();
    let fit_path = cfg
        .read()
        .as_ref()
        .map(|c| {
            let samples = 80;
            let mut d = String::new();
            for i in 0..samples {
                let t = i as f32 / (samples - 1) as f32;
                let x = x_min + t * (x_max - x_min);
                if let Some(y) = eval_fit_key(c, &channel_key, x) {
                    let cmd = if d.is_empty() { "M" } else { "L" };
                    d.push_str(&format!("{cmd}{:.2},{:.2} ", sx(x), sy(y)));
                }
            }
            d
        })
        .unwrap_or_default();
    let highlighted_plot_point_idx = (*inspected_point_idx.read()).or(*selected_point.read());
    let inspected_plot_point_idx = *inspected_point_idx.read();
    let active_plot_point = inspected_plot_point_idx.and_then(|selection| {
        display_points
            .iter()
            .find(|(_, _, point)| *point == selection)
            .map(|(raw, expected, _)| (*raw, *expected))
    });
    let active_plot_point_coords = inspected_plot_point_idx.and_then(|selection| {
        display_points
            .iter()
            .position(|(_, _, point)| *point == selection)
            .and_then(|idx| scatter_xy.get(idx).copied())
    });

    let sensor_button_style = |active: bool| {
        if active {
            format!(
                "padding:6px 10px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                theme.info_accent, theme.info_background, theme.info_text
            )
        } else {
            format!(
                "padding:6px 10px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                theme.button_border, theme.button_background, theme.button_text
            )
        }
    };
    let neutral_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    );
    let success_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.notification_border, theme.notification_background, theme.notification_text
    );
    let warning_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.warning_border, theme.warning_background, theme.warning_text
    );
    let error_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.error_border, theme.error_background, theme.error_text
    );
    let input_style = format!(
        "padding:8px 10px; border-radius:10px; border:1px solid {}; background:{}; color:{};",
        theme.border, theme.panel_background_alt, theme.text_primary
    );
    let select_style = input_style.clone();
    let shell_style = format!(
        "padding:12px; display:flex; flex-direction:column; gap:12px; min-height:100%; overflow:visible; color:{}; background:{};",
        theme.text_primary, theme.tab_shell_background
    );
    let section_style = format!(
        "display:flex; flex-direction:column; gap:10px; padding:14px; border:1px solid {}; border-radius:16px; background:{}; box-shadow:0 10px 24px rgba(0,0,0,0.18);",
        theme.tab_shell_border, theme.panel_background
    );
    let toolbar_style = format!(
        "display:flex; gap:8px; flex-wrap:wrap; align-items:center; padding:10px 12px; border:1px solid {}; border-radius:14px; background:{};",
        theme.border_soft, theme.panel_background_alt
    );
    let sequence_points_summary = if display_points.is_empty() {
        "No saved points yet.".to_string()
    } else {
        display_points
            .iter()
            .map(|(raw, expected, _)| {
                let residual = cfg
                    .read()
                    .as_ref()
                    .and_then(|c| point_residual_kg(c, &channel_key, *raw, *expected))
                    .map(|r| format!("  residual {r:+.3} kg"))
                    .unwrap_or_default();
                format!(
                    "{expected:.3} kg <- {}{residual}",
                    reading_unit.format(*raw, raw_precision)
                )
            })
            .chain(
                calibration_capture::step_consistency_warnings(
                    &display_points
                        .iter()
                        .map(|(raw, expected, _)| (*raw, *expected))
                        .collect::<Vec<_>>(),
                )
                .into_iter()
                .map(|warning| format!("Warning: {warning}")),
            )
            .collect::<Vec<_>>()
            .join("\n")
    };
    let active_plot_point_cx = active_plot_point_coords.map(|(cx, _)| cx);
    let active_plot_point_cy = active_plot_point_coords.map(|(_, cy)| cy);
    const GRAPH_POINT_RADIUS_IDLE: f32 = 5.0;
    const GRAPH_POINT_RADIUS_ACTIVE: f32 = 7.0;
    const GRAPH_POINT_TOUCH_RADIUS: f32 = 16.0;
    let point_overlay_height = 86.0_f32;
    let point_overlay_gap_x = 42.0_f32;
    let point_overlay_gap_y = 26.0_f32;
    let point_overlay_width_css = "172px";
    let point_overlay_horizontal_style = active_plot_point_cx.map(|cx| {
        let x_pct = ((cx / plot_w) * 100.0).clamp(0.0, 100.0);
        if x_pct <= 58.0 {
            format!("left:calc({x_pct:.4}% + {point_overlay_gap_x:.1}px);")
        } else {
            let right_pct = (((plot_w - cx) / plot_w) * 100.0).clamp(0.0, 100.0);
            format!("right:calc({right_pct:.4}% + {point_overlay_gap_x:.1}px);")
        }
    });
    let point_overlay_top = active_plot_point_cy.map(|cy| {
        let bottom_space = plot_h - cy;
        let top = if bottom_space > point_overlay_height + point_overlay_gap_y + 10.0 {
            cy + point_overlay_gap_y
        } else {
            cy - point_overlay_height - point_overlay_gap_y
        }
        .clamp(10.0, plot_h - point_overlay_height - 10.0);
        format!("{top:.1}px")
    });
    let point_rows: Vec<(f32, f32, SelectedCalibrationPoint, String, String)> = display_points
        .iter()
        .map(|(raw, expected, selection)| {
            let label = if expected.abs() <= 0.0001 {
                "0.0000 kg (zero)".to_string()
            } else {
                format!("{expected:.4} kg")
            };
            let residual = cfg
                .read()
                .as_ref()
                .and_then(|c| point_residual_kg(c, &channel_key, *raw, *expected))
                .map(|r| format!(" · residual {r:+.3} kg"))
                .unwrap_or_default();
            let raw_label = if reading_unit.is_voltage() {
                format!("{}{residual}", reading_unit.format(*raw, raw_precision))
            } else {
                format!(
                    "raw {}{residual}",
                    format_raw_with_precision(*raw, raw_precision)
                )
            };
            (*raw, *expected, *selection, label, raw_label)
        })
        .collect();
    let plotted_points: Vec<(f32, f32, SelectedCalibrationPoint)> = scatter_xy
        .iter()
        .copied()
        .zip(display_points.iter().map(|(_, _, selection)| *selection))
        .map(|((cx, cy), selection)| (cx, cy, selection))
        .collect();

    if sensors.is_empty() {
        let shell_style = format!(
            "padding:12px; display:flex; flex-direction:column; gap:12px; min-height:100%; overflow:visible; color:{}; background:{};",
            theme.text_primary, theme.tab_shell_background
        );
        let section_style = format!(
            "display:flex; flex-direction:column; gap:10px; padding:14px; border:1px solid {}; border-radius:16px; background:{}; box-shadow:0 10px 24px rgba(0,0,0,0.18);",
            theme.tab_shell_border, theme.panel_background
        );
        return rsx! {
            div { style: "{shell_style}",
                div { style: "{section_style}",
                    h2 { style: "margin:0; color:{theme.text_primary}; font-size:20px;", "Calibration" }
                    div { style: "color:{theme.text_muted}; font-size:13px;", "{status.read()}" }
                    if cfg.read().is_some() {
                        div {
                            style: "padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:13px;",
                            "Showing the last calibration data seen on this device. The backend is disconnected and the sensor layout mapping is currently unavailable."
                        }
                    } else {
                        div {
                            style: "padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:13px;",
                            "No cached calibration layout is available yet for this backend."
                        }
                    }
                }
            }
        };
    }

    rsx! {
        div { class: "gs26-calibration-workspace", style: "{shell_style}",
            if confirm_discard() {
                div {role:"alertdialog",aria_label:"Discard calibration changes",aria_modal:true,style:"position:fixed;inset:0;z-index:4300;display:flex;align-items:center;justify-content:center;padding:20px;background:rgba(0,0,0,.45);",
                    section {class:"gs26-modal",style:"width:min(460px,100%);max-height:calc(var(--gs26-app-height,100dvh) - 40px);overflow:auto;box-sizing:border-box;padding:18px;border-radius:14px;background:{theme.panel_background};color:{theme.text_primary};display:grid;gap:12px;",
                        h3 {style:"margin:0;","Discard unsaved calibration changes?"}
                        p {"This removes this client’s draft only after the current station calibration has loaded. No station calibration is changed."}
                        button {r#type:"button",onclick:move |_|confirm_discard.set(false),"Keep editing"}
                        button {class:"gs26-modal-danger",r#type:"button",onclick:move |_|{
                            confirm_discard.set(false);
                            let mut cfg=cfg;let mut dirty=dirty;let mut status=status;
                            spawn(async move {
                                match settings_owner.get::<CalibrationFile>("/api/calibration").await {
                                    Ok(mut current)=>{sanitize_calibration_file(&mut current);save_cached_calibration_file(&current);cfg.set(Some(current));dirty.set(false);clear_calibration_draft();context_loaded.set(true);stale_save.set(None);status.set("Draft discarded; current station calibration loaded".into());},
                                    Err(_) if !settings_owner.current()=>(),
                                    Err(error)=>status.set(format!("Draft kept: station calibration could not be loaded: {error}")),
                                }
                            });
                        },"Discard and reload"}
                    }
                }
            }

            style { {r#"
                @media (max-width: 1100px) {
                    .gs26-calibration-plot-overlay-desktop { display: none !important; }
                    .gs26-calibration-plot-overlay-mobile { display: block !important; }
                }
                @media (min-width: 1101px) {
                    .gs26-calibration-plot-overlay-mobile { display: none !important; }
                }
            "#} }
            div { style: "{section_style}",
                div { style: "display:flex; align-items:flex-start; justify-content:space-between; gap:12px; flex-wrap:wrap;",
                    div {
                        h2 { style: "margin:0; color:{theme.text_primary}; font-size:20px;", "Calibration" }
                        div { style: "margin-top:4px; color:{theme.text_muted}; font-size:13px;", "Select a sensor, capture known loads, review the fit, then save." }
                        div { role:"status", style:"margin-top:6px;color:{theme.text_secondary};font-size:13px;", "{status.read()}" }
                        if let Some(message) = stale_save.read().clone() {
                            div { class: "gs26-calibration-stale", role: "alert",
                                style: "margin-top:8px; padding:10px 12px; border-radius:12px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:13px; display:grid; gap:8px; max-width:640px;",
                                span { "{message}" }
                                div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                                    button { r#type: "button", style: "{neutral_button_style}",
                                        disabled: *sequence_capture_busy.read() || manual_capture_busy() || *calibration_save_busy.read(),
                                        onclick: move |_| confirm_discard.set(true),
                                        "Reload station calibration…"
                                    }
                                }
                            }
                        }
                        div { style: "margin-top:6px; color:{theme.text_secondary}; font-size:12px;",
                            if can_edit {
                                "Save applies only to the selected sensor. DAQ inputs and station configuration are in Settings → Ground Station."
                            } else {
                                "Current calibration data, active regression, and captured points are shown here."
                            }
                        }
                    }
                    div { style: "display:flex; align-items:center; gap:8px; flex-wrap:wrap;",
                        if *dirty.read() {
                            div { style: "padding:8px 10px; border-radius:12px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:12px; font-weight:700; text-transform:uppercase; letter-spacing:0.04em;", "Unsaved" }
                        } else if context_epoch.is_some() && !context_loaded() {
                            div {role:"status","Loading station calibration"}
                        } else {
                            div { style: "padding:8px 10px; border-radius:12px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:12px; font-weight:700; text-transform:uppercase; letter-spacing:0.04em;", "Saved" }
                        }
                        if *dirty.read() {
                            button {r#type:"button",style:"{neutral_button_style}",disabled:*sequence_capture_busy.read()||manual_capture_busy()||*calibration_save_busy.read(),
                                onclick:move |_|confirm_discard.set(true),"Discard unsaved changes"}
                        }
                        if can_edit {
                            button {
                                r#type: "button",
                                style: "{success_button_style}",
                                disabled: cfg.read().is_none() || !*dirty.read() || *sequence_capture_busy.read() || *calibration_save_busy.read(),
                                onclick: {
                                    let mut cfg = cfg;
                                    let mut status = status;
                                    let mut dirty = dirty;
                                    let mut calibration_save_busy = calibration_save_busy;
                                    let selected_sensor = selected_sensor.clone();
                                    move |_| {
                                        if *calibration_save_busy.read() { return; }
                                        let Some(next) = cfg.read().clone() else {
                                            status.set("No calibration data loaded".to_string());
                                            return;
                                        };
                                        let Some(sensor) = selected_sensor.clone() else { return; };
                                        let request = CalibrationSaveRequest::new(sensor.channel, next.clone());
                                        status.set(format!("Saving {} calibration…", sensor.label));
                                        calibration_save_busy.set(true);
                                        spawn(async move {
                                            match settings_owner.post::<CalibrationSaveRequest, CalibrationFile>("/api/calibration", &request).await {
                                                Ok(mut saved_cfg) => {
                                                    sanitize_calibration_file(&mut saved_cfg);
                                                    save_cached_calibration_file(&saved_cfg);
                                                    let mut current = cfg.read().clone().unwrap_or_default();
                                                    stale_save.set(None);
                                                    if accept_calibration_save(&mut current, &next, saved_cfg) {
                                                        cfg.set(Some(current));
                                                        dirty.set(false);
                                                        clear_calibration_draft();
                                                        status.set("Selected sensor saved; other calibrations preserved".to_string());
                                                    } else {
                                                        cfg.set(Some(current));
                                                        status.set("Earlier calibration saved; newer local edits are preserved. Save again to publish them.".to_string());
                                                    }
                                                }
                                                Err(_) if !settings_owner.current() => return,
                                                Err(e) => {
                                                    // Never overwrite: find out whether the station's calibration
                                                    // moved on, and if so offer a reload instead of a retry.
                                                    let station = if save_refusal_needs_station(&e) {
                                                        settings_owner.get::<CalibrationFile>("/api/calibration").await.ok()
                                                    } else {
                                                        None
                                                    };
                                                    if !settings_owner.current() { return; }
                                                    match save_refusal(&e, &next, station.as_ref()) {
                                                        SaveRefusal::Stale(reason) => {
                                                            let message = stale_save_message(&reason);
                                                            status.set(message.clone());
                                                            stale_save.set(Some(message));
                                                        }
                                                        SaveRefusal::Failed(error) => status.set(format!("Save failed: {error}")),
                                                    }
                                                }
                                            }
                                            calibration_save_busy.set(false);
                                        });
                                    }
                                },
                                "Save"
                            }
                        }
                    }
                }

            div { style: "{toolbar_style}",
                span { style: "color:{theme.text_secondary};", "Sensors" }
                for sensor in sensors.iter().cloned() {
                    button {
                        style: "{sensor_button_style(sensor.id == effective_selected_sensor_id)}",
                        disabled: *dirty.read() || *sequence_capture_busy.read() || *calibration_save_busy.read(),
                        onclick: {
                            let mut selected_sensor_id = selected_sensor_id;
                            let mut selected_point = selected_point;
                            let sensor_id = sensor.id.clone();
                            move |_| {
                                if *selected_sensor_id.peek() != sensor_id {
                                    clear_manual_entry(ManualEntrySignals {
                                        raw: manual_raw,
                                        kg: manual_kg,
                                        temperature: manual_temperature,
                                        progress: manual_capture_progress,
                                        progress_epoch: manual_capture_progress_epoch,
                                    });
                                }
                                selected_sensor_id.set(sensor_id.clone());
                                selected_point.set(None);
                            }
                        },
                        "{sensor.label}"
                    }
                }
            }

            div { style: "display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(190px,1fr));",
                CalibrationLiveMetrics {
                    theme: theme.clone(),
                    selected_sensor: selected_sensor.clone(),
                    calibration: cfg.read().clone(),
                    channel_key: channel_key.clone(),
                }
                {metric_card(&theme, "Active Fit", fit_type_s.clone())}
            }
            }

            div { style: "{section_style}",
            div {
                div { style: "font-size:16px; font-weight:800; color:{theme.text_primary};", "Guided calibration" }
                div { style: "margin-top:4px; color:{theme.text_muted}; font-size:13px; line-height:1.45;", "Choose the direction that matches the physical setup. Capture at least two known loads, let each reading settle, and save only after reviewing the plotted fit." }
            }

            if can_edit {
            div { style: "display:grid; grid-template-columns:repeat(auto-fit,minmax(250px,1fr)); gap:10px;",
                button {
                    r#type: "button",
                    key: "calibration-direction-increasing",
                    disabled: *sequence_capture_busy.read(),
                    style: if *sequence_direction.read() == CaptureDirection::Increasing { "padding:14px; text-align:left; border-radius:14px; border:2px solid var(--cal-accent, #22d3ee); background:rgba(34,211,238,0.10); color:inherit; cursor:pointer;" } else { "padding:14px; text-align:left; border-radius:14px; border:1px solid currentColor; background:transparent; color:inherit; cursor:pointer; opacity:0.78;" },
                    onclick: {
                        let sequence_direction = sequence_direction;
                        move |event| {
                            choose_capture_direction(event, sequence_direction, CaptureDirection::Increasing);
                        }
                    },
                    div { style: "font-weight:800;", "Low to high" }
                    div { style: "margin-top:4px; color:{theme.text_muted}; font-size:12px; line-height:1.4;", "Start unloaded at zero, then add known weights in increasing order." }
                }
                button {
                    r#type: "button",
                    key: "calibration-direction-decreasing",
                    disabled: *sequence_capture_busy.read(),
                    style: if *sequence_direction.read() == CaptureDirection::Decreasing { "padding:14px; text-align:left; border-radius:14px; border:2px solid var(--cal-accent, #22d3ee); background:rgba(34,211,238,0.10); color:inherit; cursor:pointer;" } else { "padding:14px; text-align:left; border-radius:14px; border:1px solid currentColor; background:transparent; color:inherit; cursor:pointer; opacity:0.78;" },
                    onclick: {
                        let sequence_direction = sequence_direction;
                        move |event| {
                            choose_capture_direction(event, sequence_direction, CaptureDirection::Decreasing);
                        }
                    },
                    div { style: "font-weight:800;", "High to low" }
                    div { style: "margin-top:4px; color:{theme.text_muted}; font-size:12px; line-height:1.4;", "Start with the highest known weight, remove weight between points, and finish unloaded at zero." }
                }
            }
            }

            div { style: "display:flex; gap:8px; flex-wrap:wrap; color:{theme.text_secondary}; font-size:12px;",
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "1  Select sensor" }
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "2  Stabilize load" }
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "3  Capture point" }
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "4  Review & save" }
            }

            if can_edit {
            div { style: "{toolbar_style}",
                input {
                    style: "{input_style}",
                    r#type: "number",
                    step: "0.01",
                    placeholder: if *sequence_direction.read() == CaptureDirection::Decreasing { "Current mass — start high (kg)" } else { "Next known mass (kg)" },
                    value: "{known_kg.read()}",
                    disabled: !can_edit,
                    oninput: {
                        let mut known_kg = known_kg;
                        move |e| known_kg.set(e.value())
                    }
                }
                button {
                    style: "{warning_button_style}",
                    disabled: selected_sensor.is_none() || !can_edit || manual_capture_busy(),
                    onclick: {
                        let mut sequence_dialog_open = sequence_dialog_open;
                        let mut sequence_dialog_mode = sequence_dialog_mode;
                        let mut sequence_dialog_weight = sequence_dialog_weight;
                        let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                        let mut sequence_dialog_status = sequence_dialog_status;
                        let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                        let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                        let known_kg = known_kg;
                        let sequence_direction = sequence_direction;
                        move |_| {
                            let descending = *sequence_direction.read() == CaptureDirection::Decreasing;
                            sequence_dialog_mode.set(if descending { CaptureMode::SequencePoint } else { CaptureMode::SequenceZero });
                            sequence_dialog_weight.set(if descending { known_kg.read().clone() } else { "0".to_string() });
                            sequence_dialog_captured_raw.set(String::new());
                            sequence_dialog_status.set(if descending {
                                "Keep the highest known load applied and capture it first. Then remove weight and capture progressively lower points."
                                    .to_string()
                            } else {
                                "Remove all load, allow the reading to settle, and capture zero first."
                                    .to_string()
                            });
                            sequence_dialog_replace_existing.set(true);
                            sequence_dialog_confirm_reset.set(false);
                            sequence_dialog_open.set(true);
                        }
                    },
                    "New sequence…"
                }
                if (*sequence_direction.read() == CaptureDirection::Increasing && sequence_has_zero)
                    || (*sequence_direction.read() == CaptureDirection::Decreasing && sequence_has_weighted_points) {
                    button {
                        style: "{neutral_button_style}",
                        disabled: selected_sensor.is_none() || !can_edit,
                        onclick: {
                            let mut sequence_dialog_open = sequence_dialog_open;
                            let mut sequence_dialog_mode = sequence_dialog_mode;
                            let mut sequence_dialog_weight = sequence_dialog_weight;
                            let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                            let mut sequence_dialog_status = sequence_dialog_status;
                            let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                            let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                            let known_kg = known_kg;
                            move |_| {
                                sequence_dialog_mode.set(CaptureMode::SequencePoint);
                                sequence_dialog_weight.set(known_kg.read().clone());
                                sequence_dialog_captured_raw.set(String::new());
                                sequence_dialog_status.set(
                                    if *sequence_direction.read() == CaptureDirection::Decreasing {
                                        "Remove weight, let the reading settle, enter the lower remaining mass, and capture. Reusing a mass replaces that point."
                                            .to_string()
                                    } else {
                                        "Add weight, let the reading settle, enter the total known mass, and capture. Reusing a mass replaces that point."
                                            .to_string()
                                    },
                                );
                                sequence_dialog_replace_existing.set(false);
                                sequence_dialog_confirm_reset.set(false);
                                sequence_dialog_open.set(true);
                            }
                        },
                        "Continue existing…"
                    }
                }
                if *sequence_direction.read() == CaptureDirection::Decreasing && sequence_has_weighted_points && !sequence_has_zero {
                    button {
                        style: "{success_button_style}",
                        disabled: selected_sensor.is_none() || !can_edit,
                        onclick: {
                            let mut sequence_dialog_open = sequence_dialog_open;
                            let mut sequence_dialog_mode = sequence_dialog_mode;
                            let mut sequence_dialog_weight = sequence_dialog_weight;
                            let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                            let mut sequence_dialog_status = sequence_dialog_status;
                            let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                            let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                            move |_| {
                                sequence_dialog_mode.set(CaptureMode::SequenceZero);
                                sequence_dialog_weight.set("0".to_string());
                                sequence_dialog_captured_raw.set(String::new());
                                sequence_dialog_status.set(
                                    "Remove all load, wait for a stable reading, then capture the final zero point. Existing weighted points will be kept."
                                        .to_string(),
                                );
                                sequence_dialog_replace_existing.set(false);
                                sequence_dialog_confirm_reset.set(false);
                                sequence_dialog_open.set(true);
                            }
                        },
                        "Finish at Zero..."
                    }
                }
            }
            }

            details { style: "border:1px solid {theme.border_soft}; border-radius:14px; background:{theme.panel_background_alt};",
            summary { style: "padding:11px 12px; cursor:pointer; color:{theme.text_secondary}; font-size:13px; font-weight:700;", "Advanced fit and manual point tools" }
            div { style: "display:flex; flex-direction:column; gap:10px; padding:0 10px 10px;",
            div { style: "{toolbar_style}",
                span { style: "color:{theme.text_secondary};", "Regression" }
                if can_edit {
                    select {
                        style: "{select_style}",
                        value: "{fit_mode.read()}",
                        onchange: {
                            let mut fit_mode = fit_mode;
                            move |e| fit_mode.set(e.value())
                        },
                        for mode in fit_modes.iter() {
                            option { value: "{mode}", "{mode}" }
                        }
                    }
                } else {
                    div { style: "padding:8px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-weight:700;", "{fit_mode.read()}" }
                }
                if can_edit {
                    button {
                        style: "{neutral_button_style}",
                        disabled: cfg.read().is_none(),
                        onclick: {
                            let mut cfg = cfg;
                            let selected_sensor = selected_sensor.clone();
                            let fit_mode = fit_mode;
                            let mut status = status;
                            let mut dirty = dirty;
                            move |_| {
                                let Some(mut current_cfg) = cfg.read().clone() else {
                                    status.set("No calibration data loaded".to_string());
                                    return;
                                };
                                let Some(sensor) = selected_sensor.clone() else {
                                    status.set("No sensor selected".to_string());
                                    return;
                                };
                                match local_refit_channel(
                                    &mut current_cfg,
                                    &sensor.channel,
                                    fit_mode.read().as_str(),
                                ) {
                                    Ok(()) => {
                                        cfg.set(Some(current_cfg));
                                        dirty.set(true);
                                        status.set("Refit preview updated locally".to_string());
                                    }
                                    Err(_) if !settings_owner.current() => (),
                                    Err(e) => status.set(format!("Refit failed: {e}")),
                                }
                            }
                        },
                        "Refit"
                    }
                }
            }

            if can_edit {
            div { style: "{toolbar_style}",
                label {
                    style: "display:flex; align-items:center; gap:8px; color:{theme.text_secondary}; font-size:13px;",
                    input {
                        r#type: "checkbox",
                        checked: *preserve_regression_on_zero_change.read(),
                        onchange: {
                            let mut preserve_regression_on_zero_change = preserve_regression_on_zero_change;
                            move |_| {
                                let next = !*preserve_regression_on_zero_change.read();
                                preserve_regression_on_zero_change.set(next);
                            }
                        }
                    }
                    span { "Preserve regression when changing zero point" }
                }
            }
            }
            }
            }

            if can_edit {
            h3 { style: "margin:8px 0 0; font-size:15px;", "Manual calibration point" }
            p { style: "margin:0; font-size:12px; color:{theme.text_muted};", {manual_entry_help(reading_unit)} }
            div { style: "{toolbar_style}",
                input {
                    style: "{input_style}",
                    aria_label: "Known weight or reference value",
                    r#type: "number",
                    step: "any",
                    placeholder: "Known mass (kg)",
                    value: "{manual_kg.read()}",
                    disabled: !can_edit,
                    oninput: {
                        let mut manual_kg = manual_kg;
                        move |e| manual_kg.set(e.value())
                    }
                }
                input {
                    style: "{input_style}",
                    r#type: "number",
                    step: "any",
                    placeholder: "{manual_reading_placeholder(reading_unit)}",
                    aria_label: "Manual sensor reading ({reading_unit.label()})",
                    value: "{manual_raw.read()}",
                    disabled: !can_edit,
                    oninput: {
                        let mut manual_raw = manual_raw;
                        move |e| { manual_temperature.set(None); manual_raw.set(e.value()); }
                    }
                }
                button {
                    style: "{success_button_style}",
                    disabled: cfg.read().is_none() || !can_edit,
                    onclick: {
                        let mut cfg = cfg;
                        let selected_sensor = selected_sensor.clone();
                        let manual_kg = manual_kg;
                        let manual_raw = manual_raw;
                        let fit_mode = fit_mode;
                        let preserve_regression_on_zero_change =
                            preserve_regression_on_zero_change;
                        let mut status = status;
                        let mut dirty = dirty;
                        move |_| {
                            let Ok(kg) = manual_kg.read().parse::<f32>() else {
                                status.set("Invalid manual kg".to_string());
                                return;
                            };
                            // Entered in display units (V or mV); stored in volts.
                            let Some(raw) = reading_unit.parse_entry(&manual_raw.read()) else {
                                status.set(format!("Invalid manual reading ({})", reading_unit.label()));
                                return;
                            };
                            if !kg.is_finite() || !raw.is_finite() {
                                status.set("Weight and reading must be finite numbers".into());
                                return;
                            }
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let selected_channel = sensor.channel.clone();
                            let mut next = cfg.read().clone().unwrap_or_default();
                            upsert_point_by_key(
                                &mut next,
                                &selected_channel,
                                kg,
                                raw,
                                *preserve_regression_on_zero_change.read(),
                            );
                            record_temperature_capture(&mut next, &sensor.data_type, kg, raw, *manual_temperature.read());
                            let refit_err = refresh_local_fit_preview(
                                &mut next,
                                &selected_channel,
                                fit_mode.read().as_str(),
                            )
                            .err();
                            cfg.set(Some(next.clone()));
                            dirty.set(true);
                            if let Some(err) = refit_err {
                                status.set(format!(
                                    "Point updated locally, but preview refit failed: {err}. Keeping the existing backend regression until a valid refit succeeds."
                                ));
                            } else {
                                status.set("Point updated locally and refit preview refreshed. Save to push changes to the backend.".to_string());
                            }
                        }
                    },
                    "Add/Update Point"
                }
                button {
                    style: "{neutral_button_style}",
                    disabled: selected_sensor.is_none() || !can_edit,
                    onclick: {
                        let selected_sensor = selected_sensor.clone();
                        let mut manual_raw = manual_raw;
                        let mut status = status;
                        let mut manual_capture_progress = manual_capture_progress;
                        let mut manual_capture_progress_epoch = manual_capture_progress_epoch;
                        let is_edit_capture = selected_point.read().is_some();
                        move |_| {
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let capture_kind = if is_edit_capture { "edit" } else { "point" };
                            let initial_message = format!(
                                "Capturing {} samples for {} {}...",
                                effective_capture_sample_count, sensor.label, capture_kind
                            );
                            manual_capture_progress_epoch += 1;
                            manual_capture_progress.set(initial_message.clone());
                            status.set(initial_message);
                            let sensor_label = sensor.label.clone();
                            let capture_selection = selected_sensor_id.peek().clone();
                            manual_capture_busy.set(true);
                            spawn(async move {
                                let capture_calibration = cfg.read().clone().unwrap_or_default();
                                match capture_average_raw_sample(
                                    sensor.data_type.clone(),
                                    sensor.reading_sender().map(str::to_owned),
                                    effective_capture_sample_count,
                                    capture_calibration,
                                    |completed, target| {
                                        // A sensor switch clears this capture's progress;
                                        // never write it back for the old sensor.
                                        if *selected_sensor_id.peek() != capture_selection {
                                            return;
                                        }
                                        let progress = format!(
                                            "Capturing samples for {}: {}/{}",
                                            sensor_label, completed, target
                                        );
                                        manual_capture_progress.set(progress.clone());
                                        status.set(progress);
                                    },
                                )
                                .await
                                {
                                    _ if !settings_owner.current() => return,
                                    _ if *selected_sensor_id.peek() != capture_selection => {}
                                    Ok((summary, temperature)) => {
                                        let raw = summary.mean;
                                        manual_temperature.set(temperature);
                                        manual_raw.set(reading_unit.entry_text(raw, sensor_raw_precision(Some(&sensor), 6)));
                                        let done = format!(
                                            "Captured averaged reading {} from {} samples on {} ({}).",
                                            format_reading(reading_unit, raw, Some(&sensor)),
                                            summary.used, sensor.label, summary.stats_text(reading_unit)
                                        );
                                        manual_capture_progress.set(done.clone());
                                        status.set(done);
                                    }
                                    Err(err) => {
                                        manual_capture_progress.set(err.clone());
                                        status.set(err);
                                    }
                                }
                                manual_capture_busy.set(false);
                            });
                        }
                    },
                    if selected_point.read().is_some() { "Capture for Edit" } else { "Capture for Point" }
                }
                // Keep the box while a capture runs so the layout never jumps.
                if manual_capture_busy() || !manual_capture_progress.read().is_empty() {
                    div { role: "status", "aria-live": "polite",
                        style: "padding:6px 10px; min-height:20px; display:flex; align-items:center; font-size:12px; color:{theme.info_text}; border:1px solid {theme.info_accent}; border-radius:999px; background:{theme.info_background}; font-variant-numeric:tabular-nums;",
                        "{manual_capture_progress.read()}"
                    }
                }
            }
            }

            if can_edit {
                if let Some(sensor) = selected_sensor.as_ref() {
                    ManualLinearCalibration {
                        key: "manual-linear-{sensor.channel}",
                        theme: theme.clone(), channel: sensor.channel.clone(),
                        cfg, dirty, status, fit_mode,
                    }
                }
            }
            if can_edit {
            div { style: "{toolbar_style}",
                button {
                    style: "{error_button_style}",
                    disabled: cfg.read().is_none() || selected_point.read().is_none() || !can_edit,
                    onclick: {
                        let mut cfg = cfg;
                        let selected_sensor = selected_sensor.clone();
                        let mut selected_point = selected_point;
                        let fit_mode = fit_mode;
                        let mut status = status;
                        let mut dirty = dirty;
                        move |_| {
                            let Some(selection) = *selected_point.read() else {
                                status.set("Select a point first".to_string());
                                return;
                            };
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let mut next = cfg.read().clone().unwrap_or_default();
                            let removed = match selection {
                                SelectedCalibrationPoint::Zero => {
                                    remove_zero_by_key(&mut next, &sensor.channel)
                                }
                                SelectedCalibrationPoint::Weighted(idx) => {
                                    remove_point_by_key(&mut next, &sensor.channel, idx)
                                }
                            };
                            if !removed {
                                status.set("Invalid selected point".to_string());
                                return;
                            }
                            let refit_err = refresh_local_fit_preview(
                                &mut next,
                                &sensor.channel,
                                fit_mode.read().as_str(),
                            )
                            .err();
                            cfg.set(Some(next.clone()));
                            selected_point.set(None);
                            dirty.set(true);
                            if let Some(err) = refit_err {
                                status.set(format!(
                                    "Point removed locally, but preview refit failed: {err}. Keeping the existing backend regression until a valid refit succeeds."
                                ));
                            } else {
                                status.set("Point removed locally and refit preview refreshed. Save to push changes to the backend.".to_string());
                            }
                        }
                    },
                    "Remove Selected"
                }
                button {
                    style: "{error_button_style}",
                    disabled: cfg.read().is_none() || !can_edit,
                    onclick: {
                        let mut cfg = cfg;
                        let selected_sensor = selected_sensor.clone();
                        let mut selected_point = selected_point;
                        let mut status = status;
                        let mut dirty = dirty;
                        move |_| {
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let mut next = cfg.read().clone().unwrap_or_default();
                            reset_channel_by_key(&mut next, &sensor.channel);
                            cfg.set(Some(next.clone()));
                            selected_point.set(None);
                            dirty.set(true);
                            status.set("Channel reset locally. Save to push changes to the backend.".to_string());
                        }
                    },
                    "Reset Channel"
                }
            }
            }
            }

            div { style: "{section_style}",
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 320px), 1fr)); gap:12px; align-items:start;",
                div { style: "display:flex; flex-direction:column; gap:8px;",
                    div { style: "font-size:13px; font-weight:700; color:{theme.text_secondary}; text-transform:uppercase; letter-spacing:0.04em;", "Points" }
                    div { style: "display:grid; grid-template-columns:1fr; gap:6px; border:1px solid {theme.border}; border-radius:12px; padding:10px; background:{theme.panel_background_alt}; max-height:420px; overflow:auto;",
                for (raw, expected, selection, point_label, raw_label) in point_rows.clone().into_iter() {
                    button {
                        style: if *selected_point.read() == Some(selection) {
                            format!(
                                "text-align:left; padding:8px; border-radius:8px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                                theme.info_accent, theme.info_background, theme.info_text
                            )
                        } else {
                            format!(
                                "text-align:left; padding:8px; border-radius:8px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                                theme.border_soft, theme.panel_background_alt, theme.text_primary
                            )
                        },
                        onclick: {
                            let mut selected_point = selected_point;
                            let mut manual_kg = manual_kg;
                            let mut manual_raw = manual_raw;
                            move |_| {
                                selected_point.set(Some(selection));
                                manual_kg.set(format!("{expected}"));
                                manual_raw.set(reading_unit.entry_text(raw, raw_precision));
                            }
                        },
                        div { style: "font-weight:700;", "{point_label}" }
                        div { style: "font-size:12px; opacity:0.82;", "{raw_label}" }
                    }
                }
                if display_points.is_empty() {
                    div { style: "color:{theme.text_muted};", "(no points for this channel)" }
                }
            }
                }
                div { style: "display:flex; flex-direction:column; gap:10px;",
            div { style: "border:1px solid {theme.border}; border-radius:12px; padding:10px; background:{theme.panel_background_alt}; overflow:visible;",
                div {
                    style: "display:flex; align-items:center; gap:10px; flex-wrap:wrap; padding:6px 8px 10px 8px;",
                    svg { width: "30", height: "10", view_box: "0 0 30 10", style: "display:block; flex:0 0 auto;",
                        line { x1:"2", y1:"5", x2:"28", y2:"5", stroke:"{fit_color}", "stroke-width":"2.5", "stroke-linecap":"round" }
                    }
                    div {
                        style: "color:{fit_color}; font-size:12px; font-weight:700; letter-spacing:0.03em; text-transform:uppercase;",
                        "Calibration Fit"
                    }
                    div {
                        style: "color:{fit_color}; font-family:var(--gs-font-mono); font-variant-numeric:tabular-nums; white-space:pre-wrap; word-break:break-word; line-height:1.45; min-height:20px;",
                        "{fit_equation_text}"
                    }
                }
                div {
                    style: "position:relative; width:100%; height:260px; overflow:visible;",
                    onclick: {
                        let mut inspected_point_idx = inspected_point_idx;
                        move |_| inspected_point_idx.set(None)
                    },
                svg { view_box: "0 0 {plot_w} {plot_h}", style: "width:100%; height:260px; display:block; overflow:visible;",
                    rect { x:"0", y:"0", width:"{plot_w}", height:"{plot_h}", fill:"{theme.panel_background_alt}" }
                    line { x1:"{pad_l}", y1:"{pad_t}", x2:"{pad_l}", y2:"{plot_h - pad_b}", stroke:"{theme.border_strong}", "stroke-width":"1" }
                    line { x1:"{pad_l}", y1:"{plot_h - pad_b}", x2:"{plot_w - pad_r}", y2:"{plot_h - pad_b}", stroke:"{theme.border_strong}", "stroke-width":"1" }
                    if !fit_path.is_empty() {
                        path { d: "{fit_path}", fill:"none", stroke:"{fit_color}", "stroke-width":"2.5" }
                    }
                    for (cx, cy, selection) in plotted_points.clone().into_iter() {
                        circle {
                            cx:"{cx}",
                            cy:"{cy}",
                            r: if highlighted_plot_point_idx == Some(selection) { "{GRAPH_POINT_RADIUS_ACTIVE}" } else { "{GRAPH_POINT_RADIUS_IDLE}" },
                            fill: if highlighted_plot_point_idx == Some(selection) { "{theme.info_accent}" } else { "{theme.warning_text}" },
                            stroke: if highlighted_plot_point_idx == Some(selection) { "{theme.info_text}" } else { "none" },
                            "stroke-width": if highlighted_plot_point_idx == Some(selection) { "1.5" } else { "0" },
                            style: "cursor:pointer;",
                            onmouseenter: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(Some(selection))
                            },
                            onmouseleave: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(None)
                            },
                            onclick: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |evt| {
                                    evt.stop_propagation();
                                    inspected_point_idx.set(Some(selection));
                                }
                            }
                        }
                        circle {
                            cx:"{cx}",
                            cy:"{cy}",
                            r:"{GRAPH_POINT_TOUCH_RADIUS}",
                            fill:"transparent",
                            stroke:"transparent",
                            style:"cursor:pointer;",
                            onmouseenter: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(Some(selection))
                            },
                            onmouseleave: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(None)
                            },
                            onclick: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |evt| {
                                    evt.stop_propagation();
                                    inspected_point_idx.set(Some(selection));
                                }
                            }
                        }
                    }
                    text { x:"6", y:"14", fill:"{theme.text_muted}", "font-size":"11", {format!("y max {:.3}", y_max)} }
                    text { x:"6", y:"{plot_h - pad_b + 4.0}", fill:"{theme.text_muted}", "font-size":"11", {format!("y min {:.3}", y_min)} }
                    text { x:"{pad_l}", y:"{plot_h - 6.0}", fill:"{theme.text_muted}", "font-size":"11", {format!("x min {}", reading_unit.format(x_min, raw_precision))} }
                    text { x:"{plot_w - 130.0}", y:"{plot_h - 6.0}", fill:"{theme.text_muted}", "font-size":"11", {format!("x max {}", reading_unit.format(x_max, raw_precision))} }
                }
                if let (Some((raw, expected)), Some(panel_horizontal_style), Some(panel_top)) = (active_plot_point, point_overlay_horizontal_style.clone(), point_overlay_top.clone()) {
                    div {
                        class: "gs26-calibration-plot-overlay-desktop",
                        style: "position:absolute; {panel_horizontal_style} top:{panel_top}; transform:translateZ(0); width:{point_overlay_width_css}; max-width:calc(100% - 24px); box-sizing:border-box; padding:10px 12px; border-radius:14px; border:1px solid {theme.info_accent}; background:{theme.panel_background}; color:{theme.text_primary}; box-shadow:0 14px 28px rgba(0,0,0,0.28); pointer-events:none; z-index:3; overflow-wrap:anywhere;",
                        div { style: "font-size:11px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em; margin-bottom:6px;", "Selected Point" }
                        div { style: "display:grid; gap:4px; font-size:12px; line-height:1.35;",
                            div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                span { "Value" }
                                span { "{expected:.4} kg" }
                            }
                            div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                span { if reading_unit.is_voltage() { "Reading" } else { "Raw" } }
                                span { "{reading_unit.format(raw, raw_precision)}" }
                            }
                        }
                    }
                }
                }
                div {
                    class: "gs26-calibration-plot-overlay-mobile",
                    style: "display:none; width:100%; box-sizing:border-box; margin-top:10px; min-height:108px;",
                    if let Some((raw, expected)) = active_plot_point {
                        div {
                            style: "width:100%; box-sizing:border-box; padding:10px 12px; border-radius:14px; border:1px solid {theme.info_accent}; background:{theme.panel_background}; color:{theme.text_primary}; box-shadow:0 10px 24px rgba(0,0,0,0.18); overflow-wrap:anywhere;",
                            div { style: "font-size:11px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em; margin-bottom:6px;", "Selected Point" }
                            div { style: "display:grid; gap:4px; font-size:12px; line-height:1.35;",
                                div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                    span { "Value" }
                                    span { "{expected:.4} kg" }
                                }
                                div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                    span { if reading_unit.is_voltage() { "Reading" } else { "Raw" } }
                                    span { "{reading_unit.format(raw, raw_precision)}" }
                                }
                            }
                        }
                    } else {
                        div { style: "font-size:11px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em; margin-bottom:6px;", "Selected Point" }
                        div { style: "padding:10px 12px; border-radius:14px; border:1px dashed {theme.border}; background:{theme.panel_background}; color:{theme.text_muted}; font-size:12px;", "Tap a point to inspect its value and reading." }
                    }
                }
            }
                }
            }
            if let Some(sensor) = selected_sensor.as_ref().filter(|s| matches!(s.data_type.as_str(), "KG1000" | "KG50")) {
                details { class: "gs26-calibration-temperature", style: "{section_style}",
                    summary { style: "cursor:pointer;font-weight:700;", "Temperature calibration and diagnostics — {sensor.label}" }
                    ThermalGeometryPreview { theme: theme.clone() }
                    ThermalCompensationMetrics {
                        theme: theme.clone(),
                        selected_sensor: selected_sensor.clone(),
                        calibration: cfg.read().clone(),
                        channel_key: channel_key.clone(),
                        dirty: *dirty.read(),
                    }
            if can_edit {
                if let Some(sensor) = selected_sensor.as_ref().filter(|s| matches!(s.data_type.as_str(), "KG1000" | "KG50")) {
                    LongZeroPanel { key:"long-zero-{sensor.id}",
                        theme: theme.clone(),
                        sensor: sensor.data_type.clone(),
                        dirty: *dirty.read(),
                        on_applied: { let mut cfg = cfg; let mut dirty = dirty; move |updated: CalibrationFile| { cfg.set(Some(updated)); dirty.set(false); } },
                    }
                }
            }
                    if can_edit {
                        ThermalPointCapture {
                            key: "thermal-point-{sensor.id}",
                            theme: theme.clone(),
                            sensor: sensor.data_type.clone(),
                            dirty: *dirty.read(),
                            on_applied: { let mut cfg = cfg; move |saved: CalibrationFile| { cfg.set(Some(saved)); } },
                        }
                    }

                }
            }

            if *sequence_dialog_open.read() {
                div {
                    style: "position:fixed; inset:0; z-index:4200; display:flex; align-items:center; justify-content:center; padding:20px; background:rgba(0,0,0,0.45);",
                    onclick: {
                        let mut sequence_dialog_open = sequence_dialog_open;
                        move |_| sequence_dialog_open.set(false)
                    },
                    div {
                        class: "gs26-modal",
                        style: "width:min(560px, 100%); max-height:calc(var(--gs26-app-height,100dvh) - 40px); overflow:auto; box-sizing:border-box; display:flex; flex-direction:column; gap:12px; padding:16px; border-radius:16px; border:1px solid {theme.tab_shell_border}; background:{theme.panel_background}; box-shadow:0 16px 40px rgba(0,0,0,0.35);",
                        onclick: move |evt| evt.stop_propagation(),
                        div {
                            style: "display:flex; align-items:flex-start; justify-content:space-between; gap:12px; flex-wrap:wrap;",
                            div {
                                div { style: "font-size:18px; font-weight:700; color:{theme.text_primary};",
                                    if *sequence_dialog_replace_existing.read() { "New sequence" } else { "Continue existing" }
                                }
                                div { style: "margin-top:4px; font-size:13px; color:{theme.text_muted};", "{sequence_dialog_status.read()}" }
                            }
                        }
                        if *sequence_dialog_replace_existing.read() {
                            div {
                                style: "padding:12px; border-radius:12px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text};",
                                div { style: "font-weight:700; margin-bottom:4px;", "Replace Existing Sequence" }
                                div { style: "font-size:13px;", "The first capture in this sequence will replace the current channel calibration points and fit." }
                                label { style: "margin-top:8px; display:flex; align-items:center; gap:8px; font-size:13px;",
                                    input {
                                        r#type: "checkbox",
                                        checked: *sequence_dialog_confirm_reset.read(),
                                        onchange: {
                                            let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                                            move |evt| {
                                                sequence_dialog_confirm_reset
                                                    .set(evt.checked());
                                            }
                                        }
                                    }
                                    span { "I understand this will replace the existing sequence data." }
                                }
                            }
                        }
                        div { style:"font-size:13px;color:{theme.text_secondary};",
                            if *sequence_direction.read() == CaptureDirection::Decreasing { "High to low" } else { "Low to high" }
                            " · Capture the reading at each known mass (kg); the fit is kg vs reading. Prefilled non-zero masses are editable in both sequences; zero captures remain 0 kg."
                        }
                        div { style: "{toolbar_style}",
                            input {
                                style: "{input_style}",
                                r#type: "number",
                                step: "0.01",
                                placeholder: if *sequence_dialog_mode.read() == CaptureMode::SequenceZero { "Sequence zero mass (kg)" } else { "Sequence point mass (kg)" },
                                value: "{sequence_dialog_weight.read()}",
                                disabled: *sequence_dialog_mode.read() == CaptureMode::SequenceZero || *sequence_capture_busy.read(),
                                oninput: {
                                    let mut sequence_dialog_weight = sequence_dialog_weight;
                                    move |e| sequence_dialog_weight.set(e.value())
                                }
                            }
                            input {
                                style: "{input_style}",
                                r#type: "text",
                                readonly: true,
                                placeholder: "Captured reading appears here",
                                value: "{sequence_dialog_captured_raw.read()}",
                            }
                            button {
                                r#type: "button",
                                style: "{success_button_style}",
                                disabled: !can_edit || *sequence_capture_busy.read() || (*sequence_dialog_replace_existing.read() && !*sequence_dialog_confirm_reset.read()),
                                onclick: {
                                    let selected_sensor = selected_sensor.clone();
                                    let known_kg = known_kg;
                                    let mut cfg = cfg;
                                    let mut dirty = dirty;
                                    let mut status = status;
                                    let fit_mode = fit_mode;
                                    let mut sequence_dialog_mode = sequence_dialog_mode;
                                    let mut sequence_dialog_weight = sequence_dialog_weight;
                                    let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                                    let mut sequence_dialog_status = sequence_dialog_status;
                                    let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                                    let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                                    let sequence_direction = sequence_direction;
                                    let mut sequence_dialog_open = sequence_dialog_open;
                                    let mut sequence_capture_busy = sequence_capture_busy;
                                    move |_| {
                                        if *sequence_capture_busy.read() { return; }
                                        let Some(sensor) = selected_sensor.clone() else {
                                            sequence_dialog_status.set("No sensor selected.".to_string());
                                            return;
                                        };
                                        // Freeze the request before awaiting live samples. Changing
                                        // UI controls must not reinterpret or reset an in-flight capture.
                                        let mode = *sequence_dialog_mode.read();
                                        let weight = if mode == CaptureMode::SequenceZero {
                                            0.0
                                        } else {
                                            match sequence_dialog_weight.read().trim().parse::<f32>() {
                                                Ok(value) if value.is_finite() && value.abs() > 1e-6 => value,
                                                _ => {
                                                    sequence_dialog_status.set("Enter a finite non-zero sequence point mass.".to_string());
                                                    return;
                                                }
                                            }
                                        };
                                        let replace_existing = *sequence_dialog_replace_existing.read();
                                        if replace_existing && !*sequence_dialog_confirm_reset.read() { return; }
                                        if cfg.read().is_none() {
                                            sequence_dialog_status.set("Wait for calibration to load before capturing.".to_string());
                                            return;
                                        }
                                        sequence_capture_busy.set(true);
                                        sequence_dialog_status.set(format!(
                                            "Capturing and adding {} live samples for {}...",
                                            effective_capture_sample_count,
                                            sensor.label
                                        ));
                                        let sensor_label = sensor.label.clone();
                                        let capture_selection = selected_sensor_id.peek().clone();
                                        spawn(async move {
                                            let capture_calibration = cfg.read().clone().unwrap_or_default();
                                            match capture_average_raw_sample(
                                                sensor.data_type.clone(),
                                                sensor.reading_sender().map(str::to_owned),
                                                effective_capture_sample_count,
                                                capture_calibration,
                                                |completed, target| {
                                                    sequence_dialog_status.set(format!(
                                                        "Capturing samples for {}: {}/{}",
                                                        sensor_label, completed, target
                                                    ));
                                                },
                                            )
                                            .await
                                            {
                                                Ok(_) if !settings_owner.current() || *selected_sensor_id.peek() != capture_selection => return,
                                                Ok((summary, temperature)) => {
                                                    let (raw, captured) = (summary.mean, summary.used);
                                                    let stats = summary.stats_text(reading_unit);
                                                    let mut next = cfg.read().clone().unwrap_or_default();
                                                    if let Err(error) = apply_sequence_capture(
                                                        &mut next, &sensor.channel, mode, weight, raw, replace_existing,
                                                    ) {
                                                        sequence_dialog_status.set(error);
                                                        sequence_capture_busy.set(false);
                                                        return;
                                                    }
                                                    record_temperature_capture(&mut next, &sensor.data_type, if mode == CaptureMode::SequenceZero { 0.0 } else { weight }, raw, temperature);
                                                    let refit_err = refresh_local_fit_preview(
                                                        &mut next,
                                                        &sensor.channel,
                                                        fit_mode.read().as_str(),
                                                    )
                                                    .err();
                                                    cfg.set(Some(next));
                                                    dirty.set(true);
                                                    sequence_dialog_captured_raw.set(
                                                        format_reading(reading_unit, raw, Some(&sensor)),
                                                    );
                                                    if mode == CaptureMode::SequenceZero {
                                                        if let Some(err) = refit_err.as_ref() {
                                                            status.set(format!(
                                                                "Captured zero for {} locally, but preview refit failed: {}. Keeping the existing backend regression until a valid refit succeeds.",
                                                                sensor.label, err
                                                            ));
                                                        } else {
                                                            status.set(format!(
                                                                "Captured zero for {} locally. Continue adding points, then Save to push changes to the backend.",
                                                                sensor.label
                                                            ));
                                                        }
                                                        if *sequence_direction.read() == CaptureDirection::Decreasing && !replace_existing {
                                                            sequence_dialog_status.set(format!(
                                                                "Final zero captured as {} from {} samples on {} ({}). Review the fit, then save the calibration.",
                                                                format_reading(reading_unit, raw, Some(&sensor)), captured, sensor.label, stats
                                                            ));
                                                            sequence_dialog_open.set(false);
                                                        } else {
                                                            sequence_dialog_mode.set(CaptureMode::SequencePoint);
                                                            sequence_dialog_weight.set(known_kg.read().clone());
                                                            sequence_dialog_replace_existing.set(false);
                                                            sequence_dialog_confirm_reset.set(false);
                                                            sequence_dialog_status.set(format!(
                                                                "Zero captured as {} from {} samples on {} ({}). Add the next known mass and capture again.",
                                                                format_reading(reading_unit, raw, Some(&sensor)), captured, sensor.label, stats
                                                            ));
                                                        }
                                                    } else {
                                                        if let Some(err) = refit_err.as_ref() {
                                                            status.set(format!(
                                                                "Captured {} kg on {} locally, but preview refit failed: {}. Keeping the existing backend regression until a valid refit succeeds.",
                                                                weight, sensor.label, err
                                                            ));
                                                        } else {
                                                            status.set(format!(
                                                                "Captured {} kg on {} locally. Capture another point or Save to push changes to the backend.",
                                                                weight, sensor.label
                                                            ));
                                                        }
                                                        // Only the first capture of a new sequence replaces
                                                        // old data; subsequent high-to-low points must accumulate.
                                                        sequence_dialog_replace_existing.set(false);
                                                        sequence_dialog_confirm_reset.set(false);
                                                        sequence_dialog_status.set(format!(
                                                            "Added/updated {weight} kg as {} from {} samples on {} ({stats}). Enter the next mass and capture again.",
                                                            format_reading(reading_unit, raw, Some(&sensor)),
                                                            captured,
                                                            sensor.label
                                                        ));
                                                    }
                                                }
                                                Err(_) if !settings_owner.current() => return,
                                                Err(err) => sequence_dialog_status.set(err),
                                            }
                                            sequence_capture_busy.set(false);
                                        });
                                    }
                                },
                                if *sequence_dialog_mode.read() == CaptureMode::SequenceZero {
                                    "Capture Zero"
                                } else {
                                    "Capture Averaged Sample"
                                }
                            }
                            if *sequence_direction.read() == CaptureDirection::Decreasing
                                && *sequence_dialog_mode.read() == CaptureMode::SequencePoint
                                && !*sequence_dialog_replace_existing.read() && sequence_has_weighted_points {
                                button {
                                    r#type: "button",
                                    style: "{neutral_button_style}",
                                    disabled: !can_edit || *sequence_capture_busy.read(),
                                    onclick: {
                                        let mut sequence_dialog_mode = sequence_dialog_mode;
                                        let mut sequence_dialog_weight = sequence_dialog_weight;
                                        let mut sequence_dialog_status = sequence_dialog_status;
                                        move |_| {
                                            sequence_dialog_mode.set(CaptureMode::SequenceZero);
                                            sequence_dialog_weight.set("0".to_string());
                                            sequence_dialog_status.set("Remove all load and let the reading settle. Capture Zero to finish; all weighted points are preserved.".to_string());
                                        }
                                    },
                                    "Finish at zero…"
                                }
                            }
                        }
                        div {
                            style: "display:grid; gap:6px; padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt};",
                            div { style: "font-size:12px; font-weight:700; color:{theme.text_secondary}; text-transform:uppercase; letter-spacing:0.04em;", "Current Points" }
                            pre { style: "margin:0; font-size:12px; line-height:1.5; color:{theme.text_primary}; white-space:pre-wrap; word-break:break-word; font-family:var(--gs-font-mono);", "{sequence_points_summary}" }
                        }
                        div { style: "display:flex; justify-content:flex-end; gap:8px; flex-wrap:wrap;",
                            button {
                                style: "{neutral_button_style}",
                                onclick: {
                                    let mut sequence_dialog_open = sequence_dialog_open;
                                    move |_| sequence_dialog_open.set(false)
                                },
                                "Cancel"
                            }
                            button {
                                style: "{success_button_style}",
                                disabled: !can_edit,
                                onclick: {
                                    let mut sequence_dialog_open = sequence_dialog_open;
                                    move |_| {
                                        sequence_dialog_open.set(false);
                                    }
                                },
                                "Done"
                            }
                        }
                    }
                }
            }
            }
        }
    }
}

#[component]
fn CalibrationLiveMetrics(
    theme: ThemeConfig,
    selected_sensor: Option<CalibrationSensorSpec>,
    calibration: Option<CalibrationFile>,
    channel_key: String,
) -> Element {
    let _ = *TELEMETRY_RENDER_EPOCH.read();
    let reading = selected_sensor
        .as_ref()
        .map(|sensor| latest_raw_reading(&sensor.data_type, sensor.reading_sender()));
    let sender = selected_sensor
        .as_ref()
        .and_then(|sensor| sensor.reading_sender());
    let over = reading.and_then(|r| r.over_range());
    let raw = reading.and_then(|r| r.value());
    let unit = selected_sensor
        .as_ref()
        .map(|sensor| {
            let kg50_input = calibration
                .as_ref()
                .map(|c| c.kg50_input.clone())
                .unwrap_or_else(default_kg50_input);
            calibration_capture::reading_unit(&sensor.data_type, &kg50_input)
        })
        .unwrap_or(calibration_capture::ReadingUnit::Raw);
    let raw_precision = sensor_raw_precision(selected_sensor.as_ref(), 6);
    let live_label = if unit.is_voltage() {
        format!("Live reading ({})", unit.label())
    } else {
        "Live Raw".to_string()
    };
    let live_value = if unit.is_voltage() {
        raw.map(|v| unit.entry_text(v, raw_precision))
            .unwrap_or_else(|| "-".into())
    } else {
        fmt_fixed(raw, 12, raw_precision)
    };
    let live_value = ovr_or(over, live_value);
    let value = calibration.as_ref().and_then(|cfg| {
        raw.and_then(|raw| thermal_raw(cfg, &channel_key, raw, fresh_temperature(sender)))
            .and_then(|raw| eval_fit_key(cfg, &channel_key, raw))
    });
    rsx! {
        {metric_card(&theme, &live_label, live_value)}
        {metric_card(&theme, "Calibrated Value", ovr_or(over, fmt_fixed(value, 12, 4)))}
    }
}

#[component]
fn ThermalCompensationMetrics(
    theme: ThemeConfig,
    selected_sensor: Option<CalibrationSensorSpec>,
    calibration: Option<CalibrationFile>,
    channel_key: String,
    dirty: bool,
) -> Element {
    let _ = *TELEMETRY_RENDER_EPOCH.read();
    let reading = selected_sensor
        .as_ref()
        .map(|sensor| latest_raw_reading(sensor.data_type.as_str(), sensor.reading_sender()));
    let over = reading.and_then(|r| r.over_range());
    let raw_live = reading.and_then(|r| r.value());
    let temperature = fresh_temperature(
        selected_sensor
            .as_ref()
            .and_then(|sensor| sensor.reading_sender()),
    );
    let cfg = calibration.as_ref();
    let corrected_raw = cfg
        .and_then(|cfg| raw_live.and_then(|raw| thermal_raw(cfg, &channel_key, raw, temperature)));
    let calibrated_live =
        cfg.and_then(|cfg| corrected_raw.and_then(|raw| eval_fit_key(cfg, &channel_key, raw)));
    let is_loadcell = selected_sensor
        .as_ref()
        .is_some_and(|s| matches!(s.data_type.as_str(), "KG1000" | "KG50"));
    let thermal = cfg.and_then(|cfg| cfg.thermal.get(thermal_sensor(&channel_key)));
    let enabled = thermal.is_some_and(|t| t.raw_per_c != 0.0);
    let state = if cfg.is_none() {
        "Loading calibration"
    } else if !enabled {
        "Off — no temperature correction"
    } else if temperature.is_none() {
        "Waiting for fresh ADC temperature"
    } else {
        "Temperature correction enabled"
    };
    let raw_change = corrected_raw
        .zip(raw_live)
        .map(|(corrected, raw)| corrected - raw);
    let before_thermal =
        cfg.and_then(|cfg| raw_live.and_then(|raw| eval_fit_key(cfg, &channel_key, raw)));
    let weight_change = calibrated_live
        .zip(before_thermal)
        .map(|(after, before)| after - before);

    rsx! {
        if is_loadcell {
            div { style: "grid-column:1 / -1; display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(190px,1fr));",
                div { style: "grid-column:1 / -1; color:{theme.text_primary};",
                    div { style: "display:flex; gap:8px; align-items:center; flex-wrap:wrap;",
                        span { style: "padding:5px 10px; border-radius:999px; background:{theme.info_background}; color:{theme.info_text}; font-size:12px; font-weight:700;", "{state}" }
                        span { style: "font-size:12px; color:{theme.text_muted};", if dirty { "Unsaved preview · Save to apply" } else { "Saved settings · before smoothing" } }
                    }
                    p { style: "font-size:12px; color:{theme.text_muted}; margin:8px 0 0;", "ADC die temperature is a proxy, not the loadcell temperature. Corrected V = V − slope × (temperature − reference)." }
                }
                {metric_card(&theme, "ADC die temperature (°C)", fmt_fixed(temperature, 0, 2))}
                {metric_card(&theme, "Reference temperature (°C)", fmt_fixed(thermal.map(|t| t.reference_c), 0, 2))}
                {metric_card(&theme, "Thermal slope (V/°C)", thermal.map(|t| format!("{:+.6e}", t.raw_per_c)).unwrap_or_else(|| "—".into()))}
                {metric_card(&theme, "Applied change (V)", raw_change.map(|v| format!("{:+.6e}", v)).unwrap_or_else(|| "—".into()))}
                {metric_card(&theme, "Temperature-corrected reading (V)", ovr_or(over, fmt_fixed(corrected_raw, 0, 9)))}
                {metric_card(&theme, "Without temperature correction (kg)", ovr_or(over, fmt_fixed(before_thermal, 0, 4)))}
                {metric_card(&theme, "With temperature correction (kg)", ovr_or(over, fmt_fixed(calibrated_live, 0, 4)))}
                {metric_card(&theme, "Temperature effect (kg)", weight_change.map(|v| format!("{:+.4}", v)).unwrap_or_else(|| "—".into()))}
            }
        }
    }
}

fn metric_card(theme: &ThemeConfig, label: &str, value: String) -> Element {
    rsx! {
        div { style: "padding:10px 12px; border:1px solid {theme.border_soft}; border-radius:12px; background:{theme.panel_background_alt};",
            div { style: "font-size:11px; color:{theme.text_muted}; margin-bottom:4px; text-transform:uppercase; letter-spacing:0.04em;", "{label}" }
            div {
                style: "font-size:14px; color:{theme.text_primary}; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; display:inline-block; min-width:14ch; text-align:right; font-family:var(--gs-font-mono); font-variant-numeric:tabular-nums; font-weight:700;",
                super::over_range::ValueText { text: value }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
struct ThermalCalibration {
    reference_c: f32,
    raw_per_c: f32,
    #[serde(default)]
    points: Vec<[f32; 2]>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct TemperatureCapture {
    expected: f32,
    raw: f32,
    temperature_c: Option<f32>,
}
fn thermal_sensor(channel: &str) -> &str {
    match channel {
        "ch1" => "KG1000",
        "kg50" => "KG50",
        _ => channel,
    }
}
/// The ADC die temperature of the board a load cell is read from.
fn fresh_temperature(sender: Option<&str>) -> Option<f32> {
    super::fresh_calibration_value(
        "DAQ_ADC_TEMPERATURE",
        sender.unwrap_or(LOAD_CELL_SENDER),
        now_ms() as i64,
    )
    .filter(|t| (-40.0..=125.0).contains(t))
}
fn thermal_correction_enabled(cfg: &CalibrationFile, channel: &str) -> bool {
    cfg.thermal
        .get(thermal_sensor(channel))
        .is_some_and(|t| t.raw_per_c != 0.0)
}
fn thermal_raw(
    cfg: &CalibrationFile,
    channel: &str,
    raw: f32,
    temperature: Option<f32>,
) -> Option<f32> {
    let Some(t) = cfg.thermal.get(thermal_sensor(channel)) else {
        return Some(raw);
    };
    if t.raw_per_c == 0.0 {
        return Some(raw);
    }
    let corrected = raw - t.raw_per_c * (temperature? - t.reference_c);
    corrected.is_finite().then_some(corrected)
}
fn record_temperature_capture(
    cfg: &mut CalibrationFile,
    sensor: &str,
    expected: f32,
    corrected_raw: f32,
    temperature_c: Option<f32>,
) {
    if !matches!(sensor, "KG1000" | "KG50") {
        return;
    }
    let drift = cfg
        .thermal
        .get(sensor)
        .and_then(|t| temperature_c.map(|v| t.raw_per_c * (v - t.reference_c)))
        .unwrap_or(0.0);
    let captures = cfg.temperature_captures.entry(sensor.into()).or_default();
    captures.retain(|p| (p.expected - expected).abs() >= 1e-6);
    captures.push(TemperatureCapture {
        expected,
        raw: corrected_raw + drift,
        temperature_c,
    });
}

#[cfg(test)]
mod thermal_calibration_tests {
    use super::*;
    #[test]
    fn capture_temperature_survives_save_and_raw_is_not_double_corrected() {
        let mut cfg = CalibrationFile::default();
        cfg.thermal.insert(
            "KG1000".into(),
            ThermalCalibration {
                reference_c: 20.,
                raw_per_c: 0.2,
                points: vec![],
            },
        );
        let corrected = thermal_raw(&cfg, "ch1", 12., Some(30.)).unwrap();
        assert_eq!(corrected, 10.);
        assert_eq!(thermal_raw(&cfg, "ch1", 12., None), None);
        assert!(thermal_correction_enabled(&cfg, "ch1"));
        record_temperature_capture(&mut cfg, "KG1000", 0., corrected, Some(30.));
        let saved: CalibrationFile =
            serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(saved.temperature_captures["KG1000"][0].raw, 12.);
        assert_eq!(
            saved.temperature_captures["KG1000"][0].temperature_c,
            Some(30.)
        );
        assert_eq!(saved.thermal["KG1000"].raw_per_c, 0.2);
    }

    #[test]
    fn without_a_thermal_correction_temperature_is_not_needed() {
        let cfg = CalibrationFile::default();
        assert!(!thermal_correction_enabled(&cfg, "ch1"));
        assert_eq!(thermal_raw(&cfg, "ch1", 12., None), Some(12.));
        let mut zero = CalibrationFile::default();
        zero.thermal.insert(
            "KG1000".into(),
            ThermalCalibration {
                reference_c: 20.,
                raw_per_c: 0.0,
                points: vec![],
            },
        );
        assert!(!thermal_correction_enabled(&zero, "ch1"));
        assert_eq!(thermal_raw(&zero, "ch1", 12., None), Some(12.));
    }
}

fn thermal_control_style(theme: &ThemeConfig) -> String {
    format!(
        "padding:9px 12px; border:1px solid {}; border-radius:10px; background:{}; color:{}; font:inherit;",
        theme.border_soft, theme.panel_background_alt, theme.text_primary
    )
}

#[component]
fn ThermalPointCapture(
    theme: ThemeConfig,
    sensor: String,
    dirty: bool,
    on_applied: EventHandler<CalibrationFile>,
) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut status = use_signal(|| serde_json::Value::Null);
    let mut message = use_signal(String::new);
    let mut confirmed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let polling_sensor = sensor.clone();
    use_future(move || {
        let sensor = polling_sensor.clone();
        async move {
            loop {
                match settings_owner
                    .get::<serde_json::Value>(&format!(
                        "/api/calibration/thermal_settling?sensor_id={sensor}"
                    ))
                    .await
                {
                    Ok(value) => status.set(value),
                    Err(_) if !settings_owner.current() => return,
                    Err(e) => {
                        status.set(serde_json::Value::Null);
                        message.set(format!("Settling status unavailable: {e}"));
                    }
                }
                sleep_ms(2000).await;
            }
        }
    });
    let snapshot = status.read().clone();
    let ready = snapshot["ready"].as_bool().unwrap_or(false);
    let reason = snapshot["message"]
        .as_str()
        .unwrap_or("Checking load and temperature stability…");
    let progress = snapshot["observed_s"].as_u64().unwrap_or(0).min(120);
    let button = thermal_control_style(&theme);
    rsx! {
        div { style: "padding:16px; border:1px solid {theme.border_soft}; border-radius:12px; display:grid; gap:10px;",
            div { style:"display:flex; justify-content:space-between; gap:12px; align-items:center;",
                strong { "Settled temperature point" }
                span { style:"font-size:12px; color:{theme.text_muted};", if ready { "Ready" } else { "Waiting for settling" } }
            }
            p { style:"margin:0; font-size:13px; color:{theme.text_secondary};", "{reason}" }
            progress { max:"120", value:"{progress}", style:"width:100%; height:6px; accent-color:{theme.info_accent};" }
            p { style:"margin:0; font-size:12px; color:{theme.text_muted};", "Requires two minutes of stable 10-second means: load range ≤0.05 kg for KG1000 or ≤0.005 kg for KG50, and ADC range ≤0.2 °C. This checks readings; it does not prove thermal equilibrium. Collect at least six settled points across ≥0.25 °C, including intermediate temperatures. The slope updates only when the fit is consistent. Repeat during cooling." }
            label { style:"display:flex; align-items:center; gap:8px; font-size:13px;",
                input { r#type:"checkbox", checked:*confirmed.read(), onchange:move|e|confirmed.set(e.checked()) }
                "Loadcell is physically unloaded (taring a load does not count)"
            }
            button { style:"{button}", disabled:dirty || *busy.read() || !ready || !*confirmed.read(),
                onclick:move |_| {
                    busy.set(true);let sensor=sensor.clone();
                    spawn(async move {
                        let body=serde_json::json!({"sensor_id":sensor});
                        match settings_owner.post::<serde_json::Value,CalibrationFile>("/api/calibration/capture_thermal_zero",&body).await {
                            Ok(saved)=>{on_applied.call(saved);message.set("Settled point saved. A consistent fit needs six points across ≥0.25 °C including intermediate temperatures; until then the previous correction is retained. Verify zero and a known mass after fitting.".into());},
                            Err(_) if !settings_owner.current() => return,
                            Err(e) =>message.set(e),
                        }
                        busy.set(false);
                    });
                },
                if *busy.read() { "Saving…" } else { "Capture settled point" }
            }
            if dirty { p { style:"margin:0; font-size:12px; color:{theme.warning_text};", "Save local calibration edits first." } }
            if !message.read().is_empty() { p { role:"status", style:"margin:0; font-size:13px;", "{message}" } }
        }
    }
}

#[component]
fn LongZeroPanel(
    theme: ThemeConfig,
    sensor: String,
    dirty: bool,
    on_applied: EventHandler<CalibrationFile>,
) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut status = use_signal(|| serde_json::Value::Null);
    let mut message = use_signal(String::new);
    let mut duration = use_signal(|| "1800".to_string());
    let mut tau = use_signal(|| "100".to_string());
    let mut known_zero = use_signal(|| false);
    let mut thermal = use_signal(|| true);
    use_future(move || async move {
        loop {
            if let Ok(value) = settings_owner
                .get::<serde_json::Value>("/api/calibration/long_zero")
                .await
            {
                status.set(value);
            }
            sleep_ms(1000).await;
        }
    });
    let snapshot = status.read().clone();
    let running = snapshot["running"].as_bool().unwrap_or(false);
    let id = snapshot["session_id"].as_str().unwrap_or("").to_string();
    let report = &snapshot["report"];
    let same_sensor = snapshot["sensor_id"].as_str() == Some(sensor.as_str());
    let ready = report["noise_ready"].as_bool().unwrap_or(false)
        && !running
        && snapshot["error"].is_null()
        && same_sensor;
    let thermal_ready = report["thermal_ready"].as_bool().unwrap_or(false);
    let quality = &report["thermal_quality"];
    let settled_count = report["settled_points"].as_array().map_or(0, Vec::len);
    let temperature = match (
        report["temperature_min_c"].as_f64(),
        report["temperature_max_c"].as_f64(),
    ) {
        (Some(lo), Some(hi)) => format!("{lo:.2}–{hi:.2} °C"),
        _ => "—".into(),
    };
    let samples = report["samples"].as_u64().unwrap_or(0).to_string();
    let elapsed = format!("{} s", snapshot["elapsed_s"].as_u64().unwrap_or(0));
    let slope = if thermal_ready {
        report["raw_per_c"]
            .as_f64()
            .map(|v| format!("{v:+.4e}"))
            .unwrap_or_else(|| "—".into())
    } else {
        "Not ready".into()
    };
    let disabled_reason = if dirty {
        "Save local calibration edits before applying."
    } else if running {
        "Capture is running. Stop and analyze before applying."
    } else if !ready {
        "Select the captured sensor and finish an error-free capture with ≥1,000 samples over ≥60 seconds."
    } else if *thermal.read() && !thermal_ready {
        "Temperature fit is not ready; see fit quality below. Uncheck temperature drift to apply zero and smoothing only."
    } else {
        "Ready to apply. Verify zero and a known mass afterward."
    };
    let control = thermal_control_style(&theme);
    rsx! {
            details { style:"padding:16px; border:1px solid {theme.border_soft}; border-radius:12px;",
                summary { style:"font-weight:700; cursor:pointer;", "Long zero capture & noise filter" }
                div { style:"display:grid; gap:14px; margin-top:14px;",
                    p { style:"margin:0; color:{theme.text_secondary}; font-size:13px;", "Keep physically unloaded throughout. Readings (V) are retained during warming and cooling; thermal fitting uses only settled two-minute periods. Hold at each temperature until the loadcell has settled." }
                    label { style:"display:flex; align-items:center; gap:8px; font-size:13px;",
                        input { r#type:"checkbox", checked:*known_zero.read(), onchange:move|e|known_zero.set(e.checked()) }
                        "I confirm the loadcell will remain physically unloaded"
                    }
                    div { style:"display:flex; gap:10px; align-items:end; flex-wrap:wrap;",
                        label { style:"display:grid; gap:5px; font-size:12px; color:{theme.text_secondary};", "Duration (seconds)"
                            input { style:"{control}; width:140px;", r#type:"number", min:"60", max:"86400", value:"{duration}", oninput:move|e|duration.set(e.value()) }
                        }
                        button { style:"{control}", disabled:running || !*known_zero.read() || dirty,
                            onclick:move |_| {
                                let body=serde_json::json!({"sensor_id":sensor,"duration_s":duration.read().parse::<u64>().unwrap_or(0),"known_zero":*known_zero.read()});
                                spawn(async move {match settings_owner.post::<serde_json::Value,serde_json::Value>("/api/calibration/long_zero",&body).await {
                                    Ok(v)=>{status.set(v);message.set("Recording readings. Keep unloaded and hold each temperature until settled.".into());},Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e),
                                }});
                            }, "Start capture"
                        }
                        button { style:"{control}", disabled:!running,
                            onclick:{let id=id.clone();move |_| {
                                let body=serde_json::json!({"session_id":id});
                                spawn(async move {match settings_owner.post::<serde_json::Value,serde_json::Value>("/api/calibration/long_zero/stop",&body).await {
                                    Ok(v)=>{status.set(v);message.set("Finishing capture and saving analysis…".into());},Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e),
                                }});
                            }}, "Stop & analyze"
                        }
                    }
                    div { style:"display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(190px,1fr));",
                        {metric_card(&theme,"Capture sensor",snapshot["sensor_id"].as_str().unwrap_or("—").into())}
                        {metric_card(&theme,"Elapsed",elapsed)}
                        {metric_card(&theme,"Accepted samples",samples)}
                        {metric_card(&theme,"ADC temperature range",temperature)}
                        {metric_card(&theme,"Settled periods",settled_count.to_string())}
                        {metric_card(&theme,"Fitted slope (V/°C)",slope)}
                        {metric_card(&theme,"Settled temperature span",quality["span_c"].as_f64().map(|v|format!("{v:.3} °C")).unwrap_or_else(||"—".into()))}
                        {metric_card(&theme,"Slope repeatability margin",quality["slope_margin"].as_f64().map(|v|format!("±{v:.3e} V/°C")).unwrap_or_else(||"—".into()))}
                    }
                    p { role:"status", style:"margin:0; font-size:13px; color:{theme.text_secondary};", {report["settling_message"].as_str().unwrap_or("No settling analysis yet").to_string()} }
                    p { role:"status", style:"margin:0; font-size:13px; color:{theme.text_secondary};", {quality["message"].as_str().unwrap_or("Collect six settled periods across at least 0.25 °C, including intermediate temperatures.").to_string()} }
                    p { style:"margin:0; font-size:12px; color:{theme.text_muted};", "Repeatability margin estimates scatter between settled periods; it does not include systematic errors. Longer captures can qualify with a smaller temperature change, but elapsed time alone does not qualify a fit." }
                    if report["temperature_time_correlation"].as_f64().is_some_and(|v| v.abs()>0.9) {
                        p { style:"margin:0; font-size:13px; color:{theme.warning_text};", "Temperature closely follows elapsed time. Creep or another time-dependent change could look like temperature drift. Repeat during cooling before relying on this correction." }
                    }
                    details {
                        summary { style:"font-size:13px; cursor:pointer;", "Capture quality & saved data" }
                        p { style:"font-size:12px;", {format!("Rejected: {} · Dropped: {}",snapshot["rejected_samples"],snapshot["dropped_samples"])} }
                        p { style:"font-size:12px; overflow-wrap:anywhere;", "CSV: " {snapshot["csv_path"].as_str().unwrap_or("—").to_string()} }
                        p { style:"font-size:12px;", "Error: " {snapshot["error"].as_str().unwrap_or("none").to_string()} }
                        p { style:"font-size:12px;", "Residual noise σ: " {report["residual_sigma_raw"].as_f64().map(|v|format!("{:.5} mV", v * 1000.0)).unwrap_or_else(||"—".into())} }
                        p { style:"font-size:12px;", "Adjacent noise σ: " {report["adjacent_noise_sigma_raw"].as_f64().map(|v|format!("{:.5} mV", v * 1000.0)).unwrap_or_else(||"—".into())} }
                    }
                    div { style:"border-top:1px solid {theme.border_soft}; padding-top:14px; display:grid; gap:10px;",
                        label { style:"display:flex; gap:8px; align-items:center; font-size:13px;",
                            input {r#type:"checkbox",checked:*thermal.read(),onchange:move|e|thermal.set(e.checked())}
                            "Apply fitted temperature drift"
                        }
                        div { style:"display:flex; align-items:end; gap:10px; flex-wrap:wrap;",
                            label { style:"display:grid; gap:5px; font-size:12px; color:{theme.text_secondary};", "Smoothing time constant (ms)"
                                input { style:"{control}; width:140px;", r#type:"number",min:"0",max:"2000",value:"{tau}",oninput:move|e|tau.set(e.value()) }
                            }
                            button { style:"{control}", disabled:!ready || dirty || (*thermal.read() && !thermal_ready),
                                onclick:move |_| {
                                    let body=serde_json::json!({"session_id":id,"apply_thermal":*thermal.read(),"tau_ms":tau.read().parse::<f32>().unwrap_or(-1.)});
                                    spawn(async move {match settings_owner.post::<serde_json::Value,CalibrationFile>("/api/calibration/long_zero/apply",&body).await {
                                        Ok(v)=>{on_applied.call(v);message.set("Calibration saved and sent to DAQ. Verify zero and a known mass.".into());},Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e),
                                    }});
                                }, if *thermal.read() { "Apply temperature, zero & filter" } else { "Apply zero & filter" }
                            }
                        }
                        p { style:"margin:0; font-size:13px; color:{theme.text_secondary};", "{disabled_reason}" }
                        p { style:"margin:0; font-size:12px; color:{theme.text_muted};", "0 ms disables smoothing. At 100 ms, steps take about 300 ms to reach 95%. Raw recordings remain unfiltered." }
                    }
                    if !message.read().is_empty() { p { role:"status", style:"margin:0; font-size:13px;", "{message}" } }
                }
            }
        }
}

// Lumped, uniform-temperature steel envelope; an illustrative boundary-condition
// model, not a source of live cell temperature or signed zero-drift coefficients.
fn steel_lag_preview(v: [f64; 8]) -> Option<(f64, f64, f64)> {
    let [
        diameter_mm,
        height_mm,
        mass_kg,
        heat_capacity,
        h,
        initial,
        ambient,
        minutes,
    ] = v;
    if v.iter().any(|x| !x.is_finite())
        || diameter_mm <= 0.
        || height_mm <= 0.
        || mass_kg <= 0.
        || heat_capacity <= 0.
        || h <= 0.
        || minutes < 0.
        || !(-40.0..=125.0).contains(&initial)
        || !(-40.0..=125.0).contains(&ambient)
    {
        return None;
    }
    let radius = diameter_mm / 2000.;
    let area = 2. * std::f64::consts::PI * radius * (radius + height_mm / 1000.);
    let tau = mass_kg * heat_capacity / (h * area);
    let temperature = ambient + (initial - ambient) * (-minutes * 60. / tau).exp();
    (tau.is_finite() && temperature.is_finite()).then_some((
        tau / 60.,
        -0.05_f64.ln() * tau / 60.,
        temperature,
    ))
}

#[component]
fn ThermalGeometryPreview(theme: ThemeConfig) -> Element {
    let mut values =
        use_signal(|| ["74", "34", "1.15", "470", "10", "23", "25", "30"].map(str::to_owned));
    let parsed: Option<Vec<f64>> = values.read().iter().map(|v| v.parse().ok()).collect();
    let result = parsed
        .and_then(|v| v.try_into().ok())
        .and_then(steel_lag_preview);
    let control = thermal_control_style(&theme);
    let labels = [
        "Diameter (mm)",
        "Height (mm)",
        "Estimated mass (kg)",
        "Steel heat capacity (J/kg·K)",
        "Surface heat transfer (W/m²·K)",
        "Initial body temperature (°C)",
        "Ambient temperature (°C)",
        "Time after change (min)",
    ];
    rsx! {
        details { style:"padding:16px; border:1px solid {theme.border_soft}; border-radius:12px;",
            summary { style:"font-weight:700; cursor:pointer;", "Steel geometry · thermal lag preview" }
            div { style:"display:grid; gap:12px; margin-top:14px;",
                p { style:"margin:0; font-size:13px; color:{theme.text_secondary};", "Explore how slowly a steel body might follow an ambient temperature change. Defaults approximate a DYLF-102-sized solid cylinder (74 × 34 mm); mass and material properties are assumptions. Adjust them to match your cell." }
                div { style:"display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(190px,1fr));",
                    for (i, label) in labels.iter().enumerate() {
                        label { style:"display:grid; gap:5px; font-size:12px; color:{theme.text_secondary};", "{label}"
                            input { style:"{control}; width:100%; box-sizing:border-box;", r#type:"number", step:"any", value:"{values.read()[i]}",
                                oninput:move |e| values.write()[i] = e.value() }
                        }
                    }
                }
                if let Some((tau, settled, temperature)) = result {
                    div { style:"display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(190px,1fr));",
                        {metric_card(&theme, "63% response time", format!("{tau:.1} min"))}
                        {metric_card(&theme, "95% response time", format!("{settled:.1} min"))}
                        {metric_card(&theme, "Predicted body temperature", format!("{temperature:.2} °C"))}
                    }
                } else {
                    p { role:"status", "Enter positive dimensions, mass, heat capacity and heat transfer, a nonnegative time, and temperatures from −40 to 125 °C." }
                }
                p { style:"margin:0; font-size:12px; color:{theme.text_muted};", "Illustration only · edits stay in this preview. Assumes a uniform body temperature and a sudden, constant ambient change. Mount conduction, sunlight, internal cutouts and changing airflow are omitted. This does not change telemetry or calibration, determine kg/°C, or prove settling. ADC die temperature is not the ambient input. Use a body-mounted temperature probe to validate the estimate." }
            }
        }
    }
}

#[cfg(test)]
mod steel_preview_tests {
    use super::steel_lag_preview;
    #[test]
    fn thermal_response_has_correct_limits_and_mass_scaling() {
        let v = [74., 34., 1.15, 470., 10., 23., 25., 0.];
        let (tau, t95, initial) = steel_lag_preview(v).unwrap();
        assert_eq!(initial, 23.);
        assert!((t95 / tau - 2.995732).abs() < 1e-5);
        let mut end = v;
        end[7] = t95;
        assert!((steel_lag_preview(end).unwrap().2 - 24.9).abs() < 1e-10);
        end[5] = 25.;
        end[6] = 23.;
        assert!((steel_lag_preview(end).unwrap().2 - 23.1).abs() < 1e-10);
        let mut doubled = v;
        doubled[2] *= 2.;
        assert_eq!(steel_lag_preview(doubled).unwrap().0, 2. * tau);
        for (i, value) in [(0, 0.), (2, -1.), (4, 0.), (5, f64::NAN), (7, -1.)] {
            let mut invalid = v;
            invalid[i] = value;
            assert!(steel_lag_preview(invalid).is_none());
        }
    }
}

#[component]
fn ManualLinearCalibration(
    theme: ThemeConfig,
    channel: String,
    mut cfg: Signal<Option<CalibrationFile>>,
    mut dirty: Signal<bool>,
    mut status: Signal<String>,
    mut fit_mode: Signal<String>,
) -> Element {
    let mut slope = use_signal(String::new);
    let mut offset = use_signal(|| "0".to_string());
    // Load-cell channels are fitted as kg = slope × volts + offset.
    let load_cell = matches!(channel.as_str(), "ch1" | "kg50");
    let help = if load_cell {
        "kg = slope (kg/V) × temperature-corrected reading (V) + offset (kg). Applying replaces this sensor's fit and clears its separate tare; captured points are retained. Save to publish."
    } else {
        "Output = slope × temperature-corrected raw + offset. Applying replaces this sensor's fit and clears its separate tare; captured points are retained. Save to publish."
    };
    let (slope_placeholder, offset_placeholder) = if load_cell {
        ("Slope (kg/V)", "Offset (kg)")
    } else {
        ("Slope", "Offset")
    };
    rsx! {
        details { style: "padding:12px; border:1px solid {theme.border_soft}; border-radius:10px;",
            summary { style: "font-weight:700; cursor:pointer;", "Manual slope and offset" }
            p { style: "font-size:12px; color:{theme.text_muted};", "{help}" }
            div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                input { r#type: "number", step: "any", aria_label: "Calibration slope", placeholder: "{slope_placeholder}", value: "{slope}", oninput: move |e| slope.set(e.value()) }
                input { r#type: "number", step: "any", aria_label: "Calibration offset", placeholder: "{offset_placeholder}", value: "{offset}", oninput: move |e| offset.set(e.value()) }
                button { r#type: "button", disabled: cfg.read().is_none(),
                    onclick: move |_| {
                        let (Ok(m), Ok(b)) = (slope.read().parse::<f32>(), offset.read().parse::<f32>()) else {
                            status.set("Enter numeric slope and offset".into()); return;
                        };
                        let Some(mut next) = cfg.read().clone() else { return; };
                        match apply_manual_linear(&mut next, &channel, m, b) {
                            Ok(()) => { cfg.set(Some(next)); dirty.set(true); fit_mode.set("linear".into()); status.set("Manual coefficients applied locally to this sensor. Save to publish.".into()); }
                            Err(error) => status.set(error),
                        }
                    }, "Apply to selected sensor"
                }
            }
        }
    }
}

#[cfg(test)]
mod manual_linear_tests {
    use super::*;
    #[test]
    fn manual_fit_changes_only_selected_sensor_and_clears_its_old_tare() {
        let mut cfg = CalibrationFile::default();
        apply_manual_linear(&mut cfg, "ch1", 100.0, 2.0).unwrap();
        let other = cfg.channels["ch1"].clone();
        apply_manual_linear(&mut cfg, "kg50", 200.0, -3.0).unwrap();
        cfg.channels.get_mut("kg50").unwrap().zero_raw = Some(7.0);
        apply_manual_linear(&mut cfg, "kg50", 300.0, -4.0).unwrap();
        assert_eq!(cfg.channels["ch1"], other);
        assert_eq!(cfg.channels["kg50"].zero_raw, None);
        assert_eq!(eval_fit_key(&cfg, "kg50", 0.01), Some(-1.0));
        let before = cfg.clone();
        assert!(apply_manual_linear(&mut cfg, "kg50", f32::NAN, 0.0).is_err());
        assert_eq!(cfg, before);
    }
}

#[cfg(test)]
mod capture_safeguard_tests {
    use super::*;

    fn with_kg1000_captures() -> CalibrationFile {
        let mut cfg = CalibrationFile::default();
        upsert_point_by_key(&mut cfg, "ch1", 0.0, 0.012, false);
        upsert_point_by_key(&mut cfg, "ch1", 10.0, 0.013, false);
        upsert_point_by_key(&mut cfg, "ch1", 20.0, 0.014, false);
        for (expected, raw) in [(0.0, 0.012), (10.0, 0.013), (20.0, 0.014)] {
            record_temperature_capture(&mut cfg, "KG1000", expected, raw, Some(21.0));
        }
        upsert_point_by_key(&mut cfg, "kg50", 5.0, 0.0043, false);
        record_temperature_capture(&mut cfg, "KG50", 5.0, 0.0043, Some(21.0));
        cfg
    }

    #[test]
    fn removing_a_point_drops_only_its_temperature_capture() {
        let mut cfg = with_kg1000_captures();
        let idx = cfg.channels["ch1"]
            .points
            .iter()
            .position(|p| p.expected == 10.0)
            .unwrap();
        assert!(remove_point_by_key(&mut cfg, "ch1", idx));
        let left: Vec<f32> = cfg.temperature_captures["KG1000"]
            .iter()
            .map(|c| c.expected)
            .collect();
        assert_eq!(left, vec![0.0, 20.0]);
        assert_eq!(cfg.temperature_captures["KG50"].len(), 1);
        assert!(!remove_point_by_key(&mut cfg, "ch1", 99));
        assert_eq!(cfg.temperature_captures["KG1000"].len(), 2);
        assert!(remove_zero_by_key(&mut cfg, "ch1"));
        let left: Vec<f32> = cfg.temperature_captures["KG1000"]
            .iter()
            .map(|c| c.expected)
            .collect();
        assert_eq!(left, vec![20.0]);
    }

    #[test]
    fn resetting_a_channel_clears_that_sensors_temperature_captures() {
        let mut cfg = with_kg1000_captures();
        reset_channel_by_key(&mut cfg, "ch1");
        assert!(!cfg.channels.contains_key("ch1"));
        assert!(!cfg.temperature_captures.contains_key("KG1000"));
        assert_eq!(cfg.temperature_captures["KG50"].len(), 1);
        // A replacing sequence capture starts without the old captures.
        let mut cfg = with_kg1000_captures();
        apply_sequence_capture(
            &mut cfg,
            "ch1",
            CaptureMode::SequencePoint,
            30.0,
            0.015,
            true,
        )
        .unwrap();
        assert!(!cfg.temperature_captures.contains_key("KG1000"));
    }

    #[test]
    fn switching_sensors_clears_manual_entry_and_capture_progress() {
        let mut dom = VirtualDom::new(|| rsx! { div {} });
        dom.rebuild_in_place();
        dom.in_scope(ScopeId::ROOT, || {
            let entry = ManualEntrySignals {
                raw: Signal::new("0.0120500".to_string()),
                kg: Signal::new("10".to_string()),
                temperature: Signal::new(Some(22.5)),
                progress: Signal::new("Capturing samples for 1000kg: 40/200".to_string()),
                progress_epoch: Signal::new(3),
            };
            clear_manual_entry(entry);
            assert_eq!(*entry.raw.read(), "");
            assert_eq!(*entry.kg.read(), "");
            assert_eq!(*entry.temperature.read(), None);
            assert_eq!(*entry.progress.read(), "");
            assert_eq!(*entry.progress_epoch.read(), 4);
        });
    }

    fn live_row(sender: &str, received_ms: i64, value: f32) -> super::super::TelemetryRow {
        let mut row = super::super::TelemetryRow {
            over_range: 0,
            over_range_low: 0,
            source_timestamp_ms: Some(received_ms),
            timestamp_ms: received_ms,
            received_timestamp_ms: received_ms,
            data_type: "KG1000".into(),
            sender_id: sender.into(),
            data_type_id: Default::default(),
            sender_id_id: Default::default(),
            values: vec![Some(value)],
        };
        row.refresh_interned_ids();
        row
    }

    #[test]
    fn live_raw_uses_only_fresh_daq_rows_for_load_cells() {
        let now = now_ms() as i64;
        super::super::update_latest_telemetry_batch(&[
            live_row("DAQ", now - 5_000, 7.25),
            live_row("GW", now, 5.5),
        ]);
        let shown = latest_raw("KG1000", Some("DAQ"));
        assert_ne!(
            shown,
            Some(5.5),
            "another sender's KG1000 row must not be shown"
        );
        assert_ne!(
            shown,
            Some(7.25),
            "a DAQ row older than 2 s must not be shown"
        );
        let now = now_ms() as i64;
        super::super::update_latest_telemetry_batch(&[live_row("DAQ", now, 0.0123457)]);
        assert_eq!(latest_raw("KG1000", Some("DAQ")), Some(0.0123457));
    }

    fn spec(data_type: &str, sender_id: Option<&str>) -> CalibrationSensorSpec {
        serde_json::from_value(serde_json::json!({
            "id": data_type, "label": data_type, "data_type": data_type, "channel": "ch1", "sender_id": sender_id,
        }))
        .unwrap()
    }

    /// SEDS: the station names DAQ for the load cells and no sender for the
    /// ox tank PT; a station that names none keeps the same sources.
    #[test]
    fn sensors_are_read_from_the_sender_the_station_names() {
        let shipped: CalibrationTabLayout = serde_json::from_value(serde_json::json!({"sensors": [
            {"id": "KG1000", "label": "1000kg", "data_type": "KG1000", "channel": "ch1", "sender_id": "DAQ"},
            {"id": "KG50", "label": "50kg", "data_type": "KG50", "channel": "kg50", "sender_id": "DAQ"},
            {"id": "IADC", "label": "Ox Tank Pressure", "data_type": "OX_TANK_PRESSURE", "channel": "iadc"},
        ]}))
        .unwrap();
        let senders: Vec<_> = shipped
            .sensors
            .iter()
            .map(|s| (s.label.as_str(), s.reading_sender()))
            .collect();
        assert_eq!(
            senders,
            [
                ("1000kg", Some("DAQ")),
                ("50kg", Some("DAQ")),
                ("Ox Tank Pressure", None)
            ]
        );
        assert_eq!(spec("KG1000", None).reading_sender(), Some("DAQ"));
        assert_eq!(spec("KG50", Some(" ")).reading_sender(), Some("DAQ"));
        assert_eq!(spec("OX_TANK_PRESSURE", None).reading_sender(), None);
        assert_eq!(spec("KG1000", Some("LC")).reading_sender(), Some("LC"));
        // Round trip keeps the field, and omits it when unnamed.
        assert_eq!(
            serde_json::to_value(spec("KG1000", Some("LC"))).unwrap()["sender_id"],
            "LC"
        );
        assert!(
            serde_json::to_value(spec("KG1000", None))
                .unwrap()
                .get("sender_id")
                .is_none()
        );
    }

    #[test]
    fn a_load_cell_on_another_board_is_read_from_that_board() {
        // Its own data type, so parallel tests' KG1000 rows do not interfere.
        let sensor = spec("SENDER_TEST_LOAD", Some("LCB"));
        let row = |sender: &str, received_ms: i64, value: f32| {
            let mut row = live_row(sender, received_ms, value);
            row.data_type = "SENDER_TEST_LOAD".into();
            row.refresh_interned_ids();
            row
        };
        let now = now_ms() as i64;
        super::super::update_latest_telemetry_batch(&[row("DAQ", now, 9.0)]);
        assert_eq!(
            latest_raw(&sensor.data_type, sensor.reading_sender()),
            None,
            "not another board's row"
        );
        super::super::update_latest_telemetry_batch(&[row("LCB", now - 5_000, 2.0)]);
        assert_eq!(
            latest_raw(&sensor.data_type, sensor.reading_sender()),
            None,
            "not a stale row"
        );
        let now = now_ms() as i64;
        super::super::update_latest_telemetry_batch(&[row("LCB", now, 3.5)]);
        assert_eq!(
            latest_raw(&sensor.data_type, sensor.reading_sender()),
            Some(3.5)
        );
        assert_eq!(latest_raw(&sensor.data_type, Some("DAQ")), Some(9.0));
    }

    #[test]
    fn live_raw_shows_ovr_for_a_fresh_over_range_daq_row() {
        use super::super::over_range::{OverRange, Reading};
        let now = now_ms() as i64;
        let mut row = live_row("DAQ", now, 0.0);
        row.data_type = "KG50".into();
        row.values = vec![None];
        row.over_range = 1;
        row.over_range_low = 1;
        row.refresh_interned_ids();
        super::super::update_latest_telemetry_batch(&[row.clone()]);
        assert_eq!(
            latest_raw_reading("KG50", Some("DAQ")),
            Reading::OverRange(OverRange::Low)
        );
        assert_eq!(latest_raw("KG50", Some("DAQ")), None, "never a number");
        assert_eq!(ovr_or(Some(OverRange::Low), "-".into()), "−OVR");
        assert_eq!(ovr_or(None, "-".into()), "-");
        // An old over-range row is just no reading, like any stale row.
        row.received_timestamp_ms = now - 5_000;
        row.timestamp_ms = now - 5_000;
        row.source_timestamp_ms = Some(now - 5_000);
        super::super::update_latest_telemetry_batch(&[row]);
        assert_eq!(latest_raw_reading("KG50", Some("DAQ")), Reading::Missing);
    }
}

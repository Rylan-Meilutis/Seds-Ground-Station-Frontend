//! Calibration layout, capture modes, drafts, caches and raw-sample capture.
use super::*;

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
    pub(super) id: String,
    pub(super) label: String,
    pub(super) data_type: String,
    pub(super) channel: String,
    #[serde(default)]
    pub(super) fit_color: String,
    #[serde(default)]
    pub(super) raw_label: String,
    #[serde(default)]
    pub(super) expected_label: String,
    #[serde(default)]
    pub(super) fit_modes: Vec<String>,
    #[serde(default)]
    pub(super) formatter: Option<ValueFormatter>,
    /// The board whose rows calibrate this sensor
    /// (`/api/calibration_config` `sensors[].sender_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sender_id: Option<String>,
    /// Where this sensor's calibration lives
    /// (`/api/calibration_config` `sensors[].store`). Omitted: the station
    /// calibration at [`DEFAULT_CALIBRATION_ENDPOINT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) store: Option<CalibrationStoreSpec>,
    /// The station re-zeroes this sensor from its live stream
    /// (`sensors[].rezero`, `POST {store endpoint}/rezero`). Omitted: no.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) rezero: bool,
    /// Every capture is kept, also several at the same known value
    /// (`sensors[].repeat_points`). Omitted: a known value has one point.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) repeat_points: bool,
    /// What a capture is checked against (`sensors[].capture_limits`):
    /// the station serves the DAQ load cells' limits for their selected
    /// input. Omitted: no limits (an older station).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) capture_limits: Option<calibration_capture::CaptureLimits>,
    /// The input selected now for this sensor (`sensors[].input`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) input: Option<SensorInput>,
    /// Re-zero offset (expected units) above which the Calibration Fit card
    /// suggests recalibrating (`sensors[].recalibrate_offset`, the station
    /// parameter `recalibrate_offset_kg`). Omitted: no suggestion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) recalibrate_offset: Option<f64>,
}

/// A sensor's selected input as the station names it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct SensorInput {
    pub(super) id: String,
    #[serde(default)]
    pub(super) label: String,
    #[serde(default)]
    pub(super) connector: String,
    /// The input has no calibration yet: capture a zero and a span.
    #[serde(default)]
    pub(super) needs_calibration: bool,
}

/// A calibration document the station serves for some sensors: `GET
/// endpoint` returns it in the shape of `/api/calibration`, `POST endpoint`
/// takes the same one-channel save. The tab edits one document at a time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct CalibrationStoreSpec {
    pub(super) id: String,
    pub(super) endpoint: String,
}

/// The station calibration document (load cells, PTs).
pub(super) const DEFAULT_CALIBRATION_ENDPOINT: &str = "/api/calibration";

impl CalibrationSensorSpec {
    /// The endpoint of the document this sensor's calibration is in.
    pub(super) fn store_endpoint(&self) -> &str {
        self.store
            .as_ref()
            .map(|store| store.endpoint.trim())
            .filter(|endpoint| endpoint.starts_with('/'))
            .unwrap_or(DEFAULT_CALIBRATION_ENDPOINT)
    }

    /// The sender this sensor is read from: the station's `sender_id`; for a
    /// station that names none, [`LOAD_CELL_SENDER`] for a load cell and any
    /// sender otherwise. A named sender is read only while fresh (2 s).
    pub(super) fn reading_sender(&self) -> Option<&str> {
        match self.sender_id.as_deref().map(str::trim) {
            Some(sender) if !sender.is_empty() => Some(sender),
            _ => is_load_cell(&self.data_type).then_some(LOAD_CELL_SENDER),
        }
    }
}

/// The load cells' board on a station whose calibration config names no
/// sender (before `sensors[].sender_id`).
pub(super) const LOAD_CELL_SENDER: &str = "DAQ";

pub(super) fn default_capture_target_samples() -> usize {
    200
}

pub(super) const CALIBRATION_SELECTED_SENSOR_STORAGE_KEY: &str = "gs_calibration_selected_sensor";

pub(super) const CALIBRATION_PRESERVE_REGRESSION_STORAGE_KEY: &str =
    "gs_calibration_preserve_regression_on_zero_change";

// v2: load cells are stored in volts. Older caches/drafts hold the legacy raw
// scale and must never be shown as volts or saved back.
pub(super) const CALIBRATION_DRAFT_STORAGE_KEY_PREFIX: &str = "gs_calibration_draft_v2_";

pub(super) const CALIBRATION_LAYOUT_CACHE_STORAGE_KEY_PREFIX: &str = "gs_calibration_layout_v2_";

pub(super) const CALIBRATION_FILE_CACHE_STORAGE_KEY_PREFIX: &str = "gs_calibration_file_v2_";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureMode {
    SequenceZero,
    SequencePoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureDirection {
    Increasing,
    Decreasing,
}

// Direction is presentation state only: no calibration/dirty/save handle is
// accepted here. Also prevent an enclosing form or click handler from acting.
pub(super) fn choose_capture_direction<T>(
    event: Event<T>,
    mut direction: Signal<CaptureDirection>,
    next: CaptureDirection,
) {
    event.prevent_default();
    event.stop_propagation();
    direction.set(next);
}

pub(super) fn apply_sequence_capture(
    cfg: &mut CalibrationFile,
    channel: &str,
    mode: CaptureMode,
    weight: f32,
    raw: f32,
    replace_existing: bool,
    // A `repeat_points` sensor: the chosen direction and the capture time.
    repeat: Option<(CaptureDirection, i64)>,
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
    } else if let Some((direction, at_ms)) = repeat {
        add_repeat_point(cfg, channel, weight, raw, direction, at_ms);
    } else {
        upsert_point_by_key(cfg, channel, weight, raw, false);
    }
    Ok(())
}

pub(super) fn accept_calibration_save(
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
pub(super) enum SelectedCalibrationPoint {
    Zero,
    Weighted(usize),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct CalibrationDraft {
    pub(super) calibration: CalibrationFile,
    pub(super) fit_mode: String,
    pub(super) preserve_regression_on_zero_change: bool,
    /// The document the draft edits (missing in older drafts: the default).
    #[serde(default = "default_calibration_endpoint")]
    pub(super) store_endpoint: String,
    /// The sensor being edited, selected again when the draft is restored.
    #[serde(default)]
    pub(super) sensor_id: String,
}

pub(super) fn default_calibration_endpoint() -> String {
    DEFAULT_CALIBRATION_ENDPOINT.into()
}

/// Cache key part of a document: none for the default one (its cache key
/// predates other documents), else the endpoint.
fn store_key(endpoint: &str) -> String {
    if endpoint == DEFAULT_CALIBRATION_ENDPOINT {
        return String::new();
    }
    endpoint
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect()
}

pub(super) fn calibration_storage_key_suffix() -> String {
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

pub(super) fn calibration_draft_storage_key() -> String {
    format!(
        "{}{}",
        CALIBRATION_DRAFT_STORAGE_KEY_PREFIX,
        calibration_storage_key_suffix()
    )
}

pub(super) fn load_calibration_draft() -> Option<CalibrationDraft> {
    let raw = persist::get_string(&calibration_draft_storage_key())?;
    let mut draft = serde_json::from_str::<CalibrationDraft>(&raw).ok()?;
    sanitize_calibration_file(&mut draft.calibration);
    Some(draft)
}

pub(super) fn save_calibration_draft(draft: &CalibrationDraft) {
    let mut draft = draft.clone();
    sanitize_calibration_file(&mut draft.calibration);
    if let Ok(raw) = serde_json::to_string(&draft) {
        persist::set_string(&calibration_draft_storage_key(), &raw);
    }
}

pub(super) fn clear_calibration_draft() {
    persist::_remove(&calibration_draft_storage_key());
}

pub(super) fn calibration_layout_cache_storage_key() -> String {
    format!(
        "{}{}",
        CALIBRATION_LAYOUT_CACHE_STORAGE_KEY_PREFIX,
        calibration_storage_key_suffix()
    )
}

pub(super) fn calibration_file_cache_storage_key(endpoint: &str) -> String {
    format!(
        "{}{}{}",
        CALIBRATION_FILE_CACHE_STORAGE_KEY_PREFIX,
        calibration_storage_key_suffix(),
        store_key(endpoint)
    )
}

pub(super) fn load_cached_calibration_layout() -> Option<CalibrationTabLayout> {
    let raw = persist::get_string(&calibration_layout_cache_storage_key())?;
    let mut value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    // A cache written before the ox tank PT rename names its legacy type.
    super::super::types::canonicalize_legacy_type_names(&mut value);
    serde_json::from_value::<CalibrationTabLayout>(value).ok()
}

pub(super) fn save_cached_calibration_layout(layout: &CalibrationTabLayout) {
    if let Ok(raw) = serde_json::to_string(layout) {
        persist::set_string(&calibration_layout_cache_storage_key(), &raw);
    }
}

pub(super) fn load_cached_calibration_file(endpoint: &str) -> Option<CalibrationFile> {
    let raw = persist::get_string(&calibration_file_cache_storage_key(endpoint))?;
    let mut cfg = serde_json::from_str::<CalibrationFile>(&raw).ok()?;
    sanitize_calibration_file(&mut cfg);
    Some(cfg)
}

pub(super) fn save_cached_calibration_file(endpoint: &str, cfg: &CalibrationFile) {
    let mut cfg = cfg.clone();
    sanitize_calibration_file(&mut cfg);
    if let Ok(raw) = serde_json::to_string(&cfg) {
        persist::set_string(&calibration_file_cache_storage_key(endpoint), &raw);
    }
}

pub(super) fn is_load_cell(data_type: &str) -> bool {
    matches!(data_type, "KG1000" | "KG50")
}

/// Live Raw must show only a current reading from the board being calibrated:
/// with a sender ([`CalibrationSensorSpec::reading_sender`]) only its rows
/// received within the last 2 s.
#[cfg(test)]
pub(super) fn latest_raw(data_type: &str, sender: Option<&str>) -> Option<f32> {
    match sender {
        Some(sender) => super::super::fresh_calibration_value(data_type, sender, now_ms() as i64),
        None => super::super::latest_telemetry_value(data_type, None, 0),
    }
}

/// [`latest_raw`], but an ADC over-range reading is reported as such so the
/// view shows OVR instead of a number or "no reading".
pub(super) fn latest_raw_reading(
    data_type: &str,
    sender: Option<&str>,
) -> super::super::over_range::Reading {
    match sender {
        Some(sender) => super::super::fresh_calibration_reading(data_type, sender, now_ms() as i64),
        None => super::super::latest_telemetry_reading(data_type, None, 0),
    }
}

/// A raw-derived metric's text: OVR while the raw reading is over range.
pub(super) fn ovr_or(over: Option<super::super::over_range::OverRange>, text: String) -> String {
    over.map_or(text, |state| state.text().to_string())
}

/// The sensor as the station describes it now. Its input, reading unit and
/// capture limits follow the input selected on the station, which can change
/// while the page is open: a capture always uses the station's current limits.
/// When the input changed, the page takes the new description and the capture
/// is refused so the operator sees the new input first. Without an answer the
/// shown description is used.
pub(super) async fn current_sensor_spec(
    owner: super::super::station_settings_request::Factory,
    mut layout_cfg: Signal<Option<CalibrationTabLayout>>,
    sensor: CalibrationSensorSpec,
) -> Result<CalibrationSensorSpec, String> {
    let Ok(layout) = owner
        .get::<CalibrationTabLayout>("/api/calibration_config")
        .await
    else {
        return Ok(sensor);
    };
    let fresh = sensors_from_layout(&layout)
        .into_iter()
        .find(|candidate| candidate.id == sensor.id);
    save_cached_calibration_layout(&layout);
    let changed = input_change_message(&sensor, fresh.as_ref());
    if layout_cfg.peek().as_ref() != Some(&layout) {
        layout_cfg.set(Some(layout));
    }
    match (changed, fresh) {
        (Some(message), _) => Err(message),
        (None, Some(fresh)) => Ok(fresh),
        (None, None) => Err(format!(
            "The station no longer lists {}. Calibration was not changed.",
            sensor.label
        )),
    }
}

/// "Input: P5 differential (x4), P5 pins 3/4" from the station's names.
pub(super) fn sensor_input_text(input: &SensorInput) -> String {
    let name = if input.label.trim().is_empty() {
        input.id.as_str()
    } else {
        input.label.as_str()
    };
    if input.connector.trim().is_empty() {
        format!("Input: {name}")
    } else {
        format!("Input: {name}, {}", input.connector)
    }
}

/// Why a capture must wait: the station's input for this sensor is not the
/// one the page showed.
pub(super) fn input_change_message(
    shown: &CalibrationSensorSpec,
    current: Option<&CalibrationSensorSpec>,
) -> Option<String> {
    let current = current?;
    let id = |spec: &CalibrationSensorSpec| spec.input.as_ref().map(|input| input.id.clone());
    (id(shown) != id(current) || shown.raw_label != current.raw_label).then(|| {
        let now = current
            .input
            .as_ref()
            .map_or_else(|| "changed".to_string(), |input| format!("now {}", input.label));
        format!(
            "The {} input on the station is {now}. The page shows it now; check it and capture again. Calibration was not changed.",
            current.label
        )
    })
}

/// Result of a live capture: the robust average plus the spread the operator
/// should see, and the mean ADC temperature for load cells.
pub(super) type CaptureResult = (calibration_capture::CaptureSummary, Option<f32>);

pub(super) async fn capture_average_raw_sample<F>(
    data_type: String,
    sender: Option<String>,
    samples: usize,
    calibration: CalibrationFile,
    limits: Option<calibration_capture::CaptureLimits>,
    unit: calibration_capture::ReadingUnit,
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
    let mut observations =
        calibration_capture::CaptureObservations::new(super::super::monotonic_now_ms() as u64);
    while captured_samples.len() < target {
        let now_mono_ms = super::super::monotonic_now_ms() as u64;
        if observations.stalled(now_mono_ms) {
            return Err(format!(
                "Capture stopped after {}/{} distinct samples: no new sensor reading for 2 seconds. Calibration was not changed.",
                captured_samples.len(),
                target,
            ));
        }
        let row = super::super::latest_telemetry_row(&data_type, sender.as_deref());
        let next_raw = if let Some(row) = row {
            if row.over_range_at(0).is_some()
                && now_ms() as i64 - super::super::telemetry_row_received_ms(&row) <= 2_000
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
    let summary = calibration_capture::summarize_capture(
        &raw_samples,
        &captured_samples,
        limits.as_ref(),
        unit,
    )?;
    let temperature = (!temperatures.is_empty())
        .then(|| temperatures.iter().sum::<f32>() / temperatures.len() as f32);
    Ok((summary, temperature))
}

//! Calibration file format and saving.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub(super) struct ChannelLinear {
    pub(super) m: Option<f32>,
    pub(super) b: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub(super) struct FitMeta {
    #[serde(rename = "type")]
    pub(super) fit_type: Option<String>,
    pub(super) a: Option<f32>,
    pub(super) b: Option<f32>,
    pub(super) c: Option<f32>,
    pub(super) d: Option<f32>,
    pub(super) e: Option<f32>,
    pub(super) x0: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(super) struct CalibrationPoint {
    pub(super) expected: f32,
    pub(super) raw: f32,
    /// `up` or `down` (how the load was moving) and the capture time, on
    /// sensors that keep every capture (`repeat_points`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) direction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) at_ms: Option<i64>,
    /// The channel's `zero_raw` when the point was captured: the zero its
    /// `raw` is relative to (point_ref.rs). Kept on a save; missing on points
    /// from before it (their reference is where the stored fit reads 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) zero_raw_ref: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub(super) struct GenericCalibrationChannel {
    #[serde(default)]
    pub(super) linear: ChannelLinear,
    #[serde(default)]
    pub(super) zero_raw: Option<f32>,
    #[serde(default)]
    pub(super) points: Vec<CalibrationPoint>,
    #[serde(default)]
    pub(super) fit: Option<FitMeta>,
    /// When a station re-zero last moved `zero_raw` (station wall clock ms;
    /// `zero_changed_ms`). Kept on a save; only dates the re-zero offset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) zero_changed_ms: Option<i64>,
}

/// Calibration file format: version 2 stores load-cell zeros, points and fits
/// against ADC-pin volts (kg = f(V)). The station migrates older files on load
/// and refuses a save that is not echoed back at this version.
pub(super) const CALIBRATION_VERSION: u32 = 2;

pub(super) fn legacy_calibration_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct CalibrationFile {
    /// Missing means a legacy (raw-scale) payload; never upgrade it silently.
    #[serde(default = "legacy_calibration_version")]
    pub(super) version: u32,
    #[serde(default = "default_kg50_input")]
    pub(super) kg50_input: String,
    /// The 1000 kg input the station's KG1000 calibration belongs to. Sent
    /// back unchanged with every save; the station refuses a save for another
    /// input.
    #[serde(default = "default_kg1000_input")]
    pub(super) kg1000_input: String,
    #[serde(default)]
    pub(super) noise: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub(super) thermal: BTreeMap<String, ThermalCalibration>,
    #[serde(default)]
    pub(super) temperature_captures: BTreeMap<String, Vec<TemperatureCapture>>,
    pub(super) full_mass_kg: Option<f32>,
    #[serde(default)]
    pub(super) weights_kg: Vec<f32>,
    #[serde(default, rename = "extra_channels")]
    pub(super) channels: BTreeMap<String, GenericCalibrationChannel>,
    /// The station's revision of this document. A save names the revision it
    /// was edited from and the station refuses it once the calibration has
    /// moved on. Missing (a station or cached copy from before revisions): 0.
    #[serde(default)]
    pub(super) revision: u64,
    /// The station's DAQ MCP3564R reference (V) the load-cell volts in this
    /// document are in; a save names it as the reference its fit was made at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) mcp_vref_v: Option<f32>,
    /// Where each channel's calibration came from, for a document that says
    /// so (the HTFP's: saved here, or uploaded by the HTFP's own routine).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) channel_sources: BTreeMap<String, ChannelSource>,
}

/// `channel_sources[channel]`: who set it and when.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub(super) struct ChannelSource {
    #[serde(default)]
    pub(super) origin: String,
    #[serde(default)]
    pub(super) at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) base_revision: Option<u64>,
}

impl ChannelSource {
    /// Operator text: "HTFP upload, <time>" or "Saved here by <account>, <time>".
    pub(super) fn text(&self, time: impl Fn(i64) -> String) -> String {
        let when = time(self.at_ms);
        match self.origin.as_str() {
            "htfp" => format!("HTFP upload, {when}"),
            "station" => match self.by.as_deref().filter(|b| !b.is_empty()) {
                Some(by) => format!("Saved here by {by}, {when}"),
                None => format!("Saved here, {when}"),
            },
            other => format!("{other}, {when}"),
        }
    }
}

/// `POST /api/calibration`: the edited document plus where it came from.
#[derive(Serialize)]
pub(super) struct CalibrationSaveRequest {
    pub(super) channel: String,
    pub(super) calibration: CalibrationFile,
    /// Revision of the station document the edit started from.
    pub(super) revision: u64,
    /// Reference the edited points and fit were captured and fitted at: the
    /// one of the document they were captured into, never a newer setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) fitted_mcp_vref_v: Option<f32>,
}

impl CalibrationSaveRequest {
    pub(super) fn new(channel: String, calibration: CalibrationFile) -> Self {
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
pub(super) enum SaveRefusal {
    /// The station's calibration is no longer the one this draft was edited
    /// from (another save, a capture, a DAQ input or reference change): the
    /// draft cannot be saved as it is; reload and re-apply.
    Stale(String),
    Failed(String),
}

/// Status and body of a settings request error (`HTTP 409: text`).
pub(super) fn http_error(error: &str) -> Option<(u16, &str)> {
    let rest = error.strip_prefix("HTTP ")?;
    let (status, body) = rest.split_once(": ").unwrap_or((rest, ""));
    Some((status.trim().parse().ok()?, body))
}

/// Whether a refused save needs the station's current document to classify.
pub(super) fn save_refusal_needs_station(error: &str) -> bool {
    matches!(http_error(error), Some((409, _)))
}

/// Classify a refused save. 428 means the station wants a revision this
/// client did not send. A 409 is stale only when the station's document is
/// really another one than the draft was edited from (other 409s, such as a
/// railed point or closed admission, keep the draft and are just reported).
pub(super) fn save_refusal(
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
                    || station.kg1000_input != submitted.kg1000_input
            }) =>
        {
            SaveRefusal::Stale(body.to_string())
        }
        _ => SaveRefusal::Failed(error.to_string()),
    }
}

/// Operator text for a stale save: the station's reason, then what to do.
pub(super) fn stale_save_message(reason: &str) -> String {
    let reason = reason.trim();
    let reason = if reason.is_empty() {
        "The station calibration changed since it was loaded."
    } else {
        reason
    };
    format!("Not saved. {reason} Your unsaved changes are kept on this client until you reload.")
}

pub(super) fn apply_manual_linear(
    cfg: &mut CalibrationFile,
    channel: &str,
    slope: f32,
    offset: f32,
) -> Result<(), String> {
    if !slope.is_finite() || slope == 0.0 || !offset.is_finite() {
        return Err("Enter a finite, nonzero slope and a finite offset".into());
    }
    let slot = cfg.channels.entry(channel.into()).or_default();
    // The points keep the zero they were captured against (point_ref.rs).
    stamp_points(slot);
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

pub(super) fn default_kg50_input() -> String {
    "amp2".into()
}

/// The station's own default when its file has no `kg1000_input`.
pub(super) fn default_kg1000_input() -> String {
    "amp1".into()
}

impl Default for CalibrationFile {
    fn default() -> Self {
        Self {
            version: CALIBRATION_VERSION,
            kg50_input: default_kg50_input(),
            kg1000_input: default_kg1000_input(),
            noise: BTreeMap::new(),
            thermal: BTreeMap::new(),
            temperature_captures: BTreeMap::new(),
            full_mass_kg: Some(10.0),
            weights_kg: Vec::new(),
            channels: BTreeMap::new(),
            revision: 0,
            mcp_vref_v: None,
            channel_sources: BTreeMap::new(),
        }
    }
}

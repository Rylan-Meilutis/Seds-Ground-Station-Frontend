//! Manual entry, reading formats and per-channel point editing.
use super::*;

/// Manual point fields belong to the sensor they were entered or captured on.
#[derive(Clone, Copy)]
pub(super) struct ManualEntrySignals {
    pub(super) raw: Signal<String>,
    pub(super) kg: Signal<String>,
    pub(super) temperature: Signal<Option<f32>>,
    pub(super) progress: Signal<String>,
    pub(super) progress_epoch: Signal<u64>,
}

/// Clear them on a sensor switch so Add/Update Point cannot save one sensor's
/// raw reading (or its ADC temperature) on another sensor's channel.
pub(super) fn clear_manual_entry(mut entry: ManualEntrySignals) {
    entry.raw.set(String::new());
    entry.kg.set(String::new());
    entry.temperature.set(None);
    entry.progress_epoch += 1;
    entry.progress.set(String::new());
}

pub(super) fn fmt_fixed(v: Option<f32>, width: usize, prec: usize) -> String {
    match v {
        Some(x) => format!("{x:+width$.prec$}", width = width, prec = prec),
        None => "-".to_string(),
    }
}

pub(super) fn sensor_raw_precision(
    sensor: Option<&CalibrationSensorSpec>,
    default_precision: usize,
) -> usize {
    sensor
        .and_then(|sensor| sensor.formatter.as_ref())
        .and_then(|formatter| formatter.precision)
        .unwrap_or(default_precision)
}

pub(super) fn manual_entry_help(unit: calibration_capture::ReadingUnit) -> String {
    use calibration_capture::ReadingUnit;
    match unit {
        ReadingUnit::Volts => "Enter the known mass (kg) and the ADC-pin reading in volts (V), or capture a live reading. Add the point, then Save the selected sensor. The fit is kg vs V.".into(),
        ReadingUnit::Millivolts => "Enter the known mass (kg) and the P6 differential reading in millivolts (mV), or capture a live reading. Add the point, then Save the selected sensor. The fit is kg vs V; mV entries are converted to volts.".into(),
        ReadingUnit::Raw => "Enter the known value and raw reading directly, or capture a live reading. Add the point, then Save the selected sensor.".into(),
    }
}

pub(super) fn manual_reading_placeholder(unit: calibration_capture::ReadingUnit) -> &'static str {
    use calibration_capture::ReadingUnit;
    match unit {
        ReadingUnit::Volts => "Measured reading (V)",
        ReadingUnit::Millivolts => "Measured reading (mV)",
        ReadingUnit::Raw => "Measured raw sensor value",
    }
}

/// A sensor reading with its unit: volts/millivolts for load cells, the
/// sensor's configured precision for unitless raw sensors.
pub(super) fn format_reading(
    unit: calibration_capture::ReadingUnit,
    value: f32,
    sensor: Option<&CalibrationSensorSpec>,
) -> String {
    unit.format(value, sensor_raw_precision(sensor, 6))
}

pub(super) fn format_raw_with_precision(value: f32, precision: usize) -> String {
    format!("{value:.precision$}")
}

pub(super) fn sanitize_opt_f32(value: &mut Option<f32>) {
    if value.is_some_and(|value| !value.is_finite()) {
        *value = None;
    }
}

pub(super) fn sanitize_calibration_file(cfg: &mut CalibrationFile) {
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

pub(super) fn sensors_from_layout(layout: &CalibrationTabLayout) -> Vec<CalibrationSensorSpec> {
    layout.sensors.clone()
}

pub(super) fn channel_points_by_key(cfg: &CalibrationFile, channel: &str) -> Vec<(f32, f32)> {
    cfg.channels
        .get(channel)
        .map(|c| c.points.iter().map(|p| (p.raw, p.expected)).collect())
        .unwrap_or_default()
}

pub(super) fn remove_point_by_key(cfg: &mut CalibrationFile, channel: &str, index: usize) -> bool {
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
pub(super) fn drop_temperature_capture(cfg: &mut CalibrationFile, channel: &str, expected: f32) {
    let sensor = thermal_sensor(channel);
    if let Some(captures) = cfg.temperature_captures.get_mut(sensor) {
        captures.retain(|capture| (capture.expected - expected).abs() >= 1e-6);
        if captures.is_empty() {
            cfg.temperature_captures.remove(sensor);
        }
    }
}

/// Sets the channel's zero. The points keep the zero they were captured
/// against (`zero_raw_ref`), so with `preserve_regression` they move with the
/// zero in the refit and on the card, as a re-zero or tare does. Without it
/// they stay where they are and only the zero point moves (their references
/// move by the same amount). Points captured before any zero belong to this
/// one.
pub(super) fn set_zero_raw_by_key(
    cfg: &mut CalibrationFile,
    channel: &str,
    raw: f32,
    preserve_regression: bool,
) {
    let channel = cfg.channels.entry(channel.to_string()).or_default();
    stamp_points(channel);
    match channel.zero_raw {
        Some(previous) if !preserve_regression => {
            let shift = f64::from(raw) - f64::from(previous);
            for point in &mut channel.points {
                if let Some(reference) = point.zero_raw_ref.as_mut() {
                    *reference = (f64::from(*reference) + shift) as f32;
                }
            }
        }
        _ => {}
    }
    for point in &mut channel.points {
        point.zero_raw_ref.get_or_insert(raw);
    }
    channel.zero_raw = Some(raw);
}

pub(super) fn upsert_point_by_key(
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
    stamp_points(channel);
    let zero_raw_ref = channel.zero_raw;
    if let Some(p) = channel
        .points
        .iter_mut()
        .find(|p| (p.expected - expected).abs() < 1e-6)
    {
        p.raw = raw;
        p.zero_raw_ref = zero_raw_ref;
    } else {
        channel.points.push(CalibrationPoint {
            expected,
            raw,
            zero_raw_ref,
            ..Default::default()
        });
    }
}

/// Keeps a capture beside any earlier one at the same load
/// (`repeat_points`). It is `up` when the load is above the last captured one
/// and `down` when below; at the same load it follows the last one. The first
/// follows `first` (the chosen sequence direction).
pub(super) fn add_repeat_point(
    cfg: &mut CalibrationFile,
    channel: &str,
    expected: f32,
    raw: f32,
    first: CaptureDirection,
    at_ms: i64,
) {
    let slot = cfg.channels.entry(channel.to_string()).or_default();
    stamp_points(slot);
    let zero_raw_ref = slot.zero_raw;
    let points = &mut slot.points;
    let name = |up: bool| Some(if up { "up" } else { "down" }.to_string());
    let direction = match points.last() {
        None => name(first == CaptureDirection::Increasing),
        Some(last) if (last.expected - expected).abs() < 1e-6 => last.direction.clone(),
        Some(last) => name(expected > last.expected),
    };
    points.push(CalibrationPoint {
        expected,
        raw,
        direction,
        at_ms: Some(at_ms),
        zero_raw_ref,
    });
}

/// Saves an edited or manually entered point on a `repeat_points` sensor:
/// the selected point is updated in place, otherwise a new one is added.
pub(super) fn edit_repeat_point(
    cfg: &mut CalibrationFile,
    channel: &str,
    selected: Option<SelectedCalibrationPoint>,
    expected: f32,
    raw: f32,
    first: CaptureDirection,
    at_ms: i64,
) {
    if let Some(SelectedCalibrationPoint::Weighted(idx)) = selected
        && let Some(slot) = cfg.channels.get_mut(channel)
        && slot
            .points
            .get(idx)
            .is_some_and(|p| (p.expected - expected).abs() < 1e-4)
    {
        stamp_points(slot);
        let zero_raw_ref = slot.zero_raw;
        let point = &mut slot.points[idx];
        point.raw = raw;
        point.at_ms = Some(at_ms);
        point.zero_raw_ref = zero_raw_ref;
        return;
    }
    add_repeat_point(cfg, channel, expected, raw, first, at_ms);
}

/// What the list says about a point besides its load and reading: direction,
/// capture time and, for a `down` point, how far it reads from the `up` point
/// at the same load.
pub(super) fn point_note(
    cfg: &CalibrationFile,
    channel: &str,
    idx: usize,
    unit: &str,
    time: impl Fn(i64) -> String,
) -> String {
    let Some(points) = cfg.channels.get(channel).map(|c| &c.points) else {
        return String::new();
    };
    let Some(point) = points.get(idx) else {
        return String::new();
    };
    let mut note = String::new();
    if let Some(direction) = point.direction.as_deref() {
        note.push_str(&format!(" · {direction}"));
    }
    if let Some(at_ms) = point.at_ms {
        note.push_str(&format!(" · {}", time(at_ms)));
    }
    if point.direction.as_deref() == Some("down")
        && let Some(up) = points[..idx].iter().rev().find(|p| {
            p.direction.as_deref() == Some("up") && (p.expected - point.expected).abs() < 1e-4
        })
        && let (Some(a), Some(b)) = (
            eval_fit_key(cfg, channel, up.raw),
            eval_fit_key(cfg, channel, point.raw),
        )
    {
        note.push_str(&format!(" · down − up {:+.3} {unit}", b - a));
    }
    note
}

pub(super) fn matching_point_idx(points: &[(f32, f32)], expected: f32) -> Option<usize> {
    points
        .iter()
        .position(|(_, point_expected)| (*point_expected - expected).abs() < 1e-4)
}

pub(super) fn zero_raw_for_channel_key(cfg: &CalibrationFile, channel: &str) -> Option<f32> {
    cfg.channels.get(channel).and_then(|c| c.zero_raw)
}

pub(super) fn remove_zero_by_key(cfg: &mut CalibrationFile, channel: &str) -> bool {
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

pub(super) fn clear_fit_preview_by_key(cfg: &mut CalibrationFile, channel: &str) {
    if let Some(channel) = cfg.channels.get_mut(channel) {
        channel.linear = ChannelLinear::default();
        channel.fit = None;
    }
}

pub(super) fn refresh_local_fit_preview(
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

pub(super) fn now_ms() -> u64 {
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

pub(super) fn reset_channel_by_key(cfg: &mut CalibrationFile, channel: &str) {
    cfg.channels.remove(channel);
    cfg.temperature_captures.remove(thermal_sensor(channel));
}

/// The points a refit uses: each in the current zero's reference
/// (`mapped_raw`), plus the zero as a 0 point.
pub(super) fn points_for_channel_key(cfg: &CalibrationFile, channel: &str) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = cfg
        .channels
        .get(channel)
        .map(|channel| {
            channel
                .points
                .iter()
                .map(|p| (mapped_raw(channel, p) as f64, p.expected as f64))
                .collect()
        })
        .unwrap_or_default();
    if let Some(zero_raw) = zero_raw_for_channel_key(cfg, channel) {
        points.push((zero_raw as f64, 0.0));
    }
    points
}

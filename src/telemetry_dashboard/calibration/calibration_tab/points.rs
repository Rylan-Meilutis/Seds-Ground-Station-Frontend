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

pub(super) fn set_zero_raw_by_key(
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

pub(super) fn points_for_channel_key(cfg: &CalibrationFile, channel: &str) -> Vec<(f64, f64)> {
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

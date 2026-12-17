//! The Calibration Fit card's one reference: the re-zeroed one the station
//! reads in. A channel reads `base(raw) - base(zero_raw)`: a re-zero moves
//! only `zero_raw`, so the station keeps the points and the fit as captured
//! and every reading drops by the re-zero offset `base(zero_raw)`. The card
//! draws that live curve, and draws each point where it lies on it: a linear
//! fit moves the point along the reading axis by offset / slope (the change in
//! the cell's empty reading), any other fit moves it down by the offset. A
//! point then sits on the line by its fit residual, the zero reads 0 and a
//! further re-zero moves points and line together.
use super::*;

/// Smallest re-zero offset (expected units) the card names.
const SHOWN_OFFSET: f32 = 0.0005;

/// What the fit reads at the channel's zero: the offset every reading drops
/// by (0 without a zero).
pub(super) fn rezero_offset(cfg: &CalibrationFile, channel: &str) -> f32 {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    zero_raw_for_channel_key(cfg, channel)
        .and_then(|zero| eval_fit_parts(linear, fit, zero))
        .filter(|offset| offset.is_finite())
        .unwrap_or(0.0)
}

/// The slope of a linear fit (none for a polynomial or a flat line).
pub(super) fn linear_slope(cfg: &CalibrationFile, channel: &str) -> Option<f32> {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    let fit_type = fit.and_then(|f| f.fit_type.as_deref()).unwrap_or("linear");
    if matches!(fit_type, "poly2" | "poly3" | "poly4") {
        return None;
    }
    linear.m.filter(|m| m.is_finite() && m.abs() > f32::EPSILON)
}

/// Linear fits: how far the re-zero moved the empty reading (offset / slope).
pub(super) fn rezero_raw_shift(cfg: &CalibrationFile, channel: &str) -> Option<f32> {
    linear_slope(cfg, channel).map(|m| rezero_offset(cfg, channel) / m)
}

/// Where a calibration point (stored `raw`, known `expected`) is drawn.
pub(super) fn plotted_point(
    cfg: &CalibrationFile,
    channel: &str,
    raw: f32,
    expected: f32,
) -> (f32, f32) {
    match rezero_raw_shift(cfg, channel) {
        Some(shift) => (raw + shift, expected),
        None => (raw, expected - rezero_offset(cfg, channel)),
    }
}

/// The fit's own error at a point: the drawn point against the drawn line.
pub(super) fn fit_residual(
    cfg: &CalibrationFile,
    channel: &str,
    raw: f32,
    expected: f32,
) -> Option<f32> {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    eval_fit_parts(linear, fit, raw)
        .map(|fitted| fitted - expected)
        .filter(|value| value.is_finite())
}

/// "Points shifted by re-zero (+0.4268 mV = 6.271 kg on …)", when the zero
/// is off the fit.
pub(super) fn rezero_shift_label(
    cfg: &CalibrationFile,
    channel: &str,
    unit: calibration_capture::ReadingUnit,
    raw_precision: usize,
    expected_unit: &str,
    format_date: fn(i64) -> String,
) -> Option<String> {
    zero_raw_for_channel_key(cfg, channel)?;
    let offset = rezero_offset(cfg, channel);
    if offset.abs() < SHOWN_OFFSET {
        return None;
    }
    let when = cfg
        .channels
        .get(channel)
        .and_then(|c| c.zero_changed_ms)
        .map(|ms| format!(" on {}", format_date(ms)))
        .unwrap_or_default();
    Some(match rezero_raw_shift(cfg, channel) {
        Some(shift) => {
            let sign = if shift < 0.0 { "-" } else { "+" };
            format!(
                "Points shifted by re-zero ({sign}{} = {offset:.3} {expected_unit}{when})",
                unit.format(shift.abs(), raw_precision)
            )
        }
        None => format!(
            "Points shifted by re-zero ({:+.3} {expected_unit}{when})",
            -offset
        ),
    })
}

/// The card's suggestion when the zero sits more than `threshold` from the
/// fit (`sensors[].recalibrate_offset`).
pub(super) fn recalibration_suggestion(
    offset: f32,
    threshold: Option<f64>,
    expected_unit: &str,
) -> Option<String> {
    let threshold = threshold.filter(|t| t.is_finite() && *t > 0.0)?;
    (f64::from(offset.abs()) > threshold).then(|| {
        format!(
            "The zero is {:.2} {expected_unit} from the calibration fit (more than {threshold} {expected_unit}): consider recalibrating.",
            offset.abs()
        )
    })
}

/// The line the card draws over `[x_min, x_max]` (live readings), as points.
pub(super) fn fit_samples(
    cfg: &CalibrationFile,
    channel: &str,
    x_min: f32,
    x_max: f32,
    samples: usize,
) -> Vec<(f32, f32)> {
    (0..samples)
        .filter_map(|i| {
            let t = i as f32 / (samples.max(2) - 1) as f32;
            let x = x_min + t * (x_max - x_min);
            eval_fit_key(cfg, channel, x)
                .filter(|y| y.is_finite())
                .map(|y| (x, y))
        })
        .collect()
}

/// A point's line in the list: the fit's own error and what its stored
/// reading reads now (live, after any re-zero) against the known value.
pub(super) fn point_fit_text(
    cfg: &CalibrationFile,
    channel: &str,
    selection: SelectedCalibrationPoint,
    raw: f32,
    expected: f32,
    separator: &str,
    unit: &str,
) -> String {
    if selection == SelectedCalibrationPoint::Zero {
        return format!("{separator}the line reads 0 here");
    }
    let fit = fit_residual(cfg, channel, raw, expected)
        .map(|r| format!("{separator}fit residual {r:+.3} {unit}"))
        .unwrap_or_default();
    let live = point_residual_kg(cfg, channel, raw, expected)
        .map(|d| format!("{separator}reads {:.3} {unit} now ({d:+.3})", expected + d))
        .unwrap_or_default();
    format!("{fit}{live}")
}

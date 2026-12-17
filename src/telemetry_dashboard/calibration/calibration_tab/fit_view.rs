//! The Calibration Fit card's one reference: the current zero's, which the
//! station reads in. A channel reads `base(raw) - base(zero_raw)`; re-zeros
//! and automatic zeros move only `zero_raw`. Each point keeps the zero it was
//! captured against (point_ref.rs), so the card draws it at
//! `raw + (zero_raw - reference)` on the live curve, as the refit uses it: it
//! sits on the line by its fit residual, the zero reads 0, and a further zero
//! change moves the points with it. Points from before the reference existed
//! are relative to where the stored fit reads 0.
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

/// The stored point a `selection` names (None for the zero).
fn selected_point<'a>(
    cfg: &'a CalibrationFile,
    channel: &str,
    selection: SelectedCalibrationPoint,
) -> Option<(&'a GenericCalibrationChannel, &'a CalibrationPoint)> {
    let SelectedCalibrationPoint::Weighted(idx) = selection else {
        return None;
    };
    let slot = cfg.channels.get(channel)?;
    Some((slot, slot.points.get(idx)?))
}

/// Where a calibration point (stored `raw`, known `expected`) is drawn: at
/// its reading moved into the current zero's reference.
pub(super) fn plotted_point(
    cfg: &CalibrationFile,
    channel: &str,
    selection: SelectedCalibrationPoint,
    raw: f32,
    expected: f32,
) -> (f32, f32) {
    match selected_point(cfg, channel, selection) {
        Some((slot, point)) => (mapped(slot, raw, point_reference(slot, point)), expected),
        None => (raw, expected),
    }
}

/// The fit's own error at a point: the drawn point against the drawn line.
pub(super) fn fit_residual(
    cfg: &CalibrationFile,
    channel: &str,
    selection: SelectedCalibrationPoint,
    raw: f32,
    expected: f32,
) -> Option<f32> {
    let (x, _) = plotted_point(cfg, channel, selection, raw, expected);
    eval_fit_key(cfg, channel, x)
        .map(|fitted| fitted - expected)
        .filter(|value| value.is_finite())
}

/// "Points moved to the current zero: +0.4268 mV = 6.271 kg since they were
/// captured …", when the points' zero is not the current one, and what any
/// point without a reference is drawn against.
pub(super) fn rezero_shift_label(
    cfg: &CalibrationFile,
    channel: &str,
    unit: calibration_capture::ReadingUnit,
    raw_precision: usize,
    expected_unit: &str,
    format_date: fn(i64) -> String,
) -> Option<String> {
    let zero = points_zero(cfg, channel)?;
    let slot = cfg.channels.get(channel)?;
    let mut parts = Vec::new();
    if zero.drift.abs() >= SHOWN_OFFSET {
        let sign = if zero.moved_raw < 0.0 { "-" } else { "+" };
        let when = slot
            .zero_changed_ms
            .map(|ms| format!(", zero changed on {}", format_date(ms)))
            .unwrap_or_default();
        let legacy = slot
            .points
            .iter()
            .any(|p| p.zero_raw_ref.is_none() && point_reference(slot, p).is_some());
        let source = if legacy {
            "; points without a stored zero are relative to where the fit reads 0"
        } else {
            ""
        };
        parts.push(format!(
            "Points moved to the current zero ({sign}{} = {:.3} {expected_unit} since they were captured{when}{source})",
            unit.format(zero.moved_raw.abs(), raw_precision),
            zero.drift
        ));
    }
    if zero.unreferenced > 0 {
        parts.push(format!(
            "{} point(s) drawn as stored, against the current zero: no stored zero and the fit does not cross 0 near them",
            zero.unreferenced
        ));
    }
    (!parts.is_empty()).then(|| parts.join(". "))
}

/// The card's suggestion when the zero has drifted more than `threshold`
/// from where the points were captured (`points_zero` drift,
/// `sensors[].recalibrate_offset`).
pub(super) fn recalibration_suggestion(
    offset: f32,
    threshold: Option<f64>,
    expected_unit: &str,
) -> Option<String> {
    let threshold = threshold.filter(|t| t.is_finite() && *t > 0.0)?;
    (f64::from(offset.abs()) > threshold).then(|| {
        format!(
            "The zero is {:.2} {expected_unit} from where the calibration points were captured (more than {threshold} {expected_unit}): consider recalibrating.",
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
    let fit = fit_residual(cfg, channel, selection, raw, expected)
        .map(|r| format!("{separator}fit residual {r:+.3} {unit}"))
        .unwrap_or_default();
    let live = point_residual_kg(cfg, channel, raw, expected)
        .map(|d| format!("{separator}reads {:.3} {unit} now ({d:+.3})", expected + d))
        .unwrap_or_default();
    format!("{fit}{live}")
}

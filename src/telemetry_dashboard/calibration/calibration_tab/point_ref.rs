//! The zero each calibration point is relative to, as the station keeps it
//! (GroundStation26 docs/backend/calibration-rezero.md, "Points and the
//! zero"). Re-zeros and automatic zeros move only `zero_raw`; each point
//! keeps `zero_raw_ref`, the zero it was captured against, and the refit and
//! the Fit card use it at `raw + (zero_raw - reference)`. A point without one
//! (captured before it existed) is relative to where the stored fit reads 0.
use super::*;

fn polynomial(channel: &GenericCalibrationChannel) -> bool {
    channel
        .fit
        .as_ref()
        .and_then(|f| f.fit_type.as_deref())
        .is_some_and(|t| matches!(t, "poly2" | "poly3" | "poly4"))
}

/// `base(raw)` in f64 (as `eval_fit_parts`).
fn base(channel: &GenericCalibrationChannel, raw: f64) -> Option<f64> {
    let degree = match channel.fit.as_ref().and_then(|f| f.fit_type.as_deref()) {
        Some("poly4") => 4,
        Some("poly3") => 3,
        Some("poly2") => 2,
        _ => {
            let m = f64::from(channel.linear.m?);
            return Some(m * raw + f64::from(channel.linear.b.unwrap_or(0.0)))
                .filter(|v| v.is_finite());
        }
    };
    let meta = channel.fit.as_ref()?;
    let x = raw - f64::from(meta.x0.unwrap_or(0.0));
    let terms = [
        meta.a?,
        meta.b?,
        meta.c.unwrap_or(0.0),
        meta.d.unwrap_or(0.0),
        meta.e.unwrap_or(0.0),
    ];
    Some(
        terms[..=degree]
            .iter()
            .fold(0.0, |acc, t| acc * x + f64::from(*t)),
    )
    .filter(|v| v.is_finite())
}

/// Where the stored fit reads 0 near the points and the zero (linear:
/// `-b / m`; a polynomial: the crossing nearest the zero within twice the
/// span around them). None without one.
pub(super) fn fit_root(channel: &GenericCalibrationChannel) -> Option<f32> {
    if !polynomial(channel) {
        let m = f64::from(channel.linear.m.filter(|m| m.is_finite() && *m != 0.0)?);
        let root = -f64::from(channel.linear.b.unwrap_or(0.0)) / m;
        return root.is_finite().then_some(root as f32);
    }
    let xs: Vec<f64> = channel
        .points
        .iter()
        .map(|p| f64::from(p.raw))
        .chain(channel.zero_raw.map(f64::from))
        .filter(|x| x.is_finite())
        .collect();
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !lo.is_finite() {
        return None;
    }
    let near = channel.zero_raw.map_or((lo + hi) / 2.0, f64::from);
    let span = (hi - lo).max(f64::from(f32::EPSILON) * near.abs().max(1e-6));
    let (from, to) = (lo - 2.0 * span, hi + 2.0 * span);
    const STEPS: usize = 2000;
    let at = |i: usize| from + (to - from) * i as f64 / STEPS as f64;
    let mut best: Option<(f64, f64, f64)> = None;
    let mut previous = (at(0), base(channel, at(0))?);
    for i in 1..=STEPS {
        let x = at(i);
        let y = base(channel, x)?;
        if previous.1 == 0.0 || previous.1.signum() != y.signum() {
            let distance = ((previous.0 + x) / 2.0 - near).abs();
            if best.is_none_or(|(d, _, _)| distance < d) {
                best = Some((distance, previous.0, x));
            }
        }
        previous = (x, y);
    }
    let (_, mut a, mut b) = best?;
    let mut fa = base(channel, a)?;
    for _ in 0..100 {
        let mid = (a + b) / 2.0;
        let fm = base(channel, mid)?;
        if fm == 0.0 {
            return Some(mid as f32);
        }
        if fa.signum() == fm.signum() {
            (a, fa) = (mid, fm);
        } else {
            b = mid;
        }
    }
    Some(((a + b) / 2.0) as f32)
}

/// The zero `point` is relative to: its `zero_raw_ref`, else where the
/// stored fit reads 0; None when neither is known.
pub(super) fn point_reference(
    channel: &GenericCalibrationChannel,
    point: &CalibrationPoint,
) -> Option<f32> {
    point.zero_raw_ref.or_else(|| fit_root(channel))
}

/// A stored reading `raw` (of a point with `reference`) in the current
/// zero's reference; as stored without a zero or a reference.
pub(super) fn mapped(channel: &GenericCalibrationChannel, raw: f32, reference: Option<f32>) -> f32 {
    match (channel.zero_raw, reference) {
        (Some(zero), Some(reference)) => {
            (f64::from(raw) + f64::from(zero) - f64::from(reference)) as f32
        }
        _ => raw,
    }
}

/// `point` in the current zero's reference.
pub(super) fn mapped_raw(channel: &GenericCalibrationChannel, point: &CalibrationPoint) -> f32 {
    mapped(channel, point.raw, point_reference(channel, point))
}

/// Gives points without `zero_raw_ref` the reference they have now, before
/// the fit, the zero or the points change (a new fit has a new root).
pub(super) fn stamp_points(channel: &mut GenericCalibrationChannel) {
    if channel.points.iter().all(|p| p.zero_raw_ref.is_some()) {
        return;
    }
    let Some(reference) = fit_root(channel).or(channel.zero_raw) else {
        return;
    };
    for point in &mut channel.points {
        point.zero_raw_ref.get_or_insert(reference);
    }
}

/// How the points relate to the current zero, for the Fit card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PointsZero {
    /// Current zero minus the mean of the points' references (stored units).
    pub(super) moved_raw: f32,
    /// The drift: `base(zero_raw)` minus the mean of `base(reference)` over
    /// the points (expected units). A refit of the same points keeps it;
    /// points captured at the current zero bring it down.
    pub(super) drift: f32,
    /// Points without any reference (the fit does not cross 0 near them):
    /// used as stored.
    pub(super) unreferenced: usize,
}

/// `PointsZero` of `channel` (None without a zero or points).
pub(super) fn points_zero(cfg: &CalibrationFile, channel: &str) -> Option<PointsZero> {
    let slot = cfg.channels.get(channel)?;
    let zero = slot.zero_raw?;
    if slot.points.is_empty() {
        return None;
    }
    let base_zero = base(slot, f64::from(zero))?;
    let (mut moved, mut drift, mut unreferenced) = (0.0_f64, 0.0_f64, 0usize);
    for point in &slot.points {
        match point_reference(slot, point) {
            Some(reference) => {
                moved += f64::from(zero) - f64::from(reference);
                drift += base_zero - base(slot, f64::from(reference))?;
            }
            None => unreferenced += 1,
        }
    }
    let n = slot.points.len() as f64;
    Some(PointsZero {
        moved_raw: (moved / n) as f32,
        drift: (drift / n) as f32,
        unreferenced,
    })
}

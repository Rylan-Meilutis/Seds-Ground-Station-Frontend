//! Light smoothing and hysteresis for antenna guidance. Directions are
//! filtered as unit vectors, so 359°→1° is a 2° step, never a 358° sweep.
use super::antenna_math::{Aim, signed_error};

/// Compass/tilt samples arrive every 100 ms; this keeps that response time.
pub const DEVICE_TAU_MS: f64 = 100.0;
/// Target fixes arrive once a second; glide between them.
pub const TARGET_TAU_MS: f64 = 350.0;
/// A bigger target change is a new origin/target or first fix: show it now.
pub const TARGET_SNAP_DEG: f64 = 25.0;
/// The device cannot really turn this far in one 100 ms sample.
pub const DEVICE_SNAP_DEG: f64 = 120.0;
pub const ALIGN_ENTER_DEG: f64 = 2.0;
pub const ALIGN_EXIT_DEG: f64 = 4.0;
/// Within this of straight behind, both ways are equally short: keep the
/// current turn instead of flipping left/right on every noisy sample.
pub const BEHIND_HOLD_DEG: f64 = 170.0;

fn unit(aim: Aim) -> Option<[f64; 3]> {
    let bearing = aim.bearing_deg?.to_radians();
    let elevation = aim.elevation_deg.unwrap_or(0.0).to_radians();
    let (sb, cb) = bearing.sin_cos();
    let (se, ce) = elevation.sin_cos();
    Some([ce * sb, ce * cb, se])
}

fn angle_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// Exponential, time-based low-pass on a pointing direction.
#[derive(Default)]
pub struct DirectionFilter {
    state: Option<([f64; 3], f64)>,
}
impl DirectionFilter {
    pub fn update(
        &mut self,
        sample: Option<Aim>,
        now_ms: f64,
        tau_ms: f64,
        snap_deg: f64,
    ) -> Option<Aim> {
        let Some((sample, target)) = sample.and_then(|s| Some((s, unit(s)?))) else {
            // No bearing (missing, or pointing straight up/down): pass through.
            self.state = None;
            return sample;
        };
        let next = match self.state {
            Some((v, at)) if angle_deg(v, target) <= snap_deg => {
                let k = 1.0 - (-(now_ms - at).clamp(0.0, 1000.0) / tau_ms).exp();
                let mixed = [0, 1, 2].map(|i| v[i] + k * (target[i] - v[i]));
                let norm = mixed.iter().map(|c| c * c).sum::<f64>().sqrt();
                if norm > 1e-6 {
                    mixed.map(|c| c / norm)
                } else {
                    target
                }
            }
            _ => target,
        };
        self.state = Some((next, now_ms));
        let horizontal = next[0].hypot(next[1]);
        Some(Aim {
            bearing_deg: Some(next[0].atan2(next[1]).to_degrees().rem_euclid(360.0)),
            elevation_deg: sample
                .elevation_deg
                .map(|_| next[2].atan2(horizontal).to_degrees()),
            distance_m: sample.distance_m,
        })
    }
}

pub fn aligned(previous: bool, error: Option<f64>) -> bool {
    error.is_some_and(|e| {
        e.abs()
            < if previous {
                ALIGN_EXIT_DEG
            } else {
                ALIGN_ENTER_DEG
            }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}
/// Shortest turn; positive errors are clockwise (right).
pub fn side(previous: Option<Side>, error: f64) -> Side {
    match previous {
        Some(side) if error.abs() >= BEHIND_HOLD_DEG => side,
        _ if error > 0.0 => Side::Right,
        _ => Side::Left,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub aim: Option<Aim>,
    pub measured: Option<Aim>,
    /// Target bearing minus pointing bearing (+ = turn right).
    pub horizontal: Option<f64>,
    /// Target elevation minus pointing elevation (+ = tilt up).
    pub vertical: Option<f64>,
    pub aligned: bool,
    pub vertical_aligned: bool,
    pub side: Option<Side>,
}

/// Per-page guidance state; one `step` per render.
#[derive(Default)]
pub struct Guidance {
    target: DirectionFilter,
    device: DirectionFilter,
    aligned: bool,
    vertical_aligned: bool,
    side: Option<Side>,
}
impl Guidance {
    /// `smooth_device` is false for typed (manual) headings.
    pub fn step(
        &mut self,
        aim: Option<Aim>,
        measured: Option<Aim>,
        smooth_device: bool,
        heading_trim: Option<f64>,
        pitch_trim: Option<f64>,
        now_ms: f64,
    ) -> Guide {
        let aim = self
            .target
            .update(aim, now_ms, TARGET_TAU_MS, TARGET_SNAP_DEG);
        let measured = if smooth_device {
            self.device
                .update(measured, now_ms, DEVICE_TAU_MS, DEVICE_SNAP_DEG)
        } else {
            self.device
                .update(None, now_ms, DEVICE_TAU_MS, DEVICE_SNAP_DEG);
            measured
        };
        let horizontal = aim
            .and_then(|a| a.bearing_deg)
            .zip(measured.and_then(|m| m.bearing_deg))
            .zip(heading_trim)
            .and_then(|((a, m), trim)| signed_error(a, m + trim));
        let vertical = aim
            .and_then(|a| a.elevation_deg)
            .zip(measured.and_then(|m| m.elevation_deg))
            .zip(pitch_trim)
            .map(|((a, m), trim)| a - m - trim);
        self.aligned = aligned(self.aligned, horizontal);
        self.vertical_aligned = aligned(self.vertical_aligned, vertical);
        self.side = horizontal.map(|e| side(self.side, e));
        Guide {
            aim,
            measured,
            horizontal,
            vertical,
            aligned: self.aligned,
            vertical_aligned: self.vertical_aligned,
            side: self.side,
        }
    }
}

#[cfg(test)]
#[path = "antenna_smoothing_tests.rs"]
mod tests;

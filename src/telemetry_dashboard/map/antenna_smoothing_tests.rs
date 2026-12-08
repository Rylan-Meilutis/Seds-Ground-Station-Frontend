//! Simulated orientation and position streams (10 Hz sensors, 1 Hz fixes).
use super::super::antenna_math::{
    Aim, AltitudeReference, Position, back_camera_direction, device_direction, direction,
    signed_error,
};
use super::super::declination::declination_deg;
use super::*;

/// Deterministic ~N(0, sigma) noise.
struct Noise(u64);
impl Noise {
    fn next(&mut self, sigma: f64) -> f64 {
        let mut sum = 0.0;
        for _ in 0..12 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            sum += (self.0 >> 11) as f64 / (1u64 << 53) as f64;
        }
        (sum - 6.0) * sigma
    }
}

type M = [[f64; 3]; 3];
fn mul(a: M, b: M) -> M {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}
fn rz(d: f64) -> M {
    let (s, c) = d.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}
fn rx(d: f64) -> M {
    let (s, c) = d.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}
/// W3C (alpha, beta, gamma) for a back camera pointing at true `bearing`,
/// `elevation`, with the phone rolled about the camera axis — decomposed the
/// way WebKit does (beta wraps past ±90° when the screen faces down).
fn pose(bearing: f64, elevation: f64, roll: f64) -> (f64, f64, f64) {
    let r = mul(mul(rz(-bearing), rx(90.0 + elevation)), rz(roll));
    let (a, b, g) = if r[2][2] > 0.0 {
        (
            f64::atan2(-r[0][1], r[1][1]),
            r[2][1].asin(),
            f64::atan2(-r[2][0], r[2][2]),
        )
    } else {
        let mut b = -r[2][1].asin();
        b += if b >= 0.0 {
            -std::f64::consts::PI
        } else {
            std::f64::consts::PI
        };
        (
            f64::atan2(r[0][1], -r[1][1]),
            b,
            f64::atan2(r[2][0], -r[2][2]),
        )
    };
    (
        a.to_degrees().rem_euclid(360.0),
        b.to_degrees(),
        g.to_degrees(),
    )
}
fn aim(bearing: f64, elevation: f64) -> Option<Aim> {
    Some(Aim {
        bearing_deg: Some(bearing.rem_euclid(360.0)),
        elevation_deg: Some(elevation),
        distance_m: 500.0,
    })
}
/// Android: absolute alpha with beta/gamma, magnetic north.
fn android(bearing: f64, elevation: f64, declination: f64) -> Option<Aim> {
    let (a, b, g) = pose(bearing - declination, elevation, 0.0);
    device_direction(a, b, g, None, declination)
}
fn toggles(values: &[bool]) -> usize {
    values.windows(2).filter(|w| w[0] != w[1]).count()
}

#[test]
fn every_quadrant_turns_the_short_way_and_tilts_toward_the_target() {
    for target in (0..360).step_by(15).map(f64::from) {
        for facing in (0..360).step_by(15).map(f64::from) {
            for elevation in [-20.0, 0.0, 30.0, 60.0, 80.0] {
                let mut g = Guidance::default();
                let out = g.step(
                    aim(target, 10.0),
                    android(facing, elevation, -10.9),
                    true,
                    Some(0.0),
                    Some(0.0),
                    0.0,
                );
                let error = signed_error(target, facing).unwrap();
                let h = out.horizontal.unwrap();
                assert!(
                    (h - error).abs() < 1e-6 || (h.abs() - 180.0).abs() < 1e-6,
                    "{target} {facing} {elevation}: {h}"
                );
                if error.abs() > 1e-6 && error.abs() < 179.0 {
                    let turn = if out.side == Some(Side::Right) {
                        1.0
                    } else {
                        -1.0
                    };
                    // One degree the way we were told must get closer.
                    assert!(signed_error(target, facing + turn).unwrap().abs() < error.abs());
                }
                let v = out.vertical.unwrap();
                assert!((v - (10.0 - elevation)).abs() < 1e-6);
            }
        }
    }
}

#[test]
fn north_wrap_never_swings_through_south() {
    let mut g = Guidance::default();
    let mut noise = Noise(7);
    for i in 0..300 {
        let facing = noise.next(1.5); // 358.5 .. 1.5 around north
        let out = g.step(
            aim(0.0, 0.0),
            android(facing, 0.0, 0.0),
            true,
            Some(0.0),
            Some(0.0),
            i as f64 * 100.0,
        );
        assert!(
            out.horizontal.unwrap().abs() < 5.0,
            "sample {i}: {:?}",
            out.horizontal
        );
        let b = out.measured.unwrap().bearing_deg.unwrap();
        assert!(!(10.0..350.0).contains(&b), "{b}");
    }
}

#[test]
fn noisy_compass_near_the_edge_does_not_flicker_aligned() {
    let mut noise = Noise(42);
    let (mut raw, mut filtered) = (vec![], vec![]);
    let mut g = Guidance::default();
    for i in 0..300 {
        // Holding 1.8° off the target with 1° RMS compass noise for 30 s.
        let facing = 1.8 + noise.next(1.0);
        raw.push(signed_error(0.0, facing).unwrap().abs() < 2.0); // previous rule
        filtered.push(
            g.step(
                aim(0.0, 0.0),
                android(facing, 0.0, 0.0),
                true,
                Some(0.0),
                Some(0.0),
                i as f64 * 100.0,
            )
            .aligned,
        );
    }
    assert!(toggles(&raw) > 40, "raw {}", toggles(&raw));
    assert!(
        toggles(&filtered[10..]) <= 4,
        "filtered {}",
        toggles(&filtered[10..])
    );
    assert!(
        filtered[10..].iter().all(|a| *a),
        "steady 1.8° off stays aligned"
    );
}

#[test]
fn smoothing_keeps_response_time_close_to_the_sensor_rate() {
    let mut g = Guidance::default();
    let mut t = 0.0;
    for _ in 0..10 {
        g.step(
            aim(0.0, 0.0),
            android(0.0, 0.0, 0.0),
            true,
            Some(0.0),
            Some(0.0),
            t,
        );
        t += 100.0;
    }
    // A 90° turn completes visually within 400 ms of the turn.
    let mut errors = vec![];
    for _ in 0..5 {
        errors.push(
            g.step(
                aim(0.0, 0.0),
                android(90.0, 0.0, 0.0),
                true,
                Some(0.0),
                Some(0.0),
                t,
            )
            .horizontal
            .unwrap(),
        );
        t += 100.0;
    }
    // Approaches -90° without overshoot and is within 2° by the 4th sample.
    assert!(
        errors
            .windows(2)
            .all(|w| w[1] <= w[0] + 1e-9 && w[1] >= -90.0),
        "{errors:?}"
    );
    assert!((errors[3] + 90.0).abs() < 2.0, "{errors:?}");
    // Manual headings are typed values: never smoothed.
    let out = g.step(
        aim(0.0, 0.0),
        aim(45.0, 0.0),
        false,
        Some(0.0),
        Some(0.0),
        t,
    );
    assert_eq!(out.horizontal, Some(-45.0));
}

#[test]
fn target_behind_keeps_one_turn_direction() {
    let mut noise = Noise(3);
    let (mut raw, mut held) = (vec![], vec![]);
    let mut g = Guidance::default();
    for i in 0..200 {
        let facing = 180.0 + noise.next(2.0);
        raw.push(signed_error(0.0, facing).unwrap() > 0.0);
        held.push(
            g.step(
                aim(0.0, 0.0),
                android(facing, 0.0, 0.0),
                true,
                Some(0.0),
                Some(0.0),
                i as f64 * 100.0,
            )
            .side,
        );
    }
    assert!(raw.windows(2).filter(|w| w[0] != w[1]).count() > 20);
    assert!(
        held.windows(2).all(|w| w[0] == w[1]),
        "turn side flipped while behind"
    );
    // Once the user turns away from 180° it follows the short way again.
    let out = g.step(
        aim(0.0, 0.0),
        android(200.0, 0.0, 0.0),
        true,
        Some(0.0),
        Some(0.0),
        20_500.0,
    );
    let out = (0..5).fold(out, |_, k| {
        g.step(
            aim(0.0, 0.0),
            android(200.0, 0.0, 0.0),
            true,
            Some(0.0),
            Some(0.0),
            20_600.0 + k as f64 * 100.0,
        )
    });
    assert_eq!(out.side, Some(Side::Right));
}

#[test]
fn magnetic_compass_is_corrected_to_true_north() {
    // Buffalo, Dec 2026: declination ≈ 10.9° W.
    let d = declination_deg(42.9, -78.8, 180.0, 2026.93).unwrap();
    assert!((-11.5..-10.0).contains(&d));
    for bearing in [0.0, 90.0, 200.0, 359.0] {
        // Android absolute alpha is magnetic.
        let true_bearing = android(bearing, 10.0, d).unwrap().bearing_deg.unwrap();
        assert!(signed_error(bearing, true_bearing).unwrap().abs() < 1e-6);
        // iOS webkitCompassHeading is CLHeading.magneticHeading.
        let magnetic = (bearing - d).rem_euclid(360.0);
        let (_, b, g) = pose(bearing, 10.0, 0.0);
        let ios = device_direction(360.0 - magnetic, b, g, Some(magnetic), d).unwrap();
        assert!(
            signed_error(bearing, ios.bearing_deg.unwrap())
                .unwrap()
                .abs()
                < 1e-6
        );
        // Uncorrected, the arrow was off by the whole declination.
        assert!((signed_error(bearing, magnetic).unwrap().abs() - d.abs()).abs() < 1e-6);
    }
}

#[test]
fn ios_heading_survives_roll_and_steep_tilt() {
    for bearing in [10.0, 135.0, 270.0] {
        for elevation in [0.5, 20.0, 45.0, 70.0] {
            for roll in [-15.0, -5.0, 5.0, 15.0] {
                // Core Location reports where the back camera points.
                let (_, b, g) = pose(bearing, elevation, roll);
                let out = device_direction(360.0 - bearing, b, g, Some(bearing), 0.0).unwrap();
                assert!(
                    signed_error(bearing, out.bearing_deg.unwrap())
                        .unwrap()
                        .abs()
                        < 1e-6
                );
                assert!((out.elevation_deg.unwrap() - elevation).abs() < 1e-6);
                // Previous rule (heading substituted into alpha): wrong near upright.
                let old = back_camera_direction(360.0 - bearing, b, g).unwrap();
                if roll == 5.0 && elevation == 0.5 {
                    assert!(
                        signed_error(bearing, old.bearing_deg.unwrap())
                            .unwrap()
                            .abs()
                            > 45.0
                    );
                }
            }
        }
    }
}

fn position(lat: f64, lon: f64, alt: f64) -> Position {
    Position {
        latitude: lat,
        longitude: lon,
        altitude_m: Some(alt),
        altitude_reference: AltitudeReference::MeanSeaLevel,
    }
}

#[test]
fn one_hertz_target_fixes_glide_instead_of_jumping() {
    let origin = position(42.70, -77.19, 300.0);
    let mut g = Guidance::default();
    let mut shown = vec![];
    // Rocket climbing 150 m/s, drifting east 20 m/s, 800 m north of the user.
    for frame in 0..100 {
        let second = frame / 10;
        let rocket = position(
            42.70 + 800.0 / 111_000.0,
            -77.19 + (second as f64 * 20.0) / 81_800.0,
            300.0 + second as f64 * 150.0,
        );
        let out = g.step(
            direction(origin, rocket),
            android(0.0, 30.0, 0.0),
            true,
            Some(0.0),
            Some(0.0),
            frame as f64 * 100.0,
        );
        shown.push(out.aim.unwrap().elevation_deg.unwrap());
    }
    let raw_step = (shown[99] - shown[0]) / 9.0; // average per-second change
    for w in shown[10..].windows(2) {
        assert!(
            (w[1] - w[0]).abs() <= raw_step.abs() * 0.45,
            "jumped {:.2}° (fix step {:.2}°)",
            w[1] - w[0],
            raw_step
        );
    }
    // Lag stays under one fix interval.
    let last = direction(
        origin,
        position(
            42.70 + 800.0 / 111_000.0,
            -77.19 + 180.0 / 81_800.0,
            300.0 + 9.0 * 150.0,
        ),
    )
    .unwrap();
    assert!((shown[99] - last.elevation_deg.unwrap()).abs() < raw_step.abs() * 0.5);
    // Switching target is not motion: it snaps.
    let out = g.step(
        aim(90.0, 0.0),
        android(0.0, 0.0, 0.0),
        true,
        Some(0.0),
        Some(0.0),
        10_000.0,
    );
    assert_eq!(out.aim.unwrap().bearing_deg.map(|b| b.round()), Some(90.0));
}

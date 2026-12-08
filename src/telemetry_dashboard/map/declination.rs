//! Magnetic declination from the World Magnetic Model (WMM2025, NOAA/BGS).
//! Browser compasses (iOS `webkitCompassHeading`, Android absolute
//! orientation) are magnetic; antenna bearings are true.

/// (n, m, g, h, dg/dt, dh/dt) in nT and nT/year, epoch 2025.0, valid to 2030.
const EPOCH: f64 = 2025.0;
#[rustfmt::skip]
const WMM2025: [(usize, usize, f64, f64, f64, f64); 90] = [
    (1, 0, -29351.8, 0.0, 12.0, 0.0),
    (1, 1, -1410.8, 4545.4, 9.7, -21.5),
    (2, 0, -2556.6, 0.0, -11.6, 0.0),
    (2, 1, 2951.1, -3133.6, -5.2, -27.7),
    (2, 2, 1649.3, -815.1, -8.0, -12.1),
    (3, 0, 1361.0, 0.0, -1.3, 0.0),
    (3, 1, -2404.1, -56.6, -4.2, 4.0),
    (3, 2, 1243.8, 237.5, 0.4, -0.3),
    (3, 3, 453.6, -549.5, -15.6, -4.1),
    (4, 0, 895.0, 0.0, -1.6, 0.0),
    (4, 1, 799.5, 278.6, -2.4, -1.1),
    (4, 2, 55.7, -133.9, -6.0, 4.1),
    (4, 3, -281.1, 212.0, 5.6, 1.6),
    (4, 4, 12.1, -375.6, -7.0, -4.4),
    (5, 0, -233.2, 0.0, 0.6, 0.0),
    (5, 1, 368.9, 45.4, 1.4, -0.5),
    (5, 2, 187.2, 220.2, 0.0, 2.2),
    (5, 3, -138.7, -122.9, 0.6, 0.4),
    (5, 4, -142.0, 43.0, 2.2, 1.7),
    (5, 5, 20.9, 106.1, 0.9, 1.9),
    (6, 0, 64.4, 0.0, -0.2, 0.0),
    (6, 1, 63.8, -18.4, -0.4, 0.3),
    (6, 2, 76.9, 16.8, 0.9, -1.6),
    (6, 3, -115.7, 48.8, 1.2, -0.4),
    (6, 4, -40.9, -59.8, -0.9, 0.9),
    (6, 5, 14.9, 10.9, 0.3, 0.7),
    (6, 6, -60.7, 72.7, 0.9, 0.9),
    (7, 0, 79.5, 0.0, -0.0, 0.0),
    (7, 1, -77.0, -48.9, -0.1, 0.6),
    (7, 2, -8.8, -14.4, -0.1, 0.5),
    (7, 3, 59.3, -1.0, 0.5, -0.8),
    (7, 4, 15.8, 23.4, -0.1, 0.0),
    (7, 5, 2.5, -7.4, -0.8, -1.0),
    (7, 6, -11.1, -25.1, -0.8, 0.6),
    (7, 7, 14.2, -2.3, 0.8, -0.2),
    (8, 0, 23.2, 0.0, -0.1, 0.0),
    (8, 1, 10.8, 7.1, 0.2, -0.2),
    (8, 2, -17.5, -12.6, 0.0, 0.5),
    (8, 3, 2.0, 11.4, 0.5, -0.4),
    (8, 4, -21.7, -9.7, -0.1, 0.4),
    (8, 5, 16.9, 12.7, 0.3, -0.5),
    (8, 6, 15.0, 0.7, 0.2, -0.6),
    (8, 7, -16.8, -5.2, -0.0, 0.3),
    (8, 8, 0.9, 3.9, 0.2, 0.2),
    (9, 0, 4.6, 0.0, -0.0, 0.0),
    (9, 1, 7.8, -24.8, -0.1, -0.3),
    (9, 2, 3.0, 12.2, 0.1, 0.3),
    (9, 3, -0.2, 8.3, 0.3, -0.3),
    (9, 4, -2.5, -3.3, -0.3, 0.3),
    (9, 5, -13.1, -5.2, 0.0, 0.2),
    (9, 6, 2.4, 7.2, 0.3, -0.1),
    (9, 7, 8.6, -0.6, -0.1, -0.2),
    (9, 8, -8.7, 0.8, 0.1, 0.4),
    (9, 9, -12.9, 10.0, -0.1, 0.1),
    (10, 0, -1.3, 0.0, 0.1, 0.0),
    (10, 1, -6.4, 3.3, 0.0, 0.0),
    (10, 2, 0.2, 0.0, 0.1, -0.0),
    (10, 3, 2.0, 2.4, 0.1, -0.2),
    (10, 4, -1.0, 5.3, -0.0, 0.1),
    (10, 5, -0.6, -9.1, -0.3, -0.1),
    (10, 6, -0.9, 0.4, 0.0, 0.1),
    (10, 7, 1.5, -4.2, -0.1, 0.0),
    (10, 8, 0.9, -3.8, -0.1, -0.1),
    (10, 9, -2.7, 0.9, -0.0, 0.2),
    (10, 10, -3.9, -9.1, -0.0, -0.0),
    (11, 0, 2.9, 0.0, 0.0, 0.0),
    (11, 1, -1.5, 0.0, -0.0, -0.0),
    (11, 2, -2.5, 2.9, 0.0, 0.1),
    (11, 3, 2.4, -0.6, 0.0, -0.0),
    (11, 4, -0.6, 0.2, 0.0, 0.1),
    (11, 5, -0.1, 0.5, -0.1, -0.0),
    (11, 6, -0.6, -0.3, 0.0, -0.0),
    (11, 7, -0.1, -1.2, -0.0, 0.1),
    (11, 8, 1.1, -1.7, -0.1, -0.0),
    (11, 9, -1.0, -2.9, -0.1, 0.0),
    (11, 10, -0.2, -1.8, -0.1, 0.0),
    (11, 11, 2.6, -2.3, -0.1, 0.0),
    (12, 0, -2.0, 0.0, 0.0, 0.0),
    (12, 1, -0.2, -1.3, 0.0, -0.0),
    (12, 2, 0.3, 0.7, -0.0, 0.0),
    (12, 3, 1.2, 1.0, -0.0, -0.1),
    (12, 4, -1.3, -1.4, -0.0, 0.1),
    (12, 5, 0.6, -0.0, -0.0, -0.0),
    (12, 6, 0.6, 0.6, 0.1, -0.0),
    (12, 7, 0.5, -0.1, -0.0, -0.0),
    (12, 8, -0.1, 0.8, 0.0, 0.0),
    (12, 9, -0.4, 0.1, 0.0, -0.0),
    (12, 10, -0.2, -1.0, -0.1, -0.0),
    (12, 11, -1.3, 0.1, -0.0, 0.0),
    (12, 12, -0.7, 0.2, -0.1, -0.1),
];
const N: usize = 12;

/// Declination in degrees, east positive (true = magnetic + declination).
/// `year` is decimal; heights are in metres above the ellipsoid.
pub fn declination_deg(latitude: f64, longitude: f64, height_m: f64, year: f64) -> Option<f64> {
    if !(latitude.is_finite() && longitude.is_finite() && height_m.is_finite() && year.is_finite())
        || latitude.abs() > 89.9
    {
        return None;
    }
    let t = year.clamp(EPOCH, EPOCH + 5.0) - EPOCH;
    // Geodetic to geocentric spherical coordinates (WGS-84).
    const A: f64 = 6378.137;
    const F: f64 = 1.0 / 298.257_223_563;
    const REFERENCE_RADIUS: f64 = 6371.2;
    let e2 = F * (2.0 - F);
    let h = height_m / 1000.0;
    let phi = latitude.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let rc = A / (1.0 - e2 * sin_phi * sin_phi).sqrt();
    let p = (rc + h) * cos_phi;
    let z = (rc * (1.0 - e2) + h) * sin_phi;
    let r = p.hypot(z);
    let phi_c = (z / r).asin();
    let (x, s) = phi_c.sin_cos();
    // Schmidt semi-normalised associated Legendre functions and d/dlatitude.
    let mut pnm = [[0.0; N + 1]; N + 1];
    let mut dpnm = [[0.0; N + 1]; N + 1];
    pnm[0][0] = 1.0;
    for n in 1..=N {
        let nf = n as f64;
        for m in 0..=n {
            let mf = m as f64;
            pnm[n][m] = if n == m {
                let k = if n == 1 {
                    1.0
                } else {
                    ((2.0 * nf - 1.0) / (2.0 * nf)).sqrt()
                };
                k * s * pnm[n - 1][n - 1]
            } else {
                let previous = if n >= 2 { pnm[n - 2][m] } else { 0.0 };
                ((2.0 * nf - 1.0) * x * pnm[n - 1][m]
                    - ((nf - 1.0).powi(2) - mf * mf).max(0.0).sqrt() * previous)
                    / (nf * nf - mf * mf).sqrt()
            };
            dpnm[n][m] = ((nf * nf - mf * mf).sqrt() * pnm[n - 1][m] - nf * x * pnm[n][m]) / s;
        }
    }
    let lambda = longitude.to_radians();
    let (mut north, mut east, mut down) = (0.0, 0.0, 0.0);
    for &(n, m, g, hh, gd, hd) in &WMM2025 {
        let g = g + gd * t;
        let hh = hh + hd * t;
        let ratio = (REFERENCE_RADIUS / r).powi(n as i32 + 2);
        let (sin_m, cos_m) = (m as f64 * lambda).sin_cos();
        let cosine_part = g * cos_m + hh * sin_m;
        north -= ratio * cosine_part * dpnm[n][m];
        east += ratio * m as f64 * (g * sin_m - hh * cos_m) * pnm[n][m] / s;
        down -= ratio * (n as f64 + 1.0) * cosine_part * pnm[n][m];
    }
    // Rotate the geocentric north component onto the ellipsoid normal.
    let north = north * (phi_c - phi).cos() - down * (phi_c - phi).sin();
    Some(east.atan2(north).to_degrees())
}

/// Decimal year for a Unix time in milliseconds (365.25-day years).
pub fn decimal_year(unix_ms: i64) -> f64 {
    1970.0 + unix_ms as f64 / (365.25 * 86_400_000.0)
}

/// Decimal year now, from the wall clock.
pub fn current_year() -> f64 {
    #[cfg(target_arch = "wasm32")]
    let unix_ms = js_sys::Date::now() as i64;
    #[cfg(not(target_arch = "wasm32"))]
    let unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    decimal_year(unix_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_official_wmm2025_test_values() {
        // (year, height km, lat, lon, declination) from WMM2025_TestValues.txt.
        for (year, km, lat, lon, expected) in [
            (2025.0, 28.0, 89.0, -121.0, -99.77),
            (2025.0, 48.0, 80.0, -96.0, -29.91),
            (2025.0, 54.0, 82.0, 87.0, 54.89),
            (2025.0, 65.0, 43.0, 93.0, 0.50),
            (2025.0, 51.0, -33.0, 109.0, -5.49),
            (2025.0, 39.0, -59.0, -8.0, -15.75),
            (2025.0, 3.0, -50.0, -103.0, 27.96),
            (2025.0, 94.0, -29.0, -110.0, 15.74),
            (2025.0, 66.0, 14.0, 143.0, -0.19),
            (2025.0, 18.0, 0.0, 21.0, 1.29),
            (2025.5, 6.0, -36.0, -137.0, 20.28),
            (2025.5, 63.0, 26.0, 81.0, 0.51),
        ] {
            let d = declination_deg(lat, lon, km * 1000.0, year).unwrap();
            assert!(
                (d - expected).abs() < 0.011,
                "{lat},{lon}: {d} vs {expected}"
            );
        }
    }
    #[test]
    fn buffalo_is_about_eleven_degrees_west() {
        let year = decimal_year(1_796_706_000_000); // 2026-12-08
        assert!((2026.9..2027.0).contains(&year));
        let d = declination_deg(42.9, -78.8, 180.0, year).unwrap();
        assert!((-11.5..-10.0).contains(&d), "{d}");
        assert_eq!(declination_deg(f64::NAN, 0.0, 0.0, 2026.0), None);
    }
}

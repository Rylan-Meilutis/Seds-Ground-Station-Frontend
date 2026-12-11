// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! From a position to a point on the usual web map tiles, and back.

pub const TILE: f64 = 256.0;
/// The tiles end here: further north or south the map would be endless.
pub const MAX_LATITUDE: f64 = 85.051_128_779_806_59;

/// The point in pixels from the north-west corner of the whole map.
pub fn to_pixel(latitude: f64, longitude: f64, zoom: u8) -> (f64, f64) {
    let size = TILE * f64::from(1u32 << zoom.min(22));
    let sin = latitude
        .clamp(-MAX_LATITUDE, MAX_LATITUDE)
        .to_radians()
        .sin();
    let x = (longitude + 180.0) / 360.0 * size;
    let y = (0.5 - ((1.0 + sin) / (1.0 - sin)).ln() / (4.0 * std::f64::consts::PI)) * size;
    (x, y)
}

/// Latitude and longitude of a point in pixels.
pub fn from_pixel(x: f64, y: f64, zoom: u8) -> (f64, f64) {
    let size = TILE * f64::from(1u32 << zoom.min(22));
    let latitude = (std::f64::consts::PI * (1.0 - 2.0 * y / size))
        .sinh()
        .atan()
        .to_degrees();
    (latitude, (x / size * 360.0).rem_euclid(360.0) - 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_comes_back() {
        for (lat, lon) in [(41.13, -100.77), (-33.9, 151.2), (0.0, 0.0), (85.0, -179.9)] {
            let (x, y) = to_pixel(lat, lon, 16);
            let (a, b) = from_pixel(x, y, 16);
            assert!(
                (a - lat).abs() < 1e-9 && (b - lon).abs() < 1e-9,
                "{lat}, {lon}: {a}, {b}"
            );
        }
    }

    #[test]
    fn the_middle_of_the_world_is_the_middle_of_the_map() {
        let (x, y) = to_pixel(0.0, 0.0, 1);
        assert!((x - 256.0).abs() < 1e-9 && (y - 256.0).abs() < 1e-9);
    }
}

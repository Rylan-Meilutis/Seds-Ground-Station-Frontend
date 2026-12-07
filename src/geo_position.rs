//! The one rule for whether a latitude/longitude is a real position.
//!
//! Every place a position enters the app (this device's GPS, the browser's
//! geolocation, a manual entry, the rocket's telemetry, the station's
//! GroundStation/RRLS/pad fixes, the watch's fixes) runs it through
//! [`valid_lat_lon`]. A receiver without a fix, a zeroed struct or a missing
//! JSON number all come out as exactly (0, 0), so that point is treated as no
//! fix rather than drawn in the ocean off Africa. The map runtimes apply the
//! same rule (`isUsableLatLng` in static/ground_map/, `validLatLon` in
//! station_ui/rendering/three/replay-scene.js), as do the watch apps.

/// Below this many degrees from zero on both axes a position is (0, 0).
pub(crate) const NULL_ISLAND_EPS_DEG: f64 = 0.000_001;

/// Finite, within ±90° latitude and ±180° longitude, and not (0, 0).
pub(crate) fn valid_lat_lon(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat.abs() < NULL_ISLAND_EPS_DEG && lon.abs() < NULL_ISLAND_EPS_DEG)
}

/// What coordinate text reads without a valid position (never "0.000000, 0.000000").
pub(crate) const NO_FIX_TEXT: &str = "No fix";

/// `lat, lon` with `decimals` places, or [`NO_FIX_TEXT`] for an absent or invalid position.
pub(crate) fn format_lat_lon(position: Option<(f64, f64)>, decimals: usize) -> String {
    format_with_unit(position, decimals, "")
}

/// `lat°, lon°` with `decimals` places, or [`NO_FIX_TEXT`] for an absent or invalid position.
pub(crate) fn format_lat_lon_deg(position: Option<(f64, f64)>, decimals: usize) -> String {
    format_with_unit(position, decimals, "°")
}

/// One coordinate (`latitude` or `longitude` alone) of a position, or [`NO_FIX_TEXT`].
pub(crate) fn format_coordinate_deg(
    position: Option<(f64, f64)>,
    longitude: bool,
    decimals: usize,
) -> String {
    match valid_position(position) {
        Some((lat, lon)) => format!("{:.*}°", decimals, if longitude { lon } else { lat }),
        None => NO_FIX_TEXT.to_string(),
    }
}

fn format_with_unit(position: Option<(f64, f64)>, decimals: usize, unit: &str) -> String {
    match valid_position(position) {
        Some((lat, lon)) => format!("{lat:.decimals$}{unit}, {lon:.decimals$}{unit}"),
        None => NO_FIX_TEXT.to_string(),
    }
}

/// The position if it is valid, else no position.
pub(crate) fn valid_position(position: Option<(f64, f64)>) -> Option<(f64, f64)> {
    position.filter(|&(lat, lon)| valid_lat_lon(lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_no_fix_zero_non_finite_and_out_of_range() {
        for (lat, lon) in [
            (0.0, 0.0),
            (-0.0, 0.0),
            (0.000_000_5, -0.000_000_5),
            (f64::NAN, -78.8),
            (43.0, f64::NAN),
            (f64::INFINITY, 1.0),
            (1.0, f64::NEG_INFINITY),
            (90.1, 1.0),
            (1.0, 180.1),
        ] {
            assert!(!valid_lat_lon(lat, lon), "{lat},{lon}");
            assert_eq!(valid_position(Some((lat, lon))), None);
        }
        assert_eq!(valid_position(None), None);
    }

    #[test]
    fn coordinate_text_says_no_fix_never_zero() {
        for position in [
            None,
            Some((0.0, 0.0)),
            Some((f64::NAN, 1.0)),
            Some((1.0, f64::INFINITY)),
        ] {
            assert_eq!(format_lat_lon(position, 6), "No fix");
            assert_eq!(format_lat_lon_deg(position, 5), "No fix");
            assert_eq!(format_coordinate_deg(position, true, 6), "No fix");
        }
        let cooke = Some((42.999_982_9, -78.791_513_3));
        assert_eq!(format_lat_lon(cooke, 6), "42.999983, -78.791513");
        assert_eq!(format_lat_lon_deg(cooke, 5), "42.99998°, -78.79151°");
        assert_eq!(format_coordinate_deg(cooke, false, 6), "42.999983°");
        assert_eq!(format_coordinate_deg(cooke, true, 6), "-78.791513°");
    }

    #[test]
    fn accepts_real_positions_including_one_axis_at_zero() {
        for (lat, lon) in [(43.0, -78.8), (0.0, 32.5), (51.5, 0.0), (-90.0, 180.0)] {
            assert!(valid_lat_lon(lat, lon), "{lat},{lon}");
            assert_eq!(valid_position(Some((lat, lon))), Some((lat, lon)));
        }
    }
}

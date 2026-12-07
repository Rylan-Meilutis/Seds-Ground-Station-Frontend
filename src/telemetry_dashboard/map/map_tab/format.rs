//! Distance, heading and elevation formatting.
use super::*;

pub(super) fn tiles_url() -> String {
    map_tiles_url()
}

#[cfg(target_arch = "wasm32")]
pub(super) fn can_dispatch_map_markers() -> bool {
    crate::telemetry_dashboard::js_is_ground_map_ready()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn can_dispatch_map_markers() -> bool {
    true
}

pub(super) fn format_distance_label(
    rocket: Option<(f64, f64)>,
    user: Option<(f64, f64)>,
    metric: bool,
) -> Option<String> {
    let (rocket_lat, rocket_lon) = crate::geo_position::valid_position(rocket)?;
    let (user_lat, user_lon) = crate::geo_position::valid_position(user)?;
    let meters = haversine_meters(rocket_lat, rocket_lon, user_lat, user_lon);
    Some(format_human_distance(meters, metric))
}

pub(crate) fn haversine_meters(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let lat1 = lat1.to_radians();
    let lon1 = lon1.to_radians();
    let lat2 = lat2.to_radians();
    let lon2 = lon2.to_radians();
    let d_lat = lat2 - lat1;
    let d_lon = lon2 - lon1;
    let a = (d_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    EARTH_RADIUS_M * c
}

#[cfg(any(target_os = "ios", target_os = "android"))]
pub(super) fn heading_delta_degrees(a: f64, b: f64) -> f64 {
    let diff = (b - a).rem_euclid(360.0);
    diff.min(360.0 - diff)
}

pub(super) fn format_human_distance(meters: f64, metric: bool) -> String {
    if metric {
        if meters < 1_000.0 {
            format!("{:.0} m", meters.round())
        } else {
            let km = meters / 1_000.0;
            if km < 10.0 {
                format!("{km:.1} km")
            } else {
                format!("{km:.0} km")
            }
        }
    } else {
        let feet = meters * 3.280_839_895;
        if feet < 1_000.0 {
            format!("{:.0} ft", feet.round())
        } else {
            let miles = feet / 5_280.0;
            if miles < 10.0 {
                format!("{miles:.1} mi")
            } else {
                format!("{miles:.0} mi")
            }
        }
    }
}

pub(crate) fn format_precise_distance(meters: f64, metric: bool) -> String {
    if metric {
        if meters < 1_000.0 {
            format!("{meters:.2} m")
        } else {
            format!("{:.2} km", meters / 1_000.0)
        }
    } else {
        let feet = meters * 3.280_839_895;
        if feet < 5_280.0 {
            format!("{feet:.2} ft")
        } else {
            format!("{:.2} mi", feet / 5_280.0)
        }
    }
}

pub(crate) fn format_elevation(meters: Option<f64>, metric: bool) -> String {
    let Some(meters) = sanitize_altitude_m(meters) else {
        return "--".to_string();
    };
    if metric {
        format!("{meters:.2} m")
    } else {
        format!("{:.2} ft", meters * 3.280_839_895)
    }
}

pub(crate) fn sanitize_altitude_m(meters: Option<f64>) -> Option<f64> {
    meters.filter(|value| value.is_finite())
}

#[cfg(test)]
mod no_fix_tests {
    use super::*;

    #[test]
    fn no_distance_from_or_to_a_position_without_a_fix() {
        let cooke = Some((42.999_982_9, -78.791_513_3));
        let furnas = Some((43.001_93, -78.787_07));
        assert!(format_distance_label(furnas, cooke, true).is_some());
        for missing in [None, Some((0.0, 0.0)), Some((f64::NAN, 1.0))] {
            assert_eq!(format_distance_label(furnas, missing, true), None);
            assert_eq!(format_distance_label(missing, cooke, false), None);
        }
    }
}

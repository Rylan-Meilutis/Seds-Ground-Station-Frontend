//! The FC launch site (GroundStation26 `docs/integrated-ground-test.md` 6.1b,
//! 7.4): the centre of the FC's GPS acceptance window, its altitude window
//! and the replay CSV checks. The station persists the setting and resends
//! `LAUNCH_SITE` until the FC echoes it; with no setting the FC keeps its
//! compiled site. Administrators set it in Administration > Station
//! locations, the row beside the pad (`station_positions_admin`), saved with
//! the other locations (`POST /api/station_positions` `launch_site`).
use serde::{Deserialize, Serialize};

pub(crate) const PATH: &str = "/api/fc/launch-site";
pub(crate) const ALT_MIN_M: f64 = -500.0;
pub(crate) const ALT_MAX_M: f64 = 9000.0;

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Site {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_msl_m: f64,
}

impl Site {
    pub(crate) fn label(&self) -> String {
        let position = Some((self.lat_deg, self.lon_deg));
        if crate::geo_position::valid_position(position).is_none() {
            return crate::geo_position::NO_FIX_TEXT.to_string();
        }
        format!(
            "{}, {:.1} m MSL",
            crate::geo_position::format_lat_lon_deg(position, 6),
            self.alt_msl_m
        )
    }
}

/// `GET /api/fc/launch-site`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Status {
    pub configured: Option<Site>,
    pub compiled_default: Option<Site>,
    pub fc_reported: Option<Site>,
    pub confirmed: bool,
    pub pending: bool,
}

/// `PUT /api/fc/launch-site`: a site, or `{reset: true}`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(untagged)]
pub(crate) enum Request {
    Set(Site),
    Reset { reset: bool },
}

pub(crate) fn reset_request() -> Request {
    Request::Reset { reset: true }
}

/// The FC's acceptance rule: |lat| ≤ 90, |lon| ≤ 180, alt −500..9000 m.
pub(crate) fn validate(site: &Site) -> Result<(), String> {
    if !(site.lat_deg.is_finite() && site.lat_deg.abs() <= 90.0) {
        return Err("Latitude must be between -90 and 90 degrees.".into());
    }
    if !(site.lon_deg.is_finite() && site.lon_deg.abs() <= 180.0) {
        return Err("Longitude must be between -180 and 180 degrees.".into());
    }
    if !(site.alt_msl_m.is_finite() && (ALT_MIN_M..=ALT_MAX_M).contains(&site.alt_msl_m)) {
        return Err("Altitude must be between -500 and 9000 m MSL.".into());
    }
    if !crate::geo_position::valid_lat_lon(site.lat_deg, site.lon_deg) {
        return Err("0, 0 is what a receiver without a fix reports; enter the launch site.".into());
    }
    Ok(())
}

/// The site the FC uses or will use, in words.
pub(crate) fn state_label(status: &Status) -> String {
    match (
        status.configured.is_some(),
        status.confirmed,
        status.pending,
    ) {
        (false, _, _) => "No setting: the FC uses its compiled default".into(),
        (true, true, _) => "Confirmed: the FC reports the configured site".into(),
        (true, false, true) => "Pending: resending until the FC reports the configured site".into(),
        (true, false, false) => "Not confirmed: the FC has not reported the configured site".into(),
    }
}

/// What saving a change tells the FC, for the confirmation.
pub(crate) fn confirm_lines(request: &Request) -> Vec<String> {
    let mut lines = match request {
        Request::Set(site) => vec![format!("Send the FC launch site {}.", site.label())],
        Request::Reset { .. } => vec!["Clear the setting. The station stops sending a site; the FC returns to its compiled default at its next reset.".into()],
    };
    lines.push("The site is the centre of the FC's ±1° GPS acceptance window and its altitude window, and the replayed ground-test GPS must lie within ±1° of it.".into());
    lines.push("The FC applies it only before Launch (Armed or earlier, no replay running). The station resends it every 10 s until the FC echoes it.".into());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_decodes_the_contract_shape_and_defaults() {
        let s: Status = serde_json::from_value(json!({
            "configured": {"lat_deg": 32.99, "lon_deg": -106.97, "alt_msl_m": 1401.0},
            "compiled_default": {"lat_deg": 31.758, "lon_deg": -102.046, "alt_msl_m": 890.016},
            "fc_reported": null, "confirmed": false, "pending": true
        }))
        .unwrap();
        assert_eq!(
            s.compiled_default,
            Some(Site {
                lat_deg: 31.758,
                lon_deg: -102.046,
                alt_msl_m: 890.016
            })
        );
        assert_eq!(s.fc_reported, None);
        assert!(state_label(&s).starts_with("Pending"));
        let empty: Status = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, Status::default());
        assert!(state_label(&empty).contains("compiled default"));
        let confirmed = Status {
            configured: s.configured,
            confirmed: true,
            ..Status::default()
        };
        assert!(state_label(&confirmed).starts_with("Confirmed"));
    }

    #[test]
    fn validation_matches_the_fc_rule() {
        let site = |lat_deg, lon_deg, alt_msl_m| Site {
            lat_deg,
            lon_deg,
            alt_msl_m,
        };
        assert!(validate(&site(31.758, -102.046, 890.016)).is_ok());
        assert!(validate(&site(90.0, 180.0, 9000.0)).is_ok());
        assert!(validate(&site(-90.0, -180.0, -500.0)).is_ok());
        assert!(
            validate(&site(0.0, 0.0, 100.0))
                .unwrap_err()
                .contains("without a fix")
        );
        assert_eq!(site(0.0, 0.0, 100.0).label(), "No fix");
        assert!(
            validate(&site(90.01, 0.0, 0.0))
                .unwrap_err()
                .contains("Latitude")
        );
        assert!(
            validate(&site(0.0, -180.5, 0.0))
                .unwrap_err()
                .contains("Longitude")
        );
        assert!(
            validate(&site(0.0, 0.0, 9000.1))
                .unwrap_err()
                .contains("Altitude")
        );
        assert!(
            validate(&site(0.0, 0.0, -501.0))
                .unwrap_err()
                .contains("Altitude")
        );
        assert!(validate(&site(f64::NAN, 0.0, 0.0)).is_err());
        assert!(validate(&site(0.0, f64::INFINITY, 0.0)).is_err());
        assert!(confirm_lines(&Request::Set(site(1.0, 2.0, 3.0)))[0].contains("1.000000°"));
        assert!(confirm_lines(&reset_request())[0].contains("compiled default"));
    }

    #[test]
    fn request_bodies() {
        let site = Site {
            lat_deg: 32.5,
            lon_deg: -106.9,
            alt_msl_m: 1400.0,
        };
        assert_eq!(
            serde_json::to_value(Request::Set(site)).unwrap(),
            json!({"lat_deg": 32.5, "lon_deg": -106.9, "alt_msl_m": 1400.0})
        );
        assert_eq!(
            serde_json::to_value(reset_request()).unwrap(),
            json!({"reset": true})
        );
    }
}

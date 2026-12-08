//! The vehicle's attitude and heading as the station serves them
//! (`VEHICLE_ATTITUDE`, docs/backend-contract.md "Vehicle attitude"): the
//! quaternion body to east-north-up and the compass heading, derived by the
//! station from the Flight Computer's attitude estimate. The maps point the
//! rocket by it (`window.__gs26_rocket_attitude` + `gs26-rocket-attitude`),
//! and the watch snapshot gives its rocket target the heading. Without it the
//! maps fall back to the GPS course.
use super::*;

/// The station's derived attitude row.
pub(crate) const VEHICLE_ATTITUDE_TYPE: &str = "VEHICLE_ATTITUDE";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RocketAttitude {
    /// Body to ENU, `[w, x, y, z]`.
    pub q_enu: [f64; 4],
    /// Compass bearing, degrees clockwise from true north.
    pub heading_deg: f64,
    /// The nose's angle from vertical.
    pub tilt_deg: f64,
}

impl RocketAttitude {
    /// From a `VEHICLE_ATTITUDE` row's values; None for any other row, a
    /// missing value or a quaternion without length.
    pub(crate) fn from_values(data_type: &str, values: &[Option<f32>]) -> Option<Self> {
        if data_type != VEHICLE_ATTITUDE_TYPE {
            return None;
        }
        let v = |i: usize| {
            values
                .get(i)
                .copied()
                .flatten()
                .map(f64::from)
                .filter(|v| v.is_finite())
        };
        let q = [v(0)?, v(1)?, v(2)?, v(3)?];
        let norm = q.iter().map(|c| c * c).sum::<f64>().sqrt();
        if norm < 1e-6 {
            return None;
        }
        Some(Self {
            q_enu: q.map(|c| c / norm),
            heading_deg: v(4)?.rem_euclid(360.0),
            tilt_deg: v(5)?,
        })
    }

    pub(crate) fn from_row(row: &TelemetryRow) -> Option<Self> {
        Self::from_values(&row.data_type, &row.values)
    }

    /// The JS value the maps read (`window.__gs26_rocket_attitude`).
    pub(crate) fn js_value(attitude: Option<Self>) -> String {
        match attitude {
            Some(a) => format!(
                "{{q:[{:.5},{:.5},{:.5},{:.5}],heading_deg:{:.2},tilt_deg:{:.2}}}",
                a.q_enu[0], a.q_enu[1], a.q_enu[2], a.q_enu[3], a.heading_deg, a.tilt_deg
            ),
            None => "null".into(),
        }
    }
}

/// The station's newest vehicle attitude.
pub(crate) fn latest_rocket_attitude() -> Option<RocketAttitude> {
    UI_TELEMETRY_STORE
        .lock()
        .ok()
        .and_then(|store| store.latest_rocket_attitude())
}

static LAST_PUSHED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Hands the newest attitude to the maps when it changed (to the rounding
/// the maps can show).
pub(crate) fn sync_rocket_attitude_to_maps() {
    let value = RocketAttitude::js_value(latest_rocket_attitude());
    {
        let Ok(mut last) = LAST_PUSHED.lock() else {
            return;
        };
        if last.as_deref() == Some(value.as_str()) {
            return;
        }
        *last = Some(value.clone());
    }
    crate::telemetry_dashboard::js_eval(&format!(
        "(function(){{try{{window.__gs26_rocket_attitude={value};window.dispatchEvent(new CustomEvent('gs26-rocket-attitude'));}}catch(e){{}}}})();"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_attitude_row_is_an_attitude() {
        let row = [0.7071, 0.0, 0.0, 0.7071, 370.0, 3.0].map(Some);
        let a = RocketAttitude::from_values(VEHICLE_ATTITUDE_TYPE, &row).unwrap();
        assert!((a.heading_deg - 10.0).abs() < 1e-9);
        assert!((a.q_enu.iter().map(|c| c * c).sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(RocketAttitude::from_values("ASCENT_STATE", &row).is_none());
        let mut short = row.to_vec();
        short[4] = None;
        assert!(RocketAttitude::from_values(VEHICLE_ATTITUDE_TYPE, &short).is_none());
        let zero = [0.0, 0.0, 0.0, 0.0, 10.0, 0.0].map(Some);
        assert!(RocketAttitude::from_values(VEHICLE_ATTITUDE_TYPE, &zero).is_none());
        let nan = [f32::NAN, 0.0, 0.0, 1.0, 10.0, 0.0].map(Some);
        assert!(RocketAttitude::from_values(VEHICLE_ATTITUDE_TYPE, &nan).is_none());
    }

    #[test]
    fn the_maps_get_the_quaternion_and_heading() {
        let a = RocketAttitude::from_values(
            VEHICLE_ATTITUDE_TYPE,
            &[1.0, 0.0, 0.0, 0.0, 42.5, 0.0].map(Some),
        );
        assert_eq!(
            RocketAttitude::js_value(a),
            "{q:[1.00000,0.00000,0.00000,0.00000],heading_deg:42.50,tilt_deg:0.00}"
        );
        assert_eq!(RocketAttitude::js_value(None), "null");
    }
}

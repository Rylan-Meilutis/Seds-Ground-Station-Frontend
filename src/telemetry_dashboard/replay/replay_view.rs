//! Size check shared by saved recording and portable-file trajectory readers.
use super::map_3d::FlightTrack;

const MAX_POINTS: usize = 8_192;

pub(crate) fn checked_track(track: FlightTrack) -> Result<FlightTrack, String> {
    if track.points.len() > MAX_POINTS {
        return Err("The saved trajectory is too large to replay".into());
    }
    Ok(track)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_trajectory_keeps_the_fields_the_replay_shows() {
        let doc: FlightTrack = serde_json::from_value(json!({
            "upper_id": 9, "truncated": false, "t0_ms": 10,
            "points": [{"timestamp_ms": 1, "latitude": 31.0, "longitude": -102.0, "altitude_m": 900.0, "phase": "boost", "velocity_ned": [1.0, 2.0, -3.0]}],
            "phases": [{"phase": "boost", "start_ms": 0, "end_ms": null}],
            "events": [{"kind": "abort", "t_ms": 5, "label": "Abort (pad)"}]
        }))
        .unwrap();
        let back = serde_json::to_value(checked_track(doc).unwrap()).unwrap();
        assert_eq!(back["points"][0]["velocity_ned"], json!([1.0, 2.0, -3.0]));
        assert_eq!(back["events"][0]["label"], "Abort (pad)");
        assert_eq!(back["t0_ms"], 10);
        let big = FlightTrack {
            points: vec![
                serde_json::from_value(
                    json!({"timestamp_ms": 1, "latitude": 1.0, "longitude": 1.0, "altitude_m": 1.0})
                )
                .unwrap();
                MAX_POINTS + 1
            ],
            ..FlightTrack::default()
        };
        assert!(checked_track(big).is_err());
    }
}

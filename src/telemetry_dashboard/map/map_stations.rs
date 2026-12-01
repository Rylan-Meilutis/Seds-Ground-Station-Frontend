//! GroundStation, RRLS and pad markers for the map. Positions come from the
//! backend's antenna snapshot: fresh station GPS first, then the administrator's
//! saved fallback, then the last stale fix; the pad is always the saved one.
use super::station_fix::{STATUS_PATH, Snapshot};
use super::{http_get_json, js_eval};
use dioxus::prelude::*;

const POLL_MS: u32 = 3_000;

fn stations_payload(snapshot: &Snapshot) -> serde_json::Value {
    let entries: Vec<serde_json::Value> = [
        ("gs", &snapshot.ground_station),
        ("rrls", &snapshot.rrls),
        ("pad", &snapshot.pad),
    ]
        .into_iter()
        .filter_map(|(role, fix)| {
            let fix = fix.as_ref().filter(|f| f.usable())?;
            let alt = fix.altitude_m.filter(|a| a.is_finite());
            Some(serde_json::json!({"role": role, "lat": fix.latitude, "lon": fix.longitude, "live": fix.live(),
                "alt_m": alt, "alt_ref": fix.altitude_reference.clone().unwrap_or_else(|| "unknown".into())}))
        })
        .collect();
    serde_json::Value::Array(entries)
}
fn stations_js(snapshot: &Snapshot) -> String {
    let json = stations_payload(snapshot);
    format!(
        "(function(){{try{{window.__gs26_pending_stations={json};if(typeof window.setGroundMapStations===\"function\"){{window.setGroundMapStations(window.__gs26_pending_stations);}}}}catch(e){{console.warn(\"setGroundMapStations threw:\",e);}}}})();"
    )
}

/// Polls station positions while the map is mounted and places the markers on both views.
/// The coordinates themselves are listed on the Data tab (`PositionsCard`), not over the map.
#[component]
pub(super) fn MapStations() -> Element {
    use_future(move || async move {
        loop {
            // Every poll, so a re-created 2D map gets them again.
            if super::dashboard_page_visible()
                && let Ok(next) = http_get_json::<Snapshot>(STATUS_PATH).await
            {
                js_eval(&stations_js(&next));
            }
            super::status_push::wait(STATUS_PATH, POLL_MS).await;
        }
    });
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::super::station_fix::StationFix;
    use super::*;
    fn fix() -> StationFix {
        StationFix {
            latitude: 43.02,
            longitude: -78.82,
            ..Default::default()
        }
    }
    #[test]
    fn labels_distinguish_saved_manual_device_location_live_and_stale() {
        let manual = StationFix {
            manual: true,
            source: "Saved RRLS (manual)".into(),
            ..fix()
        };
        assert_eq!(manual.provenance(), "saved, manual entry");
        let device = StationFix {
            manual: true,
            accuracy_m: Some(12.4),
            source: "Saved GroundStation (device location)".into(),
            ..fix()
        };
        assert_eq!(device.provenance(), "saved, device location ±12 m");
        let copied = StationFix {
            manual: true,
            accuracy_m: Some(2.6),
            source: "Saved RRLS (station GPS)".into(),
            ..fix()
        };
        assert_eq!(copied.provenance(), "saved, station GPS ±3 m");
        let live = StationFix {
            accuracy_m: Some(3.0),
            age_ms: 1_500,
            source: "RRLS GPS".into(),
            ..fix()
        };
        assert_eq!(live.provenance(), "live GPS ±3 m, 1 s old");
        let stale = StationFix {
            stale: true,
            age_ms: 600_000,
            ..fix()
        };
        assert_eq!(stale.provenance(), "last GPS 10 min old (stale)");
    }
    #[test]
    fn markers_carry_only_usable_positions_and_whether_they_are_live() {
        let snapshot = Snapshot {
            rocket: None,
            ground_station: Some(StationFix {
                manual: true,
                ..fix()
            }),
            rrls: Some(StationFix {
                latitude: f64::NAN,
                ..fix()
            }),
            pad: None,
        };
        assert_eq!(
            stations_payload(&snapshot),
            serde_json::json!([{"role": "gs", "lat": 43.02, "lon": -78.82, "live": false, "alt_m": null, "alt_ref": "unknown"}])
        );
        // The altitude and its datum go to the 3D map (markers at their real height).
        let live = Snapshot {
            rocket: None,
            ground_station: None,
            rrls: Some(StationFix {
                altitude_m: Some(212.0),
                altitude_reference: Some("ellipsoid".into()),
                ..fix()
            }),
            pad: None,
        };
        assert_eq!(
            stations_payload(&live),
            serde_json::json!([{"role": "rrls", "lat": 43.02, "lon": -78.82, "live": true, "alt_m": 212.0, "alt_ref": "ellipsoid"}])
        );
        assert!(stations_js(&live).contains("window.setGroundMapStations("));
    }
    #[test]
    fn the_served_pad_is_a_saved_station_badge() {
        let snapshot: Snapshot = serde_json::from_str(
            r#"{"rocket":null,"ground_station":null,"rrls":null,"pad":{"latitude":31.0,"longitude":-102.0,"age_ms":0,"stale":false,"source":"Saved Pad (manual)","manual":true},"rssi":null,"gpsd_configured":false}"#,
        )
        .unwrap();
        assert_eq!(
            stations_payload(&snapshot),
            serde_json::json!([{"role": "pad", "lat": 31.0, "lon": -102.0, "live": false, "alt_m": null, "alt_ref": "unknown"}])
        );
        // Older stations have no pad.
        let old: Snapshot = serde_json::from_str(r#"{"ground_station":null,"rrls":null}"#).unwrap();
        assert_eq!(stations_payload(&old), serde_json::json!([]));
    }
}

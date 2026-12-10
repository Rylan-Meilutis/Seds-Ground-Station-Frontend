//! Positions on the Data tab: the rocket's, the pad's, the GroundStation's and the RRLS's fixes exactly as
//! the station reports them (`GET /api/antenna/status`), each with where it came from. They used
//! to be written over the map; the map now only draws the markers.
use super::layout::ThemeConfig;
use super::station_fix::{STATUS_PATH, Snapshot, StationFix};
use dioxus::prelude::*;

const POLL_MS: u32 = 3_000;

/// The rows to list: (name, coordinates, provenance), usable fixes only, in a fixed order.
pub(crate) fn position_rows(snapshot: &Snapshot) -> Vec<(&'static str, String, String)> {
    [
        ("Rocket", &snapshot.rocket),
        ("Pad", &snapshot.pad),
        ("GS", &snapshot.ground_station),
        ("RRLS", &snapshot.rrls),
    ]
    .into_iter()
    .filter_map(|(name, fix)| {
        let fix: &StationFix = fix.as_ref().filter(|f| f.usable())?;
        let altitude = fix
            .altitude_m
            .filter(|a| a.is_finite())
            .map(|a| format!(", {a:.0} m"))
            .unwrap_or_default();
        Some((
            name,
            format!(
                "{}{altitude}",
                crate::geo_position::format_lat_lon(Some((fix.latitude, fix.longitude)), 5)
            ),
            fix.provenance(),
        ))
    })
    .collect()
}

/// Polls the station's positions while the Data tab shows and lists them; nothing without one.
#[component]
pub(crate) fn PositionsCard(theme: ThemeConfig) -> Element {
    let mut snapshot = use_signal(Snapshot::default);
    use_future(move || async move {
        loop {
            if super::dashboard_page_visible()
                && let Ok(next) = super::http_get_json::<Snapshot>(STATUS_PATH).await
                && *snapshot.peek() != next
            {
                snapshot.set(next);
            }
            super::status_push::wait(STATUS_PATH, POLL_MS).await;
        }
    });
    let rows = position_rows(&snapshot.read());
    if rows.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "gs26-positions-card", "aria-label": "Positions",
            style: "display:grid; gap:4px; padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background}; color:{theme.text_primary}; font-size:0.8rem; line-height:1.25; min-width:0;",
            h3 { style: "margin:0; font-size:0.82rem; color:{theme.text_secondary};", "Positions" }
            dl { style: "display:grid; grid-template-columns:minmax(0,max-content) minmax(0,1fr); gap:2px 10px; margin:0;",
                for (name_key, (name, coords, provenance)) in crate::telemetry_dashboard::list_keys::keyed(rows, |(name, _, _)| name.to_string()) {
                    div { key: "{name_key}", style: "display:contents;",
                        dt { style: "font-weight:800;", "data-position": "{name}", "{name}" }
                        dd { style: "margin:0; min-width:0; overflow-wrap:anywhere; font-variant-numeric:tabular-nums;",
                            "{coords}"
                            span { style: "color:{theme.text_muted};", " · {provenance}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(lat: f64, lon: f64) -> StationFix {
        StationFix {
            latitude: lat,
            longitude: lon,
            ..Default::default()
        }
    }

    #[test]
    fn lists_the_rocket_and_stations_with_provenance_and_skips_unusable_fixes() {
        let snapshot = Snapshot {
            rocket: Some(StationFix {
                altitude_m: Some(1290.4),
                age_ms: 400,
                ..fix(31.76, -102.04)
            }),
            ground_station: Some(StationFix {
                latitude: f64::NAN,
                ..fix(0.0, 0.0)
            }),
            rrls: Some(StationFix {
                manual: true,
                source: "Saved RRLS (manual)".into(),
                ..fix(31.7552, -102.0418)
            }),
            pad: Some(StationFix {
                manual: true,
                source: "Saved Pad (manual)".into(),
                ..fix(31.75, -102.05)
            }),
        };
        let rows = position_rows(&snapshot);
        assert_eq!(
            rows,
            vec![
                (
                    "Rocket",
                    "31.76000, -102.04000, 1290 m".to_string(),
                    "live GPS, 0 s old".to_string()
                ),
                (
                    "Pad",
                    "31.75000, -102.05000".to_string(),
                    "saved, manual entry".to_string()
                ),
                (
                    "RRLS",
                    "31.75520, -102.04180".to_string(),
                    "saved, manual entry".to_string()
                ),
            ]
        );
        assert!(position_rows(&Snapshot::default()).is_empty());
    }

    #[test]
    fn decodes_the_rocket_fix_from_the_status() {
        let snapshot: Snapshot = serde_json::from_str(
            r#"{"rocket":{"latitude":31.76,"longitude":-102.04,"age_ms":400,"stale":false,"source":"RF","manual":false},"ground_station":null,"rrls":null,"rssi":null,"gpsd_configured":true}"#,
        )
        .unwrap();
        assert_eq!(position_rows(&snapshot)[0].0, "Rocket");
    }
}

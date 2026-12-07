//! "No map tiles from the station": the map says so when the station serves no imagery, instead
//! of a plain map (the 2D map's grid, the 3D view's plain ground) that looks like a fault. The
//! state is the station's (`GET /api/terrain/status`): `imagery.available` false, or none of the
//! imagery tiles it checked around its launch site (`check.imagery[].present` all 0). The watches
//! say the same for their cached tiles (docs/watch-companion.md "Map background").
use super::*;

/// How often the open map asks again (the station may have downloaded its map data meanwhile).
const STATUS_POLL_MS: u64 = 60_000;

/// The notice for a `GET /api/terrain/status` reply; None when the station has tiles, or when the
/// reply does not say (an older station, a failed request).
pub(crate) fn no_tiles_text(status: &serde_json::Value) -> Option<&'static str> {
    if status["imagery"]["available"].as_bool() == Some(false) {
        return Some("No map tiles from the station");
    }
    let checked = status["check"]["imagery"].as_array()?;
    let present = |c: &serde_json::Value| c["present"].as_u64().unwrap_or(0);
    let counted = |c: &serde_json::Value| c["checked"].as_u64().unwrap_or(0);
    (!checked.is_empty()
        && checked.iter().any(|c| counted(c) > 0)
        && checked.iter().all(|c| present(c) == 0))
    .then_some("No map tiles from the station around the launch site")
}

/// The station's tile notice, polled while the map is open.
pub(super) fn use_no_tiles_notice() -> Signal<Option<&'static str>> {
    let mut notice = use_signal(|| None::<&'static str>);
    use_future(move || async move {
        loop {
            if let Ok(status) = http_get_json::<serde_json::Value>("/api/terrain/status").await {
                let next = no_tiles_text(&status);
                if *notice.peek() != next {
                    notice.set(next);
                }
            }
            crate::telemetry_dashboard::clock::sleep_ms(STATUS_POLL_MS).await;
        }
    });
    notice
}

/// The notice as a chip over the map (a status: read out once, never in the way of the map).
pub(super) fn no_tiles_chip(text: &str, theme: &ThemeConfig) -> Element {
    rsx! {
        span { class: "gs26-map-chip", role: "status", "data-map-no-tiles": "",
            style: "color:{theme.warning_text}; border-color:{theme.warning_border}; background:{theme.warning_background};",
            "{translate_text(text)}"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/backend-contract")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn a_station_without_imagery_says_so() {
        // The backend's own reply for a station with no map data.
        let empty = fixture("terrain/status-empty.json");
        assert_eq!(
            no_tiles_text(&empty),
            Some("No map tiles from the station")
        );
    }

    #[test]
    fn imagery_elsewhere_but_none_around_the_launch_site() {
        let status = serde_json::json!({"imagery": {"available": true, "max_zoom": 17},
            "check": {"imagery": [{"z": 12, "present": 0, "checked": 6}, {"z": 17, "present": 0, "checked": 196}]}});
        assert_eq!(
            no_tiles_text(&status),
            Some("No map tiles from the station around the launch site")
        );
    }

    #[test]
    fn tiles_or_no_word_from_the_station_show_nothing() {
        for status in [
            serde_json::json!({"imagery": {"available": true, "max_zoom": 17},
                "check": {"imagery": [{"z": 12, "present": 6, "checked": 6}, {"z": 17, "present": 0, "checked": 196}]}}),
            serde_json::json!({"imagery": {"available": true}, "check": {"imagery": []}}),
            serde_json::json!({"available": true, "coverage": 1}),
            serde_json::Value::Null,
        ] {
            assert_eq!(no_tiles_text(&status), None, "{status}");
        }
    }

    #[test]
    fn the_chip_is_a_status_in_the_warning_colours() {
        fn app() -> Element {
            no_tiles_chip("No map tiles from the station", &ThemeConfig::default())
        }
        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        let theme = ThemeConfig::default();
        assert!(html.contains("role=\"status\"") && html.contains("data-map-no-tiles"));
        assert!(html.contains("No map tiles from the station"));
        assert!(html.contains(&theme.warning_background), "{html}");
    }
}

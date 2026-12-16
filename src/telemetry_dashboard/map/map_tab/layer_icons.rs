//! The icon beside each switch in the map's Layers sheet, drawn as the maps draw that layer: a
//! station's badge glyph (the 2D map's `GS26_STATION_GLYPHS`, the 3D map's `STATION_GLYPHS` in
//! buildings.js; a test keeps them the same), the rocket and viewer dots, and swatches of the paths and areas in the
//! maps' colours (docs/backend-contract.md palette). A layer without one gets an empty slot so the
//! labels line up. Station roles are the station's: a role without a glyph has none.
use dioxus::prelude::*;

/// The ground station: a laptop.
pub(crate) const GLYPH_GS: &str = "M4.5 15.5V6A1.5 1.5 0 0 1 6 4.5H18A1.5 1.5 0 0 1 19.5 6V15.5M2 18.5H22L20.5 15.5H3.5ZM10.5 17H13.5";
/// The RRLS: a backpack (the relay is carried).
pub(crate) const GLYPH_RRLS: &str = "M4.5 21.5V11.5A7.5 7.5 0 0 1 19.5 11.5V21.5ZM9.5 4.6V2.5H14.5V4.6M8 21.5V15H16V21.5M8 18H16M10 10.5H14";
/// The pad: a rocket standing on its launch stand, the tower and its arm beside it.
pub(crate) const GLYPH_PAD: &str = "M2.5 21.5H21.5M5.5 21.5V18.5H18.5V21.5M12 2.5C14 4.2 15 6.8 15 9.8V18.5H9V9.8C9 6.8 10 4.2 12 2.5ZM9 14L7 16.5V18.5M15 14L17 16.5V18.5M4 21.5V5.5M4 8.5H9.2";

/// The landing area (map-3d.js LANDING_*): lavender over a dark casing, a purple tint.
const LANDING: (&str, &str, &str) = ("#d8b4fe", "#a855f7", "#0f172a");

/// The icon's SVG (24 x 16, `currentColor` for a glyph), or None for an empty slot.
pub(crate) fn layer_icon_svg(id: &str) -> Option<String> {
    let glyph = |d: &str| {
        format!(
            r##"<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></svg>"##
        )
    };
    let swatch = |body: String| {
        format!(
            r##"<svg viewBox="0 0 24 16" width="24" height="16" aria-hidden="true" focusable="false">{body}</svg>"##
        )
    };
    let line = |stops: &[&str], dashed: bool| {
        // A line in the path's colours (the phases in order for a track), dashed for a prediction.
        let n = stops.len();
        let segs: String = stops
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (x0, x1) = (2.0 + 20.0 * i as f64 / n as f64, 2.0 + 20.0 * (i + 1) as f64 / n as f64);
                format!(r##"<line x1="{x0:.1}" y1="8" x2="{x1:.1}" y2="8" stroke="{c}" stroke-width="3"{}/>"##,
                    if dashed { r##" stroke-dasharray="3 2""## } else { "" })
            })
            .collect();
        swatch(format!(
            r##"<line x1="1" y1="8" x2="23" y2="8" stroke="#0f172a" stroke-width="5" stroke-linecap="round"/>{segs}"##
        ))
    };
    let dot = |fill: &str, ring: &str| {
        swatch(format!(
            r##"<circle cx="12" cy="8" r="5.5" fill="{fill}" stroke="{ring}" stroke-width="2"/>"##
        ))
    };
    let area = |stroke: &str, fill: &str, casing: &str| {
        swatch(format!(
            r##"<rect x="2.5" y="2.5" width="19" height="11" rx="5.5" fill="{fill}" fill-opacity="0.55" stroke="{casing}" stroke-width="4"/><rect x="2.5" y="2.5" width="19" height="11" rx="5.5" fill="none" stroke="{stroke}" stroke-width="2" stroke-dasharray="3 2"/>"##
        ))
    };
    let phases = ["#94a3b8", "#f97316", "#facc15", "#38bdf8", "#22c55e"];
    Some(match id {
        "station.gs" => glyph(GLYPH_GS),
        "station.rrls" => glyph(GLYPH_RRLS),
        "station.pad" => glyph(GLYPH_PAD),
        "rocket" => dot("#f97316", "#0f172a"),
        "me" => dot("#2563eb", "#ffffff"),
        "actual_path" => line(&phases, false),
        "predicted_path" => line(&phases, true),
        "flight_plan" => line(&["#f97316"], true),
        "landing_area" => area(LANDING.0, LANDING.1, LANDING.2),
        "landing_spot" => dot(LANDING.0, LANDING.2),
        "searched_area" => area("#22c55e", "#22c55e", "#0f172a"),
        "searchers" => line(&["#0ea5e9", "#eab308"], false),
        "signal_loss" => line(&["#f472b6"], true),
        _ => return None,
    })
}

/// The icon slot of one row.
pub(crate) fn layer_icon(id: &str) -> Element {
    let svg = layer_icon_svg(id).unwrap_or_default();
    rsx! { span { class: "gs26-map-layer-icon", "data-layer-icon": "{id}", dangerous_inner_html: "{svg}" } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_glyphs_are_the_maps_own() {
        let map2d = include_str!("../../../../static/ground_map/00_state_and_runtime.js");
        let map3d = include_str!("../../../../station_ui/rendering/three/map-3d.js");
        // The 3D map's badges (buildings.js STATION_GLYPHS, re-exported by map-3d.js).
        let badges3d = include_str!("../../../../station_ui/rendering/three/buildings.js");
        for (role, d) in [("gs", GLYPH_GS), ("rrls", GLYPH_RRLS), ("pad", GLYPH_PAD)] {
            assert!(map2d.contains(&format!("{role}: \"{d}\"")), "2D {role}");
            assert!(badges3d.contains(&format!("{role}: '{d}'")), "3D {role}");
        }
        assert!(map3d.contains(&format!(
            "LANDING_COLOR = '{}', LANDING_FILL = '{}', LANDING_CASING = '{}'",
            LANDING.0, LANDING.1, LANDING.2
        )));
    }

    #[test]
    fn a_laptop_for_the_gs_and_a_backpack_for_the_rrls() {
        let gs = layer_icon_svg("station.gs").unwrap();
        let rrls = layer_icon_svg("station.rrls").unwrap();
        assert!(gs.contains(GLYPH_GS) && gs.contains("currentColor"));
        assert!(rrls.contains(GLYPH_RRLS));
        assert!(layer_icon_svg("landing_area").unwrap().contains("#d8b4fe"));
        assert_eq!(
            layer_icon_svg("station.weather"),
            None,
            "a role without a glyph"
        );
        assert_eq!(layer_icon_svg("view_3d"), None);
    }
}

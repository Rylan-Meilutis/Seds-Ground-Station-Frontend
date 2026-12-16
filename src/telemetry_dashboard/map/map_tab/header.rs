//! The map's on-map chrome: the view buttons (layers, recovery search, 2D/3D, full screen) floating over the
//! map like a navigation app's, the distance/altitude chip and the map canvas. Nothing sits in a
//! row above the map, so the map keeps the height.
use super::*;
use crate::telemetry_dashboard::recovery_search_view::{
    SHEET_ID as SEARCH_SHEET_ID, Summary as SearchSummary,
};

/// Height of one floating button and the gap MapLibre leaves between control groups.
const MAP_BUTTON_PX: u32 = 44;
const MAP_CONTROL_GAP_PX: u32 = 10;

/// Styled like the 2D map's MapLibre control groups (static/ground_map/06_controls_and_sources.js)
/// and the 3D map's (station_ui/rendering/three/map-3d.js), so every floating control matches.
pub(super) const MAP_CHROME_CSS: &str = r#"
    .gs26-map-card {
      display:flex; flex:1 1 auto; flex-direction:column; gap:8px; padding-top:8px;
      width:100%; height:100%; max-height:100%; min-height:0;
      border-radius:12px; background:var(--gs26-map-card-bg, #121b26);
      border:1px solid var(--gs26-map-card-border, #50627c);
      box-shadow:0 10px 25px rgba(0,0,0,0.45); box-sizing:border-box; overflow:hidden;
    }
    /* Full screen covers the page, clear of the notch and the home indicator. */
    .gs26-map-card.gs26-map-card-fullscreen {
      position:fixed; inset:0; z-index:9999; width:auto; height:auto; max-height:none;
      padding:max(10px, env(safe-area-inset-top)) max(10px, env(safe-area-inset-right))
        max(10px, env(safe-area-inset-bottom)) max(10px, env(safe-area-inset-left));
      border:0; border-radius:0; box-shadow:none;
      background:var(--gs26-map-fullscreen-bg, #030712);
    }
    /* The map is not text: a drag or a long press on the map card (2D, 3D, its markers,
       chips, buttons and the panels over it) pans or zooms, never selects or highlights it
       (WKWebView too), and no tap flashes a highlight; a field in it can still be typed in
       and selected. selectstart/dragstart are also cancelled on the map itself
       (static/ground_map/11_init_and_markers.js installMapNoSelectOnce). */
    .gs26-map-card, .gs26-map-card * {
      user-select:none; -webkit-user-select:none;
      -webkit-touch-callout:none; -webkit-tap-highlight-color:transparent;
    }
    .gs26-map-card input, .gs26-map-card textarea, .gs26-map-card [contenteditable="true"] {
      user-select:text; -webkit-user-select:text;
    }
    .gs26-map-stage #ground-map .maplibregl-ctrl-top-right {
      top: var(--gs26-map-ctrl-top, 0px);
    }
    .gs26-map-view-buttons {
      position:absolute; right:10px; top:10px; z-index:4;
      display:flex; flex-direction:column;
      background:var(--gs26-panel-background, #142033);
      border:1px solid var(--gs26-border, #46566e);
      border-radius:10px; overflow:hidden; box-shadow:0 3px 12px #0003;
    }
    .gs26-map-view-buttons button {
      display:grid; place-items:center; box-sizing:border-box;
      width:auto; min-width:44px; height:44px; min-height:44px;
      padding:0; margin:0; border:0; border-radius:0;
      background:var(--gs26-button-background, #1e293b);
      color:var(--gs26-button-text, #e2e8f0);
      font:800 15px/1 system-ui, sans-serif; letter-spacing:0.02em;
      cursor:pointer; touch-action:manipulation;
    }
    /* The group can widen for enlarged 2D/3D text. Keep its four rows aligned and
       the same height so the map controls below it stay clear. */
    .gs26-map-view-buttons button[data-map-view] {
      padding-inline:4px !important; line-height:1 !important; white-space:nowrap;
    }
    .gs26-map-view-buttons button + button { border-top:1px solid var(--gs26-border, #46566e); }
    .gs26-map-view-buttons button:hover { filter:brightness(1.15); }
    .gs26-map-view-buttons button:focus-visible { outline:2px solid #60a5fa; outline-offset:-3px; }
    .gs26-map-view-buttons button[aria-pressed="true"] { color:#60a5fa; }
    .gs26-map-view-buttons svg { width:20px; height:20px; display:block; }
    /* A search running: a dot on the search icon (red while this device shares its track). */
    .gs26-map-view-buttons button[data-map-search-button] { position:relative; }
    .gs26-map-view-buttons button[data-search-state="on"]::after,
    .gs26-map-view-buttons button[data-map-search-sharing="true"]::after {
      content:""; position:absolute; top:8px; right:8px; width:8px; height:8px; border-radius:50%;
      background:#22c55e; box-shadow:0 0 0 2px var(--gs26-button-background, #1e293b);
    }
    .gs26-map-view-buttons button[data-map-search-sharing="true"]::after { background:#ef4444; }
    /* The running search's chip: a small pill, with a 44 px tall tap target around it. */
    .gs26-map-search-chip {
      pointer-events:auto; display:flex; align-items:center; min-height:44px; max-width:100%;
      margin:-10px 0; padding:0; border:0; background:none; cursor:pointer; touch-action:manipulation;
    }
    .gs26-map-search-chip:focus-visible { outline:none; }
    .gs26-map-search-chip:focus-visible .gs26-map-chip { outline:2px solid #60a5fa; outline-offset:1px; }
    .gs26-map-search-chip .gs26-map-chip { color:#bbf7d0; border-color:#166534; background:#052e16; }
    .gs26-map-search-chip[data-map-search-sharing="true"] .gs26-map-chip { color:#fecaca; border-color:#991b1b; background:#450a0a; }
    .gs26-map-chips {
      position:absolute; left:10px; top:10px; z-index:4; max-width:calc(100% - 84px);
      display:flex; flex-direction:column; align-items:flex-start; gap:6px; pointer-events:none;
    }
    .gs26-map-chip {
      pointer-events:auto; max-width:100%; box-sizing:border-box;
      padding:5px 9px; border-radius:999px;
      background:var(--gs26-panel-background, #142033); border:1px solid var(--gs26-border, #46566e);
      box-shadow:0 3px 12px #0003; color:var(--gs26-app-text, #e2e8f0);
      font:700 0.76rem/1.1 system-ui, sans-serif; white-space:nowrap; overflow:hidden; text-overflow:ellipsis;
    }
    button.gs26-map-chip { cursor:pointer; }
    .gs26-map-chips { max-height:calc(100% - 20px); overflow-y:auto; }
    .gs26-map-location.gs26-map-chip {
      flex:none; display:flex; align-items:center; flex-wrap:wrap; gap:4px 8px;
      white-space:normal; overflow-wrap:anywhere; border-radius:var(--gs-radius-control,10px);
    }
    .gs26-map-location span { min-width:0; }
    .gs26-map-chips .gs26-map-location button.gs-btn {
      height:auto !important; min-height:44px !important; max-width:100%;
      line-height:1.25 !important; white-space:normal; overflow-wrap:anywhere;
    }

"#;

/// Where the map's own control stack starts below the view buttons (`--gs26-map-ctrl-top`).
pub(super) fn map_control_offset_px(buttons: u32) -> u32 {
    MAP_CONTROL_GAP_PX + buttons * (MAP_BUTTON_PX + 1) + 1
}

const ICON_ENTER_FULLSCREEN: &str = "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5";
const ICON_EXIT_FULLSCREEN: &str = "M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5";
const ICON_LAYERS: &str = "M12 3 21 8 12 13 3 8ZM3 12.5l9 5 9-5M3 17l9 5 9-5";
const ICON_SEARCH: &str = "M17 10.5a6.5 6.5 0 1 1-13 0 6.5 6.5 0 0 1 13 0ZM15.2 15.2 20 20";

fn icon(path: &'static str) -> Element {
    rsx! {
        svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
            path { d: "{path}" }
        }
    }
}

/// How many floating view buttons there are (`map_control_offset_px`).
pub(super) const MAP_VIEW_BUTTONS: u32 = 4;

/// The recovery search button's state: its sheet is open, and what the search is doing.
pub(super) struct SearchButton {
    pub open: bool,
    pub summary: SearchSummary,
    pub on_click: EventHandler<MouseEvent>,
}

/// Top right over both views: Layers (layers_sheet.rs), recovery search (recovery_search_view.rs,
/// with a dot while a search runs), 2D/3D (labelled with the view it switches to) and full screen.
pub(super) fn map_view_buttons(
    three_d: bool,
    layers_open: bool,
    on_layers: EventHandler<MouseEvent>,
    search: SearchButton,
    fullscreen: bool,
    on_fullscreen: EventHandler<MouseEvent>,
) -> Element {
    let search_label = search.summary.button_label();
    let (target, label) = if three_d {
        ("2d", "Show the 2D map")
    } else {
        ("3d", "Show the 3D map")
    };
    let fullscreen_label = if fullscreen {
        translate_text("Exit full screen")
    } else {
        translate_text("Full screen")
    };
    rsx! {
        div { class: "gs26-map-view-buttons", role: "group", "aria-label": "Map view",
            button { r#type: "button", "data-map-layers-button": "", "aria-haspopup": "dialog", "aria-expanded": "{layers_open}",
                "aria-controls": "gs26-map-layers-sheet", title: "{translate_text(\"Map layers\")}", "aria-label": "{translate_text(\"Map layers\")}",
                onclick: on_layers,
                {icon(ICON_LAYERS)}
            }
            button { r#type: "button", "data-map-search-button": "", "data-search-state": "{search.summary.state}",
                "data-map-search-sharing": "{search.summary.sharing}",
                "aria-haspopup": "dialog", "aria-expanded": "{search.open}", "aria-controls": SEARCH_SHEET_ID,
                title: "{search_label}", "aria-label": "{search_label}",
                onclick: search.on_click,
                {icon(ICON_SEARCH)}
            }
            button { r#type: "button", "data-map-view": "{target}", title: "{label}", "aria-label": "{label}",
                onclick: move |_| super::super::map_3d::set_view_mode(!three_d),
                if three_d { "2D" } else { "3D" }
            }
            button { r#type: "button", "data-map-fullscreen": "{fullscreen}", title: "{fullscreen_label}", "aria-label": "{fullscreen_label}",
                onclick: on_fullscreen,
                {icon(if fullscreen { ICON_EXIT_FULLSCREEN } else { ICON_ENTER_FULLSCREEN })}
            }
        }
    }
}

/// The distance and altitude chip, top left over the map (only when there is something to show).
#[allow(clippy::too_many_arguments)]
pub(super) fn map_meta_chip(
    distance_text: Option<String>,
    rocket_elevation_text: &str,
    user_elevation_text: &str,
    rocket_altitude_value: Option<f64>,
    user_altitude_value: Option<f64>,
    show_distance: bool,
    show_altitude: bool,
) -> Option<String> {
    let mut parts = Vec::new();
    if show_distance && let Some(distance) = distance_text {
        parts.push(format!("Dist {distance}"));
    }
    if show_altitude {
        // Without a rocket fix the altitude reads as no fix, never 0.00 ft.
        if rocket_altitude_value.is_some() {
            parts.push(format!("Rocket alt {rocket_elevation_text}"));
        } else {
            parts.push(format!("Rocket alt {}", crate::geo_position::NO_FIX_TEXT));
        }
        if user_altitude_value.is_some() {
            parts.push(format!("My alt {user_elevation_text}"));
        }
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The running search's chip over the map (top left, under the distance chip): tap opens the
/// recovery search sheet. Nothing while no search runs and this device does not share.
pub(super) fn search_chip(summary: &SearchSummary, on_click: EventHandler<MouseEvent>) -> Element {
    let Some(text) = summary.chip_text() else {
        return rsx! {};
    };
    rsx! {
        button { r#type: "button", class: "gs26-map-search-chip", "data-map-search-chip": "{summary.state}",
            "data-map-search-sharing": "{summary.sharing}", "aria-haspopup": "dialog", "aria-controls": SEARCH_SHEET_ID,
            "aria-label": "{text}. Open recovery search", title: "Open recovery search",
            onclick: on_click,
            span { class: "gs26-map-chip", "{text}" }
        }
    }
}

pub(super) fn map_canvas(theme: &ThemeConfig) -> Element {
    rsx! {
        div {
            id: "ground-map",
            style: "width:100%; height:100%; box-sizing:border-box; border-radius:12px; overflow:hidden; background:{theme.panel_background}; border:1px solid {theme.border_strong}; overscroll-behavior:contain;",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_is_not_selectable() {
        let rule = MAP_CHROME_CSS
            .split(".gs26-map-card, .gs26-map-card * {")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("the map card's no-select rule");
        for property in [
            "user-select:none",
            "-webkit-user-select:none",
            "-webkit-touch-callout:none",
            "-webkit-tap-highlight-color:transparent",
        ] {
            assert!(rule.contains(property), "{property}");
        }
        // Fields in the card stay editable and selectable.
        assert!(MAP_CHROME_CSS.contains(".gs26-map-card input, .gs26-map-card textarea"));
        assert!(MAP_CHROME_CSS.contains("user-select:text; -webkit-user-select:text;"));
    }

    #[test]
    fn control_stack_starts_below_the_view_buttons() {
        // Four buttons (layers, recovery search, 2D/3D, full screen): 10 + 4 x 45 + 1.
        assert_eq!(map_control_offset_px(MAP_VIEW_BUTTONS), 191);
        assert_eq!(map_control_offset_px(2), 101);
    }

    fn render_buttons(summary: SearchSummary, open: bool) -> String {
        #[derive(Props, Clone, PartialEq)]
        struct P {
            summary: SearchSummary,
            open: bool,
        }
        fn app(p: P) -> Element {
            rsx! {
                {map_view_buttons(false, false, EventHandler::new(|_| {}),
                    SearchButton { open: p.open, summary: p.summary.clone(), on_click: EventHandler::new(|_| {}) },
                    false, EventHandler::new(|_| {}))}
                {search_chip(&p.summary, EventHandler::new(|_| {}))}
            }
        }
        let mut dom = VirtualDom::new_with_props(app, P { summary, open });
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn recovery_search_is_a_map_button_and_a_chip_while_running() {
        let off = SearchSummary {
            state: "off",
            covered: None,
            sharing: false,
        };
        let html = render_buttons(off, false);
        // A labelled 44 px button in the control column that opens the sheet; no chip.
        assert!(html.contains("data-map-search-button"), "{html}");
        assert!(
            html.contains("aria-label=\"Recovery search\"")
                && html.contains("title=\"Recovery search\"")
        );
        assert!(
            html.contains("aria-controls=\"gs26-map-search-sheet\"")
                && html.contains("aria-haspopup=\"dialog\"")
        );
        assert!(html.contains("aria-expanded=\"false\""));
        assert!(!html.contains("data-map-search-chip"));
        assert_eq!(
            html.matches("<button").count(),
            4,
            "layers, search, 2D/3D, full screen"
        );
        let on = SearchSummary {
            state: "on",
            covered: Some("42.5%".into()),
            sharing: false,
        };
        let html = render_buttons(on, true);
        assert!(
            html.contains("aria-label=\"Recovery search (on)\"")
                && html.contains("data-search-state=\"on\"")
        );
        assert!(html.contains("aria-expanded=\"true\""));
        assert!(
            html.contains("data-map-search-chip=\"on\"") && html.contains("Search on · 42.5%"),
            "{html}"
        );
        // The chip's tap target is 44 px tall; the search button is a 44 px view button.
        assert!(
            MAP_CHROME_CSS.contains(".gs26-map-search-chip {")
                && MAP_CHROME_CSS.contains("min-height:44px; max-width:100%;")
        );
    }

    #[test]
    fn chip_shows_only_what_is_enabled_and_known() {
        assert_eq!(
            map_meta_chip(
                Some("0.4 mi".into()),
                "1 ft",
                "2 ft",
                None,
                None,
                true,
                true
            ),
            Some("Dist 0.4 mi · Rocket alt No fix".into())
        );
        assert_eq!(
            map_meta_chip(None, "0.00 ft", "", None, None, false, true),
            Some("Rocket alt No fix".into()),
            "no rocket fix never reads 0.00 ft"
        );
        assert_eq!(
            map_meta_chip(
                Some("0.4 mi".into()),
                "100 ft",
                "2 ft",
                Some(30.0),
                None,
                false,
                true
            ),
            Some("Rocket alt 100 ft".into())
        );
        assert_eq!(map_meta_chip(None, "", "", None, None, true, false), None);
    }
}

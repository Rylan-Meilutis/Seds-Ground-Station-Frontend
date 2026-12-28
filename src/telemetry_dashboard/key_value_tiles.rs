//! Key-value tiles: the one design for every key-value grid of the
//! simulator, FlightForge and flight-prediction views. Each label (muted)
//! sits over its own value (bold, tabular digits), with any detail small
//! under the value, so a pair always reads as one unit and a value never
//! sits beside the next column's label.
//!
//! The grid is a `<dl>`; each tile a `<div>` holding its `<dt>` and
//! `<dd>`s. Tiles are at least 10.75rem wide (172 px at normal text size),
//! up to six on a row, 1.5rem apart across and 0.75rem down against
//! 0.125rem from a label to its value (`.gs-kv-*` in design_system.css), so
//! they follow the text size. A `wide` tile (a long value such as a wind
//! model, or any value longer than [`WIDE_CHARS`]) takes a row of its own and
//! reads as prose: body size, regular weight. tests/kv-tiles-browser.mjs
//! holds the layout to this.
use dioxus::prelude::*;

/// A value longer than this many characters is prose on a row of its own.
pub(crate) const WIDE_CHARS: usize = 40;

/// The grid of tiles. Extra attributes (`data-*`, `aria-label`) go on the
/// `<dl>`.
#[component]
pub(crate) fn KeyValueTiles(
    #[props(extends = GlobalAttributes)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    rsx! {
        dl { class: "gs-kv-tiles", ..attributes, {children} }
    }
}

/// One key-value pair. Extra attributes (`data-*`, `key`) go on the tile.
#[component]
pub(crate) fn KvTile(
    /// The label, shown muted over the value.
    #[props(into)]
    label: String,
    /// The value as text, already formatted (units, digit grouping).
    #[props(default, into)]
    value: String,
    /// A row of its own, the value as prose (always for a long value).
    #[props(default)]
    wide: bool,
    /// Beside the label, e.g. an (i) button.
    #[props(default)]
    label_extra: Option<Element>,
    /// Inside the value, after its text (an (i) button) or in place of it.
    #[props(default)]
    value_extra: Option<Element>,
    /// Small and muted under the value (a source, an age).
    #[props(default)]
    detail: Option<Element>,
    /// More attributes for the tile, built at run time (`Attribute::new`).
    #[props(default)]
    extra_attributes: Vec<Attribute>,
    #[props(extends = GlobalAttributes)] attributes: Vec<Attribute>,
    /// Further `dd`s after the value (one line per run in a comparison).
    #[props(default)]
    children: Element,
) -> Element {
    let class = if wide || value.chars().count() > WIDE_CHARS {
        "gs-kv-tile gs-kv-tile--wide"
    } else {
        "gs-kv-tile"
    };
    let has_value = !value.is_empty() || value_extra.is_some();
    let mut attributes = attributes;
    attributes.extend(extra_attributes);
    rsx! {
        div { class, ..attributes,
            dt { class: "gs-kv-label", "{label}" {label_extra} }
            if has_value {
                dd { class: "gs-kv-value", "{value}" {value_extra} }
            }
            if let Some(detail) = detail {
                dd { class: "gs-kv-detail", {detail} }
            }
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(element: Element) -> String {
        dioxus::ssr::render_element(element)
    }

    #[test]
    fn a_grid_is_a_definition_list_with_its_attributes() {
        let out = html(rsx! {
            KeyValueTiles { "data-test-grid": "x", "aria-label": "Figures",
                KvTile { label: "Apogee", value: "3,048 m" }
            }
        });
        assert!(out.starts_with("<dl class=\"gs-kv-tiles\""), "{out}");
        assert!(out.contains("data-test-grid=\"x\""), "{out}");
        assert!(out.contains("aria-label=\"Figures\""), "{out}");
        assert!(out.ends_with("</dl>"), "{out}");
    }

    #[test]
    fn the_label_comes_before_its_value_in_one_tile() {
        let out = html(rsx! {
            KeyValueTiles {
                KvTile { label: "Apogee", value: "3,048 m", "data-figure": "apogee" }
                KvTile { label: "Top speed", value: "300 m/s" }
            }
        });
        let tiles: Vec<&str> = out.split("<div class=\"gs-kv-tile\"").skip(1).collect();
        assert_eq!(tiles.len(), 2, "{out}");
        assert!(tiles[0].contains("data-figure=\"apogee\""), "{out}");
        let (label, value) = (
            tiles[0].find("Apogee").unwrap(),
            tiles[0].find("3,048 m").unwrap(),
        );
        assert!(label < value, "{out}");
        assert!(
            tiles[0].contains("<dt class=\"gs-kv-label\">Apogee</dt>"),
            "{out}"
        );
        assert!(
            tiles[0].contains("<dd class=\"gs-kv-value\">3,048 m</dd>"),
            "{out}"
        );
        assert!(!tiles[0].contains("Top speed"), "one pair per tile: {out}");
    }

    #[test]
    fn a_wide_tile_has_its_own_class_and_a_detail_its_own_line() {
        let out = html(rsx! {
            KvTile { label: "Wind model", value: "Forecast layers to 3 km", wide: true,
                detail: rsx! { span { "forecast · 10 min old" } } }
        });
        assert!(
            out.contains("class=\"gs-kv-tile gs-kv-tile--wide\""),
            "{out}"
        );
        let value = out.find("gs-kv-value").unwrap();
        let detail = out.find("<dd class=\"gs-kv-detail\"><span>forecast · 10 min old</span></dd>");
        assert!(
            detail.is_some_and(|d| d > value),
            "detail under the value: {out}"
        );
    }

    #[test]
    fn a_long_value_is_wide_on_its_own() {
        let short =
            html(rsx! { KvTile { label: "Apogee", value: "10,007 ft (±1σ 9,186–10,827 ft)" } });
        assert!(short.contains("class=\"gs-kv-tile\""), "{short}");
        let long = html(
            rsx! { KvTile { label: "Weather used", value: "Open-Meteo forecast, 30 min old, 21.0 °C, 910 hPa" } },
        );
        assert!(
            long.contains("class=\"gs-kv-tile gs-kv-tile--wide\""),
            "{long}"
        );
    }

    #[test]
    fn extras_sit_beside_the_label_and_inside_the_value() {
        let out = html(rsx! {
            KvTile { label: "Target", value: "1,000 m",
                label_extra: rsx! { button { "i" } },
                value_extra: rsx! { em { "±50" } } }
        });
        assert!(
            out.contains("<dt class=\"gs-kv-label\">Target<button>i</button></dt>"),
            "{out}"
        );
        assert!(
            out.contains("<dd class=\"gs-kv-value\">1,000 m<em>±50</em></dd>"),
            "{out}"
        );
    }

    #[test]
    fn attributes_built_at_run_time_go_on_the_tile() {
        let extra = vec![Attribute::new("data-source", "forecast", None, false)];
        let out = html(
            rsx! { KvTile { label: "Wind", value: "4 m/s", "data-x": "1", extra_attributes: extra } },
        );
        assert!(out.contains("data-x=\"1\""), "{out}");
        assert!(out.contains("data-source=\"forecast\""), "{out}");
    }

    #[test]
    fn no_empty_value_line_and_further_lines_follow() {
        let out = html(rsx! {
            KvTile { label: "Apogee",
                dd { class: "gs-kv-value", "run A 1 m" }
                dd { class: "gs-kv-value", "run B 2 m" }
            }
        });
        assert_eq!(out.matches("<dd").count(), 2, "{out}");
        assert!(
            out.find("run A").unwrap() < out.find("run B").unwrap(),
            "{out}"
        );
        let bare = html(rsx! { KvTile { label: "Nothing" } });
        assert!(!bare.contains("<dd"), "{bare}");
    }
}

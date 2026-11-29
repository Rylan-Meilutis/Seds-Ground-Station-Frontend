//! Map header and metadata rows.
use super::*;

pub(super) const MAP_HEADER_CSS: &str = r#"
    .gs26-map-header-shell {
      display:flex;
      flex-direction:column;
      gap:4px;
      min-width:0;
    }
    .gs26-map-header-row {
      display:grid;
      grid-template-columns:minmax(0, 1fr) auto minmax(0, 1fr);
      align-items:center;
      gap:6px 8px;
      box-sizing:border-box;
      min-width:0;
    }
    .gs26-map-header-title-wrap {
      display:flex;
      align-items:center;
      grid-column:1;
      min-width:0;
    }
    .gs26-map-header-main {
      display:flex;
      align-items:center;
      gap:8px;
      flex:1 1 auto;
      min-width:0;
      min-height:28px;
    }
    .gs26-map-header-inline-meta {
      display:none;
      grid-column:2;
      align-items:center;
      justify-content:center;
      min-width:0;
      max-width:100%;
    }
    .gs26-map-header-actions {
      display:flex;
      align-items:center;
      gap:6px;
      grid-column:3;
      justify-self:end;
      flex-wrap:nowrap;
      min-height:28px;
    }
    .gs26-map-header-meta-shell {
      display:flex;
      justify-content:center;
      align-items:center;
      min-width:0;
    }
    .gs26-map-header-shell.gs26-map-header-inline-compact .gs26-map-header-inline-meta {
      display:flex;
    }
    .gs26-map-header-shell.gs26-map-header-inline-compact .gs26-map-header-stacked-meta {
      display:none;
    }
    @media (min-width: 980px) {
      .gs26-map-header-shell.gs26-map-header-inline-wide {
        gap:0;
      }
      .gs26-map-header-shell.gs26-map-header-inline-wide .gs26-map-header-row {
        align-items:center;
        gap:8px;
      }
      .gs26-map-header-shell.gs26-map-header-inline-wide .gs26-map-header-main {
        flex:0 1 auto;
        min-width:100px;
      }
      .gs26-map-header-shell.gs26-map-header-inline-wide .gs26-map-header-inline-meta {
        display:flex;
        min-width:280px;
        max-width:min(52vw, 720px);
      }
      .gs26-map-header-shell.gs26-map-header-inline-wide .gs26-map-header-stacked-meta {
        display:none;
      }
    }
"#;

#[allow(clippy::too_many_arguments)]
pub(super) fn map_header_row(
    theme: &ThemeConfig,
    resolved_title: &str,
    distance_text: Option<String>,
    rocket_elevation_text: &str,
    user_elevation_text: &str,
    rocket_altitude_value: Option<f64>,
    user_altitude_value: Option<f64>,
    show_header_distance: bool,
    show_header_altitude: bool,
    show_enable_compass: bool,
    compass_button: Option<(String, EventHandler<MouseEvent>)>,
    fullscreen_button: (String, EventHandler<MouseEvent>),
    fullscreen_mode: bool,
) -> Element {
    let shell_padding = if fullscreen_mode {
        "0 2px"
    } else {
        "6px 8px 0 8px"
    };
    let title_size = if fullscreen_mode { "1rem" } else { "0.98rem" };
    let distance_available = show_header_distance && distance_text.is_some();
    let rocket_altitude_available = rocket_altitude_value.is_some();
    let user_altitude_available = user_altitude_value.is_some();
    let altitude_available =
        show_header_altitude && (rocket_altitude_available || user_altitude_available);
    let show_header_metadata = distance_available || altitude_available;
    let distance_only = distance_available && !altitude_available;
    let altitude_only = altitude_available && !distance_available;
    let compact_inline = distance_only || altitude_only;
    let shell_class = if compact_inline {
        "gs26-map-header-shell gs26-map-header-inline-compact"
    } else if show_header_metadata {
        "gs26-map-header-shell gs26-map-header-inline-wide"
    } else {
        "gs26-map-header-shell"
    };

    rsx! {
        div { class: "{shell_class}", style: "padding:{shell_padding};",
            div { class: "gs26-map-header-row",
                div { class: "gs26-map-header-title-wrap",
                    div { class: "gs26-map-header-main",
                        h2 { style: "margin:0; color:{theme.text_primary}; font-size:{title_size}; line-height:1; flex:1 1 auto; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;", "{resolved_title}" }
                    }
                }
                if show_header_metadata {
                    div { class: "gs26-map-header-inline-meta",
                        {map_meta_row(
                            theme,
                            distance_text.clone(),
                            rocket_elevation_text,
                            user_elevation_text,
                            rocket_altitude_value,
                            user_altitude_value,
                            distance_available,
                            altitude_available,
                        )}
                    }
                }
                div { class: "gs26-map-header-actions",
                    if show_enable_compass {
                        if let Some((style, onclick)) = compass_button {
                            button {
                                style: "{compact_button_style(&style)}",
                                onclick,
                                "{translate_text(\"Enable Compass\")}"
                            }
                        }
                    }
                    button {
                        style: "{compact_button_style(&fullscreen_button.0)}",
                        onclick: fullscreen_button.1,
                        if fullscreen_mode {
                            "{translate_text(\"Exit Fullscreen\")}"
                        } else {
                            "{translate_text(\"Fullscreen\")}"
                        }
                    }
                }
            }
            if show_header_metadata {
                div { class: "gs26-map-header-meta-shell gs26-map-header-stacked-meta",
                    {map_meta_row(
                        theme,
                        distance_text,
                        rocket_elevation_text,
                        user_elevation_text,
                        rocket_altitude_value,
                        user_altitude_value,
                        distance_available,
                        altitude_available,
                    )}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map_meta_row(
    theme: &ThemeConfig,
    distance_text: Option<String>,
    rocket_elevation_text: &str,
    user_elevation_text: &str,
    rocket_altitude_value: Option<f64>,
    user_altitude_value: Option<f64>,
    show_distance: bool,
    show_altitude: bool,
) -> Element {
    let distance_label = "Dist";
    let rocket_label = "🚀 Alt";
    let user_label = "🧍 Alt";
    let rocket_altitude_available = rocket_altitude_value.is_some();
    let user_altitude_available = user_altitude_value.is_some();
    let any_altitude_available = rocket_altitude_available || user_altitude_available;

    rsx! {
        div { style: "display:flex; align-items:center; justify-content:center; gap:4px; min-width:0; overflow:hidden; white-space:nowrap;",
            if show_distance {
                if let Some(distance_value) = distance_text {
                    span { style: "color:{theme.text_secondary}; font-size:0.76rem; font-weight:700; min-width:0; overflow:hidden; text-overflow:ellipsis; line-height:1;", "{distance_label}: {distance_value}" }
                }
            }
            if show_distance && show_altitude && any_altitude_available {
                span { style: "color:{theme.border_soft}; font-size:0.7rem; font-weight:700; line-height:1; flex:0 0 auto;", "|" }
            }
            if show_altitude {
                if rocket_altitude_available {
                    span { style: "color:{theme.text_muted}; font-size:0.72rem; font-weight:600; min-width:0; overflow:hidden; text-overflow:ellipsis; line-height:1;", "{rocket_label}: {rocket_elevation_text}" }
                }
                if rocket_altitude_available && user_altitude_available {
                    span { style: "color:{theme.border_soft}; font-size:0.7rem; font-weight:700; line-height:1; flex:0 0 auto;", "|" }
                }
                if user_altitude_available {
                    span { style: "color:{theme.text_muted}; font-size:0.72rem; font-weight:600; min-width:0; overflow:hidden; text-overflow:ellipsis; line-height:1;", "{user_label}: {user_elevation_text}" }
                }
            }
        }
    }
}

pub(super) fn compact_button_style(base: &str) -> String {
    format!("{base} padding:4px 9px; font-size:0.78rem; line-height:1;")
}

pub(super) fn map_canvas(theme: &ThemeConfig) -> Element {
    rsx! {
        div {
            id: "ground-map",
            style: "width:100%; height:100%; box-sizing:border-box; border-radius:12px; overflow:hidden; background:{theme.panel_background}; border:1px solid {theme.border_strong}; overscroll-behavior:contain;",
        }
    }
}

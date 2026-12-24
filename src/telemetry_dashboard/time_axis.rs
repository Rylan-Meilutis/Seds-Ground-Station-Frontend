//! Presentation of elapsed time in an existing sampled chart.
use dioxus::prelude::*;
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_AXIS: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone, PartialEq, Serialize)]
pub(super) struct TimeEvent {
    pub ms: i64,
    pub label: String,
}

#[component]
pub(super) fn TimeAxis(
    duration_ms: i64,
    source_id: String,
    plot_left: f64,
    plot_right: f64,
    view_width: f64,
    #[props(default)] events: Vec<TimeEvent>,
    /// Network time (ms) at the window's right edge: a zoomed view (graph_zoom.rs) stays on the
    /// same times while samples arrive. Without it a zoomed view follows the window.
    #[props(default)]
    end_ms: Option<i64>,
) -> Element {
    let id = use_hook(|| {
        format!(
            "gs26-time-axis-{}",
            NEXT_AXIS.fetch_add(1, Ordering::Relaxed)
        )
    });
    let dispose = id.clone();
    use_drop(move || {
        super::js_eval(&format!("window.gs26DisposeTimeAxis?.('{dispose}');"));
    });
    let mount = id.clone();
    let points = serde_json::to_string(&events).unwrap_or_default();
    let left_pct = plot_left / view_width * 100.0;
    let right_pct = (1.0 - plot_right / view_width) * 100.0;
    // The window's end moves with each sample too: it shares the one style attribute with the
    // length, so a new sample is one attribute write, not two.
    let end_ms = end_ms
        .map(|ms| format!("--gs26-time-end:{ms};"))
        .unwrap_or_default();
    rsx! {
        div {
            // The window length and end are the only values that change with each sample. They
            // are CSS variables of one style attribute: the tick positions follow the length in
            // CSS, and the script redraws ticks, events and slider values only when they change
            // (no DOM writes per chart frame).
            id:"{id}", class: "gs26-time-axis", style: "--gs26-time-duration:{duration_ms};{end_ms}", "data-events": points,
            "data-plot-left": "{plot_left}", "data-plot-right": "{plot_right}",
            onmounted: move |_| {
                let scripts = concat!(include_str!("../../assets/browser/time_axis.js"), "\n", include_str!("../../assets/browser/time_axis_view.js"));
                super::js_eval(&format!("{scripts}\nwindow.gs26MountTimeAxis('{mount}');"));
            },
            div {
                class: "gs26-time-track", role: "slider", tabindex: "0", aria_label: "Time cursor",
                aria_valuemin: "0", aria_valuemax: "0", aria_valuenow: "0",
                aria_describedby: "{id}-help", style: "margin-inline:{left_pct}% {right_pct}%;",
                div { "data-time-ticks": "", aria_hidden: "true" }
            }
            div { class: "gs26-time-tools",
                output { "Time from window end" }
                button { class:"gs-btn gs-btn--ghost", r#type:"button", "data-time-fullscreen":"", "Full screen" }
            }
            div { hidden:true, "data-time-event-group":"",
                super::RememberedDetails {
                    section_id:"chart.events.{source_id}", summary:rsx! {span {"data-time-event-count":"","Events"}},
                    ol { "data-time-events": "" }
                }
            }
            span { id:"{id}-help", class:"gs26-time-help",
                "Use left and right arrows to move the cursor, shift and an arrow to pan, plus and minus to zoom, or 0 to reset. Drag a time range, pinch, or hold Ctrl or Command and scroll to zoom."
            }
        }
    }
}

/// The cursor's marker area over a time plot: also the plot box the graph
/// readout (graph_readout.rs) measures, so both share the plot's geometry.
pub(super) fn cursor_line(left: f64, right: f64, width: f64) -> Element {
    let start = left / width * 100.0;
    let end = (1.0 - right / width) * 100.0;
    rsx! {
        div { class:"gs26-time-marker-area", aria_hidden:"true", "data-readout-plot":"", style:"left:{start}%;right:{end}%;",
            span { "data-time-cursor":"", hidden:true }
        }
    }
}

//! Zoom and pan of every graph: ctrl/cmd + wheel or a pinch zooms, dragging pans, and a
//! "Reset zoom" button in the graph's upper-right corner returns to the default view. Graphs
//! with the same link (one time axis) zoom and pan together. One component for all graphs.
//!
//! The browser script (`assets/browser/graph_zoom.js`) owns the gestures, the linked views and
//! the button. A graph drawn here declares its default x range and draws the part it is given
//! (`ZoomView::visible`); a live time plot's zoom is drawn by its time axis
//! (`time_axis_view.js`), in network time, so the view stays put while samples arrive.
//! Display only: nothing here sends a command or changes station state.
use super::graph_readout::PlotBox;
use dioxus::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ZOOM: AtomicUsize = AtomicUsize::new(1);

/// The deepest zoom, as a fraction of the default range (the script's `MIN_FRACTION`).
pub(crate) const MIN_FRACTION: f64 = 1.0 / 500.0;

const SCRIPT: &str = include_str!("../../assets/browser/graph_zoom.js");

/// The part of a graph's default x range to draw: all of it, or the zoomed view inside it.
/// A view from a linked graph with a wider range is cut to this graph's range; one that misses
/// it, or is not a range, shows the default.
pub(crate) fn visible_range(view: Option<(f64, f64)>, (x0, x1): (f64, f64)) -> (f64, f64) {
    let span = x1 - x0;
    let Some((a, b)) = view else {
        return (x0, x1);
    };
    if !(a.is_finite() && b.is_finite() && span.is_finite() && span > 0.0) {
        return (x0, x1);
    }
    let (a, b) = (a.min(b).max(x0), a.max(b).min(x1));
    if b - a < span * MIN_FRACTION * 0.5 {
        return (x0, x1);
    }
    (a, b)
}

/// An x axis label: `default` unzoomed (the graph's own text, unchanged), and zoomed a number
/// with the digits the visible span needs, so the two ends of a deep zoom never read the same.
pub(crate) fn x_label_text(
    value: f64,
    visible: (f64, f64),
    domain: (f64, f64),
    default: impl Fn(f64) -> String,
) -> String {
    if visible == domain {
        return default(value);
    }
    let span = (visible.1 - visible.0).abs();
    let digits = if span > 0.0 && span.is_finite() {
        (-(span / 10.0).log10()).ceil().clamp(0.0, 6.0) as usize
    } else {
        0
    };
    let text = format!("{value:.digits$}");
    // No "-0": a value that rounds to zero is zero.
    if text
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        text.trim_start_matches('-').to_string()
    } else {
        text
    }
}

/// The SVG transform that shows `low..high` (fractions of the plot width) across the whole plot.
/// Lines drawn with `vector-effect: non-scaling-stroke` keep their width.
pub(crate) fn stretch((low, high): (f64, f64), plot: PlotBox) -> String {
    let scale = 1.0 / (high - low).max(1e-12);
    let shift = plot.left - scale * (plot.left + low * plot.width);
    format!("matrix({scale} 0 0 1 {shift} 0)")
}

/// A graph's zoomed view: `None` is its default range. Made with `use_zoom_view` in the graph
/// and handed to its `GraphZoom` layer, which sets it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ZoomView {
    range: Signal<Option<(f64, f64)>>,
    id: usize,
}

pub(crate) fn use_zoom_view() -> ZoomView {
    let range = use_signal(|| None);
    let id = use_hook(|| NEXT_ZOOM.fetch_add(1, Ordering::Relaxed));
    ZoomView { range, id }
}

impl ZoomView {
    /// The x range to draw, given the graph's default one.
    pub(crate) fn visible(&self, domain: (f64, f64)) -> (f64, f64) {
        visible_range(*self.range.read(), domain)
    }

    /// The visible part of the plot width (0..1): for a graph that stretches its drawing.
    pub(crate) fn fractions(&self) -> (f64, f64) {
        self.visible((0.0, 1.0))
    }

    /// The SVG transform that stretches a plot's drawing to its visible part (`stretch`).
    pub(crate) fn stretch(&self, plot: PlotBox) -> String {
        stretch(self.fractions(), plot)
    }

    /// The clip path id that keeps the drawn lines inside the plot box while zoomed.
    pub(crate) fn clip_id(&self) -> String {
        format!("gs26-zoom-clip-{}", self.id)
    }

    pub(crate) fn clip_url(&self) -> String {
        format!("url(#{})", self.clip_id())
    }

    /// The clip path itself, in the graph's view box units. It cuts only at the plot's left and
    /// right edges: lines and marks keep drawing a little above and below the plot, as unzoomed.
    pub(crate) fn clip(&self, plot: PlotBox) -> Element {
        let top = plot.top - plot.height;
        let height = plot.height * 3.0;
        rsx! {
            defs {
                clipPath { id: "{self.clip_id()}",
                    rect { x: "{plot.left}", y: "{top}", width: "{plot.width}", height: "{height}" }
                }
            }
        }
    }
}

/// The zoom layer of one graph. Its parent is the graph's positioned container (the readout
/// host, or a time plot's drawing) holding the element marked `data-readout-plot`.
/// - `link`: graphs with the same link share one view (one time axis, same x units); empty for
///   a graph that zooms alone.
/// - `label`: the graph's name, for the button and the keyboard.
/// - `view` and `domain`: a graph drawn by Rust and its default x range. Without them the layer
///   zooms the time plot it sits in, through its time axis.
#[component]
pub(crate) fn GraphZoom(
    link: String,
    label: String,
    #[props(default)] view: Option<ZoomView>,
    #[props(default)] domain: Option<(f64, f64)>,
) -> Element {
    let id = use_hook(|| format!("gs26-zoom-{}", NEXT_ZOOM.fetch_add(1, Ordering::Relaxed)));
    let dispose = id.clone();
    use_drop(move || {
        super::js_eval(&format!("window.gs26DisposeGraphZoom?.('{dispose}');"));
    });
    let mount = id.clone();
    let mode = if view.is_some() { "graph" } else { "time" };
    let domain_text = domain.map(|(a, b)| format!("{a} {b}")).unwrap_or_default();
    rsx! {
        div { id: "{id}", class: "gs26-zoom", "data-zoom-link": "{link}", "data-zoom-mode": "{mode}",
            "data-zoom-domain": "{domain_text}", "data-zoom-label": "{label}",
            onmounted: move |_| {
                let mount = mount.clone();
                spawn(async move {
                    let mut bridge = document::eval(&format!("{SCRIPT}\n{}", bridge_script(&mount)));
                    while let Ok(next) = bridge.recv::<Option<(f64, f64)>>().await {
                        if let Some(mut view) = view {
                            view.range.set(next);
                        }
                    }
                });
            },
            button { class: "gs-btn gs-btn--ghost gs26-zoom-reset", r#type: "button", "data-zoom-reset": "", hidden: true,
                aria_label: "Reset zoom on {label}", "Reset zoom" }
            // The graph's description (aria-describedby, set by the script). Hidden: screen
            // readers still read a hidden element named by aria-describedby, and it takes no
            // space, so it can never wrap into a wall of text or scroll sideways.
            span { id: "{id}-help", class: "gs26-zoom-help", "data-zoom-help": "", hidden: true,
                "Pinch, or Ctrl or Command and scroll, to zoom; drag to pan. Plus and minus zoom, arrows pan, 0 resets."
            }
        }
    }
}

/// The page side of the bridge: the script hands each new view to Rust.
fn bridge_script(id: &str) -> String {
    format!(
        r#"window.gs26MountGraphZoom('{id}', view => {{
  try {{ dioxus.send(view ? [view[0], view[1]] : null); }} catch (e) {{}}
}});
await new Promise(() => {{}});"#
    )
}

#[cfg(test)]
#[path = "graph_zoom_tests.rs"]
mod tests;

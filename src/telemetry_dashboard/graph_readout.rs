//! The readout of every graph: hovering (mouse) or tapping (touch) a graph
//! shows the nearest sample's x value and each series' value at it. One
//! component for all graphs, drawn in the time cursor's marker area
//! (`time_axis::cursor_line`) or in a graph's own plot box.
//!
//! The browser script (`assets/browser/graph_readout.js`) follows the pointer
//! and places the pop-up; it asks this module for the sample under the
//! pointer, so the values are the graph's own samples, never interpolated.
//! Display only: nothing here sends a command or changes station state.
use dioxus::prelude::*;
use serde::Serialize;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_READOUT: AtomicUsize = AtomicUsize::new(1);

/// A series' row is shown only when its nearest sample is this close (in
/// plot widths) to the snapped one: a series without data there is left out
/// instead of showing a sample from far away.
const ROW_SNAP_FRACTION: f64 = 0.04;

/// The part of an SVG graph (in its own view box units) the samples' plot
/// fractions refer to. `plot_rect` marks it for the browser script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlotBox {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl PlotBox {
    pub(crate) fn new(left: f64, top: f64, width: f64, height: f64) -> Self {
        Self {
            left,
            top,
            width: width.max(1e-9),
            height: height.max(1e-9),
        }
    }

    /// The plot fractions of a point in view box units.
    pub(crate) fn fraction(&self, x: f64, y: f64) -> (f64, f64) {
        ((x - self.left) / self.width, (y - self.top) / self.height)
    }
}

/// How a graph's x values read.
#[derive(Clone, Debug)]
pub(crate) enum XFormat {
    /// Seconds (simulation time, time since ignition, time before the window end).
    Seconds,
    /// Milliseconds, read as a duration.
    Milliseconds,
    /// Unix time in milliseconds, read as a UTC clock time.
    UtcMs,
    /// Another quantity with its unit ("m", "ft", "V").
    Unit(String),
    /// Unix time in milliseconds, read with the graph's own clock formatter (the same one its
    /// axis uses), so the readout and the axis share one time base.
    Clock(fn(i64) -> String),
}

// A graph keeps one clock formatter for its life, so two clock formats are the same format;
// function addresses are not compared (they are not unique across codegen units).
impl PartialEq for XFormat {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unit(a), Self::Unit(b)) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

impl XFormat {
    /// The format for an axis unit: seconds and milliseconds read as times.
    pub(crate) fn from_unit(unit: &str) -> Self {
        match unit.trim() {
            "s" => Self::Seconds,
            "ms" => Self::Milliseconds,
            other => Self::Unit(other.to_string()),
        }
    }

    pub(crate) fn text(&self, x: f64) -> String {
        match self {
            Self::Seconds => duration_text(x),
            Self::Milliseconds => duration_text(x / 1000.0),
            Self::UtcMs => utc_text(x),
            Self::Unit(unit) => with_unit(&number_text(x), unit),
            Self::Clock(format) if x.is_finite() => format(x.round() as i64),
            Self::Clock(_) => "no time".to_string(),
        }
    }
}

/// One sample: its place in the plot box (0..1 from the left and from the
/// top) and its values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ReadoutPoint {
    pub fx: f64,
    pub fy: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReadoutSeries {
    pub label: String,
    pub unit: String,
    pub color: String,
    pub points: Vec<ReadoutPoint>,
}

impl ReadoutSeries {
    pub(crate) fn new(label: impl Into<String>, unit: &str, color: &str) -> Self {
        Self {
            label: label.into(),
            unit: unit.to_string(),
            color: color.to_string(),
            points: Vec::new(),
        }
    }

    /// Samples in data units on linear axes: `x0..x1` across the plot box,
    /// `y0..y1` from its bottom to its top.
    pub(crate) fn with_linear(
        mut self,
        points: impl IntoIterator<Item = (f64, f64)>,
        (x0, x1, y0, y1): (f64, f64, f64, f64),
    ) -> Self {
        let x_span = if x1 == x0 { 1.0 } else { x1 - x0 };
        let y_span = if y1 == y0 { 1.0 } else { y1 - y0 };
        self.points
            .extend(points.into_iter().map(|(x, y)| ReadoutPoint {
                fx: (x - x0) / x_span,
                fy: 1.0 - (y - y0) / y_span,
                x,
                y,
            }));
        self
    }
}

/// A graph's samples, held while the graph is shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StaticReadout {
    pub x_label: String,
    pub x_format: XFormat,
    pub series: Vec<ReadoutSeries>,
}

/// One series' value in the pop-up.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct ReadoutRow {
    pub label: String,
    pub value: String,
    pub color: String,
    pub fx: f64,
    pub fy: f64,
    /// The sample's own x when it differs from the snapped one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// What the pop-up shows: the snapped x and the rows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct ReadoutHit {
    pub x_label: String,
    pub x: String,
    pub fx: f64,
    pub rows: Vec<ReadoutRow>,
}

/// The index of the sample nearest to `fx` (plot fraction) among the samples
/// inside the plot, by horizontal distance; on a tie the earlier sample.
pub(crate) fn nearest_sample(points: &[ReadoutPoint], fx: f64) -> Option<usize> {
    let inside = |p: &ReadoutPoint| {
        p.fx.is_finite()
            && p.fy.is_finite()
            && p.y.is_finite()
            && (-1e-6..=1.0 + 1e-6).contains(&p.fx)
    };
    let mut best: Option<(usize, f64)> = None;
    for (index, point) in points.iter().enumerate() {
        if !inside(point) {
            continue;
        }
        let distance = (point.fx - fx).abs();
        if best.is_none_or(|(_, d)| distance < d) {
            best = Some((index, distance));
        }
    }
    best.map(|(index, _)| index)
}

impl StaticReadout {
    /// The readout at plot fraction `fx`: the sample nearest to it across all
    /// series, and every series' nearest sample close to that one.
    pub(crate) fn hit(&self, fx: f64) -> Option<ReadoutHit> {
        if !fx.is_finite() {
            return None;
        }
        let nearest: Vec<Option<&ReadoutPoint>> = self
            .series
            .iter()
            .map(|s| nearest_sample(&s.points, fx).map(|i| &s.points[i]))
            .collect();
        let snapped = nearest.iter().flatten().copied().min_by(|a, b| {
            (a.fx - fx)
                .abs()
                .partial_cmp(&(b.fx - fx).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        let x_text = self.x_format.text(snapped.x);
        let rows = self
            .series
            .iter()
            .zip(nearest)
            .filter_map(|(series, point)| {
                let point = point?;
                if (point.fx - snapped.fx).abs() > ROW_SNAP_FRACTION {
                    return None;
                }
                let at = self.x_format.text(point.x);
                Some(ReadoutRow {
                    label: series.label.clone(),
                    value: with_unit(&number_text(point.y), &series.unit),
                    color: series.color.clone(),
                    fx: point.fx,
                    fy: point.fy.clamp(0.0, 1.0),
                    at: (at != x_text).then_some(at),
                })
            })
            .collect();
        Some(ReadoutHit {
            x_label: self.x_label.clone(),
            x: x_text,
            fx: snapped.fx,
            rows,
        })
    }
}

/// Where a graph's readout values come from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReadoutSource {
    /// Samples the graph was drawn from.
    Static(Rc<StaticReadout>),
    /// The live data charts' sample cache, read when asked.
    Live(Rc<crate::telemetry_dashboard::data::data_chart::LiveReadout>),
}

impl ReadoutSource {
    pub(crate) fn of(readout: StaticReadout) -> Self {
        Self::Static(Rc::new(readout))
    }

    pub(crate) fn hit(&self, fx: f64) -> Option<ReadoutHit> {
        match self {
            Self::Static(readout) => readout.hit(fx),
            Self::Live(live) => live.hit(fx),
        }
    }

    /// The readout of a graph whose drawing is stretched to show only `low..high` of its plot
    /// width (a zoomed graph, graph_zoom.rs): the samples' places follow the stretch.
    pub(crate) fn within(&self, (low, high): (f64, f64)) -> Self {
        match self {
            Self::Static(readout) if low > 0.0 || high < 1.0 => {
                let width = (high - low).max(1e-12);
                let mut readout = (**readout).clone();
                for point in readout.series.iter_mut().flat_map(|s| s.points.iter_mut()) {
                    point.fx = (point.fx - low) / width;
                }
                Self::Static(Rc::new(readout))
            }
            other => other.clone(),
        }
    }

    fn is_live(&self) -> bool {
        matches!(self, Self::Live(_))
    }
}

/// A value with the digits it was measured with: up to six significant
/// digits, no trailing zeros, a real minus sign, never "-0".
pub(crate) fn number_text(value: f64) -> String {
    if !value.is_finite() {
        return "no value".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = (5 - magnitude).clamp(0, 9) as usize;
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if text == "-0" {
        return "0".to_string();
    }
    text.replace('-', "−")
}

fn with_unit(value: &str, unit: &str) -> String {
    let unit = unit.trim();
    if unit.is_empty() {
        value.to_string()
    } else if unit == "%" || unit == "°" {
        format!("{value}{unit}")
    } else {
        format!("{value} {unit}")
    }
}

/// A time in seconds as the app reads durations: "240 ms", "3.25 s",
/// "−4 min 30.72 s"; to the millisecond.
pub(crate) fn duration_text(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "no time".to_string();
    }
    let total_ms = (seconds * 1000.0).round();
    if total_ms == 0.0 {
        return "0 s".to_string();
    }
    let sign = if total_ms < 0.0 { "−" } else { "" };
    let ms = total_ms.abs();
    let trim = |text: String| {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            text
        }
    };
    if ms < 1000.0 {
        format!("{sign}{ms:.0} ms")
    } else if ms < 60_000.0 {
        format!("{sign}{} s", trim(format!("{:.3}", ms / 1000.0)))
    } else {
        let minutes = (ms / 60_000.0).floor();
        let rest = (ms - minutes * 60_000.0) / 1000.0;
        if rest == 0.0 {
            format!("{sign}{minutes:.0} min")
        } else {
            format!("{sign}{minutes:.0} min {} s", trim(format!("{rest:.3}")))
        }
    }
}

fn utc_text(unix_ms: f64) -> String {
    if !unix_ms.is_finite() {
        return "no time".to_string();
    }
    let nanos = (unix_ms.round() as i128).saturating_mul(1_000_000);
    time::OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map(|t| {
            format!(
                "{:02}:{:02}:{:02}.{:03} UTC",
                t.hour(),
                t.minute(),
                t.second(),
                t.millisecond()
            )
        })
        .unwrap_or_else(|_| number_text(unix_ms))
}

/// The plot box of an SVG graph, invisible; the browser script measures it.
pub(crate) fn plot_rect(plot: PlotBox) -> Element {
    rsx! {
        rect { "data-readout-plot": "", x: "{plot.left}", y: "{plot.top}", width: "{plot.width}", height: "{plot.height}",
            style: "fill:none;stroke:none;pointer-events:none;" }
    }
}

const SCRIPT: &str = include_str!("../../assets/browser/graph_readout.js");

/// The readout layer of one graph. Its parent is the graph's positioned
/// container (`.gs26-readout-host`, or a time plot's drawing) and holds the
/// element marked `data-readout-plot`.
#[component]
pub(crate) fn GraphReadout(source: ReadoutSource) -> Element {
    let id = use_hook(|| {
        format!(
            "gs26-readout-{}",
            NEXT_READOUT.fetch_add(1, Ordering::Relaxed)
        )
    });
    // The bridge reads the newest samples; a re-render only swaps them.
    let current = use_hook(|| Rc::new(RefCell::new(source.clone())));
    *current.borrow_mut() = source.clone();
    let dispose = id.clone();
    use_drop(move || {
        super::js_eval(&format!("window.gs26DisposeGraphReadout?.('{dispose}');"));
    });
    let mount = id.clone();
    let live = source.is_live();
    rsx! {
        div { id: "{id}", class: "gs26-readout", aria_hidden: "true", "data-readout-live": live.then_some("true"),
            onmounted: move |_| {
                let current = current.clone();
                let mount = mount.clone();
                spawn(async move {
                    let mut bridge = document::eval(&format!("{SCRIPT}\n{}", bridge_script(&mount)));
                    while let Ok((seq, fx)) = bridge.recv::<(u64, f64)>().await {
                        let hit = current.borrow().hit(fx);
                        let _ = bridge.send(serde_json::json!({ "seq": seq, "hit": hit }));
                    }
                });
            },
            div { class: "gs26-readout-line", "data-readout-line": "", hidden: true }
            div { "data-readout-dots": "" }
            div { class: "gs26-readout-pop", "data-readout-pop": "", hidden: true }
        }
    }
}

/// The page side of the bridge: the script asks with a sequence number and a
/// plot fraction; the answer carries the same number.
fn bridge_script(id: &str) -> String {
    format!(
        r#"(async () => {{
  const waiting = new Map();
  let seq = 0;
  window.gs26MountGraphReadout('{id}', fx => new Promise(resolve => {{
    seq += 1; waiting.set(seq, resolve);
    try {{ dioxus.send([seq, fx]); }} catch (e) {{ waiting.delete(seq); resolve(null); }}
  }}));
  while (document.getElementById('{id}')) {{
    let answer;
    try {{ answer = await dioxus.recv(); }} catch (e) {{ break; }}
    const done = waiting.get(answer && answer.seq);
    if (done) {{ waiting.delete(answer.seq); done(answer.hit || null); }}
  }}
}})();"#
    )
}

#[cfg(test)]
#[path = "graph_readout_tests.rs"]
mod tests;

//! The spectrum plot used by every FFT chart of the analysis: linear, dB or
//! log values against a linear or log frequency axis, zoom and pan with
//! reset (graph_zoom.rs), the hover readout (graph_readout.rs), numbered
//! peaks, harmonic markers and flat reference lines. Display only.
use super::ThemeConfig;
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutPoint, ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    number_text, plot_rect,
};
use crate::telemetry_dashboard::graph_zoom::{GraphZoom, use_zoom_view};
use crate::telemetry_dashboard::list_keys;
use dioxus::prelude::*;

/// How values are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum YScale {
    /// Linear from 0 (or the lowest value when that is negative).
    Linear,
    /// Decibels: 20·log10 of an amplitude, 10·log10 of a power (`power`).
    Db { power: bool },
}

/// How deep a dB axis goes below its highest value.
pub(crate) const DB_RANGE: f64 = 120.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlotLine {
    pub label: String,
    pub color: String,
    pub dashed: bool,
    pub points: Vec<[f64; 2]>,
}

/// A flat line across the plot (a noise floor), in the plot's value unit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LevelLine {
    pub label: String,
    pub color: String,
    pub value: f64,
}

/// A numbered peak mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PeakMark {
    pub number: usize,
    pub freq_hz: f64,
    pub value: f64,
}

/// A value as drawn: dB or as given; `None` when it cannot be drawn.
pub(crate) fn y_value(v: f64, scale: YScale) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    match scale {
        YScale::Linear => Some(v),
        YScale::Db { power } if v > 0.0 => Some(if power { 10.0 } else { 20.0 } * v.log10()),
        YScale::Db { .. } => None,
    }
}

/// A frequency on the x axis: itself, or its log10 (positive only).
pub(crate) fn x_value(f: f64, log: bool) -> Option<f64> {
    if !f.is_finite() {
        return None;
    }
    if log {
        (f > 0.0).then(|| f.log10())
    } else {
        Some(f)
    }
}

/// The frequency span of the lines in axis units: 0 Hz to the highest (or,
/// log, the lowest positive to the highest), narrowed to `focus` (Hz) when set.
pub(crate) fn x_domain(lines: &[PlotLine], log: bool, focus: Option<(f64, f64)>) -> (f64, f64) {
    let freqs = lines.iter().flat_map(|l| l.points.iter().map(|p| p[0]));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for f in freqs.filter(|f| f.is_finite() && (!log || *f > 0.0)) {
        lo = lo.min(f);
        hi = hi.max(f);
    }
    if !log {
        lo = lo.min(0.0);
    }
    if let Some((a, b)) = focus {
        lo = lo.max(a.min(b));
        hi = hi.min(a.max(b));
    }
    match (x_value(lo, log), x_value(hi, log)) {
        (Some(a), Some(b)) if b > a => (a, b),
        (Some(a), _) => (a, a + 1.0),
        _ => (0.0, 1.0),
    }
}

/// The value span over the visible frequencies: dB from the highest down at
/// most `DB_RANGE`, linear from 0 (or below when negative), padded 5 %.
pub(crate) fn y_domain(
    lines: &[PlotLine],
    levels: &[LevelLine],
    scale: YScale,
    log: bool,
    (x0, x1): (f64, f64),
) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut take = |v: f64| {
        lo = lo.min(v);
        hi = hi.max(v);
    };
    for l in lines {
        for p in &l.points {
            let Some(x) = x_value(p[0], log) else {
                continue;
            };
            if x < x0 || x > x1 {
                continue;
            }
            if let Some(y) = y_value(p[1], scale) {
                take(y);
            }
        }
    }
    for level in levels {
        if let Some(y) = y_value(level.value, scale) {
            take(y);
        }
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return (0.0, 1.0);
    }
    match scale {
        YScale::Linear => {
            let lo = lo.min(0.0);
            let span = (hi - lo).max(1e-12);
            (
                lo - if lo < 0.0 { 0.05 * span } else { 0.0 },
                hi + 0.05 * span,
            )
        }
        YScale::Db { .. } => {
            let hi = (hi / 10.0).ceil() * 10.0;
            let lo = ((lo / 10.0).floor() * 10.0)
                .max(hi - DB_RANGE)
                .min(hi - 10.0);
            (lo, hi)
        }
    }
}

/// Each line's SVG points over the visible span (one point either side kept,
/// so the line reaches the edge).
pub(crate) fn line_points(
    line: &PlotLine,
    scale: YScale,
    log: bool,
    (x0, x1, y0, y1): (f64, f64, f64, f64),
    (w, h): (f64, f64),
) -> String {
    let xs = (x1 - x0).max(1e-12);
    let ys = (y1 - y0).max(1e-12);
    let pts: Vec<(f64, f64)> = line
        .points
        .iter()
        .filter_map(|p| Some((x_value(p[0], log)?, y_value(p[1], scale)?)))
        .collect();
    let first = pts.iter().position(|p| p.0 >= x0).unwrap_or(pts.len());
    let last = pts.iter().rposition(|p| p.0 <= x1).map_or(0, |i| i + 1);
    let from = first.saturating_sub(1);
    let to = (last + 1).min(pts.len());
    if from >= to {
        return String::new();
    }
    pts[from..to]
        .iter()
        .map(|(x, y)| {
            let y = y.clamp(y0 - ys, y1 + ys);
            format!("{:.1},{:.1}", (x - x0) / xs * w, h - (y - y0) / ys * h)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Frequency axis text: Hz with the digits the span needs.
pub(crate) fn freq_text(f: f64, span: f64) -> String {
    let digits = if span < 2.0 {
        3
    } else if span < 20.0 {
        2
    } else if span < 200.0 {
        1
    } else {
        0
    };
    format!("{f:.digits$} Hz")
}

/// Value axis text in the plot's unit.
pub(crate) fn value_text(y: f64, scale: YScale, unit: &str) -> String {
    match scale {
        YScale::Db { .. } => format!("{y:.0} dB"),
        YScale::Linear if unit.is_empty() => number_text(y),
        YScale::Linear => format!("{} {unit}", number_text(y)),
    }
}

/// What a dB axis is relative to.
pub(crate) fn db_reference(unit: &str, scale: YScale) -> String {
    match scale {
        YScale::Db { .. } if unit.is_empty() => "dB".into(),
        YScale::Db { .. } => format!("dB re 1 {unit}"),
        YScale::Linear => unit.to_owned(),
    }
}

#[derive(Props, Clone, PartialEq)]
pub(crate) struct SpectrumPlotProps {
    /// `data-fft-chart` value (tests and the browser check find it by this).
    pub id: String,
    pub title: String,
    /// The value unit (kg, kg²/Hz, kg/kg, °, empty for coherence).
    pub unit: String,
    pub lines: Vec<PlotLine>,
    #[props(default)]
    pub levels: Vec<LevelLine>,
    #[props(default)]
    pub peaks: Vec<PeakMark>,
    /// Harmonic marker frequencies, Hz (the first is the fundamental).
    #[props(default)]
    pub harmonics: Vec<f64>,
    pub scale: YScale,
    #[props(default)]
    pub log_freq: bool,
    /// A frequency span (Hz) to show instead of the whole spectrum.
    #[props(default)]
    pub focus: Option<(f64, f64)>,
    pub theme: ThemeConfig,
}

#[component]
pub(crate) fn SpectrumPlot(props: SpectrumPlotProps) -> Element {
    let SpectrumPlotProps {
        id,
        title,
        unit,
        lines,
        levels,
        peaks,
        harmonics,
        scale,
        log_freq,
        focus,
        theme,
    } = props;
    let (w, h) = (600.0, 220.0);
    let (d0, d1) = x_domain(&lines, log_freq, focus);
    let zoom = use_zoom_view();
    let (x0, x1) = zoom.visible((d0, d1));
    let (y0, y1) = y_domain(&lines, &levels, scale, log_freq, (x0, x1));
    let bounds = (x0, x1, y0, y1);
    let paths: Vec<String> = lines
        .iter()
        .map(|l| line_points(l, scale, log_freq, bounds, (w, h)))
        .collect();
    if paths.iter().all(|p| p.is_empty()) {
        return rsx! {
            p { role: "status", class: "gs-empty", style: "margin:0;", "data-fft-chart-empty": "{id}", "No spectrum to draw." }
        };
    }
    let freq_of = |x: f64| if log_freq { 10f64.powf(x) } else { x };
    let to_x = |f: f64| x_value(f, log_freq).map(|x| (x - x0) / (x1 - x0).max(1e-12) * w);
    let to_y =
        |v: f64| y_value(v, scale).map(|y| h - (y.clamp(y0, y1) - y0) / (y1 - y0).max(1e-12) * h);
    let inside = |x: f64| (-0.5..=w + 0.5).contains(&x);
    let marks: Vec<(usize, f64, f64)> = peaks
        .iter()
        .filter_map(|p| Some((p.number, to_x(p.freq_hz)?, to_y(p.value)?)))
        .filter(|m| inside(m.1))
        .collect();
    let harmonic_marks: Vec<(usize, f64)> = harmonics
        .iter()
        .enumerate()
        .filter_map(|(i, f)| Some((i + 1, to_x(*f)?)))
        .filter(|m| inside(m.1))
        .collect();
    let level_marks: Vec<(String, String, f64)> = levels
        .iter()
        .filter_map(|l| Some((l.label.clone(), l.color.clone(), to_y(l.value)?)))
        .collect();
    let span_hz = freq_of(x1) - freq_of(x0);
    let ticks: Vec<(f64, String)> = (0..=4)
        .map(|i| {
            let x = x0 + (x1 - x0) * i as f64 / 4.0;
            (i as f64 / 4.0 * w, freq_text(freq_of(x), span_hz))
        })
        .collect();
    let y_mid = (y0 + y1) / 2.0;
    let axis = db_reference(&unit, scale);
    let readout = ReadoutSource::of(StaticReadout {
        x_label: "Frequency".into(),
        x_format: XFormat::Unit("Hz".into()),
        series: lines
            .iter()
            .map(|l| {
                let mut s = ReadoutSeries::new(l.label.clone(), &unit, &l.color);
                let xs = (x1 - x0).max(1e-12);
                let ys = (y1 - y0).max(1e-12);
                s.points = l
                    .points
                    .iter()
                    .filter_map(|p| {
                        let x = x_value(p[0], log_freq)?;
                        let y = y_value(p[1], scale)?;
                        Some(ReadoutPoint {
                            fx: (x - x0) / xs,
                            fy: 1.0 - (y - y0) / ys,
                            x: p[0],
                            y: p[1],
                        })
                    })
                    .collect();
                s
            })
            .collect(),
    });
    let legend: Vec<(String, String)> = lines
        .iter()
        .filter(|l| !l.points.is_empty())
        .map(|l| (l.label.clone(), swatch(&l.color, l.dashed)))
        .chain(
            levels
                .iter()
                .map(|l| (l.label.clone(), swatch(&l.color, true))),
        )
        .collect();
    let log_text = if log_freq { ", log frequency" } else { "" };
    let aria = format!(
        "{title}: {} to {}{log_text}, {} peaks marked",
        freq_text(freq_of(x0), span_hz),
        freq_text(freq_of(x1), span_hz),
        marks.len()
    );
    let link = format!("fft:{id}");
    rsx! {
        figure { "data-fft-chart": "{id}", style: "margin:0;display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-1);min-width:0;",
            figcaption { strong { "{title} ({axis})" } }
            div { class: "gs26-readout-host",
                svg { view_box: "-64 -8 {w + 72.0} {h + 34.0}", width: "100%", role: "img", "aria-label": "{aria}",
                    style: "display:block;width:100%;min-width:0;background:{theme.panel_background};",
                    {plot_rect(PlotBox::new(0.0, 0.0, w, h))}
                    {zoom.clip(PlotBox::new(0.0, 0.0, w, h))}
                    line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                    line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                    line { x1: "0", y1: "{h / 2.0}", x2: "{w}", y2: "{h / 2.0}", stroke: "{theme.text_muted}", stroke_width: "0.5", stroke_dasharray: "2 4" }
                    for (mark_key, (n, x)) in list_keys::keyed(harmonic_marks.iter().copied(), |m| m.0.to_string()) {
                        g { key: "{mark_key}", "data-fft-harmonic": "{n}",
                            line { x1: "{x:.1}", y1: "0", x2: "{x:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", stroke_dasharray: "4 3" }
                            text { x: "{x + 3.0:.1}", y: "12", fill: "{theme.text_muted}", font_size: "11", "{n}×" }
                        }
                    }
                    for (level_key, (label, color, y)) in list_keys::keyed(level_marks.iter().cloned(), |m| m.0.clone()) {
                        line { key: "{level_key}", "data-fft-level": "{label}", x1: "0", y1: "{y:.1}", x2: "{w}", y2: "{y:.1}", stroke: "{color}", stroke_width: "1.5", stroke_dasharray: "2 3" }
                    }
                    g { clip_path: "{zoom.clip_url()}",
                        for (line_key, (l, points)) in list_keys::keyed(lines.iter().zip(paths.iter()), |(l, _)| l.label.clone()) {
                            polyline { key: "{line_key}", points: "{points}", fill: "none", stroke: "{l.color}", stroke_width: "1.5",
                                stroke_dasharray: if l.dashed { "6 4" } else { "none" } }
                        }
                    }
                    for (peak_key, (number, x, y)) in list_keys::keyed(marks.iter().copied(), |m| m.0.to_string()) {
                        g { key: "{peak_key}", "data-spectrum-peak": "{number}",
                            circle { cx: "{x:.1}", cy: "{y:.1}", r: "4", fill: "none", stroke: "{theme.text_primary}", stroke_width: "1.5" }
                            text { x: "{x:.1}", y: "{(y - 8.0).max(10.0):.1}", fill: "{theme.text_primary}", font_size: "12", text_anchor: "middle", "{number}" }
                        }
                    }
                    for (tick_key, (i, (x, label))) in list_keys::keyed(ticks.iter().enumerate(), |(i, _)| i.to_string()) {
                        if i % 2 == 0 {
                            text { key: "{tick_key}", x: "{x:.1}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11",
                                text_anchor: if i == 0 { "start" } else if i == 4 { "end" } else { "middle" }, "{label}" }
                        }
                    }
                    text { x: "-6", y: "10", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{value_text(y1, scale, &unit)}" }
                    text { x: "-6", y: "{h / 2.0 + 4.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{value_text(y_mid, scale, &unit)}" }
                    text { x: "-6", y: "{h}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{value_text(y0, scale, &unit)}" }
                }
                GraphReadout { source: readout }
                GraphZoom { link, label: title.clone(), view: zoom, domain: (d0, d1) }
            }
            div { style: "text-align:center;", if log_freq { "Frequency (Hz, log scale)" } else { "Frequency (Hz)" } }
            ul { style: "display:flex;flex-wrap:wrap;gap:var(--gs-space-1) var(--gs-space-3);margin:0;padding:0;list-style:none;font-size:var(--gs-text-sm);",
                for (legend_key, (label, style)) in list_keys::keyed(legend.iter(), |(label, _)| label.to_string()) {
                    li { key: "{legend_key}", span { style: "{style}" } "{label}" }
                }
                if !marks.is_empty() {
                    li { "numbered: peaks in the table" }
                }
                if !harmonic_marks.is_empty() {
                    li { "dashed verticals: harmonics" }
                }
            }
        }
    }
}

fn swatch(color: &str, dashed: bool) -> String {
    let dash = if dashed { "dashed" } else { "solid" };
    format!(
        "display:inline-block;width:18px;border-top:3px {dash} {color};margin-right:4px;vertical-align:middle;"
    )
}

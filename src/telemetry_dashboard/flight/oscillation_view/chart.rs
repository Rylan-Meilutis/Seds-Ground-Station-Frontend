//! The spectrum chart: amplitude on a log scale against frequency, the
//! filtered spectrum dashed, and the station's peaks numbered.
use super::{ChannelResult, ThemeConfig};
use dioxus::prelude::*;

/// The chart's frequency span and log10 amplitude span, and each line's SVG
/// points. The 0 Hz bin and non-positive amplitudes are left out; the
/// amplitude axis spans at most five decades below the highest value.
pub(crate) fn spectrum_geometry(
    lines: &[&[[f64; 2]]],
    w: f64,
    h: f64,
) -> ((f64, f64, f64), Vec<String>) {
    let usable = |p: &[f64; 2]| p[0] > 0.0 && p[1] > 0.0 && p[0].is_finite() && p[1].is_finite();
    let (mut f_max, mut hi, mut lo) = (0.0_f64, f64::MIN, f64::MAX);
    for p in lines.iter().flat_map(|l| l.iter()).filter(|p| usable(p)) {
        f_max = f_max.max(p[0]);
        hi = hi.max(p[1].log10());
        lo = lo.min(p[1].log10());
    }
    if hi < lo {
        return (
            (1.0, 0.0, -1.0),
            lines.iter().map(|_| String::new()).collect(),
        );
    }
    let hi = hi.ceil();
    let lo = lo.floor().max(hi - 5.0).min(hi - 1.0);
    let f_max = f_max.max(1e-9);
    let paths = lines
        .iter()
        .map(|l| {
            l.iter()
                .filter(|p| usable(p))
                .map(|p| {
                    let y = (p[1].log10().max(lo) - lo) / (hi - lo);
                    format!("{:.1},{:.1}", p[0] / f_max * w, h - y * h)
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    ((f_max, lo, hi), paths)
}

/// A power of ten as plain text: 100, 1, 0.01.
pub(crate) fn decade_text(exponent: f64) -> String {
    let e = exponent.round() as i32;
    if e >= 0 {
        format!("{}", 10f64.powi(e))
    } else {
        format!("{:.*}", (-e) as usize, 10f64.powi(e))
    }
}

#[component]
pub(crate) fn SpectrumChart(channel: ChannelResult, theme: ThemeConfig) -> Element {
    let (w, h) = (600.0, 200.0);
    let filtered = !channel.spectrum_filtered.is_empty();
    let ((f_max, lo, hi), paths) =
        spectrum_geometry(&[&channel.spectrum, &channel.spectrum_filtered], w, h);
    if paths.first().is_none_or(|p| p.is_empty()) {
        return rsx! {};
    }
    let marks: Vec<(usize, f64, f64)> = channel
        .peaks
        .iter()
        .enumerate()
        .filter(|(_, p)| p.freq_hz > 0.0 && p.amplitude > 0.0)
        .map(|(i, p)| {
            let y = (p.amplitude.log10().clamp(lo, hi) - lo) / (hi - lo);
            (i + 1, p.freq_hz / f_max * w, h - y * h)
        })
        .collect();
    let unit = channel.unit.clone();
    let mid = ((lo + hi) / 2.0).round();
    let mid_y = h - (mid - lo) / (hi - lo) * h;
    rsx! {
        figure { "data-oscillation-spectrum": "{channel.key}", style: "margin:0;display:grid;grid-template-columns:minmax(0,1fr);gap:var(--gs-space-1);min-width:0;",
            figcaption { strong { "Amplitude ({unit}, log scale)" } }
            svg { view_box: "-64 -8 {w + 72.0} {h + 34.0}", width: "100%", role: "img",
                "aria-label": "{channel.label} spectrum, 0 to {f_max:.0} Hz, {marks.len()} peaks marked",
                style: "display:block;width:100%;min-width:0;background:{theme.panel_background};",
                line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                line { x1: "0", y1: "{mid_y:.1}", x2: "{w}", y2: "{mid_y:.1}", stroke: "{theme.text_muted}", stroke_width: "0.5", stroke_dasharray: "2 4" }
                polyline { points: "{paths[0]}", fill: "none", stroke: "{theme.info_accent}", stroke_width: "1.5" }
                if filtered {
                    polyline { points: "{paths[1]}", fill: "none", stroke: "{theme.warning_text}", stroke_width: "1.5", stroke_dasharray: "6 4" }
                }
                for (mark_key, (number, x, y)) in crate::telemetry_dashboard::list_keys::keyed(marks.iter().copied(), |m| m.0.to_string()) {
                    g { key: "{mark_key}", "data-spectrum-peak": "{number}",
                        circle { cx: "{x:.1}", cy: "{y:.1}", r: "4", fill: "none", stroke: "{theme.text_primary}", stroke_width: "1.5" }
                        text { x: "{x:.1}", y: "{(y - 8.0).max(10.0):.1}", fill: "{theme.text_primary}", font_size: "12", text_anchor: "middle", "{number}" }
                    }
                }
                text { x: "0", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", "0 Hz" }
                text { x: "{w}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{f_max:.0} Hz" }
                text { x: "-6", y: "10", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{decade_text(hi)}" }
                text { x: "-6", y: "{mid_y + 4.0:.1}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{decade_text(mid)}" }
                text { x: "-6", y: "{h}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{decade_text(lo)}" }
            }
            div { style: "text-align:center;", "Frequency (Hz)" }
            ul { style: "display:flex;flex-wrap:wrap;gap:var(--gs-space-1) var(--gs-space-3);margin:0;padding:0;list-style:none;font-size:var(--gs-text-sm);",
                li { span { style: "display:inline-block;width:18px;border-top:3px solid {theme.info_accent};margin-right:4px;vertical-align:middle;" } "spectrum" }
                if filtered {
                    li { span { style: "display:inline-block;width:18px;border-top:3px dashed {theme.warning_text};margin-right:4px;vertical-align:middle;" } "filtered" }
                }
                if !marks.is_empty() {
                    li { "numbered: peaks below" }
                }
            }
        }
    }
}

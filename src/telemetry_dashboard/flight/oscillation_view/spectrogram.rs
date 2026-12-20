//! The spectrogram heat map: the station's dB grid drawn as one small image
//! (a BMP made here, scaled up without smoothing), its axes, and a colour
//! legend. Display only.
use super::{Spectrogram, ThemeConfig};
use base64::Engine;
use dioxus::prelude::*;

/// How deep the colour scale goes below the highest value, dB.
pub(crate) const COLOUR_RANGE_DB: f64 = 100.0;

/// Colour stops (perceptually ordered, dark to light, readable on light and
/// dark themes): a viridis-like scale.
const STOPS: [(f64, [u8; 3]); 5] = [
    (0.0, [68, 1, 84]),
    (0.25, [59, 82, 139]),
    (0.5, [33, 145, 140]),
    (0.75, [94, 201, 98]),
    (1.0, [253, 231, 37]),
];

/// The colour of a fraction 0..1 of the scale.
pub(crate) fn colour(fraction: f64) -> [u8; 3] {
    let t = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    for pair in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if t <= b {
            let u = (t - a) / (b - a);
            let mix = |i: usize| (ca[i] as f64 + (cb[i] as f64 - ca[i] as f64) * u).round() as u8;
            return [mix(0), mix(1), mix(2)];
        }
    }
    STOPS[STOPS.len() - 1].1
}

/// The colour scale's span: the highest value down `COLOUR_RANGE_DB` (or the
/// lowest, when nearer).
pub(crate) fn colour_range(s: &Spectrogram) -> (f64, f64) {
    let hi = if s.db_max.is_finite() { s.db_max } else { 0.0 };
    let lo = if s.db_min.is_finite() {
        s.db_min
    } else {
        hi - COLOUR_RANGE_DB
    };
    (lo.max(hi - COLOUR_RANGE_DB).min(hi - 1.0), hi)
}

/// A 24-bit BMP of the grid: one pixel per time column and frequency row,
/// the lowest frequency at the bottom.
pub(crate) fn bmp(s: &Spectrogram) -> Option<Vec<u8>> {
    let width = s.db.len();
    let height = s.freqs_hz.len();
    if width == 0 || height == 0 || s.db.iter().any(|c| c.len() != height) {
        return None;
    }
    let (lo, hi) = colour_range(s);
    let row_bytes = (width * 3).div_ceil(4) * 4;
    let size = 54 + row_bytes * height;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    // Bottom-up rows: row 0 of the file is the lowest frequency.
    for row in 0..height {
        let start = out.len();
        for column in &s.db {
            let [r, g, b] = colour((column[row] as f64 - lo) / (hi - lo));
            out.extend_from_slice(&[b, g, r]);
        }
        out.resize(start + row_bytes, 0);
    }
    Some(out)
}

#[component]
pub(crate) fn SpectrogramChart(
    key_name: String,
    label: String,
    s: Spectrogram,
    theme: ThemeConfig,
) -> Element {
    let Some(image) = bmp(&s) else {
        return rsx! {};
    };
    let url = format!(
        "data:image/bmp;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(image)
    );
    let (lo, hi) = colour_range(&s);
    let t0 = s.times_s.first().copied().unwrap_or(0.0);
    let t1 = s.times_s.last().copied().unwrap_or(0.0);
    let f1 = s.freqs_hz.last().copied().unwrap_or(0.0);
    let gradient: Vec<String> = (0..=4)
        .map(|i| {
            let [r, g, b] = colour(i as f64 / 4.0);
            format!("rgb({r},{g},{b}) {}%", i * 25)
        })
        .collect();
    let gradient = gradient.join(",");
    let detail = format!(
        "{} windows of {:.2} s, {:.0} % overlap; resolution {:.2} Hz, ENBW {:.2} bins",
        s.window,
        s.segment_s,
        s.overlap * 100.0,
        s.resolution_hz,
        s.enbw_bins
    );
    rsx! {
        figure { "data-fft-spectrogram": "{key_name}", style: "margin:0;display:grid;grid-template-columns:auto minmax(0,1fr);gap:var(--gs-space-1);min-width:0;",
            figcaption { style: "grid-column:1 / -1;", strong { "{label}: spectrogram (dB)" } }
            div { style: "display:flex;flex-direction:column;justify-content:space-between;font-size:var(--gs-text-sm);color:{theme.text_muted};text-align:right;",
                span { "{f1:.0} Hz" }
                span { "0 Hz" }
            }
            img { src: "{url}", alt: "{label} spectrogram from {t0:.1} to {t1:.1} s, 0 to {f1:.0} Hz, colour from {lo:.0} to {hi:.0} dB",
                style: "display:block;width:100%;height:clamp(140px, 30vw, 240px);image-rendering:pixelated;border:1px solid {theme.border_soft};min-width:0;" }
            div {}
            div { style: "display:flex;justify-content:space-between;font-size:var(--gs-text-sm);color:{theme.text_muted};gap:8px;flex-wrap:wrap;",
                span { "{t0:.1} s" }
                span { "Time from ignition (s)" }
                span { "{t1:.1} s" }
            }
            div { style: "grid-column:1 / -1;display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:var(--gs-text-sm);", "data-fft-spectrogram-legend": "",
                span { "{lo:.0} dB" }
                span { aria_hidden: "true", style: "display:inline-block;width:min(240px, 50%);height:12px;background:linear-gradient(to right,{gradient});border:1px solid {theme.border_soft};" }
                span { "{hi:.0} dB" }
            }
            p { style: "grid-column:1 / -1;margin:0;color:{theme.text_muted};font-size:var(--gs-text-sm);overflow-wrap:anywhere;", "{detail}" }
        }
    }
}

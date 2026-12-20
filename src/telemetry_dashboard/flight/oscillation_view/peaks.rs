//! The peak table of one channel: the station's top peaks (frequency,
//! amplitude, height above the local median, Q, notched), with "Zoom" to
//! focus the spectrum on a peak and "Add notch" to put its suggested notch
//! into the manual filter. Display only; nothing is saved from here.
use super::{ChannelResult, Notch, PeakRow, ThemeConfig};
use crate::telemetry_dashboard::list_keys;
use dioxus::prelude::*;

/// Q as shown: "≥ 120" when the peak is no wider than the window's own
/// main lobe (only a lower bound is known).
pub(crate) fn q_text(p: &PeakRow) -> String {
    match p.q {
        Some(q) if p.q_lower_bound => format!("≥ {q:.0}"),
        Some(q) => format!("{q:.1}"),
        None => "–".into(),
    }
}

/// The frequency span to show around a peak: a few widths, at least ten
/// effective resolution steps and 1 Hz each side.
pub(crate) fn focus_around(p: &PeakRow, c: &ChannelResult) -> (f64, f64) {
    let width = p.width_hz.unwrap_or(0.0);
    let res = c.effective_resolution_hz.or(c.resolution_hz).unwrap_or(0.0);
    let half = (5.0 * width).max(10.0 * res).max(1.0);
    ((p.freq_hz - half).max(0.0), p.freq_hz + half)
}

#[component]
pub(crate) fn PeakTable(
    channel: ChannelResult,
    /// Notches already in the manual filter (an "Add notch" there reads "In the filter").
    manual_notches: Vec<Notch>,
    theme: ThemeConfig,
    on_focus: EventHandler<(f64, f64)>,
    on_add_notch: EventHandler<Notch>,
) -> Element {
    let unit = channel.unit.clone();
    let tolerance = channel
        .effective_resolution_hz
        .or(channel.resolution_hz)
        .unwrap_or(0.0)
        .max(0.01);
    let reasons: Vec<(usize, String)> = channel
        .peaks
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.reasons.iter().map(move |r| (i + 1, r.clone())))
        .collect();
    let cell = "padding:4px 6px;text-align:right;white-space:nowrap;";
    let head = "padding:4px 6px;text-align:right;font-weight:600;";
    rsx! {
        div { style: "overflow-x:auto;min-width:0;", "data-oscillation-peaks": "{channel.key}",
            table { style: "border-collapse:collapse;font-size:var(--gs-text-sm);font-variant-numeric:tabular-nums;",
                caption { style: "text-align:left;font-weight:600;padding-bottom:4px;", "Top peaks" }
                thead {
                    tr { style: "border-bottom:1px solid {theme.border_soft};",
                        th { scope: "col", style: "{head}", "#" }
                        th { scope: "col", style: "{head}", "Frequency" }
                        th { scope: "col", style: "{head}", "Amplitude" }
                        th { scope: "col", style: "{head}", "Above median" }
                        th { scope: "col", style: "{head}", "Q" }
                        th { scope: "col", style: "{head}text-align:left;", "Filter" }
                        th { scope: "col", style: "{head}text-align:left;", "Actions" }
                    }
                }
                tbody {
                    for (peak_key, (i, p)) in list_keys::keyed(channel.peaks.iter().cloned().enumerate(), |(i, p)| format!("{i}-{}", p.freq_hz)) {
                        tr { key: "{peak_key}", "data-oscillation-peak": "{p.freq_hz}", style: "border-bottom:1px solid {theme.border_soft};",
                            th { scope: "row", style: "{cell}", "{i + 1}" }
                            td { style: "{cell}", "{p.freq_hz:.2} Hz" }
                            td { style: "{cell}", "{p.amplitude:.4} {unit}" }
                            td { style: "{cell}", "{p.prominence_db:.1} dB" }
                            td { style: "{cell}", "{q_text(&p)}" }
                            td { style: "padding:4px 6px;white-space:nowrap;",
                                if p.notched { span { "data-peak-notched": "", "Notched" } } else { span { style: "color:{theme.text_muted};", "–" } }
                                if p.likely_stand_resonance {
                                    " "
                                    span { class: "gs-badge gs-badge--warn", "data-stand-resonance": "", "Likely stand" }
                                }
                            }
                            td { style: "padding:4px 6px;white-space:nowrap;",
                                div { style: "display:flex;gap:4px;",
                                    button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-peak-zoom": "{i + 1}",
                                        "aria-label": "Zoom the spectrum to peak {i + 1} at {p.freq_hz:.2} Hz",
                                        onclick: {
                                            let range = focus_around(&p, &channel);
                                            move |_| on_focus.call(range)
                                        }, "Zoom" }
                                    if manual_notches.iter().any(|n| (n.freq_hz - p.suggested_notch.freq_hz).abs() <= tolerance) {
                                        span { style: "align-self:center;color:{theme.text_muted};", "In the manual filter" }
                                    } else {
                                        button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-peak-add-notch": "{i + 1}",
                                            "aria-label": "Add a manual notch at {p.suggested_notch.freq_hz:.2} Hz, Q {p.suggested_notch.q:.1}",
                                            onclick: {
                                                let notch = p.suggested_notch;
                                                move |_| on_add_notch.call(notch)
                                            }, "Add notch" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if !reasons.is_empty() {
            ul { style: "display:grid;gap:2px;margin:0;padding:0;list-style:none;color:{theme.text_muted};font-size:var(--gs-text-sm);min-width:0;",
                for (reason_key, (n, r)) in list_keys::keyed(reasons, |(n, r)| format!("{n}-{r}")) {
                    li { key: "{reason_key}", style: "overflow-wrap:anywhere;", "{n}. {r}" }
                }
            }
        }
    }
}

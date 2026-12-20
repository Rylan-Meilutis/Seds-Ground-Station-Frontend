//! The analysis once loaded: the filter choice and what it did, the window,
//! the display options, each channel's spectrum, peak table and
//! spectrogram, the effect on the burn values, the custom FFT runs and the
//! notes.
use super::chart::{PeakMark, PlotLine, SpectrumPlot, YScale};
use super::custom::CustomFft;
use super::peaks::PeakTable;
use super::spectrogram::SpectrogramChart;
use super::*;
use crate::telemetry_dashboard::flight::flight_review_view::{ChartLine, ReviewChart};
use crate::telemetry_dashboard::{list_keys, review_details};

/// The most harmonic markers drawn.
const MAX_HARMONICS: usize = 10;

/// The peaks the harmonic choice lists: the first channel that has any.
pub(crate) fn harmonic_peaks(a: &Analysis) -> (String, Vec<PeakRow>) {
    a.channels
        .iter()
        .find(|c| !c.peaks.is_empty())
        .map(|c| (c.label.clone(), c.peaks.clone()))
        .unwrap_or_default()
}

/// Harmonic frequencies of `f0` up to `top`.
pub(crate) fn harmonics(f0: f64, top: f64) -> Vec<f64> {
    if !(f0 > 0.0) {
        return Vec::new();
    }
    (1..=MAX_HARMONICS)
        .map(|k| f0 * k as f64)
        .take_while(|f| *f <= top)
        .collect()
}

/// Colours of the quiet, burn and tail spectra.
fn window_colour(theme: &ThemeConfig, id: &str) -> String {
    match id {
        "pre" => theme.text_muted.clone(),
        "burn" => theme.success_text.clone(),
        _ => theme.error_text.clone(),
    }
}

/// A channel's spectrum lines: as analysed, filtered (dashed), and the
/// per-window spectra when asked.
pub(crate) fn channel_lines(
    c: &ChannelResult,
    theme: &ThemeConfig,
    windows: bool,
) -> Vec<PlotLine> {
    let mut lines = vec![PlotLine {
        label: format!("spectrum ({})", c.window_name),
        color: theme.info_accent.clone(),
        dashed: false,
        points: c.spectrum.clone(),
    }];
    if !c.spectrum_filtered.is_empty() {
        lines.push(PlotLine {
            label: "filtered".into(),
            color: theme.warning_text.clone(),
            dashed: true,
            points: c.spectrum_filtered.clone(),
        });
    }
    if windows {
        for w in &c.window_spectra {
            lines.push(PlotLine {
                label: format!("{} ({:.1} to {:.1} s)", w.label, w.from_s, w.to_s),
                color: window_colour(theme, &w.id),
                dashed: false,
                points: w.spectrum.clone(),
            });
        }
    }
    lines
}

#[component]
pub(super) fn Loaded(
    theme: ThemeConfig,
    recording: String,
    a: Analysis,
    draft: Draft,
    view: ViewOptions,
    busy: bool,
    message: Option<(bool, String)>,
    on_draft: EventHandler<Draft>,
    on_view: EventHandler<ViewOptions>,
    on_apply: EventHandler<()>,
    on_mode: EventHandler<String>,
    on_add_notch: EventHandler<(Notch, f64)>,
    on_save: EventHandler<()>,
    on_download: EventHandler<bool>,
) -> Element {
    let origin = match a.settings_origin.as_str() {
        "saved" => match &a.saved {
            Some(s) if !s.saved_by.trim().is_empty() => {
                format!("Saved for this fire (by {})", s.saved_by)
            }
            _ => "Saved for this fire".to_owned(),
        },
        "request" => "Preview, not saved".to_owned(),
        _ => "Nothing saved: the station's defaults".to_owned(),
    };
    let x_label = "s from the ignition reference".to_owned();
    let window_marks = vec![
        (a.window.from_s, "window start".to_owned()),
        (a.window.to_s, "window end".to_owned()),
    ];
    let mut notes: Vec<String> = a.notes.clone();
    let custom = draft.window == "custom";
    let manual = draft.mode == "manual";
    let thrust_unit = a
        .derived
        .iter()
        .find(|d| d.key == "peak_thrust")
        .map(|d| d.unit.clone())
        .unwrap_or_default();
    let derived_rows: Vec<(String, String)> = a
        .derived
        .iter()
        .map(|d| (d.label.clone(), derived_text(d)))
        .collect();
    let flags: Vec<String> = a.derived.iter().filter_map(|d| d.flag.clone()).collect();
    for c in &a.channels {
        notes.extend(c.notes.iter().map(|n| format!("{}: {n}", c.label)));
    }
    let scale = if view.db {
        YScale::Db { power: false }
    } else {
        YScale::Linear
    };
    let (harmonic_label, harmonic_list) = harmonic_peaks(&a);
    let base = harmonic_list
        .get(view.harmonics_of.unwrap_or(0).wrapping_sub(1))
        .map(|p| p.freq_hz);
    let bandwidth = a.recommended.envelope_bandwidth_hz.map(|bw| {
        let from = a
            .recommended
            .notch_from_hz
            .map(|f| format!("; notches only above {f:.1} Hz"))
            .unwrap_or_default();
        format!("Thrust bandwidth {bw:.2} Hz{from}.")
    });
    let path = analysis_path(&recording);
    rsx! {
        p { style: "margin:0;color:{theme.text_muted};", "data-oscillation-origin": "{a.settings_origin}", "{origin}" }
        fieldset { "data-oscillation-mode": "{a.mode}", style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:8px;padding:8px;margin:0;min-width:0;",
            legend { style: "padding:0 4px;font-weight:600;", "Filter" }
            div { style: "display:flex;gap:12px;flex-wrap:wrap;",
                for (mode_key, (value, text)) in list_keys::keyed(MODES, |(v, _)| v.to_string()) {
                    label { key: "{mode_key}", style: "display:flex;gap:4px;align-items:center;",
                        input { r#type: "radio", name: "oscillation-mode", value: "{value}", checked: draft.mode == value, disabled: busy,
                            "data-oscillation-mode-choice": "{value}",
                            onchange: move |_| on_mode.call(value.to_owned()) }
                        "{text}"
                    }
                }
            }
            p { role: "status", "data-oscillation-filter-status": "{a.applied}", style: "margin:0;overflow-wrap:anywhere;", "{filter_status(&a)}" }
            if a.mode == "auto" {
                if let Some(bw) = &bandwidth {
                    span { style: "color:{theme.text_muted};font-size:var(--gs-text-sm);", "{bw}" }
                }
                for (reason_key, reason) in list_keys::keyed(a.recommended.reasons.clone(), |r| r.clone()) {
                    span { key: "{reason_key}", style: "color:{theme.text_muted};font-size:var(--gs-text-sm);overflow-wrap:anywhere;", "{reason}" }
                }
            }
            if manual {
                div { style: "display:grid;gap:6px;", "data-oscillation-manual": "",
                    if draft.notches.is_empty() {
                        span { style: "color:{theme.text_muted};", "No notches yet: use a peak's Add notch, or enter a low-pass." }
                    }
                    ul { "data-oscillation-other-notches": "", style: "display:grid;gap:4px;margin:0;padding:0;list-style:none;",
                        for (notch_key, n) in list_keys::keyed(draft.notches.clone(), |n| format!("{}", n.freq_hz)) {
                            li { key: "{notch_key}",
                                label { style: "display:flex;gap:6px;align-items:center;flex-wrap:wrap;",
                                    input { r#type: "checkbox", checked: true, "aria-label": "Notch {n.freq_hz:.2} Hz",
                                        onchange: {
                                            let draft = draft.clone();
                                            move |_| {
                                                let mut next = draft.clone();
                                                next.toggle(n, 1e-6);
                                                on_draft.call(next);
                                            }
                                        } }
                                    "Notch {n.freq_hz:.2} Hz (Q {n.q:.1})"
                                }
                            }
                        }
                    }
                    label { style: "display:grid;gap:4px;justify-self:start;", "Low-pass (Hz)"
                        input { r#type: "number", step: "1", min: "0", inputmode: "decimal", "aria-label": "Low-pass frequency (Hz), empty for none", size: "6", value: "{draft.lowpass}",
                            oninput: {
                                let draft = draft.clone();
                                move |e: Event<FormData>| on_draft.call(Draft { lowpass: e.value(), ..draft.clone() })
                            } }
                    }
                }
            }
        }
        div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
            label { style: "display:grid;gap:4px;", "Window"
                select { "aria-label": "Window", "data-oscillation-window": "", value: "{draft.window}",
                    onchange: {
                        let draft = draft.clone();
                        move |e: Event<FormData>| on_draft.call(Draft { window: e.value(), ..draft.clone() })
                    },
                    for (window_key, w) in list_keys::keyed(a.windows.clone(), |w| w.id.clone()) {
                        option { key: "{window_key}", value: "{w.id}", selected: w.id == draft.window, "{window_text(&w)}" }
                    }
                }
            }
            if custom {
                label { style: "display:grid;gap:4px;", "From (s)"
                    input { r#type: "number", step: "0.1", inputmode: "decimal", "aria-label": "Window start (s from ignition)", size: "6", value: "{draft.custom_from}",
                        oninput: {
                            let draft = draft.clone();
                            move |e: Event<FormData>| on_draft.call(Draft { custom_from: e.value(), ..draft.clone() })
                        } }
                }
                label { style: "display:grid;gap:4px;", "To (s)"
                    input { r#type: "number", step: "0.1", inputmode: "decimal", "aria-label": "Window end (s from ignition)", size: "6", value: "{draft.custom_to}",
                        oninput: {
                            let draft = draft.clone();
                            move |e: Event<FormData>| on_draft.call(Draft { custom_to: e.value(), ..draft.clone() })
                        } }
                }
            }
        }
        div { style: "display:flex;gap:8px;flex-wrap:wrap;",
            button { r#type: "button", class: "gs-btn gs-btn--primary", "data-oscillation-apply": "", disabled: busy, onclick: move |_| on_apply.call(()), "Apply" }
            if a.can_save {
                button { r#type: "button", class: "gs-btn", "data-oscillation-save": "", disabled: busy, onclick: move |_| on_save.call(()), "Save for this fire" }
            }
            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-oscillation-download": "", disabled: busy, onclick: move |_| on_download.call(false), "Download CSV" }
            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-oscillation-export-zip": "", disabled: busy, onclick: move |_| on_download.call(true), "Export analysis (.zip)" }
        }
        if let Some((ok, text)) = message {
            p { role: "status", class: if ok { "" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
        }
        for (flag_key, flag) in list_keys::keyed(flags, |f| f.clone()) {
            p { key: "{flag_key}", role: "status", class: "gs-notice gs-notice--warn", "data-oscillation-flag": "", style: "margin:0;", "{flag}" }
        }
        fieldset { "data-fft-view": "", style: "display:flex;gap:12px;flex-wrap:wrap;align-items:end;border:0;margin:0;padding:0;min-width:0;",
            legend { style: "padding:0;margin-bottom:4px;font-weight:600;", "Spectrum display" }
            label { style: "display:flex;gap:4px;align-items:center;",
                input { r#type: "checkbox", checked: view.db, "data-fft-db": "",
                    onchange: { let v = view.clone(); move |e: Event<FormData>| on_view.call(ViewOptions { db: e.checked(), ..v.clone() }) } }
                "dB scale"
            }
            label { style: "display:flex;gap:4px;align-items:center;",
                input { r#type: "checkbox", checked: view.log_freq, "data-fft-log-freq": "",
                    onchange: { let v = view.clone(); move |e: Event<FormData>| on_view.call(ViewOptions { log_freq: e.checked(), ..v.clone() }) } }
                "Log frequency"
            }
            label { style: "display:flex;gap:4px;align-items:center;",
                input { r#type: "checkbox", checked: view.window_spectra, "data-fft-window-spectra": "",
                    onchange: { let v = view.clone(); move |e: Event<FormData>| on_view.call(ViewOptions { window_spectra: e.checked(), ..v.clone() }) } }
                "Quiet, burn and tail spectra"
            }
            label { style: "display:grid;gap:4px;", "Harmonic markers"
                select { "aria-label": "Harmonic markers of a peak", "data-fft-harmonics": "", disabled: harmonic_list.is_empty(),
                    value: "{view.harmonics_of.unwrap_or(0)}",
                    onchange: {
                        let v = view.clone();
                        move |e: Event<FormData>| on_view.call(ViewOptions { harmonics_of: e.value().parse().ok().filter(|n: &usize| *n > 0), ..v.clone() })
                    },
                    option { value: "0", selected: view.harmonics_of.is_none(),
                        if harmonic_list.is_empty() { "None (no peaks found)" } else { "None" } }
                    for (harmonic_key, (i, p)) in list_keys::keyed(harmonic_list.iter().enumerate(), |(i, _)| i.to_string()) {
                        option { key: "{harmonic_key}", value: "{i + 1}", selected: view.harmonics_of == Some(i + 1), "Peak {i + 1}: {p.freq_hz:.2} Hz ({harmonic_label})" }
                    }
                }
            }
            if let Some((f0, f1)) = view.focus {
                span { "data-fft-focus": "", "Showing {f0:.2} to {f1:.2} Hz" }
                button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-fft-show-all": "",
                    onclick: { let v = view.clone(); move |_| on_view.call(ViewOptions { focus: None, ..v.clone() }) }, "Show all frequencies" }
            }
        }
        for (channel_key, c) in list_keys::keyed(a.channels.clone(), |c| c.key.clone()) {
            div { key: "{channel_key}", "data-oscillation-channel": "{c.key}", style: "display:grid;gap:6px;min-width:0;",
                {review_details::section(&c.label, channel_rows(&c), Vec::new())}
                if let Some(e) = &c.error {
                    p { role: "status", class: "gs-empty", style: "margin:0;", "{e}" }
                } else {
                    div { "data-oscillation-spectrum": "{c.key}", style: "min-width:0;",
                        SpectrumPlot { id: format!("spectrum-{}", c.key), title: format!("{}: amplitude", c.label), unit: c.unit.clone(),
                            lines: channel_lines(&c, &theme, view.window_spectra),
                            peaks: c.peaks.iter().enumerate().map(|(i, p)| PeakMark { number: i + 1, freq_hz: p.freq_hz, value: p.amplitude }).collect::<Vec<_>>(),
                            harmonics: base.map(|f| harmonics(f, c.nyquist_hz.unwrap_or(f64::MAX))).unwrap_or_default(),
                            scale, log_freq: view.log_freq, focus: view.focus, theme: theme.clone() }
                    }
                    if c.peaks.is_empty() {
                        p { role: "status", class: "gs-empty", style: "margin:0;", "No peaks above the local median." }
                    } else {
                        PeakTable { channel: c.clone(), manual_notches: if manual { draft.notches.clone() } else { Vec::new() }, theme: theme.clone(),
                            on_focus: {
                                let v = view.clone();
                                move |range: (f64, f64)| on_view.call(ViewOptions { focus: Some(range), ..v.clone() })
                            },
                            on_add_notch: {
                                let tol = tolerance(&c);
                                move |n: Notch| on_add_notch.call((n, tol))
                            } }
                    }
                    if let Some(s) = &c.spectrogram {
                        SpectrogramChart { key_name: c.key.clone(), label: c.label.clone(), s: s.clone(), theme: theme.clone() }
                    }
                }
            }
        }
        {review_details::section("Effect on the burn values", derived_rows, Vec::new())}
        if !a.thrust_filtered.is_empty() {
            ReviewChart { title: "Thrust, raw and filtered".to_owned(), unit: thrust_unit, x_label: x_label.clone(), lines: vec![
                ChartLine { label: "raw".into(), points: a.thrust_raw.clone(), color: theme.info_accent.clone(), dashed: false },
                ChartLine { label: "filtered".into(), points: a.thrust_filtered.clone(), color: theme.warning_text.clone(), dashed: true },
            ], markers: window_marks.clone(), theme: theme.clone() }
        }
        for (overlay_key, c) in list_keys::keyed(a.channels.iter().filter(|c| !c.filtered.is_empty()).cloned(), |c| c.key.clone()) {
            ReviewChart { key: "{overlay_key}", title: format!("{}, raw and filtered", c.label), unit: c.unit.clone(), x_label: x_label.clone(), lines: vec![
                ChartLine { label: "raw".into(), points: c.raw.clone(), color: theme.info_accent.clone(), dashed: false },
                ChartLine { label: "filtered".into(), points: c.filtered.clone(), color: theme.warning_text.clone(), dashed: true },
            ], markers: Vec::new(), theme: theme.clone() }
        }
        if !a.fft.signals.is_empty() {
            CustomFft { theme: theme.clone(), base: path, options: a.fft.clone(), windows: a.windows.clone(), saved: a.runs.clone(),
                can_save: a.can_save, db: view.db, log_freq: view.log_freq }
        }
        {review_details::section("Notes", Vec::new(), notes)}
    }
}

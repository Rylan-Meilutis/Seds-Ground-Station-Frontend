//! The custom FFT panel as drawn: the form (Advanced behind a disclosure),
//! the plan line, the runs list and the overlaid charts.
use super::super::chart::{PlotLine, SpectrumPlot, YScale};
use super::super::{FftOptions, Plan, RunResult, RunSpec, WindowInfo};
use super::{RUN_COLOURS, RunDraft, Shown, ThemeConfig, overlay, plan_text, source_of};
use crate::telemetry_dashboard::list_keys;
use dioxus::prelude::*;

const FIELD: &str = "display:grid;gap:4px;min-width:0;";

fn text_input(
    label: &str,
    aria: &str,
    value: String,
    numeric: bool,
    on: impl Fn(String) + 'static,
) -> Element {
    let label = label.to_owned();
    let aria = aria.to_owned();
    rsx! {
        label { style: FIELD, "{label}"
            input { r#type: if numeric { "number" } else { "text" }, inputmode: if numeric { "decimal" } else { "text" },
                step: "any", size: if numeric { "7" } else { "16" }, "aria-label": "{aria}", value: "{value}",
                oninput: move |e: Event<FormData>| on(e.value()) }
        }
    }
}

#[component]
pub(crate) fn CustomFftView(
    theme: ThemeConfig,
    options: FftOptions,
    windows: Vec<WindowInfo>,
    can_save: bool,
    db: bool,
    log_freq: bool,
    draft: RunDraft,
    advanced: bool,
    plan: Option<Result<Plan, String>>,
    runs: Vec<Shown>,
    busy: bool,
    message: Option<(bool, String)>,
    on_draft: EventHandler<RunDraft>,
    on_advanced: EventHandler<bool>,
    on_run: EventHandler<()>,
    on_download: EventHandler<RunSpec>,
    on_save: EventHandler<u64>,
    on_remove: EventHandler<u64>,
) -> Element {
    let d = draft.clone();
    let set = move |f: fn(&mut RunDraft, String)| {
        let d = d.clone();
        move |v: String| {
            let mut next = d.clone();
            f(&mut next, v);
            on_draft.call(next);
        }
    };
    let signal = source_of(&options, &draft)
        .map(|(s, _)| s.clone())
        .or_else(|| {
            options
                .signals
                .iter()
                .find(|s| s.key == draft.signal)
                .cloned()
        });
    let sources = signal
        .as_ref()
        .map(|s| s.sources.clone())
        .unwrap_or_default();
    let unit = signal.as_ref().map(|s| s.unit.clone()).unwrap_or_default();
    let window = options
        .windows
        .iter()
        .find(|w| w.id == draft.window)
        .cloned();
    let refused = match &plan {
        Some(Err(e)) => Some(e.clone()),
        _ => None,
    };
    let can_run = !busy && matches!(plan, Some(Ok(_)));
    // Runs that computed, numbered in the order shown (their colour).
    let done: Vec<(usize, RunResult)> = runs
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match &r.result {
            Some(Ok(result)) => Some((i, result.clone())),
            _ => None,
        })
        .collect();
    let mut units: Vec<String> = Vec::new();
    for (_, r) in &done {
        if !units.contains(&r.value_unit) {
            units.push(r.value_unit.clone());
        }
    }
    let groups: Vec<(String, Vec<(usize, RunResult)>)> = units
        .into_iter()
        .map(|u| {
            let members = done
                .iter()
                .filter(|(_, r)| r.value_unit == u)
                .cloned()
                .collect();
            (u, members)
        })
        .collect();
    let crosses: Vec<(usize, RunResult)> = done
        .iter()
        .filter(|(_, r)| r.cross.is_some())
        .cloned()
        .collect();
    let zooms: Vec<(usize, RunResult)> = done
        .iter()
        .filter(|(_, r)| r.zoom.is_some())
        .cloned()
        .collect();
    let other_signals: Vec<(String, String)> = options
        .signals
        .iter()
        .filter(|s| s.key != draft.signal)
        .map(|s| (s.key.clone(), s.label.clone()))
        .collect();
    let custom = draft.range == "custom";
    rsx! {
        div { "data-fft-custom": "", style: "display:grid;gap:8px;min-width:0;border-top:1px solid {theme.border_soft};padding-top:8px;",
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title: "Custom FFT runs".to_owned(), level: 4,
                info: "Run your own FFT on this recording: choose the signal, its source, the time range, the window, single or Welch averaging, zero-padding, detrend and amplitude or PSD. The station shows the resolution, averages and bins before running, and refuses settings it cannot compute.\n\nRuns are overlaid with a legend. Each run downloads as CSV with every bin and its settings. An administrator can save a run with the recording; saved runs are recomputed when the page opens.\n\nAdvanced: Kaiser, Dolph-Chebyshev and 7-term Blackman-Harris windows, multitaper (DPSS), chi-squared confidence bands, the ADC noise floor and the measured pre-ignition floor, coherence, phase and transfer against a second signal, and a zoom FFT over a band.".to_owned()
            }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
                {text_input("Label", "Run label (legend text)", draft.label.clone(), false, set(|d, v| d.label = v))}
                label { style: FIELD, "Signal"
                    select { "aria-label": "Signal", "data-fft-signal": "", value: "{draft.signal}",
                        onchange: { let f = set(|d, v| d.signal = v); move |e: Event<FormData>| f(e.value()) },
                        for (signal_key, s) in list_keys::keyed(options.signals.clone(), |s| s.key.clone()) {
                            option { key: "{signal_key}", value: "{s.key}", selected: s.key == draft.signal, "{s.label}" }
                        }
                    }
                }
                label { style: FIELD, "Source"
                    select { "aria-label": "Source", "data-fft-source": "", value: "{draft.source}",
                        onchange: { let f = set(|d, v| d.source = v); move |e: Event<FormData>| f(e.value()) },
                        for (source_key, s) in list_keys::keyed(sources.clone(), |s| s.id.clone()) {
                            option { key: "{source_key}", value: "{s.id}", selected: s.id == draft.source, disabled: !s.available,
                                if s.available { "{s.label}" } else { "{s.label} ({s.reason.clone().unwrap_or_else(|| \"no samples\".into())})" } }
                        }
                    }
                }
                label { style: FIELD, "Range"
                    select { "aria-label": "Time range", "data-fft-range": "", value: "{draft.range}",
                        onchange: { let f = set(|d, v| d.range = v); move |e: Event<FormData>| f(e.value()) },
                        for (range_key, w) in list_keys::keyed(windows.clone(), |w| w.id.clone()) {
                            option { key: "{range_key}", value: "{w.id}", selected: w.id == draft.range, "{super::super::window_text(&w)}" }
                        }
                    }
                }
                if custom {
                    {text_input("From (s)", "Run range start (s from ignition)", draft.from.clone(), true, set(|d, v| d.from = v))}
                    {text_input("To (s)", "Run range end (s from ignition)", draft.to.clone(), true, set(|d, v| d.to = v))}
                }
                label { style: FIELD, "Window"
                    select { "aria-label": "Window function", "data-fft-window": "", value: "{draft.window}",
                        onchange: { let f = set(|d, v| d.window = v); move |e: Event<FormData>| f(e.value()) },
                        for (window_key, w) in list_keys::keyed(options.windows.clone(), |w| w.id.clone()) {
                            option { key: "{window_key}", value: "{w.id}", selected: w.id == draft.window, disabled: w.advanced && !advanced,
                                if w.advanced && !advanced { "{w.label} (open Advanced)" } else { "{w.label}" } }
                        }
                    }
                }
                label { style: FIELD, "Method"
                    select { "aria-label": "Method", "data-fft-method": "", value: "{draft.method}",
                        onchange: { let f = set(|d, v| d.method = v); move |e: Event<FormData>| f(e.value()) },
                        option { value: "single", selected: draft.method == "single", "Single periodogram" }
                        option { value: "welch", selected: draft.method == "welch", "Welch (averaged segments)" }
                        option { value: "multitaper", selected: draft.method == "multitaper", disabled: !advanced,
                            if advanced { "Multitaper (DPSS)" } else { "Multitaper (open Advanced)" } }
                    }
                }
                if draft.method == "welch" {
                    {text_input("Segment (s)", "Welch segment length (s)", draft.segment.clone(), true, set(|d, v| d.segment = v))}
                    {text_input("Overlap (%)", "Welch overlap (%)", draft.overlap.clone(), true, set(|d, v| d.overlap = v))}
                }
                label { style: FIELD, "Zero-pad"
                    select { "aria-label": "Zero-padding factor", "data-fft-pad": "", value: "{draft.pad}",
                        onchange: {
                            let d = draft.clone();
                            move |e: Event<FormData>| on_draft.call(RunDraft { pad: e.value().parse().unwrap_or(1), ..d.clone() })
                        },
                        for (pad_key, p) in list_keys::keyed(1..=8u32, |p| p.to_string()) {
                            option { key: "{pad_key}", value: "{p}", selected: p == draft.pad, "{p}×" }
                        }
                    }
                }
                label { style: FIELD, "Detrend"
                    select { "aria-label": "Detrend", "data-fft-detrend": "", value: "{draft.detrend}",
                        onchange: { let f = set(|d, v| d.detrend = v); move |e: Event<FormData>| f(e.value()) },
                        option { value: "none", selected: draft.detrend == "none", "None" }
                        option { value: "mean", selected: draft.detrend == "mean", "Mean" }
                        option { value: "linear", selected: draft.detrend == "linear", "Linear" }
                    }
                }
                fieldset { style: "display:flex;gap:8px;flex-wrap:wrap;border:0;margin:0;padding:0;min-width:0;",
                    legend { style: "padding:0;margin-bottom:4px;", "Scale" }
                    for (scale_key, (value, text)) in list_keys::keyed([("amplitude", "Amplitude"), ("psd", "PSD")], |(v, _)| v.to_string()) {
                        label { key: "{scale_key}", style: "display:flex;gap:4px;align-items:center;",
                            input { r#type: "radio", name: "fft-scale", value: "{value}", checked: draft.scale == value,
                                onchange: { let f = set(|d, v| d.scale = v); move |_| f(value.to_owned()) } }
                            "{text}"
                        }
                    }
                }
            }
            if let Some(w) = &window {
                p { style: "margin:0;color:{theme.text_muted};font-size:var(--gs-text-sm);", "data-fft-window-facts": "",
                    "{w.label}: coherent gain {w.coherent_gain:.3}, ENBW {w.enbw_bins:.3} bins, main lobe {w.half_power_bins:.2} bins at half power."
                }
            }
            div { "data-fft-advanced": "", style: "display:grid;gap:6px;min-width:0;",
                // A disclosure: the advanced fields are sent only while it is open.
                button { r#type: "button", class: "gs-btn gs-btn--ghost", style: "justify-self:start;", "aria-expanded": if advanced { "true" } else { "false" }, "aria-controls": "fft-advanced-fields", onclick: move |_| { crate::telemetry_dashboard::remembered_details::save(super::ADVANCED_SECTION, !advanced); on_advanced.call(!advanced) }, if advanced { "Hide advanced options" } else { "Advanced options" } }
                if advanced {
                div { id: "fft-advanced-fields", style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;padding-top:6px;",
                    if draft.window == "kaiser" {
                        {text_input("Kaiser β", "Kaiser window β", draft.kaiser_beta.clone(), true, set(|d, v| d.kaiser_beta = v))}
                    }
                    if draft.window == "dolph_chebyshev" {
                        {text_input("Sidelobes (dB)", "Dolph-Chebyshev sidelobe level (dB)", draft.sidelobe_db.clone(), true, set(|d, v| d.sidelobe_db = v))}
                    }
                    if draft.method == "multitaper" {
                        {text_input("NW", "Multitaper time-bandwidth NW", draft.nw.clone(), true, set(|d, v| d.nw = v))}
                        {text_input("Tapers (K)", "Number of tapers K", draft.tapers.clone(), true, set(|d, v| d.tapers = v))}
                        label { style: FIELD, "Taper weights"
                            select { "aria-label": "Multitaper weights", "data-fft-weighting": "", value: "{draft.weighting}",
                                onchange: { let f = set(|d, v| d.weighting = v); move |e: Event<FormData>| f(e.value()) },
                                option { value: "adaptive", selected: draft.weighting == "adaptive", "Adaptive (Thomson)" }
                                option { value: "eigenvalue", selected: draft.weighting == "eigenvalue", "Eigenvalue" }
                                option { value: "unweighted", selected: draft.weighting == "unweighted", "Unweighted" }
                            }
                        }
                    }
                    {text_input("Confidence (%)", "Chi-squared confidence level (%), empty for none", draft.confidence.clone(), true, set(|d, v| d.confidence = v))}
                    {text_input("ADC bits", "ADC bits for the noise floor", draft.adc_bits.clone(), true, set(|d, v| d.adc_bits = v))}
                    {text_input(&format!("ADC span ({unit})"), "ADC full-scale span in the signal's unit, empty for no floor line", draft.adc_span.clone(), true, set(|d, v| d.adc_span = v))}
                    label { style: "display:flex;gap:6px;align-items:center;",
                        input { r#type: "checkbox", checked: draft.pre_floor, "aria-label": "Show the measured pre-ignition floor",
                            onchange: {
                                let d = draft.clone();
                                move |e: Event<FormData>| on_draft.call(RunDraft { pre_floor: e.checked(), ..d.clone() })
                            } }
                        "Pre-ignition floor"
                    }
                    label { style: FIELD, "Cross-spectrum with"
                        select { "aria-label": "Cross-spectrum second signal", "data-fft-cross": "", value: "{draft.cross}",
                            onchange: { let f = set(|d, v| d.cross = v); move |e: Event<FormData>| f(e.value()) },
                            option { value: "", selected: draft.cross.is_empty(), "None" }
                            for (cross_key, (k, label)) in list_keys::keyed(other_signals.clone(), |s| s.0.clone()) {
                                option { key: "{cross_key}", value: "{k}", selected: k == draft.cross, "{label}" }
                            }
                        }
                    }
                    {text_input("Zoom from (Hz)", "Zoom FFT band start (Hz)", draft.zoom_from.clone(), true, set(|d, v| d.zoom_from = v))}
                    {text_input("Zoom to (Hz)", "Zoom FFT band end (Hz)", draft.zoom_to.clone(), true, set(|d, v| d.zoom_to = v))}
                    {text_input("Zoom points", "Zoom FFT points", draft.zoom_points.clone(), true, set(|d, v| d.zoom_points = v))}
                }
                }
            }
            match &plan {
                None => rsx! { p { role: "status", style: "margin:0;", "Working out the plan…" } },
                Some(Ok(p)) => rsx! { p { role: "status", "data-fft-plan": "", style: "margin:0;overflow-wrap:anywhere;", "Plan: {plan_text(p)}" } },
                Some(Err(e)) => rsx! { p { role: "status", "data-fft-plan-refused": "", class: "gs-notice gs-notice--warn", style: "margin:0;", "Cannot run: {e}" } },
            }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:center;",
                button { r#type: "button", class: "gs-btn gs-btn--primary", "data-fft-run": "", disabled: !can_run,
                    "aria-describedby": if refused.is_some() { "fft-run-reason" } else { "" },
                    onclick: move |_| on_run.call(()), "Run FFT" }
                if let Some(e) = &refused {
                    span { id: "fft-run-reason", style: "color:{theme.text_muted};font-size:var(--gs-text-sm);", "Fix the settings first: {e}" }
                }
            }
            if let Some((ok, text)) = message {
                p { role: "status", class: if ok { "" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
            if !runs.is_empty() {
                ul { "data-fft-runs": "", style: "display:grid;gap:6px;margin:0;padding:0;list-style:none;min-width:0;",
                    for (run_key, (i, r)) in list_keys::keyed(runs.iter().cloned().enumerate(), |(_, r)| r.key.to_string()) {
                        li { key: "{run_key}", "data-fft-run-row": "{i + 1}", style: "display:grid;gap:4px;min-width:0;",
                            div { style: "display:flex;gap:6px;align-items:center;flex-wrap:wrap;min-width:0;",
                                span { aria_hidden: "true", style: "display:inline-block;width:18px;border-top:3px solid {RUN_COLOURS[i % RUN_COLOURS.len()]};" }
                                strong { style: "overflow-wrap:anywhere;", "{run_title(&r)}" }
                                if let Some(s) = &r.saved {
                                    span { class: "gs-badge", "data-fft-run-saved": "", if s.saved_by.is_empty() { "Saved" } else { "Saved by {s.saved_by}" } }
                                }
                            }
                            match &r.result {
                                None => rsx! { span { role: "status", "Computing…" } },
                                Some(Err(e)) => rsx! { span { role: "status", class: "gs-notice gs-notice--warn", "{e}" } },
                                Some(Ok(result)) => rsx! {
                                    span { style: "color:{theme.text_muted};font-size:var(--gs-text-sm);overflow-wrap:anywhere;",
                                        "{result.signal_label}, {result.source_label}, {result.from_s:.2} to {result.to_s:.2} s · {result.plan.window} · {plan_text(&result.plan)}" }
                                    for (note_key, note) in list_keys::keyed(result.notes.clone(), |n| n.clone()) {
                                        span { key: "{note_key}", style: "color:{theme.text_muted};font-size:var(--gs-text-sm);overflow-wrap:anywhere;", "{note}" }
                                    }
                                },
                            }
                            div { style: "display:flex;gap:6px;flex-wrap:wrap;",
                                button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-fft-run-csv": "{i + 1}",
                                    onclick: { let spec = r.spec.clone(); move |_| on_download.call(spec.clone()) }, "Download CSV" }
                                if can_save && r.saved.is_none() && matches!(r.result, Some(Ok(_))) {
                                    button { r#type: "button", class: "gs-btn", "data-fft-run-save": "{i + 1}",
                                        onclick: { let key = r.key; move |_| on_save.call(key) }, "Save with the recording" }
                                }
                                if r.saved.is_none() || can_save {
                                    button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-fft-run-remove": "{i + 1}",
                                        onclick: { let key = r.key; move |_| on_remove.call(key) },
                                        if r.saved.is_some() { "Delete saved run" } else { "Remove" } }
                                }
                            }
                        }
                    }
                }
            }
            for (group_key, (unit, members)) in list_keys::keyed(groups, |(unit, _)| unit.to_string()) {
                {
                    let refs: Vec<(usize, &RunResult)> = members.iter().map(|(i, r)| (*i, r)).collect();
                    let (lines, levels) = overlay(&refs);
                    let power = members.first().is_some_and(|(_, r)| r.spec.scale == "psd");
                    let title = if power { "Custom runs: power spectral density" } else { "Custom runs: amplitude" };
                    rsx! {
                        SpectrumPlot { key: "{group_key}", id: format!("runs-{}", if power { "psd" } else { "amplitude" }), title: title.to_owned(), unit: unit.clone(),
                            lines, levels, scale: if db { YScale::Db { power } } else { YScale::Linear }, log_freq, theme: theme.clone() }
                    }
                }
            }
            for (cross_key, (i, r)) in list_keys::keyed(crosses, |(i, _)| i.to_string()) {
                div { key: "{cross_key}", style: "display:contents;", {cross_charts(i, &r, log_freq, db, &theme)} }
            }
            for (zoom_key, (i, r)) in list_keys::keyed(zooms, |(i, _)| i.to_string()) {
                if let Some(z) = &r.zoom {
                    SpectrumPlot { key: "{zoom_key}", id: format!("zoom-{}", i + 1), title: format!("{}: zoom FFT {:.2} to {:.2} Hz", r.label, z.from_hz, z.to_hz), unit: r.value_unit.clone(),
                        lines: vec![PlotLine { label: format!("{} (zoom, step {:.4} Hz)", r.label, z.step_hz), color: RUN_COLOURS[i % RUN_COLOURS.len()].into(), dashed: false, points: z.spectrum.clone() }],
                        scale: if db { YScale::Db { power: r.spec.scale == "psd" } } else { YScale::Linear }, theme: theme.clone() }
                }
            }
        }
    }
}

fn run_title(r: &Shown) -> String {
    match (&r.result, r.spec.label.is_empty()) {
        (Some(Ok(result)), _) => result.label.clone(),
        (_, false) => r.spec.label.clone(),
        _ => "Run".into(),
    }
}

fn cross_charts(i: usize, r: &RunResult, log_freq: bool, db: bool, theme: &ThemeConfig) -> Element {
    let Some(c) = &r.cross else {
        return rsx! {};
    };
    let colour = RUN_COLOURS[i % RUN_COLOURS.len()].to_owned();
    let line = |label: String, points: Vec<[f64; 2]>| PlotLine {
        label,
        color: colour.clone(),
        dashed: false,
        points,
    };
    let threshold = super::super::chart::LevelLine {
        label: format!(
            "no better than none at 95 % ({:.3}, {:.1} effective averages)",
            c.threshold, c.effective_averages
        ),
        color: theme.text_muted.clone(),
        value: c.threshold,
    };
    let vs = format!("{} vs {}", r.signal_label, c.other_label);
    rsx! {
        div { "data-fft-cross-result": "{i + 1}", style: "display:grid;gap:8px;min-width:0;",
            SpectrumPlot { id: format!("coherence-{}", i + 1), title: format!("{}: coherence, {vs} ({} averages)", r.label, c.averages), unit: String::new(),
                lines: vec![line("coherence".into(), c.coherence.clone())], levels: vec![threshold], scale: YScale::Linear, log_freq, theme: theme.clone() }
            SpectrumPlot { id: format!("phase-{}", i + 1), title: format!("{}: cross-spectrum phase", r.label), unit: "°".to_owned(),
                lines: vec![line("phase".into(), c.phase_deg.clone())], scale: YScale::Linear, log_freq, theme: theme.clone() }
            SpectrumPlot { id: format!("transfer-{}", i + 1), title: format!("{}: transfer magnitude |H1|", r.label), unit: c.transfer_unit.clone(),
                lines: vec![line("|H1|".into(), c.transfer.clone())], scale: if db { YScale::Db { power: false } } else { YScale::Linear }, log_freq, theme: theme.clone() }
        }
    }
}

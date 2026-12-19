//! ADC validation and sweep report views.
use super::*;

#[component]
pub(super) fn ValidationSection(
    theme: ThemeConfig,
    inputs: Vec<DacInput>,
    validation: Option<Validation>,
    validation_error: Option<String>,
    sweep: Option<SweepStatus>,
    channel_labels: Vec<String>,
    target: Signal<String>,
    val_channel: Signal<u8>,
    attenuation: Signal<String>,
    polarity: Signal<Polarity>,
    enable_block: Option<String>,
    disable_block: Option<String>,
) -> Element {
    let (mut target, mut val_channel, mut attenuation, mut polarity) =
        (target, val_channel, attenuation, polarity);
    let mut message = use_signal(String::new);
    let mut sweep_message = use_signal(String::new);
    let mut sweep_steps = use_signal(String::new);
    let mut sweep_preset = use_signal(SweepPreset::default);
    let mut sweep_dwell = use_signal(String::new);
    let selected_id = target();
    let selected = inputs.iter().find(|i| i.id == selected_id).cloned();
    let unit = selected
        .as_ref()
        .map(|i| {
            if i.unit.is_empty() {
                "V".to_string()
            } else {
                i.unit.clone()
            }
        })
        .unwrap_or_else(|| "V".into());
    let field = field_style(&theme);
    // Choosing what to compare against never drives the output.
    let select_disabled = disable_block.is_some();
    let running = sweep.as_ref().is_some_and(SweepStatus::running);
    let sweep_block = enable_block
        .clone()
        .or_else(|| running.then(|| "A sweep is already running.".into()))
        .or_else(|| {
            selected
                .is_none()
                .then(|| "Choose a target input first.".into())
        });
    let active_target = validation.as_ref().and_then(|v| v.target.clone());
    rsx! {
        div { style: "display:flex; flex-direction:column; gap:8px; padding-top:8px; border-top:1px solid {theme.border_soft};",
            h4 { style: "margin:0; font-size:14px;", "ADC validation" }
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 180px), 1fr)); gap:6px;",
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "Target input"
                    select { style: "{field}", disabled: select_disabled, value: "{selected_id}",
                        onchange: move |event| target.set(event.value()),
                        option { value: "", selected: selected_id.is_empty(), "Choose an input…" }
                        for input in inputs.iter() {
                            option { value: "{input.id}", selected: input.id == selected_id, "{input.label}" }
                        }
                    }
                }
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "DAC channel"
                    select { style: "{field}", disabled: select_disabled, value: "{val_channel()}",
                        onchange: move |event| val_channel.set(event.value().parse().unwrap_or(0)),
                        for (i, label) in channel_labels.iter().enumerate() {
                            option { value: "{i}", selected: val_channel() as usize == i, "{label}" }
                        }
                    }
                }
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "External attenuation k (input V = P10 V × k)"
                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                        step: "any",
                        min: "0",
                        input_style: "{field}",
                        disabled: select_disabled,
                        value: "{attenuation}",
                        oninput: move |raw: String| attenuation.set(raw),
                    }
                }
                if selected.as_ref().is_some_and(DacInput::is_load_cell) {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Load-cell wiring"
                        select { style: "{field}", disabled: select_disabled, value: "{polarity().wire()}",
                            onchange: move |event| polarity.set(Polarity::from_wire(&event.value())),
                            option { value: "s_minus", selected: polarity() == Polarity::SMinus, "Cable on S− (pin 4), S+ to GND" }
                            option { value: "s_plus", selected: polarity() == Polarity::SPlus, "Cable on S+ (pin 3), S− to GND (gain −100.9)" }
                        }
                    }
                }
            }
            if let Some(input) = &selected {
                div { style: "font-size:12px; color:{theme.text_secondary}; display:flex; flex-direction:column; gap:2px;",
                    span { "{input_summary(input)}" }
                    if !input.model.is_empty() {
                        span { "Model: {input.model}" }
                    }
                }
                if input.needs_attenuator {
                    p { role: "alert",
                        style: "margin:0; padding:8px; border-radius:6px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text};",
                        "This input needs an external attenuator: the DAC cannot go low enough to stay in its valid range. Fit one (about 1/100 for load cells) and enter its ratio as k."
                    }
                }
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                button { r#type: "button", style: "{button_style(&theme)}", disabled: select_disabled || selected.is_none(),
                    onclick: move |_| {
                        let id = target.peek().clone();
                        let body = match validation_body(Some(&id), *val_channel.peek(), &attenuation.peek(), *polarity.peek()) {
                            Ok(body) => body,
                            Err(error) => { message.set(error); return; }
                        };
                        message.set("Selecting validation target…".into());
                        post_json("/api/daq/dac/validation", body, move |result| message.set(match result {
                            Ok(_) => "Validation target set.".into(),
                            Err(error) => format!("Refused: {error}"),
                        }));
                    },
                    if active_target.is_some() { "Update validation" } else { "Start validation" }
                }
                button { r#type: "button", style: "{button_style(&theme)}", disabled: select_disabled || active_target.is_none(),
                    onclick: move |_| {
                        post_json("/api/daq/dac/validation", serde_json::json!({"target": null}), move |result| message.set(match result {
                            Ok(_) => "Validation stopped.".into(),
                            Err(error) => format!("Refused: {error}"),
                        }));
                    },
                    "Stop validation"
                }
            }
            if let Some(reason) = &disable_block {
                span { style: "font-size:12px; color:{theme.text_secondary};", "Validation selection unavailable: {reason}" }
            }
            if !message().is_empty() {
                span { role: "status", style: "font-size:13px;", "{message}" }
            }
            if let Some(error) = validation_error {
                p { role: "alert", style: "margin:0; color:{theme.error_text};", "Validation data unavailable: {error}" }
            }
            if let Some(v) = validation.clone().filter(|v| v.target.is_some()) {
                ValidationView { theme: theme.clone(), validation: v, unit: unit.clone() }
            }
            h4 { style: "margin:8px 0 0; font-size:14px;", "DC sweep" }
            span { style: "font-size:12px; color:{theme.text_secondary};",
                "Step linearity steps DC levels across the target's valid range (5–95 %, limited to what the DAC reaches), waits for the DAQ to confirm each level, then fits measured against expected. Frequency response steps a sine through log-spaced frequencies up to a quarter of the target's stream rate and fits the gain at each achieved frequency (pass: within ±3 dB). Both use the target, channel and k above."
            }
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 150px), 1fr)); gap:6px;",
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "Preset"
                    select { style: "{field}", disabled: sweep_block.is_some(),
                        value: "{sweep_preset().wire()}",
                        onchange: move |event| sweep_preset.set(SweepPreset::from_wire(&event.value())),
                        for preset in SweepPreset::ALL {
                            option { value: "{preset.wire()}", selected: preset == sweep_preset(), "{preset.label()}" }
                        }
                    }
                }
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "Steps (blank = default)"
                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                        step: "1",
                        min: "2",
                        input_style: "{field}",
                        disabled: sweep_block.is_some(),
                        value: "{sweep_steps}",
                        // Blank: the default.,
                        optional: true,
                        integer: true,
                        oninput: move |raw: String| sweep_steps.set(raw),
                    }
                }
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "Dwell per step, ms (blank = default)"
                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                        step: "1",
                        min: "100",
                        input_style: "{field}",
                        disabled: sweep_block.is_some(),
                        value: "{sweep_dwell}",
                        optional: true,
                        integer: true,
                        oninput: move |raw: String| sweep_dwell.set(raw),
                    }
                }
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap; align-items:center;",
                button { r#type: "button", style: "{button_style(&theme)}", disabled: sweep_block.is_some(),
                    onclick: move |_| {
                        let body = match sweep_body(&target.peek(), *val_channel.peek(), &attenuation.peek(), *polarity.peek(), &sweep_steps.peek(), &sweep_dwell.peek(), *sweep_preset.peek()) {
                            Ok(body) => body,
                            Err(error) => { sweep_message.set(error); return; }
                        };
                        sweep_message.set("Starting sweep…".into());
                        post_json("/api/daq/dac/sweep", body, move |result| sweep_message.set(match result {
                            Ok(_) => "Sweep started.".into(),
                            Err(error) => format!("Refused: {error}"),
                        }));
                    },
                    "Run sweep"
                }
                if running {
                    button { r#type: "button", style: "{danger_button_style(&theme)}", disabled: disable_block.is_some(),
                        onclick: move |_| {
                            post_json("/api/daq/dac/sweep/cancel", serde_json::json!({}), move |result| sweep_message.set(match result {
                                Ok(_) => "Cancel sent.".into(),
                                Err(error) => format!("Cancel failed: {error}"),
                            }));
                        },
                        "Cancel sweep"
                    }
                }
            }
            if let Some(reason) = &sweep_block {
                span { style: "font-size:12px; color:{theme.text_secondary};", "Sweep unavailable: {reason}" }
            }
            if !sweep_message().is_empty() {
                span { role: "status", style: "font-size:13px;", "{sweep_message}" }
            }
            if let Some(s) = sweep {
                span { role: "status", style: "font-size:13px;", "{sweep_progress_text(&s)}" }
                if let Some(step) = s.progress.as_ref().filter(|p| s.running() && p.steps > 0) {
                    progress { style: "width:100%;", value: "{step.step}", max: "{step.steps}" }
                }
                if let Some(text) = s.message.as_ref().filter(|m| !m.is_empty()) {
                    span { style: if s.state == "failed" { format!("font-size:13px; color:{};", theme.error_text) } else { format!("font-size:13px; color:{};", theme.text_secondary) }, "{text}" }
                }
                if let Some(report) = s.report.clone() {
                    SweepReportView { theme: theme.clone(), report, unit: unit.clone() }
                }
            }
        }
    }
}

#[component]
pub(super) fn ValidationView(theme: ThemeConfig, validation: Validation, unit: String) -> Element {
    // A zoomed graph stays put: it keeps the samples it had when the zoom began (this graph has
    // no network time to hold on to) until the zoom is reset.
    let zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    let held = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None)));
    let window = zoom.fractions();
    let series = if window == (0.0, 1.0) {
        held.replace(None);
        validation.series.clone()
    } else {
        held.borrow_mut()
            .get_or_insert_with(|| validation.series.clone())
            .clone()
    };
    let plot_box = crate::telemetry_dashboard::graph_readout::PlotBox::new(
        PLOT_PAD,
        PLOT_PAD,
        PLOT_W - 2.0 * PLOT_PAD,
        PLOT_H - 2.0 * PLOT_PAD,
    );
    let geometry = plot_geometry(&series, PLOT_W, PLOT_H, PLOT_PAD);
    let measured_color = series_color(0);
    let expected_color = series_color(1);
    let analysis = validation.analysis.clone().unwrap_or_default();
    rsx! {
        div { style: "display:flex; flex-direction:column; gap:6px;",
            div { style: "display:flex; gap:12px; flex-wrap:wrap; align-items:center; font-size:12px;",
                span { style: "display:inline-flex; gap:4px; align-items:center;", SeriesSwatch { index: 0 } "Measured ({unit})" }
                span { style: "display:inline-flex; gap:4px; align-items:center;", SeriesSwatch { index: 1 } "Expected ({unit})" }
            }
            if let Some(g) = geometry {
                div { class: "gs26-readout-host",
                svg { view_box: "0 0 {PLOT_W} {PLOT_H}", role: "img",
                    "aria-label": "Expected against measured for the validation target",
                    style: "width:100%; height:220px; display:block; background:{theme.panel_background_alt}; border:1px solid {theme.border_soft}; border-radius:8px;",
                    {crate::telemetry_dashboard::graph_readout::plot_rect(plot_box)}
                    {zoom.clip(plot_box)}
                    g { clip_path: "{zoom.clip_url()}",
                        g { transform: "{zoom.stretch(plot_box)}",
                            path { d: "{g.expected}", fill: "none", stroke: "{expected_color}", "stroke-width": "2", "stroke-dasharray": "6 4", vector_effect: "non-scaling-stroke" }
                            path { d: "{g.measured}", fill: "none", stroke: "{measured_color}", "stroke-width": "2", vector_effect: "non-scaling-stroke" }
                        }
                    }
                    text { x: "6", y: "14", fill: "{theme.text_muted}", "font-size": "11", {format!("{:.4} {unit}", g.y_max)} }
                    text { x: "6", y: "{PLOT_H - 4.0}", fill: "{theme.text_muted}", "font-size": "11", {format!("{:.4} {unit}", g.y_min)} }
                    text { x: "{PLOT_W - 90.0}", y: "{PLOT_H - 4.0}", fill: "{theme.text_muted}", "font-size": "11", {format!("last {:.0} s", g.span_s)} }
                }
                crate::telemetry_dashboard::graph_readout::GraphReadout { source: validation_readout(&series, (g.y_min, g.y_max), &unit).within(window) }
                crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "", label: "Expected against measured", view: zoom, domain: (0.0, 1.0) }
                }
            } else {
                span { style: "font-size:12px; color:{theme.text_muted};", "Waiting for samples…" }
            }
            AnalysisGrid { theme: theme.clone(), analysis, unit: unit.clone() }
            for warning in validation.warnings.iter() {
                span { role: "alert", style: "font-size:13px; color:{theme.warning_text};", "⚠ {warning}" }
            }
        }
    }
}

#[component]
pub(super) fn AnalysisGrid(
    theme: ThemeConfig,
    analysis: ValidationAnalysis,
    unit: String,
) -> Element {
    let rows = [
        ("Samples", analysis.samples.to_string()),
        (
            "Offset error",
            format!("{} {unit}", fmt_opt(analysis.offset_error, 4)),
        ),
        (
            "Gain error",
            format!("{} %", fmt_opt(analysis.gain_error_pct, 2)),
        ),
        (
            "Noise RMS",
            format!("{} {unit}", fmt_opt(analysis.noise_rms, 4)),
        ),
        (
            "Amplitude (meas / exp)",
            format!(
                "{} / {} {unit}",
                fmt_opt(analysis.measured_amplitude, 4),
                fmt_opt(analysis.expected_amplitude, 4)
            ),
        ),
        (
            "Frequency (meas / exp)",
            format!(
                "{} / {} Hz",
                fmt_opt(analysis.measured_frequency_hz, 3),
                fmt_opt(analysis.expected_frequency_hz, 3)
            ),
        ),
    ];
    rsx! {
        dl { style: "display:grid; grid-template-columns:auto 1fr; gap:2px 10px; margin:0; font-size:12px;",
            for (name, value) in rows {
                dt { style: "color:{theme.text_secondary};", "{name}" }
                dd { style: "margin:0; font-variant-numeric:tabular-nums;", "{value}" }
            }
        }
    }
}

#[component]
pub(super) fn SweepReportView(theme: ThemeConfig, report: SweepReport, unit: String) -> Element {
    let (border, background, text, verdict) = if report.pass {
        (
            theme.info_accent.clone(),
            theme.info_background.clone(),
            theme.success_text.clone(),
            "SWEEP PASSED",
        )
    } else {
        (
            theme.error_border.clone(),
            theme.error_background.clone(),
            theme.error_text.clone(),
            "SWEEP FAILED",
        )
    };
    let cell = format!(
        "padding:4px 6px; border-bottom:1px solid {}; text-align:right; font-variant-numeric:tabular-nums;",
        theme.border_soft
    );
    let head = format!(
        "padding:4px 6px; border-bottom:1px solid {}; text-align:right; color:{};",
        theme.border, theme.text_secondary
    );
    rsx! {
        div { style: "display:flex; flex-direction:column; gap:8px;",
            div { role: "status", style: "padding:10px; border-radius:8px; border:2px solid {border}; background:{background}; color:{text}; font-weight:700;",
                "{verdict}"
                span { style: "font-weight:400; margin-left:8px;",
                    "offset {fmt_opt(report.offset_error, 4)} {unit} · gain {fmt_opt(report.gain_error_pct, 2)} % · nonlinearity {fmt_opt(report.max_nonlinearity_pct_fs, 3)} % FS · noise {fmt_opt(report.noise_rms, 4)} {unit}"
                }
            }
            div { style: "overflow-x:auto;",
                table { style: "border-collapse:collapse; font-size:12px; min-width:100%;",
                    thead { tr {
                        th { style: "{head} text-align:left;", "Check" }
                        th { style: "{head}", "Value" }
                        th { style: "{head}", "Limit" }
                        th { style: "{head}", "Result" }
                    } }
                    tbody {
                        for check in report.checks.iter() {
                            tr {
                                td { style: "{cell} text-align:left;", "{check.name}" }
                                td { style: "{cell}", "{fmt_opt(check.value, 4)}" }
                                td { style: "{cell}", "{fmt_opt(check.limit, 4)}" }
                                td { style: if check.pass { format!("{cell} color:{}; font-weight:700;", theme.success_text) } else { format!("{cell} color:{}; font-weight:700;", theme.error_text) },
                                    if check.pass { "pass" } else { "FAIL" } }
                            }
                        }
                    }
                }
            }
            div { style: "overflow-x:auto;",
                table { style: "border-collapse:collapse; font-size:12px; min-width:100%;",
                    thead { tr {
                        th { style: "{head}", "DAC pin (V)" }
                        th { style: "{head}", "Expected ({unit})" }
                        th { style: "{head}", "Measured mean" }
                        th { style: "{head}", "Std" }
                        th { style: "{head}", "Readback (V)" }
                        th { style: "{head}", "Samples" }
                    } }
                    tbody {
                        for point in report.points.iter() {
                            tr {
                                td { style: "{cell}", "{fmt_opt(point.dac_pin_v, 3)}" }
                                td { style: "{cell}", "{fmt_opt(point.expected, 4)}" }
                                td { style: "{cell}", "{fmt_opt(point.measured_mean, 4)}" }
                                td { style: "{cell}", "{fmt_opt(point.measured_std, 4)}" }
                                td { style: "{cell}", "{fmt_opt(point.readback_v, 3)}" }
                                td { style: "{cell}", "{point.samples}" }
                            }
                        }
                    }
                }
            }
            if !report.frequency_points.is_empty() {
                div { style: "overflow-x:auto;",
                    table { style: "border-collapse:collapse; font-size:12px; min-width:100%;",
                        thead { tr {
                            th { style: "{head}", "Frequency (Hz)" }
                            th { style: "{head}", "Expected amplitude ({unit})" }
                            th { style: "{head}", "Measured amplitude" }
                            th { style: "{head}", "Gain (dB)" }
                            th { style: "{head}", "Samples" }
                        } }
                        tbody {
                            for point in report.frequency_points.iter() {
                                tr {
                                    td { style: "{cell}", "{fmt_opt(point.frequency_hz, 4)}" }
                                    td { style: "{cell}", "{fmt_opt(point.expected_amplitude, 4)}" }
                                    td { style: "{cell}", "{fmt_opt(point.measured_amplitude, 4)}" }
                                    td { style: "{cell}", "{fmt_opt(point.gain_db, 2)}" }
                                    td { style: "{cell}", "{point.samples}" }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(path) = report.saved_path.as_ref() {
                span { style: "font-size:12px; color:{theme.text_secondary};", "Saved: {path}" }
            }
        }
    }
}

/// The graph readout of the validation plot: measured and expected samples,
/// timed from the last one (the plot's "last N s").
fn validation_readout(
    series: &crate::telemetry_dashboard::boards::daq_dac_model::ValidationSeries,
    (y_min, y_max): (f64, f64),
    unit: &str,
) -> crate::telemetry_dashboard::graph_readout::ReadoutSource {
    use crate::telemetry_dashboard::graph_readout::{
        ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    };
    let (Some(&t0), Some(&t1)) = (series.t_ms.first(), series.t_ms.last()) else {
        return ReadoutSource::of(StaticReadout {
            x_label: String::new(),
            x_format: XFormat::Seconds,
            series: Vec::new(),
        });
    };
    let span_s = ((t1 - t0) / 1000.0).max(0.001);
    let line =
        |label: &str, values: &[Option<f64>], color: &str| {
            ReadoutSeries::new(label, unit, color).with_linear(
                series.t_ms.iter().zip(values).filter_map(|(t, v)| {
                    v.filter(|v| v.is_finite()).map(|v| ((t - t1) / 1000.0, v))
                }),
                (-span_s, 0.0, y_min, y_max),
            )
        };
    ReadoutSource::of(StaticReadout {
        x_label: "Time from last sample".to_string(),
        x_format: XFormat::Seconds,
        series: vec![
            line("Measured", &series.measured, series_color(0)),
            line("Expected", &series.expected, series_color(1)),
        ],
    })
}

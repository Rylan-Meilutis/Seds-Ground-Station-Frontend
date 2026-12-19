//! Custom waveform table editor and the waveform preview.
use super::*;

#[component]
pub(super) fn CustomEditor(
    theme: ThemeConfig,
    index: usize,
    drafts: Signal<[ConfigDraft; 2]>,
    disabled: bool,
) -> Element {
    let mut drafts = drafts;
    let mut file_message = use_signal(String::new);
    let custom = drafts.read()[index].custom.clone();
    let field = field_style(&theme);
    rsx! {
        div { style: "display:flex; flex-direction:column; gap:6px; padding:8px; border:1px dashed {theme.border}; border-radius:6px;",
            p { style: "margin:0; font-size:12px; color:{theme.text_secondary};",
                "A custom shape is normalized to −1..1 over one period. The amplitude, offset, phase and frequency above scale and time it on the DAQ: output = offset + amplitude × f(x + phase). Changing them needs no new upload."
            }
            label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                "Source"
                select { style: "{field}", disabled,
                    value: if custom.kind == CustomKind::Wav { "wav" } else { "expression" },
                    onchange: move |event| {
                        drafts.write()[index].custom.kind = if event.value() == "wav" { CustomKind::Wav } else { CustomKind::Expression };
                    },
                    option { value: "expression", selected: custom.kind == CustomKind::Expression, "Equation f(x)" }
                    option { value: "wav", selected: custom.kind == CustomKind::Wav, "WAV file (audio)" }
                }
            }
            if custom.kind == CustomKind::Expression {
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "f(x), x in [0, 1); returns −1..1"
                    textarea { style: "{field} font-family:monospace; min-height:56px;", disabled, maxlength: "512",
                        spellcheck: "false", "aria-label": "Waveform equation",
                        value: "{custom.expression}",
                        oninput: move |event| { drafts.write()[index].custom.expression = event.value(); } }
                }
                span { style: "font-size:11px; color:{theme.text_muted};",
                    "Variables: x (0..1), t = x/f (s), n, N, T, f, fs. Constants: pi, tau, e. Functions: sin cos tan asin acos atan atan2 sinh cosh tanh abs sign sqrt exp log ln log10 log2 floor ceil round trunc frac mod pow min max clamp step. Operators: + − * / % ^. An equation of t is re-sampled and re-uploaded when the frequency changes."
                }
            } else {
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "WAV file (PCM or float, at most 1 MiB; a short clip)"
                    input { r#type: "file", accept: ".wav,audio/wav,audio/x-wav", disabled, "aria-label": "Open WAV file",
                        onchange: move |event| {
                            let Some(file) = event.files().first().cloned() else { return; };
                            spawn(async move {
                                let name = file.name();
                                let result = async {
                                    if file.size() > WAV_MAX_BYTES as u64 {
                                        return Err(format!("{name} is larger than 1 MiB."));
                                    }
                                    let bytes = file.read_bytes().await.map_err(|e| e.to_string())?;
                                    wav_to_base64(&bytes, WAV_MAX_BYTES)
                                }.await;
                                match result {
                                    Ok(data) => {
                                        let mut all = drafts.write();
                                        all[index].custom.wav_base64 = data;
                                        all[index].custom.wav_name = name.clone();
                                        file_message.set(format!("Loaded {name}."));
                                    }
                                    Err(error) => file_message.set(error),
                                }
                            });
                        } }
                }
                if !custom.wav_name.is_empty() {
                    span { style: "font-size:12px;", "File: {custom.wav_name}" }
                }
                div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 130px), 1fr)); gap:6px;",
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Playback rate (S/s)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            min: "1",
                            max: "200000",
                            input_style: "{field}",
                            disabled: disabled,
                            placeholder: "file rate",
                            value: "{custom.wav_rate}",
                            // Blank: the file's own rate.,
                            optional: true,
                            oninput: move |raw: String| { drafts.write()[index].custom.wav_rate = raw; },
                        }
                    }
                    label { style: "display:flex; align-items:center; gap:6px; font-size:12px;",
                        input { r#type: "checkbox", disabled, checked: custom.wav_normalize,
                            onchange: move |event| { drafts.write()[index].custom.wav_normalize = event.checked(); } }
                        "Normalize to peak"
                    }
                }
            }
            label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px; max-width:200px;",
                "Shape samples (16–512, blank = auto)"
                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                    step: "2",
                    min: "16",
                    max: "512",
                    input_style: "{field}",
                    disabled: disabled,
                    value: "{custom.samples}",
                    // Blank: automatic.,
                    optional: true,
                    integer: true,
                    oninput: move |raw: String| { drafts.write()[index].custom.samples = raw; },
                }
            }
            if !file_message().is_empty() {
                span { role: "status", style: "font-size:12px;", "{file_message}" }
            }
        }
    }
}

#[component]
pub(super) fn PreviewBox(
    theme: ThemeConfig,
    preview: Option<Result<Preview, String>>,
    connector_range: Option<[f64; 2]>,
    audio_message: Signal<String>,
    chirp_stop: Option<f64>,
) -> Element {
    let mut audio_message = audio_message;
    let zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    let range = connector_range.unwrap_or([0.1, 2.0]);
    let Some(preview) = preview else {
        return rsx! { span { style: "font-size:12px; color:{theme.text_muted};", "Preview loading…" } };
    };
    let preview = match preview {
        Ok(p) => p,
        Err(error) => {
            return rsx! {
                p { role: "alert", style: "margin:0; font-size:12px; color:{theme.error_text};", "Preview: {error}" }
            };
        }
    };
    let plot = preview_plot(&preview.connector_v, range, PLOT_W, 120.0, 6.0);
    let plot_box =
        crate::telemetry_dashboard::graph_readout::PlotBox::new(6.0, 6.0, PLOT_W - 12.0, 108.0);
    let readout = achieved_text(&preview);
    let upload = match preview.upload_needed {
        Some(true) => Some(format!(
            "Starting uploads this shape (CRC {}) first.",
            preview.shape_crc.clone().unwrap_or_default()
        )),
        Some(false) => {
            Some("The DAQ already holds this shape: starting only re-scales it.".to_string())
        }
        None => None,
    };
    let stroke = series_color(0);
    let for_audio = preview.clone();
    rsx! {
        div { style: "display:flex; flex-direction:column; gap:4px;",
            if let Some(plot) = plot {
                div { class: "gs26-readout-host",
                svg { view_box: "0 0 {PLOT_W} 120", width: "100%", style: "display:block; max-width:100%; background:{theme.panel_background}; border-radius:6px;",
                    role: "img", "aria-label": "Preview of two periods at the P10 connector",
                    {crate::telemetry_dashboard::graph_readout::plot_rect(plot_box)}
                    {zoom.clip(plot_box)}
                    line { x1: "0", x2: "{PLOT_W}", y1: "{plot.lo_y}", y2: "{plot.lo_y}", stroke: "{theme.border}", "stroke-dasharray": "4 4" }
                    line { x1: "0", x2: "{PLOT_W}", y1: "{plot.hi_y}", y2: "{plot.hi_y}", stroke: "{theme.border}", "stroke-dasharray": "4 4" }
                    g { clip_path: "{zoom.clip_url()}",
                        path { d: "{plot.path}", fill: "none", stroke: "{stroke}", "stroke-width": "1.5", transform: "{zoom.stretch(plot_box)}", vector_effect: "non-scaling-stroke" }
                    }
                }
                crate::telemetry_dashboard::graph_readout::GraphReadout { source: preview_readout(&preview.connector_v, (plot.y_min, plot.y_max), stroke).within(zoom.fractions()) }
                crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "", label: "Preview at the P10 connector", view: zoom, domain: (0.0, 1.0) }
                }
                span { style: "font-size:11px; color:{theme.text_muted};",
                    "Two periods at P10, {plot.y_min:.2} to {plot.y_max:.2} V; dashed lines: reachable {range[0]:.1} to {range[1]:.1} V."
                }
            }
            span { role: "status", style: "font-size:13px;", "{readout} · table CRC {preview.table_crc}" }
            if let Some(duty) = preview.duty_achieved_pct {
                span { style: "font-size:12px;", "Achieved duty {duty:.2} %" }
            }
            if let Some(text) = upload {
                span { style: "font-size:12px; color:{theme.text_secondary};", "{text}" }
            }
            if let Some(text) = clamped_text(&preview.clamped) {
                span { style: "font-size:12px; color:{theme.warning_text};", "GS {text}." }
            }
            for warning in preview.warnings.iter() {
                span { style: "font-size:12px; color:{theme.warning_text};", "{warning}" }
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap; align-items:center;",
                button { r#type: "button", style: "{button_style(&theme)}",
                    disabled: preview.waveform == "dc" || preview.connector_v.is_empty(),
                    onclick: move |_| {
                        match audio_preview(&for_audio, chirp_stop, 2.0) {
                            Some(audio) => {
                                let note = audio_note(&audio);
                                let script = play_script(&audio);
                                spawn(async move {
                                    let result = document::eval(&script).join::<String>().await;
                                    audio_message.set(match result {
                                        Ok(r) if r == "ok" => note,
                                        Ok(r) => r,
                                        Err(e) => format!("Audio preview failed: {e}"),
                                    });
                                });
                            }
                            None => audio_message.set("Nothing to play.".into()),
                        }
                    },
                    "Listen (2 s)"
                }
                button { r#type: "button", style: "{button_style(&theme)}",
                    onclick: move |_| { document::eval(STOP_AUDIO_SCRIPT); audio_message.set(String::new()); },
                    "Stop sound"
                }
                if !audio_message().is_empty() {
                    span { role: "status", style: "font-size:12px;", "{audio_message}" }
                }
            }
        }
    }
}

/// The graph readout of the preview: each held table value of the two
/// periods by its table entry (the station's timing differs by waveform).
fn preview_readout(
    table: &[f64],
    (y_min, y_max): (f64, f64),
    color: &str,
) -> crate::telemetry_dashboard::graph_readout::ReadoutSource {
    use crate::telemetry_dashboard::graph_readout::{
        ReadoutPoint, ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    };
    let n = table.len() * 2;
    let span = if y_max > y_min { y_max - y_min } else { 1.0 };
    let points = (0..n)
        .map(|i| {
            let value = table[i % table.len()];
            ReadoutPoint {
                fx: (i as f64 + 0.5) / n as f64,
                fy: 1.0 - (value - y_min) / span,
                x: (i % table.len() + 1) as f64,
                y: value,
            }
        })
        .collect();
    ReadoutSource::of(StaticReadout {
        x_label: "Table entry".to_string(),
        x_format: XFormat::Unit(String::new()),
        series: vec![ReadoutSeries {
            points,
            ..ReadoutSeries::new("At P10", "V", color)
        }],
    })
}

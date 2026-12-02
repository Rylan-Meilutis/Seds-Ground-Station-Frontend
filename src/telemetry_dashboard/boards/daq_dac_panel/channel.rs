//! One DAC channel's card.
use super::*;

#[component]
pub(super) fn ChannelCard(
    theme: ThemeConfig,
    index: usize,
    channel: Option<DacChannel>,
    connector_range: Option<[f64; 2]>,
    upload: Option<DacUpload>,
    drafts: Signal<[ConfigDraft; 2]>,
    enable_block: Option<String>,
    disable_block: Option<String>,
) -> Element {
    let mut drafts = drafts;
    let mut preview = use_signal(|| None::<Result<Preview, String>>);
    let mut preview_gen = use_signal(|| 0_u64);
    let audio_message = use_signal(String::new);
    // Debounced GS preview of the current draft: the exact table, achieved
    // frequency and warnings, before anything is sent to the DAQ.
    use_effect(move || {
        let draft = drafts.read()[index].clone();
        let generation = *preview_gen.peek() + 1;
        preview_gen.set(generation);
        match config_body(index as u8, &draft) {
            Err(error) => preview.set(Some(Err(error))),
            Ok(body) => {
                spawn(async move {
                    sleep_ms(400).await;
                    if *preview_gen.peek() != generation {
                        return;
                    }
                    post_json("/api/daq/dac/preview", body, move |result| {
                        if *preview_gen.peek() == generation {
                            preview.set(Some(result.and_then(|v| {
                                serde_json::from_value::<Preview>(v).map_err(|e| e.to_string())
                            })));
                        }
                    });
                });
            }
        }
    });
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let draft = drafts.read()[index].clone();
    let fields = draft.waveform.fields();
    let channel_id = index as u8;
    let label = channel_label(channel.as_slice(), index);
    let active = channel.as_ref().is_some_and(|c| c.active);
    let hint = range_hint(&draft, connector_range);
    let field = field_style(&theme);
    let set = move |apply: fn(&mut ConfigDraft, String)| {
        move |raw: String| {
            let mut drafts = drafts;
            let mut all = drafts.write();
            apply(&mut all[index], raw);
        }
    };
    let enable_disabled = enable_block.is_some() || busy();
    let applied = channel.clone().unwrap_or_default();
    let applied_wave = Waveform::from_wire(&applied.waveform);
    let card_border = if active {
        theme.error_border.clone()
    } else {
        theme.border.clone()
    };
    rsx! {
        div { style: "padding:10px; border-radius:8px; border:1px solid {card_border}; background:{theme.panel_background_alt}; display:flex; flex-direction:column; gap:8px; min-width:0;",
            div { style: "display:flex; justify-content:space-between; gap:8px; flex-wrap:wrap;",
                strong { "{label}" }
                if active {
                    span { style: "color:{theme.error_text}; font-weight:700;", "ACTIVE" }
                } else {
                    span { style: "color:{theme.text_secondary};", "off" }
                }
            }
            if channel.is_some() {
                dl { style: "display:grid; grid-template-columns:auto 1fr; gap:2px 10px; margin:0; font-size:12px; color:{theme.text_secondary};",
                    dt { "Applied" }
                    dd { style: "margin:0;",
                        {
                            let wave = applied_wave.map(Waveform::label).unwrap_or(applied.waveform.as_str());
                            let detail = match applied_wave {
                                Some(Waveform::Dc) | None => format!("{wave} {:.3} V", applied.offset_v),
                                Some(Waveform::Staircase) => format!("{wave} {:.3} ± {:.3} V, {} steps × {} ms", applied.offset_v, applied.amplitude_v, applied.steps, applied.dwell_ms),
                                Some(_) => format!("{wave} {:.3} ± {:.3} V at {:.3} Hz", applied.offset_v, applied.amplitude_v, applied.frequency_hz),
                            };
                            rsx! { "{detail}" }
                        }
                    }
                    if applied.samples > 0 {
                        dt { "Table" }
                        dd { style: "margin:0;",
                            {
                                let rate = if applied.update_hz > 0.0 { format!(" at {:.4} kS/s", applied.update_hz / 1000.0) } else { String::new() };
                                let check = match applied.table_crc_ok {
                                    Some(true) => " ✓ matches the GS",
                                    Some(false) => " ✗ differs from the GS",
                                    None => "",
                                };
                                rsx! { "{applied.samples} samples{rate} · CRC {applied.table_crc}{check}" }
                            }
                        }
                    }
                    dt { "Output / readback" }
                    dd { style: "margin:0;", "{fmt_opt(applied.output_v, 3)} V / {fmt_opt(applied.readback_v, 3)} V" }
                    dt { "Last result" }
                    dd { style: "margin:0;", "{result_text(&applied.last_result)}" }
                    dt { "Last off reason" }
                    dd { style: "margin:0;", "{disable_reason_text(&applied.disable_reason)}" }
                    dt { "Sequence" }
                    dd { style: "margin:0;", "{applied.sequence}" }
                }
                if let Some(text) = clamped_text(&applied.clamped) {
                    span { role: "status", style: "font-size:12px; color:{theme.warning_text};", "{text}" }
                }
            } else {
                span { style: "font-size:12px; color:{theme.text_muted};", "Not reported by the DAQ yet." }
            }
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 130px), 1fr)); gap:6px;",
                label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                    "Waveform"
                    select { style: "{field}", disabled: enable_disabled,
                        value: "{draft.waveform.wire()}",
                        onchange: move |event| {
                            if let Some(w) = Waveform::from_wire(&event.value()) {
                                drafts.write()[index].waveform = w;
                            }
                        },
                        for w in Waveform::ALL {
                            option { value: "{w.wire()}", selected: w == draft.waveform, "{w.label()}" }
                        }
                    }
                }
                if fields.offset {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        if draft.waveform == Waveform::Dc { "Level (V)" } else { "Offset / centre (V)" }
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.offset_v}",
                            oninput: set(|d, v| d.offset_v = v),
                        }
                    }
                }
                if fields.amplitude {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Amplitude, peak (V)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            min: "0",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.amplitude_v}",
                            oninput: set(|d, v| d.amplitude_v = v),
                        }
                    }
                }
                if fields.frequency {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "{draft.waveform.frequency_label()}"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            min: "0.01",
                            max: "{draft.waveform.frequency_max()}",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            placeholder: if fields.custom && draft.custom.kind == CustomKind::Wav { "from playback rate" } else { "" },
                            value: "{draft.frequency_hz}",
                            // A WAV plays at its own rate when left blank.,
                            optional: fields.custom && draft.custom.kind == CustomKind::Wav,
                            oninput: set(|d, v| d.frequency_hz = v),
                        }
                    }
                }
                if fields.steps {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Steps (2–256)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "1",
                            min: "2",
                            max: "256",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.steps}",
                            integer: true,
                            oninput: set(|d, v| d.steps = v),
                        }
                    }
                }
                if fields.dwell {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Dwell per step (ms)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "1",
                            min: "10",
                            max: "20000",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.dwell_ms}",
                            integer: true,
                            oninput: set(|d, v| d.dwell_ms = v),
                        }
                    }
                }
                if fields.phase {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Start phase (°)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.phase_deg}",
                            oninput: set(|d, v| d.phase_deg = v),
                        }
                    }
                }
                if fields.duty {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Duty, high (%)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            min: "1",
                            max: "99",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.duty_pct}",
                            oninput: set(|d, v| d.duty_pct = v),
                        }
                    }
                }
                if fields.ramp {
                    label { style: "display:flex; align-items:center; gap:6px; font-size:12px;",
                        input { r#type: "checkbox", disabled: enable_disabled, checked: draft.ramp_down,
                            onchange: move |event| { drafts.write()[index].ramp_down = event.checked(); } }
                        "Ramp down"
                    }
                }
                if fields.chirp {
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Stop frequency (Hz)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            min: "0.01",
                            max: "10000",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.frequency_stop_hz}",
                            oninput: set(|d, v| d.frequency_stop_hz = v),
                        }
                    }
                    label { style: "display:flex; flex-direction:column; gap:2px; font-size:12px;",
                        "Sweep time (s)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            step: "any",
                            min: "0.1",
                            max: "600",
                            input_style: "{field}",
                            disabled: enable_disabled,
                            value: "{draft.sweep_s}",
                            oninput: set(|d, v| d.sweep_s = v),
                        }
                    }
                    label { style: "display:flex; align-items:center; gap:6px; font-size:12px;",
                        input { r#type: "checkbox", disabled: enable_disabled, checked: draft.log_sweep,
                            onchange: move |event| { drafts.write()[index].log_sweep = event.checked(); } }
                        "Logarithmic sweep"
                    }
                }
            }
            if fields.custom {
                CustomEditor { theme: theme.clone(), index, drafts, disabled: enable_disabled }
            }
            PreviewBox {
                theme: theme.clone(),
                preview: preview(),
                connector_range,
                audio_message,
                chirp_stop: draft.frequency_stop_hz.trim().parse::<f64>().ok().filter(|_| draft.waveform == Waveform::Chirp),
            }
            if let Some(u) = upload.filter(|u| !u.state.is_empty() && u.state != "idle") {
                span { role: "status", style: "font-size:12px; color:{theme.text_secondary};",
                    {
                        let crc = u.shape_crc.clone().unwrap_or_default();
                        let text = match u.state.as_str() {
                            "running" => format!("Uploading shape {crc}: {} of {} chunks confirmed ({}){}.", u.chunks_confirmed, u.chunk_count,
                                u.phase.clone().unwrap_or_default(), if u.resent_chunks > 0 { format!(", {} resent", u.resent_chunks) } else { String::new() }),
                            _ => u.message.clone().unwrap_or_else(|| format!("Upload {}", u.state)),
                        };
                        rsx! { "{text}" }
                    }
                }
            }
            if let Some(hint) = hint {
                span { style: "font-size:12px; color:{theme.warning_text};", "{hint}" }
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                button { r#type: "button", style: "{button_style(&theme)}", disabled: enable_disabled,
                    onclick: move |_| {
                        if busy() { return; }
                        let body = match config_body(channel_id, &drafts.peek()[index]) {
                            Ok(body) => body,
                            Err(error) => { message.set(error); return; }
                        };
                        busy.set(true);
                        message.set("Sending configuration…".into());
                        post_json("/api/daq/dac/config", body, move |result| {
                            message.set(match result {
                                Ok(reply) => {
                                    let mut text = reply.get("message").and_then(Value::as_str)
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| "Configuration accepted; the GS keeps it alive.".into());
                                    let clamped: Vec<String> = reply.get("clamped").and_then(Value::as_array)
                                        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                                        .unwrap_or_default();
                                    if let Some(c) = clamped_text(&clamped) {
                                        text = format!("{text} GS {c}.");
                                    }
                                    text
                                }
                                Err(error) => format!("Refused: {error}"),
                            });
                            busy.set(false);
                        });
                    },
                    if active { "Apply" } else { "Enable output" }
                }
                button { r#type: "button", style: "{danger_button_style(&theme)}", disabled: disable_block.is_some(),
                    onclick: move |_| {
                        message.set("Disabling…".into());
                        post_json("/api/daq/dac/disable", disable_body(Some(channel_id)), move |result| {
                            message.set(match result {
                                Ok(_) => "Disable sent.".into(),
                                Err(error) => format!("Disable failed: {error}"),
                            });
                        });
                    },
                    "Disable"
                }
            }
            if let Some(reason) = &disable_block {
                span { style: "font-size:12px; color:{theme.text_secondary};", "Disable unavailable: {reason}" }
            }
            if !message().is_empty() {
                span { role: "status", style: "font-size:13px;", "{message}" }
            }
        }
    }
}

pub(super) fn input_summary(input: &DacInput) -> String {
    let unit = if input.unit.is_empty() {
        "V"
    } else {
        input.unit.as_str()
    };
    let range = input
        .valid_range
        .map(|[lo, hi]| format!("Valid {lo} to {hi} {unit}"))
        .unwrap_or_else(|| "Valid range not reported".into());
    let rate = input
        .stream_hz
        .map(|hz| format!(" · stream about {hz} Hz"))
        .unwrap_or_default();
    format!("{range}{rate}")
}

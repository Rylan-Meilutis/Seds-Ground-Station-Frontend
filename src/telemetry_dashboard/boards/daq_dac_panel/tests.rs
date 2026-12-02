use super::*;

fn status() -> DacStatus {
    serde_json::from_value(serde_json::json!({
        "allowed": false, "refusal": "Flight state is Fill; DAC output is allowed only in Startup or Idle.",
        "flight_state": "Fill", "daq_flight_state": 3, "status_age_ms": 420, "status_fresh": true,
        "any_active": true, "buffer_gain": 2.0, "dac_pin_range_v": [0.05, 1.0], "connector_range_v": [0.1, 2.0],
        "channels": [{"channel": 0, "label": "OUT1 -> P10 pin 5 (PA5, DAC1 OUT2)", "active": true, "waveform": "staircase", "amplitude_v": 1.0,
            "offset_v": 2.0, "steps": 8, "dwell_ms": 500, "clamped": ["dwell"], "output_v": 2.5,
            "readback_v": 2.49, "last_result": "ok", "disable_reason": "none", "sequence": 17}],
        "inputs": [{"id": "loadcell_kg50", "label": "50 kg AMP2 (P8)", "unit": "V",
            "valid_range": [0.0, 2.4], "stream_hz": 40.0, "needs_attenuator": true,
            "model": "reported = 0.600 + 100.9 x V_in"}]
    }))
    .unwrap()
}

fn render(root: fn() -> Element) -> String {
    let mut dom = VirtualDom::new(root);
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn active_banner_and_refusal_render_with_disable_still_enabled() {
    let html = render(|| {
        let state = status();
        let message = use_signal(String::new);
        let block = enable_block_reason(Some(&state), true, false);
        rsx! {
            ActiveBanner { theme: ThemeConfig::default(), channels: state.channels.clone(), disable_block: None, message }
            StatusSummary { theme: ThemeConfig::default(), state, enable_block: block }
        }
    });
    assert!(html.contains("DAC OUTPUT ACTIVE"));
    assert!(
        html.contains("OUT1 -&#62; P10 pin 5 (PA5, DAC1 OUT2): Staircase"),
        "{html}"
    );
    assert!(html.contains("Flight state is Fill"));
    assert!(
        html.contains("Reachable at P10: 0.10 to 2.00 V (DAC pin 0.05 to 1.00 V"),
        "{html}"
    );
    assert!(html.contains("DAQ status 0.4 s old"));
    let disable = html.split("Disable all outputs").next().unwrap();
    assert!(
        !disable
            .rsplit("<button")
            .next()
            .unwrap()
            .contains("disabled")
    );
}

#[test]
fn refused_channel_greys_enable_and_shows_only_staircase_fields() {
    let html = render(|| {
        let state = status();
        let mut drafts = use_signal(|| [ConfigDraft::default(), ConfigDraft::default()]);
        use_hook(|| drafts.write()[0] = ConfigDraft::from_channel(&state.channels[0]));
        rsx! {
            ChannelCard {
                theme: ThemeConfig::default(), index: 0, channel: state.channels[0].clone(),
                connector_range: state.connector_range_v, upload: None, drafts,
                enable_block: enable_block_reason(Some(&state), true, false), disable_block: None,
            }
        }
    });
    assert!(html.contains("Steps (2–256)") && html.contains("Dwell per step"));
    assert!(!html.contains("Frequency (Hz)"));
    assert!(html.contains("Clamped: dwell"));
    let apply = html.split(">Apply<").next().unwrap();
    assert!(apply.rsplit("<button").next().unwrap().contains("disabled"));
    let disable = html.split(">Disable<").next().unwrap();
    assert!(
        !disable
            .rsplit("<button")
            .next()
            .unwrap()
            .contains("disabled")
    );
}

#[test]
fn load_cell_target_shows_polarity_attenuator_warning_plot_and_report() {
    let html = render(|| {
        let state = status();
        let target = use_signal(|| "loadcell_kg50".to_string());
        let val_channel = use_signal(|| 0_u8);
        let attenuation = use_signal(|| "0.01".to_string());
        let polarity = use_signal(|| Polarity::SMinus);
        let validation: Validation = serde_json::from_value(serde_json::json!({
            "target": "loadcell_kg50", "channel": 0, "attenuation": 0.01,
            "warnings": ["Frequency 20 Hz is above a quarter of the 40 Hz stream rate."],
            "series": {"t_ms": [0, 500, 1000], "measured": [0.6, 0.7, null], "expected": [0.6, 0.71, 0.8]},
            "analysis": {"samples": 3, "offset_error": 0.003, "gain_error_pct": null, "noise_rms": 0.001}
        }))
        .unwrap();
        let sweep: SweepStatus = serde_json::from_value(serde_json::json!({
            "state": "done", "progress": {"step": 11, "steps": 11},
            "report": {"points": [{"dac_pin_v": 0.3, "expected": 0.6, "measured_mean": 0.601,
                "measured_std": 0.001, "readback_v": 0.299, "samples": 10}],
                "checks": [{"name": "gain", "value": 2.0, "limit": 1.0, "pass": false}],
                "pass": false, "saved_path": "recordings/r/daq_dac_sweep_1.json"}
        }))
        .unwrap();
        rsx! {
            ValidationSection {
                theme: ThemeConfig::default(), inputs: state.inputs.clone(),
                validation: Some(validation), validation_error: None, sweep: Some(sweep),
                channel_labels: vec!["OUT1 -> P10 pin 5 (PA5, DAC1 OUT2)".to_string(), "DAC channel 1".to_string()],
                target, val_channel, attenuation, polarity,
                enable_block: None, disable_block: None,
            }
        }
    });
    // The channel picker shows the station's labels verbatim.
    assert!(
        html.contains("OUT1 -&#62; P10 pin 5 (PA5, DAC1 OUT2)"),
        "{html}"
    );
    assert!(html.contains("Load-cell wiring"));
    assert!(html.contains("needs an external attenuator"));
    assert!(html.contains("Valid 0 to 2.4 V · stream about 40 Hz"));
    assert!(html.contains("reported = 0.600 + 100.9 x V_in"));
    assert!(html.contains("<path"));
    assert!(html.contains("above a quarter"));
    assert!(html.contains("SWEEP FAILED") && html.contains("FAIL"));
    assert!(html.contains("recordings/r/daq_dac_sweep_1.json"));
}

#[test]
fn custom_waveform_shows_the_equation_editor_preview_and_upload_progress() {
    let html = render(|| {
        let state = status();
        let mut drafts = use_signal(|| [ConfigDraft::default(), ConfigDraft::default()]);
        use_hook(|| drafts.write()[0].waveform = Waveform::Arbitrary);
        rsx! {
            ChannelCard {
                theme: ThemeConfig::default(), index: 0, channel: state.channels[0].clone(),
                connector_range: state.connector_range_v,
                upload: Some(DacUpload { state: "running".into(), channel: Some(0), phase: Some("repair".into()),
                    chunks_confirmed: 10, chunk_count: 16, resent_chunks: 2, shape_crc: Some("79119F9E".into()), message: None }),
                drafts,
                enable_block: None, disable_block: None,
            }
        }
    });
    assert!(html.contains("f(x), x in [0, 1); returns −1..1"));
    assert!(html.contains("0.8*sin(2*pi*x)"));
    assert!(html.contains("Frequency, periods/s (Hz)") && html.contains("Start phase"));
    assert!(html.contains("Amplitude, peak (V)"));
    assert!(
        html.contains("Uploading shape 79119F9E: 10 of 16 chunks confirmed (repair), 2 resent.")
    );
    assert!(html.contains("Preview loading"));
    assert!(!html.contains("Duty, high"));
}

#[test]
fn preview_box_shows_readout_plot_warnings_and_listen() {
    let html = render(|| {
        let preview: Preview = serde_json::from_value(serde_json::json!({
            "waveform": "arbitrary", "samples": 4, "update_hz": 400.0, "frequency_hz": 100.0,
            "requested_frequency_hz": 100.0, "frequency_error_ppm": 0.0, "table_crc": "A7B93781",
            "shape_crc": "79119F9E", "upload_needed": true, "connector_v": [2.0, 3.0, 2.0, 1.0],
            "clamped": ["frequency"], "warnings": ["3 of 4 shape samples were outside the normalized -1..1 range and were clipped."]
        })).unwrap();
        let audio = use_signal(String::new);
        rsx! { PreviewBox { theme: ThemeConfig::default(), preview: Some(Ok(preview.clone())), connector_range: Some([0.1, 2.0]), audio_message: audio, chirp_stop: None } }
    });
    assert!(html.contains(
        "Achieved 100 Hz (+0.0 ppm) · 4 samples/period at 0.4000 kS/s · table CRC A7B93781"
    ));
    assert!(html.contains("Starting uploads this shape (CRC 79119F9E) first."));
    assert!(html.contains("clipped") && html.contains("GS Clamped: frequency"));
    assert!(html.contains("<path") && html.contains("Listen (2 s)"));
    let err = render(|| {
        let audio = use_signal(String::new);
        rsx! { PreviewBox { theme: ThemeConfig::default(), preview: Some(Err("Unknown function \"os\" (at character 10)".into())), connector_range: None, audio_message: audio, chirp_stop: None } }
    });
    assert!(err.contains("Preview: Unknown function"));
}

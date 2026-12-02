use super::*;

const STATUS: &str = r#"{
      "allowed": false,
      "refusal": "Flight state is Fill; DAC output is allowed only in Startup or Idle.",
      "flight_state": "Fill", "daq_flight_state": 3, "status_age_ms": 420, "status_fresh": true,
      "any_active": true, "buffer_gain": 2.0, "dac_pin_range_v": [0.05, 1.0],
      "connector_range_v": [0.1, 2.0],
      "channels": [{"channel": 0, "label": "OUT1 -> P10 pin 5 (PA5, DAC1 OUT2)",
        "desired": {"channel": 0, "waveform": "sine", "amplitude_v": 1.0, "offset_v": 2.0,
                    "frequency_hz": 0.5, "steps": 8, "dwell_ms": 1000},
        "active": true, "waveform": "sine", "amplitude_v": 1.0, "offset_v": 2.0,
        "frequency_hz": 0.5, "steps": 0, "dwell_ms": 0, "clamped": ["frequency"],
        "output_v": 2.5, "readback_v": null, "last_result": "ok",
        "disable_reason": "none", "sequence": 17}],
      "inputs": [{"id": "mcp_ch2", "label": "MCP CH2 (P6 pin 3)", "unit": "V",
        "valid_range": [0.0, 2.4], "stream_hz": 4.0, "needs_attenuator": false,
        "model": "reported = V_in"},
        {"id": "loadcell_kg1000", "label": "1000 kg", "unit": "V", "valid_range": [0.0, 2.4],
         "stream_hz": 40.0, "needs_attenuator": true, "model": "0.218 + 100.9 x V_in"}]
    }"#;

fn status() -> DacStatus {
    serde_json::from_str(STATUS).unwrap()
}

#[test]
fn channel_labels_come_from_the_station() {
    let s = status();
    assert_eq!(
        channel_label(&s.channels, 0),
        "OUT1 -> P10 pin 5 (PA5, DAC1 OUT2)"
    );
    // No station label (or none yet): a generic name, never an assumed pin.
    assert_eq!(channel_label(&s.channels, 1), "DAC channel 1");
    assert_eq!(channel_label(&[], 0), "DAC channel 0");
}

#[test]
fn contract_status_is_parsed() {
    let s = status();
    assert!(s.any_active && !s.allowed && s.status_fresh);
    assert_eq!(s.connector_range_v, Some([0.1, 2.0]));
    assert_eq!(s.channels[0].clamped, vec!["frequency".to_string()]);
    assert_eq!(s.channels[0].readback_v, None);
    assert!(s.inputs[1].is_load_cell() && !s.inputs[0].is_load_cell());
    assert_eq!(
        clamped_text(&s.channels[0].clamped).unwrap(),
        "Clamped: frequency"
    );
    assert_eq!(clamped_text(&[]), None);
    // An empty body from an older station still parses to a safe "not allowed".
    let empty: DacStatus = serde_json::from_str("{}").unwrap();
    assert!(!empty.allowed && !empty.any_active);
}

#[test]
fn waveform_shows_only_relevant_fields() {
    let dc = Waveform::Dc.fields();
    assert!(dc.offset && !dc.amplitude && !dc.frequency && !dc.steps && !dc.dwell);
    for w in [Waveform::Square, Waveform::Sine, Waveform::Triangle] {
        let f = w.fields();
        assert!(
            f.offset && f.amplitude && f.frequency && !f.steps && !f.dwell,
            "{w:?}"
        );
    }
    let st = Waveform::Staircase.fields();
    assert!(st.offset && st.amplitude && !st.frequency && st.steps && st.dwell);
    for w in Waveform::ALL {
        assert_eq!(Waveform::from_wire(w.wire()), Some(w));
    }
    assert_eq!(Waveform::from_wire("ramp"), None);
}

#[test]
fn config_body_carries_every_key_with_neutral_unused_values() {
    let draft = ConfigDraft {
        waveform: Waveform::Dc,
        amplitude_v: "garbage".into(),
        offset_v: " 1.5 ".into(),
        frequency_hz: "".into(),
        steps: "x".into(),
        dwell_ms: "".into(),
        ..ConfigDraft::default()
    };
    assert_eq!(
        config_body(1, &draft).unwrap(),
        json!({"channel": 1, "waveform": "dc", "amplitude_v": 0.0, "offset_v": 1.5,
               "frequency_hz": 0.0, "steps": 2, "dwell_ms": 1000})
    );
    let sine = ConfigDraft {
        waveform: Waveform::Sine,
        ..ConfigDraft::default()
    };
    assert_eq!(
        config_body(0, &sine).unwrap(),
        json!({"channel": 0, "waveform": "sine", "amplitude_v": 0.5, "offset_v": 1.0,
               "frequency_hz": 0.5, "steps": 2, "dwell_ms": 1000, "phase_deg": 0.0})
    );
    let stairs = ConfigDraft {
        waveform: Waveform::Staircase,
        steps: "12".into(),
        dwell_ms: "250".into(),
        ..ConfigDraft::default()
    };
    let body = config_body(0, &stairs).unwrap();
    assert_eq!(body["steps"], 12);
    assert_eq!(body["dwell_ms"], 250);
    assert_eq!(body["frequency_hz"], 0.0);
}

#[test]
fn config_body_rejects_unusable_text_but_leaves_range_checks_to_the_gs() {
    let bad = |draft: ConfigDraft| config_body(0, &draft).unwrap_err();
    assert!(
        bad(ConfigDraft {
            offset_v: "".into(),
            ..Default::default()
        })
        .contains("Offset")
    );
    assert!(
        bad(ConfigDraft {
            waveform: Waveform::Sine,
            frequency_hz: "0".into(),
            ..Default::default()
        })
        .contains("Frequency")
    );
    assert!(
        bad(ConfigDraft {
            waveform: Waveform::Square,
            amplitude_v: "-1".into(),
            ..Default::default()
        })
        .contains("negative")
    );
    assert!(
        bad(ConfigDraft {
            waveform: Waveform::Staircase,
            steps: "400".into(),
            ..Default::default()
        })
        .contains("2..256")
    );
    assert!(
        bad(ConfigDraft {
            waveform: Waveform::Staircase,
            dwell_ms: "5".into(),
            ..Default::default()
        })
        .contains("Dwell")
    );
    assert!(
        bad(ConfigDraft {
            offset_v: "NaN".into(),
            ..Default::default()
        })
        .contains("Offset")
    );
    // Out of range but numeric: sent, the GS refuses it with its own error.
    let wide = ConfigDraft {
        offset_v: "9".into(),
        ..Default::default()
    };
    assert_eq!(config_body(0, &wide).unwrap()["offset_v"], 9.0);
    assert!(
        range_hint(&wide, Some([0.1, 2.0]))
            .unwrap()
            .contains("refuse")
    );
    let sine = ConfigDraft {
        waveform: Waveform::Sine,
        ..Default::default()
    };
    assert_eq!(range_hint(&sine, Some([0.1, 2.0])), None);
    let wide_sine = ConfigDraft {
        waveform: Waveform::Sine,
        amplitude_v: "2".into(),
        ..Default::default()
    };
    assert!(range_hint(&wide_sine, Some([0.1, 2.0])).is_some());
    assert_eq!(range_hint(&wide_sine, None), None);
}

#[test]
fn draft_starts_from_the_kept_alive_request() {
    let s = status();
    let draft = ConfigDraft::from_channel(&s.channels[0]);
    assert_eq!(draft.waveform, Waveform::Sine);
    assert_eq!(draft.amplitude_v, "1");
    assert_eq!(draft.offset_v, "2");
    assert_eq!(draft.frequency_hz, "0.5");
    assert_eq!(
        ConfigDraft::from_channel(&DacChannel::default()),
        ConfigDraft::default()
    );
}

#[test]
fn disable_validation_and_sweep_bodies() {
    assert_eq!(disable_body(Some(1)), json!({"channel": 1}));
    assert_eq!(disable_body(None), json!({"channel": "all"}));
    assert_eq!(
        validation_body(Some("mcp_ch2"), 0, "1.0", Polarity::SPlus).unwrap(),
        json!({"target": "mcp_ch2", "channel": 0, "attenuation": 1.0})
    );
    assert_eq!(
        validation_body(Some("loadcell_kg50"), 1, "0.01", Polarity::SPlus).unwrap(),
        json!({"target": "loadcell_kg50", "channel": 1, "attenuation": 0.01,
               "load_cell_polarity": "s_plus"})
    );
    assert_eq!(
        validation_body(None, 0, "bad", Polarity::SMinus).unwrap(),
        json!({"target": null})
    );
    assert!(validation_body(Some("sar1"), 0, "0", Polarity::SMinus).is_err());
    assert_eq!(
        sweep_body(
            "sar1",
            0,
            "1",
            Polarity::SMinus,
            "",
            " ",
            SweepPreset::Linearity
        )
        .unwrap(),
        json!({"target": "sar1", "channel": 0, "attenuation": 1.0, "preset": "linearity"})
    );
    assert_eq!(
        sweep_body(
            "sar1",
            1,
            "1",
            Polarity::SMinus,
            "11",
            "3000",
            SweepPreset::FrequencyResponse
        )
        .unwrap(),
        json!({"target": "sar1", "channel": 1, "attenuation": 1.0, "steps": 11, "dwell_ms": 3000, "preset": "frequency_response"})
    );
    assert!(sweep_body("", 0, "1", Polarity::SMinus, "", "", SweepPreset::Linearity).is_err());
    assert!(
        sweep_body(
            "sar1",
            0,
            "1",
            Polarity::SMinus,
            "1",
            "",
            SweepPreset::Linearity
        )
        .is_err()
    );
    assert_eq!(
        SweepPreset::from_wire("frequency_response"),
        SweepPreset::FrequencyResponse
    );
    assert_eq!(SweepPreset::from_wire("?"), SweepPreset::Linearity);
    assert_eq!(Polarity::from_wire("s_plus"), Polarity::SPlus);
    assert_eq!(Polarity::from_wire("anything"), Polarity::SMinus);
}

#[test]
fn refusal_disables_enable_but_never_disable() {
    let mut s = status();
    let reason = enable_block_reason(Some(&s), true, false).unwrap();
    assert!(reason.contains("Fill"));
    assert_eq!(disable_block_reason(true, false), None);
    s.allowed = true;
    assert_eq!(enable_block_reason(Some(&s), true, false), None);
    s.status_fresh = false;
    assert!(
        enable_block_reason(Some(&s), true, false)
            .unwrap()
            .contains("stale")
    );
    s.status_fresh = true;
    s.allowed = false;
    s.refusal = None;
    assert!(
        enable_block_reason(Some(&s), true, false)
            .unwrap()
            .contains("not allowed")
    );
    assert!(
        enable_block_reason(None, true, false)
            .unwrap()
            .contains("not loaded")
    );
    assert!(
        enable_block_reason(Some(&s), false, false)
            .unwrap()
            .contains("DaqDacControl")
    );
    assert!(
        enable_block_reason(Some(&s), true, true)
            .unwrap()
            .contains("RRLS")
    );
    assert!(disable_block_reason(false, false).is_some());
    assert!(disable_block_reason(true, true).is_some());
}

#[test]
fn status_age_and_labels() {
    let mut s = status();
    assert_eq!(status_age_text(&s), "DAQ status 0.4 s old");
    s.status_fresh = false;
    s.status_age_ms = Some(65_000);
    assert_eq!(status_age_text(&s), "DAQ status STALE (65 s old)");
    s.status_age_ms = None;
    assert_eq!(status_age_text(&s), "No DAQ DAC status received");
    assert_eq!(daq_state_text(Some(1)), "Idle (1)");
    assert_eq!(daq_state_text(None), "no status");
    assert_eq!(result_text("refused_state"), "refused (flight state)");
    assert_eq!(
        result_text("out_of_range"),
        "refused (outside the output limit)"
    );
    assert_eq!(
        disable_reason_text("network"),
        "bench output stopped: network came up"
    );
    assert_eq!(
        disable_reason_text("lease_expired"),
        "lease expired (GS link loss)"
    );
    assert_eq!(fmt_opt(Some(f64::NAN), 2), "—");
    assert_eq!(fmt_opt(Some(1.23456), 3), "1.235");
}

#[test]
fn error_bodies_are_shown_to_the_operator() {
    assert_eq!(
        operator_error(
            r#"HTTP 409: {"error":"Flight state is Fill; DAC output is allowed only in Startup or Idle."}"#
        ),
        "Flight state is Fill; DAC output is allowed only in Startup or Idle."
    );
    assert_eq!(
        operator_error(r#"Export request failed (503): {"error": "DAQ status is stale"}"#),
        "DAQ status is stale"
    );
    assert_eq!(
        operator_error(r#"HTTP 400: {"error":"bad \"x\" value and more"#),
        "bad \"x\" value and more…"
    );
    assert_eq!(
        operator_error("Settings request timed out"),
        "Settings request timed out"
    );
    assert_eq!(operator_error("HTTP 500: <html>"), "HTTP 500: <html>");
    assert_eq!(
        accepted_reply(Err("EOF while parsing a value at line 1 column 0".into())),
        Ok(Value::Null)
    );
    assert_eq!(
        accepted_reply(Err(r#"HTTP 403: {"error":"RRLS is read-only"}"#.into())),
        Err("RRLS is read-only".into())
    );
}

#[test]
fn sweep_progress_and_report_parse() {
    let sweep: SweepStatus = serde_json::from_str(
        r#"{"state":"running","progress":{"step":3,"steps":11},"message":null,"report":null}"#,
    )
    .unwrap();
    assert!(sweep.running());
    assert_eq!(sweep_progress_text(&sweep), "Sweep running · step 3 of 11");
    let done: SweepStatus = serde_json::from_str(
        r#"{"state":"done","progress":{"step":11,"steps":11},"report":{"target":"mcp_ch2","channel":0,
            "attenuation":1.0,"started_utc_ms":0,"finished_utc_ms":0,
            "points":[{"dac_pin_v":0.3,"expected":0.6,"measured_mean":0.601,"measured_std":0.001,"readback_v":0.299,"samples":10}],
            "offset_error":0.001,"gain_error_pct":0.2,"max_nonlinearity_pct_fs":0.05,"noise_rms":0.001,
            "tolerances":{"offset":0.01},"checks":[{"name":"offset","value":0.001,"limit":0.01,"pass":true}],
            "pass":true,"saved_path":"recordings/x/daq_dac_sweep_1.json"}}"#,
    )
    .unwrap();
    assert_eq!(sweep_progress_text(&done), "Sweep finished");
    let report = done.report.unwrap();
    assert!(report.pass && report.checks[0].pass);
    assert_eq!(report.points[0].samples, 10);
    assert_eq!(
        sweep_progress_text(&SweepStatus::default()),
        "No sweep running"
    );
}

#[test]
fn plot_breaks_at_gaps_and_spans_both_series() {
    let series = ValidationSeries {
        t_ms: vec![1000.0, 1500.0, 2000.0, 3000.0],
        measured: vec![Some(0.0), None, Some(1.0), Some(2.0)],
        expected: vec![Some(0.0), Some(1.0), Some(2.0), Some(4.0)],
    };
    let g = plot_geometry(&series, 220.0, 120.0, 10.0).unwrap();
    assert_eq!(g.y_min, 0.0);
    assert_eq!(g.y_max, 4.0);
    assert_eq!(g.span_s, 2.0);
    assert_eq!(g.measured.matches('M').count(), 2);
    assert_eq!(g.expected.matches('M').count(), 1);
    assert!(g.expected.starts_with("M10.0,110.0"));
    assert!(g.expected.ends_with("L210.0,10.0"));
    assert!(plot_geometry(&ValidationSeries::default(), 220.0, 120.0, 10.0).is_none());
    let flat = ValidationSeries {
        t_ms: vec![0.0, 1.0],
        measured: vec![Some(1.0), Some(1.0)],
        expected: vec![None, None],
    };
    let g = plot_geometry(&flat, 220.0, 120.0, 10.0).unwrap();
    assert!(g.y_min < 1.0 && g.y_max > 1.0);
}

#[test]
fn new_waveforms_send_their_parameters() {
    let square = ConfigDraft {
        waveform: Waveform::Square,
        duty_pct: "25".into(),
        phase_deg: "90".into(),
        ..ConfigDraft::default()
    };
    let body = config_body(0, &square).unwrap();
    assert_eq!(
        (body["duty_pct"].as_f64(), body["phase_deg"].as_f64()),
        (Some(25.0), Some(90.0))
    );
    assert!(
        config_body(
            0,
            &ConfigDraft {
                duty_pct: "0".into(),
                ..square.clone()
            }
        )
        .is_err()
    );
    let saw = ConfigDraft {
        waveform: Waveform::Sawtooth,
        ramp_down: true,
        ..ConfigDraft::default()
    };
    assert_eq!(config_body(0, &saw).unwrap()["ramp_down"], true);
    let chirp = ConfigDraft {
        waveform: Waveform::Chirp,
        frequency_hz: "10".into(),
        frequency_stop_hz: "1000".into(),
        sweep_s: "5".into(),
        ..ConfigDraft::default()
    };
    let body = config_body(1, &chirp).unwrap();
    assert_eq!(
        (
            body["frequency_stop_hz"].as_f64(),
            body["sweep_s"].as_f64(),
            body["log_sweep"].as_bool()
        ),
        (Some(1000.0), Some(5.0), Some(true))
    );
    assert!(
        config_body(
            1,
            &ConfigDraft {
                sweep_s: "0".into(),
                ..chirp
            }
        )
        .is_err()
    );
    let noise = ConfigDraft {
        waveform: Waveform::Noise,
        frequency_hz: "50000".into(),
        ..ConfigDraft::default()
    };
    assert_eq!(config_body(0, &noise).unwrap()["frequency_hz"], 50000.0);
    assert_eq!(Waveform::Noise.frequency_max(), 200_000.0);
    assert_eq!(Waveform::Noise.frequency_label(), "Sample rate (S/s)");
    let stairs = ConfigDraft {
        waveform: Waveform::Staircase,
        steps: "256".into(),
        ..ConfigDraft::default()
    };
    assert_eq!(config_body(0, &stairs).unwrap()["steps"], 256);
    assert!(
        config_body(
            0,
            &ConfigDraft {
                steps: "257".into(),
                ..stairs
            }
        )
        .is_err()
    );
    for w in Waveform::ALL {
        assert_eq!(Waveform::from_wire(w.wire()), Some(w));
    }
}

#[test]
fn custom_shapes_use_the_same_controls() {
    let draft = ConfigDraft {
        waveform: Waveform::Arbitrary,
        amplitude_v: "2".into(),
        offset_v: "3.2".into(),
        frequency_hz: "50".into(),
        phase_deg: "45".into(),
        ..ConfigDraft::default()
    };
    let body = config_body(0, &draft).unwrap();
    assert_eq!(body["waveform"], "arbitrary");
    assert_eq!(
        (
            body["amplitude_v"].as_f64(),
            body["offset_v"].as_f64(),
            body["frequency_hz"].as_f64(),
            body["phase_deg"].as_f64()
        ),
        (Some(2.0), Some(3.2), Some(50.0), Some(45.0))
    );
    assert_eq!(body["custom"]["kind"], "expression");
    assert!(body.get("steps").is_none() && body.get("duty_pct").is_none());
    let mut blank = draft.clone();
    blank.custom.expression = "  ".into();
    assert!(config_body(0, &blank).is_err());
    blank.custom.expression = "x".repeat(513);
    assert!(config_body(0, &blank).is_err());
    let mut sized = draft.clone();
    sized.custom.samples = "128".into();
    assert_eq!(config_body(0, &sized).unwrap()["custom"]["samples"], 128);
    sized.custom.samples = "1024".into();
    assert!(config_body(0, &sized).is_err());
    // WAV: blank frequency means "from the playback rate".
    let mut wav = draft.clone();
    wav.custom.kind = CustomKind::Wav;
    assert!(config_body(0, &wav).unwrap_err().contains("Open a WAV"));
    wav.custom.wav_base64 = "UklGRg==".into();
    wav.frequency_hz = "".into();
    wav.custom.wav_rate = "8000".into();
    let body = config_body(0, &wav).unwrap();
    assert!(body.get("frequency_hz").is_none());
    assert_eq!(
        body["custom"],
        json!({"kind": "wav", "data_base64": "UklGRg==", "normalize": true, "playback_rate_hz": 8000.0})
    );
    wav.custom.wav_rate = "300000".into();
    assert!(config_body(0, &wav).is_err());
    // A kept-alive custom request reloads into the draft (no WAV data is kept).
    let channel: DacChannel = serde_json::from_value(json!({
        "channel": 0, "active": true, "waveform": "arbitrary",
        "desired": {"channel": 0, "waveform": "arbitrary", "amplitude_v": 1.0, "offset_v": 3.0, "frequency_hz": 5.0,
                    "phase_deg": 30.0, "custom": {"kind": "expression", "expression": "sin(2*pi*x)"}},
        "samples": 512, "update_hz": 2560.0, "table_crc": "A7B93781", "table_crc_ok": true
    })).unwrap();
    let d = ConfigDraft::from_channel(&channel);
    assert_eq!(
        (
            d.waveform,
            d.custom.expression.as_str(),
            d.phase_deg.as_str()
        ),
        (Waveform::Arbitrary, "sin(2*pi*x)", "30")
    );
    assert_eq!((channel.samples, channel.table_crc_ok), (512, Some(true)));
}

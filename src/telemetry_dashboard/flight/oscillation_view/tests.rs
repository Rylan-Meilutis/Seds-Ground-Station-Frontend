//! The FFT analysis view, with invented values and the station's contract
//! fixtures.
use super::chart::{LevelLine, PlotLine, YScale, line_points, x_domain, y_domain, y_value};
use super::*;
use crate::backend_contract::{decode, fixture};
use serde_json::json;

fn sample(can_save: bool, filtered: bool) -> Analysis {
    let spectrum: Vec<[f64; 2]> = (0..64)
        .map(|k| {
            let f = k as f64;
            [f, if k == 37 { 2.5 } else { 0.02 }]
        })
        .collect();
    let mut value = json!({
        "format": "seds-gs-loadcell-oscillation", "version": 2,
        "source_id": "launch.sample", "label": "Sample fire",
        "settings": {"window": "burn", "mode": "auto", "notches": [], "lowpass_hz": null, "thresholds": {"min_hz": 3.0}},
        "settings_origin": "default", "saved": null, "can_save": can_save,
        "windows": [
            {"id": "pre", "label": "Quiet before", "from_s": -5.0, "to_s": -0.2},
            {"id": "burn", "label": "Burn", "from_s": 0.0, "to_s": 4.9},
            {"id": "tail", "label": "Tail-off", "from_s": 3.9, "to_s": 6.9},
            {"id": "custom", "label": "Custom", "from_s": 0.0, "to_s": 4.9}
        ],
        "window": {"id": "burn", "label": "Burn", "from_s": 0.0, "to_s": 4.9},
        "suggested_notches": [{"freq_hz": 37.02, "q": 13.2}],
        "notes": []
    });
    let thrust = json!({
            "key": "thrust_cell", "label": "Thrust cell", "unit": "kg",
            "sources": ["daq_sd"], "samples": 4900, "sample_rate_hz": 1000.0, "nyquist_hz": 500.0,
            "window_name": "Blackman-Harris (4-term)", "detrend": "linear", "fft_size": 19600,
            "resolution_hz": 0.20408, "enbw_bins": 2.0044, "effective_resolution_hz": 0.40906,
            "window_width_hz": 0.3877, "step_hz": 0.20408,
            "spectrum": spectrum,
            "peaks": [{"freq_hz": 37.02, "amplitude": 2.5, "floor": 0.02, "prominence_db": 41.9,
                "width_hz": 1.4, "excess_width_hz": 1.35, "q": 26.4, "q_lower_bound": false, "narrow": true, "in_reference_window": false,
                "likely_stand_resonance": true, "suggested_notch": {"freq_hz": 37.02, "q": 13.2},
                "reasons": ["Sharp peak: typical of the stand ringing"]}],
            "raw": [[0.0, 1.0], [1.0, 2.0]], "filtered": [], "notes": ["Sample note."]
    });
    let fill = json!({
            "key": "fill_cell", "label": "Fill cell", "unit": "kg",
            "error": "The window holds 20 samples; a spectrum needs at least 32."

    });
    value["channels"] = json!([thrust, fill]);
    value["mode"] = json!("auto");
    value["mode_label"] = json!("Recommended");
    value["applied"] = json!(false);
    value["recommended"] = json!({"notches": [{"freq_hz": 37.02, "q": 13.2}], "lowpass_hz": null, "envelope_bandwidth_hz": 4.4, "notch_from_hz": 8.8, "ripple_kg": 0.1, "reasons": ["Peak 37.0 Hz: likely stand resonance."]});
    value["channels"][0]["window_spectra"] = json!([{"id": "pre", "label": "Quiet before", "from_s": -5.0, "to_s": -0.2, "spectrum": [[1.0, 0.01], [40.0, 0.01]]}]);
    value["channels"][0]["spectrogram"] = json!({"times_s": [0.0, 0.5], "freqs_hz": [0.0, 250.0], "db": [[-40.0, -60.0], [-20.0, -80.0]],
        "db_min": -80.0, "db_max": -20.0, "window": "Blackman-Harris (4-term)", "segment_s": 0.5, "overlap": 0.75,
        "resolution_hz": 2.0, "enbw_bins": 2.0});
    if filtered {
        value["applied"] = json!(true);
        value["settings_origin"] = json!("request");
        value["filter_label"] = json!("Notch 37.0 Hz (Q 13.2)");
        value["impulse_change_pct"] = json!(-0.1);
        value["channels"][0]["peaks"][0]["notched"] = json!(true);
        value["channels"][0]["filtered"] = json!([[0.0, 1.1], [1.0, 1.9]]);
        value["channels"][0]["spectrum_filtered"] = json!([[1.0, 0.02], [37.0, 0.001]]);
        value["derived"] = json!([
            {"key": "peak_thrust", "label": "Peak thrust", "unit": "N", "raw": 2250.0, "filtered": 2200.0, "change": -50.0, "change_pct": -2.22, "flag": null},
            {"key": "total_impulse", "label": "Total impulse", "unit": "N·s", "raw": 9000.0, "filtered": 8991.0, "change": -9.0, "change_pct": -0.1, "flag": null}
        ]);
        value["thrust_raw"] = json!([[0.0, 0.0], [1.0, 2250.0]]);
        value["thrust_filtered"] = json!([[0.0, 0.0], [1.0, 2200.0]]);
    }
    serde_json::from_value(value).unwrap()
}

fn render(a: Analysis) -> String {
    render_with(a, ViewOptions::default())
}

fn render_with(a: Analysis, view: ViewOptions) -> String {
    let draft = Draft::from_analysis(&a);
    let mut dom = VirtualDom::new_with_props(
        |(a, draft, view): (Analysis, Draft, ViewOptions)| {
            rsx! {
                OscillationView { theme: ThemeConfig::default(), recording: "launch.sample".to_owned(), analysis: Some(Ok(a)), draft, view, busy: false, message: None,
                    on_draft: |_| {}, on_view: |_| {}, on_apply: |_| {}, on_mode: |_| {}, on_add_notch: |_| {}, on_save: |_| {}, on_download: |_| {} }
            }
        },
        (a, draft, view),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn shows_the_spectrum_peaks_and_hides_save_without_permission() {
    let page = render(sample(false, false));
    assert!(
        page.contains("data-fft-chart=\"spectrum-thrust_cell\""),
        "{page}"
    );
    assert!(page.contains("data-spectrum-peak=\"1\""));
    // The peak table: frequency, amplitude, height above the median, Q.
    for want in [
        "37.02 Hz",
        "2.5000 kg",
        "41.9 dB",
        "26.4",
        "Likely stand",
        "Sharp peak: typical of the stand ringing",
        "Add notch",
        "Zoom",
    ] {
        assert!(page.contains(want), "{want}: {page}");
    }
    // The station's names, units and facts are shown as given.
    assert!(page.contains("Thrust cell: amplitude (dB re 1 kg)"));
    assert!(page.contains("Burn (0.0 to 4.9 s)") && page.contains("Quiet before (-5.0 to -0.2 s)"));
    assert!(page.contains("a spectrum needs at least 32"));
    assert!(page.contains("Blackman-Harris (4-term), linear detrend"));
    assert!(
        page.contains("2.00 bins (effective resolution 0.409 Hz)"),
        "{page}"
    );
    assert!(page.contains("0.204 Hz steps, peak-held"));
    assert!(page.contains("Thrust cell: Sample note."));
    assert!(
        page.contains("data-fft-spectrogram=\"thrust_cell\"")
            && page.contains("data:image/bmp;base64,")
    );
    // Recommended is the default; nothing to filter says so.
    assert!(page.contains("data-oscillation-mode=\"auto\""));
    assert!(page.contains("Recommended filter: nothing to remove"));
    assert!(page.contains("Thrust bandwidth 4.40 Hz; notches only above 8.8 Hz."));
    // Read-only: Apply and the downloads stay, the save is not there at all.
    assert!(page.contains("data-oscillation-apply"));
    assert!(
        page.contains("data-oscillation-download") && page.contains("data-oscillation-export-zip")
    );
    assert!(!page.contains("data-oscillation-save"), "{page}");
    let page = render(sample(true, false));
    assert!(page.contains("data-oscillation-save"));
    assert!(page.contains("Nothing saved"));
}

#[test]
fn the_display_options_draw_harmonics_windows_and_a_focus() {
    let page = render_with(
        sample(false, false),
        ViewOptions {
            db: false,
            log_freq: true,
            window_spectra: true,
            harmonics_of: Some(1),
            focus: None,
        },
    );
    assert!(page.contains("Thrust cell: amplitude (kg)"), "{page}");
    assert!(page.contains("Frequency (Hz, log scale)"));
    assert!(page.contains("data-fft-harmonic=\"1\""));
    assert!(page.contains("Quiet before (-5.0 to -0.2 s)"));
    let page = render_with(
        sample(false, false),
        ViewOptions {
            focus: Some((30.0, 44.0)),
            ..ViewOptions::default()
        },
    );
    assert!(page.contains("Showing 30.00 to 44.00 Hz") && page.contains("data-fft-show-all"));
}

#[test]
fn an_applied_filter_shows_what_it_did_and_the_changes() {
    let page = render(sample(true, true));
    assert!(
        page.contains(
            "Recommended filter applied: Notch 37.0 Hz (Q 13.2). Total impulse changed −0.10 %."
        ),
        "{page}"
    );
    assert!(page.contains("Preview, not saved"));
    assert!(page.contains("data-peak-notched"));
    assert!(page.contains("Effect on the burn values"));
    assert!(page.contains("2250.0 N → 2200.0 N (−2.22 %)"));
    assert!(page.contains("9000.0 N·s → 8991.0 N·s (−0.10 %)"));
    assert!(page.contains("Thrust, raw and filtered"));
    assert!(page.contains("Thrust cell, raw and filtered"));
    assert!(!page.contains("data-oscillation-flag"));
    let mut flagged = sample(true, true);
    flagged.derived[1].flag = Some("The filter changes the impulse by more than 1 %.".into());
    let page = render(flagged);
    assert!(page.contains("data-oscillation-flag") && page.contains("more than 1 %"));
    let mut off = sample(true, false);
    off.mode = "off".into();
    off.settings.mode = "off".into();
    assert!(render(off).contains("Filter off: the readings are analysed as recorded."));
}

#[test]
fn the_draft_starts_from_the_filter_in_effect_and_checks_its_inputs() {
    let a = sample(false, false);
    let mut draft = Draft::from_analysis(&a);
    assert_eq!(draft.window, "burn");
    assert_eq!(draft.mode, "auto");
    assert_eq!(
        draft.notches, a.recommended.notches,
        "manual starts from the recommendation"
    );
    let settings = draft.settings(&a.settings).unwrap();
    assert_eq!(settings.mode, "auto");
    assert!(settings.notches.is_empty(), "only Manual sends notches");
    assert_eq!(
        settings.thresholds, a.settings.thresholds,
        "thresholds pass through"
    );
    assert_eq!(
        serde_json::to_value(&settings).unwrap()["thresholds"]["min_hz"],
        3.0
    );
    draft.mode = "manual".into();
    assert_eq!(draft.settings(&a.settings).unwrap().notches.len(), 1);
    let n = Notch {
        freq_hz: 37.1,
        q: 10.0,
    };
    draft.toggle(n, 0.4);
    assert!(draft.notches.is_empty());
    assert!(
        draft
            .settings(&a.settings)
            .unwrap_err()
            .contains("needs a notch or a low-pass")
    );
    draft.mode = "auto".into();
    draft.add_notch(n, 0.4);
    assert_eq!((draft.mode.as_str(), draft.notches.len()), ("manual", 1));
    draft.add_notch(n, 0.4);
    assert_eq!(draft.notches.len(), 1, "a notch is added once");
    draft.window = "custom".into();
    draft.custom_from = "2".into();
    draft.custom_to = "1".into();
    assert_eq!(
        draft.settings(&a.settings).unwrap_err(),
        "The window must end after it starts."
    );
    draft.custom_to = "".into();
    assert!(draft.settings(&a.settings).is_err());
    draft.custom_to = "3.5".into();
    let s = draft.settings(&a.settings).unwrap();
    assert_eq!((s.custom_from_s, s.custom_to_s), (Some(2.0), Some(3.5)));
    draft.lowpass = "fast".into();
    assert!(
        draft
            .settings(&a.settings)
            .unwrap_err()
            .contains("low-pass")
    );
    draft.lowpass = "80".into();
    assert_eq!(draft.settings(&a.settings).unwrap().lowpass_hz, Some(80.0));
    // A settings document without thresholds sends none.
    let bare = Settings::default();
    assert!(
        serde_json::to_value(&bare)
            .unwrap()
            .get("thresholds")
            .is_none()
    );
    // Saved manual settings win over the recommendation.
    let mut saved = sample(true, true);
    saved.settings.mode = "manual".into();
    saved.settings.notches = vec![Notch {
        freq_hz: 20.0,
        q: 5.0,
    }];
    assert_eq!(Draft::from_analysis(&saved).notches, saved.settings.notches);
}

#[test]
fn the_plot_scales_values_and_frequencies() {
    assert_eq!(y_value(10.0, YScale::Db { power: false }), Some(20.0));
    assert_eq!(y_value(10.0, YScale::Db { power: true }), Some(10.0));
    assert_eq!(y_value(0.0, YScale::Db { power: false }), None);
    let line = PlotLine {
        label: "a".into(),
        color: "#000".into(),
        dashed: false,
        points: vec![[0.0, 0.001], [10.0, 1.0], [20.0, 0.01], [40.0, 100.0]],
    };
    let lines = vec![line.clone()];
    assert_eq!(x_domain(&lines, false, None), (0.0, 40.0));
    assert_eq!(x_domain(&lines, true, None), (1.0, 40f64.log10()));
    assert_eq!(x_domain(&lines, false, Some((5.0, 25.0))), (5.0, 25.0));
    // dB: from the highest (40 dB) down, in whole 10 dB.
    assert_eq!(
        y_domain(&lines, &[], YScale::Db { power: false }, false, (0.0, 40.0)),
        (-60.0, 40.0)
    );
    // Zoomed: only the visible points set the span.
    assert_eq!(
        y_domain(&lines, &[], YScale::Db { power: false }, false, (5.0, 25.0)),
        (-40.0, 0.0)
    );
    let level = LevelLine {
        label: "floor".into(),
        color: "#000".into(),
        value: 1e-6,
    };
    assert_eq!(
        y_domain(
            &lines,
            &[level],
            YScale::Db { power: false },
            false,
            (5.0, 25.0)
        )
        .0,
        -120.0
    );
    let (lo, hi) = y_domain(&lines, &[], YScale::Linear, false, (0.0, 40.0));
    assert_eq!(lo, 0.0);
    assert!((hi - 105.0).abs() < 1e-9);
    // Points outside the view are dropped but one either side.
    let pts = line_points(
        &line,
        YScale::Linear,
        false,
        (10.0, 20.0, 0.0, 1.0),
        (100.0, 10.0),
    );
    assert_eq!(pts.split(' ').count(), 4);
}

#[test]
fn the_spectrogram_image_and_colours() {
    let s = sample(false, false).channels[0]
        .spectrogram
        .clone()
        .unwrap();
    let bmp = super::spectrogram::bmp(&s).unwrap();
    assert_eq!(&bmp[..2], b"BM");
    // 2 × 2 pixels, rows padded to 4 bytes.
    assert_eq!(bmp.len(), 54 + 8 * 2);
    assert_eq!(super::spectrogram::colour(0.0), [68, 1, 84]);
    assert_eq!(super::spectrogram::colour(1.0), [253, 231, 37]);
    assert_eq!(super::spectrogram::colour_range(&s), (-80.0, -20.0));
    let deep = Spectrogram {
        db_min: -240.0,
        db_max: 30.0,
        ..s.clone()
    };
    assert_eq!(super::spectrogram::colour_range(&deep), (-70.0, 30.0));
    let ragged = Spectrogram {
        db: vec![vec![0.0]],
        ..s
    };
    assert!(super::spectrogram::bmp(&ragged).is_none());
}

#[test]
fn peak_q_and_focus() {
    let a = sample(false, false);
    let c = &a.channels[0];
    let mut p = c.peaks[0].clone();
    assert_eq!(super::peaks::q_text(&p), "26.4");
    p.q_lower_bound = true;
    assert_eq!(super::peaks::q_text(&p), "≥ 26");
    let (lo, hi) = super::peaks::focus_around(&p, c);
    assert!((hi - lo - 14.0).abs() < 1e-9, "{lo} {hi}");
    assert_eq!(
        super::loaded::harmonics(37.0, 120.0),
        vec![37.0, 74.0, 111.0]
    );
}

/// The station's replies decode, and the fixtures' permissions show as the
/// station says: the viewer has no save, the administrator's save is saved.
#[test]
fn decodes_the_backend_fixtures() {
    let viewer: Analysis = decode("flight-review/oscillation");
    assert_eq!(viewer.format, "seds-gs-loadcell-oscillation");
    assert!(!viewer.can_save);
    assert_eq!(viewer.settings_origin, "default");
    assert!(viewer.windows.iter().any(|w| w.id == "custom"));
    assert_eq!(viewer.mode, "auto");
    assert!(!viewer.fft.signals.is_empty() && viewer.fft.windows.len() == 9);
    let c = &viewer.channels[0];
    assert!(c.enbw_bins.is_some() && c.step_hz.is_some() && c.spectrogram.is_some());
    assert!(!c.window_spectra.is_empty());
    assert!(
        viewer
            .channels
            .iter()
            .all(|c| !c.label.is_empty() && !c.unit.is_empty())
    );
    assert!(!render(viewer).contains("data-oscillation-save"));
    let preview: Analysis = decode("flight-review/oscillation-preview");
    assert_eq!(preview.settings_origin, "request");
    assert_eq!(preview.derived.len(), 4);
    let saved: Analysis = decode("flight-review/oscillation-saved");
    assert_eq!(saved.settings_origin, "saved");
    assert!(saved.can_save && saved.saved.is_some());
    assert!(render(saved).contains("data-oscillation-save"));
    // The app sends the settings exactly as the station took them.
    let request: Settings = decode("flight-review/oscillation-settings.request");
    assert_eq!(preview.settings.mode, "manual");
    let sent = Draft::from_analysis(&preview)
        .settings(&preview.settings)
        .unwrap();
    assert_eq!(sent.mode, request.mode);
    assert_eq!(sent.notches, request.notches);
    assert_eq!(sent.lowpass_hz, request.lowpass_hz);
    let refused = fixture("flight-review/oscillation-save-refused");
    assert!(refused["error"].as_str().is_some_and(|e| !e.is_empty()));
}

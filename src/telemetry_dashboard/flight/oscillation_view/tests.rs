//! The oscillation review view, with invented values and the station's
//! contract fixtures.
use super::chart::{decade_text, spectrum_geometry};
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
        "format": "seds-gs-loadcell-oscillation", "version": 1,
        "source_id": "launch.sample", "label": "Sample fire",
        "settings": {"window": "burn", "notches": [], "lowpass_hz": null, "thresholds": {"min_hz": 3.0}},
        "settings_origin": "default", "saved": null, "can_save": can_save,
        "windows": [
            {"id": "pre", "label": "Quiet before", "from_s": -5.0, "to_s": -0.2},
            {"id": "burn", "label": "Burn", "from_s": 0.0, "to_s": 4.9},
            {"id": "tail", "label": "Tail-off", "from_s": 3.9, "to_s": 6.9},
            {"id": "custom", "label": "Custom", "from_s": 0.0, "to_s": 4.9}
        ],
        "window": {"id": "burn", "label": "Burn", "from_s": 0.0, "to_s": 4.9},
        "channels": [{
            "key": "thrust_cell", "label": "Thrust cell", "unit": "kg",
            "sources": ["daq_sd"], "samples": 4900, "sample_rate_hz": 1000.0,
            "resolution_hz": 0.977, "segment_samples": 1024, "segments": 8,
            "spectrum": spectrum,
            "peaks": [{"freq_hz": 37.02, "amplitude": 2.5, "floor": 0.02, "prominence_db": 41.9,
                "width_hz": 1.4, "q": 26.4, "narrow": true, "in_reference_window": false,
                "likely_stand_resonance": true, "suggested_notch": {"freq_hz": 37.02, "q": 13.2},
                "reasons": ["Sharp peak: typical of the stand ringing"]}],
            "raw": [[0.0, 1.0], [1.0, 2.0]], "filtered": [], "notes": ["Sample note."]
        }, {
            "key": "fill_cell", "label": "Fill cell", "unit": "kg",
            "error": "The window holds 20 samples; a spectrum needs at least 32."
        }],
        "suggested_notches": [{"freq_hz": 37.02, "q": 13.2}],
        "notes": []
    });
    if filtered {
        value["settings"]["notches"] = json!([{"freq_hz": 37.02, "q": 13.2}]);
        value["settings_origin"] = json!("request");
        value["filter_label"] = json!("Notch 37.0 Hz (Q 13.2)");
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
    let draft = Draft::from_analysis(&a);
    let mut dom = VirtualDom::new_with_props(
        |(a, draft): (Analysis, Draft)| {
            rsx! {
                OscillationView { theme: ThemeConfig::default(), analysis: Some(Ok(a)), draft, busy: false, message: None,
                    on_draft: |_| {}, on_apply: |_| {}, on_save: |_| {}, on_download: |_| {} }
            }
        },
        (a, draft),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn shows_the_spectrum_peaks_and_hides_save_without_permission() {
    let page = render(sample(false, false));
    assert!(
        page.contains("data-oscillation-spectrum=\"thrust_cell\""),
        "{page}"
    );
    assert!(page.contains("data-spectrum-peak=\"1\""));
    assert!(page.contains("37.02 Hz · 2.500 kg · 42 dB above the noise · Q 26"));
    assert!(
        page.contains("Likely stand") && page.contains("Sharp peak: typical of the stand ringing")
    );
    // The station's names and units are shown as given.
    assert!(page.contains("Thrust cell") && page.contains("Amplitude (kg, log scale)"));
    assert!(page.contains("Burn (0.0 to 4.9 s)") && page.contains("Quiet before (-5.0 to -0.2 s)"));
    assert!(page.contains("a spectrum needs at least 32"));
    assert!(page.contains("Resolution") && page.contains("0.977 Hz (8 segments of 1024 samples)"));
    assert!(page.contains("Thrust cell: Sample note."));
    // Read-only: Apply and the download stay, the save is not there at all.
    assert!(page.contains("data-oscillation-apply"));
    assert!(page.contains("data-oscillation-download"));
    assert!(!page.contains("data-oscillation-save"), "{page}");
    assert!(!page.contains("Effect on the burn values"));
    let page = render(sample(true, false));
    assert!(page.contains("data-oscillation-save"));
    assert!(page.contains("No filter saved"));
}

#[test]
fn a_filtered_preview_shows_raw_and_filtered_and_the_changes() {
    let page = render(sample(true, true));
    assert!(
        page.contains("Preview, not saved · Notch 37.0 Hz (Q 13.2)"),
        "{page}"
    );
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
}

#[test]
fn the_draft_starts_from_the_suggestions_and_checks_its_inputs() {
    let a = sample(false, false);
    let mut draft = Draft::from_analysis(&a);
    assert_eq!(draft.window, "burn");
    assert_eq!(
        draft.notches, a.suggested_notches,
        "suggested notches are ticked"
    );
    let settings = draft.settings(&a.settings).unwrap();
    assert_eq!(settings.notches.len(), 1);
    assert_eq!(
        settings.thresholds, a.settings.thresholds,
        "thresholds pass through"
    );
    assert_eq!(
        serde_json::to_value(&settings).unwrap()["thresholds"]["min_hz"],
        3.0
    );
    draft.toggle(
        Notch {
            freq_hz: 37.5,
            q: 10.0,
        },
        0.977,
    );
    assert!(draft.notches.is_empty());
    draft.toggle(
        Notch {
            freq_hz: 37.5,
            q: 10.0,
        },
        0.977,
    );
    assert_eq!(draft.notches.len(), 1);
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
    // A settings document without thresholds sends none (the station keeps its defaults).
    let bare = Settings::default();
    assert!(
        serde_json::to_value(&bare)
            .unwrap()
            .get("thresholds")
            .is_none()
    );
    // Saved settings win over the suggestions.
    let saved = sample(true, true);
    assert_eq!(Draft::from_analysis(&saved).notches, saved.settings.notches);
}

#[test]
fn spectrum_geometry_is_logarithmic_and_skips_dc() {
    let line = [[0.0, 0.0], [10.0, 1.0], [20.0, 0.01], [40.0, 100.0]];
    let ((f_max, lo, hi), paths) = spectrum_geometry(&[&line], 400.0, 100.0);
    assert_eq!(f_max, 40.0);
    assert_eq!((lo, hi), (-2.0, 2.0));
    assert_eq!(paths[0], "100.0,50.0 200.0,100.0 400.0,0.0");
    let empty: [[f64; 2]; 0] = [];
    let (_, paths) = spectrum_geometry(&[&empty], 400.0, 100.0);
    assert!(paths[0].is_empty());
    assert_eq!(decade_text(2.0), "100");
    assert_eq!(decade_text(0.0), "1");
    assert_eq!(decade_text(-3.0), "0.001");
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
    let sent = Draft::from_analysis(&preview)
        .settings(&preview.settings)
        .unwrap();
    assert_eq!(sent.notches, request.notches);
    assert_eq!(sent.lowpass_hz, request.lowpass_hz);
    let refused = fixture("flight-review/oscillation-save-refused");
    assert!(refused["error"].as_str().is_some_and(|e| !e.is_empty()));
}

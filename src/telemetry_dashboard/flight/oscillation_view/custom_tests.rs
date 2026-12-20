//! The custom FFT panel: the form's run settings, the plan inputs, the
//! overlay lines, and the station's run, plan and saved-run fixtures.
use super::custom::{CustomFftView, RunDraft, Shown, overlay, plan_text, query_value, samples_for};
use super::*;
use crate::backend_contract::{decode, fixture};

fn options() -> (FftOptions, Vec<WindowInfo>) {
    let a: Analysis = decode("flight-review/oscillation");
    (a.fft, a.windows)
}

#[test]
fn the_form_makes_the_station_run_and_refuses_what_is_not_a_number() {
    let (o, _) = options();
    let mut d = RunDraft::from_spec(&o.defaults);
    assert_eq!(
        (d.signal.as_str(), d.window.as_str(), d.pad),
        ("kg1000", "blackman_harris", 4)
    );
    let s = d.spec(&o.defaults, false).unwrap();
    assert_eq!(
        s,
        RunSpec {
            label: String::new(),
            ..o.defaults.clone()
        }
    );
    d.method = "welch".into();
    d.segment = "0.5".into();
    d.overlap = "75".into();
    let s = d.spec(&o.defaults, false).unwrap();
    assert_eq!((s.segment_s, s.overlap_pct), (0.5, 75.0));
    d.segment = "half".into();
    assert!(
        d.spec(&o.defaults, false)
            .unwrap_err()
            .contains("segment length")
    );
    d.segment = "0.5".into();
    // Advanced fields go only while Advanced is open.
    d.confidence = "95".into();
    d.adc_span = "2000".into();
    d.cross = "kg50".into();
    d.zoom_from = "10".into();
    d.zoom_to = "30".into();
    let closed = d.spec(&o.defaults, false).unwrap();
    assert!(
        closed.confidence_pct.is_none()
            && closed.cross_signal.is_none()
            && closed.zoom_from_hz.is_none()
    );
    let open = d.spec(&o.defaults, true).unwrap();
    assert_eq!(open.confidence_pct, Some(95.0));
    assert_eq!(open.adc_span, Some(2000.0));
    assert_eq!(open.cross_signal.as_deref(), Some("kg50"));
    assert_eq!(
        (open.zoom_from_hz, open.zoom_to_hz),
        (Some(10.0), Some(30.0))
    );
    d.zoom_to = String::new();
    assert!(d.spec(&o.defaults, true).unwrap_err().contains("both ends"));
    d.zoom_to = "30".into();
    d.method = "multitaper".into();
    d.weighting = "eigenvalue".into();
    let mt = d.spec(&o.defaults, true).unwrap();
    assert_eq!(
        (mt.nw, mt.tapers, mt.weighting.as_str()),
        (4.0, 7, "eigenvalue")
    );
    d.range = "custom".into();
    d.from = "1".into();
    d.to = "0.5".into();
    assert!(
        d.spec(&o.defaults, true)
            .unwrap_err()
            .contains("end after it starts")
    );
}

#[test]
fn the_plan_inputs_come_from_the_served_sources() {
    let (o, windows) = options();
    let d = RunDraft::from_spec(&o.defaults);
    let src = &o.signals[0].sources[0];
    let rate = src.sample_rate_hz.unwrap();
    let burn = windows.iter().find(|w| w.id == "burn").unwrap();
    let (r, n) = samples_for(&o, &windows, &d).unwrap();
    assert_eq!(r, rate);
    assert_eq!(n, ((burn.to_s - burn.from_s) * rate).floor() as usize + 1);
    let mut far = d.clone();
    far.range = "custom".into();
    far.from = "100".into();
    far.to = "200".into();
    assert!(
        samples_for(&o, &windows, &far).is_none(),
        "no samples there"
    );
    assert_eq!(query_value("{\"a\":1}"), "%7B%22a%22%3A1%7D");
}

#[test]
fn decodes_the_run_plan_and_saved_run_fixtures() {
    let run: RunResult = decode("flight-review/oscillation-fft");
    assert_eq!(run.plan.method, "welch");
    assert!(run.plan.averages >= 2 && run.plan.enbw_bins > 1.9);
    assert_eq!(run.value_unit, "kg²/Hz");
    let c = run.confidence.as_ref().unwrap();
    assert!(c.lower < 1.0 && c.upper > 1.0);
    let cross = run.cross.as_ref().unwrap();
    assert!(cross.threshold > 0.0 && cross.effective_averages > 1.0);
    assert!(run.zoom.is_some() && run.adc_floor.is_some() && !run.pre_floor.is_empty());
    assert!(plan_text(&run.plan).contains("averages"));
    let request: RunSpec = decode("flight-review/oscillation-fft.request");
    // The station echoes the request, filling the fields it left out.
    assert_eq!(
        (
            &request.label,
            &request.method,
            request.segment_s,
            &request.cross_signal
        ),
        (
            &run.spec.label,
            &run.spec.method,
            run.spec.segment_s,
            &run.spec.cross_signal
        )
    );
    assert_eq!(run.spec.weighting, "adaptive");
    let plan: Plan = decode("flight-review/fft-plan");
    assert!(plan.bins > 0 && plan.resolution_hz > 0.0);
    let plan_request = fixture("flight-review/fft-plan.request");
    assert_eq!(plan_request["samples"], 5001);
    let saved: SavedRuns = decode("flight-review/oscillation-runs");
    assert_eq!(saved.runs[0].id, "run-1");
    // The overlay: the run, its band, the pre-ignition floor and the ADC line.
    let (lines, levels) = overlay(&[(0, &run)]);
    assert_eq!(lines.len(), 4);
    assert!(lines[1].label.contains("95 % band"));
    assert_eq!(levels.len(), 1);
    assert!(levels[0].label.contains("24-bit ADC floor"));
}

fn render(runs: Vec<Shown>, plan: Option<Result<Plan, String>>, can_save: bool) -> String {
    let (o, windows) = options();
    let draft = RunDraft::from_spec(&o.defaults);
    let mut dom = VirtualDom::new_with_props(
        move |(o, windows, draft, runs, plan, can_save): (
            FftOptions,
            Vec<WindowInfo>,
            RunDraft,
            Vec<Shown>,
            Option<Result<Plan, String>>,
            bool,
        )| {
            rsx! {
                CustomFftView { theme: ThemeConfig::default(), options: o, windows, can_save, db: true, log_freq: false,
                    draft, advanced: false, plan, runs, busy: false, message: None,
                    on_draft: |_| {}, on_advanced: |_| {}, on_run: |_| {}, on_download: |_| {}, on_save: |_| {}, on_remove: |_| {} }
            }
        },
        (o, windows, draft, runs, plan, can_save),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn the_panel_shows_the_plan_refusals_and_overlaid_runs() {
    let plan: Plan = decode("flight-review/fft-plan");
    let page = render(Vec::new(), Some(Ok(plan)), false);
    assert!(
        page.contains("data-fft-plan") && page.contains("effective resolution"),
        "{page}"
    );
    assert!(page.contains("data-fft-advanced") && page.contains("aria-expanded=\"false\""));
    assert!(
        page.contains("Advanced options") && !page.contains("fft-advanced-fields\" style"),
        "closed by default"
    );
    // Advanced windows and multitaper wait for Advanced, saying so.
    assert!(page.contains("Kaiser (open Advanced)") && page.contains("Multitaper (open Advanced)"));
    let page = render(
        Vec::new(),
        Some(Err("The segment is longer than the range.".into())),
        false,
    );
    assert!(page.contains("Cannot run: The segment is longer than the range."));
    assert!(page.contains("disabled"), "Run waits for a plan");
    let run: RunResult = decode("flight-review/oscillation-fft");
    let shown = Shown {
        key: 1,
        spec: run.spec.clone(),
        result: Some(Ok(run)),
        saved: None,
    };
    let page = render(vec![shown.clone()], None, false);
    assert!(page.contains("data-fft-run-row=\"1\"") && page.contains("data-fft-run-csv"));
    assert!(!page.contains("data-fft-run-save"), "a viewer cannot save");
    assert!(page.contains("data-fft-chart=\"runs-psd\""));
    assert!(
        page.contains("data-fft-chart=\"coherence-1\"")
            && page.contains("data-fft-chart=\"zoom-1\"")
    );
    let page = render(vec![shown], None, true);
    assert!(page.contains("data-fft-run-save"));
}

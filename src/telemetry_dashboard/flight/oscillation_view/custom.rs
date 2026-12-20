//! Custom FFT runs on a recording (GroundStation26
//! `docs/loadcell-oscillation.md` section 6): the form, the station's plan
//! (resolution, averages, bins) before running, the runs overlaid with a
//! legend, each run's CSV, and the saved runs. Advanced options sit behind a
//! disclosure. The station computes everything and refuses impossible
//! settings; the form only checks that numbers are numbers. Display only:
//! no command, no radio traffic.
use super::chart::{LevelLine, PlotLine};
use super::{
    FftOptions, Plan, PlanRequest, RunResult, RunSpec, SavedRun, SavedRuns, SignalInfo, SourceInfo,
    ThemeConfig, WindowInfo,
};
use dioxus::prelude::*;

/// Line colours of the overlaid runs, in order (readable on light and dark).
pub(crate) const RUN_COLOURS: [&str; 8] = [
    "#4e79a7", "#f28e2b", "#59a14f", "#e15759", "#b07aa1", "#76b7b2", "#c9a227", "#9c755f",
];

/// The form as typed.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct RunDraft {
    pub label: String,
    pub signal: String,
    pub source: String,
    pub range: String,
    pub from: String,
    pub to: String,
    pub window: String,
    pub kaiser_beta: String,
    pub sidelobe_db: String,
    pub method: String,
    pub segment: String,
    pub overlap: String,
    pub pad: u32,
    pub detrend: String,
    pub scale: String,
    pub nw: String,
    pub tapers: String,
    pub weighting: String,
    pub confidence: String,
    pub adc_bits: String,
    pub adc_span: String,
    pub pre_floor: bool,
    pub cross: String,
    pub zoom_from: String,
    pub zoom_to: String,
    pub zoom_points: String,
}

fn num(v: f64) -> String {
    let text = format!("{v:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn opt(v: Option<f64>) -> String {
    v.map(num).unwrap_or_default()
}

fn parse(text: &str, what: &str) -> Result<Option<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Some)
        .ok_or_else(|| format!("Enter the {what} as a number."))
}

fn need(text: &str, what: &str) -> Result<f64, String> {
    parse(text, what)?.ok_or_else(|| format!("Enter the {what}."))
}

impl RunDraft {
    pub(crate) fn from_spec(s: &RunSpec) -> Self {
        Self {
            label: s.label.clone(),
            signal: s.signal.clone(),
            source: s.source.clone(),
            range: s.range.clone(),
            from: opt(s.from_s),
            to: opt(s.to_s),
            window: s.window.clone(),
            kaiser_beta: num(s.kaiser_beta),
            sidelobe_db: num(s.sidelobe_db),
            method: s.method.clone(),
            segment: num(s.segment_s),
            overlap: num(s.overlap_pct),
            pad: s.pad.max(1),
            detrend: s.detrend.clone(),
            scale: s.scale.clone(),
            nw: num(s.nw),
            tapers: s.tapers.to_string(),
            weighting: if s.weighting.is_empty() {
                "adaptive".into()
            } else {
                s.weighting.clone()
            },
            confidence: opt(s.confidence_pct),
            adc_bits: num(s.adc_bits),
            adc_span: opt(s.adc_span),
            pre_floor: s.pre_floor,
            cross: s.cross_signal.clone().unwrap_or_default(),
            zoom_from: opt(s.zoom_from_hz),
            zoom_to: opt(s.zoom_to_hz),
            zoom_points: s.zoom_points.to_string(),
        }
    }

    /// The run to send, or what to fix first. Advanced fields are sent only
    /// while the Advanced options are open.
    pub(crate) fn spec(&self, defaults: &RunSpec, advanced: bool) -> Result<RunSpec, String> {
        let mut s = RunSpec {
            label: self.label.trim().to_owned(),
            signal: self.signal.clone(),
            source: self.source.clone(),
            range: self.range.clone(),
            window: self.window.clone(),
            method: self.method.clone(),
            pad: self.pad,
            detrend: self.detrend.clone(),
            scale: self.scale.clone(),
            ..defaults.clone()
        };
        if self.range == "custom" {
            let (a, b) = (
                need(&self.from, "range start")?,
                need(&self.to, "range end")?,
            );
            if b <= a {
                return Err("The range must end after it starts.".into());
            }
            (s.from_s, s.to_s) = (Some(a), Some(b));
        } else {
            (s.from_s, s.to_s) = (None, None);
        }
        if self.method == "welch" {
            s.segment_s = need(&self.segment, "segment length")?;
            s.overlap_pct = need(&self.overlap, "overlap")?;
        }
        if !advanced {
            s.confidence_pct = None;
            s.adc_span = None;
            s.pre_floor = false;
            s.cross_signal = None;
            s.zoom_from_hz = None;
            s.zoom_to_hz = None;
            return Ok(s);
        }
        if self.window == "kaiser" {
            s.kaiser_beta = need(&self.kaiser_beta, "Kaiser β")?;
        }
        if self.window == "dolph_chebyshev" {
            s.sidelobe_db = need(&self.sidelobe_db, "sidelobe level")?;
        }
        if self.method == "multitaper" {
            s.nw = need(&self.nw, "time-bandwidth NW")?;
            s.tapers = need(&self.tapers, "number of tapers")?.round().max(0.0) as u32;
            s.weighting = self.weighting.clone();
        }
        s.confidence_pct = parse(&self.confidence, "confidence level")?;
        s.adc_bits = need(&self.adc_bits, "ADC bits")?;
        s.adc_span = parse(&self.adc_span, "ADC full-scale span")?;
        s.pre_floor = self.pre_floor;
        s.cross_signal = (!self.cross.is_empty()).then(|| self.cross.clone());
        match (
            parse(&self.zoom_from, "zoom start")?,
            parse(&self.zoom_to, "zoom end")?,
        ) {
            (Some(a), Some(b)) => {
                (s.zoom_from_hz, s.zoom_to_hz) = (Some(a), Some(b));
                s.zoom_points = need(&self.zoom_points, "zoom points")?.round().max(0.0) as u32;
            }
            (None, None) => (s.zoom_from_hz, s.zoom_to_hz) = (None, None),
            _ => return Err("Enter both ends of the zoom band, or neither.".into()),
        }
        Ok(s)
    }
}

/// The source a run would read, from the station's list.
pub(crate) fn source_of<'a>(
    o: &'a FftOptions,
    d: &RunDraft,
) -> Option<(&'a SignalInfo, &'a SourceInfo)> {
    let signal = o.signals.iter().find(|s| s.key == d.signal)?;
    let source = signal.sources.iter().find(|s| s.id == d.source)?;
    Some((signal, source))
}

/// The sample rate and about how many samples the run would see: the range
/// cut to where the source has data. `None` when it has none there.
pub(crate) fn samples_for(
    o: &FftOptions,
    windows: &[WindowInfo],
    d: &RunDraft,
) -> Option<(f64, usize)> {
    let (_, src) = source_of(o, d)?;
    let rate = src.sample_rate_hz.filter(|r| *r > 0.0)?;
    let (a, b) = if d.range == "custom" {
        (parse(&d.from, "").ok()??, parse(&d.to, "").ok()??)
    } else {
        let w = windows.iter().find(|w| w.id == d.range)?;
        (w.from_s, w.to_s)
    };
    let a = a.max(src.from_s.unwrap_or(a));
    let b = b.min(src.to_s.unwrap_or(b));
    (b > a).then(|| (rate, ((b - a) * rate).floor() as usize + 1))
}

/// The plan as one line.
pub(crate) fn plan_text(p: &Plan) -> String {
    let mut parts = vec![
        format!("{} samples at {} Hz", p.samples, num(p.sample_rate_hz)),
        format!(
            "{} average{}",
            p.averages,
            if p.averages == 1 { "" } else { "s" }
        ),
        format!("{} bins (FFT {})", p.bins, p.fft_size),
        format!("resolution {} Hz", num(p.resolution_hz)),
        format!("ENBW {:.2} bins", p.enbw_bins),
        format!("effective resolution {} Hz", num(p.effective_resolution_hz)),
    ];
    if p.dof > 0.0 {
        parts.push(format!("{:.1} degrees of freedom", p.dof));
    }
    parts.join(" · ")
}

/// A query value, percent-encoded.
pub(crate) fn query_value(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// One run on the page: computed (or being computed), and saved or not.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub key: u64,
    pub spec: RunSpec,
    pub result: Option<Result<RunResult, String>>,
    pub saved: Option<SavedRun>,
}

/// The overlay lines of the runs with one value unit.
pub(crate) fn overlay(runs: &[(usize, &RunResult)]) -> (Vec<PlotLine>, Vec<LevelLine>) {
    let mut lines = Vec::new();
    let mut levels = Vec::new();
    for (i, r) in runs {
        let colour = RUN_COLOURS[i % RUN_COLOURS.len()].to_owned();
        lines.push(PlotLine {
            label: r.label.clone(),
            color: colour.clone(),
            dashed: false,
            points: r.spectrum.clone(),
        });
        if let Some(c) = &r.confidence {
            for (factor, end) in [(c.lower, "lower"), (c.upper, "upper")] {
                lines.push(PlotLine {
                    label: format!("{}: {:.0} % band, {end}", r.label, c.level_pct),
                    color: colour.clone(),
                    dashed: true,
                    points: r.spectrum.iter().map(|p| [p[0], p[1] * factor]).collect(),
                });
            }
        }
        if !r.pre_floor.is_empty() {
            lines.push(PlotLine {
                label: format!("{}: measured pre-ignition floor", r.label),
                color: colour.clone(),
                dashed: true,
                points: r.pre_floor.clone(),
            });
        }
        if let Some(a) = &r.adc_floor {
            levels.push(LevelLine {
                label: format!("{}: {}-bit ADC floor", r.label, num(a.bits)),
                color: colour,
                value: a.value,
            });
        }
    }
    (lines, levels)
}

/// The Advanced disclosure's remembered-section id.
pub(super) const ADVANCED_SECTION: &str = "flight.loadcell_fft.advanced";

#[component]
pub(crate) fn CustomFft(
    theme: ThemeConfig,
    /// The analysis path (`.../oscillation`).
    base: String,
    options: FftOptions,
    windows: Vec<WindowInfo>,
    saved: Vec<SavedRun>,
    can_save: bool,
    db: bool,
    log_freq: bool,
) -> Element {
    let factory = super::super::station_settings_request::use_factory();
    let defaults = options.defaults.clone();
    let mut draft = use_signal(|| RunDraft::from_spec(&defaults));
    // Remembered on this device like every disclosure (remembered_details).
    let mut advanced = use_signal(|| {
        crate::telemetry_dashboard::remembered_details::is_open(ADVANCED_SECTION, false)
    });
    let mut plan = use_signal(|| None::<Result<Plan, String>>);
    let mut plan_seq = use_signal(|| 0u64);
    let mut runs = use_signal(Vec::<Shown>::new);
    let mut next_key = use_signal(|| 1u64);
    let mut message = use_signal(|| None::<(bool, String)>);
    let mut busy = use_signal(|| false);
    let base_signal = use_signal(|| base.clone());
    // The saved runs, computed once each (the station keeps the settings).
    let saved_for_effect = saved.clone();
    use_effect(use_reactive!(|saved_for_effect| {
        let base = base_signal.peek().clone();
        let known: Vec<String> = runs
            .peek()
            .iter()
            .filter_map(|r| r.saved.as_ref().map(|s| s.id.clone()))
            .collect();
        for s in saved_for_effect
            .into_iter()
            .filter(|s| !known.contains(&s.id))
        {
            let key = *next_key.peek();
            next_key.set(key + 1);
            runs.write().push(Shown {
                key,
                spec: s.spec.clone(),
                result: None,
                saved: Some(s.clone()),
            });
            let request = factory.post::<RunSpec, RunResult>(&format!("{base}/fft"), &s.spec);
            spawn(async move {
                let reply = request.await;
                if let Some(r) = runs.write().iter_mut().find(|r| r.key == key) {
                    r.result = Some(reply);
                }
            });
        }
    }));
    // The plan of what the form says, before running.
    let options_for_plan = options.clone();
    let windows_for_plan = windows.clone();
    use_effect(move || {
        let d = draft();
        let open = advanced();
        let seq = *plan_seq.peek() + 1;
        plan_seq.set(seq);
        let spec = match d.spec(&options_for_plan.defaults, open) {
            Ok(s) => s,
            Err(e) => {
                plan.set(Some(Err(e)));
                return;
            }
        };
        let Some((rate, samples)) = samples_for(&options_for_plan, &windows_for_plan, &d) else {
            plan.set(Some(Err(
                "The chosen source has no samples in this range.".into()
            )));
            return;
        };
        let request = factory.post::<PlanRequest, Plan>(
            "/api/flight_review/fft_plan",
            &PlanRequest {
                spec,
                sample_rate_hz: rate,
                samples,
            },
        );
        spawn(async move {
            let reply = request.await;
            if *plan_seq.peek() == seq {
                plan.set(Some(reply.map_err(|e| super::super::igt::refusal(&e))));
            }
        });
    });
    let defaults_run = options.defaults.clone();
    let mut run = move || {
        if *busy.peek() {
            return;
        }
        let spec = match draft.peek().spec(&defaults_run, *advanced.peek()) {
            Ok(s) => s,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let key = *next_key.peek();
        next_key.set(key + 1);
        runs.write().push(Shown {
            key,
            spec: spec.clone(),
            result: None,
            saved: None,
        });
        busy.set(true);
        message.set(None);
        let request =
            factory.post::<RunSpec, RunResult>(&format!("{}/fft", base_signal.peek()), &spec);
        spawn(async move {
            let reply = request.await.map_err(|e| super::super::igt::refusal(&e));
            if let Err(e) = &reply {
                message.set(Some((false, format!("Not run: {e}"))));
            }
            if let Some(r) = runs.write().iter_mut().find(|r| r.key == key) {
                r.result = Some(reply);
            }
            busy.set(false);
        });
    };
    let mut download = move |spec: RunSpec| {
        let owner = match super::super::recording_download::ExportOwner::capture() {
            Ok(owner) => owner,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let json = serde_json::to_string(&spec).unwrap_or_default();
        let path = format!("{}/fft.csv?spec={}", base_signal.peek(), query_value(&json));
        let name: String = spec
            .label
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let file = format!(
            "fft-run-{}.csv",
            if name.is_empty() { "run".into() } else { name }
        );
        spawn(async move {
            let result =
                super::super::recording_download::download_csv_path_owned(&path, &file, owner)
                    .await;
            message.set(Some((result.is_ok(), result.unwrap_or_else(|e| e))));
        });
    };
    let save = move |key: u64| {
        let Some(spec) = runs
            .peek()
            .iter()
            .find(|r| r.key == key)
            .map(|r| r.spec.clone())
        else {
            return;
        };
        let owner = factory.capture();
        let request = super::super::station_settings_request::put_captured::<RunSpec, SavedRuns>(
            &format!("{}/runs", base_signal.peek()),
            &spec,
            owner,
        );
        let label = if spec.label.is_empty() {
            "a run".to_owned()
        } else {
            spec.label.clone()
        };
        spawn(async move {
            let Some(asked) = super::super::setting_confirm::ask(
                "loadcell_oscillation",
                "not saved".to_owned(),
                format!("saved custom FFT run: {label}"),
            )
            .await
            else {
                return;
            };
            match request.await {
                Ok(list) => {
                    asked.record();
                    let newest = list.runs.last().cloned();
                    if let Some(r) = runs.write().iter_mut().find(|r| r.key == key) {
                        r.saved = newest;
                    }
                    message.set(Some((true, "Run saved with the recording.".into())));
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not saved: {}", super::super::igt::refusal(&e)),
                ))),
            }
        });
    };
    let mut remove = move |key: u64| {
        let saved = runs
            .peek()
            .iter()
            .find(|r| r.key == key)
            .and_then(|r| r.saved.clone());
        let Some(saved) = saved.filter(|_| can_save) else {
            runs.write().retain(|r| r.key != key);
            return;
        };
        let owner = factory.capture();
        let request = super::super::station_settings_request::delete_captured::<SavedRuns>(
            &format!("{}/runs/{}", base_signal.peek(), saved.id),
            owner,
        );
        let label = saved.spec.label.clone();
        spawn(async move {
            let Some(asked) = super::super::setting_confirm::ask(
                "loadcell_oscillation",
                format!("saved custom FFT run: {label}"),
                "removed".to_owned(),
            )
            .await
            else {
                return;
            };
            match request.await {
                Ok(_) => {
                    asked.record();
                    runs.write().retain(|r| r.key != key);
                    message.set(Some((true, "Saved run removed.".into())));
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not removed: {}", super::super::igt::refusal(&e)),
                ))),
            }
        });
    };
    rsx! {
        CustomFftView {
            theme, options, windows, can_save, db, log_freq,
            draft: draft(), advanced: advanced(), plan: plan(), runs: runs(), busy: busy(), message: message(),
            on_draft: move |d: RunDraft| draft.set(d),
            on_advanced: move |open: bool| advanced.set(open),
            on_run: move |_| run(),
            on_download: move |spec: RunSpec| download(spec),
            on_save: move |key: u64| save(key),
            on_remove: move |key: u64| remove(key),
        }
    }
}

#[path = "custom_view.rs"]
mod view;
pub(crate) use view::CustomFftView;

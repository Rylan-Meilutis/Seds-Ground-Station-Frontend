//! Load-cell FFT analysis of a recorded fire or flight (GroundStation26
//! `docs/loadcell-oscillation.md`): each stand load cell's spectrum over a
//! window of the recording (zoom, pan, hover readout, linear or dB, log
//! frequency, harmonic markers, the quiet, burn and tail spectra), its peak
//! table with the station's likely stand resonances, a spectrogram, the
//! station's recommended zero-phase filter (on by default; Off and Manual
//! stay available) with its effect on the burn values, custom FFT runs, and
//! the export ZIP. Recorded data only: the station computes everything,
//! serves the channel names, units, windows and reasons, and never changes
//! the recording. Previewing is open to every viewer; saving is shown only
//! when the station says the account may (`can_save`).
use super::burn_report_view::{encode_segment, trace_source_name};
use super::layout::ThemeConfig;
use dioxus::prelude::*;

#[path = "oscillation_view/chart.rs"]
mod chart;
#[path = "oscillation_view/custom.rs"]
mod custom;
#[cfg(test)]
#[path = "oscillation_view/custom_tests.rs"]
mod custom_tests;
#[path = "oscillation_view/loaded.rs"]
mod loaded;
#[path = "oscillation_view/peaks.rs"]
mod peaks;
#[path = "oscillation_view/spectrogram.rs"]
mod spectrogram;
#[cfg(test)]
#[path = "oscillation_view/tests.rs"]
mod tests;
#[path = "oscillation_view/types.rs"]
mod types;
use loaded::Loaded;
pub(crate) use types::*;

pub(crate) fn analysis_path(recording: &str) -> String {
    format!(
        "/api/flight_review/recording/{}/oscillation",
        encode_segment(recording)
    )
}

/// The filter modes, in the order shown, with their labels.
pub(crate) const MODES: [(&str, &str); 3] = [
    ("auto", "Recommended"),
    ("off", "Off"),
    ("manual", "Manual"),
];

/// The choices being edited, as typed.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Draft {
    pub window: String,
    pub custom_from: String,
    pub custom_to: String,
    pub mode: String,
    pub notches: Vec<Notch>,
    pub lowpass: String,
}

fn number_text(v: f64) -> String {
    let text = format!("{v:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Draft {
    /// The station's settings. The manual notches start from the filter in
    /// effect (the recommendation, when that is applied), so switching to
    /// Manual changes nothing until the user does.
    pub(crate) fn from_analysis(a: &Analysis) -> Self {
        let custom = a
            .windows
            .iter()
            .find(|w| w.id == "custom")
            .cloned()
            .unwrap_or_default();
        let mode = if a.settings.mode.is_empty() {
            "auto".to_owned()
        } else {
            a.settings.mode.clone()
        };
        let (notches, lowpass) = if mode == "auto" {
            (a.recommended.notches.clone(), a.recommended.lowpass_hz)
        } else {
            (a.settings.notches.clone(), a.settings.lowpass_hz)
        };
        Self {
            window: if a.settings.window.is_empty() {
                a.window.id.clone()
            } else {
                a.settings.window.clone()
            },
            custom_from: number_text(custom.from_s),
            custom_to: number_text(custom.to_s),
            mode,
            notches,
            lowpass: lowpass.map(number_text).unwrap_or_default(),
        }
    }
    /// The settings to send, or what to fix first.
    pub(crate) fn settings(&self, base: &Settings) -> Result<Settings, String> {
        let parse = |text: &str, what: &str| -> Result<Option<f64>, String> {
            let text = text.trim();
            if text.is_empty() {
                return Ok(None);
            }
            text.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(Some)
                .ok_or_else(|| format!("Enter the {what} as a number."))
        };
        let (custom_from_s, custom_to_s) = if self.window == "custom" {
            match (
                parse(&self.custom_from, "window start")?,
                parse(&self.custom_to, "window end")?,
            ) {
                (Some(a), Some(b)) if b > a => (Some(a), Some(b)),
                (Some(_), Some(_)) => return Err("The window must end after it starts.".into()),
                _ => return Err("Enter the window start and end in seconds.".into()),
            }
        } else {
            (None, None)
        };
        let manual = self.mode == "manual";
        let lowpass_hz = if manual {
            parse(&self.lowpass, "low-pass frequency")?
        } else {
            None
        };
        if lowpass_hz.is_some_and(|v| v <= 0.0) {
            return Err("The low-pass frequency must be above 0 Hz.".into());
        }
        if manual && self.notches.is_empty() && lowpass_hz.is_none() {
            return Err(
                "A manual filter needs a notch or a low-pass: add a peak's notch or enter a low-pass."
                    .into(),
            );
        }
        Ok(Settings {
            window: self.window.clone(),
            custom_from_s,
            custom_to_s,
            mode: if self.mode.is_empty() {
                "auto".into()
            } else {
                self.mode.clone()
            },
            notches: if manual {
                self.notches.clone()
            } else {
                Vec::new()
            },
            lowpass_hz,
            ..base.clone()
        })
    }
    fn has_notch(&self, notch: &Notch, tolerance_hz: f64) -> bool {
        self.notches
            .iter()
            .any(|n| (n.freq_hz - notch.freq_hz).abs() <= tolerance_hz)
    }
    /// Ticks or unticks a notch of the manual filter.
    pub(crate) fn toggle(&mut self, notch: Notch, tolerance_hz: f64) {
        if self.has_notch(&notch, tolerance_hz) {
            self.notches
                .retain(|n| (n.freq_hz - notch.freq_hz).abs() > tolerance_hz);
        } else {
            self.notches.push(notch);
        }
    }
    /// Adds a peak's notch to the manual filter (switching to Manual).
    pub(crate) fn add_notch(&mut self, notch: Notch, tolerance_hz: f64) {
        self.mode = "manual".into();
        if !self.has_notch(&notch, tolerance_hz) {
            self.notches.push(notch);
        }
    }
}

/// How close a notch must be to a peak to count as its notch, Hz.
fn tolerance(channel: &ChannelResult) -> f64 {
    channel
        .effective_resolution_hz
        .or(channel.resolution_hz)
        .unwrap_or(0.0)
        .max(0.01)
}

fn signed(v: f64, digits: usize) -> String {
    if v >= 0.0 {
        format!("+{v:.digits$}")
    } else {
        format!("−{:.digits$}", v.abs())
    }
}

/// One derived value as shown: raw → filtered and the change.
pub(crate) fn derived_text(d: &DerivedRow) -> String {
    let digits = if d.unit == "s" { 3 } else { 1 };
    let change = match d.change_pct {
        Some(p) => format!(" ({} %)", signed(p, 2)),
        None => String::new(),
    };
    format!(
        "{:.digits$} {unit} → {:.digits$} {unit}{change}",
        d.raw,
        d.filtered,
        unit = d.unit
    )
}

/// The filter line: which filter is applied and how much it changed the
/// impulse.
pub(crate) fn filter_status(a: &Analysis) -> String {
    let label = if a.mode_label.is_empty() {
        a.mode.clone()
    } else {
        a.mode_label.clone()
    };
    let impulse = a
        .impulse_change_pct
        .map(|p| format!(" Total impulse changed {} %.", signed(p, 2)))
        .unwrap_or_default();
    match (a.mode.as_str(), a.applied) {
        ("off", _) => "Filter off: the readings are analysed as recorded.".into(),
        (_, true) => format!("{label} filter applied: {}.{impulse}", a.filter_label),
        ("auto", false) => "Recommended filter: nothing to remove, so nothing is filtered.".into(),
        _ => format!("{label} filter: nothing applied."),
    }
}

/// A window choice as shown: its label and span.
pub(crate) fn window_text(w: &WindowInfo) -> String {
    if w.id == "custom" {
        return w.label.clone();
    }
    format!("{} ({:.1} to {:.1} s)", w.label, w.from_s, w.to_s)
}

/// The facts about one channel's spectrum.
pub(crate) fn channel_rows(c: &ChannelResult) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if !c.sources.is_empty() {
        let names: Vec<&str> = c.sources.iter().map(|s| trace_source_name(s)).collect();
        rows.push(("Source".to_owned(), names.join(", ")));
    }
    if let Some(rate) = c.sample_rate_hz {
        rows.push((
            "Sample rate".to_owned(),
            format!(
                "{rate:.0} Hz{}",
                if c.resampled { " (resampled)" } else { "" }
            ),
        ));
    }
    if c.samples > 0 {
        let fft = c
            .fft_size
            .map(|n| format!(", FFT {n} points"))
            .unwrap_or_default();
        rows.push(("Samples".to_owned(), format!("{}{fft}", c.samples)));
    }
    if !c.window_name.is_empty() {
        let detrend = if c.detrend.is_empty() {
            String::new()
        } else {
            format!(", {} detrend", c.detrend)
        };
        rows.push(("Window".to_owned(), format!("{}{detrend}", c.window_name)));
    }
    if let Some(res) = c.resolution_hz {
        rows.push(("Resolution".to_owned(), format!("{} Hz", number_text(res))));
    }
    if let (Some(enbw), Some(eff)) = (c.enbw_bins, c.effective_resolution_hz) {
        rows.push((
            "ENBW".to_owned(),
            format!(
                "{enbw:.2} bins (effective resolution {} Hz)",
                number_text(eff)
            ),
        ));
    }
    if let Some(step) = c.step_hz {
        rows.push((
            "Shown at".to_owned(),
            format!("{} Hz steps, peak-held", number_text(step)),
        ));
    }
    rows
}

/// The spectrum display choices, shared by the channels and the runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewOptions {
    pub db: bool,
    pub log_freq: bool,
    pub window_spectra: bool,
    /// The peak (1-based, of the first channel with peaks) whose harmonics are marked.
    pub harmonics_of: Option<usize>,
    /// A frequency span to show (from a peak's Zoom).
    pub focus: Option<(f64, f64)>,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            db: true,
            log_freq: false,
            window_spectra: false,
            harmonics_of: None,
            focus: None,
        }
    }
}

#[component]
pub(crate) fn OscillationSection(theme: ThemeConfig, recording: String) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut analysis = use_signal(|| None::<Result<Analysis, String>>);
    let mut draft = use_signal(Draft::default);
    let mut view = use_signal(ViewOptions::default);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<(bool, String)>);
    let mut rec = use_signal(|| recording.clone());
    let id = recording.clone();
    use_effect(use_reactive!(|id| {
        // Another recording in the same place: start again from its analysis.
        if *rec.peek() != id {
            rec.set(id.clone());
        }
        analysis.set(None);
        message.set(None);
        view.set(ViewOptions::default());
        let request = factory.get::<Analysis>(&analysis_path(&id));
        spawn(async move {
            let reply = request.await;
            if let Ok(a) = &reply {
                draft.set(Draft::from_analysis(a));
            }
            analysis.set(Some(reply));
        });
    }));
    let base = move || {
        analysis
            .peek()
            .as_ref()
            .and_then(|a| a.as_ref().ok())
            .map(|a| a.settings.clone())
            .unwrap_or_default()
    };
    let mut apply = move || {
        if *busy.peek() {
            return;
        }
        let settings = match draft.peek().settings(&base()) {
            Ok(s) => s,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        busy.set(true);
        message.set(None);
        let path = format!("{}/preview", analysis_path(&rec.peek()));
        let request = factory.post::<Settings, Analysis>(&path, &settings);
        spawn(async move {
            match request.await {
                Ok(a) => analysis.set(Some(Ok(a))),
                Err(e) => message.set(Some((false, format!("Not applied: {e}")))),
            }
            busy.set(false);
        });
    };
    let mut save = move || {
        if *busy.peek() {
            return;
        }
        let settings = match draft.peek().settings(&base()) {
            Ok(s) => s,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let current = analysis
            .peek()
            .as_ref()
            .and_then(|a| a.as_ref().ok())
            .map(|a| (a.settings.clone(), a.settings_origin.clone()))
            .unwrap_or_default();
        let describe = |s: &Settings| -> String {
            let mode = MODES
                .iter()
                .find(|m| m.0 == s.mode)
                .map_or(s.mode.as_str(), |m| m.1);
            let mut parts = vec![format!("window {}", s.window), format!("filter {mode}")];
            for n in &s.notches {
                parts.push(format!("notch {:.1} Hz (Q {:.1})", n.freq_hz, n.q));
            }
            if let Some(f) = s.lowpass_hz {
                parts.push(format!("low-pass {f:.1} Hz"));
            }
            parts.join(", ")
        };
        let from = if current.1 == "saved" {
            describe(&current.0)
        } else {
            "nothing saved (Recommended)".to_owned()
        };
        let to = describe(&settings);
        busy.set(true);
        message.set(None);
        let owner = factory.capture();
        let path = format!("{}/settings", analysis_path(&rec.peek()));
        let request = super::station_settings_request::put_captured::<Settings, Analysis>(
            &path, &settings, owner,
        );
        spawn(async move {
            let Some(asked) = super::setting_confirm::ask("loadcell_oscillation", from, to).await
            else {
                busy.set(false);
                return;
            };
            match request.await {
                Ok(a) => {
                    asked.record();
                    analysis.set(Some(Ok(a)));
                    message.set(Some((true, "Saved for this fire.".into())));
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not saved: {}", super::igt::refusal(&e)),
                ))),
            }
            busy.set(false);
        });
    };
    let mut download = move |zip: bool| {
        let owner = match super::recording_download::ExportOwner::capture() {
            Ok(owner) => owner,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let rec = rec.peek().clone();
        let ext = if zip { "zip" } else { "csv" };
        let path = format!("{}/export.{ext}", analysis_path(&rec));
        let file = format!(
            "loadcell-fft-{}.{ext}",
            rec.trim_end_matches(".db").replace(['.', '/'], "_")
        );
        if zip {
            message.set(Some((true, "Preparing the export…".into())));
        }
        spawn(async move {
            let result =
                super::recording_download::download_csv_path_owned(&path, &file, owner).await;
            message.set(Some((result.is_ok(), result.unwrap_or_else(|e| e))));
        });
    };
    rsx! {
        OscillationView {
            theme, recording: recording.clone(), analysis: analysis(), draft: draft(), view: view(), busy: busy(), message: message(),
            on_draft: move |d: Draft| draft.set(d),
            on_view: move |v: ViewOptions| view.set(v),
            on_apply: move |_| apply(),
            on_mode: move |mode: String| {
                let mut next = draft.peek().clone();
                next.mode = mode.clone();
                let valid = next.settings(&base()).is_ok();
                draft.set(next);
                // Recommended and Off apply at once; Manual once it has a filter.
                if valid {
                    apply();
                } else {
                    message.set(None);
                }
            },
            on_add_notch: move |(notch, tol): (Notch, f64)| {
                let mut next = draft.peek().clone();
                next.add_notch(notch, tol);
                draft.set(next);
                apply();
            },
            on_save: move |_| save(),
            on_download: move |zip: bool| download(zip),
        }
    }
}

/// Buttons keep their content width but may wrap at large text on a phone.
const BUTTON_CSS: &str = ".gs26-dashboard-shell [data-oscillation] .gs-btn{max-width:100%;min-height:44px;height:auto!important;line-height:1.4!important;white-space:normal;overflow-wrap:anywhere}";

#[component]
pub(crate) fn OscillationView(
    theme: ThemeConfig,
    recording: String,
    analysis: Option<Result<Analysis, String>>,
    draft: Draft,
    view: ViewOptions,
    busy: bool,
    message: Option<(bool, String)>,
    on_draft: EventHandler<Draft>,
    on_view: EventHandler<ViewOptions>,
    on_apply: EventHandler<()>,
    on_mode: EventHandler<String>,
    on_add_notch: EventHandler<(Notch, f64)>,
    on_save: EventHandler<()>,
    on_download: EventHandler<bool>,
) -> Element {
    rsx! {
        section { "data-oscillation": "", style: "display:grid;gap:8px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            style { {BUTTON_CSS} }
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title: "Load-cell FFT analysis".to_owned(), level: 3,
                info: "The station takes the spectrum of each load cell over the chosen window of this recording (4-term Blackman-Harris window, linear detrend), lists its strongest peaks and draws a spectrogram. A sharp peak, or one that is also there before ignition, is likely the stand or structure ringing.\n\nThe recommended filter is on by default: notches on likely stand resonances above the thrust's own bandwidth, and a low-pass well above that bandwidth when broadband ripple remains. The line under the filter choice says what is applied and how much it changed the impulse. Choose Off for the readings as recorded, or Manual to pick notches and a low-pass. An administrator can save the choice for this fire.\n\nZoom with a pinch or Ctrl/Command and scroll, drag to pan, and hover for values. The recorded samples are never changed: filtered series are separate copies. The export ZIP holds every FFT bin, the readings, the thrust and the settings.".to_owned()
            }
            match analysis {
                None => rsx! { p { role: "status", "Computing the spectrum…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "No FFT analysis: {crate::telemetry_dashboard::review_details::read_problem(&e)}" } },
                Some(Ok(a)) => rsx! { Loaded { theme: theme.clone(), recording, a, draft, view, busy, message, on_draft, on_view, on_apply, on_mode, on_add_notch, on_save, on_download } },
            }
        }
    }
}

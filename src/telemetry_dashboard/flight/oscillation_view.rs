//! Load-cell oscillation review of a recorded fire or flight (GroundStation26
//! `docs/loadcell-oscillation.md`): the spectrum of each stand load cell over
//! a window of the recording, its peaks with the station's likely stand
//! resonances, and a zero-phase notch / low-pass of the derived thrust with
//! its effect on the burn values. Recorded data only: the station computes
//! everything, serves the channel names, units, windows and reasons, and
//! never changes the recording. Previewing a filter is open to every viewer;
//! saving it is shown only when the station says the account may
//! (`can_save`).
use super::burn_report_view::{encode_segment, trace_source_name};
use super::flight_review_view::{ChartLine, ReviewChart};
use super::layout::ThemeConfig;
use crate::telemetry_dashboard::{list_keys, review_details};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[path = "oscillation_view/chart.rs"]
mod chart;
#[cfg(test)]
#[path = "oscillation_view/tests.rs"]
mod tests;
pub(crate) use chart::SpectrumChart;

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Notch {
    pub freq_hz: f64,
    pub q: f64,
}

/// The review settings as the station serves and takes them. The detection
/// thresholds are the station's and pass through unchanged.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Settings {
    pub window: String,
    pub custom_from_s: Option<f64>,
    pub custom_to_s: Option<f64>,
    pub resolution_hz: Option<f64>,
    pub notches: Vec<Notch>,
    pub lowpass_hz: Option<f64>,
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    pub thresholds: serde_json::Value,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct WindowInfo {
    pub id: String,
    pub label: String,
    pub from_s: f64,
    pub to_s: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PeakRow {
    pub freq_hz: f64,
    pub amplitude: f64,
    pub floor: f64,
    pub prominence_db: f64,
    pub width_hz: Option<f64>,
    pub q: Option<f64>,
    pub narrow: bool,
    pub in_reference_window: Option<bool>,
    pub likely_stand_resonance: bool,
    pub suggested_notch: Notch,
    pub reasons: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ChannelResult {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub sources: Vec<String>,
    pub samples: usize,
    pub sample_rate_hz: Option<f64>,
    pub nyquist_hz: Option<f64>,
    pub resampled: bool,
    pub gaps: usize,
    pub max_gap_s: Option<f64>,
    pub over_range_samples: usize,
    pub resolution_hz: Option<f64>,
    pub segment_samples: Option<usize>,
    pub segments: Option<usize>,
    pub spectrum: Vec<[f64; 2]>,
    pub spectrum_filtered: Vec<[f64; 2]>,
    pub peaks: Vec<PeakRow>,
    pub raw: Vec<[f64; 2]>,
    pub filtered: Vec<[f64; 2]>,
    pub filters_applied: Vec<String>,
    pub notes: Vec<String>,
    pub error: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct DerivedRow {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub raw: f64,
    pub filtered: f64,
    pub change: f64,
    pub change_pct: Option<f64>,
    pub flag: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Saved {
    pub saved_by: String,
    pub saved_ms: i64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Analysis {
    pub format: String,
    pub version: u32,
    pub source_id: String,
    pub label: String,
    pub simulated: bool,
    pub ignition_ms: i64,
    pub burn_end_s: f64,
    pub settings: Settings,
    pub settings_origin: String,
    pub saved: Option<Saved>,
    pub can_save: bool,
    pub windows: Vec<WindowInfo>,
    pub window: WindowInfo,
    pub reference_window: Option<WindowInfo>,
    pub channels: Vec<ChannelResult>,
    pub filter_label: String,
    pub derived: Vec<DerivedRow>,
    pub thrust_raw: Vec<[f64; 2]>,
    pub thrust_filtered: Vec<[f64; 2]>,
    pub suggested_notches: Vec<Notch>,
    pub notes: Vec<String>,
}

pub(crate) fn analysis_path(recording: &str) -> String {
    format!(
        "/api/flight_review/recording/{}/oscillation",
        encode_segment(recording)
    )
}

/// The choices being edited, as typed.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Draft {
    pub window: String,
    pub custom_from: String,
    pub custom_to: String,
    pub notches: Vec<Notch>,
    pub lowpass: String,
}

fn number_text(v: f64) -> String {
    let text = format!("{v:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Draft {
    /// The station's settings; without any notch, the station's suggested
    /// notches for its likely stand resonances are ticked (applied only when
    /// the user chooses Apply).
    pub(crate) fn from_analysis(a: &Analysis) -> Self {
        let custom = a
            .windows
            .iter()
            .find(|w| w.id == "custom")
            .cloned()
            .unwrap_or_default();
        let notches = if a.settings.notches.is_empty() && a.settings.lowpass_hz.is_none() {
            a.suggested_notches.clone()
        } else {
            a.settings.notches.clone()
        };
        Self {
            window: if a.settings.window.is_empty() {
                a.window.id.clone()
            } else {
                a.settings.window.clone()
            },
            custom_from: number_text(custom.from_s),
            custom_to: number_text(custom.to_s),
            notches,
            lowpass: a.settings.lowpass_hz.map(number_text).unwrap_or_default(),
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
        let lowpass_hz = parse(&self.lowpass, "low-pass frequency")?;
        if lowpass_hz.is_some_and(|v| v <= 0.0) {
            return Err("The low-pass frequency must be above 0 Hz.".into());
        }
        Ok(Settings {
            window: self.window.clone(),
            custom_from_s,
            custom_to_s,
            notches: self.notches.clone(),
            lowpass_hz,
            ..base.clone()
        })
    }
    fn has_notch(&self, notch: &Notch, tolerance_hz: f64) -> bool {
        self.notches
            .iter()
            .any(|n| (n.freq_hz - notch.freq_hz).abs() <= tolerance_hz)
    }
    /// Ticks or unticks the notch of a peak.
    pub(crate) fn toggle(&mut self, notch: Notch, tolerance_hz: f64) {
        if self.has_notch(&notch, tolerance_hz) {
            self.notches
                .retain(|n| (n.freq_hz - notch.freq_hz).abs() > tolerance_hz);
        } else {
            self.notches.push(notch);
        }
    }
}

/// How close a notch must be to a peak to count as its notch, Hz.
fn tolerance(channel: &ChannelResult) -> f64 {
    channel.resolution_hz.unwrap_or(0.0).max(0.01)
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

/// One peak as shown.
pub(crate) fn peak_text(p: &PeakRow, unit: &str) -> String {
    let mut text = format!(
        "{:.2} Hz · {:.3} {unit} · {:.0} dB above the noise",
        p.freq_hz, p.amplitude, p.prominence_db
    );
    if let Some(q) = p.q {
        text += &format!(" · Q {q:.0}");
    }
    text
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
    if let Some(res) = c.resolution_hz {
        let detail = match (c.segments, c.segment_samples) {
            (Some(n), Some(len)) => format!(
                " ({n} segment{} of {len} samples)",
                if n == 1 { "" } else { "s" }
            ),
            _ => String::new(),
        };
        rows.push(("Resolution".to_owned(), format!("{res:.3} Hz{detail}")));
    }
    if c.samples > 0 {
        rows.push(("Samples".to_owned(), c.samples.to_string()));
    }
    rows
}

#[component]
pub(crate) fn OscillationSection(theme: ThemeConfig, recording: String) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut analysis = use_signal(|| None::<Result<Analysis, String>>);
    let mut draft = use_signal(Draft::default);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<(bool, String)>);
    let mut rec = use_signal(|| recording.clone());
    let id = recording.clone();
    use_effect(use_reactive!(|id| {
        // Another recording in the same place: start again from its review.
        if *rec.peek() != id {
            rec.set(id.clone());
        }
        analysis.set(None);
        message.set(None);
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
            let mut parts = vec![format!("window {}", s.window)];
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
            "nothing saved".to_owned()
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
                    message.set(Some((true, "Saved.".into())));
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not saved: {}", super::igt::refusal(&e)),
                ))),
            }
            busy.set(false);
        });
    };
    let mut download = move || {
        let owner = match super::recording_download::ExportOwner::capture() {
            Ok(owner) => owner,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let rec = rec.peek().clone();
        let path = format!("{}/export.csv", analysis_path(&rec));
        let file = format!(
            "loadcell-oscillation-{}.csv",
            rec.trim_end_matches(".db").replace(['.', '/'], "_")
        );
        spawn(async move {
            let result =
                super::recording_download::download_csv_path_owned(&path, &file, owner).await;
            message.set(Some((result.is_ok(), result.unwrap_or_else(|e| e))));
        });
    };
    rsx! {
        OscillationView {
            theme, analysis: analysis(), draft: draft(), busy: busy(), message: message(),
            on_draft: move |d: Draft| draft.set(d),
            on_apply: move |_| apply(),
            on_save: move |_| save(),
            on_download: move |_| download(),
        }
    }
}

#[component]
pub(crate) fn OscillationView(
    theme: ThemeConfig,
    analysis: Option<Result<Analysis, String>>,
    draft: Draft,
    busy: bool,
    message: Option<(bool, String)>,
    on_draft: EventHandler<Draft>,
    on_apply: EventHandler<()>,
    on_save: EventHandler<()>,
    on_download: EventHandler<()>,
) -> Element {
    rsx! {
        section { "data-oscillation": "", style: "display:grid;gap:8px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title: "Load-cell oscillation".to_owned(), level: 3,
                info: "The station takes the spectrum of each load cell over the chosen window of this recording and lists its strongest peaks. A sharp peak, or one that is also there before ignition, is likely the stand or structure ringing.\n\nTick peaks to notch them out, or set a low-pass, and choose Apply to see the filtered thrust and how much the burn values change. Removing an oscillation should barely change the impulse.\n\nThe recorded samples are never changed: the filtered series is a separate copy. The CSV download uses the saved filter.".to_owned()
            }
            match analysis {
                None => rsx! { p { role: "status", "Computing the spectrum…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "No oscillation review: {crate::telemetry_dashboard::review_details::read_problem(&e)}" } },
                Some(Ok(a)) => rsx! { Loaded { theme: theme.clone(), a, draft, busy, message, on_draft, on_apply, on_save, on_download } },
            }
        }
    }
}

#[component]
fn Loaded(
    theme: ThemeConfig,
    a: Analysis,
    draft: Draft,
    busy: bool,
    message: Option<(bool, String)>,
    on_draft: EventHandler<Draft>,
    on_apply: EventHandler<()>,
    on_save: EventHandler<()>,
    on_download: EventHandler<()>,
) -> Element {
    let origin = match a.settings_origin.as_str() {
        "saved" => match &a.saved {
            Some(s) if !s.saved_by.trim().is_empty() => {
                format!("Saved filter (by {})", s.saved_by)
            }
            _ => "Saved filter".to_owned(),
        },
        "request" => "Preview, not saved".to_owned(),
        _ => "No filter saved".to_owned(),
    };
    let origin = if a.filter_label.is_empty() {
        origin
    } else {
        format!("{origin} · {}", a.filter_label)
    };
    let x_label = "s from the ignition reference".to_owned();
    let window_marks = vec![
        (a.window.from_s, "window start".to_owned()),
        (a.window.to_s, "window end".to_owned()),
    ];
    let mut notes: Vec<String> = a.notes.clone();
    let custom = draft.window == "custom";
    // Notches that belong to no listed peak (saved for another window).
    let other_notches: Vec<Notch> = draft
        .notches
        .iter()
        .copied()
        .filter(|n| {
            !a.channels.iter().any(|c| {
                c.peaks
                    .iter()
                    .any(|p| (p.suggested_notch.freq_hz - n.freq_hz).abs() <= tolerance(c))
            })
        })
        .collect();
    let thrust_unit = a
        .derived
        .iter()
        .find(|d| d.key == "peak_thrust")
        .map(|d| d.unit.clone())
        .unwrap_or_default();
    let derived_rows: Vec<(String, String)> = a
        .derived
        .iter()
        .map(|d| (d.label.clone(), derived_text(d)))
        .collect();
    let flags: Vec<String> = a.derived.iter().filter_map(|d| d.flag.clone()).collect();
    for c in &a.channels {
        notes.extend(c.notes.iter().map(|n| format!("{}: {n}", c.label)));
    }
    rsx! {
        p { style: "margin:0;color:{theme.text_muted};", "data-oscillation-origin": "{a.settings_origin}", "{origin}" }
        div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
            label { style: "display:grid;gap:4px;", "Window"
                select { "aria-label": "Window", "data-oscillation-window": "", value: "{draft.window}",
                    onchange: {
                        let draft = draft.clone();
                        move |e: Event<FormData>| on_draft.call(Draft { window: e.value(), ..draft.clone() })
                    },
                    for (window_key, w) in list_keys::keyed(a.windows.clone(), |w| w.id.clone()) {
                        option { key: "{window_key}", value: "{w.id}", selected: w.id == draft.window, "{window_text(&w)}" }
                    }
                }
            }
            if custom {
                label { style: "display:grid;gap:4px;", "From (s)"
                    input { r#type: "number", step: "0.1", inputmode: "decimal", "aria-label": "Window start (s from ignition)", size: "6", value: "{draft.custom_from}",
                        oninput: {
                            let draft = draft.clone();
                            move |e: Event<FormData>| on_draft.call(Draft { custom_from: e.value(), ..draft.clone() })
                        } }
                }
                label { style: "display:grid;gap:4px;", "To (s)"
                    input { r#type: "number", step: "0.1", inputmode: "decimal", "aria-label": "Window end (s from ignition)", size: "6", value: "{draft.custom_to}",
                        oninput: {
                            let draft = draft.clone();
                            move |e: Event<FormData>| on_draft.call(Draft { custom_to: e.value(), ..draft.clone() })
                        } }
                }
            }
            label { style: "display:grid;gap:4px;", "Low-pass (Hz)"
                input { r#type: "number", step: "1", min: "0", inputmode: "decimal", "aria-label": "Low-pass frequency (Hz), empty for none", size: "6", value: "{draft.lowpass}",
                    oninput: {
                        let draft = draft.clone();
                        move |e: Event<FormData>| on_draft.call(Draft { lowpass: e.value(), ..draft.clone() })
                    } }
            }
        }
        for (channel_key, c) in list_keys::keyed(a.channels.clone(), |c| c.key.clone()) {
            div { key: "{channel_key}", "data-oscillation-channel": "{c.key}", style: "display:grid;gap:6px;min-width:0;",
                {review_details::section(&c.label, channel_rows(&c), Vec::new())}
                if let Some(e) = &c.error {
                    p { role: "status", class: "gs-empty", style: "margin:0;", "{e}" }
                } else {
                    SpectrumChart { channel: c.clone(), theme: theme.clone() }
                    if c.peaks.is_empty() {
                        p { role: "status", class: "gs-empty", style: "margin:0;", "No peaks above the noise." }
                    } else {
                        ul { "data-oscillation-peaks": "{c.key}", style: "display:grid;gap:6px;margin:0;padding:0;list-style:none;min-width:0;",
                            for (peak_key, (i, p)) in list_keys::keyed(c.peaks.iter().cloned().enumerate(), |(i, p)| format!("{i}-{}", p.freq_hz)) {
                                li { key: "{peak_key}", "data-oscillation-peak": "{p.freq_hz}", style: "display:grid;gap:2px;min-width:0;",
                                    label { style: "display:flex;gap:6px;align-items:baseline;flex-wrap:wrap;min-width:0;",
                                        input { r#type: "checkbox", "aria-label": "Notch {p.freq_hz:.2} Hz",
                                            checked: draft.has_notch(&p.suggested_notch, tolerance(&c)),
                                            onchange: {
                                                let (draft, notch, tol) = (draft.clone(), p.suggested_notch, tolerance(&c));
                                                move |_| {
                                                    let mut next = draft.clone();
                                                    next.toggle(notch, tol);
                                                    on_draft.call(next);
                                                }
                                            } }
                                        span { style: "font-weight:700;", "{i + 1}." }
                                        span { style: "min-width:0;overflow-wrap:anywhere;", "{peak_text(&p, &c.unit)}" }
                                        if p.likely_stand_resonance {
                                            span { class: "gs-badge gs-badge--warn", "data-stand-resonance": "", "Likely stand" }
                                        }
                                    }
                                    for (reason_key, reason) in list_keys::keyed(p.reasons.clone(), |r| r.clone()) {
                                        span { key: "{reason_key}", style: "color:{theme.text_muted};font-size:var(--gs-text-sm);padding-left:1.6rem;", "{reason}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if !other_notches.is_empty() {
            ul { "data-oscillation-other-notches": "", style: "display:grid;gap:4px;margin:0;padding:0;list-style:none;",
                for (notch_key, n) in list_keys::keyed(other_notches, |n| format!("{}", n.freq_hz)) {
                    li { key: "{notch_key}",
                        label { style: "display:flex;gap:6px;align-items:center;flex-wrap:wrap;",
                            input { r#type: "checkbox", checked: true, "aria-label": "Notch {n.freq_hz:.2} Hz",
                                onchange: {
                                    let draft = draft.clone();
                                    move |_| {
                                        let mut next = draft.clone();
                                        next.toggle(n, 1e-6);
                                        on_draft.call(next);
                                    }
                                } }
                            "Notch {n.freq_hz:.2} Hz (Q {n.q:.1})"
                        }
                    }
                }
            }
        }
        div { style: "display:flex;gap:8px;flex-wrap:wrap;",
            button { r#type: "button", class: "gs-btn gs-btn--primary", "data-oscillation-apply": "", disabled: busy, onclick: move |_| on_apply.call(()), "Apply" }
            if a.can_save {
                button { r#type: "button", class: "gs-btn", "data-oscillation-save": "", disabled: busy, onclick: move |_| on_save.call(()), "Save filter" }
            }
            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-oscillation-download": "", disabled: busy, onclick: move |_| on_download.call(()), "Download CSV" }
        }
        if let Some((ok, text)) = message {
            p { role: "status", class: if ok { "" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
        }
        for (flag_key, flag) in list_keys::keyed(flags, |f| f.clone()) {
            p { key: "{flag_key}", role: "status", class: "gs-notice gs-notice--warn", "data-oscillation-flag": "", style: "margin:0;", "{flag}" }
        }
        {review_details::section("Effect on the burn values", derived_rows, Vec::new())}
        if !a.thrust_filtered.is_empty() {
            ReviewChart { title: "Thrust, raw and filtered".to_owned(), unit: thrust_unit, x_label: x_label.clone(), lines: vec![
                ChartLine { label: "raw".into(), points: a.thrust_raw.clone(), color: theme.info_accent.clone(), dashed: false },
                ChartLine { label: "filtered".into(), points: a.thrust_filtered.clone(), color: theme.warning_text.clone(), dashed: true },
            ], markers: window_marks.clone(), theme: theme.clone() }
        }
        for (overlay_key, c) in list_keys::keyed(a.channels.iter().filter(|c| !c.filtered.is_empty()).cloned(), |c| c.key.clone()) {
            ReviewChart { key: "{overlay_key}", title: format!("{}, raw and filtered", c.label), unit: c.unit.clone(), x_label: x_label.clone(), lines: vec![
                ChartLine { label: "raw".into(), points: c.raw.clone(), color: theme.info_accent.clone(), dashed: false },
                ChartLine { label: "filtered".into(), points: c.filtered.clone(), color: theme.warning_text.clone(), dashed: true },
            ], markers: Vec::new(), theme: theme.clone() }
        }
        {review_details::section("Notes", Vec::new(), notes)}
    }
}

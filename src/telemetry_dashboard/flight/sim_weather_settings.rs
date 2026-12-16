//! The simulator's weather settings (GroundStation26 docs/live-prediction.md,
//! "Weather sources"): the station serves them as one generic list
//! (`GET /api/simulator/settings`): source toggles, provider refresh and the
//! fill-system barometer channel, each with its type (`bool`, `integer`,
//! `select` with options and disabled reasons), plus the manual weather entry.
//! This renders whatever the list holds; nothing here names a station's
//! channel or sensor. Shown in Settings › Ground Station › Weather and in the
//! Simulator page's edit sheet, only to accounts the station lets edit
//! (`simulator_settings`, or command permission). Saving changes inputs to
//! predictions only: never a command, an output or a fill target.
use super::station_settings_request;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(in crate::telemetry_dashboard) const PATH: &str = "/api/simulator/settings";
pub(in crate::telemetry_dashboard) const MANUAL_PATH: &str = "/api/simulator/manual_weather";

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct SettingOption {
    pub value: String,
    pub label: String,
    #[serde(default)]
    pub disabled_reason: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct Setting {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub group: String,
    /// `bool`, `integer` or `select`.
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub options: Vec<SettingOption>,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub editable: bool,
    #[serde(default)]
    pub updated_by: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct Level {
    pub h_agl_m: f64,
    pub speed_mps: f64,
    pub from_deg: f64,
    #[serde(default)]
    pub temp_c: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct Surface {
    pub wind_mps: f64,
    pub wind_from_deg: f64,
    pub gust_mps: f64,
    pub temp_c: f64,
    #[serde(default)]
    pub pressure_hpa: Option<f64>,
    #[serde(default)]
    pub relative_humidity_pct: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct Manual {
    #[serde(default)]
    pub entered_ms: i64,
    #[serde(default)]
    pub entered_by: String,
    pub surface: Surface,
    #[serde(default)]
    pub levels: Vec<Level>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct View {
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub settings: Vec<Setting>,
    #[serde(default)]
    pub manual: Option<Manual>,
    #[serde(default)]
    pub provider: Value,
    #[serde(default)]
    pub ground_baro: Value,
    #[serde(default)]
    pub precedence: Vec<String>,
    #[serde(default)]
    pub can_edit: bool,
}

/// The settings by group, in the station's order.
pub(in crate::telemetry_dashboard) fn groups(view: &View) -> Vec<(String, Vec<Setting>)> {
    let mut out: Vec<(String, Vec<Setting>)> = Vec::new();
    for s in &view.settings {
        match out.iter_mut().find(|(g, _)| *g == s.group) {
            Some((_, items)) => items.push(s.clone()),
            None => out.push((s.group.clone(), vec![s.clone()])),
        }
    }
    out
}

/// A select's options as shown: a disabled option says why in its label.
pub(in crate::telemetry_dashboard) fn select_options(
    s: &Setting,
) -> Vec<crate::telemetry_dashboard::settings::form_controls::SelectOption> {
    s.options
        .iter()
        .map(|o| match &o.disabled_reason {
            Some(why) => crate::telemetry_dashboard::settings::form_controls::SelectOption::new(
                o.value.clone(),
                format!("{} — {why}", o.label),
            )
            .disabled(true),
            None => crate::telemetry_dashboard::settings::form_controls::SelectOption::new(
                o.value.clone(),
                o.label.clone(),
            ),
        })
        .collect()
}

fn number_text(v: &Value) -> String {
    match v.as_f64() {
        Some(x) if x.fract() == 0.0 => format!("{x:.0}"),
        Some(x) => format!("{x}"),
        None => String::new(),
    }
}

/// The changed values to send (`id -> value`); the first unusable draft is the error.
/// The confirmation's old and new text for a settings save.
fn setting_change(view: &View, values: &BTreeMap<String, Value>) -> (String, String) {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => "default".into(),
        other => other.to_string(),
    };
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for s in view.settings.iter().filter(|s| values.contains_key(&s.id)) {
        let unit = if s.unit.is_empty() {
            String::new()
        } else {
            format!(" {}", s.unit)
        };
        from.push(format!("{} {}{unit}", s.label, text(&s.value)));
        to.push(format!("{} {}{unit}", s.label, text(&values[&s.id])));
    }
    (from.join(", "), to.join(", "))
}

pub(in crate::telemetry_dashboard) fn changes(
    view: &View,
    drafts: &BTreeMap<String, Value>,
) -> Result<BTreeMap<String, Value>, String> {
    let mut out = BTreeMap::new();
    for s in &view.settings {
        let Some(d) = drafts.get(&s.id) else {
            continue;
        };
        let v = if s.kind == "integer" {
            let text = d.as_str().unwrap_or_default().trim().to_string();
            let x: f64 = text
                .parse()
                .map_err(|_| format!("{} must be a whole number.", s.label))?;
            if x.fract() != 0.0 {
                return Err(format!("{} must be a whole number.", s.label));
            }
            if s.min.is_some_and(|m| x < m) || s.max.is_some_and(|m| x > m) {
                return Err(format!(
                    "{} must be between {} and {}.",
                    s.label,
                    number_text(&json!(s.min.unwrap_or(x))),
                    number_text(&json!(s.max.unwrap_or(x)))
                ));
            }
            json!(x)
        } else {
            d.clone()
        };
        let same = match (v.as_f64(), s.value.as_f64()) {
            (Some(a), Some(b)) => a == b,
            _ => v == s.value,
        };
        if !same {
            out.insert(s.id.clone(), v);
        }
    }
    Ok(out)
}

/// The manual entry's form drafts (text as typed).
#[derive(Clone, Debug, PartialEq, Default)]
pub(in crate::telemetry_dashboard) struct ManualDraft {
    pub surface: [String; 6],
    pub levels: Vec<[String; 4]>,
}

const SURFACE_FIELDS: [(&str, &str, bool); 6] = [
    ("Surface wind", "m/s", false),
    ("Wind from", "°", false),
    ("Gust (above the mean)", "m/s", false),
    ("Temperature", "°C", false),
    ("Pressure", "hPa", true),
    ("Relative humidity", "%", true),
];

fn opt_text(x: Option<f64>) -> String {
    x.map(|v| number_text(&json!(v))).unwrap_or_default()
}

impl ManualDraft {
    pub(in crate::telemetry_dashboard) fn of(m: Option<&Manual>) -> Self {
        let Some(m) = m else {
            return Self {
                surface: [
                    "0".into(),
                    "0".into(),
                    "0".into(),
                    "15".into(),
                    String::new(),
                    String::new(),
                ],
                levels: Vec::new(),
            };
        };
        let s = &m.surface;
        Self {
            surface: [
                opt_text(Some(s.wind_mps)),
                opt_text(Some(s.wind_from_deg)),
                opt_text(Some(s.gust_mps)),
                opt_text(Some(s.temp_c)),
                opt_text(s.pressure_hpa),
                opt_text(s.relative_humidity_pct),
            ],
            levels: m
                .levels
                .iter()
                .map(|l| {
                    [
                        opt_text(Some(l.h_agl_m)),
                        opt_text(Some(l.speed_mps)),
                        opt_text(Some(l.from_deg)),
                        opt_text(l.temp_c),
                    ]
                })
                .collect(),
        }
    }
    /// The entry to send, or the first field that is not a number.
    pub(in crate::telemetry_dashboard) fn entry(&self) -> Result<Manual, String> {
        let num = |name: &str, text: &str| -> Result<f64, String> {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite())
                .ok_or_else(|| format!("{name}: enter a number."))
        };
        let opt = |name: &str, text: &str| -> Result<Option<f64>, String> {
            if text.trim().is_empty() {
                Ok(None)
            } else {
                num(name, text).map(Some)
            }
        };
        let f = &self.surface;
        let mut levels = Vec::new();
        for (i, row) in self.levels.iter().enumerate() {
            if row.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            let n = i + 1;
            levels.push(Level {
                h_agl_m: num(&format!("Row {n} height"), &row[0])?,
                speed_mps: num(&format!("Row {n} speed"), &row[1])?,
                from_deg: num(&format!("Row {n} direction"), &row[2])?,
                temp_c: opt(&format!("Row {n} temperature"), &row[3])?,
            });
        }
        Ok(Manual {
            entered_ms: 0,
            entered_by: String::new(),
            surface: Surface {
                wind_mps: num(SURFACE_FIELDS[0].0, &f[0])?,
                wind_from_deg: num(SURFACE_FIELDS[1].0, &f[1])?,
                gust_mps: num(SURFACE_FIELDS[2].0, &f[2])?,
                temp_c: num(SURFACE_FIELDS[3].0, &f[3])?,
                pressure_hpa: opt(SURFACE_FIELDS[4].0, &f[4])?,
                relative_humidity_pct: opt(SURFACE_FIELDS[5].0, &f[5])?,
            },
            levels,
        })
    }
}

fn age_text(ms: Option<i64>) -> String {
    let Some(ms) = ms.filter(|m| *m > 0) else {
        return String::new();
    };
    let now = crate::telemetry_dashboard::clock::current_wallclock_ms();
    let s = ((now - ms).max(0) / 1000) as f64;
    if s < 60.0 {
        format!("{s:.0} s ago")
    } else if s < 3600.0 {
        format!("{:.0} min ago", s / 60.0)
    } else {
        format!("{:.1} h ago", s / 3600.0)
    }
}

/// The provider's state in one line.
pub(in crate::telemetry_dashboard) fn provider_line(p: &Value) -> String {
    if p["enabled"] != true {
        return "Weather provider off".into();
    }
    let mut parts = vec![format!(
        "Weather provider ({}): on",
        p["name"].as_str().unwrap_or("internet")
    )];
    match p["observation_age_s"].as_f64() {
        Some(a) => parts.push(format!("surface observation {:.0} min old", a / 60.0)),
        None => parts.push("no surface observation yet".into()),
    }
    if let Some(run) = p["aloft_model_run_ms"].as_i64() {
        parts.push(format!(
            "winds aloft from the {} model run",
            super::recording_store_view::utc_label(run)
        ));
    }
    if let Some(e) = p["last_error"].as_str() {
        parts.push(format!(
            "last fetch failed: {e} (the last good copy stays in use)"
        ));
    }
    parts.join(" · ")
}

#[component]
pub(in crate::telemetry_dashboard) fn WeatherSettings(
    theme: super::layout::ThemeConfig,
) -> Element {
    let factory = station_settings_request::use_factory();
    let mut view = use_signal(|| None::<Result<View, String>>);
    let mut reload = use_signal(|| 0_u64);
    use_effect(move || {
        let _ = reload();
        spawn(async move {
            match factory.get::<View>(PATH).await {
                Err(_) if !factory.current() => {}
                fetched => view.set(Some(fetched)),
            }
        });
    });
    let current = view.read().clone();
    match current {
        None => rsx! { p { role: "status", "Reading the simulator settings…" } },
        Some(Err(error)) => rsx! {
            section { class: "gs-card gs26-station-card", "data-sim-weather-error": "",
                p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;",
                    "Cannot read the simulator settings: {super::igt::refusal(&error)}" }
                button { r#type: "button", class: "gs-btn", onclick: move |_| reload += 1, "Try again" }
            }
        },
        Some(Ok(loaded)) => rsx! {
            WeatherSettingsBody { key: "{loaded.revision}", loaded: loaded.clone(), theme: theme.clone(),
                on_saved: move |next: View| view.set(Some(Ok(next))),
                on_reload: move |_| reload += 1,
            }
        },
    }
}

#[component]
fn WeatherSettingsBody(
    loaded: View,
    theme: super::layout::ThemeConfig,
    on_saved: EventHandler<View>,
    on_reload: EventHandler<()>,
) -> Element {
    let factory = station_settings_request::use_factory();
    let mut drafts = use_signal(BTreeMap::<String, Value>::new);
    let mut manual = use_signal(|| ManualDraft::of(loaded.manual.as_ref()));
    let mut sending = use_signal(|| false);
    let mut result = use_signal(|| None::<(bool, String)>);
    let editable = loaded.can_edit;
    let pending = changes(&loaded, &drafts.read());
    let revision = loaded.revision;
    let mut send = move |path: &'static str,
                         body: Value,
                         ok_text: &'static str,
                         change: (String, String)| {
        if *sending.peek() {
            return;
        }
        let owner = factory.capture();
        sending.set(true);
        result.set(None);
        spawn(async move {
            let (from, to) = change;
            let asked = if path == MANUAL_PATH {
                super::setting_confirm::ask("simulator_manual_weather", from, to).await
            } else {
                super::setting_confirm::ask("simulator_weather_sources", from, to).await
            };
            let Some(asked) = asked else {
                sending.set(false);
                return;
            };
            let reply = station_settings_request::put_captured::<_, View>(path, &body, owner).await;
            sending.set(false);
            match reply {
                Ok(next) => {
                    asked.record();
                    result.set(Some((true, ok_text.into())));
                    on_saved.call(next);
                }
                Err(_) if !factory.current() => {}
                Err(error) if error.starts_with("HTTP 409") => {
                    result.set(Some((false, "Not saved: the simulator settings changed since they were read. They have been reloaded; check and save again.".into())));
                    on_reload.call(());
                }
                Err(error) => result.set(Some((
                    false,
                    format!("Not saved: {}", super::igt::refusal(&error)),
                ))),
            }
        });
    };
    let save_settings = {
        let loaded = loaded.clone();
        move |_| {
            if let Ok(values) = changes(&loaded, &drafts.peek())
                && !values.is_empty()
            {
                let change = setting_change(&loaded, &values);
                send(
                    PATH,
                    json!({"expected_revision": revision, "values": values}),
                    "Saved. The predictor uses these settings from its next run.",
                    change,
                );
            }
        }
    };
    let had_manual = loaded.manual.is_some();
    let save_manual = move |_| match manual.peek().entry() {
        Ok(m) => send(
            MANUAL_PATH,
            json!({"expected_revision": revision, "manual": {"surface": m.surface, "levels": m.levels}}),
            "Manual weather saved with your name and the time.",
            (
                if had_manual {
                    "the entered manual weather"
                } else {
                    "no manual weather"
                }
                .into(),
                format!("manual weather with {} levels", m.levels.len()),
            ),
        ),
        Err(e) => result.set(Some((false, e))),
    };
    let clear_manual = move |_| {
        send(
            MANUAL_PATH,
            json!({"expected_revision": revision, "manual": null}),
            "Manual weather entry cleared.",
            (
                "the entered manual weather".into(),
                "no manual weather".into(),
            ),
        )
    };
    let manual_problem = manual.read().entry().err();
    let can_save = matches!(&pending, Ok(v) if !v.is_empty());
    let entered = loaded.manual.as_ref().map(|m| {
        format!(
            "Entered by {} at {} ({})",
            if m.entered_by.is_empty() {
                "unknown"
            } else {
                m.entered_by.as_str()
            },
            super::recording_store_view::utc_label(m.entered_ms),
            age_text(Some(m.entered_ms))
        )
    });
    let baro_line = if loaded.ground_baro["configured"] == true {
        match loaded.ground_baro["latest"].as_object() {
            Some(l) => format!(
                "Fill system barometer: {}{}",
                l.get("pressure_pa")
                    .and_then(Value::as_f64)
                    .map(|p| format!("{:.1} hPa ", p / 100.0))
                    .unwrap_or_default(),
                l.get("temp_c")
                    .and_then(Value::as_f64)
                    .map(|t| format!("{t:.1} °C"))
                    .unwrap_or_default()
            ),
            None => "Fill system barometer: configured, no fresh value.".into(),
        }
    } else {
        let note = loaded.ground_baro["note"]
            .as_str()
            .unwrap_or("fill system barometer: not configured");
        let mut c = note.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    };
    rsx! {
        div { "data-sim-weather-settings": "", style: "display:grid;gap:12px;min-width:0;",
            section { class: "gs-card gs26-station-card", "data-sim-weather-status": "",
                super::info_modal::InfoHeading {
                    title: "Weather sources",
                    info: "The station uses these sources in the order shown for weather predictions."
                }
                p { class: "gs26-station-note", "data-sim-provider-line": "", "{provider_line(&loaded.provider)}" }
                p { class: "gs26-station-note", "data-sim-ground-baro": "", "{baro_line}" }
                if !loaded.precedence.is_empty() {
                    ol { style: "margin:0;padding-left:20px;font-size:13px;display:grid;gap:2px;",
                        for (i, rule) in loaded.precedence.iter().enumerate() { li { key: "{i}", "{rule}" } }
                    }
                }
            }
            for (group, items) in groups(&loaded) {
                section { key: "{group}", class: "gs-card gs26-station-card", "data-sim-settings-group": "{group}",
                    h3 { "{group}" }
                    for s in items {
                        {
                            let id = s.id.clone();
                            let draft = drafts.read().get(&id).cloned();
                            let disabled = !editable || !s.editable || sending();
                            let help = s.help.clone();
                            let label = s.label.clone();
                            let note = match (&s.updated_by, s.configured) {
                                (Some(by), true) => format!("Set by {by}"),
                                _ => "Default".to_string(),
                            };
                            match s.kind.as_str() {
                                "bool" => {
                                    let checked = draft.as_ref().and_then(Value::as_bool).or(s.value.as_bool()).unwrap_or(false);
                                    let id2 = id.clone();
                                    rsx! {
                                        div { key: "{id}", class: "gs26-check-row", "data-sim-setting": "{id}",
                                            label { input { r#type: "checkbox", checked, disabled,
                                                onchange: move |e| { drafts.write().insert(id2.clone(), Value::Bool(e.checked())); } }
                                                "{label}" }
                                            if !help.is_empty() { super::info_modal::InfoButton { title: label.clone(), body: help.clone() } }
                                        }
                                    }
                                }
                                "select" => {
                                    let value = draft.as_ref().and_then(|v| v.as_str().map(str::to_owned)).or(s.value.as_str().map(str::to_owned)).unwrap_or_default();
                                    let id2 = id.clone();
                                    rsx! {
                                        div { key: "{id}", "data-sim-setting": "{id}", style: "display:grid;gap:4px;min-width:0;",
                                            div { class: "gs26-info-heading",
                                                crate::telemetry_dashboard::settings::form_controls::SettingSelect { label: label.clone(), test_id: id.clone(), value, options: select_options(&s), disabled,
                                                    onchange: move |v: String| { drafts.write().insert(id2.clone(), Value::String(v)); } }
                                                if !help.is_empty() { super::info_modal::InfoButton { title: label.clone(), body: help.clone() } }
                                            }
                                            p { class: "gs26-station-note", "{note}" }
                                        }
                                    }
                                }
                                _ => {
                                    let text = draft.as_ref().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| number_text(&s.value));
                                    let id2 = id.clone();
                                    rsx! {
                                        div { key: "{id}", "data-sim-setting": "{id}", style: "display:grid;gap:4px;min-width:0;",
                                            div { class: "gs26-info-heading",
                                                span { class: "gs26-station-label", "{label}" }
                                                if !help.is_empty() { super::info_modal::InfoButton { title: label.clone(), body: help.clone() } }
                                            }
                                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { label: String::new(), aria_label: label.clone(), unit: s.unit.clone(), value: text,
                                                min: s.min.map(|m| number_text(&json!(m))), max: s.max.map(|m| number_text(&json!(m))), integer: true, disabled, quiet: true,
                                                oninput: move |raw: String| { drafts.write().insert(id2.clone(), Value::String(raw)); } }
                                            p { class: "gs26-station-note", "{note}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if editable {
                div { class: "gs26-station-actions",
                    button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-settings-save": "",
                        disabled: !can_save || sending(), onclick: save_settings,
                        if sending() { "Saving…" } else { "Save settings" } }
                    if !drafts.read().is_empty() {
                        button { r#type: "button", class: "gs-btn", disabled: sending(),
                            onclick: move |_| { drafts.set(BTreeMap::new()); result.set(None); }, "Discard changes" }
                    }
                }
                if let Err(problem) = &pending {
                    p { role: "alert", class: "gs-notice gs-notice--warn", style: "margin:0;", "{problem}" }
                }
            }
            section { class: "gs-card gs26-station-card", "data-sim-manual": "",
                h3 { "Manual weather entry" }
                p { class: "gs26-station-note",
                    "For offline sites. It is used when the manual source is on, and wins over the weather provider only when entered after the provider's newest fetch." }
                if let Some(text) = entered { p { class: "gs26-station-note", "data-sim-manual-entered": "", "{text}" } }
                div { class: "gs26-sim-manual-grid",
                    for (i, (name, unit, optional)) in SURFACE_FIELDS.iter().enumerate() {
                        div { key: "{i}", style: "display:grid;gap:4px;min-width:0;",
                            span { class: "gs26-station-label", style: "font-size:13px;", if *optional { "{name} (optional)" } else { "{name}" } }
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { label: String::new(), aria_label: name.to_string(), unit: unit.to_string(),
                                value: manual.read().surface[i].clone(), optional: *optional, disabled: !editable || sending(), quiet: true,
                                data_field: format!("manual-surface-{i}"),
                                oninput: move |raw: String| { manual.write().surface[i] = raw; } }
                        }
                    }
                }
                div { style: "overflow-x:auto;max-width:100%;",
                    table { "data-sim-manual-levels": "", style: "border-collapse:collapse;font-size:13px;width:100%;",
                        caption { style: "text-align:left;", "Winds aloft (height above ground)" }
                        thead { tr {
                            th { style: "text-align:left;padding:2px 4px;", "Height m AGL" }
                            th { style: "text-align:left;padding:2px 4px;", "Speed m/s" }
                            th { style: "text-align:left;padding:2px 4px;", "From °" }
                            th { style: "text-align:left;padding:2px 4px;", "Temp °C (optional)" }
                            th {}
                        } }
                        tbody {
                            for (r, row) in manual.read().levels.clone().into_iter().enumerate() {
                                tr { key: "{r}", "data-sim-manual-level": "{r}",
                                    for (c, cell) in row.into_iter().enumerate() {
                                        td { key: "{c}", style: "padding:2px 4px;",
                                            input { r#type: "text", inputmode: "decimal", value: "{cell}", disabled: !editable || sending(),
                                                "aria-label": format!("Row {} {}", r + 1, ["height", "speed", "direction", "temperature"][c]),
                                                style: "width:100%;min-width:3.5rem;box-sizing:border-box;",
                                                oninput: move |e| { if let Some(row) = manual.write().levels.get_mut(r) { row[c] = e.value(); } } }
                                        }
                                    }
                                    td { button { r#type: "button", class: "gs-btn", disabled: !editable || sending(), "aria-label": "Remove row {r + 1}",
                                        onclick: move |_| { let mut m = manual.write(); if r < m.levels.len() { m.levels.remove(r); } }, "Remove" } }
                                }
                            }
                        }
                    }
                }
                if editable {
                    div { class: "gs26-station-actions",
                        button { r#type: "button", class: "gs-btn", "data-sim-manual-add": "", disabled: sending(),
                            onclick: move |_| manual.write().levels.push(Default::default()), "Add a row" }
                        button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-manual-save": "",
                            disabled: sending() || manual_problem.is_some(), onclick: save_manual, "Save manual weather" }
                        if loaded.manual.is_some() {
                            button { r#type: "button", class: "gs-btn", "data-sim-manual-clear": "", disabled: sending(), onclick: clear_manual, "Clear entry" }
                        }
                    }
                    if let Some(problem) = manual_problem.clone() { p { class: "gs26-station-note", "{problem}" } }
                }
            }
            if let Some((ok, text)) = result() {
                p { role: if ok { "status" } else { "alert" }, "data-sim-settings-result": if ok { "saved" } else { "refused" },
                    class: if ok { "gs-notice" } else { "gs-notice gs-notice--danger" }, style: "margin:0;", "{text}" }
            }
            style { {".gs26-sim-manual-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,11rem),1fr));gap:8px}"} }
            {let _ = &theme; rsx!{}}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(name: &str) -> View {
        crate::backend_contract::decode(name)
    }

    #[test]
    fn the_station_list_decodes_with_groups_selects_and_the_manual_entry() {
        let v = view("simulator/settings-operator");
        assert!(v.can_edit);
        let g = groups(&v);
        assert!(g.len() >= 3, "{g:?}");
        let types = v
            .settings
            .iter()
            .find(|s| s.id == "ground_baro_pressure_type")
            .unwrap();
        assert_eq!(types.kind, "select");
        let options = select_options(types);
        assert!(options.len() > 3);
        assert!(options.iter().any(|o| o.disabled && o.label.contains("—")));
        let m = v.manual.as_ref().unwrap();
        assert_eq!(m.entered_by, "operator");
        assert_eq!(m.levels.len(), 2);
        // Every choice with more than three options is a select.
        for s in &v.settings {
            if s.options.len() > 3 {
                assert_eq!(s.kind, "select", "{}", s.id);
            }
        }
        let viewer = view("simulator/settings-viewer");
        assert!(!viewer.can_edit && viewer.settings.iter().all(|s| !s.editable));
        assert!(viewer.manual.is_none());
        assert!(provider_line(&viewer.provider).contains("off"));
        assert_eq!(
            viewer.ground_baro["note"],
            "fill system barometer: not configured"
        );
    }

    #[test]
    fn only_changed_values_are_sent_and_integers_are_checked() {
        let v = view("simulator/settings-operator");
        let mut d = BTreeMap::new();
        d.insert("source_manual".to_string(), Value::Bool(true)); // unchanged
        d.insert("provider_surface_refresh_min".to_string(), json!("10")); // unchanged (10)
        assert!(changes(&v, &d).unwrap().is_empty());
        d.insert("source_manual".to_string(), Value::Bool(false));
        d.insert("ground_baro_max_age_s".to_string(), json!("60"));
        let c = changes(&v, &d).unwrap();
        assert_eq!(c["source_manual"], false);
        assert_eq!(c["ground_baro_max_age_s"], 60.0);
        d.insert("ground_baro_max_age_s".to_string(), json!("2.5"));
        assert!(changes(&v, &d).is_err());
        d.insert("ground_baro_max_age_s".to_string(), json!("9999"));
        assert!(changes(&v, &d).unwrap_err().contains("between"));
    }

    #[test]
    fn the_manual_form_round_trips_and_names_a_bad_field() {
        let v = view("simulator/settings-operator");
        let draft = ManualDraft::of(v.manual.as_ref());
        let entry = draft.entry().unwrap();
        assert_eq!(entry.surface, v.manual.as_ref().unwrap().surface);
        assert_eq!(entry.levels, v.manual.as_ref().unwrap().levels);
        let mut bad = draft.clone();
        bad.levels
            .push(["900".into(), "x".into(), "10".into(), String::new()]);
        assert_eq!(bad.entry().unwrap_err(), "Row 3 speed: enter a number.");
        let mut blank = draft;
        blank.levels.push(Default::default());
        assert_eq!(
            blank.entry().unwrap().levels.len(),
            2,
            "a blank row is skipped"
        );
        assert!(ManualDraft::of(None).entry().unwrap().levels.is_empty());
    }
}

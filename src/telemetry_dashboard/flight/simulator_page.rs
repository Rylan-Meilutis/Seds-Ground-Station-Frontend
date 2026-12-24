//! The Simulator page. On top, simulation runs (`sim_run_view`): run a flight
//! or ground-test simulation on a simulated station, its results as figures,
//! checks, charts on one time axis, the landing area and the side profile,
//! comparisons, and the kept runs. Every run is labelled SIMULATION; on a
//! station flying real hardware Run is off and the station's reason shows.
//!
//! Below, the station's live predictor (GroundStation26
//! docs/live-prediction.md), view-only: the fill mass and pressure targets,
//! the apogee estimated from the loaded fill, the predicted path in flight
//! and the landing area, each with the inputs it used (value, source, age,
//! one card per input), and its run history. Everything there is a
//! prediction, never measured data; where the real value exists (the actual
//! apogee) it wins. The Motor section (`motor_prediction_view`) shows the
//! station's motor prediction; its run kind select is a simulator setting
//! that changes only what is put first.
use super::layout::ThemeConfig;
use crate::telemetry_dashboard::map::place_preview::{OverlayPreview, Preview};
use dioxus::prelude::*;
use serde_json::Value;

/// The status path, also the map overlay runtime's.
pub(in crate::telemetry_dashboard) const STATUS_PATH: &str = "/api/live_prediction";
/// Map layer ids the station names (`layers`); the map's layer toggles use them.
pub(in crate::telemetry_dashboard) const LAYER_LANDING_AREA: &str = "landing_area";
pub(in crate::telemetry_dashboard) const LAYER_PREDICTED_PATH: &str = "predicted_path";

/// The newest status, shared by the page and the map runtime.
pub(in crate::telemetry_dashboard) static STATUS: GlobalSignal<Option<Value>> =
    Signal::global(|| None);

fn num(v: &Value, digits: usize, unit: &str) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(|x| {
            format!(
                "{}{unit}",
                crate::telemetry_dashboard::number_text::grouped(x, digits)
            )
        })
        .unwrap_or_else(|| "—".into())
}

/// A latitude or longitude as typed into a map ("-102.03706"), not a quantity.
/// A distance in the user's distance unit ("—" when missing).
fn dist(v: &Value, units: super::sim_runs::Units) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(|m| units.dist_text(m))
        .unwrap_or_else(|| "—".into())
}

/// The in-flight predictor's update number and compute time, grouped.
fn update_text(flight: &Value) -> String {
    let g = |v: &Value| {
        crate::telemetry_dashboard::number_text::grouped(v.as_u64().unwrap_or(0) as f64, 0)
    };
    format!("#{} · {} µs", g(&flight["seq"]), g(&flight["compute_us"]))
}

fn coord(v: &Value) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(|x| format!("{x:.5}"))
        .unwrap_or_else(|| "—".into())
}

fn age_text(s: Option<f64>) -> String {
    match s {
        None => String::new(),
        Some(s) if s < 60.0 => format!("{s:.0} s old"),
        Some(s) if s < 3600.0 => format!("{:.0} min old", s / 60.0),
        Some(s) => format!("{:.1} h old", s / 3600.0),
    }
}

/// One input as shown: name, value, source, age, note.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct InputRow {
    pub name: String,
    pub value: String,
    pub source: String,
    pub age: String,
    pub note: String,
}

fn source_of(inputs: &Value, key: &str) -> (String, String, String) {
    let s = &inputs["sources"][key];
    (
        s["source"].as_str().unwrap_or("—").to_string(),
        age_text(s["age_s"].as_f64()),
        s["note"].as_str().unwrap_or("").to_string(),
    )
}

fn with(v: &Value, text: impl Fn(f64) -> String) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(text)
        .unwrap_or_else(|| "—".into())
}

/// The inputs a run used (the predictor's own snapshot): every value with its
/// source and age, in the viewer's units (pressures in psi and hPa, the
/// station's); a missing one says "not available" and the assumption. The
/// vehicle and the motor read by the name the station gives them, its
/// file or setting behind the (i).
pub(in crate::telemetry_dashboard) fn input_rows(
    inputs: &Value,
    units: super::sim_runs::Units,
) -> Vec<InputRow> {
    let w = &inputs["weather"];
    // With the weather in detail (its own list), the weather rows are not repeated here.
    let detailed = inputs["weather_detail"].is_object();
    const WEATHER_ROWS: [&str; 4] = [
        "Surface wind",
        "Surface temperature",
        "Surface pressure",
        "Humidity",
    ];
    let pressure = w["surface_pressure_pa"]
        .as_f64()
        .map(|p| format!("{:.1} hPa", p / 100.0))
        .unwrap_or_else(|| "—".into());
    let humidity = num(&w["relative_humidity_pct"], 0, " %");
    let entries: Vec<(&str, &str, String)> = vec![
        (
            "Loaded fill mass",
            "fill_kg",
            with(&inputs["fill_kg"], |kg| units.mass_text(kg)),
        ),
        (
            "Tank / supercharge pressure",
            "supercharge_psi",
            num(&inputs["supercharge_psi"], 0, " psi"),
        ),
        (
            "Tank (N₂O) temperature",
            "tank_temp_c",
            with(&inputs["tank_temp_c"], |c| units.temp_text(c)),
        ),
        (
            "Target apogee",
            "target_apogee_m",
            with(&inputs["target_apogee_m"], |m| units.alt_text(m)),
        ),
        (
            "Surface wind",
            "weather",
            format!(
                "{} from {}, gusts {}",
                with(&w["wind_mps"], |v| units.wind_text(v)),
                num(&w["wind_from_deg"], 0, "°"),
                with(&w["gust_mps"], |v| units.wind_text(v))
            ),
        ),
        (
            "Surface temperature",
            "weather",
            with(&w["surface_temp_c"], |c| units.temp_text(c)),
        ),
        ("Surface pressure", "surface_pressure", pressure),
        ("Humidity", "humidity", humidity),
        ("Vehicle", "vehicle", String::new()),
        ("Motor", "motor", String::new()),
    ];
    entries
        .into_iter()
        .filter(|(name, _, _)| !(detailed && WEATHER_ROWS.contains(name)))
        .filter(|(_, key, value)| inputs["sources"].get(*key).is_some() || value != "—")
        .map(|(name, key, value)| {
            let (source, age, note) = source_of(inputs, key);
            // A named thing (the vehicle, the motor): its name is the value.
            if value.is_empty() {
                InputRow {
                    name: name.into(),
                    value: source,
                    source: String::new(),
                    age,
                    note,
                }
            } else {
                InputRow {
                    name: name.into(),
                    value,
                    source,
                    age,
                    note,
                }
            }
        })
        .collect()
}

/// Winds aloft by height (AGL): speed, direction, temperature.
pub(in crate::telemetry_dashboard) fn wind_rows(
    inputs: &Value,
    units: super::sim_runs::Units,
) -> Vec<[String; 4]> {
    inputs["weather"]["levels"]
        .as_array()
        .map(|levels| {
            levels
                .iter()
                .map(|l| {
                    [
                        with(&l["h_agl_m"], |m| units.alt_text(m)),
                        with(&l["speed_mps"], |v| units.wind_text(v)),
                        num(&l["from_deg"], 0, "°"),
                        with(&l["temp_c"], |c| units.temp_text(c)),
                    ]
                })
                .collect()
        })
        .unwrap_or_default()
}

fn stage_label(stage: &str) -> &'static str {
    match stage {
        "pre_fill_targets" => "Fill targets",
        "post_fill_estimate" => "Estimate from the loaded fill",
        "in_flight" => "Predicted path (in flight)",
        "post_landing" => "Landing area",
        _ => "Prediction",
    }
}

/// One line per history entry.
pub(in crate::telemetry_dashboard) fn headline(entry: &Value) -> String {
    let h = &entry["headline"];
    match entry["stage"].as_str().unwrap_or("") {
        "pre_fill_targets" => format!(
            "fill {} at {} for {}",
            num(&h["fill_mass_kg"], 2, " kg"),
            num(&h["pressure_psi"], 0, " psi"),
            num(&h["target_apogee_m"], 0, " m")
        ),
        "post_fill_estimate" => format!(
            "{} loaded → apogee {}",
            num(&h["fill_kg"], 2, " kg"),
            num(&h["apogee_m"], 0, " m")
        ),
        "in_flight" => format!("apogee {} AGL", num(&h["apogee_m_agl"], 0, " m")),
        _ => h["source_label"].as_str().unwrap_or("").to_string(),
    }
}

/// One input as a card: the name and the value on one line (the value
/// right-aligned in tabular digits, its number and unit kept together), the
/// source and age as a small muted line under it, a long note behind (i).
/// A value longer than this goes on its own line under the input's name.
const LONG_VALUE_CHARS: usize = 22;

/// A number and its unit never break apart: the space after a digit is a
/// non-breaking one ("3048 m", "4.0 m/s from 300°"); the value still wraps
/// between its words.
pub(in crate::telemetry_dashboard) fn keep_units(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev = ' ';
    for c in text.chars() {
        out.push(if c == ' ' && prev.is_ascii_digit() {
            '\u{a0}'
        } else {
            c
        });
        prev = c;
    }
    out
}

pub(in crate::telemetry_dashboard) fn input_card(r: &InputRow, kind: Option<&str>) -> Element {
    // A long value (several words) takes its own line under the name, so
    // the name is never squeezed into breaking inside a word.
    let long = r.value.chars().count() > LONG_VALUE_CHARS;
    let source = match (r.source.is_empty(), r.age.is_empty()) {
        (true, _) => String::new(),
        (false, true) => r.source.clone(),
        (false, false) => format!("{} · {}", r.source, r.age),
    };
    rsx! {
        li { class: if long { "gs26-sim-input gs26-sim-input--long" } else { "gs26-sim-input" }, key: "{r.name}", "data-sim-input": "{r.name}",
            div { class: "gs26-sim-input-line",
                span { class: "gs26-sim-input-name", "{r.name}" }
                span { class: "gs26-sim-input-value", "{keep_units(&r.value)}" }
                if !r.note.is_empty() {
                    span { class: "gs26-sim-input-info", "data-sim-input-note": "{r.name}",
                        crate::telemetry_dashboard::info_modal::InfoButton { title: r.name.clone(), body: r.note.clone() }
                    }
                }
            }
            if kind.is_some() || !source.is_empty() {
                div { class: "gs26-sim-input-source",
                    if let Some(k) = kind { span { class: "gs-badge", "{k}" } }
                    span { "{source}" }
                }
            }
        }
    }
}

#[component]
fn InputsTable(theme: ThemeConfig, inputs: Value) -> Element {
    let units = super::sim_runs::Units::of_user();
    let rows = input_rows(&inputs, units);
    let detailed = inputs["weather_detail"].is_object();
    let winds = if detailed {
        Vec::new()
    } else {
        wind_rows(&inputs, units)
    };
    let aloft = source_of(&inputs, "winds_aloft");
    rsx! {
        div {"data-sim-inputs":"",style:"display:grid;gap:6px;min-width:0;",
            if detailed { super::simulator_weather::WeatherSnapshot {theme:theme.clone(),inputs:inputs.clone()} }
            ul { class: "gs26-sim-input-list", "data-sim-input-list": "",
                for r in rows.iter() { {input_card(r, None)} }
            }
            if detailed {
            } else if winds.is_empty() {
                p {"data-sim-winds":"none",style:"margin:0;font-size:13px;","Winds aloft: " strong {"not available"} if !aloft.2.is_empty() {" — {aloft.2}"}}
            } else {
                p {style:"margin:0;font-size:13px;font-weight:700;","Winds aloft — {aloft.0}" if !aloft.1.is_empty() {" · {aloft.1}"}}
                ul { class: "gs26-sim-input-list", "data-sim-winds": "",
                    for w in winds.iter() {
                        {input_card(&InputRow { name: w[0].clone(), value: format!("{} from {} · {}", w[1], w[2], w[3]), source: String::new(), age: String::new(), note: String::new() }, None)}
                    }
                }
            }
        }
    }
}

#[component]
fn Card(title: String, children: Element) -> Element {
    rsx! {
        section {class:"gs-card",style:"display:grid;gap:6px;min-width:0;",
            h3 {style:"margin:0;","{title}"}
            {children}
        }
    }
}

/// Keeps every block inside the page width on a phone; the input cards
/// (one per input, value right-aligned in tabular digits, never broken
/// inside a number), the run form's grid and the charts' grid.
const SIMULATOR_CSS: &str = ".gs26-dashboard-shell .gs26-simulator-page button:is([data-sim-open],[data-sim-history-entry]){height:auto !important;white-space:normal}
.gs26-simulator-page section,.gs26-simulator-page table{min-width:0;max-width:100%;box-sizing:border-box}
.gs26-simulator-page td,.gs26-simulator-page th{overflow-wrap:break-word}
.gs26-simulator-page td[style*=\"text-align:right\"],.gs26-simulator-page th[style*=\"text-align:right\"]{white-space:nowrap;overflow-wrap:normal;font-variant-numeric:tabular-nums}
.gs26-simulator-page table{display:block;overflow-x:auto}
.gs26-simulator-page .gs26-sim-figures{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,150px),1fr));gap:8px}
.gs26-simulator-page .gs26-sim-figure{display:grid;gap:2px;min-width:0}
.gs26-simulator-page .gs26-sim-figure span{font-size:12px;color:var(--gs-text-muted)}
.gs26-simulator-page .gs26-sim-figure strong{font-size:18px;font-variant-numeric:tabular-nums;overflow-wrap:normal;word-break:keep-all}
.gs26-simulator-page .gs26-scaled-card h3{font-size:0.875rem}
.gs26-simulator-page .gs26-scaled-card .gs26-card-headline{margin:0;font-size:1.125rem}
.gs26-simulator-page .gs26-scaled-card .gs26-sim-figure span{font-size:0.75rem}
.gs26-simulator-page .gs26-scaled-card .gs26-sim-figure strong{font-size:1rem}
.gs26-simulator-page .gs26-scaled-card .gs26-card-body{margin:0;font-size:0.875rem}
.gs26-simulator-page .gs26-scaled-card .gs26-card-note{margin:0;font-size:0.75rem;color:var(--gs-text-muted)}
.gs26-simulator-page .gs26-sim-input-list{list-style:none;margin:0;padding:0;display:grid;gap:6px;grid-template-columns:repeat(auto-fill,minmax(min(100%,300px),1fr))}
.gs26-simulator-page .gs26-sim-input{display:grid;gap:2px;min-width:0;padding:6px 8px;border:1px solid var(--gs-border-soft,rgba(148,163,184,.25));border-radius:8px;overflow-wrap:normal;word-break:normal}
.gs26-simulator-page .gs26-sim-input-line{display:flex;align-items:baseline;gap:4px 8px;min-width:0;flex-wrap:wrap}
.gs26-simulator-page .gs26-sim-input-name{flex:1 1 auto;min-width:min-content;font-size:13px;overflow-wrap:normal;word-break:normal;hyphens:manual}
.gs26-simulator-page .gs26-sim-input-value{flex:0 1 auto;margin-left:auto;text-align:right;font-weight:700;font-size:14px;font-variant-numeric:tabular-nums;min-width:0;overflow-wrap:normal;word-break:keep-all}
.gs26-simulator-page .gs26-sim-input--long .gs26-sim-input-value{flex:1 1 100%;order:3;margin-left:0;text-align:left}
.gs26-simulator-page .gs26-sim-input-info{flex:0 0 auto}
.gs26-simulator-page .gs26-sim-input-source{display:flex;flex-wrap:wrap;align-items:baseline;gap:4px;font-size:12px;color:var(--gs-text-muted);min-width:0;overflow-wrap:break-word}
.gs26-simulator-page .gs26-sim-input-source .gs-badge{flex:0 0 auto}
.gs26-simulator-page .gs26-sim-num-table th,.gs26-simulator-page .gs26-sim-num-table td{text-align:right;padding:2px 8px;white-space:nowrap;font-variant-numeric:tabular-nums;overflow-wrap:normal}
.gs26-simulator-page .gs26-sim-num-table th:first-child,.gs26-simulator-page .gs26-sim-num-table td:first-child{padding-left:0}
.gs26-simulator-page .gs26-sim-num{font-variant-numeric:tabular-nums;white-space:nowrap}
.gs26-simulator-page .gs26-sim-form-grid{display:grid;gap:8px;grid-template-columns:repeat(auto-fill,minmax(min(100%,150px),1fr));align-items:end}
.gs26-sim-run-form .gs26-sim-model-row{grid-template-columns:repeat(auto-fit,minmax(min(100%,18rem),1fr));align-items:start}
.gs26-sim-run-form .gs26-sim-choice{display:grid;gap:var(--gs-space-2);min-width:0;font-size:var(--gs-text-sm);font-weight:600}
.gs26-sim-run-form label{row-gap:var(--gs-space-2)!important}
.gs26-sim-run-form .gs26-sim-options{grid-template-columns:repeat(auto-fit,minmax(min(100%,10rem),1fr))}
.gs26-sim-run-form .gs26-sim-fill-by{grid-column:1/-1}
.gs26-sim-run-form .gs26-sim-select{display:grid;grid-template-columns:minmax(0,1fr);min-width:0}
.gs26-sim-run-form .gs26-sim-select > *{grid-area:1/1}
.gs26-sim-run-form .gs26-sim-select > select{width:100%;height:100%;min-height:44px;font:inherit;color:transparent;-webkit-text-fill-color:transparent}
.gs26-sim-run-form .gs26-sim-select option{color:var(--gs-field-text,var(--gs-text));-webkit-text-fill-color:currentColor}
.gs26-sim-run-form .gs26-sim-caption{z-index:1;pointer-events:none;align-self:center;min-width:0;padding-block:var(--gs-space-2);padding-inline:var(--gs-space-3) 2em;line-height:1.4;color:var(--gs-field-text,var(--gs-text));overflow-wrap:anywhere}
.gs26-dashboard-shell .gs26-sim-run-form .gs-btn,.gs26-dashboard-shell .gs26-simulator-page [data-sim-compare]{height:auto!important;line-height:1.4!important;white-space:normal;overflow-wrap:anywhere}
.gs26-simulator-page .gs26-sim-runs > .gs26-sim-form-grid{grid-template-columns:repeat(auto-fit,minmax(min(100%,15em),1fr))}
.gs26-simulator-page [data-sim-run-list]{grid-template-columns:repeat(auto-fill,minmax(min(100%,18rem),1fr));align-items:start}
.gs26-simulator-page [data-sim-run-list] > .gs26-sim-row{box-sizing:border-box;max-inline-size:24rem;width:100%}
.gs26-simulator-page [data-sim-run-list] button[data-sim-open]{height:auto!important;line-height:1.3!important}
.gs26-simulator-page .gs26-sim-runs > .gs26-sim-form-grid :is(input,select){box-sizing:border-box;min-width:0}
.gs26-simulator-page .gs26-sim-form-grid input[type=text],.gs26-simulator-page .gs26-sim-form-grid select{width:100%;max-width:100%}
.gs26-simulator-page .gs26-sim-charts{display:grid;gap:12px;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr))}
.gs26-simulator-page .gs26-sim-views{display:grid;gap:12px;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr));align-items:start}
.gs26-simulator-page .gs26-sim-section-head{display:flex;gap:8px;align-items:center;flex-wrap:wrap}";

fn figure(label: &str, value: String, test: &str) -> Element {
    rsx! { div {class:"gs26-sim-figure","data-sim-figure":"{test}", span {"{label}"} strong {"{value}"}} }
}

/// A figure with the band's (i) detail when the station served one.
fn band_figure(label: &str, value: String, test: &str, info: Option<String>) -> Element {
    rsx! { div {class:"gs26-sim-figure","data-sim-figure":"{test}",
        span {"{label}"}
        strong {"{value}"
            if let Some(body) = info {
                span {"data-sim-band-info":"{test}",style:"margin-left:6px;font-size:inherit;",
                    crate::telemetry_dashboard::info_modal::InfoButton {title:"Apogee band".to_string(),body}
                }
            }
        }
    } }
}

/// Reads `/api/live_prediction` (pushed over the websocket) into [`STATUS`]
/// and draws its layers; mounted by the Simulator page and the Map tab.
#[component]
pub(in crate::telemetry_dashboard) fn LivePredictionRuntime(
    #[props(default)] mut unavailable: Option<Signal<Option<String>>>,
) -> Element {
    use_future(move || async move {
        loop {
            // Only a station with the predictor answers an object; a station
            // without it is asked again only every minute. An unchanged
            // status redraws nothing.
            let next = if let Some(reason) = unavailable.as_mut() {
                let reply = super::simulator_read_status::read_object(STATUS_PATH, "status").await;
                super::set_signal_if_changed(reason, reply.as_ref().err().cloned());
                reply
            } else {
                super::http_get_json::<Value>(STATUS_PATH).await
            };
            let Some(next) = next.ok().filter(Value::is_object) else {
                super::sleep_ms(60_000).await;
                continue;
            };
            if STATUS.peek().as_ref() != Some(&next) {
                let layers_changed = STATUS
                    .peek()
                    .as_ref()
                    .is_none_or(|old| old["overlays"] != next["overlays"]);
                if layers_changed {
                    draw_layers(&next);
                }
                *STATUS.write() = Some(next);
            }
            super::status_push::wait(STATUS_PATH, 5_000).await;
        }
    });
    rsx! {}
}

/// The station's overlays on the map, under their layer ids.
fn draw_layers(status: &Value) {
    for layer in [LAYER_LANDING_AREA, LAYER_PREDICTED_PATH] {
        let overlay = serde_json::from_value::<super::map_overlays::MapOverlay>(
            status["overlays"][layer].clone(),
        )
        .ok()
        .filter(|o| !o.is_empty());
        super::map_overlays::set(layer, overlay.as_slice());
    }
}

/// The pre-fire line: the apogee the station estimates from the loaded fill
/// and the target, while the station is between the fill and the launch
/// (`stage_now` `post_fill_estimate`) and has an estimate.
pub(in crate::telemetry_dashboard) fn pre_fire_line(status: &Value) -> Option<String> {
    if status["stage_now"] != "post_fill_estimate" {
        return None;
    }
    let e = &status["estimate"];
    let unit = super::apogee_band_view::unit_of(status);
    let alt = |v: f64| super::apogee_band_view::altitude(&Value::from(v), unit);
    let current = &e["output"]["current_fill"];
    let apogee = current["apogee_m"].as_f64()?;
    let band = super::apogee_band_view::band_suffix(current, unit);
    let target = e["inputs"]["target_apogee_m"]
        .as_f64()
        .or_else(|| status["targets"]["output"]["targets"]["target_apogee_m"].as_f64());
    Some(match target {
        Some(t) => format!(
            "Est. apogee from current fill: {}{band} (target {})",
            alt(apogee),
            alt(t)
        ),
        None => format!("Est. apogee from current fill: {}{band}", alt(apogee)),
    })
}

/// The pre-fire line in the Actions status area (read-only, a prediction).
#[component]
pub(in crate::telemetry_dashboard) fn PreFireEstimate() -> Element {
    let status = STATUS.read();
    let line = status.as_ref().and_then(pre_fire_line);
    // The motor numbers join the line between the fill and the launch.
    let motor = status
        .as_ref()
        .filter(|s| s["stage_now"] == "post_fill_estimate")
        .and_then(super::motor_prediction_view::pre_fire_motor_text);
    rsx! {
        LivePredictionRuntime {}
        if let Some(text) = line {
            p { class: "gs26-status-line is-info", role: "status", "data-pre-fire-estimate": "",
                span { class: "gs26-status-text", "{text}" }
                span { class: "gs-badge gs-badge--warn", style: "margin-left:6px;", "Prediction" }
            }
        }
        if let Some(text) = motor {
            p { class: "gs26-status-line is-info", role: "status", "data-pre-fire-motor": "",
                span { class: "gs26-status-text", "{text}" }
                span { class: "gs-badge gs-badge--warn", style: "margin-left:6px;", "Prediction" }
            }
        }
    }
}

/// The form remembers its preset name, but the picker sends the catalogue id.
pub(super) fn preset_choices(presets: &[Value], name: &str) -> (String, Vec<(String, String)>) {
    let mut selected = String::new();
    let mut options = vec![(String::new(), "Station defaults".to_owned())];
    for preset in presets {
        let (Some(id), Some(label)) = (preset["id"].as_str(), preset["name"].as_str()) else {
            continue;
        };
        if !id.is_empty() && !label.is_empty() {
            if !name.is_empty() && name == label {
                selected = id.to_owned();
            }
            options.push((id.to_owned(), label.to_owned()));
        }
    }
    (selected, options)
}

/// Short lists use the same pressed choices as Settings. Longer lists retain the
/// platform picker while the complete station caption can wrap on its face.
#[component]
pub(super) fn RunChoice(
    label: &'static str,
    field: &'static str,
    #[props(default)] plan: bool,
    options: Vec<(String, String)>,
    value: String,
    theme: ThemeConfig,
    onchange: EventHandler<String>,
) -> Element {
    use crate::telemetry_dashboard::settings::form_controls::{
        MAX_BUTTON_CHOICES, choice_chip_style,
    };
    if (1..=MAX_BUTTON_CHOICES).contains(&options.len()) {
        return rsx! {
            div { class: "gs26-sim-choice", role: "group", aria_label: label, "data-sim-field": (!plan && field != "preset").then_some(field), "data-field": plan.then_some(field), "data-sim-preset": (field == "preset").then_some(""),
                span { "{label}" }
                div { class: "gs-btn-row gs26-sim-options",
                    for (choice_key, (id, caption)) in crate::telemetry_dashboard::list_keys::keyed(options, |option| option.0.clone()) {
                        button { key: "{choice_key}", r#type: "button", class: "gs-btn", value: "{id}",
                            aria_pressed: (id == value).to_string(), style: choice_chip_style(&theme, id == value),
                            onclick: { let id = id.clone(); move |_| onchange.call(id.clone()) }, "{caption}"
                        }
                    }
                }
            }
        };
    }
    let caption = options
        .iter()
        .find(|(id, _)| id == &value)
        .or_else(|| options.first())
        .map(|(_, label)| label.clone())
        .unwrap_or_default();
    rsx! {
        label { class: "gs26-sim-choice",
            span { "{label}" }
            span { class: "gs26-sim-select",
                select { "data-sim-field": (!plan && field != "preset").then_some(field), "data-field": plan.then_some(field), "data-sim-preset": (field == "preset").then_some(""), aria_label: label, onchange: move |event| onchange.call(event.value()),
                    for (choice_key, (id, caption)) in crate::telemetry_dashboard::list_keys::keyed(options, |option| option.0.clone()) {
                        option { key: "{choice_key}", value: "{id}", selected: id == value, "{caption}" }
                    }
                }
                span { class: "gs26-sim-caption", aria_hidden: "true", "{caption}" }
            }
        }
    }
}

/// Opens what a finished simulation made (the progress card's "Open result").
fn open_result((kind, id): (String, String)) {
    use super::sim_pages::{PAGE, Page, open_run};
    match kind.as_str() {
        "sim_run" => open_run(id),
        "refine" => *PAGE.write() = Page::Refine,
        "flight_setup" => *PAGE.write() = Page::FlightSetup,
        "ff_flight" => {
            *PAGE.write() = Page::Flight;
            *super::sim_ff_flight_view::OPEN_FF_FLIGHT.write() = Some(id);
        }
        "motor_refine" => *PAGE.write() = Page::Refine,
        _ => {}
    }
}

fn page_header() -> Element {
    // The station's title names the model its runs fly ("Simulator · FlightForge").
    let title = super::simulator_provider::entry_title().unwrap_or_else(|| "Simulator".into());
    rsx! {
        header {style:"display:grid;gap:4px;",
            h2 {style:"margin:0;","{title}"}
            p {style:"margin:0;font-size:13px;color:var(--gs-text-muted);","Simulations run on the station without controlling hardware."}
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn SimulatorTab(theme: ThemeConfig) -> Element {
    let mut opened = use_signal(|| None::<Result<Value, String>>);
    let unavailable = use_signal(|| None::<String>);
    let failure = unavailable();
    let status = STATUS.read().clone().filter(|_| failure.is_none());
    // The planner's flight plans and the station predictor belong to Runs.
    let runs_only = if *super::sim_pages::PAGE.read() == super::sim_pages::Page::Runs {
        "display:contents"
    } else {
        "display:none"
    };
    let Some(s) = status else {
        return rsx! { LivePredictionRuntime {unavailable: Some(unavailable)} style {{SIMULATOR_CSS}} style {{super::sim_pages::CSS}}
        div {class:"gs26-simulator-page gs-fit","data-simulator-page":"",style:"display:grid;gap:var(--gs-space-3);padding:var(--gs-space-3);max-width:1100px;margin:0 auto;min-width:0;box-sizing:border-box;color:{theme.text_primary};",
            {page_header()}
            super::sim_progress::ProgressPanel { on_open: open_result }
            super::sim_pages::SimulatorPages { theme: theme.clone() }
            div { style: runs_only, section { class: "gs-card", "data-flight-plans": "", style: "min-width:0;", super::flight_plans_view::FlightSimPanel { theme: theme.clone() } } }
            if let Some(reason) = failure { super::simulator_read_status::ReadNotice {reason} } else { p {role:"status","Reading the station's predictor…"} } } };
    };
    let targets = &s["targets"];
    let estimate = &s["estimate"];
    let t = &targets["output"]["targets"];
    let e = &estimate["output"]["current_fill"];
    let flight = &s["in_flight"];
    let pred = &flight["prediction"];
    let actual = flight["actual_apogee_m_agl"].as_f64();
    let landing = &s["landing"];
    let area = &landing["area"];
    let current_inputs = if !landing.is_null() {
        landing["inputs"].clone()
    } else if flight["inputs"].is_object() && s["stage_now"] == "in_flight" {
        flight["inputs"].clone()
    } else if !estimate.is_null() {
        estimate["inputs"].clone()
    } else {
        targets["inputs"].clone()
    };
    let current_collected = if !estimate.is_null() {
        estimate["collected"].clone()
    } else {
        targets["collected"].clone()
    };
    let altitude = super::simulator_weather::altitude_text(
        &flight["altitude"],
        super::apogee_band_view::unit_of(&s),
    );
    let history: Vec<Value> = s["history"].as_array().cloned().unwrap_or_default();
    let has_map = !s["overlays"][LAYER_LANDING_AREA].is_null()
        || !s["overlays"][LAYER_PREDICTED_PATH].is_null()
        || !s["overlays"][crate::telemetry_dashboard::map::map_layers::LANDING_SPOT].is_null();
    let admin = crate::auth::is_admin();
    let motor = s["motor_prediction"].clone();
    let motor_first = super::motor_prediction_view::motor_first(&motor);
    let has_motor = motor.is_object();
    let unit = super::apogee_band_view::unit_of(&s);
    let units = super::sim_runs::Units::of_user();
    let alt = |v: &Value| super::apogee_band_view::altitude(v, unit);
    let apogee = |f: &Value| {
        format!(
            "{}{}",
            alt(&f["apogee_m"]),
            super::apogee_band_view::band_suffix(f, unit)
        )
    };
    let target_label = t["flight"]["apogee_label"]
        .as_str()
        .filter(|l| !l.is_empty())
        .unwrap_or("Predicted apogee at the targets")
        .to_string();
    rsx! {
        LivePredictionRuntime {unavailable: Some(unavailable)}
        style {{SIMULATOR_CSS}} style {{super::sim_pages::CSS}}
        div {class:"gs26-simulator-page gs-fit","data-simulator-page":"",style:"display:grid;gap:var(--gs-space-3);padding:var(--gs-space-3);max-width:1100px;margin:0 auto;min-width:0;box-sizing:border-box;color:{theme.text_primary};overflow-wrap:anywhere;",
            {page_header()}
            super::sim_progress::ProgressPanel { on_open: open_result }
            super::sim_pages::SimulatorPages { theme: theme.clone() }
            div { style: runs_only,
            section { class: "gs-card", "data-flight-plans": "", style: "min-width:0;", super::flight_plans_view::FlightSimPanel { theme: theme.clone() } }
            header {"data-sim-predictor":"",style:"display:grid;gap:4px;",
                h2 {style:"margin:0;font-size:20px;","Station predictor (live)"}
                p {style:"margin:0;color:var(--gs-text-muted);",
                    span {class:"gs-badge gs-badge--warn","data-predicted-label":"",style:"margin-right:6px;","Prediction"}
                    "The station's predictor, running on its own from live data: model estimates, not measurements. Real telemetry and the rocket's GPS always take priority. Nothing here changes an operation."
                }
                p {style:"margin:0;font-size:13px;","Now: " strong {"{stage_label(s[\"stage_now\"].as_str().unwrap_or(\"\"))}"} " · flight state {s[\"flight_state\"].as_str().unwrap_or(\"—\")}"}
            }
            if has_motor && motor_first {
                super::motor_prediction_view::MotorSection {theme:theme.clone(),block:motor.clone()}
            }
            Card {title:"Targets and estimate".to_string(),
                if t.is_object() || e.is_object() {
                    div {class:"gs26-sim-figures",
                        {figure("Fill mass target", num(&t["fill_mass_kg"], 2, " kg"), "fill-target")}
                        {figure("Pressure target", num(&t["pressure_psi"], 0, " psi"), "pressure-target")}
                        {figure("Target apogee", alt(&t["target_apogee_m"]), "target-apogee")}
                        {band_figure(&target_label, apogee(&t["flight"]), "target-flight-apogee", super::apogee_band_view::band_info(&t["flight"], unit))}
                        {band_figure("Est. apogee from current fill", apogee(e), "estimate-apogee", super::apogee_band_view::band_info(e, unit))}
                        {figure("Loaded fill", num(&e["fill_kg"], 2, " kg"), "loaded-fill")}
                    }
                    if t["reachable"] == false { p {class:"gs-notice gs-notice--warn",style:"margin:0;","The model cannot reach the target apogee in its fill range: the closest fill is shown."} }
                    p {style:"margin:0;font-size:12px;color:var(--gs-text-muted);","Shown only: fill targets are applied in Settings › Flight › Apogee planner, with its confirmation."}
                } else {
                    p {style:"margin:0;","No targets yet: the station computes them from the apogee planner's settings and weather."}
                }
            }
            if has_motor && !motor_first {
                super::motor_prediction_view::MotorSection {theme:theme.clone(),block:motor.clone()}
            }
            super::sim_ff_live::FfLiveCard {block:s["flightforge_live"].clone(),unit:unit.to_string()}
            super::recovery_view::RecoveryCard {theme:theme.clone(),place:"simulator".to_string()}
            if pred.is_object() {
                section {class:"gs-card gs26-scaled-card","data-sim-in-flight":"",style:"display:grid;gap:6px;min-width:0;",
                    h3 {style:"margin:0;","In flight"}
                    div {class:"gs26-sim-figures",
                        if let Some(a) = actual {
                            {figure("Actual apogee (FC)", alt(&Value::from(a)), "actual-apogee")}
                            {figure("Predicted apogee (comparison)", alt(&pred["apogee_m_agl"]), "path-apogee")}
                        } else {
                            {figure("Predicted apogee AGL", alt(&pred["apogee_m_agl"]), "path-apogee")}
                        }
                        {figure("Predicted landing", format!("{}, {}", coord(&pred["landing"]["lat_deg"]), coord(&pred["landing"]["lon_deg"])), "path-landing")}
                        {figure("Update", update_text(flight), "path-update")}
                    }
                    if let Some(text) = altitude.clone() { p {"data-sim-altitude":"",class:"gs26-card-note","{text}"} }
                    p {class:"gs26-card-note","The predicted path starts at the rocket's newest position; behind it the flown track is the real one."}
                }
            }
            if area.is_object() {
                section {class:"gs-card gs26-scaled-card","data-sim-landing-area":"",style:"display:grid;gap:6px;min-width:0;",
                    h3 {style:"margin:0;","Landing area"}
                    p {"data-sim-landing-source":"{area[\"source\"].as_str().unwrap_or(\"\")}",class:"gs26-card-headline",strong {"{area[\"source_label\"].as_str().unwrap_or(\"\")}"}}
                    div {class:"gs26-sim-figures",
                        {figure("Position", format!("{}, {}", coord(&area["estimate"]["lat_deg"]), coord(&area["estimate"]["lon_deg"])), "landing-position")}
                        {figure("Radius", dist(&area["estimate"]["radius_m"], units), "landing-radius")}
                        {figure("Drift so far", dist(&area["estimate"]["moved_m"], units), "landing-moved")}
                    }
                }
            }
            if has_map {
                OverlayPreview { data: Preview::station(&s) }
            }
            Card {title:"Inputs used".to_string(),
                if current_inputs.is_object() { InputsTable {theme:theme.clone(),inputs:current_inputs} } else { p {style:"margin:0;","No run yet."} }
                super::simulator_weather::EditWeatherButton {theme:theme.clone()}
            }
            if current_collected.is_object() {
                Card {title:"Collected inputs".to_string(),
                    super::simulator_weather::CollectedInputs {collected:current_collected}
                }
            }
            Card {title:"Run history".to_string(),
                if history.is_empty() {
                    p {style:"margin:0;","No runs recorded yet."}
                } else {
                    ul {"data-sim-history":"",style:"list-style:none;margin:0;padding:0;display:grid;gap:4px;",
                        for entry in history.iter().take(40) {
                            li {key:"{entry[\"id\"].as_str().unwrap_or(\"\")}",
                                button {r#type:"button",class:"gs-btn gs-btn--ghost","data-sim-history-entry":"{entry[\"id\"].as_str().unwrap_or(\"\")}",style:"width:100%;text-align:left;",
                                    onclick:{let id=entry["id"].as_str().unwrap_or("").to_string();move|_|{let id=id.clone();opened.set(None);spawn(async move{let r=super::http_get_json::<Value>(&format!("{STATUS_PATH}/history/{id}")).await;opened.set(Some(r));});}},
                                    "{super::recording_store_view::utc_label(entry[\"created_ms\"].as_i64().unwrap_or(0))} · {stage_label(entry[\"stage\"].as_str().unwrap_or(\"\"))} · {headline(entry)}"
                                }
                            }
                        }
                    }
                }
                match opened() {
                    None => rsx! {},
                    Some(Err(err)) => rsx! { p {role:"status",class:"gs-notice gs-notice--warn",style:"margin:0;","Cannot read that run: {err}"} },
                    Some(Ok(r)) => rsx! {
                        article {"data-sim-run":"{r[\"id\"].as_str().unwrap_or(\"\")}",style:"display:grid;gap:6px;border:1px solid {theme.border};border-radius:10px;padding:10px;",
                            div {style:"display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                                strong {style:"flex:1;","{stage_label(r[\"stage\"].as_str().unwrap_or(\"\"))} · {super::recording_store_view::utc_label(r[\"created_ms\"].as_i64().unwrap_or(0))}"}
                                button {r#type:"button",class:"gs-btn",onclick:move|_|opened.set(None),"Close"}
                            }
                            p {style:"margin:0;font-size:13px;color:var(--gs-text-muted);","Model version {r[\"model_version\"]} · {r[\"model_source\"].as_str().unwrap_or(\"\")}"}
                            InputsTable {theme:theme.clone(),inputs:r["inputs"].clone()}
                            super::simulator_weather::CollectedInputs {collected:r["collected"].clone()}
                            if let Some(text) = super::simulator_weather::altitude_text(&r["inputs"]["altitude"], unit) { p {style:"margin:0;font-size:13px;","{text}"} }
                        }
                    },
                }
            }
            if admin {
                p {style:"margin:0;font-size:12px;color:var(--gs-text-muted);","Simulated-firmware and HITL sessions are a station mode: Settings › Ground Station › Mode."}
            }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_area_distances_follow_the_user_unit_and_the_update_is_grouped() {
        let metric = super::super::sim_runs::Units { metric: true };
        let imperial = super::super::sim_runs::Units { metric: false };
        assert_eq!(dist(&Value::from(85.0), metric), "85 m");
        assert_eq!(dist(&Value::from(1234.0), metric), "1.23 km");
        assert_eq!(dist(&Value::from(85.0), imperial), "279 ft");
        assert_eq!(dist(&Value::Null, imperial), "—");
        let flight = serde_json::json!({"seq": 12345, "compute_us": 1500});
        assert_eq!(update_text(&flight), "#12,345 · 1,500 µs");
    }

    fn choice_html(count: usize, plan: bool) -> String {
        #[derive(Props, PartialEq, Clone)]
        struct Case {
            count: usize,
            plan: bool,
        }
        fn app(case: Case) -> Element {
            let options = (0..case.count)
                .map(|id| {
                    (
                        id.to_string(),
                        format!("Library opening hours for weekday {id}"),
                    )
                })
                .collect::<Vec<_>>();
            rsx! {
                {page_header()}
                RunChoice {
                    label: "Hours", field: "hours", plan: case.plan,
                    theme: ThemeConfig::default(), value: "0".to_owned(), options,
                    onchange: move |_| {},
                }
            }
        }
        let mut dom = VirtualDom::new_with_props(app, Case { count, plan });
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn short_choices_are_named_pressed_groups_with_one_current_option() {
        for count in 1..=3 {
            let html = choice_html(count, true);
            assert!(html.contains(r#"role="group""#));
            assert!(html.contains(r#"aria-label="Hours""#));
            assert!(html.contains(r#"data-field="hours""#));
            assert!(!html.contains("data-sim-field"));
            assert_eq!(html.matches("<button").count(), count);
            assert_eq!(html.matches(r#"aria-pressed="true""#).count(), 1);
            assert_eq!(html.matches(r#"aria-pressed="false""#).count(), count - 1);
            assert!(!html.contains("<select"));
            assert!(!html.contains("data-sim-label"));
        }
    }

    #[test]
    fn large_choices_keep_the_native_control_and_wrapping_label() {
        let html = choice_html(4, false);
        assert_eq!(html.matches("<select").count(), 1);
        assert_eq!(html.matches("<option").count(), 4);
        assert!(html.contains(r#"data-sim-field="hours""#));
        assert!(!html.contains("data-field="));
        assert!(!html.contains("<button"));
        assert!(html.contains("gs26-sim-caption"));
        assert_eq!(
            html.matches("Library opening hours for weekday 0").count(),
            2
        );
    }

    #[test]
    fn preset_caption_uses_the_saved_name_but_the_selection_keeps_the_id() {
        let presets = serde_json::json!([
            {"id":"one","name":"Tuesday"},
            {"id":"two","name":"Wednesday"},
            {"id":""}, {"name": "No id"}
        ]);
        let presets = presets.as_array().unwrap();
        let (id, choices) = preset_choices(presets, "Wednesday");
        assert_eq!(id, "two");
        assert_eq!(choices.len(), 3);
        assert_eq!(choices[0], (String::new(), "Station defaults".to_owned()));
        assert_eq!(choices[2], (id, "Wednesday".to_owned()));
        assert!(preset_choices(presets, "").0.is_empty());
    }

    fn fixture(name: &str) -> Value {
        crate::backend_contract::fixture(name)
    }

    #[test]
    fn inputs_show_value_source_and_age_and_say_not_available() {
        let status = fixture("live-prediction/status");
        // With the weather in detail, its rows are in the weather table only.
        let units = super::super::sim_runs::Units { metric: true };
        let detailed = input_rows(&status["targets"]["inputs"], units);
        assert!(detailed.iter().all(|r| r.name != "Surface wind"));
        assert!(detailed.iter().any(|r| r.name == "Target apogee"));
        // An older station (no detail): the rows and winds stay here.
        let mut legacy = status["targets"]["inputs"].clone();
        legacy.as_object_mut().unwrap().remove("weather_detail");
        let inputs = &legacy;
        let rows = input_rows(inputs, units);
        let wind = rows.iter().find(|r| r.name == "Surface wind").unwrap();
        assert!(wind.value.contains("4.0 m/s from 300°"), "{wind:?}");
        assert!(wind.source.starts_with("forecast"), "{wind:?}");
        assert_eq!(wind.age, "10 min old");
        let humidity = rows.iter().find(|r| r.name == "Humidity").unwrap();
        assert_eq!(humidity.source, "not available");
        assert_eq!(humidity.note, "dry air");
        assert_eq!(wind_rows(inputs, units).len(), 1);
        assert_eq!(wind_rows(&serde_json::json!({}), units).len(), 0);
        // The vehicle and the motor read by their names, the file behind the (i).
        let vehicle = detailed.iter().find(|r| r.name == "Vehicle").unwrap();
        assert_eq!(vehicle.value, "SWEET V6");
        assert!(vehicle.note.contains("vehicle.json"), "{vehicle:?}");
        assert!(vehicle.source.is_empty());
        let motor = detailed.iter().find(|r| r.name == "Motor").unwrap();
        assert!(motor.value.starts_with("Physics model"), "{motor:?}");
        // Imperial units: the target in feet, the temperature in °F.
        let imperial = input_rows(
            &status["targets"]["inputs"],
            super::super::sim_runs::Units { metric: false },
        );
        let target = imperial.iter().find(|r| r.name == "Target apogee").unwrap();
        assert_eq!(target.value, "10,000 ft");
    }

    #[test]
    fn a_number_keeps_its_unit() {
        assert_eq!(keep_units("4.0 m/s from 300°"), "4.0\u{a0}m/s from 300°");
        assert_eq!(
            keep_units("standard · pressure altitude 890 m"),
            "standard · pressure altitude 890\u{a0}m"
        );
    }

    #[test]
    fn the_pre_fire_line_shows_the_estimate_and_target_between_fill_and_launch() {
        let mut status = fixture("live-prediction/status");
        assert_eq!(pre_fire_line(&status), None, "landed: no pre-fire line");
        status["stage_now"] = "post_fill_estimate".into();
        let current = status["estimate"]["output"]["current_fill"].clone();
        let unit = super::super::apogee_band_view::unit_of(&status);
        let alt = |v: &Value| super::super::apogee_band_view::altitude(v, unit);
        let band = super::super::apogee_band_view::band_suffix(&current, unit);
        assert!(band.ends_with(", 90 %)"), "{band}");
        assert_eq!(
            pre_fire_line(&status).unwrap(),
            format!(
                "Est. apogee from current fill: {}{band} (target {})",
                alt(&current["apogee_m"]),
                alt(&Value::from(3048.0))
            )
        );
        status["estimate"] = Value::Null;
        assert_eq!(pre_fire_line(&status), None);
    }

    #[test]
    fn history_lines_and_layers_come_from_the_station() {
        let status = fixture("live-prediction/status");
        assert_eq!(status["layers"]["landing_area"], LAYER_LANDING_AREA);
        assert_eq!(status["layers"]["predicted_path"], LAYER_PREDICTED_PATH);
        let history = status["history"].as_array().unwrap();
        assert!(
            headline(&history[0]).contains("loaded → apogee"),
            "{}",
            headline(&history[0])
        );
        assert!(
            headline(&history[1]).starts_with("fill "),
            "{}",
            headline(&history[1])
        );
        for layer in [LAYER_LANDING_AREA, LAYER_PREDICTED_PATH] {
            let overlay: super::super::map_overlays::MapOverlay =
                serde_json::from_value(status["overlays"][layer].clone()).unwrap();
            assert_eq!(overlay.id, layer);
            assert!(overlay.predicted && !overlay.is_empty());
        }
        let text = status.to_string();
        assert!(!text.contains("\"simulated\":true"));
    }
}

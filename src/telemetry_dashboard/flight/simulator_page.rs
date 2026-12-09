//! The Simulator page: a view-only window on the station's live predictor
//! (GroundStation26 docs/live-prediction.md). It shows the fill mass and
//! pressure targets, the apogee estimated from the loaded fill, the predicted
//! path in flight and the landing area, each with the inputs it used (value,
//! source, age), and the run history. It has no inputs and no controls: the
//! station runs the predictor on its own and nothing here can change an
//! operation. Everything shown is a prediction, never measured or simulated
//! data; where the real value exists (the actual apogee) it wins. The Motor
//! section (`motor_prediction_view`) shows the station's motor prediction;
//! its run kind select is the one control, a simulator setting that changes
//! only what is put first.
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde_json::Value;

/// A page another view asks the dashboard to show (`(request number, tab id)`).
pub(in crate::telemetry_dashboard) static OPEN_TAB_REQUEST: GlobalSignal<(u64, &'static str)> =
    Signal::global(|| (0, ""));

/// Show the page with this tab id (closing Settings when it is open).
pub(in crate::telemetry_dashboard) fn request_tab(id: &'static str) {
    let next = OPEN_TAB_REQUEST.peek().0.saturating_add(1);
    *OPEN_TAB_REQUEST.write() = (next, id);
}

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
        .map(|x| format!("{x:.digits$}{unit}"))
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

/// The inputs a run used (the predictor's own snapshot): every value with its
/// source and age; a missing one says "not available" and the assumption.
pub(in crate::telemetry_dashboard) fn input_rows(inputs: &Value) -> Vec<InputRow> {
    let w = &inputs["weather"];
    // With the weather in detail (its own table), the weather rows are not repeated here.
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
            num(&inputs["fill_kg"], 2, " kg"),
        ),
        (
            "Tank / supercharge pressure",
            "supercharge_psi",
            num(&inputs["supercharge_psi"], 0, " psi"),
        ),
        (
            "Tank (N₂O) temperature",
            "tank_temp_c",
            num(&inputs["tank_temp_c"], 1, " °C"),
        ),
        (
            "Target apogee",
            "target_apogee_m",
            num(&inputs["target_apogee_m"], 0, " m"),
        ),
        (
            "Surface wind",
            "weather",
            format!(
                "{} from {}, gusts {}",
                num(&w["wind_mps"], 1, " m/s"),
                num(&w["wind_from_deg"], 0, "°"),
                num(&w["gust_mps"], 1, " m/s")
            ),
        ),
        (
            "Surface temperature",
            "weather",
            num(&w["surface_temp_c"], 1, " °C"),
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
            InputRow {
                name: name.into(),
                value,
                source,
                age,
                note,
            }
        })
        .collect()
}

/// Winds aloft by height (AGL): speed, direction, temperature.
pub(in crate::telemetry_dashboard) fn wind_rows(inputs: &Value) -> Vec<[String; 4]> {
    inputs["weather"]["levels"]
        .as_array()
        .map(|levels| {
            levels
                .iter()
                .map(|l| {
                    [
                        num(&l["h_agl_m"], 0, " m"),
                        num(&l["speed_mps"], 1, " m/s"),
                        num(&l["from_deg"], 0, "°"),
                        num(&l["temp_c"], 1, " °C"),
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

#[component]
fn InputsTable(theme: ThemeConfig, inputs: Value) -> Element {
    let rows = input_rows(&inputs);
    let detailed = inputs["weather_detail"].is_object();
    let winds = if detailed {
        Vec::new()
    } else {
        wind_rows(&inputs)
    };
    let aloft = source_of(&inputs, "winds_aloft");
    rsx! {
        div {"data-sim-inputs":"",style:"display:grid;gap:6px;min-width:0;",
            if detailed { super::simulator_weather::WeatherSnapshot {theme:theme.clone(),inputs:inputs.clone()} }
            table {style:"border-collapse:collapse;font-size:13px;width:100%;",
                thead {tr {th {style:"text-align:left;padding:2px 8px 2px 0;","Input"} th {style:"text-align:left;padding:2px 8px;","Value"} th {style:"text-align:left;padding:2px 0;","Source"}}}
                tbody {
                    for r in rows {
                        tr {key:"{r.name}","data-sim-input":"{r.name}",
                            td {style:"padding:2px 8px 2px 0;vertical-align:top;","{r.name}"}
                            td {style:"padding:2px 8px;vertical-align:top;","{r.value}"}
                            td {style:"padding:2px 0;color:{theme.text_muted};vertical-align:top;",
                                "{r.source}" if !r.age.is_empty() {" · {r.age}"}
                                if !r.note.is_empty() {br {} em {"{r.note}"}}
                            }
                        }
                    }
                }
            }
            if detailed {
            } else if winds.is_empty() {
                p {"data-sim-winds":"none",style:"margin:0;font-size:13px;","Winds aloft: " strong {"not available"} if !aloft.2.is_empty() {" — {aloft.2}"}}
            } else {
                table {"data-sim-winds":"",style:"border-collapse:collapse;font-size:13px;",
                    caption {style:"text-align:left;","Winds aloft — {aloft.0}" if !aloft.1.is_empty() {" · {aloft.1}"}}
                    thead {tr {th {style:"text-align:right;padding:2px 8px 2px 0;","Height AGL"} th {style:"text-align:right;padding:2px 8px;","Speed"} th {style:"text-align:right;padding:2px 8px;","From"} th {style:"text-align:right;padding:2px 0;","Temperature"}}}
                    tbody {for (i, w) in winds.into_iter().enumerate() {tr {key:"{i}", for (j, c) in w.into_iter().enumerate() {td {key:"{j}",style:"text-align:right;padding:2px 8px 2px 0;","{c}"}}}}}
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

/// Keeps every block inside the page width on a phone.
const SIMULATOR_CSS: &str = ".gs26-simulator-page section,.gs26-simulator-page table{min-width:0;max-width:100%;box-sizing:border-box}
.gs26-simulator-page td,.gs26-simulator-page th{overflow-wrap:anywhere}
.gs26-simulator-page .gs26-sim-figures{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,150px),1fr));gap:8px}
.gs26-simulator-page .gs26-sim-figure{display:grid;gap:2px}
.gs26-simulator-page .gs26-sim-figure span{font-size:12px;color:var(--gs-text-muted)}
.gs26-simulator-page .gs26-sim-figure strong{font-size:18px}";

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
pub(in crate::telemetry_dashboard) fn LivePredictionRuntime() -> Element {
    use_future(move || async move {
        loop {
            // Only a station with the predictor answers an object; a station
            // without it is asked again only every minute. An unchanged
            // status redraws nothing.
            let next = super::http_get_json::<Value>(STATUS_PATH).await;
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

#[component]
pub(in crate::telemetry_dashboard) fn SimulatorTab(theme: ThemeConfig) -> Element {
    let mut opened = use_signal(|| None::<Result<Value, String>>);
    let status = STATUS.read().clone();
    let Some(s) = status else {
        return rsx! { LivePredictionRuntime {} div {class:"gs26-simulator-page","data-simulator-page":"",style:"padding:var(--gs-space-3);",
        h2 {style:"margin:0;","Simulator"} p {role:"status","Reading the station's predictor…"} } };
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
    let altitude = super::simulator_weather::altitude_text(&flight["altitude"]);
    let history: Vec<Value> = s["history"].as_array().cloned().unwrap_or_default();
    let has_map = !s["overlays"][LAYER_LANDING_AREA].is_null()
        || !s["overlays"][LAYER_PREDICTED_PATH].is_null();
    let admin = crate::auth::is_admin();
    let motor = s["motor_prediction"].clone();
    let motor_first = super::motor_prediction_view::motor_first(&motor);
    let has_motor = motor.is_object();
    let unit = super::apogee_band_view::unit_of(&s);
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
        LivePredictionRuntime {}
        style {{SIMULATOR_CSS}}
        div {class:"gs26-simulator-page","data-simulator-page":"",style:"display:grid;gap:var(--gs-space-3);padding:var(--gs-space-3);max-width:960px;margin:0 auto;min-width:0;box-sizing:border-box;color:{theme.text_primary};overflow-wrap:anywhere;",
            header {style:"display:grid;gap:4px;",
                h2 {style:"margin:0;","Simulator"}
                p {style:"margin:0;color:var(--gs-text-muted);",
                    span {class:"gs-badge gs-badge--warn","data-predicted-label":"",style:"margin-right:6px;","Prediction"}
                    "The station's predictor, running on its own from live data: model estimates, not measurements. Real telemetry and the rocket's GPS always take priority. Nothing on this page changes an operation."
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
                    if e.is_object() && t.is_object() {
                        p {"data-sim-compare":"",style:"margin:0;","Est. apogee from current fill: " strong {"{alt(&e[\"apogee_m\"])}"} " (target {alt(&t[\"target_apogee_m\"])})"}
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
            if pred.is_object() {
                Card {title:"In flight".to_string(),
                    div {class:"gs26-sim-figures",
                        if let Some(a) = actual {
                            {figure("Actual apogee (FC)", format!("{a:.0} m"), "actual-apogee")}
                            {figure("Predicted apogee (comparison)", num(&pred["apogee_m_agl"], 0, " m"), "path-apogee")}
                        } else {
                            {figure("Predicted apogee AGL", num(&pred["apogee_m_agl"], 0, " m"), "path-apogee")}
                        }
                        {figure("Predicted landing", format!("{}, {}", num(&pred["landing"]["lat_deg"], 5, ""), num(&pred["landing"]["lon_deg"], 5, "")), "path-landing")}
                        {figure("Update", format!("#{} · {} µs", flight["seq"].as_u64().unwrap_or(0), flight["compute_us"].as_u64().unwrap_or(0)), "path-update")}
                    }
                    if let Some(text) = altitude.clone() { p {"data-sim-altitude":"",style:"margin:0;font-size:13px;","{text}"} }
                    p {style:"margin:0;font-size:13px;","The predicted path starts at the rocket's newest position; behind it the flown track is the real one."}
                }
            }
            if area.is_object() {
                Card {title:"Landing area".to_string(),
                    p {"data-sim-landing-source":"{area[\"source\"].as_str().unwrap_or(\"\")}",style:"margin:0;",strong {"{area[\"source_label\"].as_str().unwrap_or(\"\")}"}}
                    div {class:"gs26-sim-figures",
                        {figure("Position", format!("{}, {}", num(&area["estimate"]["lat_deg"], 5, ""), num(&area["estimate"]["lon_deg"], 5, "")), "landing-position")}
                        {figure("Radius", num(&area["estimate"]["radius_m"], 0, " m"), "landing-radius")}
                        {figure("Drift so far", num(&area["estimate"]["moved_m"], 0, " m"), "landing-moved")}
                    }
                }
            }
            if has_map {
                section {class:"gs-card",style:"display:grid;gap:6px;",
                    p {style:"margin:0;","The landing area (layer “landing_area”) and the predicted path (layer “predicted_path”) are drawn on the map."}
                    button {r#type:"button",class:"gs-btn","data-sim-open-map":"",style:"justify-self:start;",onclick:move|_|request_tab("map"),"Open the map"}
                }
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
                            if let Some(text) = super::simulator_weather::altitude_text(&r["inputs"]["altitude"]) { p {style:"margin:0;font-size:13px;","{text}"} }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        crate::backend_contract::fixture(name)
    }

    #[test]
    fn inputs_show_value_source_and_age_and_say_not_available() {
        let status = fixture("live-prediction/status");
        // With the weather in detail, its rows are in the weather table only.
        let detailed = input_rows(&status["targets"]["inputs"]);
        assert!(detailed.iter().all(|r| r.name != "Surface wind"));
        assert!(detailed.iter().any(|r| r.name == "Target apogee"));
        // An older station (no detail): the rows and winds stay here.
        let mut legacy = status["targets"]["inputs"].clone();
        legacy.as_object_mut().unwrap().remove("weather_detail");
        let inputs = &legacy;
        let rows = input_rows(inputs);
        let wind = rows.iter().find(|r| r.name == "Surface wind").unwrap();
        assert!(wind.value.contains("4.0 m/s from 300°"), "{wind:?}");
        assert!(wind.source.starts_with("forecast"), "{wind:?}");
        assert_eq!(wind.age, "10 min old");
        let humidity = rows.iter().find(|r| r.name == "Humidity").unwrap();
        assert_eq!(humidity.source, "not available");
        assert_eq!(humidity.note, "dry air");
        assert_eq!(wind_rows(inputs).len(), 1);
        assert_eq!(wind_rows(&serde_json::json!({})).len(), 0);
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

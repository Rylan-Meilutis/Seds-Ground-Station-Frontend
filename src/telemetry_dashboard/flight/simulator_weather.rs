//! The Simulator page's input snapshot (GroundStation26 docs/live-prediction.md):
//! the weather a run flew, each surface value and winds-aloft layer with its
//! source and age (measured, estimated from the flight track, forecast,
//! manual, the model's assumption, or a disabled source), the collected
//! inputs (fill, tank, rocket mass dry and wet, motor and vehicle profile,
//! model version) and in flight the GPS and barometer altitudes. View-only:
//! an account the station lets edit the simulator settings also gets an
//! "Edit weather inputs" sheet (the same generic settings as Settings ›
//! Ground Station › Weather); nobody else sees an input.
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde_json::Value;

fn num(v: &Value, digits: usize, unit: &str) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(|x| format!("{x:.digits$}{unit}"))
        .unwrap_or_else(|| "—".into())
}

fn with(v: &Value, text: impl Fn(f64) -> String) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(text)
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

/// A source kind in words for the badge.
pub(in crate::telemetry_dashboard) fn kind_label(kind: &str) -> &'static str {
    match kind {
        "measured" => "measured",
        "estimated" => "estimated",
        "forecast" => "forecast",
        "manual" => "manual",
        "assumed" => "assumption",
        _ => "—",
    }
}

/// One surface value as shown.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct SurfaceRow {
    pub name: &'static str,
    pub value: String,
    pub kind: String,
    pub source: String,
    pub age: String,
    pub note: String,
}

/// The surface values of `weather_detail` (empty for an older station).
pub(in crate::telemetry_dashboard) fn surface_rows(
    detail: &Value,
    units: super::sim_runs::Units,
) -> Vec<SurfaceRow> {
    let s = &detail["surface"];
    if !s.is_object() {
        return Vec::new();
    }
    let row = |name: &'static str, key: &str, value: String| {
        let v = &s[key];
        SurfaceRow {
            name,
            value,
            kind: v["source"].as_str().unwrap_or("").to_string(),
            source: v["label"].as_str().unwrap_or("—").to_string(),
            age: age_text(v["age_s"].as_f64()),
            note: v["note"].as_str().unwrap_or("").to_string(),
        }
    };
    let pressure = s["surface_pressure_pa"]["value"]
        .as_f64()
        .map(|p| format!("{:.1} hPa", p / 100.0))
        .unwrap_or_else(|| "standard".into());
    vec![
        row(
            "Surface wind",
            "surface_wind",
            format!(
                "{} from {}",
                with(&s["surface_wind"]["value"], |v| units.wind_text(v)),
                num(&s["wind_from_deg"]["value"], 0, "°")
            ),
        ),
        row(
            "Gust",
            "gust",
            with(&s["gust"]["value"], |v| units.wind_text(v)),
        ),
        row(
            "Temperature",
            "surface_temp_c",
            with(&s["surface_temp_c"]["value"], |c| units.temp_text(c)),
        ),
        row(
            "Pressure",
            "surface_pressure_pa",
            format!(
                "{pressure} · pressure altitude {} · density altitude {}",
                with(&detail["pressure_altitude_m"], |m| units.alt_text(m)),
                with(&detail["density_altitude_m"], |m| units.alt_text(m))
            ),
        ),
        row(
            "Humidity",
            "relative_humidity_pct",
            num(&s["relative_humidity_pct"]["value"], 0, " %"),
        ),
    ]
}

/// The winds-aloft note without the "model assumption" it would repeat.
pub(in crate::telemetry_dashboard) fn aloft_note(detail: &Value) -> Option<String> {
    let n = detail["layers_note"].as_str()?.trim();
    let rest = n
        .strip_prefix("model assumption")
        .map(|r| r.trim_start_matches([':', ' ', '—', '-']))
        .unwrap_or(n);
    (!rest.is_empty()).then(|| rest.to_string())
}

/// One winds-aloft layer: height, speed, from, temperature, kind, source with age.
pub(in crate::telemetry_dashboard) fn layer_rows(
    detail: &Value,
    units: super::sim_runs::Units,
) -> Vec<[String; 6]> {
    detail["layers"]
        .as_array()
        .map(|ls| {
            ls.iter()
                .map(|l| {
                    let age = age_text(l["age_s"].as_f64());
                    [
                        with(&l["h_agl_m"], |m| units.alt_text(m)),
                        with(&l["speed_mps"], |v| units.wind_text(v)),
                        num(&l["from_deg"], 0, "°"),
                        with(&l["temp_c"], |c| units.temp_text(c)),
                        l["source"].as_str().unwrap_or("").to_string(),
                        if age.is_empty() {
                            l["label"].as_str().unwrap_or("—").to_string()
                        } else {
                            format!("{} · {age}", l["label"].as_str().unwrap_or("—"))
                        },
                    ]
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A source's state in words: disabled, what it supplied, or why not.
pub(in crate::telemetry_dashboard) fn source_state(s: &Value) -> String {
    if s["enabled"] == false {
        return "disabled".into();
    }
    let used: Vec<&str> = s["used_for"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut text = if !used.is_empty() {
        format!("used for {}", used.join(", ").replace('_', " "))
    } else if s["available"] == true {
        "available, not used (a source above it wins)".into()
    } else {
        "nothing available".into()
    };
    let age = age_text(s["age_s"].as_f64());
    if !age.is_empty() {
        text.push_str(&format!(" · {age}"));
    }
    if let Some(n) = s["note"].as_str() {
        text.push_str(&format!(" · {n}"));
    }
    text
}

#[component]
pub(in crate::telemetry_dashboard) fn WeatherSnapshot(
    theme: ThemeConfig,
    inputs: Value,
) -> Element {
    let detail = inputs["weather_detail"].clone();
    if !detail.is_object() {
        return rsx! {};
    }
    let units = super::sim_runs::Units::of_user();
    let surface = surface_rows(&detail, units);
    let layers = layer_rows(&detail, units);
    let sources: Vec<Value> = detail["sources"].as_array().cloned().unwrap_or_default();
    rsx! {
        div { "data-sim-weather": "", style: "display:grid;gap:6px;min-width:0;",
            ul { "data-sim-sources": "", style: "list-style:none;margin:0;padding:0;display:grid;gap:2px;font-size:13px;",
                for s in sources {
                    li { key: "{s[\"id\"].as_str().unwrap_or(\"\")}", "data-sim-source": "{s[\"id\"].as_str().unwrap_or(\"\")}",
                        "data-sim-source-enabled": if s["enabled"] == true { "true" } else { "false" },
                        strong { "{s[\"label\"].as_str().unwrap_or(\"\")}: " } "{source_state(&s)}" }
                }
            }
            p { style: "margin:0;font-size:13px;font-weight:700;", "Surface" }
            ul { class: "gs26-sim-input-list", "data-sim-surface-list": "",
                for r in surface {
                    {
                        let row = super::simulator_page::InputRow { name: r.name.to_string(), value: r.value.clone(), source: r.source.clone(), age: r.age.clone(), note: r.note.clone() };
                        let kind = kind_label(&r.kind);
                        rsx! { div { key: "{r.name}", style: "display:contents;", "data-sim-surface": "{r.name}", "data-sim-surface-kind": "{r.kind}",
                            {super::simulator_page::input_card(&row, Some(kind))} } }
                    }
                }
            }
            if layers.is_empty() {
                p { "data-sim-layers": "none", style: "margin:0;font-size:13px;",
                    "Winds aloft: " strong { "model assumption" }
                    if let Some(n) = aloft_note(&detail) { " — {n}" } }
            } else {
                div { style: "overflow-x:auto;max-width:100%;",
                    table { "data-sim-layers": "", class: "gs26-sim-num-table", style: "border-collapse:collapse;font-size:13px;width:100%;",
                        caption { style: "text-align:left;", "Winds aloft by height above ground" }
                        thead { tr {
                            th { style: "text-align:right;padding:2px 8px 2px 0;", "Height" }
                            th { style: "text-align:right;padding:2px 8px;", "Speed" }
                            th { style: "text-align:right;padding:2px 8px;", "From" }
                            th { style: "text-align:right;padding:2px 8px;", "Temp" }
                            th { style: "text-align:left;padding:2px 0;", "Source" }
                        } }
                        tbody {
                            for (i, l) in layers.into_iter().enumerate() {
                                tr { key: "{i}", "data-sim-layer-source": "{l[4]}",
                                    td { style: "text-align:right;padding:2px 8px 2px 0;", "{l[0]}" }
                                    td { style: "text-align:right;padding:2px 8px;", "{l[1]}" }
                                    td { style: "text-align:right;padding:2px 8px;", "{l[2]}" }
                                    td { style: "text-align:right;padding:2px 8px;", "{l[3]}" }
                                    td { style: "padding:2px 0;color:{theme.text_muted};",
                                        span { class: "gs-badge", style: "margin-right:4px;", "{kind_label(&l[4])}" } "{l[5]}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The collected inputs of a run, as label/value pairs.
pub(in crate::telemetry_dashboard) fn collected_rows(c: &Value) -> Vec<(&'static str, String)> {
    if !c.is_object() {
        return Vec::new();
    }
    let with_source = |value: String, source: &Value| match source.as_str() {
        Some(s) => format!("{value} ({s})"),
        None => value,
    };
    let mut rows = vec![
        (
            "Loaded fill",
            with_source(num(&c["fill_kg"], 2, " kg"), &c["fill_source"]),
        ),
        (
            "Tank pressure",
            match c["tank_pressure_age_s"].as_f64() {
                Some(a) => format!(
                    "{} · {}",
                    num(&c["tank_pressure_psi"], 0, " psi"),
                    age_text(Some(a))
                ),
                None => num(&c["tank_pressure_psi"], 0, " psi"),
            },
        ),
        (
            "Tank temperature",
            with_source(num(&c["tank_temp_c"], 1, " °C"), &c["tank_temp_source"]),
        ),
        ("Rocket mass (dry)", num(&c["dry_mass_kg"], 2, " kg")),
        ("Rocket mass (wet)", num(&c["wet_mass_kg"], 2, " kg")),
        (
            "Motor model",
            c["motor_model"].as_str().unwrap_or("—").to_string(),
        ),
    ];
    if let Some(v) = c["vehicle"].as_str() {
        rows.push(("Vehicle profile", v.to_string()));
    }
    rows.push((
        "Model",
        format!(
            "version {} · {}",
            c["model_version"]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into()),
            c["model_source"].as_str().unwrap_or("—")
        ),
    ));
    rows
}

#[component]
pub(in crate::telemetry_dashboard) fn CollectedInputs(collected: Value) -> Element {
    let rows = collected_rows(&collected);
    if rows.is_empty() {
        return rsx! {};
    }
    rsx! {
        dl { "data-sim-collected": "", style: "display:grid;grid-template-columns:minmax(0,max-content) minmax(0,1fr);gap:2px 12px;margin:0;font-size:13px;",
            for (name, value) in rows {
                dt { key: "{name}-t", style: "color:var(--gs-text-muted);", "{name}" }
                dd { "data-sim-collected-item": "{name}", style: "margin:0;", "{value}" }
            }
        }
    }
}

/// "Altitude: GPS X m / baro Y m" with the fusion's flags.
pub(in crate::telemetry_dashboard) fn altitude_text(a: &Value) -> Option<String> {
    if !a.is_object() {
        return None;
    }
    let mut text = format!(
        "Altitude: GPS {} / baro {}",
        num(&a["gps_msl_m"], 0, " m"),
        num(&a["baro_msl_m"], 0, " m")
    );
    if a["fused_msl_m"].is_number() {
        text.push_str(&format!(" (fused {} MSL)", num(&a["fused_msl_m"], 0, " m")));
    }
    if a["gps_altitude_dropout"] == true {
        text.push_str(" · GPS altitude dropout: barometer carrying");
    }
    if a["disagree"] == true {
        text.push_str(" · GPS and barometer disagree");
    }
    if let Some(r) = a["baro_rejected"].as_str() {
        text.push_str(&format!(" · barometer sample rejected: {r}"));
    }
    Some(text)
}

/// The weather settings sheet for accounts the station lets edit them.
#[component]
pub(in crate::telemetry_dashboard) fn EditWeatherButton(theme: ThemeConfig) -> Element {
    let mut open = use_signal(|| false);
    if !crate::auth::can_edit_simulator_settings() {
        return rsx! {};
    }
    rsx! {
        button { r#type: "button", class: "gs-btn", "data-sim-edit-weather": "", style: "justify-self:start;",
            onclick: move |_| open.set(true), "Edit weather inputs" }
        if open() {
            div { class: "gs26-info-backdrop", onclick: move |_| open.set(false),
                onkeydown: move |event| { if event.key() == Key::Escape { open.set(false); } },
                div { class: "gs26-info-dialog gs26-settings", role: "dialog", "aria-modal": "true", "aria-label": "Weather inputs",
                    "data-sim-weather-sheet": "", style: "width:min(100%,760px);max-height:calc(100dvh - 32px);overflow:auto;box-sizing:border-box;",
                    onclick: move |event| event.stop_propagation(),
                    style { {crate::telemetry_dashboard::settings::form_controls::SETTINGS_FORM_CSS} }
                    h2 { "Weather inputs" }
                    super::sim_weather_settings::WeatherSettings { theme: theme.clone() }
                    footer { button { r#type: "button", class: "gs-btn", onclick: move |_| open.set(false), "Close" } }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status() -> Value {
        crate::backend_contract::fixture("live-prediction/status")
    }

    #[test]
    fn every_surface_value_and_layer_has_its_source_and_age() {
        let s = status();
        let detail = &s["targets"]["inputs"]["weather_detail"];
        let rows = surface_rows(detail, super::super::sim_runs::Units { metric: true });
        assert_eq!(rows.len(), 5);
        let wind = rows.iter().find(|r| r.name == "Surface wind").unwrap();
        assert_eq!(wind.kind, "forecast");
        assert!(wind.value.contains("4.0 m/s from 300°"), "{wind:?}");
        assert_eq!(wind.age, "10 min old");
        let pressure = rows.iter().find(|r| r.name == "Pressure").unwrap();
        assert!(pressure.value.contains("density altitude"), "{pressure:?}");
        let layers = layer_rows(detail, super::super::sim_runs::Units { metric: true });
        assert_eq!(layers[0][4], "forecast");
        assert!(layers[0][5].contains("forecast (Open-Meteo)"));
        // The manual entry is older than the fetch: available, not used.
        let manual = detail["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "manual")
            .unwrap();
        assert!(
            source_state(manual).starts_with("available, not used"),
            "{}",
            source_state(manual)
        );
        let system = detail["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "system")
            .unwrap();
        assert!(
            source_state(system).contains("fill system barometer: not configured"),
            "{}",
            source_state(system)
        );
        assert!(
            surface_rows(&Value::Null, super::super::sim_runs::Units { metric: true }).is_empty()
        );
    }

    #[test]
    fn in_flight_the_estimated_layers_and_both_altitudes_show() {
        let s = status();
        let flight = &s["in_flight"];
        let text = altitude_text(&flight["altitude"]).unwrap();
        assert!(
            text.starts_with("Altitude: GPS 2403 m / baro 2397 m"),
            "{text}"
        );
        let layers = layer_rows(
            &flight["inputs"]["weather_detail"],
            super::super::sim_runs::Units { metric: true },
        );
        let est = layers
            .iter()
            .find(|l| l[4] == "estimated")
            .expect("a flight-track layer");
        assert!(est[5].starts_with("estimated from flight track"), "{est:?}");
        assert_eq!(
            flight["inputs"]["rocket_barometer"]["label"],
            "rocket barometer (gated)"
        );
        assert!(altitude_text(&Value::Null).is_none());
    }

    #[test]
    fn the_collected_inputs_name_mass_tank_motor_and_model() {
        let s = status();
        let rows = collected_rows(&s["estimate"]["collected"]);
        let get = |n: &str| rows.iter().find(|r| r.0 == n).map(|r| r.1.clone()).unwrap();
        assert!(get("Loaded fill").starts_with("8.20 kg"));
        assert!(get("Tank pressure").starts_with("720 psi"));
        assert!(get("Rocket mass (wet)").ends_with(" kg"));
        assert!(get("Model").starts_with("version 2"));
        assert_eq!(kind_label("assumed"), "assumption");
    }
}

//! The motor prediction (GroundStation26 docs/live-prediction.md, "Motor
//! prediction"): the live predictor's `motor_prediction` block, always
//! computed by the station. This draws it: the Simulator page's Motor
//! section, the Actions tab's compact pre-fire numbers, Mission Live's panel
//! and the predicted-against-measured table of the burn report and the flight
//! review. Every label, unit, curve, channel id and measured-source label
//! comes from the station; nothing here names a vehicle or a sensor. The run
//! kind only changes what is put first.
use super::flight_review_view::{ChartLine, ReviewChart};
use super::layout::ThemeConfig;
use super::sim_weather_settings::{PATH as SETTINGS_PATH, View as SettingsView};
use super::station_settings_request;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The run kind setting's id (served by the station in the simulator settings).
pub(in crate::telemetry_dashboard) const RUN_KIND_ID: &str = "run_kind";
/// Mission Live's motor panel, open or closed as the operator left it.
const MISSION_SECTION: &str = "mission.motor_prediction";

/// One predicted-against-measured row (GroundStation26 `ComparisonRow`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ComparisonRow {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub predicted: Option<f64>,
    pub measured: Option<f64>,
    pub error: Option<f64>,
    pub error_pct: Option<f64>,
}

/// A number for display with digits by its unit.
pub(crate) fn value_text(v: Option<f64>, unit: &str) -> String {
    let Some(x) = v.filter(|x| x.is_finite()) else {
        return "—".into();
    };
    let digits = match unit {
        "s" | "kg" | "kg/s" | "g" | "" => {
            if x.abs() < 10.0 {
                2
            } else {
                1
            }
        }
        _ if x.abs() < 10.0 => 2,
        _ => 0,
    };
    let n = crate::telemetry_dashboard::number_text::grouped(x, digits);
    if unit.is_empty() || unit == "%" {
        format!("{n}{unit}")
    } else {
        format!("{n} {unit}")
    }
}

fn opt(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// Impulse in kN·s.
fn kns(v: Option<f64>) -> String {
    v.map(|x| format!("{:.2} kN·s", x / 1000.0))
        .unwrap_or_else(|| "—".into())
}

fn signed_pct(v: Option<f64>) -> String {
    v.map(|x| format!("{x:+.1} %")).unwrap_or_default()
}

/// The Actions tab's compact motor numbers: required impulse and margin,
/// liquid and vapour burn (`summary`); None without a prediction.
pub(in crate::telemetry_dashboard) fn pre_fire_motor_text(status: &Value) -> Option<String> {
    let s = &status["motor_prediction"]["summary"];
    if !s.is_object() {
        return None;
    }
    let mut parts = Vec::new();
    match opt(&s["required_impulse_ns"]) {
        Some(req) => parts.push(format!(
            "Impulse needed {} (margin {})",
            kns(Some(req)),
            signed_pct(opt(&s["margin_pct"]))
        )),
        None => parts.push(format!("Impulse {}", kns(opt(&s["available_impulse_ns"])))),
    }
    if let (Some(l), Some(v)) = (opt(&s["liquid_burn_s"]), opt(&s["vapour_burn_s"])) {
        parts.push(format!("liquid {l:.1} s · vapour {v:.1} s"));
    }
    Some(parts.join(" · "))
}

/// What the block says to put first: `motor` (a test fire) or `flight`.
pub(in crate::telemetry_dashboard) fn motor_first(block: &Value) -> bool {
    block["run_kind"]["emphasis"] == "motor"
}

/// The measured-source label, when there is a measured burn.
pub(in crate::telemetry_dashboard) fn measured_label(block: &Value) -> Option<String> {
    let m = &block["measured"];
    (m["measured_thrust_source"].as_str().unwrap_or("none") != "none")
        .then(|| m["label"].as_str().unwrap_or("").to_string())
        .filter(|l| !l.is_empty())
}

/// The predicted curve with `id`, as chart points.
fn curve_points(p: &Value, id: &str) -> Option<(String, String, Vec<[f64; 2]>)> {
    let c = p["curves"].as_array()?.iter().find(|c| c["id"] == id)?;
    let pts: Vec<[f64; 2]> = serde_json::from_value(c["points"].clone()).ok()?;
    Some((
        c["label"].as_str().unwrap_or(id).to_string(),
        c["unit"].as_str().unwrap_or("").to_string(),
        pts,
    ))
}

/// The markers to draw (t, label), shifted by `dt`.
fn markers(p: &Value, dt: f64) -> Vec<(f64, String)> {
    p["markers"]
        .as_array()
        .map(|m| {
            m.iter()
                .filter_map(|x| Some((x["t_s"].as_f64()? + dt, x["label"].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// The charts of the predicted curves: (title, unit, lines). Thrust gets the
/// active measured curve on the same time base; curves sharing a unit and a
/// kind share a chart.
pub(in crate::telemetry_dashboard) fn curve_charts(
    block: &Value,
    colors: [&str; 3],
) -> Vec<(String, String, Vec<ChartLine>)> {
    let p = &block["prediction"];
    let ign = opt(&p["phases"]["ignition_s"]).unwrap_or(0.0);
    let line = |label: String, points: Vec<[f64; 2]>, color: &str, dashed: bool| ChartLine {
        label,
        points,
        color: color.to_string(),
        dashed,
    };
    let groups: [(&str, &[&str]); 5] = [
        ("Thrust", &["thrust"]),
        ("Pressures", &["chamber_pressure", "tank_pressure"]),
        ("Mass flow", &["ox_mass_flow", "fuel_mass_flow"]),
        ("O/F ratio", &["of_ratio"]),
        ("Oxidiser remaining", &["ox_remaining"]),
    ];
    let mut out = Vec::new();
    for (title, ids) in groups {
        let mut lines = Vec::new();
        let mut unit = String::new();
        for (i, id) in ids.iter().enumerate() {
            if let Some((label, u, pts)) = curve_points(p, id) {
                unit = u;
                lines.push(line(
                    format!("predicted {label}"),
                    pts,
                    colors[i % 2],
                    false,
                ));
            }
        }
        if *ids == ["thrust"] {
            let m = &block["measured"];
            let active = m["measured_thrust_source"].as_str().unwrap_or("none");
            if let Some(burn) = m.get(active).filter(|b| b.is_object())
                && let Ok(pts) = serde_json::from_value::<Vec<[f64; 2]>>(burn["curve"].clone())
                && !pts.is_empty()
            {
                let shifted = pts.iter().map(|q| [q[0] + ign, q[1]]).collect();
                lines.push(line(
                    m["label"].as_str().unwrap_or("measured").to_string(),
                    shifted,
                    colors[2],
                    true,
                ));
            }
        }
        if !lines.is_empty() {
            out.push((title.to_string(), unit, lines));
        }
    }
    out
}

/// The impulse bar's geometry: (required %, available %, margin text) of the
/// larger of the two plus 15 %.
pub(in crate::telemetry_dashboard) fn impulse_bar(imp: &Value) -> Option<(f64, f64, String)> {
    let avail = opt(&imp["available_ns"])?;
    let req = opt(&imp["required_ns"]);
    let top = avail.max(req.unwrap_or(0.0)) * 1.15;
    if !(top > 0.0) {
        return None;
    }
    let margin = match (req, opt(&imp["margin_ns"])) {
        (Some(_), Some(m)) => format!(
            "margin {:+.2} kN·s ({})",
            m / 1000.0,
            signed_pct(opt(&imp["margin_pct"]))
        ),
        _ => match imp["required_status"].as_str().unwrap_or("") {
            "unreachable_high" => "the target is out of reach on this motor's shape".into(),
            "unreachable_low" => "the target is below this motor's lowest reach".into(),
            "no_target" => "no target apogee set".into(),
            _ => String::new(),
        },
    };
    Some((
        req.map(|r| 100.0 * r / top).unwrap_or(0.0),
        100.0 * avail / top,
        margin,
    ))
}

fn scalar_rows(list: &Value) -> Vec<(String, String, String)> {
    list.as_array()
        .map(|a| {
            a.iter()
                .map(|s| {
                    let unit = s["unit"].as_str().unwrap_or("");
                    let text = s["text"]
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| value_text(opt(&s["value"]), unit));
                    (
                        s["id"].as_str().unwrap_or("").to_string(),
                        s["label"].as_str().unwrap_or("").to_string(),
                        text,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn figure(label: &str, value: String, test: &str) -> Element {
    rsx! { div {class:"gs26-sim-figure","data-motor-figure":"{test}",style:"display:grid;gap:2px;min-width:0;", span {style:"font-size:12px;color:var(--gs-text-muted);","{label}"} strong {"{value}"}} }
}

/// Only format the comparison fields supplied by the station.
pub(super) fn comparison_readings(r: &ComparisonRow) -> Vec<(String, String)> {
    let mut readings: Vec<_> = [
        ("Predicted", r.predicted),
        ("Measured", r.measured),
        ("Error", r.error),
    ]
    .into_iter()
    .filter_map(|(label, value)| {
        value
            .filter(|v| v.is_finite())
            .map(|value| (label.to_owned(), value_text(Some(value), &r.unit)))
    })
    .collect();
    if let Some(pct) = r.error_pct.filter(|v| v.is_finite()) {
        readings.push(("Percentage error".into(), signed_pct(Some(pct))));
    }
    readings
}

/// Predicted against measured, with the error (burn report, flight review,
/// Simulator, Mission Live).
#[component]
pub(crate) fn ComparisonTable(
    rows: Vec<ComparisonRow>,
    label: String,
    theme: ThemeConfig,
) -> Element {
    use crate::telemetry_dashboard::{list_keys, review_details};

    let rows: Vec<_> = rows
        .into_iter()
        .filter_map(|r| {
            let readings = comparison_readings(&r);
            (!readings.is_empty()).then_some((r, readings))
        })
        .collect();
    if rows.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { "data-motor-comparison": "", style: "display:grid;gap:0.5rem;min-width:0;color:{theme.text_primary};",
            if !label.trim().is_empty() {
                p { "data-measured-label": "", style: "margin:0;font-weight:700;max-width:80ch;", "{label}" }
            }
            for (row_key, (r, readings)) in list_keys::keyed(rows, |(r, _)| r.id.clone()) {
                div { key: "{row_key}", "data-comparison-row": "{r.id}",
                    {review_details::section(&r.label, readings, Vec::new())}
                }
            }
        }
    }
}

fn comparison_rows(block: &Value) -> Vec<ComparisonRow> {
    serde_json::from_value(block["measured"]["comparison"].clone()).unwrap_or_default()
}

/// The run kind select (the station's `run_kind` simulator setting): editable
/// with `simulator_settings`, disabled with the reason otherwise.
#[component]
fn RunKindControl() -> Element {
    let factory = station_settings_request::use_factory();
    let mut view = use_signal(|| None::<SettingsView>);
    let mut message = use_signal(|| None::<String>);
    let mut reload = use_signal(|| 0_u64);
    use_effect(move || {
        let _ = reload();
        spawn(async move {
            if let Ok(v) = factory.get::<SettingsView>(SETTINGS_PATH).await {
                view.set(Some(v));
            }
        });
    });
    let current = view.read().clone();
    let Some(loaded) = current else {
        return rsx! {};
    };
    let Some(setting) = loaded
        .settings
        .iter()
        .find(|s| s.id == RUN_KIND_ID)
        .cloned()
    else {
        return rsx! {};
    };
    let value = setting.value.as_str().unwrap_or("auto").to_string();
    let options = super::sim_weather_settings::select_options(&setting);
    let revision = loaded.revision;
    let disabled_reason = (!setting.editable)
        .then(|| "Changing it needs the Edit simulator settings permission.".to_string());
    rsx! {
        div {"data-run-kind-control":"",style:"display:grid;gap:2px;min-width:0;",
            crate::telemetry_dashboard::settings::form_controls::SettingSelect {
                label: setting.label.clone(),
                test_id: RUN_KIND_ID.to_string(),
                value: value.clone(),
                options,
                disabled: !setting.editable,
                onchange: move |next: String| {
                    let owner = factory.capture();
                    spawn(async move {
                        let body = json!({"expected_revision": revision, "values": {RUN_KIND_ID: next}});
                        match station_settings_request::put_captured::<_, SettingsView>(SETTINGS_PATH, &body, owner).await {
                            Ok(v) => { message.set(None); view.set(Some(v)); }
                            Err(e) => { message.set(Some(format!("Not saved: {}", super::igt::refusal(&e)))); reload += 1; }
                        }
                    });
                },
            }
            if let Some(why) = disabled_reason { small {"data-run-kind-disabled":"",style:"color:var(--gs-text-muted);","{why}"} }
            if let Some(m) = message() { small {role:"status",class:"gs-notice gs-notice--warn","{m}"} }
        }
    }
}

/// The Simulator page's Motor section.
#[component]
pub(in crate::telemetry_dashboard) fn MotorSection(theme: ThemeConfig, block: Value) -> Element {
    let rk = &block["run_kind"];
    let test_fire = rk["effective"] == "test_fire";
    let p = &block["prediction"];
    if block["available"] != true || !p.is_object() {
        let why = block["reason"]
            .as_str()
            .unwrap_or("The station has not computed it yet.");
        return rsx! {
            section {class:"gs-card","data-motor-section":"",style:"display:grid;gap:6px;min-width:0;",
                h3 {style:"margin:0;","Motor"}
                p {style:"margin:0;","No motor prediction: {why}"}
                RunKindControl {}
            }
        };
    }
    let colors = [
        theme.info_accent.as_str(),
        theme.success_text.as_str(),
        theme.warning_text.as_str(),
    ];
    let charts = curve_charts(&block, colors);
    let marks = markers(p, 0.0);
    let ph = &p["phases"];
    let imp = &p["impulse"];
    let bar = impulse_bar(imp);
    let motor_rows = scalar_rows(&p["motor"]);
    let flight_rows = scalar_rows(&p["flight"]);
    let heading = rk["flight_heading"]
        .as_str()
        .unwrap_or("Flight")
        .to_string();
    let sens = p["sensitivities"].as_array().cloned().unwrap_or_default();
    let rows = comparison_rows(&block);
    let label = measured_label(&block).unwrap_or_default();
    let notes: Vec<String> = p["unavailable"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(p["warnings"].as_array().into_iter().flatten())
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    let basis = &p["basis"];
    let flight_table = rsx! {
        div {"data-motor-flight":"",style:"display:grid;gap:4px;min-width:0;",
            h4 {style:"margin:0;","{heading}"}
            table {style:"border-collapse:collapse;font-size:13px;",
                tbody {for (id, l, v) in flight_rows {tr {key:"{id}","data-motor-scalar":"{id}", td {style:"padding:2px 12px 2px 0;","{l}"} td {style:"padding:2px 0;text-align:right;","{v}"}}}}
            }
        }
    };
    rsx! {
        section {class:"gs-card","data-motor-section":"","data-run-kind":"{rk[\"effective\"].as_str().unwrap_or(\"\")}",style:"display:grid;gap:8px;min-width:0;",
            div {style:"display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                h3 {style:"margin:0;flex:1;","Motor"}
                span {class:"gs-badge","data-run-kind-badge":"", if test_fire {"Test fire"} else {"Flight"}}
                span {style:"font-size:12px;color:var(--gs-text-muted);","{rk[\"reason\"].as_str().unwrap_or(\"\")}"}
            }
            RunKindControl {}
            p {style:"margin:0;font-size:12px;color:var(--gs-text-muted);",
                "For {value_text(opt(&basis[\"fill_kg\"]), \"kg\")} ({basis[\"fill_source\"].as_str().unwrap_or(\"\")}) at {value_text(opt(&basis[\"supercharge_psi\"]), \"psi\")}, N₂O {value_text(opt(&basis[\"tank_temp_c\"]), \"°C\")}"
                if p["frozen"] == true {" · held as it was at ignition"}
            }
            if !label.is_empty() {
                p {"data-measured-source":"{block[\"measured\"][\"measured_thrust_source\"].as_str().unwrap_or(\"\")}",class:"gs-notice gs-notice--info",style:"margin:0;font-weight:700;","{label}"}
            }
            if !test_fire { {flight_table.clone()} }
            div {class:"gs26-sim-figures",
                {figure("Impulse needed for the target", kns(opt(&imp["required_ns"])), "required-impulse")}
                {figure("Impulse of this fill", kns(opt(&imp["available_ns"])), "available-impulse")}
                {figure("Liquid burn", value_text(opt(&ph["liquid_burn_s"]), "s"), "liquid-burn")}
                {figure("Vapour burn", value_text(opt(&ph["vapour_burn_s"]), "s"), "vapour-burn")}
                {figure("Fill for the needed impulse", value_text(opt(&imp["fill_for_required_kg"]), "kg"), "fill-for-required")}
            }
            if let Some((req, avail, margin)) = bar {
                div {"data-impulse-bar":"",role:"img","aria-label":"Impulse: needed {kns(opt(&imp[\"required_ns\"]))}, this fill {kns(opt(&imp[\"available_ns\"]))}, {margin}",style:"display:grid;gap:2px;",
                    div {style:"position:relative;height:18px;border:1px solid {theme.border};border-radius:6px;overflow:hidden;background:{theme.panel_background_alt};",
                        div {style:"position:absolute;left:0;top:0;bottom:0;width:{avail:.1}%;background:{theme.info_accent};opacity:.55;"}
                        if req > 0.0 { div {"data-impulse-required":"",style:"position:absolute;top:0;bottom:0;left:{req:.1}%;width:2px;background:{theme.text_primary};"} }
                    }
                    small {"this fill (bar) against the impulse needed (line): {margin}"}
                }
            }
            for (i, (title, unit, lines)) in charts.into_iter().enumerate() {
                ReviewChart {key:"{i}",title,unit,x_label:"s from the motor's start".to_string(),lines,markers:marks.clone(),theme:theme.clone()}
            }
            ComparisonTable {rows,label:String::new(),theme:theme.clone()}
            div {"data-motor-scalars":"",style:"display:grid;gap:4px;min-width:0;",
                h4 {style:"margin:0;","Motor numbers"}
                table {style:"border-collapse:collapse;font-size:13px;",
                    tbody {for (id, l, v) in motor_rows {tr {key:"{id}","data-motor-scalar":"{id}", td {style:"padding:2px 12px 2px 0;","{l}"} td {style:"padding:2px 0;text-align:right;","{v}"}}}}
                }
            }
            if test_fire { {flight_table} }
            if !sens.is_empty() {
                div {"data-motor-sensitivities":"",style:"display:grid;gap:4px;min-width:0;",
                    h4 {style:"margin:0;","Sensitivities"}
                    table {style:"border-collapse:collapse;font-size:13px;",
                        thead {tr {th {style:"text-align:left;padding:2px 12px 2px 0;",""} th {style:"text-align:right;padding:2px 12px;","Apogee"} th {style:"text-align:right;padding:2px 0;","Impulse"}}}
                        tbody {for s in sens.iter() {
                            tr {key:"{s[\"id\"].as_str().unwrap_or(\"\")}","data-sensitivity":"{s[\"id\"].as_str().unwrap_or(\"\")}",
                                td {style:"padding:2px 12px 2px 0;","{s[\"label\"].as_str().unwrap_or(\"\")} ({s[\"per\"].as_str().unwrap_or(\"\")})"}
                                td {style:"text-align:right;padding:2px 12px;","{value_text(opt(&s[\"apogee_m\"]), \"m\")}"}
                                td {style:"text-align:right;padding:2px 0;","{value_text(opt(&s[\"impulse_ns\"]), \"N·s\")}"}
                            }
                        }}
                    }
                }
            }
            if !notes.is_empty() {
                ul {"data-motor-notes":"",style:"margin:0;font-size:12px;color:var(--gs-text-muted);",for (i, n) in notes.iter().enumerate() {li {key:"{i}","{n}"}}}
            }
        }
    }
}

/// The test-fire overlays: predicted against the live channels, the
/// transition marked (Mission Live).
fn overlay_charts(
    block: &Value,
    theme: &ThemeConfig,
) -> Vec<(String, String, Vec<ChartLine>, Vec<(f64, String)>)> {
    block["overlays"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|o| {
                    let pts = |k: &str| {
                        serde_json::from_value::<Vec<[f64; 2]>>(o[k].clone()).unwrap_or_default()
                    };
                    let mut lines = vec![ChartLine {
                        label: "predicted".into(),
                        points: pts("predicted"),
                        color: theme.warning_text.clone(),
                        dashed: true,
                    }];
                    let measured = pts("measured");
                    if !measured.is_empty() {
                        let ch = &o["channel"];
                        // The station names the board the live series came from.
                        let label = o["measured_label"]
                            .as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                format!(
                                    "live {} {}",
                                    ch["sender_id"].as_str().unwrap_or(""),
                                    ch["data_type"].as_str().unwrap_or("")
                                )
                            });
                        lines.push(ChartLine {
                            label,
                            points: measured,
                            color: theme.info_accent.clone(),
                            dashed: false,
                        });
                    }
                    let marks = opt(&o["transition_s"])
                        .map(|t| vec![(t, "liquid → vapour (predicted)".to_string())])
                        .unwrap_or_default();
                    (
                        o["label"].as_str().unwrap_or("").to_string(),
                        o["unit"].as_str().unwrap_or("").to_string(),
                        lines,
                        marks,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Mission Live's motor panel: a test fire shows the predicted curves over
/// the live channels with the transition and predicted against measured; a
/// flight shows the burn and impulse numbers. Drawn only while open.
#[component]
pub(in crate::telemetry_dashboard) fn MissionMotorPanel(theme: ThemeConfig) -> Element {
    let status = super::simulator_page::STATUS.read().clone();
    let block = status
        .as_ref()
        .map(|s| s["motor_prediction"].clone())
        .unwrap_or(Value::Null);
    let test_fire = block["run_kind"]["effective"] == "test_fire";
    // The operator's last choice wins; first time: open in a test fire.
    let is_open =
        crate::telemetry_dashboard::remembered_details::is_open(MISSION_SECTION, test_fire);
    let p = &block["prediction"];
    let summary = &block["summary"];
    rsx! {
        super::simulator_page::LivePredictionRuntime {}
        if block["available"] == true {
            section {class:"gs-card","data-mission-motor":"","data-run-kind":"{block[\"run_kind\"][\"effective\"].as_str().unwrap_or(\"\")}",style:"display:grid;gap:6px;margin:8px;min-width:0;flex:none;max-height:50vh;overflow:auto;box-sizing:border-box;color:{theme.text_primary};",
                button {r#type:"button",class:"gs-btn gs-btn--ghost","data-mission-motor-toggle":"","aria-expanded":"{is_open}",style:"justify-self:start;",
                    onclick: move |_| {
                        crate::telemetry_dashboard::remembered_details::save(MISSION_SECTION, !is_open);
                    },
                    if test_fire {"Test fire: predicted against live"} else {"Motor: burn and impulse"}
                }
                if is_open {
                    if let Some(label) = measured_label(&block) {
                        p {"data-measured-label":"",style:"margin:0;font-weight:700;","{label}"}
                    }
                    div {class:"gs26-sim-figures",style:"display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,140px),1fr));gap:8px;",
                        {figure("Impulse needed", kns(opt(&summary["required_impulse_ns"])), "required-impulse")}
                        {figure("Margin", signed_pct(opt(&summary["margin_pct"])), "margin")}
                        {figure("Liquid burn", value_text(opt(&summary["liquid_burn_s"]), "s"), "liquid-burn")}
                        {figure("Vapour burn", value_text(opt(&summary["vapour_burn_s"]), "s"), "vapour-burn")}
                        if !test_fire {
                            {figure("Predicted apogee", value_text(p["flight"].as_array().and_then(|f| f.iter().find(|s| s["id"] == "apogee_m")).and_then(|s| opt(&s["value"])), "m"), "apogee")}
                        }
                    }
                    if test_fire {
                        for (i, (title, unit, lines, marks)) in overlay_charts(&block, &theme).into_iter().enumerate() {
                            ReviewChart {key:"{i}",title,unit,x_label:"s from ignition".to_string(),lines,markers:marks,theme:theme.clone()}
                        }
                    }
                    ComparisonTable {rows:comparison_rows(&block),label:String::new(),theme:theme.clone()}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block() -> Value {
        crate::backend_contract::fixture("live-prediction/status")["motor_prediction"].clone()
    }

    #[test]
    fn the_pre_fire_numbers_come_from_the_summary() {
        let mut status = json!({"motor_prediction": block()});
        let text = pre_fire_motor_text(&status).unwrap();
        assert!(text.starts_with("Impulse needed "), "{text}");
        assert!(
            text.contains("margin ") && text.contains("liquid ") && text.contains("vapour "),
            "{text}"
        );
        status["motor_prediction"]["summary"]["required_impulse_ns"] = Value::Null;
        assert!(
            pre_fire_motor_text(&status)
                .unwrap()
                .starts_with("Impulse ")
        );
        assert_eq!(pre_fire_motor_text(&json!({})), None);
    }

    #[test]
    fn the_curves_charts_and_markers_come_from_the_station() {
        let b = block();
        let charts = curve_charts(&b, ["a", "b", "c"]);
        let titles: Vec<&str> = charts.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Thrust",
                "Pressures",
                "Mass flow",
                "O/F ratio",
                "Oxidiser remaining"
            ]
        );
        // The measured thrust joins the predicted one, labelled by the station.
        let thrust = &charts[0].2;
        assert_eq!(thrust.len(), 2);
        assert_eq!(thrust[1].label, b["measured"]["label"].as_str().unwrap());
        assert!(
            markers(&b["prediction"], 0.0)
                .iter()
                .any(|m| m.1.contains("vapour"))
        );
        assert!(
            motor_first(&b),
            "the fixture's thrust cell is live: a test fire"
        );
        let (req, avail, margin) = impulse_bar(&b["prediction"]["impulse"]).unwrap();
        assert!(req > 0.0 && avail > 0.0 && avail <= 100.0);
        assert!(margin.starts_with("margin "), "{margin}");
    }

    #[test]
    fn sparse_comparisons_keep_supplied_units_and_skip_absent_readings() {
        let mut dom = VirtualDom::new(|| {
            let rows = vec![
                ComparisonRow {
                    id: "sample".into(),
                    label: "Saved duration".into(),
                    unit: "s".into(),
                    measured: Some(0.0),
                    ..Default::default()
                },
                ComparisonRow {
                    id: "sample".into(),
                    label: "Saved difference".into(),
                    error_pct: Some(-1.5),
                    ..Default::default()
                },
                ComparisonRow {
                    id: "empty".into(),
                    label: "Missing sample".into(),
                    ..Default::default()
                },
            ];
            rsx! { ComparisonTable { rows, label: "Stored comparison".to_string(), theme: ThemeConfig::default() } }
        });
        dom.rebuild_in_place();
        let page = dioxus::ssr::render(&dom);
        assert_eq!(page.matches("data-comparison-row=\"sample\"").count(), 2);
        assert_eq!(page.matches("data-review-details=").count(), 2);
        for value in [
            "Stored comparison",
            "Saved duration",
            "Measured",
            "0.00 s",
            "Saved difference",
            "Percentage error",
            "-1.5 %",
        ] {
            assert!(page.contains(value), "missing {value} in {page}");
        }
        for absent in ["Missing sample", "Predicted", "—", "<table"] {
            assert!(!page.contains(absent), "{absent} in {page}");
        }
    }

    #[test]
    fn comparison_rows_decode_and_format() {
        let rows = comparison_rows(&block());
        assert!(
            rows.iter()
                .any(|r| r.id == "total_impulse_ns" && r.measured.is_some())
        );
        assert_eq!(value_text(Some(4.567), "s"), "4.57 s");
        assert_eq!(value_text(Some(9192.4), "N·s"), "9,192 N·s");
        assert_eq!(value_text(None, "s"), "—");
        assert_eq!(
            measured_label(&block()).unwrap(),
            "Measured: 1000 kg thrust cell (HTFP)"
        );
    }
}

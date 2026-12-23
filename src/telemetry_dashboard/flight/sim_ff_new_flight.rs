//! FlightForge's New flight for a sim run, from the station
//! (GroundStation26 docs/flightforge-worker.md, "New flight"). The station
//! describes the form (`GET /api/flightforge/flight_form?run_id=`): every
//! card, field, unit, limit and value with its source, and the reason for
//! each choice that is off. This page draws what it is sent and sends back
//! only what the person changed; it knows no airframe or motor value.
use super::sim_pages::{owner, refused, use_station_json};
use super::sim_runs as sr;
use dioxus::prelude::*;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub(crate) const FORM_PATH: &str = "/api/flightforge/flight_form";

/// The run whose New flight is open.
pub(crate) static NEW_FF_FLIGHT: GlobalSignal<Option<String>> = Signal::global(|| None);

/// What the person chose and typed (text as typed; blank: the form's value).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Choices {
    pub thrust_from: Option<String>,
    pub goal: Option<String>,
    pub solve_for: Option<String>,
    pub refined_vehicle: Option<String>,
    pub weather: Option<String>,
    pub nozzle_flow: Option<String>,
    pub name: String,
    pub edit_vehicle: bool,
    /// Typed text by "<group>.<field>" (`target`, `vehicle`, `rail`, `typed`).
    pub typed: BTreeMap<String, String>,
}

/// A group's typed numbers, or the first that is not a number (its field id).
fn numbers(c: &Choices, group: &str) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for (k, text) in &c.typed {
        let Some(id) = k.strip_prefix(group).and_then(|r| r.strip_prefix('.')) else {
            continue;
        };
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        let x: f64 = t.parse().map_err(|_| id.to_owned())?;
        if !x.is_finite() {
            return Err(id.to_owned());
        }
        out.insert(id.to_owned(), json!(x));
    }
    Ok(out)
}

/// The request body: the run, the choices made and the typed numbers only
/// (the station fills the rest from the form's values). Err names the field
/// whose text is not a number.
pub(crate) fn request(run_id: &str, c: &Choices) -> Result<Value, String> {
    let mut body = json!({"run_id": run_id});
    for (k, v) in [
        ("thrust_from", &c.thrust_from),
        ("goal", &c.goal),
        ("refined_vehicle", &c.refined_vehicle),
        ("weather", &c.weather),
        ("nozzle_flow", &c.nozzle_flow),
    ] {
        if let Some(v) = v {
            body[k] = json!(v);
        }
    }
    if !c.name.trim().is_empty() {
        body["name"] = json!(c.name.trim());
    }
    if c.goal.as_deref() == Some("target") {
        let t = numbers(c, "target")?;
        for (k, v) in t {
            body[k] = v;
        }
        if let Some(s) = &c.solve_for {
            body["solve_for"] = json!(s);
        }
    }
    if c.edit_vehicle {
        body["vehicle"] = Value::Object(numbers(c, "vehicle")?);
    }
    body["rail"] = Value::Object(numbers(c, "rail")?);
    body["typed"] = Value::Object(numbers(c, "typed")?);
    Ok(body)
}

/// The chosen id of a choice group: the person's, else the form's default.
pub(crate) fn chosen(group: &Value, picked: &Option<String>) -> String {
    picked
        .clone()
        .or_else(|| group["default"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// A choice group without the choices the worker cannot do (hidden, not
/// shown disabled): the Goal's "Reach a target apogee" on an older worker.
pub(crate) fn offered(group: &Value) -> Value {
    let mut g = group.clone();
    if let Some(list) = g["choices"].as_array_mut() {
        list.retain(|c| c["available"] != false);
    }
    g
}

/// The main button's words, as FlightForge's: Fly, or what a target finds.
pub(crate) fn primary_label(goal: &str, solve_for: &str) -> &'static str {
    match (goal, solve_for) {
        ("target", "nitrogen") => "Find the nitrogen",
        ("target", "both") => "Find fill and nitrogen",
        ("target", _) => "Find the fill",
        _ => "Fly",
    }
}

/// "12.0 °C" with the field's own unit (blank unit: the number alone).
pub(crate) fn value_text(field: &Value) -> Option<String> {
    let v = sr::f(&field["value"])?;
    let unit = field["unit"].as_str().unwrap_or("");
    let n = if v.abs() >= 100.0 {
        crate::telemetry_dashboard::number_text::grouped(v, 0)
    } else {
        format!("{v:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    Some(if unit.is_empty() {
        n
    } else {
        format!("{n} {unit}")
    })
}

/// A choice group of up to three as buttons (UI-STYLE: more than three is a
/// select); an off choice is disabled and its reason is shown.
#[component]
fn ChoiceRow(
    group: Value,
    id: String,
    picked: Option<String>,
    on_pick: EventHandler<String>,
) -> Element {
    let label = group["label"].as_str().unwrap_or("").to_owned();
    let now = chosen(&group, &picked);
    let choices = group["choices"].as_array().cloned().unwrap_or_default();
    let reasons: Vec<String> = choices
        .iter()
        .filter(|c| c["available"] == false)
        .filter_map(|c| {
            Some(format!(
                "{}: {}",
                c["label"].as_str()?,
                c["reason"].as_str().unwrap_or("not offered")
            ))
        })
        .collect();
    if choices.len() > 3 {
        return rsx! {
            label { style: "display:grid;gap:2px;min-width:0;",
                span { "{label}" }
                select { "data-ff-choice": "{id}", value: "{now}", onchange: move |e| on_pick.call(e.value()),
                    for c in choices {
                        option { value: c["id"].as_str().unwrap_or(""), disabled: c["available"] == false, selected: c["id"] == now.as_str(),
                            {c["label"].as_str().unwrap_or("").to_owned()} }
                    }
                }
                for r in reasons { span { class: "gs-disabled-reason", style: "font-size:var(--gs-text-sm);", "{r}" } }
            }
        };
    }
    rsx! {
        div { style: "display:grid;gap:2px;min-width:0;",
            span { "{label}" }
            div { class: "gs-btn-row", role: "group", "aria-label": "{label}", "data-ff-choice": "{id}", style: "display:flex;justify-content:flex-start;flex-wrap:wrap;",
                for c in choices {
                    {
                        let cid = c["id"].as_str().unwrap_or("").to_owned();
                        let on = cid == now;
                        let off = c["available"] == false;
                        rsx! {
                            button { r#type: "button", class: if on { "gs-btn gs-btn--primary" } else { "gs-btn" }, style: "width:auto;",
                                "aria-pressed": if on { "true" } else { "false" }, disabled: off, "data-ff-option": "{cid}",
                                onclick: move |_| on_pick.call(cid.clone()),
                                {c["label"].as_str().unwrap_or("").to_owned()} }
                        }
                    }
                }
            }
            for r in reasons { span { class: "gs-disabled-reason", style: "font-size:var(--gs-text-sm);", "{r}" } }
        }
    }
}

/// Number fields as the station sends them; blank keeps the shown value.
#[component]
fn Fields(fields: Value, group: String, choices: Signal<Choices>, editable: bool) -> Element {
    let list = fields.as_array().cloned().unwrap_or_default();
    rsx! {
        div { class: "gs26-ff-fields", style: "display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,13ch),1fr));gap:var(--gs-space-2);min-width:0;",
            for f in list {
                {
                    let id = f["id"].as_str().unwrap_or("").to_owned();
                    let key = format!("{group}.{id}");
                    let unit = f["unit"].as_str().unwrap_or("").to_owned();
                    let label = if unit.is_empty() { f["label"].as_str().unwrap_or("").to_owned() } else { format!("{} ({unit})", f["label"].as_str().unwrap_or("")) };
                    let shown = value_text(&f).unwrap_or_else(|| "FlightForge's own".into());
                    let source = f["source"].as_str().map(str::to_owned);
                    let typed = choices.read().typed.get(&key).cloned().unwrap_or_default();
                    let (lo, hi) = (sr::f(&f["min"]), sr::f(&f["max"]));
                    rsx! {
                        label { style: "display:grid;gap:2px;min-width:0;",
                            span { style: "overflow-wrap:anywhere;", "{label}" }
                            if editable {
                                input { r#type: "number", inputmode: "decimal", step: "any", "data-ff-field": "{key}",
                                    min: lo.map(|v| v.to_string()), max: hi.map(|v| v.to_string()),
                                    placeholder: "{shown}", value: "{typed}", style: "width:100%;min-width:0;box-sizing:border-box;",
                                    oninput: move |e| { choices.write().typed.insert(key.clone(), e.value()); } }
                            } else {
                                strong { style: "font-variant-numeric:tabular-nums;overflow-wrap:anywhere;", "{shown}" }
                            }
                            if let Some(s) = source { span { style: "font-size:var(--gs-text-sm);color:var(--gs-text-muted);overflow-wrap:anywhere;", "{s}" } }
                        }
                    }
                }
            }
        }
    }
}

/// FlightForge's New flight for `run_id`, under the Flight grid.
#[component]
pub(crate) fn NewFlightForm(run_id: String) -> Element {
    let path = format!(
        "{FORM_PATH}?run_id={}",
        super::sim_compare_view::id_text(&run_id)
    );
    let doc = use_station_json(move || Some(path.clone()), |r| r.refined);
    let mut choices = use_signal(Choices::default);
    let mut message = use_signal(|| None::<(bool, String)>);
    let mut busy = use_signal(|| false);
    let close = move |_| *NEW_FF_FLIGHT.write() = None;
    let form = match doc.read().as_ref().and_then(|d| d.as_ref()) {
        None => {
            return rsx! { section { class: "gs-card", "data-ff-new-flight": "{run_id}", p { role: "status", class: "gs-lead", "Reading FlightForge's New flight…" } } };
        }
        Some(Err(e)) => {
            return rsx! { section { class: "gs-card", "data-ff-new-flight": "{run_id}",
            p { class: "gs-notice gs-notice--warn", "{refused(e)}" }
            button { r#type: "button", class: "gs-btn gs-btn--ghost", onclick: close, "Close" } } };
        }
        Some(Ok(f)) => f.clone(),
    };
    let c = choices.read().clone();
    let goal = chosen(&form["goal"], &c.goal);
    let solve_for = chosen(&form["target"]["solve_for"], &c.solve_for);
    let thrust = chosen(&form["thrust_from"], &c.thrust_from);
    let weather_id = chosen(&form["launch"]["weather"], &c.weather);
    let weather = form["launch"]["weather"]["choices"]
        .as_array()
        .and_then(|a| a.iter().find(|w| w["id"] == weather_id.as_str()))
        .cloned()
        .unwrap_or(Value::Null);
    let refined = chosen(&form["vehicle"]["refined"], &c.refined_vehicle) == "refined";
    let vehicle_fields = if refined {
        form["vehicle"]["refined_fields"].clone()
    } else {
        form["vehicle"]["fields"].clone()
    };
    let run_name = form["run"]["name"].as_str().unwrap_or("Run").to_owned();
    let primary = primary_label(&goal, &solve_for);
    let id = run_id.clone();
    let submit = move |_| {
        let body = match request(&id, &choices.read()) {
            Ok(b) => b,
            Err(field) => {
                message.set(Some((
                    false,
                    format!("{field}: type a number or leave it blank."),
                )));
                return;
            }
        };
        let work = super::station_settings_request::post_captured::<_, Value>(
            super::sim_ff_flight_view::FLIGHTS_PATH,
            &body,
            owner(),
        );
        busy.set(true);
        message.set(None);
        spawn(async move {
            let out = work.await;
            busy.set(false);
            match out {
                Ok(_) => {
                    *NEW_FF_FLIGHT.write() = None;
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not started: {}", super::igt::refusal(&e)),
                ))),
            }
        });
    };
    rsx! {
        section { class: "gs-card", role: "dialog", "aria-label": "New flight", "data-ff-new-flight": "{run_id}", style: "display:grid;gap:var(--gs-space-3);min-width:0;",
            div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;",
                h4 { style: "margin:0;overflow-wrap:anywhere;", "New flight: {run_name}" }
                span { class: "gs-badge gs-badge--info", "Simulation" }
            }
            if let Some(e) = form["error"].as_str() { p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{e}" } }
            // The pinned line: Thrust from, Goal, Flight name and the main button.
            div { style: "display:flex;gap:var(--gs-space-3);flex-wrap:wrap;align-items:end;min-width:0;",
                ChoiceRow { group: form["thrust_from"].clone(), id: "thrust_from", picked: c.thrust_from.clone(), on_pick: move |v| choices.write().thrust_from = Some(v) }
                if offered(&form["goal"])["choices"].as_array().is_some_and(|c| c.len() > 1) {
                    ChoiceRow { group: offered(&form["goal"]), id: "goal", picked: c.goal.clone(), on_pick: move |v| choices.write().goal = Some(v) }
                }
                label { style: "display:grid;gap:2px;min-width:0;",
                    span { "Flight name" }
                    input { r#type: "text", maxlength: "80", placeholder: "Optional", "data-ff-name": "", value: "{c.name}", style: "width:22ch;max-width:100%;",
                        oninput: move |e| choices.write().name = e.value() }
                }
            }
            div { class: "gs-btn-row", style: "display:flex;justify-content:flex-start;flex-wrap:wrap;",
                button { r#type: "button", class: "gs-btn gs-btn--primary", style: "width:auto;", disabled: busy(), "data-ff-submit": "", onclick: submit, "{primary}" }
                button { r#type: "button", class: "gs-btn gs-btn--ghost", style: "width:auto;", "data-ff-new-close": "", onclick: close, "Close" }
            }
            if let Some((ok, text)) = message() { p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" } }
            div { style: "display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,30ch),1fr));gap:var(--gs-space-3);min-width:0;",
                if goal == "target" {
                    div { class: "gs-card", "data-ff-card": "target", style: "display:grid;gap:var(--gs-space-2);align-content:start;min-width:0;",
                        h5 { style: "margin:0;", "Target apogee" }
                        Fields { fields: form["target"]["fields"].clone(), group: "target", choices, editable: true }
                        ChoiceRow { group: form["target"]["solve_for"].clone(), id: "solve_for", picked: c.solve_for.clone(), on_pick: move |v| choices.write().solve_for = Some(v) }
                    }
                }
                div { class: "gs-card", "data-ff-card": "motor", style: "display:grid;gap:var(--gs-space-2);align-content:start;min-width:0;",
                    h5 { style: "margin:0;", "Motor" }
                    if thrust == "motor_package" {
                        p { style: "margin:0;overflow-wrap:anywhere;", {format!("Motor package {}, burnt in flight with the run's inputs.", form["run"]["motor"].as_str().unwrap_or("of the run"))} }
                        ChoiceRow { group: form["nozzle_flow"].clone(), id: "nozzle_flow", picked: c.nozzle_flow.clone(), on_pick: move |v| choices.write().nozzle_flow = Some(v) }
                    } else {
                        p { style: "margin:0;", "Motor run: this run's thrust curve, burnt at the pad's pressure." }
                    }
                }
                div { class: "gs-card", "data-ff-card": "vehicle", style: "display:grid;gap:var(--gs-space-2);align-content:start;min-width:0;",
                    h5 { style: "margin:0;", "Vehicle" }
                    ChoiceRow { group: form["vehicle"]["refined"].clone(), id: "refined_vehicle", picked: c.refined_vehicle.clone(), on_pick: move |v| choices.write().refined_vehicle = Some(v) }
                    label { style: "display:flex;gap:var(--gs-space-2);align-items:center;",
                        input { r#type: "checkbox", checked: c.edit_vehicle, "data-ff-edit-vehicle": "", onchange: move |e| choices.write().edit_vehicle = e.checked() }
                        span { "Edit values" }
                    }
                    Fields { fields: vehicle_fields, group: "vehicle", choices, editable: c.edit_vehicle }
                    if c.edit_vehicle {
                        p { style: "margin:0;font-size:var(--gs-text-sm);", {form["vehicle"]["blank"].as_str().unwrap_or("").to_owned()} }
                        div { class: "gs-btn-row", style: "display:flex;justify-content:flex-start;flex-wrap:wrap;",
                            button { r#type: "button", class: "gs-btn gs-btn--ghost", style: "width:auto;", "data-ff-reset-vehicle": "",
                                onclick: move |_| choices.write().typed.retain(|k, _| !k.starts_with("vehicle.")), "Reset to the rocket's values" }
                        }
                    }
                }
                div { class: "gs-card", "data-ff-card": "launch", style: "display:grid;gap:var(--gs-space-2);align-content:start;min-width:0;",
                    h5 { style: "margin:0;", "Launch" }
                    ChoiceRow { group: form["launch"]["weather"].clone(), id: "weather", picked: c.weather.clone(), on_pick: move |v| choices.write().weather = Some(v) }
                    if let Some(d) = weather["label_detail"].as_str() { p { style: "margin:0;font-size:var(--gs-text-sm);overflow-wrap:anywhere;", "data-ff-weather-label": "", "{d}" } }
                    if let Some(n) = weather["wind_profile_levels"].as_u64().filter(|n| *n > 0) { p { style: "margin:0;font-size:var(--gs-text-sm);", "Wind at {n} heights." } }
                    Fields { fields: weather["fields"].clone(), group: "typed", choices, editable: true }
                    p { style: "margin:0;font-size:var(--gs-text-sm);", {form["launch"]["typed_rule"].as_str().unwrap_or("").to_owned()} }
                    Fields { fields: form["launch"]["rail"].clone(), group: "rail", choices, editable: true }
                }
            }
            p { style: "margin:0;font-size:var(--gs-text-sm);", {form["advisory"].as_str().unwrap_or("").to_owned()} }
        }
    }
}

#[cfg(test)]
#[path = "sim_ff_new_flight_tests.rs"]
mod tests;

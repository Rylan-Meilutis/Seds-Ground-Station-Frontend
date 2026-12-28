//! Simulator › Flight setup and Targets (GroundStation26
//! docs/simulator-runs.md, "Flight setup and Targets"). Planning labels
//! only: the Flight setup is the planner's solve for a target apogee, kept
//! apart from the planner's plan; the Targets are the fill the Simulator's
//! runs start from. The station's operational fill targets are shown
//! read-only and never written here. A Flight setup result reaches the
//! Targets only through "Use as targets".
use super::sim_pages::{owner, refused, tile, use_station_json};
use super::sim_progress;
use super::sim_runs::{self as sr, Units};
use dioxus::prelude::*;
use serde_json::{Value, json};

pub(crate) const FLIGHT_SETUP_PATH: &str = "/api/sim/flight_setup";
pub(crate) const TARGETS_PATH: &str = "/api/sim/targets";

/// A number typed in the user's altitude unit, in metres.
pub(crate) fn metres_of(text: &str, units: Units) -> Option<f64> {
    let v: f64 = text.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
    Some(if units.metric { v } else { v * 0.3048 })
}

/// A mass typed in the user's unit, in kg.
pub(crate) fn kg_of(text: &str, units: Units) -> Option<f64> {
    let v: f64 = text.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
    Some(if units.metric { v } else { v / 2.204_623 })
}

pub(crate) fn mass_unit(units: Units) -> &'static str {
    if units.metric { "kg" } else { "lb" }
}

/// The figures of a Flight setup solution, in the viewer's units.
pub(crate) fn solution_tiles(s: &Value, units: Units) -> Vec<(&'static str, String, &'static str)> {
    let mut out = Vec::new();
    let mut add = |label, v: Option<String>, id| {
        if let Some(v) = v {
            out.push((label, v, id));
        }
    };
    add(
        "Fill mass",
        sr::f(&s["fill_mass_kg"]).map(|v| units.mass_text(v)),
        "fill",
    );
    add(
        "Supercharge",
        sr::f(&s["supercharge_psi"]).map(|v| format!("{v:.0} psig")),
        "supercharge",
    );
    let band = s["apogee_band_m"]
        .as_array()
        .and_then(|b| Some((b.first()?.as_f64()?, b.get(1)?.as_f64()?)));
    add(
        "Predicted apogee",
        sr::f(&s["apogee_m"]).map(|v| match band {
            Some((lo, hi)) => format!(
                "{} ({} to {})",
                units.alt_text(v),
                units.alt_text(lo),
                units.alt_text(hi)
            ),
            None => units.alt_text(v),
        }),
        "apogee",
    );
    add(
        "Highest reachable",
        sr::f(&s["max_achievable_apogee_m"]).map(|v| units.alt_text(v)),
        "max",
    );
    add(
        "Rail exit",
        sr::f(&s["rail_exit_mps"]).map(|v| units.speed_text(v)),
        "rail-exit",
    );
    add(
        "Max Mach",
        sr::f(&s["max_mach"]).map(|v| format!("{v:.2}")),
        "mach",
    );
    add(
        "Time to apogee",
        sr::f(&s["time_to_apogee_s"]).map(sim_progress::duration_text),
        "time-to-apogee",
    );
    add(
        "Drift",
        sr::f(&s["drift_m"]).map(|v| units.dist_text(v)),
        "drift",
    );
    out
}

/// The plain words of a solution's status.
pub(crate) fn status_note(status: &str) -> Option<&'static str> {
    match status {
        "unreachable_high" => {
            Some("The target is above what this vehicle reaches: the highest fill is shown.")
        }
        "unreachable_low" => {
            Some("The target is below the smallest fill: the smallest fill is shown.")
        }
        _ => None,
    }
}

#[component]
pub(crate) fn FlightSetup() -> Element {
    let doc = use_station_json(|| Some(FLIGHT_SETUP_PATH.to_owned()), |r| r.flight_setup);
    let units = Units::of_user();
    let mut target = use_signal(String::new);
    let mut message = use_signal(|| None::<(bool, String)>);
    let may_edit = crate::auth::can_view_actions();
    let read = doc.read().clone();
    let (body, running, result) = match read.as_ref().and_then(|d| d.as_ref()) {
        None => (
            Some(rsx! { p { role: "status", class: "gs-lead", "Reading the Flight setup…" } }),
            false,
            Value::Null,
        ),
        Some(Err(e)) => (
            Some(rsx! { p { class: "gs-notice gs-notice--warn", "{refused(e)}" } }),
            false,
            Value::Null,
        ),
        Some(Ok(v)) => (None, v["running"] == true, v["result"].clone()),
    };
    let compute = move |_| {
        let Some(m) = metres_of(&target(), units) else {
            message.set(Some((
                false,
                format!("Type the target apogee in {}.", units.alt_unit()),
            )));
            return;
        };
        let work = super::station_settings_request::post_captured::<_, Value>(
            FLIGHT_SETUP_PATH,
            &json!({"target_apogee_m": m}),
            owner(),
        );
        message.set(None);
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Computing. The result appears here.".into()),
                Err(e) => (false, format!("Not started: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let solution = result["solution"].clone();
    let use_as_targets = {
        let solution = solution.clone();
        move |_| {
            let (Some(fill), Some(psi)) = (
                sr::f(&solution["fill_mass_kg"]),
                sr::f(&solution["supercharge_psi"]),
            ) else {
                return;
            };
            let work = super::station_settings_request::put_captured::<_, Value>(
                TARGETS_PATH,
                &json!({"fill_mass_kg": fill, "pressure_psi": psi, "source": "flight_setup"}),
                owner(),
            );
            spawn(async move {
                message.set(Some(match work.await {
                    Ok(_) => (
                        true,
                        "Set as the planning targets. The station's fill targets are unchanged."
                            .into(),
                    ),
                    Err(e) => (false, format!("Not set: {}", super::igt::refusal(&e))),
                }));
            });
        }
    };
    let tiles = solution_tiles(&solution, units);
    let warnings: Vec<String> = solution["warnings"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    rsx! {
        section { class: "gs-card", role: "tabpanel", "data-sim-panel": "flight-setup", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h3 { style: "margin:0;", "Flight setup" }
            p { class: "gs-lead", style: "margin:0;", "The planner's fill for a target apogee. Planning only: no setting changes." }
            if let Some(b) = body { {b} }
            if may_edit {
                div { class: "gs-form-row", style: "display:flex;gap:var(--gs-space-2);align-items:end;flex-wrap:wrap;",
                    label { style: "display:grid;gap:2px;",
                        span { "Target apogee ({units.alt_unit()})" }
                        input { r#type: "number", inputmode: "decimal", min: "0", step: "any", "data-sim-target-apogee": "",
                            style: "width:12ch;", value: "{target}", oninput: move |e| target.set(e.value()) }
                    }
                    button { r#type: "button", class: "gs-btn gs-btn--primary", disabled: running, "data-sim-flight-setup-compute": "",
                        onclick: compute, "Compute" }
                    if running { span { class: "gs-disabled-reason", "A Flight setup is being computed." } }
                }
            }
            if solution.is_object() {
                p { style: "margin:0;font-size:var(--gs-text-sm);color:var(--gs-text-muted);", "data-sim-flight-setup-for": "",
                    "For {sr::f(&solution[\"target_apogee_m\"]).map(|v| units.alt_text(v)).unwrap_or_default()} · computed {super::recording_store_view::utc_label(result[\"computed_ms\"].as_i64().unwrap_or(0))}" }
                if let Some(note) = status_note(solution["status"].as_str().unwrap_or("ok")) {
                    p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{note}" }
                }
                crate::telemetry_dashboard::KeyValueTiles { "data-sim-flight-setup-result": "",
                    for (label, value, id) in tiles { {tile(label, value, id)} }
                }
                for (w_key, w) in crate::telemetry_dashboard::list_keys::keyed(warnings, |w: &String| w.clone()) {
                    p { key: "{w_key}", class: "gs-notice gs-notice--warn", style: "margin:0;", "{w}" }
                }
                if may_edit {
                    div { class: "gs-btn-row", style: "justify-content:flex-start;",
                        button { r#type: "button", class: "gs-btn", "data-sim-use-as-targets": "", onclick: use_as_targets, "Use as targets" }
                    }
                }
            } else if read.as_ref().and_then(|d| d.as_ref()).is_some_and(|r| r.is_ok()) {
                p { class: "gs-empty", "No Flight setup yet." }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

#[component]
pub(crate) fn Targets() -> Element {
    let doc = use_station_json(|| Some(TARGETS_PATH.to_owned()), |r| r.targets);
    let units = Units::of_user();
    let mut fill = use_signal(String::new);
    let mut pressure = use_signal(String::new);
    let mut message = use_signal(|| None::<(bool, String)>);
    let may_edit = crate::auth::can_view_actions();
    let read = doc.read().clone();
    let v = match read.as_ref().and_then(|d| d.as_ref()) {
        None => {
            return rsx! { section { class: "gs-card", role: "tabpanel", "data-sim-panel": "targets", p { role: "status", class: "gs-lead", "Reading the targets…" } } };
        }
        Some(Err(e)) => {
            return rsx! { section { class: "gs-card", role: "tabpanel", "data-sim-panel": "targets", p { class: "gs-notice gs-notice--warn", "{refused(e)}" } } };
        }
        Some(Ok(v)) => v.clone(),
    };
    let planning = v["planning"].clone();
    let operational = v["operational"].clone();
    let save = move |_| {
        let (Some(kg), Ok(psi)) = (kg_of(&fill(), units), pressure().trim().parse::<f64>()) else {
            message.set(Some((
                false,
                format!(
                    "Type the fill in {} and the pressure in psig.",
                    mass_unit(units)
                ),
            )));
            return;
        };
        let work = super::station_settings_request::put_captured::<_, Value>(
            TARGETS_PATH,
            &json!({"fill_mass_kg": kg, "pressure_psi": psi}),
            owner(),
        );
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Saved.".into()),
                Err(e) => (false, format!("Not saved: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let clear = move |_| {
        let work = super::station_settings_request::delete_captured::<Value>(TARGETS_PATH, owner());
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Cleared.".into()),
                Err(e) => (false, format!("Not cleared: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let source = match planning["source"].as_str() {
        Some("flight_setup") => "From the Flight setup",
        Some(_) => "Typed in",
        None => "",
    };
    rsx! {
        section { class: "gs-card", role: "tabpanel", "data-sim-panel": "targets", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h3 { style: "margin:0;", "Planning targets" }
            p { class: "gs-lead", style: "margin:0;", "The fill the Simulator's runs start from. The station's fill targets are separate." }
            if planning.is_object() {
                crate::telemetry_dashboard::KeyValueTiles { "data-sim-planning-targets": "",
                    {tile("Fill mass", sr::f(&planning["fill_mass_kg"]).map(|v| units.mass_text(v)).unwrap_or_default(), "planning-fill")}
                    {tile("Pressure", sr::f(&planning["pressure_psi"]).map(|v| format!("{v:.0} psig")).unwrap_or_default(), "planning-pressure")}
                    {tile("Set", format!("{source} · {}", super::recording_store_view::utc_label(planning["set_ms"].as_i64().unwrap_or(0))), "planning-set")}
                }
            } else {
                p { class: "gs-empty", "No planning targets: runs start from the planner's values." }
            }
            if may_edit {
                div { class: "gs-form-row", style: "display:flex;gap:var(--gs-space-2);align-items:end;flex-wrap:wrap;",
                    label { style: "display:grid;gap:2px;",
                        span { "Fill mass ({mass_unit(units)})" }
                        input { r#type: "number", inputmode: "decimal", min: "0", step: "any", "data-sim-targets-fill": "", style: "width:10ch;",
                            value: "{fill}", oninput: move |e| fill.set(e.value()) }
                    }
                    label { style: "display:grid;gap:2px;",
                        span { "Pressure (psig)" }
                        input { r#type: "number", inputmode: "decimal", min: "0", step: "any", "data-sim-targets-pressure": "", style: "width:10ch;",
                            value: "{pressure}", oninput: move |e| pressure.set(e.value()) }
                    }
                    button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-targets-save": "", onclick: save, "Save" }
                    if planning.is_object() {
                        button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-targets-clear": "", onclick: clear, "Clear" }
                    }
                }
            }
            h4 { style: "margin:0;", "Station fill targets (read only)" }
            crate::telemetry_dashboard::KeyValueTiles { "data-sim-operational-targets": "",
                {tile("Fill mass", sr::f(&operational["fill_mass_kg"]).map(|v| units.mass_text(v)).unwrap_or_default(), "operational-fill")}
                {tile("Pressure", sr::f(&operational["pressure_psi"]).map(|v| format!("{v:.0} psig")).unwrap_or_default(), "operational-pressure")}
            }
            p { style: "margin:0;font-size:var(--gs-text-sm);color:var(--gs-text-muted);", "Changed only in Settings › Flight › Apogee planner, with its confirmation." }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

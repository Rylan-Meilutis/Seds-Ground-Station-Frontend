//! Simulator › Refine: a station recording of a flight and a sim run, fitted
//! by FlightForge's simple flight model through the station (GroundStation26
//! docs/flightforge-worker.md), or flown with values the user picks. Values
//! the user keeps are labelled "refined". Read-only users see the results
//! only: the run, refine, keep and delete controls are not shown to them.
use super::layout::ThemeConfig;
use super::sim_charts::{SimChart, SimLine};
use super::sim_pages::{owner, refused, rows_of, tile, use_runs, use_station_json};
use super::sim_planning_view::{kg_of, mass_unit};
use super::sim_runs::{self as sr, Units};
use dioxus::prelude::*;
use serde_json::{Value, json};

pub(crate) const WORKER_PATH: &str = "/api/flightforge/worker";
pub(crate) const REFINES_PATH: &str = "/api/flightforge/refines";
pub(crate) const REFINED_PATH: &str = "/api/flightforge/refined";

fn refine_path(id: &str) -> String {
    format!("{REFINES_PATH}/{}", super::sim_compare_view::id_text(id))
}

/// The worker feature's state: None when available, else the station's reason.
pub(crate) fn feature_reason(worker: &Value, id: &str) -> Option<String> {
    let f = worker["features"]
        .as_array()?
        .iter()
        .find(|f| f["id"] == id)?;
    (f["available"] != true).then(|| {
        f["reason"]
            .as_str()
            .unwrap_or("FlightForge cannot do this on this station.")
            .to_owned()
    })
}

/// "1.12 ± 0.03", "21.4 kg ± 0.3 kg".
pub(crate) fn fitted_text(f: &Value, key: &str, units: Units) -> Option<String> {
    let v = sr::f(&f["value"])?;
    let sigma = sr::f(&f["sigma"]);
    let mut out = if key == "dry_mass_kg" {
        let s = units.mass_text(v);
        match sigma {
            Some(sg) => format!("{s} ± {}", units.mass_text(sg)),
            None => s,
        }
    } else {
        match sigma {
            Some(sg) => format!("{v:.3} ± {sg:.3}"),
            None => format!("{v:.3}"),
        }
    };
    if f["at_limit"] == true {
        out.push_str(" (at its limit: not a measurement)");
    }
    Some(out)
}

/// The record's state as a badge class and words.
pub(crate) fn state_badge(state: &str) -> (&'static str, &'static str) {
    match state {
        "finished" => ("gs-badge gs-badge--ok", "Finished"),
        "running" => ("gs-badge gs-badge--info", "Running"),
        "cancelled" => ("gs-badge gs-badge--warn", "Cancelled"),
        "interrupted" => ("gs-badge gs-badge--danger", "Interrupted"),
        _ => ("gs-badge gs-badge--danger", "Failed"),
    }
}

/// The curves of a record as chart lines in the viewer's units.
pub(crate) fn curve_lines(curves: &Value, units: Units) -> Vec<SimLine> {
    let t: Vec<Option<f64>> = curves["time_s"]
        .as_array()
        .map(|a| a.iter().map(sr::f).collect())
        .unwrap_or_default();
    let line = |key: &str, label: &str, color: &str, dashed: bool| SimLine {
        label: label.to_owned(),
        points: curves[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .zip(&t)
                    .filter_map(|(v, t)| Some([(*t)?, units.alt(sr::f(v)?)]))
                    .collect()
            })
            .unwrap_or_default(),
        color: color.to_owned(),
        dashed,
    };
    vec![
        line("measured_m", "Recorded", sr::RUN_COLORS[0], false),
        line("before_m", "Before", sr::RUN_COLORS[2], true),
        line("after_m", "Refined", sr::RUN_COLORS[1], true),
        line("sim_m", "Chosen values", sr::RUN_COLORS[1], true),
    ]
    .into_iter()
    .filter(|l| l.points.len() > 1)
    .collect()
}

#[component]
pub(crate) fn Refine(theme: ThemeConfig) -> Element {
    let units = Units::of_user();
    let may_edit = crate::auth::can_view_actions();
    let worker = use_station_json(|| Some(WORKER_PATH.to_owned()), |r| r.refined);
    let list = use_station_json(|| Some(REFINES_PATH.to_owned()), |r| r.refined);
    let run_list = use_runs();
    let recording_list = use_resource(|| {
        super::http_get_json::<Vec<super::super::replay::vehicle_replay::Recording>>(
            "/api/recordings",
        )
    });
    let mut recording = use_signal(String::new);
    let mut run = use_signal(String::new);
    let mut fit_mass = use_signal(|| false);
    let mut selected = use_signal(|| None::<String>);
    let mut message = use_signal(|| None::<(bool, String)>);
    let worker_doc = worker
        .read()
        .as_ref()
        .and_then(|d| d.as_ref())
        .and_then(|r| r.as_ref().ok())
        .cloned();
    let refine_reason = worker_doc
        .as_ref()
        .map(|w| feature_reason(w, "refine"))
        .unwrap_or(Some("Reading FlightForge on the station…".into()));
    let list_doc = list.read().clone();
    let (records, refined) = match list_doc.as_ref().and_then(|d| d.as_ref()) {
        Some(Ok(v)) => (
            v["refines"].as_array().cloned().unwrap_or_default(),
            v["refined"].clone(),
        ),
        _ => (Vec::new(), Value::Null),
    };
    let runs: Vec<Value> = match rows_of(&run_list.read()) {
        Some(Ok(rows)) => rows
            .into_iter()
            .filter(|r| r["status"] == "done" && r["kind"] == "flight")
            .collect(),
        _ => Vec::new(),
    };
    let recs = recording_list
        .read()
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let rec_name = recs
        .iter()
        .find(|r| r.id == recording())
        .and_then(|r| r.label.clone())
        .unwrap_or_else(|| recording());
    let start = move |_| {
        if recording().is_empty() || run().is_empty() {
            message.set(Some((false, "Choose a recording and a run first.".into())));
            return;
        }
        let fit = if fit_mass() {
            json!(["cd_scale", "dry_mass_kg"])
        } else {
            json!(["cd_scale"])
        };
        let work = super::station_settings_request::post_captured::<_, Value>(
            REFINES_PATH,
            &json!({"recording_id": recording(), "run_id": run(), "fit": fit}),
            owner(),
        );
        message.set(None);
        spawn(async move {
            match work.await {
                Ok(doc) => {
                    selected.set(doc["id"].as_str().map(str::to_owned));
                    message.set(Some((true, "Refining. The result appears here.".into())));
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not started: {}", super::igt::refusal(&e)),
                ))),
            }
        });
    };
    let open = selected().or_else(|| {
        records
            .first()
            .and_then(|r| r["id"].as_str().map(str::to_owned))
    });
    rsx! {
        section { class: "gs-card", role: "tabpanel", "data-sim-panel": "refine", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h3 { style: "margin:0;", "Refine" }
            p { class: "gs-lead", style: "margin:0;", "Fit a sim run's drag and mass to a recorded flight with FlightForge." }
            if refined.is_object() {
                RefinedValues { refined: refined.clone(), units, may_edit }
            }
            if may_edit {
                if let Some(reason) = refine_reason.clone() {
                    p { class: "gs-disabled-reason", "data-sim-refine-unavailable": "", "{reason}" }
                } else {
                    div { style: "display:flex;gap:var(--gs-space-2);flex-wrap:wrap;align-items:center;",
                        super::super::recording::recording_picker::RecordingPicker {
                            id: "sim-refine-recording", label: "Choose recording", runs_only: true, recordings: recs.clone(),
                            selected: recording(), loading: recording_list.read().is_none(),
                            unavailable: recording_list.read().as_ref().is_some_and(Result::is_err),
                            onchoice: move |choice| if let super::super::recording::recording_picker::Choice::Recording(id) = choice { recording.set(id) },
                        }
                        if !recording().is_empty() { span { "data-sim-refine-recording": "", "{rec_name}" } }
                    }
                    if runs.is_empty() {
                        p { class: "gs-empty", "No finished flight runs. Run one on the Runs page." }
                    } else {
                        div { class: "gs26-sim-card-grid", "data-sim-refine-runs": "",
                            for (row_key, row) in crate::telemetry_dashboard::list_keys::keyed(runs, |r: &Value| r["id"].as_str().unwrap_or_default().to_owned()) {
                                {
                                    let id = row["id"].as_str().unwrap_or_default().to_owned();
                                    let on = run() == id;
                                    rsx! {
                                        button { key: "{row_key}", r#type: "button", class: "gs-btn", "aria-pressed": if on { "true" } else { "false" }, "data-sim-refine-run": "{id}",
                                            style: "display:grid;justify-items:start;text-align:start;gap:2px;height:auto;white-space:normal;",
                                            onclick: move |_| run.set(id.clone()),
                                            strong { style: "overflow-wrap:anywhere;", "{row[\"name\"].as_str().unwrap_or(\"Run\")}" }
                                            span { style: "font-size:var(--gs-text-sm);", "{sr::headline_text(&row, units)}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "gs-btn-row", role: "group", "aria-label": "What to fit", style: "justify-content:flex-start;",
                        button { r#type: "button", class: "gs-btn", "aria-pressed": if !fit_mass() { "true" } else { "false" }, "data-sim-refine-fit": "drag", onclick: move |_| fit_mass.set(false), "Drag" }
                        button { r#type: "button", class: "gs-btn", "aria-pressed": if fit_mass() { "true" } else { "false" }, "data-sim-refine-fit": "drag-mass", onclick: move |_| fit_mass.set(true), "Drag and mass" }
                        button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-refine-start": "", onclick: start, "Refine" }
                    }
                }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
            match list_doc.as_ref().and_then(|d| d.as_ref()) {
                None => rsx! { p { role: "status", class: "gs-lead", "Reading the refines…" } },
                Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "{refused(e)}" } },
                Some(Ok(_)) if records.is_empty() => rsx! { p { class: "gs-empty", "No refines yet." } },
                Some(Ok(_)) => rsx! {
                    div { class: "gs26-sim-card-grid", "data-sim-refines": "",
                        for (r_key, r) in crate::telemetry_dashboard::list_keys::keyed(records.clone(), |r: &Value| r["id"].as_str().unwrap_or_default().to_owned()) {
                            {
                                let id = r["id"].as_str().unwrap_or_default().to_owned();
                                let (badge, words) = state_badge(r["state"].as_str().unwrap_or(""));
                                let q = &r["result"]["quality"];
                                let rms = match (sr::f(&q["rms_before_m"]), sr::f(&q["rms_after_m"])) {
                                    (Some(b), Some(a)) => Some(format!("Error {} → {}", units.alt_text(b), units.alt_text(a))),
                                    _ => None,
                                };
                                let on = open.as_deref() == Some(id.as_str());
                                rsx! {
                                    article { key: "{r_key}", class: "gs-card", "data-sim-refine-card": "{id}", style: "display:grid;gap:4px;min-width:0;align-content:start;",
                                        span { style: "font-size:var(--gs-text-sm);color:var(--gs-text-muted);", "{super::recording_store_view::utc_label(r[\"created_ms\"].as_i64().unwrap_or(0))}" }
                                        div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;min-width:0;",
                                            strong { style: "min-width:0;overflow-wrap:anywhere;", "{r[\"label\"].as_str().unwrap_or(\"Refine\")}" }
                                            span { class: "{badge}", "{words}" }
                                        }
                                        if let Some(text) = fitted_text(&r["result"]["fitted"]["cd_scale"], "cd_scale", units) { span { "Drag scale {text}" } }
                                        if let Some(text) = rms { span { style: "font-size:var(--gs-text-sm);", "{text}" } }
                                        if r["basis"] == "coupled" { span { style: "font-size:var(--gs-text-sm);", "data-sim-refine-basis": "coupled", "Motor burnt in flight" } }
                                        if let Some(why) = r["basis_reason"].as_str() { span { style: "font-size:var(--gs-text-sm);", "data-sim-refine-basis": "pad_curve", "{why}" } }
                                        if let Some(e) = r["error"].as_str() { span { style: "font-size:var(--gs-text-sm);", "{e}" } }
                                        div { class: "gs-btn-row", style: "justify-content:flex-start;",
                                            button { r#type: "button", class: "gs-btn", "aria-pressed": if on { "true" } else { "false" },
                                                "data-sim-refine-open": "{id}", onclick: move |_| selected.set(Some(id.clone())), "Show" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for (detail_key, id) in crate::telemetry_dashboard::list_keys::keyed(open.clone(), |id: &String| id.clone()) {
                        RefineDetail { key: "{detail_key}", theme: theme.clone(), id, units, may_edit,
                            manual_reason: worker_doc.as_ref().and_then(|w| feature_reason(w, "manual_refine")) }
                    }
                },
            }
            super::sim_ff_flight_view::MotorByHand { units }
        }
    }
}

#[component]
fn RefinedValues(refined: Value, units: Units, may_edit: bool) -> Element {
    let mut message = use_signal(|| None::<(bool, String)>);
    let clear = move |_| {
        let work = super::station_settings_request::delete_captured::<Value>(REFINED_PATH, owner());
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Cleared.".into()),
                Err(e) => (false, format!("Not cleared: {}", super::igt::refusal(&e))),
            }));
        });
    };
    rsx! {
        div { "data-sim-refined": "", style: "display:grid;gap:4px;",
            div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;",
                strong { "Values in use" }
                span { class: "gs-badge gs-badge--info", "Refined" }
            }
            crate::telemetry_dashboard::KeyValueTiles {
                if let Some(v) = sr::f(&refined["cd_scale"]) { {tile("Drag scale", format!("{v:.3}"), "refined-cd")} }
                if let Some(v) = sr::f(&refined["dry_mass_kg"]) { {tile("Dry mass", units.mass_text(v), "refined-mass")} }
                {tile("Kept", super::recording_store_view::utc_label(refined["set_ms"].as_i64().unwrap_or(0)), "refined-set")}
            }
            if may_edit {
                div { class: "gs-btn-row", style: "justify-content:flex-start;",
                    button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-refined-clear": "", onclick: clear, "Clear" }
                }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

#[component]
fn RefineDetail(
    theme: ThemeConfig,
    id: String,
    units: Units,
    may_edit: bool,
    manual_reason: Option<String>,
) -> Element {
    let path = refine_path(&id);
    let doc = use_station_json(move || Some(path.clone()), |r| r.refined);
    let mut cd = use_signal(String::new);
    let mut mass = use_signal(String::new);
    let mut message = use_signal(|| None::<(bool, String)>);
    let mut confirm_delete = use_signal(|| false);
    let admin = crate::auth::is_admin();
    let read = doc.read().clone();
    let d = match read.as_ref().and_then(|d| d.as_ref()) {
        None => return rsx! { p { role: "status", class: "gs-lead", "Reading the refine…" } },
        Some(Err(e)) => return rsx! { p { class: "gs-notice gs-notice--warn", "{refused(e)}" } },
        Some(Ok(v)) => v.clone(),
    };
    let rid = id.clone();
    let keep = move |method: &'static str, index: Option<usize>| {
        let work = super::station_settings_request::put_captured::<_, Value>(
            REFINED_PATH,
            &json!({"refine_id": rid, "method": method, "manual_index": index}),
            owner(),
        );
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Kept as the refined values.".into()),
                Err(e) => (false, format!("Not kept: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let mid = id.clone();
    let fly = move |_| {
        let cd_v = cd().trim().parse::<f64>().ok();
        let mass_v = kg_of(&mass(), units);
        if cd_v.is_none() && mass_v.is_none() {
            message.set(Some((false, "Type a drag scale or a dry mass.".into())));
            return;
        }
        let work = super::station_settings_request::post_captured::<_, Value>(
            &format!("{}/manual", refine_path(&mid)),
            &json!({"cd_scale": cd_v, "dry_mass_kg": mass_v}),
            owner(),
        );
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Flying the values. The result appears here.".into()),
                Err(e) => (false, format!("Not started: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let did = id.clone();
    let delete = move |_| {
        let work =
            super::station_settings_request::delete_captured::<Value>(&refine_path(&did), owner());
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Deleted.".into()),
                Err(e) => (false, format!("Not deleted: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let result = &d["result"];
    let q = &result["quality"];
    let finished = d["state"] == "finished";
    let mut lines = curve_lines(&result["curves"], units);
    let manual: Vec<Value> = d["manual"].as_array().cloned().unwrap_or_default();
    if let Some(last) = manual.last() {
        lines.extend(
            curve_lines(&last["curve"], units)
                .into_iter()
                .filter(|l| l.label == "Chosen values"),
        );
    }
    let x0 = lines
        .iter()
        .flat_map(|l| l.points.first())
        .map(|p| p[0])
        .fold(0.0f64, f64::min);
    let x1 = lines
        .iter()
        .flat_map(|l| l.points.last())
        .map(|p| p[0])
        .fold(1.0f64, f64::max);
    let warnings: Vec<String> = result["warnings"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mut tiles = Vec::new();
    if let Some(t) = fitted_text(&result["fitted"]["cd_scale"], "cd_scale", units) {
        tiles.push(("Drag scale", t, "fit-cd"));
    }
    if let Some(t) = fitted_text(&result["fitted"]["dry_mass_kg"], "dry_mass_kg", units) {
        tiles.push(("Dry mass", t, "fit-mass"));
    }
    if let (Some(b), Some(a)) = (sr::f(&q["rms_before_m"]), sr::f(&q["rms_after_m"])) {
        tiles.push((
            "Height error (RMS)",
            format!("{} → {}", units.alt_text(b), units.alt_text(a)),
            "fit-rms",
        ));
    }
    let ap = &q["apogee"];
    if let (Some(m), Some(b), Some(a)) = (
        sr::f(&ap["measured_m"]),
        sr::f(&ap["before_m"]),
        sr::f(&ap["after_m"]),
    ) {
        tiles.push((
            "Apogee",
            format!(
                "{} recorded · {} before · {} refined",
                units.alt_text(m),
                units.alt_text(b),
                units.alt_text(a)
            ),
            "fit-apogee",
        ));
    }
    let running = d["state"] == "running";
    rsx! {
        div { "data-sim-refine-detail": "{id}", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h4 { style: "margin:0;overflow-wrap:anywhere;", "{d[\"label\"].as_str().unwrap_or(\"Refine\")}" }
            if !tiles.is_empty() {
                crate::telemetry_dashboard::KeyValueTiles { for (label, value, t) in tiles { {tile(label, value, t)} } }
            }
            if let Some(e) = d["error"].as_str() { p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{e}" } }
            for (w_key, w) in crate::telemetry_dashboard::list_keys::keyed(warnings, |w: &String| w.clone()) {
                p { key: "{w_key}", class: "gs-notice gs-notice--warn", style: "margin:0;", "{w}" }
            }
            if !lines.is_empty() {
                SimChart { title: "Altitude".to_string(), unit: units.alt_unit().to_string(), x_label: "Time from ignition".to_string(), x_unit: "s".to_string(),
                    x_range: (x0, x1), lines, theme: theme.clone() }
            }
            if !manual.is_empty() {
                div { class: "gs-scroll-x",
                    table { class: "gs26-sim-diff", "data-sim-refine-tries": "",
                        thead { tr { th { "Drag scale" } th { "Dry mass" } th { "Height error (RMS)" } th { "Apogee" } if may_edit { th { "" } } } }
                        tbody {
                            for (try_key, (i, m)) in crate::telemetry_dashboard::list_keys::keyed(manual.iter().enumerate(), |(i, m): &(usize, &Value)| m["at_ms"].as_i64().unwrap_or(*i as i64).to_string()) {
                                tr { key: "{try_key}",
                                    td { {sr::f(&m["cd_scale"]).map(|v| format!("{v:.3}")).unwrap_or_default()} }
                                    td { "{sr::f(&m[\"dry_mass_kg\"]).map(|v| units.mass_text(v)).unwrap_or_default()}" }
                                    td { "{sr::f(&m[\"rms_m\"]).map(|v| units.alt_text(v)).unwrap_or_default()}" }
                                    td { "{sr::f(&m[\"apogee_m\"]).map(|v| units.alt_text(v)).unwrap_or_default()}" }
                                    if may_edit {
                                        td { button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-keep-manual": "{i}", onclick: { let keep = keep.clone(); move |_| keep("manual", Some(i)) }, "Keep" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if may_edit && !running {
                div { class: "gs-btn-row", style: "justify-content:flex-start;",
                    if finished {
                        button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-keep-fit": "", onclick: { let keep = keep.clone(); move |_| keep("fit", None) }, "Keep values" }
                    }
                    if admin && !confirm_delete() {
                        button { r#type: "button", class: "gs-btn gs-btn--danger", "data-sim-refine-delete": "", onclick: move |_| confirm_delete.set(true), "Delete" }
                    }
                }
                if admin && confirm_delete() {
                    div { class: "gs-card", role: "alertdialog", "aria-label": "Delete this refine", "data-sim-refine-delete-confirm": "", style: "display:grid;gap:var(--gs-space-2);",
                        p { style: "margin:0;", "Delete this refine's record? The sim run, the recording and any kept refined values stay." }
                        div { class: "gs-btn-row", style: "justify-content:flex-start;",
                            button { r#type: "button", class: "gs-btn", autofocus: true, onmounted: move |event| async move { let _ = event.data().set_focus(true).await; }, onclick: move |_| confirm_delete.set(false), "Cancel" }
                            button { r#type: "button", class: "gs-btn gs-btn--danger", "data-sim-refine-delete-yes": "", onclick: delete, "Delete" }
                        }
                    }
                }
                if let Some(reason) = manual_reason.clone() {
                    p { class: "gs-disabled-reason", "{reason}" }
                } else {
                    div { class: "gs-form-row", style: "display:flex;gap:var(--gs-space-2);align-items:end;flex-wrap:wrap;",
                        label { style: "display:grid;gap:2px;",
                            span { "Drag scale" }
                            input { r#type: "number", inputmode: "decimal", min: "0.2", max: "5", step: "0.01", "data-sim-manual-cd": "", style: "width:9ch;",
                                value: "{cd}", oninput: move |e| cd.set(e.value()) }
                        }
                        label { style: "display:grid;gap:2px;",
                            span { "Dry mass ({mass_unit(units)})" }
                            input { r#type: "number", inputmode: "decimal", min: "0", step: "any", "data-sim-manual-mass": "", style: "width:9ch;",
                                value: "{mass}", oninput: move |e| mass.set(e.value()) }
                        }
                        button { r#type: "button", class: "gs-btn", "data-sim-manual-fly": "", onclick: fly, "Fly values" }
                    }
                }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

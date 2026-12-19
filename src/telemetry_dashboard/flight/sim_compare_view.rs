//! Simulator › Compare: sim runs against the station's own recordings
//! (GroundStation26 `GET /api/sim/compare`). Flights line up at liftoff
//! (altitude), burns at ignition (thrust); the table gives each figure's
//! value, delta and percent against the recording.
use super::layout::ThemeConfig;
use super::sim_charts::{SimChart, SimLine};
use super::sim_pages::{refused, rows_of, use_runs, use_station_json};
use super::sim_runs::{self as sr, Units};
use dioxus::prelude::*;
use serde_json::Value;

pub(crate) const PATH: &str = "/api/sim/compare";
const FIRES_PATH: &str = "/api/fire_archive";
/// The station's limit of series in one comparison.
const MAX_SERIES: usize = 6;

/// The compare request's path, or None while nothing is chosen.
pub(crate) fn compare_path(
    kind: &str,
    runs: &[String],
    recordings: &[String],
    fires: &[String],
) -> Option<String> {
    if runs.is_empty() && recordings.is_empty() && fires.is_empty() {
        return None;
    }
    let enc = |ids: &[String]| ids.iter().map(|i| id_text(i)).collect::<Vec<_>>().join(",");
    let mut p = format!("{PATH}?kind={kind}");
    if !runs.is_empty() {
        p.push_str(&format!("&runs={}", enc(runs)));
    }
    if kind == "flight" && !recordings.is_empty() {
        p.push_str(&format!("&recordings={}", enc(recordings)));
    }
    if kind == "fire" && !fires.is_empty() {
        p.push_str(&format!("&fires={}", enc(fires)));
    }
    Some(p)
}

/// An id as it goes into a query: the characters station ids use, nothing else.
pub(crate) fn id_text(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .collect()
}

/// A figure in the viewer's units, by the station's quantity.
pub(crate) fn value_text(quantity: &str, v: f64, units: Units) -> String {
    match quantity {
        "altitude" => units.alt_text(v),
        "speed" => units.speed_text(v),
        "time" => super::sim_progress::duration_text(v),
        "impulse" => units.impulse_text(v),
        "force" => format!("{:.0} {}", units.force(v), units.force_unit()),
        _ => format!("{v:.2}"),
    }
}

/// A delta in the viewer's units with its sign ("+150 m", "−0.4 s").
pub(crate) fn delta_text(quantity: &str, d: f64, units: Units) -> String {
    let sign = if d > 0.0 {
        "+"
    } else if d < 0.0 {
        "−"
    } else {
        ""
    };
    format!("{sign}{}", value_text(quantity, d.abs(), units))
}

pub(crate) fn pct_text(p: f64) -> String {
    let sign = if p > 0.0 {
        "+"
    } else if p < 0.0 {
        "−"
    } else {
        ""
    };
    format!("{sign}{:.1} %", p.abs())
}

fn toggle(list: &mut Vec<String>, id: &str) {
    if let Some(i) = list.iter().position(|x| x == id) {
        list.remove(i);
    } else {
        list.push(id.to_owned());
    }
}

#[component]
pub(crate) fn Compare(theme: ThemeConfig) -> Element {
    let units = Units::of_user();
    let mut kind = use_signal(|| "flight");
    let mut runs = use_signal(Vec::<String>::new);
    let mut recordings = use_signal(Vec::<String>::new);
    let mut fires = use_signal(Vec::<String>::new);
    let run_list = use_runs();
    let fire_list = use_station_json(
        move || (kind() == "fire").then(|| FIRES_PATH.to_owned()),
        |r| r.recordings,
    );
    let recording_list = use_resource(|| {
        super::http_get_json::<Vec<super::super::replay::vehicle_replay::Recording>>(
            "/api/recordings",
        )
    });
    let doc = use_station_json(
        move || compare_path(kind(), &runs(), &recordings(), &fires()),
        |r| r.runs + r.recordings,
    );
    let chosen = runs().len()
        + if kind() == "flight" {
            recordings().len()
        } else {
            fires().len()
        };
    let full = chosen >= MAX_SERIES;
    let run_rows: Vec<Value> = match rows_of(&run_list.read()) {
        Some(Ok(rows)) => rows
            .into_iter()
            .filter(|r| r["status"] == "done" && (kind() == "fire" || r["kind"] == "flight"))
            .collect(),
        _ => Vec::new(),
    };
    let fire_rows: Vec<Value> = fire_list
        .read()
        .as_ref()
        .and_then(|d| d.as_ref())
        .and_then(|r| r.as_ref().ok())
        .and_then(|v| v["fires"].as_array().or(v.as_array()).cloned())
        .unwrap_or_default();
    let recs = recording_list
        .read()
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let names = recs.clone();
    let rec_label = move |id: &str| {
        names
            .iter()
            .find(|r| r.id == id)
            .and_then(|r| r.label.clone())
            .unwrap_or_else(|| id.to_owned())
    };
    let result = doc.read().clone();
    rsx! {
        section { class: "gs-card", role: "tabpanel", "data-sim-panel": "compare", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h3 { style: "margin:0;", "Compare" }
            p { class: "gs-lead", style: "margin:0;", "Sim runs against the station's recordings, lined up at liftoff or ignition." }
            div { class: "gs-btn-row", role: "group", "aria-label": "What to compare", style: "justify-content:flex-start;",
                for (k, label) in [("flight", "Flights"), ("fire", "Burns")] {
                    button { r#type: "button", class: "gs-btn", "aria-pressed": if kind() == k { "true" } else { "false" }, "data-sim-compare-kind": "{k}",
                        onclick: move |_| { kind.set(k); runs.set(Vec::new()); recordings.set(Vec::new()); fires.set(Vec::new()); }, "{label}" }
                }
            }
            h4 { style: "margin:0;", "Sim runs" }
            if run_rows.is_empty() {
                p { class: "gs-empty", "No finished runs to compare." }
            } else {
                div { class: "gs26-sim-card-grid", "data-sim-compare-runs": "",
                    for (row_key, row) in crate::telemetry_dashboard::list_keys::keyed(run_rows, |r: &Value| r["id"].as_str().unwrap_or_default().to_owned()) {
                        {
                            let id = row["id"].as_str().unwrap_or_default().to_owned();
                            let on = runs().contains(&id);
                            rsx! {
                                button { key: "{row_key}", r#type: "button", class: "gs-btn", "aria-pressed": if on { "true" } else { "false" }, "data-sim-compare-run": "{id}",
                                    disabled: full && !on, style: "display:grid;justify-items:start;text-align:start;gap:2px;height:auto;white-space:normal;",
                                    onclick: move |_| runs.with_mut(|l| toggle(l, &id)),
                                    strong { style: "overflow-wrap:anywhere;", "{row[\"name\"].as_str().unwrap_or(\"Run\")}" }
                                    span { style: "font-size:var(--gs-text-sm);", "{sr::headline_text(&row, units)}" }
                                }
                            }
                        }
                    }
                }
            }
            if kind() == "flight" {
                h4 { style: "margin:0;", "Recordings" }
                div { style: "display:flex;gap:var(--gs-space-2);flex-wrap:wrap;align-items:center;",
                    for (id_key, id) in crate::telemetry_dashboard::list_keys::keyed(recordings(), |i: &String| i.clone()) {
                        button { key: "{id_key}", r#type: "button", class: "gs-btn", "aria-pressed": "true", "data-sim-compare-recording": "{id}",
                            onclick: { let id = id.clone(); move |_| recordings.with_mut(|l| toggle(l, &id)) }, "{rec_label(&id)}" }
                    }
                    if !full {
                        super::super::recording::recording_picker::RecordingPicker {
                            id: "sim-compare-recording", label: "Add recording", runs_only: true, recordings: recs.clone(),
                            selected: String::new(), loading: recording_list.read().is_none(),
                            unavailable: recording_list.read().as_ref().is_some_and(Result::is_err),
                            onchoice: move |choice| if let super::super::recording::recording_picker::Choice::Recording(id) = choice {
                                recordings.with_mut(|l| if !l.contains(&id) { l.push(id) });
                            },
                        }
                    }
                }
            } else {
                h4 { style: "margin:0;", "Recorded fires" }
                if fire_rows.is_empty() {
                    p { class: "gs-empty", "No recorded fires." }
                } else {
                    div { class: "gs26-sim-card-grid", "data-sim-compare-fires": "",
                        for (f_key, f) in crate::telemetry_dashboard::list_keys::keyed(fire_rows, |f: &Value| f["id"].as_str().unwrap_or_default().to_owned()) {
                            {
                                let id = f["id"].as_str().unwrap_or_default().to_owned();
                                let on = fires().contains(&id);
                                rsx! {
                                    button { key: "{f_key}", r#type: "button", class: "gs-btn", "aria-pressed": if on { "true" } else { "false" }, "data-sim-compare-fire": "{id}",
                                        disabled: full && !on, style: "display:grid;justify-items:start;text-align:start;gap:2px;height:auto;white-space:normal;",
                                        onclick: move |_| fires.with_mut(|l| toggle(l, &id)),
                                        strong { style: "overflow-wrap:anywhere;", "{f[\"label\"].as_str().unwrap_or(\"Fire\")}" }
                                        span { style: "font-size:var(--gs-text-sm);", "{f[\"date\"].as_str().unwrap_or(\"\")}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if full { p { class: "gs-disabled-reason", "Six at once at most." } }
            match result.as_ref().and_then(|d| d.as_ref()) {
                None if chosen == 0 => rsx! { p { class: "gs-empty", "Choose runs and recordings to compare." } },
                None => rsx! { p { role: "status", class: "gs-lead", "Comparing…" } },
                Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "{refused(e)}" } },
                Some(Ok(v)) => rsx! { CompareResult { theme: theme.clone(), doc: v.clone(), units } },
            }
        }
    }
}

#[component]
fn CompareResult(theme: ThemeConfig, doc: Value, units: Units) -> Element {
    let series: Vec<Value> = doc["series"].as_array().cloned().unwrap_or_default();
    let thrust = doc["quantity"] == "thrust";
    let scale = move |v: f64| if thrust { units.force(v) } else { units.alt(v) };
    let lines: Vec<SimLine> = series
        .iter()
        .enumerate()
        .map(|(i, s)| SimLine {
            label: s["label"].as_str().unwrap_or("").to_owned(),
            points: s["points"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|p| Some([p.get(0)?.as_f64()?, scale(p.get(1)?.as_f64()?)]))
                        .collect()
                })
                .unwrap_or_default(),
            color: sr::RUN_COLORS[i % sr::RUN_COLORS.len()].to_owned(),
            dashed: s["source"] == "sim_run",
        })
        .collect();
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
    let reference = doc["reference"].as_str().unwrap_or_default().to_owned();
    let name_of = |id: &str| {
        series
            .iter()
            .find(|s| s["id"] == id)
            .and_then(|s| s["label"].as_str())
            .unwrap_or(id)
            .to_owned()
    };
    let rows: Vec<Value> = doc["rows"].as_array().cloned().unwrap_or_default();
    let warnings: Vec<String> = doc["warnings"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let (title, unit, x_label) = if thrust {
        ("Thrust", units.force_unit(), "Time from ignition")
    } else {
        ("Altitude", units.alt_unit(), "Time from liftoff")
    };
    rsx! {
        for (w_key, w) in crate::telemetry_dashboard::list_keys::keyed(warnings, |w: &String| w.clone()) {
            p { key: "{w_key}", class: "gs-notice gs-notice--warn", style: "margin:0;", "{w}" }
        }
        SimChart { title: title.to_string(), unit: unit.to_string(), x_label: x_label.to_string(), x_unit: "s".to_string(),
            x_range: (x0, x1), lines, theme: theme.clone(), empty_text: "Nothing to draw yet.".to_string() }
        div { class: "gs-scroll-x", "data-sim-compare-table": "",
            table { class: "gs26-sim-diff",
                thead { tr {
                    th { "Figure" }
                    for (s_key, s) in crate::telemetry_dashboard::list_keys::keyed(series.clone(), |s: &Value| s["id"].as_str().unwrap_or_default().to_owned()) {
                        th { key: "{s_key}", "{s[\"label\"].as_str().unwrap_or(\"\")}" if s["id"] == reference.as_str() { " (reference)" } }
                    }
                } }
                tbody {
                    for (row_key, row) in crate::telemetry_dashboard::list_keys::keyed(rows, |r: &Value| r["key"].as_str().unwrap_or_default().to_owned()) {
                        tr { key: "{row_key}", "data-sim-compare-row": "{row[\"key\"].as_str().unwrap_or(\"\")}",
                            th { scope: "row", "{row[\"label\"].as_str().unwrap_or(\"\")}" }
                            for (v_key, v) in crate::telemetry_dashboard::list_keys::keyed(row["values"].as_array().cloned().unwrap_or_default(), |v: &Value| v["series"].as_str().unwrap_or_default().to_owned()) {
                                td { key: "{v_key}", title: "{name_of(v[\"series\"].as_str().unwrap_or(\"\"))}",
                                    {cell(&row, &v, &reference, units)}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One table cell: the value, then its delta and percent (not on the reference).
pub(crate) fn cell(row: &Value, v: &Value, reference: &str, units: Units) -> String {
    let q = row["quantity"].as_str().unwrap_or("");
    let Some(value) = sr::f(&v["value"]) else {
        return "No value".into();
    };
    let mut out = value_text(q, value, units);
    if v["series"] != reference
        && let Some(d) = sr::f(&v["delta"])
    {
        out.push_str(&format!(" ({}", delta_text(q, d, units)));
        if let Some(p) = sr::f(&v["pct"]) {
            out.push_str(&format!(", {}", pct_text(p)));
        }
        out.push(')');
    }
    out
}

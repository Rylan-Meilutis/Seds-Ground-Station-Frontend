//! A sim run flown through FlightForge by the station (GroundStation26
//! docs/flightforge-worker.md, "Flights in FlightForge"): with a worker that
//! burns the motor in flight, the card shows the impulse in flight and at
//! the pad and whether the passes settled; with an older worker it says the
//! run's pad thrust curve was flown, and why. Also Refine's "Motor by hand":
//! a FlightForge motor burnt with typed factors, a comparison only.
//! Read-only users see results only: the Fly and Burn controls are hidden.
use super::layout::ThemeConfig;
use super::sim_charts::{SimChart, SimLine};
use super::sim_pages::{owner, refused, tile, use_station_json};
use super::sim_refine_view::{WORKER_PATH, feature_reason, state_badge};
use super::sim_runs::{self as sr, Units};
use dioxus::prelude::*;
use serde_json::{Value, json};

pub(crate) const FLIGHTS_PATH: &str = "/api/flightforge/flights";
pub(crate) const MOTOR_PATH: &str = "/api/flightforge/motor_refines";

/// The FlightForge flight a progress row's result opens.
pub(crate) static OPEN_FF_FLIGHT: GlobalSignal<Option<String>> = Signal::global(|| None);

/// The newest record of `run_id` among `flights` (the station lists newest first).
pub(crate) fn latest_for(flights: &[Value], run_id: &str) -> Option<Value> {
    flights.iter().find(|f| f["run_id"] == run_id).cloned()
}

/// "+40 N·s (+0.8 %)".
pub(crate) fn gain_text(result: &Value, units: Units) -> Option<String> {
    let ns = sr::f(&result["impulse_gain_ns"])?;
    let sign = if ns >= 0.0 { "+" } else { "−" };
    let mut out = format!("{sign}{}", units.impulse_text(ns.abs()));
    if let Some(p) = sr::f(&result["impulse_gain_percent"]) {
        let s = if p >= 0.0 { "+" } else { "−" };
        out.push_str(&format!(" ({s}{:.1} %)", p.abs()));
    }
    Some(out)
}

/// "Yes, 3 passes" or "No: the apogee still moved 1.2 m after 5 passes".
pub(crate) fn converged_text(coupled: &Value, units: Units) -> Option<String> {
    let passes = coupled["passes"].as_u64()?;
    let word = if passes == 1 { "pass" } else { "passes" };
    Some(match coupled["converged"].as_bool()? {
        true => format!("Yes, {passes} {word}"),
        false => match sr::f(&coupled["last_change_m"]) {
            Some(m) => format!(
                "No: the apogee still moved {} after {passes} {word}",
                units.alt_text(m.abs())
            ),
            None => format!("No, after {passes} {word}"),
        },
    })
}

/// The figures of a finished FlightForge flight, in the viewer's units.
pub(crate) fn flight_figures(rec: &Value, units: Units) -> Vec<(&'static str, String)> {
    let r = &rec["result"];
    let mut out = Vec::new();
    if let Some(m) = sr::f(&r["apogee_m"]) {
        out.push(("Apogee", units.alt_text(m)));
    }
    if let Some(i) = sr::f(&r["impulse_ns"]) {
        out.push(("Impulse in flight", units.impulse_text(i)));
    }
    if let Some(i) = sr::f(&r["pad_impulse_ns"]) {
        out.push(("Impulse at the pad", units.impulse_text(i)));
    }
    if let Some(g) = gain_text(r, units) {
        out.push(("Gain in flight", g));
    }
    if let Some(c) = converged_text(&r["coupled"], units) {
        out.push(("Converged", c));
    }
    out
}

/// What the person should know about how the motor burnt: the pad curve's
/// reason, or that the passes did not settle. None for a settled coupled flight.
pub(crate) fn basis_note(rec: &Value) -> Option<String> {
    let r = &rec["result"];
    let basis = r["basis"].as_str().or(rec["basis"].as_str())?;
    if basis == "pad_curve" {
        return Some(
            r["basis_reason"]
                .as_str()
                .or(rec["basis_reason"].as_str())
                .unwrap_or("Flown with the run's pad thrust curve.")
                .to_owned(),
        );
    }
    (r["coupled"]["converged"] == false)
        .then(|| "The passes did not settle: treat the apogee and impulse as rough.".to_owned())
}

/// The FlightForge flights (`GET /api/flightforge/flights`) and the worker,
/// read again when the runs change.
pub(crate) fn use_ff_flights() -> (
    Resource<Option<Result<Value, String>>>,
    Resource<Option<Result<Value, String>>>,
) {
    (
        use_station_json(|| Some(FLIGHTS_PATH.to_owned()), |r| r.runs),
        use_station_json(|| Some(WORKER_PATH.to_owned()), |r| r.refined),
    )
}

pub(crate) fn ok_doc(r: &Resource<Option<Result<Value, String>>>) -> Option<Value> {
    r.read()
        .as_ref()
        .and_then(|d| d.as_ref())
        .and_then(|d| d.as_ref().ok())
        .cloned()
}

/// A flight card's FlightForge part: the newest FlightForge flight of the
/// run with its figures and note, and (for editors) Fly.
#[component]
pub(crate) fn FfFlightPart(
    run_id: String,
    record: Option<Value>,
    worker: Option<Value>,
    units: Units,
) -> Element {
    let may_edit = crate::auth::can_view_actions();
    let mut message = use_signal(|| None::<(bool, String)>);
    let fly_reason = worker
        .as_ref()
        .and_then(|w| feature_reason(w, "manual_refine"));
    // Said once: a pad-curve record already says why.
    let coupled_reason = worker
        .as_ref()
        .and_then(|w| feature_reason(w, "coupled_flight"))
        .filter(|_| {
            !record
                .as_ref()
                .is_some_and(|r| r["result"]["basis"] == "pad_curve")
        });
    let running = record.as_ref().is_some_and(|r| r["state"] == "running");
    let id = run_id.clone();
    // FlightForge's New flight for this run (its options, from the station).
    let fly = move |_| {
        message.set(None);
        *super::sim_ff_new_flight::NEW_FF_FLIGHT.write() = Some(id.clone());
    };
    rsx! {
        div { "data-ff-flight-part": "{run_id}", style: "display:grid;gap:4px;min-width:0;border-top:1px solid var(--gs-line);padding-top:4px;",
            if let Some(rec) = record.clone() {
                {
                    let (badge, words) = state_badge(rec["state"].as_str().unwrap_or(""));
                    let rec_id = rec["id"].as_str().unwrap_or_default().to_owned();
                    rsx! {
                        div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;",
                            span { style: "font-size:var(--gs-text-sm);", "FlightForge" }
                            span { class: "{badge}", "{words}" }
                            if rec["result"]["basis"] == "coupled" { span { class: "gs-badge gs-badge--info", "data-ff-basis": "coupled", "Burnt in flight" } }
                            if rec["result"]["basis"] == "pad_curve" { span { class: "gs-badge gs-badge--warn", "data-ff-basis": "pad_curve", "Pad curve" } }
                        }
                        dl { style: "display:grid;grid-template-columns:auto 1fr;gap:2px var(--gs-space-2);margin:0;font-size:var(--gs-text-sm);",
                            for (label, value) in flight_figures(&rec, units) {
                                dt { style: "color:var(--gs-text-muted);", "{label}" }
                                dd { style: "margin:0;font-variant-numeric:tabular-nums;overflow-wrap:anywhere;", "{value}" }
                            }
                        }
                        if let Some(note) = basis_note(&rec) { span { "data-ff-note": "", style: "font-size:var(--gs-text-sm);", "{note}" } }
                        if let Some(e) = rec["error"].as_str() { span { style: "font-size:var(--gs-text-sm);", "{e}" } }
                        if rec["state"] == "finished" {
                            div { class: "gs-btn-row", style: "justify-content:flex-start;",
                                button { r#type: "button", class: "gs-btn", "data-ff-flight-open": "{rec_id}", onclick: move |_| *OPEN_FF_FLIGHT.write() = Some(rec_id.clone()), "Show FlightForge result" }
                            }
                        }
                    }
                }
            }
            if may_edit && !running {
                if let Some(reason) = fly_reason {
                    span { class: "gs-disabled-reason", style: "font-size:var(--gs-text-sm);", "{reason}" }
                } else {
                    if let Some(reason) = coupled_reason {
                        span { "data-ff-fallback": "", style: "font-size:var(--gs-text-sm);", "This FlightForge flies the run's pad thrust curve, not the motor burnt in flight. {reason}" }
                    }
                    div { class: "gs-btn-row", style: "justify-content:flex-start;",
                        button { r#type: "button", class: "gs-btn", "data-ff-fly": "{run_id}", onclick: fly, "Fly in FlightForge" }
                    }
                }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;font-size:var(--gs-text-sm);", "{text}" }
            }
        }
    }
}

/// Thrust in flight and at the pad over the last burn, in the viewer's units.
pub(crate) fn thrust_lines(curves: &Value, units: Units) -> Vec<SimLine> {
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
                    .filter_map(|(v, t)| Some([(*t)?, units.force(sr::f(v)?)]))
                    .collect()
            })
            .unwrap_or_default(),
        color: color.to_owned(),
        dashed,
    };
    vec![
        line("flight_thrust_n", "In flight", sr::RUN_COLORS[0], false),
        line("pad_thrust_n", "At the pad", sr::RUN_COLORS[2], true),
    ]
    .into_iter()
    .filter(|l| l.points.len() > 1)
    .collect()
}

fn x_range(lines: &[SimLine]) -> (f64, f64) {
    let end = lines
        .iter()
        .flat_map(|l| l.points.iter().map(|p| p[0]))
        .fold(0.0_f64, f64::max);
    (0.0, end.max(1.0))
}

/// "640 m at 54° from the pad".
pub(crate) fn landing_text(landing: &Value, units: Units) -> Option<String> {
    let d = sr::f(&landing["distance_m"])?;
    let b = sr::f(&landing["bearing_deg"])?;
    Some(format!("{} at {b:.0}° from the pad", units.dist_text(d)))
}

/// FlightForge's own result, card by card as its Flight page shows them:
/// Flight numbers (its figures, with its units), the landing, the target's
/// answer, Weather flown and the Inputs the station sent.
pub(crate) fn result_sections(
    rec: &Value,
    units: Units,
) -> Vec<(&'static str, Vec<(String, String)>)> {
    let r = &rec["result"];
    let mut out = Vec::new();
    let mut numbers: Vec<(String, String)> = r["figures"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let v = sr::f(&f["value"])?;
                    let unit = f["unit"].as_str().unwrap_or("");
                    let text = if v.abs() >= 100.0 {
                        crate::telemetry_dashboard::number_text::grouped(v, 0)
                    } else {
                        format!("{v:.2}")
                    };
                    Some((
                        f["label"].as_str()?.to_owned(),
                        format!("{text} {unit}").trim().to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(l) = landing_text(&r["landing"], units) {
        numbers.push(("Landing".into(), l));
    }
    if !numbers.is_empty() {
        out.push(("Flight numbers", numbers));
    }
    let a = &r["answer"];
    if a.is_object() {
        let mut rows = Vec::new();
        if let Some(kg) = sr::f(&a["oxidizer_mass_kg"]) {
            rows.push(("N2O".into(), units.mass_text(kg)));
        }
        rows.push((
            "Nitrogen".into(),
            sr::f(&a["nitrogen_to_psig"]).map_or("None".into(), |p| {
                format!(
                    "{} psig",
                    crate::telemetry_dashboard::number_text::grouped(p, 0)
                )
            }),
        ));
        if let Some(c) = sr::f(&a["tank_temperature_c"]) {
            rows.push(("Tank".into(), format!("{c:.1} °C")));
        }
        if let Some(m) = sr::f(&a["apogee_agl_m"]) {
            rows.push(("Apogee".into(), units.alt_text(m)));
        }
        if a["within_tolerance"] == false {
            rows.push(("Within tolerance".into(), "No".into()));
        }
        out.push(("Answer", rows));
    }
    let w = &r["weather"];
    if w.is_object() {
        let mut rows = Vec::new();
        if let (Some(s), Some(d)) = (sr::f(&w["surface_wind_m_s"]), sr::f(&w["wind_from_deg"])) {
            rows.push(("Wind at 10 m".into(), format!("{s:.1} m/s from {d:.0}°")));
        }
        if let Some(t) = sr::f(&w["temperature_c"]) {
            rows.push(("Air temperature".into(), format!("{t:.1} °C")));
        }
        if let Some(pa) = sr::f(&w["pressure_pa"]) {
            rows.push(("Air pressure".into(), format!("{:.2} psia", pa / 6_894.757)));
        }
        if let Some(m) = w["wind_model"].as_str() {
            rows.push(("Wind model".into(), m.replace('_', " ")));
        }
        if !rows.is_empty() {
            out.push(("Weather flown", rows));
        }
    }
    let q = &rec["request"];
    if q.is_object() {
        let mut rows = vec![(
            "Thrust from".into(),
            if q["thrust_from"] == "saved_run" {
                "Saved run"
            } else {
                "Motor package"
            }
            .to_owned(),
        )];
        if let Some(l) = q["weather_label"].as_str() {
            rows.push(("Weather".into(), l.to_owned()));
        }
        if let Some(v) = sr::f(&q["vehicle"]["cd_scale"]) {
            rows.push(("Drag scale".into(), format!("{v:.3}")));
        }
        if let Some(v) = sr::f(&q["vehicle"]["dry_mass_kg"]) {
            rows.push(("Dry mass".into(), units.mass_text(v)));
        }
        if q["refined_vehicle"] == "refined" {
            rows.push(("Vehicle".into(), "Refined".into()));
        }
        if let Some(n) = q["nozzle_flow"].as_str() {
            rows.push(("Nozzle flow".into(), n.to_owned()));
        }
        out.push(("Inputs", rows));
    }
    out
}

/// FlightForge's notes: information only, shown plainly (not as warnings).
pub(crate) fn notes_of(rec: &Value) -> Vec<String> {
    rec["result"]["notes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|n| n.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// One FlightForge flight's result: figures, the thrust in flight against
/// the pad's, each pass and the warnings.
#[component]
pub(crate) fn FfFlightDetail(theme: ThemeConfig, id: String, units: Units) -> Element {
    let path = format!("{FLIGHTS_PATH}/{}", super::sim_compare_view::id_text(&id));
    let doc = use_station_json(move || Some(path.clone()), |r| r.runs);
    let body = match doc.read().as_ref().and_then(|d| d.as_ref()) {
        None => rsx! { p { role: "status", class: "gs-lead", "Reading the FlightForge result…" } },
        Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "{refused(e)}" } },
        Some(Ok(rec)) => {
            let lines = thrust_lines(&rec["result"]["curves"], units);
            let range = x_range(&lines);
            let tries = rec["result"]["coupled"]["tries"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let warnings: Vec<String> = rec["result"]["warnings"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|w| w.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            rsx! {
                div { class: "gs26-sim-tiles",
                    for (label, value) in flight_figures(rec, units) {
                        {tile(label, value, label)}
                    }
                }
                if let Some(note) = basis_note(rec) { p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{note}" } }
                div { style: "display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,26ch),1fr));gap:var(--gs-space-2);min-width:0;",
                    for (section_key, (title, rows)) in crate::telemetry_dashboard::list_keys::keyed(result_sections(rec, units), |s: &(&'static str, Vec<(String, String)>)| s.0.to_string()) {
                        div { key: "{section_key}", class: "gs-card", "data-ff-section": "{title}", style: "display:grid;gap:4px;min-width:0;",
                            h5 { style: "margin:0;", "{title}" }
                            dl { style: "display:grid;grid-template-columns:auto 1fr;gap:2px var(--gs-space-2);margin:0;font-size:var(--gs-text-sm);",
                                for (label, value) in rows {
                                    dt { style: "color:var(--gs-text-muted);overflow-wrap:anywhere;", "{label}" }
                                    dd { style: "margin:0;font-variant-numeric:tabular-nums;overflow-wrap:anywhere;", "{value}" }
                                }
                            }
                        }
                    }
                }
                for note in notes_of(rec) { p { class: "gs-lead", "data-ff-flight-note": "", style: "margin:0;font-size:var(--gs-text-sm);", "{note}" } }
                if !lines.is_empty() {
                    SimChart { title: "Thrust".to_string(), unit: units.force_unit().to_string(), x_label: "Time from ignition".to_string(),
                        x_unit: "s".to_string(), x_range: range, lines, theme: theme.clone() }
                }
                if !tries.is_empty() {
                    table { class: "gs26-sim-diff", "data-ff-tries": "",
                        thead { tr { th { "Pass" } th { "Apogee" } th { "Impulse" } } }
                        tbody {
                            for (pass_key, t) in crate::telemetry_dashboard::list_keys::keyed(tries, |t: &Value| t["pass"].to_string()) {
                                tr { key: "{pass_key}",
                                    td { "{t[\"pass\"]}" }
                                    td { {sr::f(&t["apogee_agl_m"]).map(|m| units.alt_text(m)).unwrap_or_default()} }
                                    td { {sr::f(&t["impulse_ns"]).map(|i| units.impulse_text(i)).unwrap_or_default()} }
                                }
                            }
                        }
                    }
                }
                for (warning_key, w) in crate::telemetry_dashboard::list_keys::keyed(warnings, |w: &String| w.clone()) {
                    p { key: "{warning_key}", class: "gs-notice gs-notice--warn", style: "margin:0;", "{w}" }
                }
            }
        }
    };
    rsx! {
        section { class: "gs-card", "data-ff-flight-detail": "{id}", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;",
                h4 { style: "margin:0;", "FlightForge result" }
                {super::sim_run_view::sim_badge(&theme)}
                button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-ff-flight-close": "", onclick: move |_| *OPEN_FF_FLIGHT.write() = None, "Close" }
            }
            {body}
        }
    }
}

/// "5,000 N·s → 5,050 N·s (measured 5,000 N·s)" from a motor refine's comparison.
pub(crate) fn comparison_text(result: &Value, units: Units) -> Option<String> {
    let c = &result["comparison"];
    let before = sr::f(&c["before"]["impulse_ns"])?;
    let after = sr::f(&c["after"]["impulse_ns"])?;
    let mut out = format!(
        "Impulse {} → {}",
        units.impulse_text(before),
        units.impulse_text(after)
    );
    if let Some(m) = sr::f(&c["measured"]["impulse_ns"]) {
        out.push_str(&format!(" (fire {})", units.impulse_text(m)));
    }
    Some(out)
}

/// The typed factors as a request body: only the filled, positive numbers.
pub(crate) fn typed_values(factors: &[(String, String)]) -> Result<Value, String> {
    let mut out = serde_json::Map::new();
    for (id, text) in factors {
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        match t.parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => {
                out.insert(id.clone(), json!(v));
            }
            _ => return Err(format!("{id}: type a number above 0.")),
        }
    }
    if out.is_empty() {
        return Err("Type at least one factor.".into());
    }
    Ok(Value::Object(out))
}

/// Refine › Motor by hand.
#[component]
pub(crate) fn MotorByHand(units: Units) -> Element {
    let may_edit = crate::auth::can_view_actions();
    let doc = use_station_json(|| Some(MOTOR_PATH.to_owned()), |r| r.refined);
    let worker = use_station_json(|| Some(WORKER_PATH.to_owned()), |r| r.refined);
    let mut motor = use_signal(String::new);
    let mut typed = use_signal(Vec::<(String, String)>::new);
    let mut message = use_signal(|| None::<(bool, String)>);
    let reason = ok_doc(&worker)
        .map(|w| feature_reason(&w, "manual_motor_refine"))
        .unwrap_or(Some("Reading FlightForge on the station…".into()));
    let d = ok_doc(&doc).unwrap_or(Value::Null);
    let motors: Vec<String> = d["motors"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let factors: Vec<(String, String)> = d["factors"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    Some((
                        f["id"].as_str()?.to_owned(),
                        f["label"].as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let records = d["records"].as_array().cloned().unwrap_or_default();
    let chosen = if motor().is_empty() {
        motors.first().cloned().unwrap_or_default()
    } else {
        motor()
    };
    let text_of = move |id: &str| {
        typed
            .read()
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let burn_motor = chosen.clone();
    let burn = move |_| {
        let values = match typed_values(&typed.read()) {
            Ok(v) => v,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let work = super::station_settings_request::post_captured::<_, Value>(
            MOTOR_PATH,
            &json!({"motor": burn_motor, "values": values}),
            owner(),
        );
        message.set(None);
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Burning. The comparison appears here.".into()),
                Err(e) => (false, format!("Not started: {}", super::igt::refusal(&e))),
            }));
        });
    };
    rsx! {
        section { class: "gs-card", "data-sim-motor-by-hand": "", style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h4 { style: "margin:0;", "Motor by hand" }
            p { class: "gs-lead", style: "margin:0;", "Burn a motor with factors you type and compare it with its newest accepted fire. Nothing changes the motor or a run." }
            if may_edit {
                if let Some(r) = reason {
                    p { class: "gs-disabled-reason", "data-sim-motor-unavailable": "", "{r}" }
                } else if motors.is_empty() {
                    p { class: "gs-empty", "The station's FlightForge offers no motors." }
                } else {
                    if motors.len() > 3 {
                        label { style: "display:grid;gap:2px;max-width:20rem;",
                            span { "Motor" }
                            select { "data-sim-motor-select": "", value: "{chosen}",
                                onchange: move |e| motor.set(e.value()),
                                for (option_key, m) in crate::telemetry_dashboard::list_keys::keyed(motors.clone(), |m: &String| m.clone()) { option { key: "{option_key}", value: "{m}", "{m}" } }
                            }
                        }
                    } else {
                        div { class: "gs-btn-row", role: "group", "aria-label": "Motor", style: "justify-content:flex-start;",
                            for (chip_key, m) in crate::telemetry_dashboard::list_keys::keyed(motors.clone(), |m: &String| m.clone()) {
                                {
                                    let on = m == chosen;
                                    let pick = m.clone();
                                    rsx! { button { key: "{chip_key}", r#type: "button", class: "gs-btn", "aria-pressed": if on { "true" } else { "false" }, "data-sim-motor-chip": "{m}", onclick: move |_| motor.set(pick.clone()), "{m}" } }
                                }
                            }
                        }
                    }
                    div { class: "gs26-sim-tiles",
                        for (factor_key, (id, label)) in crate::telemetry_dashboard::list_keys::keyed(factors.clone(), |f: &(String, String)| f.0.clone()) {
                            {
                                let key = id.clone();
                                let value = text_of(&id);
                                rsx! {
                                    label { key: "{factor_key}", style: "display:grid;gap:2px;min-width:0;",
                                        span { style: "font-size:var(--gs-text-sm);", "{label}" }
                                        input { r#type: "number", step: "any", min: "0", inputmode: "decimal", "data-sim-motor-factor": "{id}", style: "width:12ch;",
                                            placeholder: "Motor's own", value: "{value}",
                                            oninput: move |e| {
                                                let mut t = typed.write();
                                                t.retain(|(k, _)| k != &key);
                                                t.push((key.clone(), e.value()));
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "gs-btn-row", style: "justify-content:flex-start;",
                        button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-motor-burn": "", onclick: burn, "Burn" }
                    }
                }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
            match doc.read().as_ref().and_then(|d| d.as_ref()) {
                None => rsx! { p { role: "status", class: "gs-lead", "Reading the motor burns…" } },
                Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "{refused(e)}" } },
                Some(Ok(_)) if records.is_empty() => rsx! { p { class: "gs-empty", "No motor burns by hand yet." } },
                Some(Ok(_)) => rsx! {
                    div { class: "gs26-sim-card-grid", "data-sim-motor-records": "",
                        for (r_key, r) in crate::telemetry_dashboard::list_keys::keyed(records.clone(), |r: &Value| r["id"].as_str().unwrap_or_default().to_owned()) {
                            {
                                let (badge, words) = state_badge(r["state"].as_str().unwrap_or(""));
                                let values: Vec<String> = r["values"].as_object().map(|o| o.iter().map(|(k, v)| format!("{k} {}", v)).collect()).unwrap_or_default();
                                rsx! {
                                    article { key: "{r_key}", class: "gs-card", "data-sim-motor-record": "{r[\"id\"].as_str().unwrap_or_default()}", style: "display:grid;gap:4px;min-width:0;align-content:start;",
                                        span { style: "font-size:var(--gs-text-sm);color:var(--gs-text-muted);", "{super::recording_store_view::utc_label(r[\"created_ms\"].as_i64().unwrap_or(0))}" }
                                        div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;min-width:0;",
                                            strong { style: "min-width:0;overflow-wrap:anywhere;", "{r[\"motor\"].as_str().unwrap_or(\"Motor\")}" }
                                            span { class: "{badge}", "{words}" }
                                        }
                                        span { style: "font-size:var(--gs-text-sm);overflow-wrap:anywhere;", "{values.join(\", \")}" }
                                        if let Some(t) = comparison_text(&r["result"], units) { span { style: "font-size:var(--gs-text-sm);", "{t}" } }
                                        if let Some(e) = r["error"].as_str() { span { style: "font-size:var(--gs-text-sm);", "{e}" } }
                                    }
                                }
                            }
                        }
                    }
                },
            }
        }
    }
}

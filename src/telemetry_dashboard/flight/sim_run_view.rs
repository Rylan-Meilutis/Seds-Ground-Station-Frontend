//! The Simulator's runs: run a simulation on the station, watch its progress,
//! see its results (figures, checks, charts on one time axis, the landing
//! area and side profile), compare runs, and keep them (rename, note, pin,
//! delete, export, import, retention). Every run is labelled SIMULATION; Run
//! is off, with the station's reason, on a station flying real hardware.
use super::layout::ThemeConfig;
use super::sim_charts::{LandingMap, SideProfile, SimChart, SimLine};
use super::sim_run_form::{self as form, Form};
use super::sim_runs::{self as sr, Units, f};
use crate::telemetry_dashboard::saved_data_delete::{self as deletion, Kind};
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde_json::{Value, json};

/// The run in progress, for the floating notice (id, name, progress, stage).
pub(crate) static RUNNING: GlobalSignal<Option<(String, String, f64, String)>> =
    Signal::global(|| None);
/// A run to open (the progress card's "Open result").
pub(crate) static OPEN_RUN: GlobalSignal<Option<String>> = Signal::global(|| None);

const MAX_BUNDLE_BYTES: usize = 192 << 20;

/// A fresh owner for each action (the station and session of now): a run
/// started after a reconnect is never refused as from a retired view.
fn owner() -> Result<std::rc::Rc<super::recording_download::ExportOwner>, String> {
    super::recording_download::ExportOwner::capture_ordinary_selected(|| true)
}

/// The SIMULATION badge (the HTFP SIMULATED style: dashed warning border).
pub(crate) fn sim_badge(theme: &ThemeConfig) -> Element {
    rsx! { span { class: "gs26-sim-badge", "data-sim-label": "", style: "font-weight:800;padding:1px 6px;border-radius:6px;border:1px dashed {theme.warning_border};color:{theme.warning_text};white-space:nowrap;", "{sr::LABEL}" } }
}

fn tile(label: &str, value: String, test: &str) -> Element {
    rsx! { div { class: "gs26-sim-figure", "data-sim-stat": "{test}", span { "{label}" } strong { "{value}" } } }
}

fn when(ms: i64) -> String {
    super::recording_store_view::utc_label(ms)
}

/// The figures of one run, in the viewer's units.
fn stat_tiles(run: &Value, units: Units) -> Vec<(String, String, &'static str)> {
    let s = &run["result"]["stats"];
    let mut out = Vec::new();
    let mut add = |label: &str, v: Option<String>, id: &'static str| {
        if let Some(v) = v {
            out.push((label.to_string(), v, id));
        }
    };
    if run["kind"] == "ground_test" {
        add(
            "Impulse",
            f(&s["impulse_ns"]).map(|v| units.impulse_text(v)),
            "impulse",
        );
        add(
            "Peak thrust",
            f(&s["peak_thrust_n"]).map(|v| format!("{:.0} {}", units.force(v), units.force_unit())),
            "peak-thrust",
        );
        add(
            "Burn time",
            f(&s["burn_s"]).map(|v| format!("{v:.2} s")),
            "burn",
        );
        add(
            "Peak tank pressure",
            f(&s["peak_tank_psi"]).map(|v| format!("{v:.0} psi")),
            "peak-tank",
        );
        add(
            "Peak chamber pressure",
            f(&s["peak_chamber_psi"]).map(|v| format!("{v:.0} psi")),
            "peak-chamber",
        );
        add(
            "N₂O used",
            f(&s["ox_used_kg"]).map(|v| units.mass_text(v)),
            "ox-used",
        );
        add("Isp", f(&s["isp_s"]).map(|v| format!("{v:.0} s")), "isp");
        let l = &run["result"]["link"];
        add(
            "Thrust batches filled",
            l["filled_batches"]
                .as_u64()
                .map(|n| format!("{n} of {}", l["batches"].as_u64().unwrap_or(0))),
            "filled",
        );
        return out;
    }
    add(
        "Apogee (AGL)",
        f(&s["apogee_m"]).map(|v| units.alt_text(v)),
        "apogee",
    );
    add(
        "Time to apogee",
        f(&s["time_to_apogee_s"]).map(|v| format!("{v:.1} s")),
        "time-to-apogee",
    );
    add(
        "Max velocity",
        f(&s["max_speed_mps"]).map(|v| units.speed_text(v)),
        "max-speed",
    );
    add(
        "Max Mach",
        f(&s["max_mach"]).map(|v| format!("{v:.2}")),
        "max-mach",
    );
    add(
        "Max acceleration",
        f(&s["max_accel_g"]).map(|v| format!("{v:.1} g")),
        "max-accel",
    );
    add(
        "Rail exit",
        f(&s["rail_exit_mps"]).map(|v| units.speed_text(v)),
        "rail-exit",
    );
    add(
        "Drogue",
        (|| {
            Some(format!(
                "{:.1} s · {}",
                f(&s["drogue"]["t_s"])?,
                units.alt_text(f(&s["drogue"]["altitude_m"])?)
            ))
        })(),
        "drogue",
    );
    add(
        "Main",
        (|| {
            Some(format!(
                "{:.1} s · {}",
                f(&s["main"]["t_s"])?,
                units.alt_text(f(&s["main"]["altitude_m"])?)
            ))
        })(),
        "main",
    );
    add(
        "Landing",
        f(&s["landing"]["t_s"]).map(|v| format!("{v:.0} s")),
        "landing",
    );
    add(
        "Landing distance",
        f(&s["landing"]["drift_m"]).map(|v| units.dist_text(v)),
        "drift",
    );
    add(
        "Drift bearing",
        f(&s["landing"]["drift_bearing_deg"])
            .map(|b| format!("{b:.0}° ({})", super::los_prediction::cardinal(b))),
        "bearing",
    );
    add(
        "Apogee 90 % (dispersion)",
        (|| {
            Some(format!(
                "{}–{}",
                units.alt_text(f(&s["apogee_band_m"]["p05"])?),
                units.alt_text(f(&s["apogee_band_m"]["p95"])?)
            ))
        })(),
        "apogee-band",
    );
    out
}

/// The time charts of runs: altitude, velocity, acceleration, thrust and the
/// tank, on one time axis; a single run shows its phases and events.
fn time_charts(runs: &[Value], units: Units, theme: &ThemeConfig) -> Element {
    let single = runs.len() == 1;
    let span = sr::time_span(runs);
    let ground = runs.iter().all(|r| r["kind"] == "ground_test");
    let (bands, markers): (Vec<(f64, f64, String)>, Vec<(f64, String)>) = if single {
        (
            sr::phases(&runs[0]),
            // Ignition and rail exit sit on liftoff: left out so the labels stay apart.
            sr::events(&runs[0])
                .into_iter()
                .filter(|e| !matches!(e.2.as_str(), "ignition" | "rail_exit"))
                .map(|e| (e.0, e.1))
                .collect(),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let line = |i: usize,
                run: &Value,
                key: &str,
                scale: &dyn Fn(f64) -> f64,
                label: &str,
                color: &str,
                dashed: bool| SimLine {
        label: if single {
            label.to_string()
        } else {
            format!("{} {label}", run["name"].as_str().unwrap_or(""))
        },
        points: sr::series(run, key, scale),
        color: if single {
            color.to_string()
        } else {
            sr::RUN_COLORS[i % sr::RUN_COLORS.len()].to_string()
        },
        dashed,
    };
    let mut charts: Vec<(String, String, Vec<SimLine>)> = Vec::new();
    let alt = |m: f64| units.alt(m);
    let spd = |v: f64| units.speed(v);
    let force = |n: f64| units.force(n);
    let same = |v: f64| v;
    if !ground {
        charts.push((
            "Altitude (AGL)".into(),
            units.alt_unit().into(),
            runs.iter()
                .enumerate()
                .map(|(i, r)| {
                    line(
                        i,
                        r,
                        "altitude_m",
                        &alt,
                        "altitude",
                        &theme.info_accent,
                        false,
                    )
                })
                .collect(),
        ));
        let mut v: Vec<SimLine> = runs
            .iter()
            .enumerate()
            .map(|(i, r)| line(i, r, "speed_mps", &spd, "speed", &theme.success_text, false))
            .collect();
        if single {
            v.push(line(
                0,
                &runs[0],
                "vertical_mps",
                &spd,
                "vertical",
                &theme.warning_text,
                true,
            ));
        }
        charts.push(("Velocity".into(), units.speed_unit().into(), v));
        let accel = |a: f64| if units.metric { a } else { a / 0.3048 };
        charts.push((
            "Acceleration".into(),
            units.accel_unit().into(),
            runs.iter()
                .enumerate()
                .map(|(i, r)| {
                    line(
                        i,
                        r,
                        "accel_mps2",
                        &accel,
                        "acceleration",
                        &theme.error_text,
                        false,
                    )
                })
                .collect(),
        ));
    }
    charts.push((
        "Thrust".into(),
        units.force_unit().into(),
        runs.iter()
            .enumerate()
            .map(|(i, r)| {
                line(
                    i,
                    r,
                    "thrust_n",
                    &force,
                    "thrust",
                    &theme.info_accent,
                    false,
                )
            })
            .collect(),
    ));
    charts.push((
        "Tank pressure".into(),
        "psi".into(),
        runs.iter()
            .enumerate()
            .map(|(i, r)| line(i, r, "tank_psi", &same, "tank", &theme.success_text, false))
            .collect(),
    ));
    if ground {
        charts.push((
            "Chamber pressure".into(),
            "psi".into(),
            runs.iter()
                .enumerate()
                .map(|(i, r)| {
                    line(
                        i,
                        r,
                        "chamber_psi",
                        &same,
                        "chamber",
                        &theme.error_text,
                        false,
                    )
                })
                .collect(),
        ));
    }
    let mass = |kg: f64| if units.metric { kg } else { kg * 2.204_623 };
    charts.push((
        "N₂O mass".into(),
        if units.metric {
            "kg".into()
        } else {
            "lb".into()
        },
        runs.iter()
            .enumerate()
            .map(|(i, r)| line(i, r, "n2o_kg", &mass, "N₂O", &theme.warning_text, false))
            .collect(),
    ));
    rsx! {
        div { class: "gs26-sim-charts", "data-sim-charts": "",
            for (title, unit, lines) in charts {
                SimChart { key: "{title}", title: title.clone(), unit, x_label: "Time from ignition".to_string(), x_unit: "s".to_string(),
                    x_range: (0.0, span), lines, bands: bands.clone(), markers: markers.clone(),
                    empty_text: if title.contains("Tank") || title.contains("N₂O") || title.contains("Chamber") { "Not modelled by this motor model (thrust only).".to_string() } else { String::new() },
                    theme: theme.clone() }
            }
        }
    }
}

/// The nominal profile the apogee planner flies, from the station's live
/// predictor (`targets.output.targets.flight.trajectory`) and its target.
fn planned_profile() -> Option<(Value, Option<f64>)> {
    let status = super::simulator_page::STATUS.read().clone()?;
    let t = &status["targets"]["output"]["targets"];
    let trajectory = t["flight"]["trajectory"]["points"].clone();
    trajectory
        .is_array()
        .then(|| (trajectory, f(&t["target_apogee_m"])))
}

fn link_text(run: &Value) -> Vec<String> {
    let l = &run["result"]["link"];
    let mut out = Vec::new();
    let loss = f(&l["loss_pct"]).unwrap_or(0.0);
    if run["kind"] == "ground_test" {
        out.push(format!(
            "Thrust stream at {loss:.0} % radio loss each way: {} of {} frames delivered, {} of {} batches filled from the predicted curve{}.",
            l["frames_delivered"].as_u64().unwrap_or(0),
            l["frames_sent"].as_u64().unwrap_or(0),
            l["filled_batches"].as_u64().unwrap_or(0),
            l["batches"].as_u64().unwrap_or(0),
            if l["fell_back"] == true { "; the FC fell back to the predicted curve for the rest of the flight" } else { "" }
        ));
    } else {
        out.push(format!(
            "Downlink at {loss:.0} % loss: {} of {} GPS fixes received ({:.0} %), longest gap {:.1} s.",
            l["received"].as_u64().unwrap_or(0),
            l["sent"].as_u64().unwrap_or(0),
            f(&l["received_fraction"]).unwrap_or(0.0) * 100.0,
            f(&l["longest_gap_s"]).unwrap_or(0.0)
        ));
    }
    if let Some(cut) = f(&l["cut_s"]) {
        out.push(format!("Radio cut at {cut:.1} s after ignition."));
    }
    let los = &l["los"];
    if let Some(err) = f(&los["error_m"]) {
        out.push(format!(
            "{}: from the fix at {:.1} s it puts the landing {err:.0} m from the simulated one ({}).",
            los["label"].as_str().unwrap_or("Loss-of-signal estimate"),
            f(&los["last_fix_s"]).unwrap_or(0.0),
            if los["landing_inside"] == true { "inside its 95 % area" } else { "outside its 95 % area" }
        ));
    }
    out
}

/// One run's results.
#[component]
fn RunResult(
    run: Value,
    circle_m: Option<f64>,
    theme: ThemeConfig,
    units: Units,
    actions: Element,
) -> Element {
    let status = run["status"].as_str().unwrap_or("").to_string();
    let id = run["id"].as_str().unwrap_or("").to_string();
    let tiles = stat_tiles(&run, units);
    let checks: Vec<Value> = run["result"]["checks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let warnings: Vec<String> = run["result"]["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w.as_str().map(str::to_owned))
        .collect();
    let flight = run["kind"] == "flight";
    let runs = vec![run.clone()];
    rsx! {
        article { class: "gs-card gs26-sim-result", "data-sim-result": "{id}", "data-sim-status": "{status}", style: "display:grid;gap:10px;min-width:0;",
            header { style: "display:grid;gap:4px;",
                div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                    {sim_badge(&theme)}
                    h3 { style: "margin:0;flex:1;min-width:0;overflow-wrap:anywhere;", "{run[\"name\"].as_str().unwrap_or(\"\")}" }
                }
                p { style: "margin:0;font-size:12px;color:{theme.text_muted};",
                    "{sr::kind_label(run[\"kind\"].as_str().unwrap_or(\"\"))} · {when(run[\"created_ms\"].as_i64().unwrap_or(0))}"
                    if let Some(by) = run["created_by"].as_str() { " · {by}" }
                    if run["imported"] == true { " · imported" }
                }
                if let Some(s) = run["inputs_summary"].as_str().filter(|s| !s.is_empty()) {
                    p { "data-sim-inputs-summary": "", style: "margin:0;font-size:13px;", "{s}" }
                }
                if let Some(m) = sr::made_by(&run["motor_provider"]) { p { "data-sim-made-by": "", style: "margin:0;font-size:12px;color:{theme.text_muted};overflow-wrap:anywhere;", "{m}" } }
                if let Some(n) = run["note"].as_str().filter(|n| !n.is_empty()) {
                    p { "data-sim-note": "", style: "margin:0;font-size:13px;font-style:italic;", "{n}" }
                }
                {actions}
            }
            if status == "failed" || status == "stopped" {
                p { class: "gs-notice gs-notice--warn", role: "status", style: "margin:0;", "{run[\"error\"].as_str().unwrap_or(\"The run did not finish.\")}" }
            }
            if status == "done" {
                div { class: "gs26-sim-figures", "data-sim-stats": "",
                    for (label, value, test) in tiles { {tile(&label, value, test)} }
                }
                if !checks.is_empty() {
                    ul { "data-sim-checks": "", style: "list-style:none;margin:0;padding:0;display:grid;gap:4px;",
                        for c in checks {
                            li { key: "{c[\"id\"].as_str().unwrap_or(\"\")}", "data-sim-check": "{c[\"id\"].as_str().unwrap_or(\"\")}", "data-sim-pass": if c["pass"] == true { "true" } else { "false" },
                                style: "display:flex;gap:6px;align-items:baseline;font-size:13px;",
                                span { class: if c["pass"] == true { "gs-badge gs-badge--ok" } else { "gs-badge gs-badge--warn" }, if c["pass"] == true { "Pass" } else { "Fail" } }
                                span { strong { "{c[\"label\"].as_str().unwrap_or(\"\")}" } " — {c[\"detail\"].as_str().unwrap_or(\"\")}" }
                            }
                        }
                    }
                }
                {time_charts(&runs, units, &theme)}
                div { "data-sim-link": "", style: "display:grid;gap:2px;font-size:13px;",
                    for (i, t) in link_text(&run).into_iter().enumerate() { p { key: "{i}", style: "margin:0;", "{t}" } }
                }
                if flight {
                    div { class: "gs26-sim-views",
                        LandingMap { runs: runs.clone(), circle_m, theme: theme.clone(), units }
                        SideProfile { runs: runs.clone(), planned: planned_profile(), theme: theme.clone(), units }
                    }
                }
                if !warnings.is_empty() {
                    ul { "data-sim-warnings": "", style: "margin:0;padding-left:18px;font-size:12px;color:{theme.warning_text};",
                        for (i, w) in warnings.iter().enumerate() { li { key: "{i}", "{w}" } }
                    }
                }
            }
        }
    }
}

/// Two or more runs overlaid: the charts, the landing area, the side profile
/// and their figures side by side.
#[component]
fn Compare(
    runs: Vec<Value>,
    circle_m: Option<f64>,
    theme: ThemeConfig,
    units: Units,
    on_close: EventHandler<()>,
) -> Element {
    let flights: Vec<Value> = runs
        .iter()
        .filter(|r| r["kind"] == "flight")
        .cloned()
        .collect();
    let run_names: Vec<String> = runs
        .iter()
        .map(|r| r["name"].as_str().unwrap_or("").to_string())
        .collect();
    let rows: Vec<(String, Vec<String>)> = {
        let all: Vec<Vec<(String, String, &'static str)>> =
            runs.iter().map(|r| stat_tiles(r, units)).collect();
        let mut labels: Vec<String> = Vec::new();
        for t in all.iter().flatten() {
            if !labels.contains(&t.0) {
                labels.push(t.0.clone());
            }
        }
        labels
            .into_iter()
            .map(|l| {
                let vals = all
                    .iter()
                    .map(|ts| {
                        ts.iter()
                            .find(|t| t.0 == l)
                            .map(|t| t.1.clone())
                            .unwrap_or_else(|| "—".into())
                    })
                    .collect();
                (l, vals)
            })
            .collect()
    };
    rsx! {
        section { class: "gs-card gs26-sim-compare", "data-sim-compare-view": "{runs.len()}", style: "display:grid;gap:10px;min-width:0;",
            div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                {sim_badge(&theme)}
                h3 { style: "margin:0;flex:1;", "Compare {runs.len()} runs" }
                button { r#type: "button", class: "gs-btn", "data-sim-compare-close": "", onclick: move |_| on_close.call(()), "Close" }
            }
            // One card per figure, one line per run (its colour, name and value):
            // nothing to scroll sideways on a phone.
            ul { class: "gs26-sim-input-list", "data-sim-compare-table": "{runs.len()}",
                for (label, vals) in rows {
                    li { key: "{label}", class: "gs26-sim-input", "data-sim-compare-row": "{label}",
                        span { class: "gs26-sim-input-name", style: "font-weight:700;", "{label}" }
                        for (i, v) in vals.into_iter().enumerate() {
                            div { key: "{i}", class: "gs26-sim-input-line",
                                span { class: "gs26-sim-input-name", style: "font-size:12px;color:{theme.text_muted};",
                                    span { style: "display:inline-block;width:12px;height:3px;background:{sr::RUN_COLORS[i % sr::RUN_COLORS.len()]};margin-right:4px;vertical-align:middle;" }
                                    "{run_names[i]}" }
                                span { class: "gs26-sim-input-value", "{super::simulator_page::keep_units(&v)}" }
                            }
                        }
                    }
                }
            }
            {time_charts(&runs, units, &theme)}
            if !flights.is_empty() {
                div { class: "gs26-sim-views",
                    LandingMap { runs: flights.clone(), circle_m, theme: theme.clone(), units }
                    SideProfile { runs: flights.clone(), planned: planned_profile(), theme: theme.clone(), units }
                }
            }
        }
    }
}

/// The page's runs: the form, the selected run's results or a comparison,
/// and the list.
#[component]
pub(in crate::telemetry_dashboard) fn SimRuns(theme: ThemeConfig) -> Element {
    let mut catalog = use_signal(|| None::<Result<Value, String>>);
    let mut list = use_signal(|| None::<Result<Value, String>>);
    let mut opened = use_signal(|| None::<Value>);
    let mut compared = use_signal(Vec::<Value>::new);
    let mut picked = use_signal(Vec::<String>::new);
    let mut draft = use_signal(|| None::<Form>);
    let mut message = use_signal(|| None::<(bool, String)>);
    let mut busy = use_signal(|| false);
    let mut revision = use_signal(|| 0u64);
    let mut query = use_signal(String::new);
    let mut kind_filter = use_signal(|| "all".to_string());
    let mut sort = use_signal(|| "newest".to_string());
    let removal = deletion::use_controls(Kind::SimRun);
    let mut editing = use_signal(|| None::<(String, String, String)>);
    let mut preset_name = use_signal(String::new);
    let mut retention = use_signal(|| None::<(String, String, String)>);
    let units = Units::of_user();
    let can_edit = crate::auth::can_view_actions();
    let router = use_hook(dioxus_router::try_router);

    // The catalog (the run gate can change with the station mode) and the list.
    use_future(move || async move {
        let (mut n, mut marker) = (0u64, None);
        loop {
            if n % 15 == 0 {
                let c =
                    super::simulator_read_status::read_object(sr::CATALOG_PATH, "catalog").await;
                catalog.set(Some(c));
            }
            let current = *revision.peek();
            let l = super::simulator_read_status::read_saved_list(sr::RUNS_PATH).await;
            let running = l.as_ref().ok().and_then(|v| {
                let id = v["running"].as_str()?.to_string();
                let row = v["runs"]
                    .as_array()?
                    .iter()
                    .find(|r| r["id"] == id.as_str())?
                    .clone();
                Some((
                    id,
                    row["name"].as_str().unwrap_or("").to_string(),
                    f(&row["progress"]).unwrap_or(0.0),
                    row["stage"].as_str().unwrap_or("").to_string(),
                ))
            });
            // A run just finished: its results are read again.
            let finished = RUNNING
                .peek()
                .as_ref()
                .map(|r| r.0.clone())
                .filter(|id| running.as_ref().is_none_or(|r| &r.0 != id));
            if *RUNNING.peek() != running {
                *RUNNING.write() = running.clone();
            }
            list.set(Some(l));
            // No signal borrow is held across the read.
            let reread = finished.filter(|id| {
                opened
                    .peek()
                    .as_ref()
                    .is_some_and(|o| o["id"] == id.as_str())
            });
            if let Some(id) = reread {
                let doc = super::http_get_json::<Value>(&sr::run_path(&id)).await;
                if let Ok(doc) = doc {
                    opened.set(Some(doc));
                }
            }
            if super::sim_progress::supported() {
                // Pushed: read again when the runs change, at most once a second.
                marker = super::sim_progress::until_runs_change(marker).await;
                if running.is_some() {
                    sleep_ms(1000).await;
                }
            } else {
                let wait = if running.is_some() { 4 } else { 20 };
                for _ in 0..wait {
                    sleep_ms(250).await;
                    if *revision.peek() != current {
                        break;
                    }
                }
            }
            n += 1;
        }
    });

    let with_review = move |content: Element| {
        rsx! {
            {content}
            deletion::ReviewDialog { controls: removal, on_finished: move |ids: Vec<String>| {
                if !ids.is_empty() {
                    let removed = |row: &Value| ids.iter().any(|id| row["id"].as_str() == Some(id.as_str()));
                    if opened.peek().as_ref().is_some_and(removed) {
                        opened.set(None);
                    }
                    picked.write().retain(|id| !ids.contains(id));
                    compared.write().retain(|row| !removed(row));
                }
                revision += 1;
            } }
        }
    };
    let Some(cat) = catalog.read().clone() else {
        return with_review(
            rsx! { section { class: "gs-card", "data-sim-runs": "loading", p { role: "status", style: "margin:0;", "Reading the station's simulator…" } } },
        );
    };
    let cat = match cat {
        Ok(c) => c,
        Err(reason) => {
            return with_review(
                rsx! { section { class: "gs-card", "data-sim-runs": "unavailable", style: "display:grid;gap:6px;",
                h3 { style: "margin:0;", "Run a simulation" }
                super::simulator_read_status::ReadNotice {reason} } },
            );
        }
    };
    if draft.peek().is_none() {
        draft.set(Some(Form::from_catalog(&cat)));
    }
    let fm = draft().unwrap_or_default();
    let (listing, list_error) = match list.read().as_ref() {
        Some(Ok(value)) => (value.clone(), None),
        Some(Err(reason)) => (Value::Null, Some(reason.clone())),
        None => (Value::Null, None),
    };
    let rows: Vec<Value> = listing["runs"].as_array().cloned().unwrap_or_default();
    let shown = sr::filter_rows(&rows, &query(), &kind_filter(), &sort());
    let circle = f(&listing["settings"]["landing_radius_m"])
        .or_else(|| f(&cat["settings"]["landing_radius_m"]));
    let running = RUNNING.read().clone();
    let allowed = cat["run"]["allowed"] == true;
    let refusal: Option<String> = if !allowed {
        Some(
            cat["run"]["reason"]
                .as_str()
                .unwrap_or("This station does not run simulations.")
                .to_string(),
        )
    } else if !can_edit {
        Some(
            "Running a simulation needs permission to send commands (operator or administrator)."
                .into(),
        )
    } else if running.is_some() {
        Some("A simulation is running: wait for it or stop it.".into())
    } else {
        None
    };
    let engines: Vec<Value> = cat["engines"].as_array().cloned().unwrap_or_default();
    let models: Vec<Value> = cat["motor_models"].as_array().cloned().unwrap_or_default();
    let presets: Vec<Value> = cat["presets"].as_array().cloned().unwrap_or_default();
    let (preset_id, preset_choices) = super::simulator_page::preset_choices(&presets, &fm.preset);
    let losses = form::loss_choices(&cat, &fm.radio_loss_pct);
    let model = models
        .iter()
        .find(|m| m["id"] == fm.motor_model.as_str())
        .cloned()
        .unwrap_or(Value::Null);
    let needs_curve = model["needs_curve"] == true;
    let mut set = move |edit: &dyn Fn(&mut Form)| {
        let mut next = draft.peek().clone().unwrap_or_default();
        edit(&mut next);
        draft.set(Some(next));
    };

    let open_run = move |id: String| {
        spawn(async move {
            match super::http_get_json::<Value>(&sr::run_path(&id)).await {
                Ok(doc) => {
                    compared.set(Vec::new());
                    opened.set(Some(doc));
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Cannot read the run: {}", super::igt::refusal(&e)),
                ))),
            }
        });
    };
    // A finished run opened from the progress card.
    use_effect(move || {
        if let Some(id) = OPEN_RUN.read().clone() {
            *OPEN_RUN.write() = None;
            open_run(id);
        }
    });
    let start = {
        let cat = cat.clone();
        move |_| {
            if busy() {
                return;
            }
            let request = match form::build(&draft.peek().clone().unwrap_or_default(), &cat) {
                Ok(r) => r,
                Err(e) => {
                    message.set(Some((false, e)));
                    return;
                }
            };
            let work = super::station_settings_request::post_captured::<_, Value>(
                sr::RUNS_PATH,
                &request,
                owner(),
            );
            busy.set(true);
            message.set(None);
            spawn(async move {
                let reply = work.await;
                busy.set(false);
                match reply {
                    Ok(row) => {
                        let id = row["id"].as_str().unwrap_or("").to_string();
                        *RUNNING.write() = Some((
                            id.clone(),
                            row["name"].as_str().unwrap_or("").to_string(),
                            0.0,
                            "Queued".into(),
                        ));
                        message.set(Some((
                            true,
                            format!(
                                "{} started: {}.",
                                sr::LABEL,
                                row["name"].as_str().unwrap_or("")
                            ),
                        )));
                        compared.set(Vec::new());
                        opened.set(Some(row));
                    }
                    Err(e) => message.set(Some((
                        false,
                        format!(
                            "The station did not start the run: {}",
                            super::igt::refusal(&e)
                        ),
                    ))),
                }
                revision += 1;
            });
        }
    };
    let stop = move |id: String| {
        let work = super::station_settings_request::post_captured::<_, Value>(
            &sr::run_export_path(&id, "stop"),
            &json!({}),
            owner(),
        );
        spawn(async move {
            match work.await {
                Ok(_) => message.set(Some((true, "Stopping the run.".into()))),
                Err(e) => message.set(Some((
                    false,
                    format!("Not stopped: {}", super::igt::refusal(&e)),
                ))),
            }
            revision += 1;
        });
    };
    let patch = move |id: String, body: Value, done: &'static str| {
        let work = super::station_settings_request::patch_captured::<_, Value>(
            &sr::run_path(&id),
            &body,
            owner(),
        );
        spawn(async move {
            match work.await {
                Ok(row) => {
                    message.set(Some((true, done.to_string())));
                    let mut o = opened.peek().clone();
                    if let Some(doc) = o.as_mut().filter(|d| d["id"] == row["id"]) {
                        for k in ["name", "note", "pinned"] {
                            doc[k] = row[k].clone();
                        }
                        opened.set(o);
                    }
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not changed: {}", super::igt::refusal(&e)),
                ))),
            }
            revision += 1;
        });
    };
    // Two or more runs: each read on its own and added as it arrives; the
    // comparison shows once two are in.
    let compare = move |_| {
        let ids = picked.peek().clone();
        opened.set(None);
        compared.set(Vec::new());
        message.set(Some((
            true,
            format!("Reading {} runs to compare…", ids.len()),
        )));
        for id in ids {
            spawn(async move {
                match super::http_get_json::<Value>(&sr::run_path(&id)).await {
                    Ok(doc) if doc["status"] == "done" => {
                        let mut all = compared.peek().clone();
                        all.retain(|d| d["id"] != doc["id"]);
                        all.push(doc);
                        compared.set(all);
                        message.set(None);
                    }
                    Ok(_) => {
                        message.set(Some((false, "Only finished runs can be compared.".into())))
                    }
                    Err(e) => message.set(Some((
                        false,
                        format!("Cannot read the run: {}", super::igt::refusal(&e)),
                    ))),
                }
            });
        }
    };
    let mut export = move |id: String, what: &'static str| {
        let owner = match owner() {
            Ok(o) => o,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let ext = match what {
            "csv" => "simulation.csv",
            "bundle" => "simulation.gsreplay",
            _ => "simulation.json",
        };
        let path = sr::run_export_path(&id, what);
        let name = format!("{id}.{ext}");
        spawn(async move {
            let reply =
                super::recording_download::download_csv_path_owned(&path, &name, owner).await;
            message.set(Some(match reply {
                Ok(m) => (true, m),
                Err(e) => (false, format!("Export failed: {}", super::igt::refusal(&e))),
            }));
        });
    };
    let mut play = move |id: String| {
        let owner = match owner() {
            Ok(o) => o,
            Err(e) => {
                message.set(Some((false, e)));
                return;
            }
        };
        let router = router.clone();
        message.set(Some((true, "Downloading the replay…".into())));
        spawn(async move {
            let opened_bytes = super::recording_download::saved_bytes(
                &sr::run_export_path(&id, "bundle"),
                owner,
                MAX_BUNDLE_BYTES,
            )
            .await
            .map_err(|e| super::igt::refusal(&e))
            .and_then(|bytes| {
                let files = super::local_station::bundle::unzip(&bytes)?;
                super::local_station::bundle::verify(&files)?;
                Ok(bytes)
            });
            match (opened_bytes, router) {
                (Ok(bytes), Some(router)) => {
                    super::offline_preview::queue_bundle(
                        format!("{id}.simulation.gsreplay"),
                        bytes,
                    );
                    let _ = router.push(crate::app::Route::Preview {});
                }
                (Ok(_), None) => message.set(Some((
                    false,
                    "The replay workspace is unavailable here.".into(),
                ))),
                (Err(e), _) => {
                    message.set(Some((false, format!("Cannot open the run in replay: {e}"))))
                }
            }
        });
    };
    let import = move |event: Event<FormData>| {
        let Some(file) = event.files().first().cloned() else {
            return;
        };
        let owner = owner();
        spawn(async move {
            let reply = async {
                if file.size() > 16 * 1024 * 1024 {
                    return Err("A run file is limited to 16 MB.".to_string());
                }
                let bytes = file
                    .read_bytes()
                    .await
                    .map_err(|e| format!("Cannot read the file: {e}"))?;
                super::station_settings_request::post_bytes_captured::<Value>(
                    sr::IMPORT_PATH,
                    bytes.to_vec(),
                    owner,
                )
                .await
            }
            .await;
            message.set(Some(match reply {
                Ok(row) => (
                    true,
                    format!("Imported: {}.", row["name"].as_str().unwrap_or("")),
                ),
                Err(e) => (false, format!("Not imported: {}", super::igt::refusal(&e))),
            }));
            revision += 1;
        });
    };
    let load_csv = move |event: Event<FormData>| {
        let Some(file) = event.files().first().cloned() else {
            return;
        };
        spawn(async move {
            if file.size() > 2 * 1024 * 1024 {
                message.set(Some((false, "A thrust curve is limited to 2 MB.".into())));
                return;
            }
            match file.read_bytes().await {
                Ok(b) => {
                    let mut next = draft.peek().clone().unwrap_or_default();
                    next.csv = String::from_utf8_lossy(&b).into_owned();
                    draft.set(Some(next));
                }
                Err(e) => message.set(Some((false, format!("Cannot read the file: {e}")))),
            }
        });
    };
    let save_preset = {
        let cat = cat.clone();
        move |_| {
            let name = preset_name.peek().trim().to_string();
            let request = match form::build(&draft.peek().clone().unwrap_or_default(), &cat) {
                Ok(r) => r,
                Err(e) => {
                    message.set(Some((false, e)));
                    return;
                }
            };
            let work = super::station_settings_request::post_captured::<_, Value>(
                sr::PRESETS_PATH,
                &json!({"name": name, "request": request}),
                owner(),
            );
            spawn(async move {
                match work.await {
                    Ok(p) => {
                        message.set(Some((
                            true,
                            format!("Preset saved: {}.", p["name"].as_str().unwrap_or("")),
                        )));
                        preset_name.set(String::new());
                        if let Ok(c) =
                            super::simulator_read_status::read_object(sr::CATALOG_PATH, "catalog")
                                .await
                        {
                            catalog.set(Some(Ok(c)));
                        }
                    }
                    Err(e) => message.set(Some((
                        false,
                        format!("Not saved: {}", super::igt::refusal(&e)),
                    ))),
                }
            });
        }
    };
    let save_retention = move |_| {
        let Some((days, max, radius)) = retention.peek().clone() else {
            return;
        };
        let body = json!({"keep_days": days.trim().parse::<u32>().unwrap_or(30), "max_runs": max.trim().parse::<u32>().unwrap_or(100),
                          "landing_radius_m": radius.trim().parse::<f64>().unwrap_or(2000.0)});
        let work = super::station_settings_request::put_captured::<_, Value>(
            sr::SETTINGS_PATH,
            &body,
            owner(),
        );
        spawn(async move {
            match work.await {
                Ok(v) => {
                    let n = v["removed"].as_array().map_or(0, Vec::len);
                    message.set(Some((
                        true,
                        format!(
                            "Retention saved{}.",
                            if n > 0 {
                                format!(": {n} old run(s) removed")
                            } else {
                                String::new()
                            }
                        ),
                    )));
                    retention.set(None);
                }
                Err(e) => message.set(Some((
                    false,
                    format!("Not saved: {}", super::igt::refusal(&e)),
                ))),
            }
            revision += 1;
        });
    };

    let open = opened();
    let comparing = compared();
    let input_style =
        "font:inherit;min-height:36px;width:9ch;padding:4px 8px;box-sizing:border-box;";
    let label_style = "display:grid;gap:2px;font-size:13px;font-weight:600;";
    let storage = &listing["storage"];
    let settings = &listing["settings"];
    let running_id = listing["running"].as_str();
    let picked_available = sr::picked_available(&rows, running_id, &picked.read());
    let missing_pick = picked
        .read()
        .iter()
        .any(|id| !rows.iter().any(|row| row["id"] == id.as_str()));
    with_review(rsx! {
        section { class: "gs-card gs26-sim-run-form", "data-sim-run-form": "", style: "display:grid;gap:10px;min-width:0;",
            h3 { style: "margin:0;", "Run a simulation" }
            p { class: "gs-lead", "Station mode: {cat[\"run\"][\"station_mode\"].as_str().unwrap_or(\"—\")} · Data: {cat[\"run\"][\"data_source\"].as_str().unwrap_or(\"—\").replace('_', \" \")}." }
            if let Some((line, fallback)) = sr::model_line(&cat["model"]) { p { "data-sim-model": if fallback { "fallback" } else { "provider" }, role: "status", style: "margin:0;font-size:13px;overflow-wrap:anywhere;", if !fallback { strong { "{line}" } } else { "{line}" } } }
            if !presets.is_empty() {
                super::simulator_page::RunChoice {
                    label: "Preset", field: "preset", theme: theme.clone(),
                    value: preset_id, options: preset_choices,
                    onchange: { let cat = cat.clone(); move |id: String| {
                        if id.is_empty() {
                            draft.set(Some(Form::from_catalog(&cat)));
                        } else if let Some(p) = presets.iter().find(|p| p["id"] == id.as_str()) {
                            draft.set(Some(Form::with_preset(&cat, p)));
                        }
                    } },
                }
            }
            if !engines.is_empty() {
                fieldset { "data-sim-engines": "", style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:10px;padding:8px;min-width:0;margin:0;",
                    legend { style: "font-size:13px;font-weight:700;", "What to run" }
                    div { style: "display:flex;gap:6px;flex-wrap:wrap;",
                        for e in engines.iter() {
                            button { key: "{e[\"id\"].as_str().unwrap_or(\"\")}", r#type: "button", class: "gs-btn",
                                "data-sim-engine": "{e[\"id\"].as_str().unwrap_or(\"\")}",
                                "aria-pressed": if fm.kind == e["id"].as_str().unwrap_or("") { "true" } else { "false" },
                                disabled: e["available"] != true,
                                title: "{e[\"reason\"].as_str().unwrap_or(\"\")}",
                                style: if fm.kind == e["id"].as_str().unwrap_or("") { format!("border-color:{};font-weight:700;", theme.info_accent) } else { String::new() },
                                onclick: { let id = e["id"].as_str().unwrap_or("").to_string(); move |_| { let id = id.clone(); set(&move |f: &mut Form| f.kind = id.clone()); } },
                                "{e[\"label\"].as_str().unwrap_or(\"\")}"
                            }
                        }
                    }
                    for e in engines.iter().filter(|e| fm.kind == e["id"].as_str().unwrap_or("")) {
                        p { key: "{e[\"id\"].as_str().unwrap_or(\"\")}", style: "margin:0;font-size:12px;color:{theme.text_muted};", "{e[\"description\"].as_str().unwrap_or(\"\")}" }
                    }
                    for e in engines.iter().filter(|e| e["available"] != true) {
                        p { key: "r{e[\"id\"].as_str().unwrap_or(\"\")}", "data-sim-engine-reason": "{e[\"id\"].as_str().unwrap_or(\"\")}", style: "margin:0;font-size:12px;color:{theme.text_muted};",
                            strong { "{e[\"label\"].as_str().unwrap_or(\"\")}: " } "{e[\"reason\"].as_str().unwrap_or(\"\")}" }
                    }
                }
            }
            div { class: "gs26-sim-form-grid gs26-sim-model-row",
                label { style: "{label_style}", "Name"
                    input { r#type: "text", "data-sim-field": "name", maxlength: "80", placeholder: "optional", style: "font:inherit;min-height:36px;padding:4px 8px;box-sizing:border-box;width:100%;", value: "{fm.name}",
                        oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.name = v.clone()); } }
                }
                div { class: "gs26-sim-choice",
                    super::simulator_page::RunChoice {
                        label: "Motor model", field: "motor_model", theme: theme.clone(), value: fm.motor_model.clone(),
                        options: models.iter().map(|m| (m["id"].as_str().unwrap_or("").to_owned(), m["label"].as_str().unwrap_or("").to_owned())).collect::<Vec<_>>(),
                        onchange: move |value: String| set(&move |f: &mut Form| f.motor_model = value.clone()),
                    }
                    if let Some(d) = model["description"].as_str().filter(|s| !s.is_empty()) {
                        p { "data-sim-motor-description": "", class: "gs-lead", "{d}" }
                    }
                }
            }
            if needs_curve {
                div { style: "display:grid;gap:4px;",
                    label { style: "{label_style}", "Thrust curve (t_s,thrust_n per line)"
                        textarea { "data-sim-field": "csv", rows: "4", style: "font:12px ui-monospace,monospace;width:100%;box-sizing:border-box;", value: "{fm.csv}",
                            oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.csv = v.clone()); } }
                    }
                    input { r#type: "file", accept: ".csv,text/csv", "data-sim-csv-file": "", onchange: load_csv }
                }
            }
            div { class: "gs26-sim-form-grid",
                div { class: "gs26-sim-choice gs26-sim-fill-by",
                    super::simulator_page::RunChoice {
                        label: "Fill by", field: "fill_by", theme: theme.clone(),
                        value: String::from(if fm.fill_by == "fill" { "fill" } else { "target" }),
                        options: vec![("target".into(), "Target apogee".into()), ("fill".into(), "Fill mass".into())],
                        onchange: move |value: String| set(&move |f: &mut Form| f.fill_by = value.clone()),
                    }
                    if fm.fill_by != "fill" { p { class: "gs-lead", "The planner sets the fill." } }
                }
                if fm.fill_by == "fill" {
                    label { style: "{label_style}", "Fill (kg)"
                        input { r#type: "text", inputmode: "decimal", "data-sim-field": "fill_kg", style: "{input_style}", value: "{fm.fill_kg}",
                            oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.fill_kg = v.clone()); } }
                    }
                } else {
                    label { style: "{label_style}", "Target apogee (m AGL)"
                        input { r#type: "text", inputmode: "decimal", "data-sim-field": "target_apogee_m", style: "{input_style}", value: "{fm.target_apogee_m}",
                            oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.target_apogee_m = v.clone()); } }
                    }
                }
                label { style: "{label_style}", "Supercharge (psi)"
                    input { r#type: "text", inputmode: "decimal", "data-sim-field": "supercharge_psi", style: "{input_style}", value: "{fm.supercharge_psi}",
                        oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.supercharge_psi = v.clone()); } }
                }
                label { style: "{label_style}", "Tank temperature (°C)"
                    input { r#type: "text", inputmode: "decimal", "data-sim-field": "tank_temp_c", style: "{input_style}", value: "{fm.tank_temp_c}", placeholder: "weather",
                        oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.tank_temp_c = v.clone()); } }
                }
                if fm.kind != "ground_test" {
                    label { style: "{label_style}", "Rail tilt (°)"
                        input { r#type: "text", inputmode: "decimal", "data-sim-field": "tilt_deg", style: "{input_style}", value: "{fm.tilt_deg}",
                            oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.tilt_deg = v.clone()); } }
                    }
                    label { style: "{label_style}", "Rail azimuth (°)"
                        input { r#type: "text", inputmode: "decimal", "data-sim-field": "azimuth_deg", style: "{input_style}", value: "{fm.azimuth_deg}",
                            oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.azimuth_deg = v.clone()); } }
                    }
                    label { style: "{label_style}", "Dispersion samples"
                        input { r#type: "text", inputmode: "numeric", "data-sim-field": "samples", style: "{input_style}", value: "{fm.samples}",
                            oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.samples = v.clone()); } }
                    }
                }
            }
            fieldset { style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:10px;padding:8px;min-width:0;margin:0;",
                legend { style: "font-size:13px;font-weight:700;", "Wind" }
                label { style: "display:flex;gap:6px;align-items:center;font-size:13px;",
                    input { r#type: "checkbox", "data-sim-field": "set_wind", checked: fm.set_wind,
                        onchange: move |e: Event<FormData>| { let on = e.checked(); set(&move |f: &mut Form| f.set_wind = on); } }
                    "Set the wind (otherwise the apogee planner's weather)"
                }
                if fm.set_wind {
                    div { class: "gs26-sim-form-grid",
                        label { style: "{label_style}", "Speed (m/s)"
                            input { r#type: "text", inputmode: "decimal", "data-sim-field": "wind_mps", style: "{input_style}", value: "{fm.wind_mps}",
                                oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.wind_mps = v.clone()); } }
                        }
                        label { style: "{label_style}", "From (°)"
                            input { r#type: "text", inputmode: "decimal", "data-sim-field": "wind_from_deg", style: "{input_style}", value: "{fm.wind_from_deg}",
                                oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.wind_from_deg = v.clone()); } }
                        }
                        label { style: "{label_style}", "Gust (m/s)"
                            input { r#type: "text", inputmode: "decimal", "data-sim-field": "gust_mps", style: "{input_style}", value: "{fm.gust_mps}",
                                oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.gust_mps = v.clone()); } }
                        }
                    }
                }
            }
            fieldset { "data-sim-faults": "", style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:10px;padding:8px;min-width:0;margin:0;",
                legend { style: "font-size:13px;font-weight:700;", "Faults and the radio" }
                div { class: "gs26-sim-form-grid",
                    label { style: "{label_style}", "Radio loss (each way)"
                        select { "data-sim-field": "radio_loss_pct", style: "font:inherit;min-height:36px;",
                            onchange: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.radio_loss_pct = v.clone()); },
                            for l in losses.iter() {
                                option { key: "{l}", value: "{l}", selected: fm.radio_loss_pct.parse::<f64>().ok() == Some(*l), "{l:.0} %" }
                            }
                        }
                    }
                    label { style: "display:flex;gap:6px;align-items:center;font-size:13px;align-self:end;min-height:36px;",
                        input { r#type: "checkbox", "data-sim-field": "cut", checked: fm.cut,
                            onchange: move |e: Event<FormData>| { let on = e.checked(); set(&move |f: &mut Form| f.cut = on); } }
                        "Cut the radio"
                    }
                    if fm.cut {
                        label { style: "{label_style}", "Cut at (s after ignition)"
                            input { r#type: "text", inputmode: "decimal", "data-sim-field": "cut_s", style: "{input_style}", value: "{fm.cut_s}",
                                oninput: move |e: Event<FormData>| { let v = e.value(); set(&move |f: &mut Form| f.cut_s = v.clone()); } }
                        }
                    }
                }
            }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:center;",
                button { r#type: "button", class: "gs-btn gs-btn--primary", "data-sim-start": "", disabled: refusal.is_some() || busy(), onclick: start, "Run {sr::LABEL}" }
                if let Some((id, _, _, _)) = running.clone() {
                    button { r#type: "button", class: "gs-btn", "data-sim-stop": "", disabled: !can_edit, onclick: move |_| stop(id.clone()), "Stop" }
                }
                button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-reset": "", onclick: { let cat = cat.clone(); move |_| draft.set(Some(Form::from_catalog(&cat))) }, "Reset" }
            }
            if let Some(why) = refusal.clone() {
                p { "data-sim-run-refusal": "", role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "{why}" }
            }
            if let Some((_, name, p, stage)) = running.clone() {
                div { "data-sim-progress": "{p:.2}", role: "status", style: "display:grid;gap:4px;",
                    span { style: "font-size:13px;", "{sr::LABEL} running: {name} · {stage}" }
                    progress { max: "1", value: "{p}", style: "width:100%;" }
                }
            }
            if can_edit {
                div { style: "display:flex;gap:6px;flex-wrap:wrap;align-items:end;",
                    label { style: "{label_style}", "Save these inputs as a preset"
                        input { r#type: "text", maxlength: "80", "data-sim-preset-name": "", style: "font:inherit;min-height:36px;padding:4px 8px;", value: "{preset_name}", placeholder: "preset name",
                            oninput: move |e: Event<FormData>| preset_name.set(e.value()) }
                    }
                    button { r#type: "button", class: "gs-btn", "data-sim-save-preset": "", disabled: preset_name().trim().is_empty(), onclick: save_preset, "Save preset" }
                }
            }
            if let Some((ok, text)) = message() {
                p { "data-sim-message": if ok { "ok" } else { "error" }, role: "status", class: if ok { "gs-notice" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
        }
        if comparing.len() >= 2 {
            Compare { runs: comparing.clone(), circle_m: circle, theme: theme.clone(), units, on_close: move |_| compared.set(Vec::new()) }
        } else if let Some(run) = open.clone() {
            RunResult { run: run.clone(), circle_m: circle, theme: theme.clone(), units,
                actions: {
                    let id = run["id"].as_str().unwrap_or("").to_string();
                    let pinned = run["pinned"] == true;
                    let done = run["status"] == "done";
                    let flight = run["kind"] == "flight";
                    rsx! {
                        div { class: "gs26-sim-actions", style: "display:flex;gap:6px;flex-wrap:wrap;",
                            if done && flight {
                                button { r#type: "button", class: "gs-btn", "data-sim-open-replay": "", onclick: { let id = id.clone(); move |_| play(id.clone()) }, "Open in replay" }
                            }
                            if done {
                                button { r#type: "button", class: "gs-btn", "data-sim-export": "csv", onclick: { let id = id.clone(); move |_| export(id.clone(), "csv") }, "Export CSV" }
                                button { r#type: "button", class: "gs-btn", "data-sim-export": "json", onclick: { let id = id.clone(); move |_| export(id.clone(), "json") }, "Export run" }
                            }
                            if done && flight {
                                button { r#type: "button", class: "gs-btn", "data-sim-export": "bundle", onclick: { let id = id.clone(); move |_| export(id.clone(), "bundle") }, "Export recording" }
                            }
                            if can_edit {
                                button { r#type: "button", class: "gs-btn", "data-sim-pin": "", "aria-pressed": if pinned { "true" } else { "false" },
                                    onclick: { let id = id.clone(); move |_| patch(id.clone(), json!({"pinned": !pinned}), if pinned { "Unpinned." } else { "Pinned: kept by the retention." }) },
                                    if pinned { "★ Pinned" } else { "☆ Pin" } }
                            }
                            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-close-result": "", onclick: move |_| opened.set(None), "Close" }
                        }
                    }
                }
            }
        }
        if listing.is_null() {
            section { class: "gs-card gs26-sim-runs", "data-sim-runs": "",
                h3 { class: "gs-section-header", "Runs" }
                if let Some(reason) = list_error {
                    super::simulator_read_status::ReadNotice {reason}
                } else {
                    p { class: "gs-empty", role: "status", "Reading saved runs…" }
                }
            }
        } else {
        section { class: "gs-card gs26-sim-runs", "data-sim-runs": "", style: "display:grid;gap:8px;min-width:0;",
            div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                h3 { style: "margin:0;flex:1;", "Runs" }
                span { "data-sim-storage": "", style: "font-size:12px;color:{theme.text_muted};",
                    "{storage[\"runs\"].as_u64().unwrap_or(0)} runs · {storage[\"pinned\"].as_u64().unwrap_or(0)} pinned · {sr::bytes_text(storage[\"bytes\"].as_u64().unwrap_or(0))}" }
            }
            div { class: "gs26-sim-form-grid",
                label { style: "{label_style}", "Search"
                    input { r#type: "search", "data-sim-search": "", style: "font:inherit;min-height:36px;padding:4px 8px;width:100%;box-sizing:border-box;", value: "{query}", placeholder: "name, note, inputs",
                        oninput: move |e: Event<FormData>| query.set(e.value()) }
                }
                label { style: "{label_style}", "Show"
                    select { "data-sim-filter": "", style: "font:inherit;min-height:36px;", onchange: move |e: Event<FormData>| kind_filter.set(e.value()),
                        option { value: "all", selected: kind_filter() == "all", "All runs" }
                        option { value: "flight", selected: kind_filter() == "flight", "Flights" }
                        option { value: "ground_test", selected: kind_filter() == "ground_test", "Ground tests" }
                        option { value: "pinned", selected: kind_filter() == "pinned", "Pinned" }
                    }
                }
                label { style: "{label_style}", "Sort"
                    select { "data-sim-sort": "", style: "font:inherit;min-height:36px;", onchange: move |e: Event<FormData>| sort.set(e.value()),
                        for (id, label) in sr::SORTS { option { key: "{id}", value: "{id}", selected: sort() == id, "{label}" } }
                    }
                }
            }
            div { style: "display:flex;gap:6px;flex-wrap:wrap;align-items:center;",
                button { r#type: "button", class: "gs-btn", "data-sim-compare": "", disabled: picked().len() < 2, onclick: compare, "Compare {picked().len()} selected" }
                if removal.allowed() {
                    button { r#type: "button", class: "gs-btn", "data-sim-delete-selected": "",
                        disabled: picked().is_empty() || picked().len()>deletion::MAX_ITEMS || !picked_available || removal.busy(),
                        onclick: move |_| removal.open(picked.peek().clone()), "Delete selected" }
                    if missing_pick {
                        p { role:"status", "A selected run is no longer in the list." }
                        button { r#type:"button", class:"gs-btn gs-btn--ghost", "data-delete-clear-selection":"",
                            disabled:removal.busy(), onclick:move |_|picked.set(Vec::new()), "Clear selection" }
                    }
                }
                if can_edit {
                    label { class: "gs-btn", style: "cursor:pointer;", "Import a run"
                        input { r#type: "file", accept: ".json,application/json", "data-sim-import": "", style: "display:none;", onchange: import }
                    }
                }
            }
            if rows.is_empty() {
                p { style: "margin:0;font-size:13px;", "No runs yet." }
            } else if shown.is_empty() {
                p { style: "margin:0;font-size:13px;", "No run matches." }
            }
            ul { "data-sim-run-list": "", style: "list-style:none;margin:0;padding:0;display:grid;gap:6px;",
                for (row_key, row) in crate::telemetry_dashboard::list_keys::keyed(shown.iter(), |row| row["id"].as_str().unwrap_or_default().to_owned()) {
                    li { key: "{row_key}", class: "gs26-sim-row",
                        "data-sim-row": row["id"].as_str().unwrap_or_default().to_owned(),
                        "data-sim-row-status": row["status"].as_str().unwrap_or_default().to_owned(),
                        style: "display:grid;gap:4px;border:1px solid {theme.border_soft};border-radius:10px;padding:8px;min-width:0;",
                        {
                            let id = row["id"].as_str().unwrap_or("").to_string();
                            let pinned = row["pinned"] == true;
                            let status = row["status"].as_str().unwrap_or("").to_string();
                            let is_picked = picked().contains(&id);
                            let editing_this = editing().filter(|e| e.0 == id);
                            let mut row_meta = when(row["created_ms"].as_i64().unwrap_or(0));
                            if let Some(by) = row["created_by"].as_str() {
                                row_meta.push_str(&format!(" · {by}"));
                            }
                            match status.as_str() {
                                "running" => row_meta.push_str(&format!(" · running {:.0} %", f(&row["progress"]).unwrap_or(0.0) * 100.0)),
                                "failed" => row_meta.push_str(&format!(" · failed: {}", row["error"].as_str().unwrap_or(""))),
                                "stopped" => row_meta.push_str(" · stopped"),
                                _ => {}
                            }
                            rsx! {
                                div { style: "display:flex;gap:6px;align-items:center;flex-wrap:wrap;",
                                    input { r#type: "checkbox", "data-sim-pick": "{id}", "aria-label": "Select {row[\"name\"].as_str().unwrap_or(\"\")}", checked: is_picked,disabled:removal.busy(),
                                        onchange: { let id = id.clone(); move |e: Event<FormData>| {
                                            if removal.busy() {return;}
                                            let mut p = picked.peek().clone();
                                            p.retain(|x| *x != id);
                                            if e.checked() { p.push(id.clone()); }
                                            picked.set(p);
                                        } } }
                                    if pinned { span { "data-sim-pinned": "", title: "Pinned: kept by the retention", "★" } }
                                    button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-open": "{id}", style: "flex:1 1 min(11rem,100%);min-width:0;text-align:left;font-weight:700;overflow-wrap:anywhere;",
                                        onclick: { let id = id.clone(); move |_| open_run(id.clone()) }, "{row[\"name\"].as_str().unwrap_or(\"\")}" }
                                    span { class: "gs-badge", "{sr::kind_label(row[\"kind\"].as_str().unwrap_or(\"\"))}" }
                                    {sim_badge(&theme)}
                                }
                                p { style: "margin:0;font-size:12px;color:{theme.text_muted};", "{row_meta}" }
                                if status == "done" { p { "data-sim-headline": "", style: "margin:0;font-size:13px;", "{sr::headline_text(row, units)}" } }
                                if let Some(s) = row["inputs_summary"].as_str().filter(|s| !s.is_empty()) { p { style: "margin:0;font-size:12px;color:{theme.text_muted};overflow-wrap:anywhere;", "{s}" } }
                                if let Some(n) = row["note"].as_str().filter(|n| !n.is_empty()) { p { style: "margin:0;font-size:12px;font-style:italic;", "{n}" } }
                                if let Some((_, name, note)) = editing_this.filter(|_| can_edit) {
                                    div { "data-sim-edit": "{id}", style: "display:grid;gap:4px;",
                                        input { r#type: "text", maxlength: "80", "data-sim-edit-name": "", style: "font:inherit;min-height:36px;padding:4px 8px;", value: "{name}",
                                            oninput: move |e: Event<FormData>| { let mut x = editing.peek().clone(); if let Some(x) = x.as_mut() { x.1 = e.value(); } editing.set(x); } }
                                        textarea { rows: "2", maxlength: "2000", "data-sim-edit-note": "", placeholder: "note", style: "font:inherit;padding:4px 8px;", value: "{note}",
                                            oninput: move |e: Event<FormData>| { let mut x = editing.peek().clone(); if let Some(x) = x.as_mut() { x.2 = e.value(); } editing.set(x); } }
                                        div { style: "display:flex;gap:6px;",
                                            button { r#type: "button", class: "gs-btn", "data-sim-edit-save": "",
                                                onclick: { let id = id.clone(); move |_| {
                                                    if let Some((_, n, t)) = editing.peek().clone() { patch(id.clone(), json!({"name": n, "note": t}), "Saved."); }
                                                    editing.set(None);
                                                } }, "Save" }
                                            button { r#type: "button", class: "gs-btn gs-btn--ghost", onclick: move |_| editing.set(None), "Cancel" }
                                        }
                                    }
                                } else if can_edit || removal.allowed() {
                                    div { style: "display:flex;gap:6px;flex-wrap:wrap;",
                                        if can_edit {
                                            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-row-pin": "{id}", "aria-pressed": if pinned { "true" } else { "false" },
                                                onclick: { let id = id.clone(); move |_| patch(id.clone(), json!({"pinned": !pinned}), if pinned { "Unpinned." } else { "Pinned: kept by the retention." }) },
                                                if pinned { "Unpin" } else { "Pin" } }
                                            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-rename": "{id}",
                                                onclick: { let id = id.clone(); let name = row["name"].as_str().unwrap_or("").to_string(); let note = row["note"].as_str().unwrap_or("").to_string();
                                                    move |_| editing.set(Some((id.clone(), name.clone(), note.clone()))) }, "Rename / note" }
                                        }
                                        if removal.allowed() {
                                            button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-sim-delete": "{id}",
                                                disabled: status == "running" || running_id == Some(id.as_str()) || removal.busy(),
                                                onclick: { let id = id.clone(); move |_| removal.open(vec![id.clone()]) }, "Delete" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            crate::telemetry_dashboard::RememberedDetails { section_id: "simulator.retention", "data-sim-retention": "", style: "font-size:13px;",
                summary: rsx! { "Retention: unpinned runs are kept {settings[\"keep_days\"].as_u64().unwrap_or(30)} days, at most {settings[\"max_runs\"].as_u64().unwrap_or(100)} runs · landing circle {units.dist_text(circle.unwrap_or(2000.0))}" },
                if can_edit {
                    {
                        let r = retention().unwrap_or_else(|| (
                            settings["keep_days"].as_u64().unwrap_or(30).to_string(),
                            settings["max_runs"].as_u64().unwrap_or(100).to_string(),
                            format!("{:.0}", circle.unwrap_or(2000.0)),
                        ));
                        rsx! {
                            div { class: "gs26-sim-form-grid", style: "margin-top:6px;",
                                label { style: "{label_style}", "Keep (days, 0 = no limit)"
                                    input { r#type: "text", inputmode: "numeric", "data-sim-keep-days": "", style: "{input_style}", value: "{r.0}",
                                        oninput: { let r = r.clone(); move |e: Event<FormData>| retention.set(Some((e.value(), r.1.clone(), r.2.clone()))) } }
                                }
                                label { style: "{label_style}", "At most (runs)"
                                    input { r#type: "text", inputmode: "numeric", "data-sim-max-runs": "", style: "{input_style}", value: "{r.1}",
                                        oninput: { let r = r.clone(); move |e: Event<FormData>| retention.set(Some((r.0.clone(), e.value(), r.2.clone()))) } }
                                }
                                label { style: "{label_style}", "Landing circle (m)"
                                    input { r#type: "text", inputmode: "numeric", "data-sim-landing-radius": "", style: "{input_style}", value: "{r.2}",
                                        oninput: { let r = r.clone(); move |e: Event<FormData>| retention.set(Some((r.0.clone(), r.1.clone(), e.value()))) } }
                                }
                                button { r#type: "button", class: "gs-btn", "data-sim-save-retention": "", style: "align-self:end;", disabled: retention().is_none(), onclick: save_retention, "Save" }
                            }
                            p { style: "margin:4px 0 0;font-size:12px;color:{theme.text_muted};", "Pinned runs are never removed by the retention. It removes simulation runs only, never a flight recording." }
                        }
                    }
                }
            }
        }
        }
    })
}

/// The floating notice while a run is in progress (any page): its progress,
/// minimizable to a chip (floating_notice.rs).
#[component]
pub(crate) fn SimRunNotice(theme: ThemeConfig) -> Element {
    let running = RUNNING.read().clone();
    let Some((id, name, p, stage)) = running else {
        return rsx! {};
    };
    rsx! {
        super::floating_notice::FloatingNotice {
            kind: "simulation",
            title: format!("{} running", sr::LABEL),
            chip: format!("{} {:.0} %", sr::LABEL, p * 100.0),
            icon: super::floating_notice::ChipIcon::Simulation,
            episode: id.clone(),
            colors: super::floating_notice::NoticeColors::warning(&theme),
            role: "status",
            p { style: "margin:0;", "{name} · {stage}" }
            progress { max: "1", value: "{p}", style: "width:100%;" }
        }
    }
}

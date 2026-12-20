//! The Simulator's pages under one tab row: Runs (the run form and list),
//! Motors and Flight (the runs as grids of cards), Flight setup, Targets,
//! Compare and Refine (GroundStation26 docs/simulator-runs.md and
//! docs/flightforge-worker.md). Every page reads the station and is read
//! again when the station pushes a change of its list
//! (`/api/sim/progress` `revisions`): no timer, no refresh button.
use super::layout::ThemeConfig;
use super::sim_progress::{self, Revisions};
use super::sim_runs::{self as sr, Units};
use dioxus::prelude::*;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Runs,
    Motors,
    Flight,
    FlightSetup,
    Targets,
    Compare,
    Refine,
}

impl Page {
    pub(crate) const ALL: [Page; 7] = [
        Page::Runs,
        Page::Motors,
        Page::Flight,
        Page::FlightSetup,
        Page::Targets,
        Page::Compare,
        Page::Refine,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Page::Runs => "Runs",
            Page::Motors => "Motors",
            Page::Flight => "Flight",
            Page::FlightSetup => "Flight setup",
            Page::Targets => "Targets",
            Page::Compare => "Compare",
            Page::Refine => "Refine",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Page::Runs => "runs",
            Page::Motors => "motors",
            Page::Flight => "flight",
            Page::FlightSetup => "flight-setup",
            Page::Targets => "targets",
            Page::Compare => "compare",
            Page::Refine => "refine",
        }
    }
}

/// The page shown (kept while the app runs; "Open result" switches it).
pub(crate) static PAGE: GlobalSignal<Page> = Signal::global(|| Page::Runs);

/// Opens a run on the Runs page.
pub(crate) fn open_run(id: String) {
    *PAGE.write() = Page::Runs;
    *super::sim_run_view::OPEN_RUN.write() = Some(id);
}

/// A station document, read when the page opens and again when the list
/// count `revision` picks moves (or `extra` changes, such as a selection).
pub(crate) fn use_station_json(
    path: impl Fn() -> Option<String> + 'static,
    revision: fn(&Revisions) -> u64,
) -> Resource<Option<Result<Value, String>>> {
    let count = use_memo(move || sim_progress::current().map(|s| revision(&s.revisions)));
    use_resource(move || {
        let _ = count();
        let path = path();
        async move {
            match path {
                Some(p) => Some(super::http_get_json::<Value>(&p).await),
                None => None,
            }
        }
    })
}

/// The runs list (`GET /api/sim/runs`), read again when the runs change.
pub(crate) fn use_runs() -> Resource<Option<Result<Value, String>>> {
    use_station_json(|| Some(sr::RUNS_PATH.to_owned()), |r| r.runs)
}

pub(crate) fn rows_of(
    doc: &Option<Option<Result<Value, String>>>,
) -> Option<Result<Vec<Value>, String>> {
    match doc.as_ref()?.as_ref()? {
        Ok(v) => Some(
            v["runs"]
                .as_array()
                .cloned()
                .ok_or_else(|| "The station's reply has no runs.".to_owned()),
        ),
        Err(e) => Some(Err(e.clone())),
    }
}

/// "Not read: <the station's reason>".
pub(crate) fn refused(e: &str) -> String {
    format!("Not read: {}", super::igt::refusal(e))
}

pub(crate) fn owner() -> Result<std::rc::Rc<super::recording_download::ExportOwner>, String> {
    super::recording_download::ExportOwner::capture_ordinary_selected(|| true)
}

/// The tab row and the page. Runs stays mounted while another page shows,
/// so a run in progress keeps reporting to its notice.
#[component]
pub(crate) fn SimulatorPages(theme: ThemeConfig) -> Element {
    let page = *PAGE.read();
    rsx! {
        nav { class: "gs-scroll-x", role: "tablist", "aria-label": "Simulator pages", "data-sim-pages": "",
            style: "display:flex;gap:var(--gs-space-1);min-width:0;",
            for p in Page::ALL {
                button { r#type: "button", role: "tab", "data-sim-page": "{p.key()}",
                    "aria-selected": if p == page { "true" } else { "false" },
                    class: if p == page { "gs-btn gs-btn--primary" } else { "gs-btn" },
                    style: "flex:0 0 auto;white-space:nowrap;",
                    onclick: move |_| *PAGE.write() = p,
                    "{p.label()}"
                }
            }
        }
        // Hidden by style: the inline display would override the hidden attribute.
        div { hidden: page != Page::Runs, role: "tabpanel", "data-sim-panel": "runs",
            style: if page == Page::Runs { "display:grid;gap:var(--gs-space-3);min-width:0;" } else { "display:none;" },
            super::sim_run_view::SimRuns { theme: theme.clone() }
        }
        match page {
            Page::Runs => rsx! {},
            Page::Motors => rsx! { RunGrid { theme: theme.clone(), kind: "ground_test" } },
            Page::Flight => rsx! { RunGrid { theme: theme.clone(), kind: "flight" } },
            Page::FlightSetup => rsx! { super::sim_planning_view::FlightSetup {} },
            Page::Targets => rsx! { super::sim_planning_view::Targets {} },
            Page::Compare => rsx! { super::sim_compare_view::Compare { theme: theme.clone() } },
            Page::Refine => rsx! { super::sim_refine_view::Refine { theme: theme.clone() } },
        }
    }
}

/// A run card's key numbers.
pub(crate) fn card_figures(row: &Value, units: Units) -> Vec<(&'static str, String)> {
    let h = &row["headline"];
    let mut out = Vec::new();
    if row["kind"] == "ground_test" {
        if let Some(v) = sr::f(&h["impulse_ns"]) {
            out.push(("Impulse", units.impulse_text(v)));
        }
        if let Some(v) = sr::f(&h["peak_thrust_n"]) {
            out.push((
                "Peak thrust",
                format!("{:.0} {}", units.force(v), units.force_unit()),
            ));
        }
        if let Some(v) = sr::f(&h["burn_s"]) {
            out.push(("Burn", sim_progress::duration_text(v)));
        }
    } else {
        if let Some(v) = sr::f(&h["apogee_m"]) {
            out.push(("Apogee", units.alt_text(v)));
        }
        if let Some(v) = sr::f(&h["max_speed_mps"]) {
            out.push(("Max speed", units.speed_text(v)));
        }
        if let Some(v) = sr::f(&h["drift_m"]) {
            out.push(("Drift", units.dist_text(v)));
        }
    }
    out
}

/// A row's `preview` (`{x_s, y, kind}`, the station's list-preview shape)
/// as points, when there are enough to draw.
pub(crate) fn spark_points(preview: &Value) -> Option<Vec<[f64; 2]>> {
    let x = preview["x_s"].as_array()?;
    let y = preview["y"].as_array()?;
    let pts: Vec<[f64; 2]> = x
        .iter()
        .zip(y)
        .filter_map(|(x, y)| Some([x.as_f64()?, y.as_f64()?]))
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    (pts.len() >= 2).then_some(pts)
}

/// The small chart of a card: the row's `preview` points as one line.
pub(crate) fn spark(preview: &Value, color: &str) -> Option<Element> {
    let pts = spark_points(preview)?;
    let x0 = pts.first()?[0];
    let x1 = pts.last()?[0].max(x0 + 1e-6);
    let y1 = pts.iter().map(|p| p[1]).fold(0.0f64, f64::max).max(1e-6);
    let line = super::sim_charts::polyline(&pts, (x0, x1, 0.0, y1 * 1.05), 200.0, 48.0);
    let what = match preview["kind"].as_str() {
        Some("thrust_n") => "Thrust",
        Some("altitude_m") => "Altitude",
        _ => "Value",
    };
    Some(rsx! {
        svg { view_box: "0 0 200 48", width: "100%", height: "48", role: "img", "aria-label": "{what} against time",
            "data-sim-spark": "", preserve_aspect_ratio: "none",
            polyline { points: "{line}", fill: "none", stroke: "{color}", stroke_width: "2", vector_effect: "non-scaling-stroke" }
        }
    })
}

/// The date a card shows, from the station's creation time.
pub(crate) fn date_text(ms: i64) -> String {
    super::recording_store_view::utc_label(ms)
}

/// The runs of one kind as a grid of cards: date, name, key numbers and a
/// small chart; Open shows the run on the Runs page.
#[component]
fn RunGrid(theme: ThemeConfig, kind: &'static str) -> Element {
    let runs = use_runs();
    let units = Units::of_user();
    let (ff_flights, ff_worker) = super::sim_ff_flight_view::use_ff_flights();
    let flights: Vec<Value> = super::sim_ff_flight_view::ok_doc(&ff_flights)
        .and_then(|d| d["flights"].as_array().cloned())
        .unwrap_or_default();
    let worker = super::sim_ff_flight_view::ok_doc(&ff_worker);
    let open_ff = super::sim_ff_flight_view::OPEN_FF_FLIGHT.read().clone();
    let (title, empty) = if kind == "ground_test" {
        (
            "Simulated fires",
            "No ground-test runs yet. Run one on the Runs page.",
        )
    } else {
        (
            "Simulated flights",
            "No flight runs yet. Run one on the Runs page.",
        )
    };
    let body = match rows_of(&runs.read()) {
        None => rsx! { p { role: "status", class: "gs-lead", "Reading the station's runs…" } },
        Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "{refused(&e)}" } },
        Some(Ok(rows)) => {
            let rows: Vec<Value> = rows
                .into_iter()
                .filter(|r| r["kind"] == kind && r["status"] != "running")
                .collect();
            if rows.is_empty() {
                rsx! { p { class: "gs-empty", "{empty}" } }
            } else {
                rsx! {
                    div { class: "gs26-sim-card-grid", "data-sim-grid": "{kind}",
                        for (row_key, row) in crate::telemetry_dashboard::list_keys::keyed(rows, |r: &Value| r["id"].as_str().unwrap_or_default().to_owned()) {
                            {
                                let ff = (kind == "flight").then(|| {
                                    let id = row["id"].as_str().unwrap_or_default();
                                    (super::sim_ff_flight_view::latest_for(&flights, id), worker.clone())
                                });
                                rsx! { RunCard { key: "{row_key}", row, units, theme: theme.clone(), ff } }
                            }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        section { class: "gs-card", role: "tabpanel", "data-sim-panel": if kind == "ground_test" { "motors" } else { "flight" }, style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h3 { style: "margin:0;", "{title}" }
            {body}
            if kind == "flight" {
                for (form_key, run_id) in crate::telemetry_dashboard::list_keys::keyed(super::sim_ff_new_flight::NEW_FF_FLIGHT.read().clone(), |id: &String| id.clone()) {
                    super::sim_ff_new_flight::NewFlightForm { key: "{form_key}", run_id }
                }
                for (detail_key, id) in crate::telemetry_dashboard::list_keys::keyed(open_ff, |id: &String| id.clone()) {
                    super::sim_ff_flight_view::FfFlightDetail { key: "{detail_key}", theme: theme.clone(), id, units }
                }
            }
        }
    }
}

#[component]
fn RunCard(
    row: Value,
    units: Units,
    theme: ThemeConfig,
    ff: Option<(Option<Value>, Option<Value>)>,
) -> Element {
    let id = row["id"].as_str().unwrap_or_default().to_owned();
    let name = row["name"].as_str().unwrap_or("Run").to_owned();
    let date = row["created_ms"]
        .as_i64()
        .map(date_text)
        .unwrap_or_default();
    let figures = card_figures(&row, units);
    let failed = row["status"] == "failed" || row["status"] == "stopped";
    let color = if row["kind"] == "ground_test" {
        sr::RUN_COLORS[1]
    } else {
        sr::RUN_COLORS[0]
    };
    rsx! {
        article { class: "gs-card", "data-sim-card": "{id}", style: "display:grid;gap:4px;min-width:0;align-content:start;",
            span { style: "font-size:var(--gs-text-sm);color:var(--gs-text-muted);", "{date}" }
            div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;min-width:0;",
                strong { style: "min-width:0;overflow-wrap:anywhere;", "{name}" }
                {super::sim_run_view::sim_badge(&theme)}
                if failed { span { class: "gs-badge gs-badge--warn", if row["status"] == "failed" { "Failed" } else { "Stopped" } } }
            }
            if let Some(chart) = spark(&row["preview"], color) { {chart} }
            dl { style: "display:grid;grid-template-columns:auto 1fr;gap:2px var(--gs-space-2);margin:0;font-size:var(--gs-text-sm);",
                for (label, value) in figures {
                    dt { style: "color:var(--gs-text-muted);", "{label}" }
                    dd { style: "margin:0;font-variant-numeric:tabular-nums;", "{value}" }
                }
            }
            div { class: "gs-btn-row", style: "justify-content:flex-start;",
                button { r#type: "button", class: "gs-btn", "data-sim-card-open": "{id}", onclick: move |_| open_run(id.clone()), "Open" }
            }
            if let Some((record, worker)) = ff {
                super::sim_ff_flight_view::FfFlightPart { run_id: row["id"].as_str().unwrap_or_default().to_owned(), record, worker, units }
            }
        }
    }
}

/// The grids' and pickers' layout: fixed-width cards, a lone last card
/// keeps its width.
pub(crate) const CSS: &str = ".gs26-simulator-page .gs26-sim-card-grid{display:grid;gap:var(--gs-space-2);min-width:0;grid-template-columns:repeat(auto-fill,minmax(min(100%,16rem),20rem));align-items:stretch}\
.gs26-simulator-page .gs26-sim-diff{width:100%;border-collapse:collapse;font-size:var(--gs-text-sm)}\
.gs26-simulator-page .gs26-sim-diff th,.gs26-simulator-page .gs26-sim-diff td{padding:4px var(--gs-space-2);text-align:start;border-bottom:1px solid var(--gs-line);font-variant-numeric:tabular-nums;white-space:nowrap}\
.gs26-simulator-page .gs26-sim-tiles{display:grid;gap:var(--gs-space-2);grid-template-columns:repeat(auto-fill,minmax(min(100%,12rem),1fr))}\
.gs26-simulator-page .gs26-sim-tiles>div{display:grid;gap:2px;min-width:0}\
.gs26-simulator-page .gs26-sim-tiles>div>span:first-child{font-size:var(--gs-text-sm);color:var(--gs-text-muted)}";

/// One figure: its label small above its value.
pub(crate) fn tile(label: &str, value: String, test: &str) -> Element {
    rsx! {
        div { "data-sim-tile": "{test}",
            span { "{label}" }
            strong { style: "font-variant-numeric:tabular-nums;overflow-wrap:anywhere;", "{value}" }
        }
    }
}

#[cfg(test)]
#[path = "sim_pages_tests.rs"]
mod tests;

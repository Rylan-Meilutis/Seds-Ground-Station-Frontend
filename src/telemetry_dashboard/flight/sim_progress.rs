//! Live progress of the station's simulations (GroundStation26
//! docs/backend-contract.md, "Simulation progress"): the Simulator's runs,
//! FlightForge tasks through the station and the planner's Flight setup.
//!
//! The station pushes `/api/sim/progress` as a status resource, so this
//! reads it from the push store whenever it changes: no polling. A station
//! that does not push it shows no progress here (its pages keep their own
//! reads). The snapshot's `revisions` tell the Simulator pages when a list
//! changed (a run finished, a recording was saved, a refine completed).
use dioxus::prelude::*;
use serde_json::Value;

pub(crate) const PATH: &str = "/api/sim/progress";
const FORMAT: &str = "gs26.sim_progress";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Task {
    pub id: String,
    pub source: String,
    pub kind: String,
    pub label: String,
    /// `queued`, `running`, `finished`, `failed`, `cancelled`, `interrupted`.
    pub state: String,
    pub stage: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
    pub unit: Option<String>,
    pub fraction: Option<f64>,
    pub started_ms: i64,
    pub updated_ms: i64,
    pub ended_ms: Option<i64>,
    pub eta_s: Option<f64>,
    pub cancellable: bool,
    pub error: Option<String>,
    /// What a finished task made: (kind, id).
    pub result: Option<(String, String)>,
}

impl Task {
    pub(crate) fn active(&self) -> bool {
        matches!(self.state.as_str(), "queued" | "running")
    }
}

/// Change counts of the Simulator's lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Revisions {
    pub runs: u64,
    pub recordings: u64,
    pub refined: u64,
    pub targets: u64,
    pub flight_setup: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Snapshot {
    pub seq: u64,
    pub tasks: Vec<Task>,
    pub revisions: Revisions,
}

impl Snapshot {
    pub(crate) fn active(&self) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.active()).collect()
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn finite(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// The station's snapshot, or None when the body is not one.
pub(crate) fn parse(v: &Value) -> Option<Snapshot> {
    if v["format"] != FORMAT {
        return None;
    }
    let tasks = v["tasks"]
        .as_array()?
        .iter()
        .filter_map(|t| {
            Some(Task {
                id: text(&t["id"])?,
                source: text(&t["source"]).unwrap_or_default(),
                kind: text(&t["kind"]).unwrap_or_default(),
                label: text(&t["label"]).unwrap_or_else(|| "Simulation".into()),
                state: text(&t["state"])?,
                stage: text(&t["stage"]).unwrap_or_default(),
                done: t["done"].as_u64(),
                total: t["total"].as_u64().filter(|n| *n > 0),
                unit: text(&t["unit"]),
                fraction: finite(&t["fraction"]).map(|f| f.clamp(0.0, 1.0)),
                started_ms: t["started_ms"].as_i64().unwrap_or(0),
                updated_ms: t["updated_ms"].as_i64().unwrap_or(0),
                ended_ms: t["ended_ms"].as_i64(),
                eta_s: finite(&t["eta_s"]).filter(|s| *s >= 0.0),
                cancellable: t["cancellable"] == true,
                error: text(&t["error"]),
                result: match (text(&t["result"]["kind"]), text(&t["result"]["id"])) {
                    (Some(k), Some(i)) => Some((k, i)),
                    _ => None,
                },
            })
        })
        .collect();
    let r = &v["revisions"];
    let n = |k: &str| r[k].as_u64().unwrap_or(0);
    Some(Snapshot {
        seq: v["seq"].as_u64().unwrap_or(0),
        tasks,
        revisions: Revisions {
            runs: n("runs"),
            recordings: n("recordings"),
            refined: n("refined"),
            targets: n("targets"),
            flight_setup: n("flight_setup"),
        },
    })
}

/// The newest snapshot, with the station and session it was read for.
static PROGRESS: GlobalSignal<Option<(String, Snapshot)>> = Signal::global(|| None);

/// The current station's snapshot, when it pushes one to this session.
pub(crate) fn current() -> Option<Snapshot> {
    let owner = super::simulator_provider::current_owner();
    PROGRESS
        .read()
        .as_ref()
        .filter(|(o, _)| *o == owner && crate::auth::can_view_data())
        .map(|(_, s)| s.clone())
}

/// The station pushes simulation progress to this session.
pub(crate) fn supported() -> bool {
    super::status_push::pushed(PATH)
}

/// Keeps [`current`] up to date: mounted once, outside every page, so the
/// header shows a running simulation on any page. It reads only the pushed
/// value, when it changes.
#[component]
pub(crate) fn SimProgressRuntime() -> Element {
    use_future(move || async move {
        loop {
            let next = if supported() {
                super::http_get_json::<Value>(PATH)
                    .await
                    .ok()
                    .and_then(|v| parse(&v))
                    .map(|s| (super::simulator_provider::current_owner(), s))
            } else {
                None
            };
            if *PROGRESS.peek() != next {
                *PROGRESS.write() = next;
            }
            super::status_push::wait(PATH, 60_000).await;
        }
    });
    rsx! {}
}

/// What tells the runs list it changed: the runs count and the newest
/// update of a run in progress.
fn runs_marker(s: &Snapshot) -> (u64, i64) {
    let newest = s
        .tasks
        .iter()
        .filter(|t| t.source == "sim_run")
        .map(|t| t.updated_ms)
        .max()
        .unwrap_or(0);
    (s.revisions.runs, newest)
}

/// Waits until the station pushes a change of its runs (a run started,
/// progressed, finished, was edited or deleted) and returns the new marker.
/// `None`: the first call returns at once with the current one.
pub(crate) async fn until_runs_change(seen: Option<(u64, i64)>) -> Option<(u64, i64)> {
    loop {
        let now = super::http_get_json::<Value>(PATH)
            .await
            .ok()
            .and_then(|v| parse(&v))
            .map(|s| runs_marker(&s));
        if seen.is_none() || (now.is_some() && now != seen) || !supported() {
            return now;
        }
        super::status_push::wait(PATH, 60_000).await;
    }
}

/// "1.6 s", "42 s", "1 min 26 s", "1 h 5 min".
pub(crate) fn duration_text(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0 s".into();
    }
    if seconds < 10.0 {
        return format!("{seconds:.1} s");
    }
    let s = seconds.round() as u64;
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => {
            if s % 60 == 0 {
                format!("{} min", s / 60)
            } else {
                format!("{} min {} s", s / 60, s % 60)
            }
        }
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// "23 of 50 flights".
pub(crate) fn parts_text(t: &Task) -> Option<String> {
    let (done, total) = (t.done?, t.total?);
    Some(match &t.unit {
        Some(unit) => format!("{done} of {total} {unit}"),
        None => format!("{done} of {total}"),
    })
}

pub(crate) fn percent_text(t: &Task) -> Option<String> {
    t.fraction.map(|f| format!("{:.0} %", (f * 100.0).floor()))
}

/// The task's time so far against the station's clock as this client
/// estimates it (never this device's own clock).
pub(crate) fn elapsed_s(t: &Task, station_now_ms: i64) -> f64 {
    let end = t.ended_ms.unwrap_or(station_now_ms.max(t.updated_ms));
    (end - t.started_ms).max(0) as f64 / 1000.0
}

/// The time left now: the station's estimate at its last update, less the
/// time since then.
pub(crate) fn left_s(t: &Task, station_now_ms: i64) -> Option<f64> {
    let since = (station_now_ms - t.updated_ms).max(0) as f64 / 1000.0;
    t.eta_s.map(|eta| (eta - since).max(0.0))
}

/// One line under the bar: stage, parts, percent, elapsed and the estimate.
pub(crate) fn detail_line(t: &Task, station_now_ms: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !t.stage.is_empty() {
        parts.push(t.stage.clone());
    }
    if t.active() {
        parts.extend(parts_text(t));
        parts.extend(percent_text(t));
    }
    parts.push(format!(
        "{} elapsed",
        duration_text(elapsed_s(t, station_now_ms))
    ));
    if t.active()
        && let Some(left) = left_s(t, station_now_ms)
    {
        parts.push(format!("about {} left", duration_text(left)));
    }
    parts.join(" · ")
}

/// How an ended task ended, in plain words.
pub(crate) fn outcome_text(t: &Task) -> Option<String> {
    let reason = t
        .error
        .as_deref()
        .map(|e| format!(": {e}"))
        .unwrap_or_default();
    match t.state.as_str() {
        "finished" => Some("Finished.".into()),
        "failed" => Some(format!("Failed{reason}")),
        "cancelled" => Some(format!("Cancelled{reason}")),
        "interrupted" => Some(format!("Interrupted{reason}")),
        _ => None,
    }
}

/// The header's indicator text while simulations run.
pub(crate) fn indicator_text(active: &[&Task]) -> Option<String> {
    match active {
        [] => None,
        [one] => Some(match percent_text(one) {
            Some(p) if one.state == "running" => format!("Simulation {p}"),
            _ if one.state == "queued" => "Simulation queued".into(),
            _ => "Simulation running".into(),
        }),
        many => Some(format!("{} simulations", many.len())),
    }
}

/// The small running indicator in the header's status row (every page). It
/// opens the Simulator; it never moves the header's other controls.
#[component]
pub(crate) fn HeaderIndicator(on_open: EventHandler<()>) -> Element {
    let Some(snapshot) = current() else {
        return rsx! {};
    };
    let active = snapshot.active();
    let Some(label) = indicator_text(&active) else {
        return rsx! {};
    };
    let title = active
        .iter()
        .map(|t| format!("{}: {}", t.label, t.stage))
        .collect::<Vec<_>>()
        .join("; ");
    rsx! {
        button { r#type: "button", class: "gs26-status-count", "data-sim-running": "{active.len()}", "data-active": "true",
            title: "{title}", "aria-label": "{label}. Open the Simulator.",
            style: "display:inline-flex;align-items:center;flex:0 0 auto;color:var(--gs-text);",
            onclick: move |_| on_open.call(()),
            "{label}"
        }
    }
}

/// The Simulator's progress card: each simulation in progress with its bar,
/// stage, parts, elapsed time, estimate and Cancel, then the ones that ended
/// lately with how they ended. `on_open` opens a finished result.
#[component]
pub(crate) fn ProgressPanel(
    #[props(default)] kinds: Vec<&'static str>,
    on_open: EventHandler<(String, String)>,
) -> Element {
    let mut message = use_signal(|| None::<(bool, String)>);
    let Some(snapshot) = current() else {
        return rsx! {};
    };
    let tasks: Vec<Task> = snapshot
        .tasks
        .iter()
        .filter(|t| kinds.is_empty() || kinds.contains(&t.kind.as_str()))
        .cloned()
        .collect();
    if tasks.is_empty() {
        return rsx! {};
    }
    let now = super::station_now_estimate_ms();
    let may_cancel = crate::auth::can_view_actions();
    let cancel = move |id: String| {
        let work = super::station_settings_request::post_captured::<_, Value>(
            &format!("{PATH}/{}/cancel", encode(&id)),
            &serde_json::json!({}),
            super::recording_download::ExportOwner::capture_ordinary_selected(|| true),
        );
        spawn(async move {
            message.set(Some(match work.await {
                Ok(_) => (true, "Stopping the simulation.".into()),
                Err(e) => (false, format!("Not stopped: {}", super::igt::refusal(&e))),
            }));
        });
    };
    // Active first (oldest first), then the ended ones (newest first).
    let mut active: Vec<&Task> = tasks.iter().filter(|t| t.active()).collect();
    active.sort_by_key(|t| t.started_ms);
    let mut ended: Vec<&Task> = tasks.iter().filter(|t| !t.active()).collect();
    ended.sort_by_key(|t| std::cmp::Reverse(t.ended_ms.unwrap_or(t.updated_ms)));
    let rows: Vec<Task> = active.into_iter().chain(ended).cloned().collect();
    rsx! {
        section { class: "gs-card", "data-sim-progress-panel": "", role: "status", "aria-live": "polite",
            style: "display:grid;gap:var(--gs-space-2);min-width:0;",
            h3 { style: "margin:0;", "Simulations" }
            for (t_key, t) in crate::telemetry_dashboard::list_keys::keyed(rows, |t: &Task| t.id.clone()) {
                div { key: "{t_key}", "data-sim-task": "{t.id}", "data-state": "{t.state}",
                    style: "display:grid;gap:4px;min-width:0;",
                    div { style: "display:flex;gap:var(--gs-space-2);align-items:center;flex-wrap:wrap;min-width:0;",
                        strong { style: "min-width:0;overflow-wrap:anywhere;", "{t.label}" }
                        span { class: badge(&t.state), "{state_label(&t.state)}" }
                    }
                    if t.active() {
                        progress { max: "1", value: t.fraction.map(|f| f.to_string()), "aria-label": "{t.label}", style: "width:100%;" }
                    }
                    span { "data-sim-task-detail": "", style: "font-size:var(--gs-text-sm);overflow-wrap:anywhere;", "{detail_line(&t, now)}" }
                    if let Some(outcome) = outcome_text(&t).filter(|_| t.state != "finished") {
                        p { class: "gs-notice gs-notice--warn", "data-sim-task-outcome": "", style: "margin:0;", "{outcome}" }
                    }
                    div { class: "gs-btn-row", style: "justify-content:flex-start;",
                        if t.active() && t.cancellable && may_cancel {
                            button { r#type: "button", class: "gs-btn gs-btn--danger", "data-sim-cancel": "{t.id}",
                                onclick: { let id = t.id.clone(); move |_| cancel(id.clone()) }, "Cancel" }
                        }
                        if let Some((kind, id)) = t.result.clone().filter(|_| t.state == "finished") {
                            button { r#type: "button", class: "gs-btn", "data-sim-open-result": "{id}",
                                onclick: move |_| on_open.call((kind.clone(), id.clone())), "Open result" }
                        }
                    }
                }
            }
            if let Some((ok, text)) = message() {
                p { class: if ok { "gs-lead" } else { "gs-notice gs-notice--warn" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

fn encode(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .collect()
}

fn state_label(state: &str) -> &'static str {
    match state {
        "queued" => "Queued",
        "running" => "Running",
        "finished" => "Finished",
        "failed" => "Failed",
        "cancelled" => "Cancelled",
        "interrupted" => "Interrupted",
        _ => "Unknown",
    }
}

fn badge(state: &str) -> &'static str {
    match state {
        "finished" => "gs-badge gs-badge--ok",
        "failed" | "interrupted" => "gs-badge gs-badge--danger",
        "cancelled" => "gs-badge gs-badge--warn",
        _ => "gs-badge gs-badge--info",
    }
}

#[cfg(test)]
#[path = "sim_progress_tests.rs"]
mod tests;

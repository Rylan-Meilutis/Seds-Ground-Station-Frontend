//! Saved runs use the public projection of a result.
use std::collections::BTreeMap;

use dioxus::prelude::*;
use gs_sim_core::api::{self, Description, Problem, Series};
use gs_sim_core::archive::{PublicResult, RunList, RunRow};
use gs_sim_core::form;
use serde_json::json;

use super::{Bridge, run_results};
#[path = "catalog_edit.rs"]
mod catalog_edit;
use crate::telemetry_dashboard::list_keys;

#[derive(Default)]
struct Library {
    loaded: Option<RunList>,
    reading: bool,
    reason: Option<String>,
    notice: Option<&'static str>,
    search: String,
    sort: String,
    revision: u64,
}

fn read_list(
    bridge: Bridge,
    mut library: Signal<Library>,
    search: String,
    sort: String,
    more: bool,
) {
    let mut state = library.write();
    if state.reading {
        return;
    }
    let cursor = state.loaded.as_ref().and_then(|list| list.cursor.clone());
    if more && cursor.is_none() {
        return;
    }
    let revision = state.revision;
    state.reading = true;
    state.reason = None;
    state.notice = None;
    drop(state);
    spawn(async move {
        let mut params = json!({"sort":sort,"search":search});
        if more {
            params["cursor"] = json!(cursor);
        }
        let result = bridge
            .call("runs.list", params)
            .await
            .and_then(api::get::<RunList>);
        let mut state = library.write();
        state.reading = false;
        if revision != state.revision {
            return;
        }
        match result {
            Ok(page) => {
                if more {
                    let result = state
                        .loaded
                        .get_or_insert_with(RunList::default)
                        .append(page);
                    state.reason = result.err();
                } else {
                    state.search = search;
                    state.sort = sort;
                    state.loaded = Some(page);
                }
            }
            Err(reason) => state.reason = Some(reason),
        }
    });
}

#[component]
pub(super) fn Catalog(bridge: Bridge, metric: bool, can_manage: bool) -> Element {
    let library = use_signal(Library::default);
    let mut search = use_signal(String::new);
    let mut sort = use_signal(|| "-created".to_owned());
    let mut first = use_signal(String::new);
    use_effect(move || read_list(bridge, library, String::new(), "-created".into(), false));

    let state = library.read();
    let rows = state
        .loaded
        .as_ref()
        .map(|list| list.runs.as_slice())
        .unwrap_or_default();
    let saved = rows
        .iter()
        .filter(|row| !row.in_queue())
        .cloned()
        .collect::<Vec<_>>();
    let queue = rows
        .iter()
        .filter(|row| row.in_queue())
        .cloned()
        .collect::<Vec<_>>();
    let picked = |id: &str| rows.iter().find(|row| row.run == id).cloned();
    let first_row = picked(&first.read());
    let can_page = state
        .loaded
        .as_ref()
        .is_some_and(|list| list.cursor.is_some());
    let displayed_search = state.search.clone();
    let displayed_sort = state.sort.clone();
    rsx! {
        section { class: "gs-card", aria_label: "Run library",
            div { class: "gs-form-row",
                label { r#for: "ff-run-search", "Search runs" }
                input { id: "ff-run-search", r#type: "search", value: "{search}", oninput: move |event| search.set(event.value()) }
            }
            div { class: "gs-form-row",
                label { r#for: "ff-run-sort", "Sort runs" }
                select { id: "ff-run-sort", value: "{sort}", onchange: move |event| sort.set(event.value()),
                    option { value: "-created", "Newest first" }
                    option { value: "created", "Oldest first" }
                    option { value: "name", "Name, A to Z" }
                    option { value: "-name", "Name, Z to A" }
                }
            }
            div { class: "gs-btn-row",
                button { r#type: "button", class: "gs-btn", disabled: state.reading,
                    onclick: move |_| read_list(bridge, library, search.peek().clone(), sort.peek().clone(), false),
                    if state.search == *search.read() && (state.sort.is_empty() || state.sort == *sort.read()) { "Refresh runs" } else { "Search runs" }
                }
            }
            if state.reading {
                p { class: "gs-disabled-reason", role: "status", "Reading runs…" }
            }
            if let Some(notice) = state.notice { p { role: "status", "{notice}" } }
            if let Some(reason) = &state.reason {
                p { class: "gs-notice gs-notice--warn", role: "status", "{reason}" }
                if state.loaded.is_some() { p { class: "gs-section-label", "Last read" } }
            }
            if state.loaded.is_some() {
                if rows.is_empty() {
                    p { class: "gs-empty", "No runs found." }
                } else {
                    RunRows { title: "Queue", rows: queue, bridge, can_manage: false, library, on_open: move |id| first.set(id) }
                    RunRows { title: "Saved runs", rows: saved, bridge, can_manage, library, on_open: move |id| first.set(id) }
                }
            }
            if can_page {
                div { class: "gs-btn-row",
                    button { r#type: "button", class: "gs-btn", disabled: state.reading,
                        onclick: move |_| read_list(bridge, library, displayed_search.clone(), displayed_sort.clone(), true), "Load more runs"
                    }
                }
            }
        }
        if let Some(row) = first_row {
            SavedResults { bridge, row, metric }
        }
    }
}

#[component]
fn RunRows(
    title: String,
    rows: Vec<RunRow>,
    bridge: Bridge,
    can_manage: bool,
    library: Signal<Library>,
    on_open: EventHandler<String>,
) -> Element {
    rsx! {
        section { aria_label: "{title}",
            h3 { class: "gs-section-label", "{title}" }
            if rows.is_empty() {
                p { class: "gs-empty", "No runs." }
            }
            for (row_key, row) in list_keys::keyed(rows, |row| row.run.clone()) {
                div { class: "gs-card", key: "{row_key}", "data-run-id": "{row.run}",
                    strong { "{row.caption()}" }
                    span { "{row.state_label()} · {row.created}" }
                    if row.pinned { span { class: "gs-badge gs-badge--info", "Pinned" } }
                    if can_manage { catalog_edit::RowActions { row: row.clone(), bridge, library } }
                    div { class: "gs-btn-row",
                        button { r#type: "button", class: "gs-btn", aria_label: "Open {row.caption()}",
                            onclick: move |_| on_open.call(row.run.clone()), "Open"
                        }
                    }
                }
            }
        }
    }
}

struct Opened {
    result: PublicResult,
    series: BTreeMap<String, Result<Series, String>>,
}

async fn open(bridge: Bridge, about: &Description, row: &RunRow) -> Result<Opened, String> {
    let result: PublicResult =
        api::get(bridge.call("runs.results", json!({"run":row.run})).await?)?;
    if result.run != row.run {
        return Err("The station returned results for another run.".into());
    }
    let mut series = BTreeMap::new();
    for graph in form::graphs(about, &row.kind) {
        let columns: Vec<_> = graph.columns.iter().map(|column| &column.name).collect();
        let params = json!({"run":row.run,"columns":columns,"points":1000});
        let answer = bridge.call("runs.series", params).await.and_then(api::get);
        series.insert(graph.id.clone(), answer);
    }
    Ok(Opened { result, series })
}

#[component]
fn SavedResults(bridge: Bridge, row: RunRow, metric: bool) -> Element {
    let opened = use_resource(use_reactive((&row,), move |(row,)| async move {
        let selected = row.run.clone();
        let result: Result<_, String> = async {
            let about: Description = api::get(bridge.call("system.describe", json!({})).await?)?;
            if about.format != form::FORMAT {
                return Err("This FlightForge needs a newer app.".into());
            }
            let run = open(bridge, &about, &row).await?;
            Ok((about, run))
        }
        .await;
        (selected, result)
    }));
    let snapshot = opened.read();
    let Some((_, result)) = snapshot.as_ref().filter(|(id, _)| id == &row.run) else {
        return rsx! { p { role: "status", "Reading results…" } };
    };
    let (about, run) = match result {
        Ok(data) => data,
        Err(reason) => {
            return rsx! { p { class: "gs-notice gs-notice--warn", role: "status", "{reason}" } };
        }
    };
    rsx! {
        h3 { class: "gs-section-label", "{row.caption()}" }
        {messages(&run.result.messages)}
        {run_results::figures(about, &run.result.results, metric)}
        {run_results::graphs(about, &row.kind, &run.series, metric)}
    }
}

fn messages(problems: &[Problem]) -> Element {
    rsx! {
        for (reason_key, reason) in list_keys::keyed(problems, |reason| format!("{:?}-{}", reason.field, reason.code)) {
            p { key: "{reason_key}", class: "gs-notice gs-notice--warn", "{reason.text}" }
        }
    }
}

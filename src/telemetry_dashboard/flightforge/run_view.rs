//! New run and Run and results, drawn from the worker's description.
use dioxus::prelude::*;
use gs_sim_core::api::{Problem, State, Type};
use gs_sim_core::form::{self, Item};
use gs_sim_core::run::Page;
use serde_json::Value;

use super::run_results;
use super::run_units::{DisplayUnit, NO_ABSOLUTE, NO_GAUGE, compact};
use crate::telemetry_dashboard::map::place_preview::{PlaceEditor, SavedSite};
use crate::telemetry_dashboard::{
    info_modal::InfoButton, list_keys, remembered_details, settings::number_field::NumberWithUnit,
};

#[component]
pub(super) fn RunView(
    page: Signal<Page>,
    results: bool,
    loading: bool,
    metric: bool,
    on_change: EventHandler<()>,
    on_started: EventHandler<()>,
) -> Element {
    let state = page.read();
    rsx! {
        if let Some(error) = &state.error {
            p { class: "gs-notice gs-notice--warn", role: "alert", "{error}" }
        }
        if results {
            {result_view(page, metric, loading, on_change)}
        } else if state.motor.is_none() && state.motors.is_empty() {
            if loading && state.error.is_none() {
                p { class: "gs-lead", role: "status", "Loading run options…" }
            } else if state.error.is_none() {
                p { class: "gs-empty", "No motors available." }
            }
        } else {
            {new_run(page, metric, loading, on_change, on_started)}
        }
    }
}

#[derive(Clone)]
pub(super) struct OptionRow {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) reason: Option<String>,
}

pub(super) fn choice(
    label: &str,
    value: &str,
    options: Vec<OptionRow>,
    changed: EventHandler<String>,
) -> Element {
    if options.is_empty() {
        return rsx! { p { class: "gs-empty", "No choices for {label}." } };
    }
    rsx! {
        div { class: "gs-form-row",
            span { class: "gs-form-label", "{label}" }
            if options.len() <= 3 {
                div { class: "gs-btn-row", role: "group", "aria-label": "{label}",
                    for (choice_key, row) in list_keys::keyed(&options, |row| row.id.clone()) {
                        {let id = row.id.clone();
                        rsx! {
                            button { key: "{choice_key}", class: if value == row.id { "gs-btn" } else { "gs-btn gs-btn--ghost" }, r#type: "button",
                                "aria-pressed": (value == row.id).to_string(), disabled: row.reason.is_some(),
                                onclick: move |_| changed.call(id.clone()),
                                if value == row.id { span { aria_hidden: "true", "✓" } }
                                "{row.label}"
                            }
                        }}
                    }
                }
            } else {
                select { "aria-label": "{label}", value: "{value}", onchange: move |e| changed.call(e.value()),
                    if !options.iter().any(|row| row.id == value) {
                        option { value: "", selected: true, "Choose an option" }
                    }
                    for (option_key, row) in list_keys::keyed(&options, |row| row.id.clone()) {
                        option { key: "{option_key}", value: "{row.id}", selected: row.id == value,
                            disabled: row.reason.is_some(), "{row.label}" }
                    }
                }
            }
        }
        for (reason_key, row) in list_keys::keyed(options.iter().filter(|row| row.reason.is_some()), |row| row.id.clone()) {
            p { key: "{reason_key}", class: "gs-disabled-reason", "{row.reason.as_deref().unwrap_or_default()}" }
        }
    }
}

fn new_run(
    mut page: Signal<Page>,
    metric: bool,
    loading: bool,
    on_change: EventHandler<()>,
    on_started: EventHandler<()>,
) -> Element {
    let state = page.read();
    let motors = state
        .motors
        .iter()
        .map(|motor| OptionRow {
            id: motor.id.clone(),
            label: motor.id.clone(),
            reason: None,
        })
        .collect();
    let kinds = state
        .about
        .kinds
        .iter()
        .map(|kind| OptionRow {
            id: kind.id.clone(),
            label: kind.label.clone(),
            reason: form::refused(kind),
        })
        .collect();
    let selected = state
        .motor
        .as_ref()
        .map(|motor| motor.motor.as_str())
        .unwrap_or("");
    let disabled = !state.can_run();
    let reason = if let Some(problem) = state
        .checked
        .as_ref()
        .and_then(|check| check.problems.first())
    {
        problem.text.as_str()
    } else if let Some(message) = state.error.as_deref() {
        message
    } else if state
        .progress
        .as_ref()
        .is_some_and(|progress| !progress.state.ended())
    {
        "A run is already in progress."
    } else if loading {
        "Waiting for FlightForge."
    } else {
        "Check the inputs before starting."
    };
    let epoch = state
        .motor
        .as_ref()
        .map(|motor| motor.hash.as_str())
        .unwrap_or("");
    rsx! {
        section { class: "gs-card",
            header { class: "gs-section-header", h3 { "Run options" } }
            {choice("Motor", selected, motors, EventHandler::new(move |id: String| {
                page.write().choose_motor(&id);
                on_change.call(());
            }))}
            {choice("Run type", &state.kind, kinds, EventHandler::new(move |id: String| {
                page.write().choose_kind(&id);
                on_change.call(());
            }))}
            if state.motor.is_none() && loading { p { class: "gs-lead", role: "status", "Loading inputs…" } }
        }
        for (group_key, group) in list_keys::keyed(state.sections(), |group| {
            let id = group.items.first().map(|item| item.input.group.as_str()).unwrap_or_default();
            format!("{epoch}-{id}")
        }) {
            section { key: "{group_key}", class: "gs-card",
                if group.advanced {
                    {
                        let group_id = group.items.first().map(|item| item.input.group.as_str()).unwrap_or_default();
                        rsx! {
                            remembered_details::RememberedDetails {
                                section_id: "flightforge.inputs.{group_id}",
                                summary: rsx! { "{group.label}" },
                                {fields(page, &group.items, metric, on_change)}
                            }
                            if !remembered_details::is_open(&format!("flightforge.inputs.{group_id}"), false) {
                                for (issue_key, (field, issue)) in list_keys::keyed(
                                    group.items.iter().filter_map(|item| Some((item.input, state.problem(item)?))),
                                    |(field, _)| field.name.clone()
                                ) {
                                    p { key: "{issue_key}", class: "gs-notice gs-notice--warn",
                                        strong { "{field.label}. " } "{issue}" }
                                }
                            }
                        }
                    }
                } else {
                    header { class: "gs-section-header", h3 { "{group.label}" } }
                    {fields(page, &group.items, metric, on_change)}
                }
            }
        }
        if state.supports_places() {
            PlaceEditor {on_choose:move |place|{
                page.write().select_place(place);
                on_change.call(());
            }}
            if let Some(place)=state.conditions.place.as_ref() {
                SavedSite { place:place.clone() }
            }
        } else {
            PlaceEditor {}
            p {class:"gs-disabled-reason","This station cannot save locations with runs."}
        }
        {problems(state.other_problems())}
        if !state.missing().is_empty() {
            InfoButton { full_size: true, title: "Available features", body: state.missing().join("\n\n") }
        }
        div { class: "gs-btn-row",
            button { class: "gs-btn gs-btn--primary", r#type: "button", disabled,
                onclick: move |_| {
                    if !page.peek().can_run() { return; }
                    let mut random = [0_u8; 16];
                    if getrandom::fill(&mut random).is_err() {
                        page.write().error = Some("Could not create a run ID. Try again.".into());
                        return;
                    }
                    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
                    page.write().start(&format!("j-{suffix}"));
                    on_change.call(());
                    on_started.call(());
                }, "Run simulation"
            }
        }
        if disabled { p { class: "gs-disabled-reason", "{reason}" } }
    }
}

fn fields(
    page: Signal<Page>,
    items: &[Item<'_>],
    metric: bool,
    changed: EventHandler<()>,
) -> Element {
    rsx! {
        for (input_key, item) in list_keys::keyed(items, |item| item.input.name.clone()) {
            div { key: "{input_key}", {field(page, item, metric, changed)} }
        }
    }
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        _ => String::new(),
    }
}

fn field(
    mut page: Signal<Page>,
    item: &Item<'_>,
    metric: bool,
    changed: EventHandler<()>,
) -> Element {
    let state = page.read();
    let input = item.input;
    let label = input.label.as_str();
    let name = input.name.clone();
    let unit = DisplayUnit::new(&input.unit, metric);
    let unit_name = unit.label.to_owned();
    let wire = state
        .typed
        .get(&name)
        .cloned()
        .unwrap_or_else(|| scalar(&item.field.default));
    let display = wire
        .parse::<f64>()
        .ok()
        .map(|value| compact(unit.display(value)))
        .unwrap_or(wire.clone());
    let issue = state.problem(item);
    let words = input.words.clone();
    let source_unit = input.unit.clone();
    let update = EventHandler::new(move |text: String| {
        let is_word = words.iter().any(|word| scalar(&word.value) == text);
        let wire = if is_word {
            text
        } else {
            DisplayUnit::new(&source_unit, metric).wire_text(&text)
        };
        page.write().enter(&name, &wire, &edit_time());
        changed.call(());
    });
    let options = input
        .choices
        .iter()
        .map(|choice| OptionRow {
            id: scalar(&choice.value),
            label: choice.label.clone(),
            reason: None,
        })
        .collect();
    let help = [
        input.help.as_str(),
        item.field.source.as_deref().unwrap_or_default(),
    ]
    .into_iter()
    .filter(|text| !text.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n");
    rsx! {
        if let Some(notice) = item.notice() {
            span { class: "gs-section-label", "{label}" }
            p { class: "gs-disabled-reason", "{notice}" }
        } else {
            if input.unit == "psia" {
                div { class: "gs-disabled-reason", "{NO_GAUGE}" }
                if !display.is_empty() { small { "{display} psia" } }
            }
            match input.kind {
                Type::Number if input.words.is_empty() => rsx! {
                    div { class: "gs-form-row",
                        NumberWithUnit {
                            label: label.to_owned(), value: display.clone(), unit: unit_name.clone(),
                            quiet: true, optional: true, invalid: issue.is_some(), reset: u64::from(metric),
                            oninput: move |text: String| update.call(text),
                        }
                    }
                },
                Type::Number => rsx! {
                    label { class: "gs-form-row",
                        span { class: "gs-form-label", "{label} {unit_name}" }
                        input { r#type: "text", "aria-label": "{label}", value: "{display}",
                            "aria-invalid": issue.is_some().to_string(),
                            oninput: move |e| update.call(e.value()) }
                    }
                    {choice("Other values", &wire, input.words.iter().map(|word| OptionRow {
                        id: scalar(&word.value), label: word.label.clone(), reason: None
                    }).collect(), update)}
                },
                Type::Choice => choice(label, &wire, options, update),
                Type::Switch => choice(label, &wire, [
                    OptionRow {id:"true".into(), label:"On".into(), reason:None},
                    OptionRow {id:"false".into(), label:"Off".into(), reason:None},
                ].into(), update),
                _ => rsx! {},
            }
        }
        if input.unit == "psig" { small { "{NO_ABSOLUTE}" } }
        if let Some(issue) = issue {
            p { class: "gs-notice gs-notice--warn", "{issue}" }
        }
        if !help.is_empty() { InfoButton { full_size: true, title: label.to_owned(), body: help } }
    }
}

// This timestamp describes the user's own input. Station progress and freshness use the host.
use crate::telemetry_dashboard::map::place_preview::now_rfc3339 as edit_time;

fn problems<'a>(list: impl IntoIterator<Item = &'a Problem>) -> Element {
    rsx! {
        for (message_key, problem) in list_keys::keyed(list, |problem| format!("{}-{}", problem.code, problem.field.as_deref().unwrap_or_default())) {
            p { key: "{message_key}", class: "gs-notice gs-notice--warn", "{problem.text}" }
        }
    }
}

pub(super) fn state_label(state: State) -> &'static str {
    match state {
        State::Queued => "Queued",
        State::Waiting => "Waiting",
        State::Running => "Running",
        State::Cancelling => "Cancelling",
        State::Finished => "Finished",
        State::PartlyFailed => "Partly finished",
        State::Failed => "Failed",
        State::Cancelled => "Cancelled",
    }
}

fn result_view(
    mut page: Signal<Page>,
    metric: bool,
    loading: bool,
    changed: EventHandler<()>,
) -> Element {
    let state = page.read();
    let Some(progress) = &state.progress else {
        return rsx! {
            if loading && state.error.is_none() { p { class: "gs-lead", role: "status", "Loading run…" } }
            else if state.error.is_none() { p { class: "gs-empty", "No run selected." } }
        };
    };
    let badge = match progress.state {
        State::Finished => "gs-badge gs-badge--ok",
        State::Failed => "gs-badge gs-badge--danger",
        State::PartlyFailed | State::Waiting | State::Cancelled => "gs-badge gs-badge--warn",
        _ => "gs-badge gs-badge--info",
    };
    rsx! {
        section { class: "gs-card",
            header { class: "gs-section-header",
                h3 { "Progress" }
                span { class: badge, role: "status", "{state_label(progress.state)}" }
            }
            if progress.total > 0 {
                progress { max: progress.total.to_string(), value: progress.done.to_string(), "aria-label": "Run progress" }
                span { "{progress.done} of {progress.total} complete" }
            }
            if progress.failed > 0 { p { class: "gs-notice gs-notice--warn", "{progress.failed} failed" } }
            if let Some(reason) = &progress.reason { p { class: "gs-notice gs-notice--warn", "{reason.text}" } }
            if state.from_saved { p { class: "gs-lead", "Using a saved result." } }
            if !progress.state.ended() && progress.state != State::Cancelling {
                div { class: "gs-btn-row",
                    button { class: "gs-btn", r#type: "button", disabled: loading, onclick: move |_| {
                        page.write().cancel();
                        changed.call(());
                    }, "Cancel run" }
                }
                if loading { p { class: "gs-disabled-reason", "Waiting for FlightForge." } }
            }
        }
        if let Some(run) = &state.run {
            if !run.model_current { p { class: "gs-notice gs-notice--warn", "This result uses an earlier model." } }
            if !run.tables_here { p { class: "gs-notice gs-notice--warn", "The original tables are unavailable." } }
            {problems(run.error.iter().chain(&run.messages))}
            if let Some(place)=run.conditions.as_ref().and_then(|c|c.place.as_ref()) {
                SavedSite {place:place.clone()}
            }
            {run_results::figures(&state.about, &run.results, metric)}
            {run_results::graphs(&state.about, &run.kind, &state.series, metric)}
        }
    }
}

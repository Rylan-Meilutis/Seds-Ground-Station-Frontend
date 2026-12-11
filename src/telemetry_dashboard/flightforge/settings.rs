//! FlightForge worker settings. Only explicit Save submits a revision and edited values.
use std::collections::BTreeMap;

use dioxus::prelude::*;
use gs_sim_core::api;
use gs_sim_core::settings::{Document, Setting};
use serde_json::json;

use super::Bridge;
use super::run_units::{DisplayUnit, NO_ABSOLUTE, NO_GAUGE, compact};
use crate::telemetry_dashboard::{
    info_modal::InfoButton, list_keys, settings::number_field::NumberWithUnit,
};

fn display(setting: &Setting, value: i64, metric: bool) -> String {
    let unit = DisplayUnit::new(&setting.unit, metric);
    if unit.display(1.0) == 1.0 && unit.display(0.0) == 0.0 {
        value.to_string()
    } else {
        compact(unit.display(value as f64))
    }
}

#[derive(Clone)]
struct Draft {
    text: String,
    metric: bool,
}

fn changes(
    doc: &Document,
    drafts: &BTreeMap<String, Draft>,
) -> Result<BTreeMap<String, i64>, String> {
    let wire = drafts
        .iter()
        .map(|(id, draft)| {
            let text = match doc.values.get(id) {
                Some(field) => DisplayUnit::new(&field.unit, draft.metric).wire_text(&draft.text),
                None => draft.text.clone(),
            };
            (id.clone(), text)
        })
        .collect();
    doc.changes(&wire)
}

#[derive(Default)]
struct Editor {
    current: Option<Document>,
    drafts: BTreeMap<String, Draft>,
    busy: bool,
    reason: Option<String>,
    notice: Option<&'static str>,
}

fn load(bridge: Bridge, mut editor: Signal<Editor>) {
    if editor.peek().busy {
        return;
    }
    editor.write().busy = true;
    spawn(async move {
        let result = bridge
            .call("settings.get", json!({}))
            .await
            .and_then(api::get::<Document>);
        let mut state = editor.write();
        state.busy = false;
        state.notice = None;
        match result {
            Ok(doc) => {
                state.reason = None;
                state.drafts.retain(|id, _| doc.values.contains_key(id));
                if !state.drafts.is_empty() {
                    state.notice = Some("Settings reloaded. Review your changes.");
                }
                state.current = Some(doc);
            }
            Err(reason) => state.reason = Some(reason),
        }
    });
}

fn save(bridge: Bridge, mut editor: Signal<Editor>) {
    let mut state = editor.write();
    if state.busy {
        return;
    }
    let Some(doc) = &state.current else { return };
    let Ok(values) = changes(doc, &state.drafts) else {
        return;
    };
    if values.is_empty() {
        return;
    }
    let params = json!({"revision":doc.revision,"values":values});
    state.busy = true;
    state.reason = None;
    state.notice = Some("Saving settings…");
    drop(state);
    spawn(async move {
        let result = bridge
            .call("settings.set", params)
            .await
            .and_then(api::get::<Document>);
        let mut state = editor.write();
        state.busy = false;
        match result {
            Ok(saved) => {
                state.current = Some(saved);
                state.drafts.clear();
                state.notice = Some("Saved.");
            }
            Err(reason) => {
                state.notice = None;
                state.reason = Some(reason);
            }
        }
    });
}

#[component]
pub(super) fn Settings(bridge: Bridge, metric: bool) -> Element {
    let mut editor = use_signal(Editor::default);
    use_effect(move || load(bridge, editor));
    let state = editor.read();
    let disabled_reason = if state.busy {
        Some(state.notice.unwrap_or("Reading settings…").to_owned())
    } else if let Some(doc) = &state.current {
        match changes(doc, &state.drafts) {
            Ok(values) if values.is_empty() => Some("No changes to save.".into()),
            Ok(_) => None,
            Err(reason) => Some(reason),
        }
    } else {
        None
    };
    rsx! {
        section { class: "gs-card", aria_label: "Worker settings",
            if let Some(reason) = &state.reason {
                p { class: "gs-notice gs-notice--warn", role: "status", "{reason}" }
                if state.current.is_some() { p { class: "gs-section-label", "Last read" } }
            }
            if let Some(notice) = state.notice.filter(|_| !state.busy) { p { role: "status", "{notice}" } }
            if let Some(doc) = &state.current {
                if doc.values.is_empty() {
                    p { class: "gs-empty", "No settings are available." }
                }
                for (setting_key, (id, setting)) in list_keys::keyed(&doc.values, |(id, _)| id.to_string()) {
                    {
                        let label = setting.label(id);
                        let input_id = format!("ff-setting-{id}");
                        let draft = state.drafts.get(id);
                        let text = match draft {
                            Some(draft) if draft.metric != metric => setting.parse(id, &DisplayUnit::new(&setting.unit, draft.metric).wire_text(&draft.text))
                                .map(|value| display(setting, value, metric)).unwrap_or_else(|_| draft.text.clone()),
                            Some(draft) => draft.text.clone(),
                            None => display(setting, setting.value, metric),
                        };
                        let unit = DisplayUnit::new(&setting.unit, metric);
                        let integer = unit.display(0.0) == 0.0 && unit.display(1.0) == 1.0;
                        let field = id.clone();
                        let previous = display(setting, setting.value, metric);
                        rsx! {
                            div { key: "{setting_key}", class: "gs-form-row",
                                div { class: "gs-section-header",
                                    label { r#for: "{input_id}", "{label}" }
                                    if !setting.help.is_empty() {
                                        InfoButton { full_size: true, title: label.clone(), body: setting.help.clone() }
                                    }
                                }
                                if setting.unit == "psia" {
                                    div { class: "gs-disabled-reason", "{NO_GAUGE}" }
                                    small { "{previous} psia" }
                                }
                                NumberWithUnit {
                                    id: input_id.clone(), aria_label: label.clone(), value: text, unit: unit.label.to_owned(),
                                    integer, min: display(setting, setting.min.max(0), metric), max: display(setting, setting.max, metric),
                                    step: if integer { "1" } else { "any" }, disabled: state.busy,
                                    oninput: move |text: String| {
                                        let mut state = editor.write();
                                        state.drafts.insert(field.clone(), Draft { text, metric });
                                        state.notice = None;
                                    },
                                }
                                if setting.unit == "psig" { small { "{NO_ABSOLUTE}" } }
                                if draft.is_some() && setting.unit != "psia" {
                                    span { class: "gs-disabled-reason", "Saved value {previous} {unit.label}" }
                                } else {
                                    span { class: "gs-disabled-reason", "{setting.origin_label()}" }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "gs-btn-row",
                if state.current.as_ref().is_some_and(|doc| !doc.values.is_empty()) {
                    button { class: "gs-btn gs-btn--primary", r#type: "button", disabled: disabled_reason.is_some(),
                        onclick: move |_| save(bridge, editor), "Save settings"
                    }
                }
                button { class: "gs-btn", r#type: "button", disabled: state.busy,
                    onclick: move |_| load(bridge, editor), "Reload settings"
                }
            }
            if let Some(reason) = disabled_reason {
                p { class: "gs-disabled-reason", role: "status", "{reason}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> Document {
        serde_json::from_value(json!({"revision":7,"values":{
            "window": {"value":1500,"min":100,"max":5000,"unit":"ms","origin":"safe","help":"Example duration."},
            "keep_days": {"value":3,"min":1,"max":8,"unit":"days","origin":"safe","help":"Example retention."}
        }})).unwrap()
    }

    #[test]
    fn drafts_keep_wire_integers_and_leave_other_settings_out() {
        let doc = document();
        let mut drafts = BTreeMap::from([(
            "window".into(),
            Draft {
                text: "1.25".into(),
                metric: true,
            },
        )]);
        assert_eq!(
            changes(&doc, &drafts).unwrap(),
            BTreeMap::from([("window".into(), 1250)])
        );
        drafts.get_mut("window").unwrap().text = "1.2505".into();
        assert!(changes(&doc, &drafts).is_err());
        drafts.get_mut("window").unwrap().text = "1.5".into();
        assert!(changes(&doc, &drafts).unwrap().is_empty());
    }
}

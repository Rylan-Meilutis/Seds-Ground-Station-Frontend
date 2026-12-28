//! Ordinary station preferences are saved only by an explicit gesture.
use super::{
    Catalog, Control, Draft, Edits, List, Preference, Update, control_of, format_value, refusal,
};
use crate::telemetry_dashboard::{
    list_keys,
    settings::{form_controls, info_modal, station_settings_request},
};
use dioxus::prelude::*;

#[component]
pub(in crate::telemetry_dashboard::settings::station_parameters) fn SitePreferences(
    catalog: Catalog,
    section: String,
    on_loaded: EventHandler<List>,
    on_reopen: EventHandler<()>,
) -> Element {
    let factory = station_settings_request::use_factory();
    let mut edits = use_signal(Edits::default);
    let mut busy = use_signal(|| false);
    let mut must_reload = use_signal(|| false);
    let mut result = use_signal(|| None::<(bool, &'static str, String)>);
    let mut reset = use_signal(|| 0_u64);
    let pending = edits.read().update(&catalog, &section);
    let request = pending.as_ref().ok().and_then(|v| v.clone());
    let reason = catalog
        .blocked()
        .map(str::to_owned)
        .or_else(|| pending.as_ref().err().cloned());
    let changed = !edits.read().values.is_empty();
    let stale = changed && edits.read().base != catalog.stamp();
    // Subscribe to connection changes so an obsolete scope cannot leave an
    // apparently enabled Save button. Reload captures a fresh, deliberate read.
    let _socket = *crate::telemetry_dashboard::WS_CONNECTED_SIGNAL.read();
    let _epoch = *crate::telemetry_dashboard::WS_EPOCH.read();
    let current = factory.current();
    let fields_disabled =
        busy() || !current || must_reload() || stale || catalog.blocked().is_some();
    let no_change = matches!(&pending, Ok(None));
    let save_disabled = fields_disabled || request.is_none();
    let rows = catalog.rows_in(&section);
    let can_edit = rows.iter().any(|r| r.parameter.editable);
    let mut submit = move |body: Update| {
        if *busy.peek() || *must_reload.peek() || !factory.current() {
            return;
        }
        let owner = factory.capture();
        let request = station_settings_request::put_captured_with_reason::<_, List>(
            super::super::PATH,
            &body,
            owner,
            refusal,
        );
        busy.set(true);
        result.set(None);
        spawn(async move {
            let outcome = request.await;
            if !factory.current() {
                return;
            }
            match outcome {
                Ok(_) => {
                    let fresh = factory.get::<List>(super::super::PATH).await;
                    if !factory.current() {
                        return;
                    }
                    edits.set(Edits::default());
                    reset += 1;
                    match fresh {
                        Ok(next) => {
                            let confirmed = next.site.confirms(&body);
                            on_loaded.call(next);
                            must_reload.set(false);
                            result.set(Some(if confirmed {
                                (true, "Saved.", "Saved.".into())
                            } else {
                                (false, "Check saved values.", "The station reports different values. Review the current settings.".into())
                            }));
                        }
                        Err(_) => {
                            must_reload.set(true);
                            result.set(Some((
                                false,
                                "Save acknowledged.",
                                "Saved. Reload to see the station's current values.".into(),
                            )));
                        }
                    }
                }
                Err(error) => {
                    must_reload.set(true);
                    result.set(Some((false, "Not saved.", error)));
                }
            }
            busy.set(false);
        });
    };
    let reload = move |_| {
        if !factory.current() {
            on_reopen.call(());
            return;
        }
        if *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            let response = factory.get::<List>(super::super::PATH).await;
            if !factory.current() {
                return;
            }
            match response {
                Ok(next) => {
                    on_loaded.call(next);
                    edits.set(Edits::default());
                    reset += 1;
                    must_reload.set(false);
                    result.set(Some((true, "Reloaded.", "Reloaded.".into())));
                }
                Err(error) => {
                    must_reload.set(true);
                    result.set(Some((
                        false,
                        "Could not reload.",
                        super::super::super::igt::refusal(&error),
                    )));
                }
            }
            busy.set(false);
        });
    };
    let mut groups: Vec<(String, Vec<Preference>)> = Vec::new();
    for row in &rows {
        let name = &row.parameter.group;
        match groups.iter_mut().find(|(existing, _)| existing == name) {
            Some((_, items)) => items.push((*row).clone()),
            None => groups.push((name.clone(), vec![(*row).clone()])),
        }
    }
    rsx! {
        section { class: "gs-card gs26-station-card", "data-site-preferences":"",
            h3 { "Station preferences" }
            if groups.is_empty() && reason.is_none() {
                p { class:"gs-empty", role:"status", "No station preferences are listed." }
            }
            for (group_key, (name, items)) in list_keys::keyed(groups, |(group,_)| group.clone()) {
                div { key:"{group_key}", "data-site-preference-group":"",
                    if !name.trim().is_empty() { h4 { "{name}" } }
                    for (row_key, row) in list_keys::keyed(items, |p| p.parameter.id.clone()) {
                        {
                            let id = row.parameter.id.clone();
                            let draft = edits.read().values.get(&id).cloned();
                            let snapshot = catalog.clone();
                            rsx! {
                                PreferenceField { key:"{row_key}", row, draft, disabled:fields_disabled, reset:reset(),
                                    on_edit: move |draft| {
                                        if fields_disabled { return; }
                                        edits.write().edit(&snapshot, &id, draft);
                                        result.set(None);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !current {
                p { class:"gs-disabled-reason", role:"status", "Connection changed. Reload." }
            } else if let Some(problem) = reason {
                div { class:"gs-disabled-reason", role:"status",
                    PreferenceMessage { summary:"Review settings.", title:"Preference details", text:problem }
                }
            }
            if let Some((ok, summary, text)) = result() {
                div { class:if ok {"gs-notice"} else {"gs-notice gs-notice--warn"},
                    role:if ok {"status"} else {"alert"}, "data-site-preferences-result":if ok {"ok"} else {"refused"},
                    PreferenceMessage { summary, title:"Station response", text }
                }
            }
            div { class:"gs-btn-row",
                if can_edit {
                    button { r#type:"button", class:"gs-btn gs-btn--primary", "data-site-preferences-save":"",
                        disabled:save_disabled, onclick:move |_| {
                            if let Some(update) = request.clone() { submit(update); }
                        }, if busy() { "Working…" } else { "Save" }
                    }
                }
                button { r#type:"button", class:"gs-btn gs-btn--ghost", disabled:busy() && current, onclick:reload, "Reload" }
            }
            if can_edit && !fields_disabled && no_change {
                p { class:"gs-disabled-reason", "Change a preference to save." }
            }
        }
    }
}

#[component]
pub(super) fn PreferenceField(
    row: Preference,
    draft: Option<Draft>,
    disabled: bool,
    reset: u64,
    on_edit: EventHandler<Draft>,
) -> Element {
    let p = &row.parameter;
    let value = match &draft {
        Some(Draft::Text(text)) => text.clone(),
        Some(Draft::Default) => format_value(p.default),
        None => format_value(p.value),
    };
    let disabled = disabled || !p.editable || !row.well_defined();
    let id = format!("gs-site-pref-{}", p.id);
    let unit = p.unit.clone();
    let is_choice = !row.parameter.choices.is_empty();
    // A boolean is the same on/off switch as an ordinary station-parameter
    // row; flipping it only stages the value for Save.
    let switch = control_of(p) == Control::Switch;
    let on = value == "1";
    let current_label = p
        .choices
        .iter()
        .find(|c| format_value(c.value) == value)
        .map(|c| c.label.clone())
        .unwrap_or_default();
    let permission_reason = row.disabled_reason.as_deref().unwrap_or("View only.");
    rsx! {
        div { class:"gs-form-row", "data-site-preference":"{p.id}",
            div { class:"gs26-info-heading",
                if is_choice { span { "{p.label}" } }
                else { label { r#for:"{id}", "{p.label}" } }
                if !p.help.is_empty() { info_modal::InfoButton { title:p.label.clone(), body:p.help.clone() } }
            }
            if switch {
                label { class:"gs26-station-switch", style:"display:inline-flex;gap:8px;align-items:center;min-width:0;",
                    input { id:"{id}", r#type:"checkbox", role:"switch", "data-site-preference-switch":"",
                        aria_label:"{p.label}", checked:on, "aria-checked":"{on}", disabled,
                        style:"width:20px;height:20px;flex:none;margin:0;",
                        onchange:move |event: Event<FormData>| on_edit.call(Draft::Text(if event.checked() { "1".into() } else { "0".into() })),
                    }
                    span { aria_hidden:"true", "{current_label}" }
                }
            } else if is_choice && row.parameter.choices.len() <= form_controls::MAX_BUTTON_CHOICES {
                div { class:"gs-btn-row", role:"group", aria_label:"{p.label}",
                    for (choice_key, choice) in list_keys::keyed(row.parameter.choices.clone(), |c|format_value(c.value)) {
                        {
                            let number = format_value(choice.value);
                            let active = number == value;
                            rsx! {
                                button { key:"{choice_key}", r#type:"button", class:if active {"gs-btn"} else {"gs-btn gs-btn--ghost"}, aria_pressed:active, disabled,
                                    onclick:move |_| on_edit.call(Draft::Text(number.clone())), "{choice.label}"
                                }
                            }
                        }
                    }
                }
            } else if is_choice {
                form_controls::SettingSelect { label:String::new(), aria_label:p.label.clone(), id:id.clone(), value,
                    options:row.parameter.choices.iter().map(|choice|form_controls::SelectOption::new(format_value(choice.value),choice.label.clone())).collect::<Vec<_>>(),
                    disabled, onchange:move |text|on_edit.call(Draft::Text(text))
                }
            } else {
                form_controls::NumberWithUnit { label:String::new(), aria_label:p.label.clone(), id, unit,
                    value, min:format_value(p.min), max:format_value(p.max),
                    step:p.step.map(format_value).unwrap_or_else(|| "any".into()),
                    integer:p.kind=="integer", disabled, reset, quiet:true,
                    oninput:move |text|on_edit.call(Draft::Text(text))
                }
            }
            if let Some(message) = row.saved_value_error.as_ref().filter(|reason| !reason.trim().is_empty()) {
                div { class: "gs-notice gs-notice--warn", role: "status",
                    PreferenceMessage { summary:"Saved value changed.", title:"Saved value", text:message.clone() }
                }
            }
            if !p.editable {
                div { class:"gs-disabled-reason",
                    PreferenceMessage { summary:"View only.", title:"Preference access", text:permission_reason.to_owned() }
                }
            }
            if p.editable && (p.configured || draft.is_some()) {
                if matches!(draft,Some(Draft::Default)) {
                    p { class:"gs26-station-note", "The default will be used when saved." }
                } else {
                    div { class:"gs-btn-row",
                        button { r#type:"button", class:"gs-btn gs-btn--ghost", disabled,
                            onclick:move |_|on_edit.call(Draft::Default), "Use default"
                        }
                    }
                }
            }
        }
    }
}

/// Keep unrestricted station prose accessible without crowding a phone at
/// large text. The detail dialog receives the exact string from the station.
#[component]
fn PreferenceMessage(summary: &'static str, title: &'static str, text: String) -> Element {
    if text.chars().count() <= 24 {
        return rsx! { span { "{text}" } };
    }
    rsx! {
        div { class:"gs26-info-heading", span { "{summary}" }
            info_modal::InfoButton { title:title.to_owned(), body:text, full_size:true }
        }
    }
}

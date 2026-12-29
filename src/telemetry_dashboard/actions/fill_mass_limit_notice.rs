//! The station's fill mass limit (GSE status `fill_mass_limit`).
//!
//! The station refuses to open the fill valve once the tank holds its limit,
//! and an operator may switch that refusal off. Every text, the switch and its
//! confirmation come from the station; a station without the field shows
//! nothing. While the limit is ignored, every page says so in red. When the
//! station says the limit cannot be watched (its `note`: the cell is dead or
//! frozen), that shows too, also while nothing is locked.
use super::auth;
use super::layout::ThemeConfig;
use super::sequence_progress_host::StatusObservation;
use dioxus::prelude::*;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct Confirm {
    pub title: String,
    pub message: String,
    pub button: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct Switch {
    pub label: String,
    pub path: String,
    pub permission: String,
    /// What a press asks the station for: `{"ignore": ignore}`.
    pub ignore: bool,
    pub confirm: Option<Confirm>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct Notice {
    /// Red: the limit is ignored. Otherwise the station refuses to open, or
    /// (`watch_only`) only says the limit cannot be watched.
    pub ignored: bool,
    /// Neither ignored nor refusing: the title is the station's note alone.
    pub watch_only: bool,
    pub title: String,
    pub note: Option<String>,
    pub switch: Option<Switch>,
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn confirm(value: &Value) -> Option<Confirm> {
    Some(Confirm {
        title: text(&value["title"])?,
        message: text(&value["message"]).unwrap_or_default(),
        button: text(&value["button"])?,
    })
}

/// The switch, for a press that asks for `ignore`. Only a station route.
fn switch(value: &Value, ignore: bool) -> Option<Switch> {
    let path = text(&value["path"]).filter(|path| path.starts_with("/api/"))?;
    Some(Switch {
        label: text(&value["label"])?,
        path,
        permission: text(&value["permission"])?,
        ignore,
        confirm: if ignore {
            confirm(&value["confirm"])
        } else {
            None
        },
    })
}

/// The notice for one `fill_mass_limit` object (not the whole status).
pub(in crate::telemetry_dashboard) fn notice_of(limit: &Value) -> Option<Notice> {
    let note = text(&limit["note"]);
    if limit["ignored"].is_object() {
        return Some(Notice {
            ignored: true,
            watch_only: false,
            title: text(&limit["ignored_notice"])?,
            note,
            switch: switch(&limit["switch"], false),
        });
    }
    if limit["refuses_open"].as_bool() == Some(true) {
        return Some(Notice {
            ignored: false,
            watch_only: false,
            title: text(&limit["reason"])?,
            note,
            switch: switch(&limit["switch"], true),
        });
    }
    // Nothing locked, but the station cannot watch the limit (the 50 kg cell
    // is dead or frozen): its note, without the switch.
    Some(Notice {
        ignored: false,
        watch_only: true,
        title: note?,
        note: None,
        switch: None,
    })
}

#[cfg(test)]
pub(in crate::telemetry_dashboard) fn notice(status: &Value) -> Option<Notice> {
    notice_of(&status["fill_mass_limit"])
}

#[component]
pub(in crate::telemetry_dashboard) fn FillMassLimitNotice(
    status: Signal<StatusObservation>,
    theme: ThemeConfig,
) -> Element {
    // The station's answer to a press, until the next status changes the field.
    let answer = use_signal(|| None::<(Value, Value)>);
    let mut asking = use_signal(|| false);
    let busy = use_signal(|| false);
    let error = use_signal(|| None::<String>);
    let current = status.read().value["fill_mass_limit"].clone();
    let shown = match answer.read().as_ref() {
        Some((before, after)) if *before == current => after.clone(),
        _ => current.clone(),
    };
    let Some(n) = notice_of(&shown) else {
        return rsx! {};
    };
    let (border, background, color) = if n.ignored {
        (
            theme.error_border.clone(),
            theme.error_background.clone(),
            theme.error_text.clone(),
        )
    } else {
        (
            theme.warning_border.clone(),
            theme.warning_background.clone(),
            theme.warning_text.clone(),
        )
    };
    let switch = n
        .switch
        .clone()
        .filter(|switch| auth::can_send_command(&switch.permission));
    let send = {
        let current = current.clone();
        move |switch: Switch| {
            // Copies, so this closure stays `Fn` for both buttons.
            let (mut answer, mut asking, mut busy, mut error) = (answer, asking, busy, error);
            let current = current.clone();
            let owner = super::recording_download::ExportOwner::capture_ordinary_selected(|| true);
            let request = super::station_settings_request::post_captured::<_, Value>(
                &switch.path,
                &serde_json::json!({"ignore": switch.ignore}),
                owner,
            );
            busy.set(true);
            error.set(None);
            spawn(async move {
                let reply = request.await;
                busy.set(false);
                asking.set(false);
                match reply {
                    Ok(limit) if limit.is_object() => answer.set(Some((current, limit))),
                    Ok(_) => {}
                    Err(e) => error.set(Some(super::igt::refusal(&e))),
                }
            });
        }
    };
    rsx! {
        aside {
            role: if n.ignored { "alert" } else { "status" },
            class: "gs26-connection-notice gs26-layout-notice",
            "data-fill-mass-limit": if n.ignored { "ignored" } else if n.watch_only { "not-watched" } else { "refuses-open" },
            style: "border-color:{border};background:{background};color:{color};",
            div { class: "gs26-layout-notice-body",
                strong { "{n.title}" }
                if let Some(note) = n.note.as_deref() {
                    p { style: "font-size:0.85em;opacity:0.9;", "{note}" }
                }
                if let Some(text) = error.read().as_deref() {
                    p { role: "alert", "{text}" }
                }
            }
            if let Some(switch) = switch.clone() {
                button {
                    r#type: "button",
                    class: "gs-btn",
                    "data-fill-mass-limit-switch": "true",
                    disabled: busy(),
                    onclick: {
                        let send = send.clone();
                        let switch = switch.clone();
                        move |_| {
                            if switch.confirm.is_some() { asking.set(true); } else { send(switch.clone()); }
                        }
                    },
                    "{switch.label}"
                }
            }
        }
        if asking() && let Some(switch) = switch.clone() && let Some(confirm) = switch.confirm.clone() {
            super::igt_view::ConfirmDialog {
                id: "gs26-fill-mass-limit-confirm",
                title: confirm.title.clone(),
                lines: if confirm.message.is_empty() { vec![] } else { vec![confirm.message.clone()] },
                confirm_label: confirm.button.clone(),
                busy: busy(),
                on_cancel: move |_| asking.set(false),
                on_confirm: {
                    let send = send.clone();
                    move |_| send(switch.clone())
                },
            }
        }
    }
}

#[cfg(test)]
#[path = "fill_mass_limit_notice_tests.rs"]
mod tests;

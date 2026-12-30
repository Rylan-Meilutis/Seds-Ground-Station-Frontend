//! The station's fill mass limit (GSE status `fill_mass_limit`).
//!
//! The station refuses to open the fill valve once the tank holds its limit,
//! and an operator may switch that refusal off. Every text, the switch and its
//! confirmation come from the station; a station without the field shows
//! nothing. While the limit is ignored, every page says so in red. When the
//! station says the limit cannot be watched (its `note`: the cell is dead or
//! frozen), that shows too, also while nothing is locked. While the station
//! holds the fill locked it offers its reopen button (label from the station),
//! grey with its reason until the station says the mass allows it.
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
    /// The station's `available` (true when it does not say): otherwise the
    /// switch is shown disabled with `unavailable_reason`.
    pub available: bool,
    pub unavailable_reason: Option<String>,
}

/// The station's reopen button (`fill_mass_limit.reopen`) while it is `shown`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct Reopen {
    pub label: String,
    pub path: String,
    pub permission: String,
    /// Only when the station says so: otherwise shown disabled with the reason.
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub confirm: Option<Confirm>,
}

/// One station button press: its route, body and confirmation.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct Press {
    pub path: String,
    pub body: Value,
    pub confirm: Option<Confirm>,
}

impl Switch {
    pub(in crate::telemetry_dashboard) fn press(&self) -> Press {
        Press {
            path: self.path.clone(),
            body: serde_json::json!({"ignore": self.ignore}),
            confirm: self.confirm.clone(),
        }
    }
}

impl Reopen {
    /// The station reads no body from the reopen route.
    pub(in crate::telemetry_dashboard) fn press(&self) -> Press {
        Press {
            path: self.path.clone(),
            body: serde_json::json!({}),
            confirm: self.confirm.clone(),
        }
    }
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
    pub reopen: Option<Reopen>,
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
        available: value["available"].as_bool().unwrap_or(true),
        unavailable_reason: text(&value["unavailable_reason"]),
    })
}

/// The reopen button, while the station shows it. Only a station route.
fn reopen(value: &Value) -> Option<Reopen> {
    if value["shown"].as_bool() != Some(true) {
        return None;
    }
    Some(Reopen {
        label: text(&value["label"])?,
        path: text(&value["path"]).filter(|path| path.starts_with("/api/"))?,
        permission: text(&value["permission"])?,
        available: value["available"].as_bool() == Some(true),
        unavailable_reason: text(&value["unavailable_reason"]),
        confirm: confirm(&value["confirm"]),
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
            reopen: reopen(&limit["reopen"]),
        });
    }
    if limit["refuses_open"].as_bool() == Some(true) {
        return Some(Notice {
            ignored: false,
            watch_only: false,
            title: text(&limit["reason"])?,
            note,
            switch: switch(&limit["switch"], true),
            reopen: reopen(&limit["reopen"]),
        });
    }
    // Nothing locked, but the station cannot watch the limit (its load cell
    // is dead or frozen): its note, without the switch.
    Some(Notice {
        ignored: false,
        watch_only: true,
        title: note?,
        note: None,
        switch: None,
        reopen: None,
    })
}

/// The `fill_mass_limit` shown: the station's answer to a press until the next
/// status changes the field, else the status.
fn shown_of(current: &Value, answer: Option<&(Value, Value)>) -> Value {
    match answer {
        Some((before, after)) if before == current => after.clone(),
        _ => current.clone(),
    }
}

/// The buttons offered to this account: the station's, each only with its
/// permission (without it the button is hidden).
pub(in crate::telemetry_dashboard) fn offered(
    notice: &Notice,
    can_send: impl Fn(&str) -> bool,
) -> (Option<Switch>, Option<Reopen>) {
    (
        notice.switch.clone().filter(|s| can_send(&s.permission)),
        notice.reopen.clone().filter(|r| can_send(&r.permission)),
    )
}

/// The press waiting for its confirmation, with the station's current texts,
/// while its button is still offered and available. Once it is not, the wait
/// ends (`asking` is cleared), so the dialog never comes back by itself.
pub(in crate::telemetry_dashboard) fn settle(
    asking: &mut Option<Press>,
    switch: Option<&Switch>,
    reopen: Option<&Reopen>,
) -> Option<Press> {
    let asked = asking.as_ref()?;
    let current = [
        reopen.filter(|r| r.available).map(Reopen::press),
        switch.filter(|s| s.available).map(Switch::press),
    ]
    .into_iter()
    .flatten()
    .find(|press| press.path == asked.path && press.body == asked.body);
    if current.is_none() {
        *asking = None;
    }
    current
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
    // The press waiting for its confirmation.
    let mut asking = use_signal(|| None::<Press>);
    let busy = use_signal(|| false);
    let error = use_signal(|| None::<String>);
    // A confirmation whose button is gone or unavailable ends (see `settle`).
    use_effect(move || {
        let current = status.read().value["fill_mass_limit"].clone();
        let shown = shown_of(&current, answer.read().as_ref());
        let (switch, reopen) = notice_of(&shown)
            .map(|n| offered(&n, auth::can_send_command))
            .unwrap_or_default();
        let mut asked = asking.read().clone();
        if asked.is_some() && settle(&mut asked, switch.as_ref(), reopen.as_ref()).is_none() {
            asking.set(None);
        }
    });
    let current = status.read().value["fill_mass_limit"].clone();
    let shown = shown_of(&current, answer.read().as_ref());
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
    let (switch, reopen) = offered(&n, auth::can_send_command);
    let send = {
        let current = current.clone();
        move |press: Press| {
            // Copies, so this closure stays `Fn` for every button.
            let (mut answer, mut asking, mut busy, mut error) = (answer, asking, busy, error);
            let current = current.clone();
            let owner = super::recording_download::ExportOwner::capture_ordinary_selected(|| true);
            let request = super::station_settings_request::post_captured::<_, Value>(
                &press.path,
                &press.body,
                owner,
            );
            busy.set(true);
            error.set(None);
            spawn(async move {
                let reply = request.await;
                busy.set(false);
                asking.set(None);
                match reply {
                    Ok(limit) if limit.is_object() => answer.set(Some((current, limit))),
                    Ok(_) => {}
                    Err(e) => error.set(Some(super::igt::refusal(&e))),
                }
            });
        }
    };
    let ask = {
        let send = send.clone();
        move |press: Press| {
            let mut asking = asking; // A copy, so this closure stays `Fn`.
            if press.confirm.is_some() {
                asking.set(Some(press));
            } else {
                send(press);
            }
        }
    };
    // The waiting press (render only; the effect above clears a stale one).
    let pending = settle(&mut asking.read().clone(), switch.as_ref(), reopen.as_ref());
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
            if let Some(reopen) = reopen.clone() {
                button {
                    r#type: "button",
                    class: "gs-btn",
                    "data-fill-mass-limit-reopen": "true",
                    disabled: busy() || !reopen.available,
                    title: reopen.unavailable_reason.clone().filter(|_| !reopen.available).unwrap_or_default(),
                    onclick: {
                        let ask = ask.clone();
                        let reopen = reopen.clone();
                        move |_| if reopen.available { ask(reopen.press()) }
                    },
                    "{reopen.label}"
                }
                if !reopen.available && let Some(reason) = reopen.unavailable_reason.as_deref() {
                    p { "data-fill-mass-limit-reopen-reason": "true", style: "font-size:0.85em;opacity:0.9;margin:0;", "{reason}" }
                }
            }
            if let Some(switch) = switch.clone() {
                button {
                    r#type: "button",
                    class: "gs-btn",
                    "data-fill-mass-limit-switch": "true",
                    disabled: busy() || !switch.available,
                    title: switch.unavailable_reason.clone().filter(|_| !switch.available).unwrap_or_default(),
                    onclick: {
                        let ask = ask.clone();
                        let switch = switch.clone();
                        move |_| if switch.available { ask(switch.press()) }
                    },
                    "{switch.label}"
                }
                if !switch.available && let Some(reason) = switch.unavailable_reason.as_deref() {
                    p { "data-fill-mass-limit-switch-reason": "true", style: "font-size:0.85em;opacity:0.9;margin:0;", "{reason}" }
                }
            }
        }
        if let Some(press) = pending && let Some(confirm) = press.confirm.clone() {
            super::igt_view::ConfirmDialog {
                id: "gs26-fill-mass-limit-confirm",
                title: confirm.title.clone(),
                lines: if confirm.message.is_empty() { vec![] } else { vec![confirm.message.clone()] },
                confirm_label: confirm.button.clone(),
                busy: busy(),
                on_cancel: move |_| asking.set(None),
                on_confirm: {
                    let send = send.clone();
                    move |_| send(press.clone())
                },
            }
        }
    }
}

#[cfg(test)]
#[path = "fill_mass_limit_notice_tests.rs"]
mod tests;

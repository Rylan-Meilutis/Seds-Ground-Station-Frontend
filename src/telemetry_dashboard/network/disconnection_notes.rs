//! Station-owned notes about active outages. Recording a note does not alter board health.
use super::{
    format_timestamp_ms_local_datetime, http_get_json_classified, recording_download::ExportOwner,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

pub(in crate::telemetry_dashboard) mod condition_row;

const PATH: &str = "/api/alerts/disconnections";

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
struct Occurrence {
    authority: String,
    occurrence_id: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Note {
    acknowledged_by: String,
    acknowledged_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::telemetry_dashboard) struct Outage {
    #[serde(flatten)]
    id: Occurrence,
    label: String,
    source: String,
    raised_at_ms: i64,
    message: String,
    connected: bool,
    /// The note made in the current station run; only it quiets the outage.
    #[serde(deserialize_with = "Option::deserialize")]
    acknowledgement: Option<Note>,
    /// The latest note from an earlier station run: history only, it never
    /// quiets a restored outage.
    #[serde(default)]
    earlier_acknowledgement: Option<Note>,
}

#[derive(Clone, Debug, Deserialize)]
struct Report {
    can_acknowledge: bool,
    boards: Vec<Outage>,
}

impl Report {
    fn valid(&self) -> bool {
        let mut occurrences = std::collections::HashSet::new();
        self.boards.iter().all(|row| {
            !row.connected
                && !row.id.authority.is_empty()
                && !row.id.occurrence_id.is_empty()
                && !row.label.trim().is_empty()
                && !row.source.trim().is_empty()
                && row
                    .acknowledgement
                    .as_ref()
                    .is_none_or(|note| !note.acknowledged_by.trim().is_empty())
                && occurrences.insert(&row.id)
        })
    }
    fn outstanding(&self, id: &Occurrence) -> Option<&Outage> {
        self.boards
            .iter()
            .find(|row| &row.id == id && row.acknowledgement.is_none())
    }
}

#[derive(Serialize)]
struct Confirmation<'a> {
    #[serde(flatten)]
    id: &'a Occurrence,
    confirm: bool,
}

#[derive(Deserialize)]
struct Receipt {
    #[serde(flatten)]
    id: Occurrence,
    connected: bool,
    acknowledgement: Note,
}

fn station_reason(status: u16, body: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(body) {
        Ok(value) => {
            if let Some(text) = value
                .get("reason")
                .and_then(|field| field.as_str())
                .or_else(|| value.as_str())
                && !text.trim().is_empty()
            {
                return text.to_owned();
            }
        }
        Err(_) if !body.trim().is_empty() && !body.trim().starts_with(['<', '{', '[']) => {
            return body.trim().to_owned();
        }
        Err(_) => {}
    }
    if status == 404 {
        "Disconnection notes unavailable.".into()
    } else {
        format!("Disconnection notes unavailable (HTTP {status}).")
    }
}

fn valid_receipt(receipt: &Receipt, id: &Occurrence) -> bool {
    &receipt.id == id
        && !receipt.connected
        && !receipt.acknowledgement.acknowledged_by.trim().is_empty()
}

async fn read_report(
    owner: Result<Rc<ExportOwner>, String>,
) -> Result<(Rc<ExportOwner>, Report), String> {
    let owner = owner?;
    let report = http_get_json_classified::<Report>(
        PATH,
        Ok(owner.clone()),
        Some(super::recording_download::ReadFailureText {
            http: station_reason,
            invalid_json: Some("No board report received."),
        }),
    )
    .await
    .map_err(|e| e.message)?;
    if !owner.is_current() || !report.valid() {
        return Err("Board report unavailable.".into());
    }
    Ok::<_, String>((owner, report))
}

#[component]
pub(super) fn DisconnectionNotes() -> Element {
    let mut selection = use_signal(|| None::<(Occurrence, Rc<ExportOwner>)>);
    let mut recording = use_signal(|| false);
    let mut feedback = use_signal(|| None::<(Result<(), String>, Rc<ExportOwner>)>);
    let condition_version = use_memo(move || {
        super::ALERT_CONDITION_VIEW
            .read()
            .snapshot()
            .map(|view| (view.authority.clone(), view.revision))
    });
    let resource = use_resource(move || {
        let _ = (
            condition_row::REFRESH(),
            condition_version(),
            *super::WS_EPOCH.read(),
        );
        let owner = ExportOwner::capture_observer_selected(|| true);
        read_report(owner)
    });
    let ready = matches!(resource.state().cloned(), UseResourceState::Ready);
    let value = resource.read();
    let current = match value.as_ref() {
        Some(Ok((owner, report))) if ready && owner.is_current() => Some((owner, report)),
        _ => None,
    };
    let choice = selection();
    let pending = choice
        .as_ref()
        .filter(|(_, owner)| owner.is_current())
        .map(|(id, _)| id.clone());
    let active = current.and_then(|(owner, report)| {
        let pending = pending.as_ref()?;
        report.can_acknowledge.then_some(())?;
        report.outstanding(pending).map(|row| (owner.clone(), row))
    });
    let visible_feedback = feedback
        .read()
        .as_ref()
        .filter(|(_, owner)| owner.is_current())
        .map(|(text, _)| text.clone());
    let mut record_note = move |id: Occurrence, owner: Rc<ExportOwner>| {
        if recording() || !owner.is_current() {
            return;
        }
        let request = super::station_settings_request::post_independent_with_reason::<_, Receipt>(
            PATH,
            &Confirmation {
                id: &id,
                confirm: true,
            },
            Ok(owner.clone()),
            station_reason,
        );
        recording.set(true);
        selection.set(None);
        spawn(async move {
            let result = request.await;
            if owner.is_current() {
                let outcome = result.and_then(|receipt| {
                    if valid_receipt(&receipt, &id) {
                        Ok(())
                    } else {
                        Err("The station could not confirm this acknowledgement.".into())
                    }
                });
                feedback.set(Some((outcome, owner)));
                condition_row::refresh();
            }
            recording.set(false);
        });
    };
    rsx! {
        section { class: "gs-fit", style: "display:grid;gap:var(--gs-space-3);min-width:0;overflow-wrap:anywhere;", "aria-label": "Disconnected boards",
            h3 { class: "gs-section-header", "Disconnected boards" }
            match visible_feedback {
                Some(Ok(())) => rsx! {
                    p { class: "gs-empty", role: "status", "Note recorded." }
                },
                Some(Err(reason)) => rsx! {
                    p { class: "gs-disabled-reason", role: "status", "{reason}" }
                },
                None => rsx! {},
            }
            if let Some((origin, report)) = current {
                if report.boards.is_empty() {
                    p { class: "gs-empty", role: "status", "No disconnected boards reported." }
                }
                for (outage_key, row) in crate::telemetry_dashboard::list_keys::keyed(
                    &report.boards,
                    |row| {
                        format!(
                            "{}:{}{}",
                            row.id.authority.len(),
                            row.id.authority,
                            row.id.occurrence_id,
                        )
                    },
                )
                {
                    {
                        let id = row.id.clone();
                        let origin = origin.clone();
                        let raised = format_timestamp_ms_local_datetime(row.raised_at_ms);
                        let name = row.label.clone();
                        rsx! {
                            article { key: "{outage_key}", class: "gs-card", "aria-label": "{name}",
                                h4 { class: "gs-section-label", "{name}" }
                                if let Some(note) = &row.acknowledgement {
                                    strong { class:"gs-notice gs-notice--warn","Not connected (acknowledged)" }
                                    span { class:"gs-lead", "Seen by {note.acknowledged_by}" }
                                    time { class:"gs-lead", "{format_timestamp_ms_local_datetime(note.acknowledged_at_ms)}" }
                                } else {
                                    strong { class:"gs-notice gs-notice--warn", "Not connected" }
                                }
                                time { class:"gs-lead", "Since {raised}" }
                                if !row.message.trim().is_empty() {
                                    p { class: "gs-notice", "{row.message}" }
                                }
                                if row.acknowledgement.is_none() && pending.as_ref() != Some(&id) && !recording() {
                                    if report.can_acknowledge {
                                        div { class: "gs-btn-row",
                                            button {
                                                class: "gs-btn gs-btn--ghost",
                                                r#type: "button",
                                                onclick: move |_| {
                                                    feedback.set(None);
                                                    selection.set(Some((id.clone(), origin.clone())));
                                                },
                                                "Acknowledge"
                                            }
                                        }
                                    } else {
                                        p { class: "gs-disabled-reason", "Only administrators can acknowledge." }
                                    }
                                }
                            }
                        }
                    }
                }
            } else if !ready {
                p { class: "gs-empty", role: "status", "Loading disconnections…" }
            } else if let Some(Err(reason)) = value.as_ref() {
                p { class: "gs-disabled-reason", role: "status", "{reason}" }
            } else {
                p { class: "gs-empty", role: "status", "Refresh to see current disconnections." }
            }
            if let Some((owner, row)) = active {
                {
                    let id = row.id.clone();
                    rsx! {
                        section {
                            class: "gs-card",
                            role: "dialog",
                            "aria-label": "Confirm acknowledgement",
                            onkeydown: move |event| {
                                if event.key() == Key::Escape {
                                    event.stop_propagation();
                                    selection.set(None);
                                }
                            },
                            h4 { class: "gs-section-header", "Acknowledge {row.label}?" }
                            time { class: "gs-lead", "Since {format_timestamp_ms_local_datetime(row.raised_at_ms)}" }
                            p { class: "gs-lead", "Logs your name. The board stays offline." }
                            div { class: "gs-btn-row",
                                button {
                                    class: "gs-btn gs-btn--ghost",
                                    r#type: "button",
                                    onmounted: move |e| async move {
                                        let _ = e.data().set_focus(true).await;
                                    },
                                    onclick: move |_| selection.set(None),
                                    "Cancel"
                                }
                                button {
                                    class: "gs-btn gs-btn--primary",
                                    r#type: "button",
                                    onclick: move |_| record_note(id.clone(), owner.clone()),
                                    "Record note"
                                }
                            }
                        }
                    }
                }
            }
            if recording() {
                p { class: "gs-empty", role: "status", "Recording acknowledgement…" }
            }
            div { class: "gs-btn-row",
                button {
                    class: "gs-btn gs-btn--ghost",
                    r#type: "button",
                    onclick: move |_| {
                        selection.set(None);
                        feedback.set(None);
                        condition_row::refresh();
                    },
                    "Refresh"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str) -> serde_json::Value {
        json!({"authority":"example", "occurrence_id":id, "source":"source", "label":"Sample", "raised_at_ms":1000,
            "message":"Link unavailable.", "connected":false, "acknowledgement":null})
    }
    #[test]
    fn notes_follow_the_occurrence_when_labels_repeat() {
        let mut second = row("two");
        second["acknowledgement"] = json!({"acknowledged_by":"Example", "acknowledged_at_ms":2000});
        let document: Report =
            serde_json::from_value(json!({"can_acknowledge":true,"boards":[row("one"),second]}))
                .unwrap();
        assert!(document.valid());
        assert!(document.outstanding(&document.boards[0].id).is_some());
        assert!(document.outstanding(&document.boards[1].id).is_none());
        assert!(!document.boards[1].connected);
        let changed = Occurrence {
            authority: "another".into(),
            occurrence_id: "one".into(),
        };
        assert!(document.outstanding(&changed).is_none());
        assert_eq!(
            serde_json::to_value(Confirmation {
                id: &changed,
                confirm: true
            })
            .unwrap(),
            json!({"authority":"another","occurrence_id":"one","confirm":true})
        );
    }
    #[test]
    fn require_an_explicit_outage_and_the_original_receipt() {
        let mut inconsistent = row("two");
        inconsistent["connected"] = json!(true);
        let report: Report =
            serde_json::from_value(json!({"can_acknowledge":true,"boards":[inconsistent]}))
                .unwrap();
        assert!(!report.valid());
        let mut receipt:Receipt=serde_json::from_value(json!({"authority":"example","occurrence_id":"two","connected":false,"acknowledgement":{"acknowledged_by":"Sample user","acknowledged_at_ms":2000}})).unwrap();
        assert!(valid_receipt(&receipt, &report.boards[0].id));
        receipt.connected = true;
        assert!(!valid_receipt(&receipt, &report.boards[0].id));
        receipt.connected = false;
        receipt.id.occurrence_id = "later".to_string();
        assert!(!valid_receipt(&receipt, &report.boards[0].id));
        assert!(serde_json::from_value::<Report>(json!({})).is_err());
        let repeated: Report = serde_json::from_value(
            json!({"can_acknowledge":true,"boards":[row("two"),row("two")]}),
        )
        .unwrap();
        assert!(!repeated.valid());
        let mut incomplete = row("two");
        incomplete
            .as_object_mut()
            .unwrap()
            .remove("acknowledgement");
        assert!(serde_json::from_value::<Outage>(incomplete).is_err());
    }
    #[test]
    fn show_the_station_reason_and_keep_the_empty_reply_honest() {
        let long = "Sample detail ".repeat(50);
        assert_eq!(
            station_reason(409, &json!({"code":"example","reason":long}).to_string()),
            long
        );
        assert_eq!(station_reason(403, "View only"), "View only");
        assert_eq!(station_reason(404, ""), "Disconnection notes unavailable.");
        assert_eq!(
            station_reason(503, "<html>response</html>"),
            "Disconnection notes unavailable (HTTP 503)."
        );
    }
}

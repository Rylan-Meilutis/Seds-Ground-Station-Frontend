use super::{
    alert_conditions::{RowTone, Severity},
    format_timestamp_ms_clock, format_timestamp_ms_local_datetime,
    prelude::*,
};
#[component]
pub(super) fn ConditionRows(severity: Severity, theme: ThemeConfig) -> Element {
    let outages = try_consume_context::<
        crate::telemetry_dashboard::network::disconnection_notes::condition_row::OutageReport,
    >();
    let view = super::ALERT_CONDITION_VIEW.read();
    let lower_warnings = view.lower_priority_warnings();
    let board_abort = super::BOARD_ABORT_SIGNAL.read().active_errors.clone();
    let mut records = view
        .snapshot()
        .map(|snapshot| {
            snapshot
                .records
                .iter()
                .filter(|record| {
                    record.severity == severity
                        && !super::occurrence_reviews::dismissed(record)
                        && !lower_warnings.contains(record.occurrence_id.as_str())
                        && !(record.state == super::alert_conditions::ConditionState::Active
                            && board_abort.iter().any(|error| {
                                error.source == record.key && error.board == record.source
                            }))
                })
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // Newest at the top: the latest raise or resolution leads.
    records.sort_by_key(|record| {
        std::cmp::Reverse(record.resolved_at_ms.unwrap_or(0).max(record.raised_at_ms))
    });

    rsx! {
        if severity == Severity::Warning && view.snapshot().is_none() {
            p {class:"gs-empty",role:"status","Waiting for station status."}
        }
        if severity == Severity::Error && view.typed_history_unconfirmed() {
            div {class:"gs26-condition-history-unconfirmed", role:"status", style:"color:{theme.text_muted};padding:10px;",
                "Condition history is not confirmed yet. No complete current status is available."
            }
        }
        for (record_key, record) in crate::telemetry_dashboard::list_keys::keyed(records, |record| format!("{}:{}:{}", record.source, record.authority, record.occurrence_id)) {
            {let tone=record.tone();let resolved=tone==RowTone::Resolved;
            let (border,background,color)=match tone {
                RowTone::Resolved=>(theme.border.clone(),theme.panel_background.clone(),theme.text_secondary.clone()),
                RowTone::Error=>(theme.error_border.clone(),theme.error_background.clone(),theme.error_text.clone()),
                RowTone::Warning|RowTone::Unknown=>(theme.warning_border.clone(),theme.warning_background.clone(),theme.warning_text.clone()),
            };
            let note = outages.and_then(|data|data.row_for(&view,&record));
            let local = outages.and_then(|data|data.local_outage(&view,&record));
            if let Some((owner,can_acknowledge,row)) = note.clone().filter(|_|severity==Severity::Warning) {
                rsx! { crate::telemetry_dashboard::network::disconnection_notes::condition_row::OfflineNotice {key:"{record_key}",record,row,can_acknowledge,owner} }
            } else if let Some(outage) = local.clone().filter(|_|severity==Severity::Warning) {
                rsx! { crate::telemetry_dashboard::network::disconnection_notes::condition_row::LocalOutageNotice {key:"{record_key}",record,outage} }
            } else {
            rsx! {div {key:"{record_key}",class:"gs26-condition-row","data-condition-key":"{record.key}","data-occurrence-id":"{record.occurrence_id}","data-condition-state":record.state_label(),
                role:if resolved {"status"}else{"alert"},
                style:"border:1px solid {border};background:{background};color:{color};padding:10px;border-radius:var(--gs-radius-lg,14px);",
                strong {"{record.state_label()} · {record.source}"}
                div {"{record.message}"}
                small {"Raised {format_timestamp_ms_clock(record.raised_at_ms)}"}
                if let Some(at)=record.resolved_at_ms {small {style:"display:block;","Resolved {format_timestamp_ms_clock(at)}"}}
                if note.is_none() && local.is_none() {
                    ReviewControl {record:record.clone()}
                }
                if let Some((owner,can_acknowledge,row))=note {
                    crate::telemetry_dashboard::network::disconnection_notes::condition_row::OfflineNotice {
                        record:record.clone(),row,can_acknowledge,owner,linked:true
                    }
                }
                if let Some(outage)=local {
                    crate::telemetry_dashboard::network::disconnection_notes::condition_row::LocalOutageNotice {
                        record:record.clone(),outage,linked:true
                    }
                }
            }}}}
        }
    }
}

/// Acknowledge (active or unknown) or Dismiss (resolved) one occurrence, for
/// every viewer unless this client keeps its reviews local. An acknowledged
/// row stays listed with who acknowledged it and when.
#[component]
fn ReviewControl(record: super::alert_conditions::Record) -> Element {
    use super::occurrence_reviews::{Action, acknowledgement, offered, review};
    let mut pending = use_signal(|| false);
    let mut failure = use_signal(|| None::<String>);
    // Only a review that still covers the row (no change since) is shown;
    // after a change Acknowledge is offered again.
    let acknowledged = acknowledgement(&record);
    let offer = offered(&record);
    let review_state = if acknowledged.is_some() {
        "acknowledged"
    } else {
        "none"
    };
    let target = record.clone();
    rsx! {
        div {class:"gs-btn-row gs26-occurrence-review","data-review": review_state,
            style:"display:flex;flex-wrap:wrap;align-items:center;gap:var(--gs-space-2,8px);margin-top:6px;max-width:100%;overflow-wrap:anywhere;",
            if let Some(done) = acknowledged.clone() {
                small {
                    match done.by {
                        Some(by) => format!("Acknowledged by {by} · {}", format_timestamp_ms_local_datetime(done.at_ms)),
                        None => format!("Acknowledged on this device · {}", format_timestamp_ms_local_datetime(done.at_ms)),
                    }
                }
            }
            if let Some(action) = offer {
                button {
                    class:"gs-btn gs-btn--ghost", r#type:"button", disabled:pending(),
                    style:"white-space:normal;line-height:1.35;height:auto;min-height:44px;max-width:100%;",
                    title: if action == Action::Acknowledge { "Stops the alert for every viewer. The condition stays listed until it clears." } else { "Removes this resolved condition from the list for every viewer." },
                    onclick: move |_| {
                        if pending() { return; }
                        pending.set(true);
                        failure.set(None);
                        let target = target.clone();
                        spawn(async move {
                            if let Err(reason) = review(target, action).await {
                                failure.set(Some(reason));
                            }
                            pending.set(false);
                        });
                    },
                    if action == Action::Acknowledge {"Acknowledge"} else {"Dismiss"}
                }
            }
            if let Some(reason) = failure() {
                span {class:"gs-disabled-reason",role:"status","Kept on this device: {reason}"}
            }
        }
    }
}

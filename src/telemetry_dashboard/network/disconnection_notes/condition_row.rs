//! Display an authenticated note on the exact active loss that the station reported.
use super::*;
use crate::telemetry_dashboard::alert_conditions::{ConditionState, Record, Severity, View};

pub(in crate::telemetry_dashboard) static REFRESH: GlobalSignal<u64> = Signal::global(|| 0);
pub(in crate::telemetry_dashboard) fn refresh() {
    *REFRESH.write() += 1;
}

type Response = Result<(Rc<ExportOwner>, Report), String>;

#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct NoticeOwner(Rc<ExportOwner>);
impl PartialEq for NoticeOwner {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Copy)]
pub(in crate::telemetry_dashboard) struct OutageReport(Resource<Response>);

pub(in crate::telemetry_dashboard) fn use_outage_report() -> OutageReport {
    let conditions = use_memo(|| {
        super::super::ALERT_CONDITION_VIEW
            .read()
            .snapshot()
            .map(|view| {
                view.records
                    .iter()
                    .filter(|record| is_offline(record))
                    .map(|record| (record.authority.clone(), record.occurrence_id.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    OutageReport(use_resource(move || {
        let _ = (REFRESH(), *super::super::WS_EPOCH.read());
        let required = !conditions().is_empty();
        let owner = ExportOwner::capture_observer_selected(|| true);
        async move {
            if !required {
                return Err("No current outage.".into());
            }
            read_report(owner).await
        }
    }))
}

/// A row the station may list as a board outage: an active offline warning,
/// or an error it names as that board's outage (also one restored as Unknown).
fn is_offline(record: &Record) -> bool {
    let board_cause = format!("board_offline:{}", record.source);
    match record.severity {
        Severity::Warning => record.state == ConditionState::Active && record.key == board_cause,
        Severity::Error => {
            matches!(
                record.state,
                ConditionState::Active | ConditionState::Unknown
            ) && record.cause_id.as_deref() == Some(board_cause.as_str())
        }
    }
}

fn matching<'a>(report: &'a Report, record: &Record) -> Option<&'a Outage> {
    if !is_offline(record) {
        return None;
    }
    report.boards.iter().find(|row| {
        !row.connected
            && row.source == record.source
            && row.id.authority == record.authority
            && row.id.occurrence_id == record.occurrence_id
    })
}

impl OutageReport {
    fn with_row<T>(
        &self,
        record: &Record,
        project: impl FnOnce(&Rc<ExportOwner>, &Report, &Outage) -> T,
    ) -> Option<T> {
        if !is_offline(record) || !matches!(self.0.state().cloned(), UseResourceState::Ready) {
            return None;
        }
        let response = self.0.read();
        let (owner, report) = response.as_ref()?.as_ref().ok()?;
        if !owner.is_current() {
            return None;
        }
        matching(report, record).map(|row| project(owner, report, row))
    }
    /// The outage occurrence behind `record`, whether it is acknowledged, and
    /// whether that note is the station's (shared) rather than this device's.
    pub(in crate::telemetry_dashboard) fn review_status(
        &self,
        view: &View,
        record: &Record,
    ) -> Option<(String, bool, bool)> {
        if let Some(status) = view.board_outage_for(record).and_then(|outage| {
            self.with_row(outage, |_, _, row| {
                (
                    row.id.occurrence_id.clone(),
                    row.acknowledgement.is_some(),
                    true,
                )
            })
        }) {
            return Some(status);
        }
        let outage = view.unlinked_outage(record)?;
        Some((
            outage.occurrence_id.clone(),
            locally_acknowledged(outage).is_some(),
            false,
        ))
    }

    /// The station has no outage review for this row: offer the one on this device.
    pub(in crate::telemetry_dashboard) fn local_outage(
        &self,
        view: &View,
        record: &Record,
    ) -> Option<Record> {
        if self.row_for(view, record).is_some() {
            return None;
        }
        view.unlinked_outage(record).cloned()
    }
    pub(in crate::telemetry_dashboard) fn row_for(
        &self,
        view: &View,
        record: &Record,
    ) -> Option<(NoticeOwner, bool, Outage)> {
        self.with_row(view.board_outage_for(record)?, |owner, report, row| {
            (
                NoticeOwner(owner.clone()),
                report.can_acknowledge,
                row.clone(),
            )
        })
    }
}

const LOCAL_ACK_KEY: &str = "gs26.board_outage.local_acknowledgements";
const LOCAL_ACK_LIMIT: usize = 64;

/// Acknowledgements made on this device for stations that keep no outage
/// review. Each names one outage occurrence; a new outage needs a new one.
static LOCAL_ACKS: GlobalSignal<Vec<(String, i64)>> = Signal::global(|| {
    crate::telemetry_dashboard::persist::get_string(LOCAL_ACK_KEY)
        .map(|text| parse_local_acks(&text))
        .unwrap_or_default()
});

/// Keyed by the current station run too: after a restart a restored outage
/// needs a fresh acknowledgement on this device as well.
fn local_ack_id(outage: &Record) -> String {
    let run = super::super::ALERT_CONDITION_VIEW
        .read()
        .snapshot()
        .map(|snapshot| snapshot.authority.clone())
        .unwrap_or_default();
    format!(
        "{run}\u{1f}{}\u{1f}{}\u{1f}{}",
        outage.authority, outage.occurrence_id, outage.source
    )
}

fn parse_local_acks(text: &str) -> Vec<(String, i64)> {
    text.lines()
        .filter_map(|line| {
            let (id, at) = line.rsplit_once('\t')?;
            Some((id.to_owned(), at.parse().ok()?))
        })
        .collect()
}

pub(in crate::telemetry_dashboard) fn locally_acknowledged(outage: &Record) -> Option<i64> {
    let id = local_ack_id(outage);
    LOCAL_ACKS
        .read()
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, at)| *at)
}

fn acknowledge_locally(outage: &Record) {
    let id = local_ack_id(outage);
    let mut acks = LOCAL_ACKS.write();
    if acks.iter().any(|(known, _)| *known == id) {
        return;
    }
    acks.push((
        id,
        crate::telemetry_dashboard::clock::current_wallclock_ms(),
    ));
    let excess = acks.len().saturating_sub(LOCAL_ACK_LIMIT);
    acks.drain(..excess);
    let text = acks
        .iter()
        .map(|(id, at)| format!("{id}\t{at}"))
        .collect::<Vec<_>>()
        .join("\n");
    crate::telemetry_dashboard::persist::set_string(LOCAL_ACK_KEY, &text);
}

/// Acknowledge a board outage on this device. Sends nothing to the station;
/// the station's records stay active and visible.
#[component]
pub(in crate::telemetry_dashboard) fn LocalOutageNotice(
    record: Record,
    outage: Record,
    #[props(default)] linked: bool,
) -> Element {
    // A restored error stands for itself: the station has not said the board is away.
    let restored = outage.severity == Severity::Error && outage.state == ConditionState::Unknown;
    let title = if restored {
        "Not confirmed since the station restarted".to_owned()
    } else {
        format!("{} not connected", outage.source)
    };
    let acknowledged = locally_acknowledged(&outage);
    let row_style = "display:flex;flex-wrap:wrap;align-items:center;gap:0.65rem;width:fit-content;max-width:100%;box-sizing:border-box;border:1px solid var(--gs26-border);overflow-wrap:anywhere;";
    rsx! {
        div {
            class: if linked { "gs-btn-row" } else { "gs26-condition-row gs-card" },
            style: if linked { "display:flex;flex-wrap:wrap;align-items:center;gap:var(--gs-space-2);max-width:100%;overflow-wrap:anywhere;" } else { row_style },
            role: if linked { "group" } else if acknowledged.is_some() { "status" } else { "alert" },
            "data-condition-key": (!linked).then(||record.key.clone()),
            "data-occurrence-id": (!linked).then(||record.occurrence_id.clone()),
            "data-condition-state": (!linked).then(||record.state_label()),
            "data-board-notice": "local",
            strong { "{title}" }
            if !linked { span { "{record.message}" } }
            if let Some(at) = acknowledged {
                small { "Acknowledged on this device · {format_timestamp_ms_local_datetime(at)}" }
            } else if crate::telemetry_dashboard::occurrence_reviews::may_review() {
                button {
                    class: "gs-btn gs-btn--ghost", r#type: "button",
                    style: "white-space:normal;line-height:1.35;height:auto;min-height:44px;max-width:100%;",
                    title: if restored { "Acknowledge on this device. The station keeps the error until a reading clears it." } else { "Acknowledge on this device. The station keeps the condition active until the board reconnects." },
                    onclick: move |_| acknowledge_locally(&outage),
                    if linked && !restored { "Acknowledge board outage" } else { "Acknowledge" }
                }
            }
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn OfflineNotice(
    record: Record,
    row: Outage,
    can_acknowledge: bool,
    owner: NoticeOwner,
    #[props(default)] linked: bool,
) -> Element {
    let owner = owner.0;
    let mut selection = use_signal(|| None::<(Rc<ExportOwner>, Occurrence)>);
    let mut pending = use_signal(|| false);
    let mut failure = use_signal(|| None::<(String, Rc<ExportOwner>)>);
    let title = format!("{} not connected", row.label);
    let note = row.acknowledgement.clone();
    let earlier = row.earlier_acknowledgement.clone();
    let role = if linked {
        "group"
    } else if note.is_some() {
        "status"
    } else {
        "alert"
    };
    let control = can_acknowledge && note.is_none();
    let confirm = selection
        .read()
        .as_ref()
        .is_some_and(|(owner, expected)| owner.is_current() && expected == &row.id);
    let capture = owner.clone();
    let message = failure
        .read()
        .as_ref()
        .filter(|(_, owner)| owner.is_current())
        .map(|(text, _)| text.clone());
    let review_id = row.id.clone();
    let displayed = record.clone();
    let confirm_note = move |_| {
        let valid = super::super::ALERT_CONDITION_VIEW
            .read()
            .board_outage_for(&displayed)
            .is_some_and(|r| {
                r.authority == row.id.authority
                    && r.occurrence_id == row.id.occurrence_id
                    && r.source == row.source
            });
        if pending() || !confirm || !valid || !owner.is_current() {
            return;
        }
        let id = row.id.clone();
        let owner = owner.clone();
        let confirmation = Confirmation {
            id: &id,
            confirm: true,
        };
        let request = super::super::station_settings_request::post_independent_with_reason::<
            _,
            Receipt,
        >(PATH, &confirmation, Ok(owner.clone()), station_reason);
        pending.set(true);
        selection.set(None);
        spawn(async move {
            let reply = request.await;
            if owner.is_current() {
                match reply {
                    Ok(receipt) if valid_receipt(&receipt, &id) => refresh(),
                    Ok(_) => failure.set(Some(("Acknowledgement unconfirmed.".into(), owner))),
                    Err(reason) => failure.set(Some((reason, owner))),
                }
            }
            pending.set(false);
        });
    };
    let row_style = "display:flex;flex-wrap:wrap;align-items:center;gap:0.65rem;width:fit-content;max-width:100%;box-sizing:border-box;border:1px solid var(--gs26-border);overflow-wrap:anywhere;";
    let button_style =
        "white-space:normal;line-height:1.35;height:auto;min-height:44px;max-width:100%;";
    rsx! {
        div {
            class: if linked { "gs-btn-row" } else { "gs26-condition-row gs-card" },
            style: if linked { "display:flex;flex-wrap:wrap;align-items:center;gap:var(--gs-space-2);max-width:100%;overflow-wrap:anywhere;" } else { row_style },
            role,
            "data-condition-key": (!linked).then(||record.key.clone()),
            "data-occurrence-id": (!linked).then(||record.occurrence_id.clone()),
            "data-condition-state": (!linked).then(||record.state_label()),
            "data-board-notice": "true",
            strong { "{title}" }
            if let Some(note) = note {
                small { "Acknowledged by {note.acknowledged_by} · {format_timestamp_ms_local_datetime(note.acknowledged_at_ms)}" }
            } else if let Some(earlier) = earlier.as_ref() {
                small { class: "gs26-earlier-note", "data-earlier-note": "true",
                    "Acknowledged before the station restarted by {earlier.acknowledged_by} · {format_timestamp_ms_local_datetime(earlier.acknowledged_at_ms)}" }
            }
            if control && !confirm {
                button {
                    class: "gs-btn gs-btn--ghost", style: button_style, r#type: "button", disabled: pending(),
                    onclick: move |_| {
                        if capture.is_current() {
                            selection.set(Some((capture.clone(),review_id.clone())));
                            failure.set(None);
                        }
                    },
                    if linked { "Acknowledge board outage" } else { "Acknowledge" }
                }
            } else if control {
                button {
                    class: "gs-btn gs-btn--ghost", style: button_style, r#type: "button",
                    onmounted: move |event| async move { let _ = event.data().set_focus(true).await; },
                    onclick: move |_| selection.set(None), "Cancel"
                }
                button {
                    class: "gs-btn gs-btn--ghost", style: button_style, r#type: "button",
                    "aria-label": "Confirm acknowledgement",
                    disabled: pending(), onclick: confirm_note, "Confirm"
                }
            }
            if let Some(reason) = message {
                span { class: "gs-disabled-reason", role: "status", "{reason}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::alert_conditions::Severity;

    fn example() -> (Report, Record) {
        let record = Record {
            key: "board_offline:desk".into(),
            occurrence_id: "first".into(),
            authority: "room".into(),
            cause_id: None,
            severity: Severity::Warning,
            source: "desk".into(),
            message: "Desk unavailable".into(),
            state: ConditionState::Active,
            raised_at_ms: 1,
            updated_at_ms: 1,
            resolved_at_ms: None,
            change: 0,
        };
        let report = Report {
            can_acknowledge: false,
            boards: vec![Outage {
                id: Occurrence {
                    authority: record.authority.clone(),
                    occurrence_id: record.occurrence_id.clone(),
                },
                label: "Archive reader".into(),
                source: record.source.clone(),
                raised_at_ms: 1,
                message: record.message.clone(),
                connected: false,
                acknowledgement: Some(Note {
                    acknowledged_by: "Archivist".into(),
                    acknowledged_at_ms: 2,
                }),
                earlier_acknowledgement: None,
            }],
        };
        (report, record)
    }

    #[test]
    fn note_is_scoped_to_active_source_occurrence_and_issuer() {
        let (report, record) = example();
        assert!(
            matching(&report, &record)
                .unwrap()
                .acknowledgement
                .is_some()
        );
        assert_eq!(record.state, ConditionState::Active);
        for changed in [
            Record {
                occurrence_id: "second".into(),
                ..record.clone()
            },
            Record {
                authority: "new issuer".into(),
                ..record.clone()
            },
            Record {
                source: "elsewhere".into(),
                ..record.clone()
            },
            Record {
                key: "other:desk".into(),
                ..record.clone()
            },
            Record {
                state: ConditionState::Unknown,
                ..record.clone()
            },
            Record {
                state: ConditionState::Resolved,
                ..record
            },
        ] {
            assert!(matching(&report, &changed).is_none());
        }
    }

    #[test]
    fn two_outages_with_identical_text_keep_independent_receipts() {
        let (mut report, first) = example();
        let mut second = report.boards[0].clone();
        second.id.occurrence_id = "second".into();
        second.source = "scanner".into();
        second.acknowledgement = None;
        report.boards.push(second);
        let next = Record {
            key: "board_offline:scanner".into(),
            source: "scanner".into(),
            occurrence_id: "second".into(),
            ..first.clone()
        };
        assert!(matching(&report, &next).unwrap().acknowledgement.is_none());
        assert!(matching(&report, &first).unwrap().acknowledgement.is_some());
        report.boards.reverse();
        assert!(matching(&report, &next).unwrap().acknowledgement.is_none());
    }
}

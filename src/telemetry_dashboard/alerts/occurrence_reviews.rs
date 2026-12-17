//! Acknowledge and Dismiss for one condition occurrence, shared through the
//! station (`/api/alerts/reviews`) so every connected viewer shows the same
//! review, or kept on this device (the client setting "Keep my own dismissals
//! local", or a station without the route). Only an account with the Actions
//! permission is offered either; the station refuses anyone else.
//! An acknowledged active or unknown condition stays listed until its cause
//! clears; only a resolved one can be dismissed. A station-shared review (or
//! outage note) also takes it out of the status card's counts and "Attention";
//! a review kept on this device only stops its blinking, and it stays counted.
//! A review covers the occurrence only at the version it was made at (the
//! record's `change` counter, which the station moves on each state or
//! message change): after a change it needs attention again. No clock is
//! compared, so neither a station clock step nor a skewed device clock can
//! make a newer version look reviewed.
//! A review counts only in the station run (snapshot authority) it was made
//! in: after a station restart a restored row needs a fresh acknowledgement.
use super::alert_conditions::{ConditionState, Record, Severity};
use super::recording_download::{ExportOwner, ReadFailureText};
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::rc::Rc;

const PATH: &str = "/api/alerts/reviews";
pub(in crate::telemetry_dashboard) const KEEP_LOCAL_STORAGE_KEY: &str =
    "gs26_keep_alert_reviews_local";
const LOCAL_STORAGE_KEY: &str = "gs26.alert_reviews.local";
const LOCAL_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::telemetry_dashboard) enum Action {
    Acknowledge,
    Dismiss,
}

impl Action {
    fn wire(self) -> &'static str {
        match self {
            Self::Acknowledge => "acknowledge",
            Self::Dismiss => "dismiss",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::telemetry_dashboard) struct Review {
    /// The station run (snapshot authority) the review was made in.
    #[serde(default)]
    pub run_authority: String,
    pub authority: String,
    pub occurrence_id: String,
    pub action: Action,
    /// The record version (`change`) the review covers.
    #[serde(default)]
    pub change: u64,
    pub reviewed_by: String,
    pub reviewed_at_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(in crate::telemetry_dashboard) struct Shared {
    #[serde(default)]
    pub can_review: bool,
    #[serde(default)]
    pub can_review_outages: bool,
    pub reviews: Vec<Review>,
}

/// The station's reviews for this connection; `None` before the first read,
/// for a station without the route, or after a failed read.
pub(in crate::telemetry_dashboard) static SHARED: GlobalSignal<Option<Shared>> =
    Signal::global(|| None);
static REFRESH: GlobalSignal<u64> = Signal::global(|| 0);
/// Reviews made on this device:
/// `run \x1f authority \x1f occurrence \x1f action \x1f change \t at_ms`
/// (`at_ms` is shown only; coverage is by `change`).
static LOCAL: GlobalSignal<Vec<(String, i64)>> = Signal::global(|| {
    persist::get_string(LOCAL_STORAGE_KEY)
        .map(|text| parse_local(&text))
        .unwrap_or_default()
});

/// Another viewer recorded a review (`AlertReviewsChanged`): read them again.
pub(in crate::telemetry_dashboard) fn refresh() {
    *REFRESH.write() += 1;
}

/// The client setting: this device's reviews stay on this device.
pub(in crate::telemetry_dashboard) fn keep_local() -> bool {
    persist::get_or(KEEP_LOCAL_STORAGE_KEY, "off") == "on"
}

/// The existing "Remote Alert Acknowledgements" setting: apply other viewers' reviews.
fn apply_remote() -> bool {
    persist::get_or(REMOTE_ALERT_ACKS_ENABLED_STORAGE_KEY, "on") != "off"
}

/// The station run the current snapshot belongs to.
fn current_run() -> String {
    super::ALERT_CONDITION_VIEW
        .read()
        .snapshot()
        .map(|snapshot| snapshot.authority.clone())
        .unwrap_or_default()
}

fn local_id(run: &str, record: &Record, action: Action) -> String {
    format!(
        "{run}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        record.authority,
        record.occurrence_id,
        action.wire(),
        record.change
    )
}

fn parse_local(text: &str) -> Vec<(String, i64)> {
    text.lines()
        .filter_map(|line| {
            let (id, at) = line.rsplit_once('\t')?;
            Some((id.to_owned(), at.parse().ok()?))
        })
        .collect()
}

fn remember_locally(run: &str, record: &Record, action: Action, at_ms: i64) {
    // Keyed by the version reviewed; the device time is shown only.
    let id = local_id(run, record, action);
    let mut rows = LOCAL.write();
    if rows.iter().any(|(known, _)| *known == id) {
        return;
    }
    rows.push((id, at_ms));
    let excess = rows.len().saturating_sub(LOCAL_LIMIT);
    rows.drain(..excess);
    let text = rows
        .iter()
        .map(|(id, at)| format!("{id}\t{at}"))
        .collect::<Vec<_>>()
        .join("\n");
    persist::set_string(LOCAL_STORAGE_KEY, &text);
}

/// Who reviewed an occurrence, when, and which version (`change`); `by` is
/// `None` for this device.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct Shown {
    pub by: Option<String>,
    pub at_ms: i64,
    pub change: u64,
}

/// The review in force in station run `run`: the station's (unless this
/// client ignores remote reviews), else this device's own. A review from an
/// earlier run does not count.
pub(in crate::telemetry_dashboard) fn reviewed(
    shared: Option<&Shared>,
    local: &[(String, i64)],
    remote: bool,
    run: &str,
    record: &Record,
    action: Action,
) -> Option<Shown> {
    if run.is_empty() {
        return None;
    }
    let station = shared.filter(|_| remote).and_then(|shared| {
        shared.reviews.iter().find(|r| {
            r.run_authority == run
                && r.authority == record.authority
                && r.occurrence_id == record.occurrence_id
                && r.action == action
                && r.change == record.change
        })
    });
    if let Some(review) = station {
        return Some(Shown {
            by: Some(review.reviewed_by.clone()),
            at_ms: review.reviewed_at_ms,
            change: review.change,
        });
    }
    let id = local_id(run, record, action);
    local
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, at)| Shown {
            by: None,
            at_ms: *at,
            change: record.change,
        })
}

pub(in crate::telemetry_dashboard) fn shown(record: &Record, action: Action) -> Option<Shown> {
    reviewed(
        SHARED.read().as_ref(),
        &LOCAL.read(),
        apply_remote(),
        &current_run(),
        record,
        action,
    )
}

/// Whether a review still covers `record`: made at its current version. A
/// later change (escalation, new reason) needs attention again.
pub(in crate::telemetry_dashboard) fn covers(review: &Shown, record: &Record) -> bool {
    review.change == record.change
}

/// The acknowledgement in force for an active or unknown condition, if any.
pub(in crate::telemetry_dashboard) fn acknowledgement(record: &Record) -> Option<Shown> {
    if record.state == ConditionState::Resolved {
        return None;
    }
    in_force(shown(record, Action::Acknowledge), record)
}

/// [`acknowledgement`] from the review found for `record`.
pub(in crate::telemetry_dashboard) fn in_force(
    review: Option<Shown>,
    record: &Record,
) -> Option<Shown> {
    review.filter(|review| record.state != ConditionState::Resolved && covers(review, record))
}

/// An active or unknown condition acknowledged here or by another viewer and
/// unchanged since: it stays listed, without blinking.
pub(in crate::telemetry_dashboard) fn acknowledged(record: &Record) -> bool {
    acknowledgement(record).is_some()
}

/// [`acknowledged`] through the station (`by` set): only this also takes the
/// condition out of the status card's counts and "Attention". A review kept
/// on this device leaves it counted.
pub(in crate::telemetry_dashboard) fn acknowledged_for_everyone(record: &Record) -> bool {
    acknowledgement(record).is_some_and(|review| review.by.is_some())
}

/// A resolved condition dismissed from the lists. Never an active or unknown one.
pub(in crate::telemetry_dashboard) fn dismissed(record: &Record) -> bool {
    record.state == ConditionState::Resolved && shown(record, Action::Dismiss).is_some()
}

/// Acknowledge and Dismiss of station conditions need the Actions permission
/// (`send_commands`); the station refuses anyone else (`actions_required`).
/// Read live from the session, so a permission change shows or hides the
/// control without a reload. Items about this device's own link are not
/// station conditions and stay dismissible for everyone.
pub(in crate::telemetry_dashboard) fn may_review() -> bool {
    crate::auth::can_view_actions()
}

/// The action a row offers, if any.
pub(in crate::telemetry_dashboard) fn offered(record: &Record) -> Option<Action> {
    offer(
        record,
        may_review(),
        SHARED.read().as_ref().is_some_and(|s| s.can_review_outages),
        acknowledged(record),
        dismissed(record),
    )
}

/// [`offered`] from its inputs.
pub(in crate::telemetry_dashboard) fn offer(
    record: &Record,
    may_review: bool,
    can_review_outages: bool,
    acknowledged: bool,
    dismissed: bool,
) -> Option<Action> {
    if !may_review {
        return None;
    }
    match record.state {
        ConditionState::Resolved => (!dismissed).then_some(Action::Dismiss),
        // A board outage keeps the administrator rule (its outage note, or a
        // shared review by an administrator); nobody else is offered one.
        _ if board_outage(record) && !can_review_outages => None,
        _ => (!acknowledged).then_some(Action::Acknowledge),
    }
}

/// How many active or unknown conditions of `severity` still need attention
/// (blinking): those in none of the `quiet` sets of occurrence ids
/// (acknowledged, matched to a dismissed board Abort, lower priority).
/// Counted directly, so one record in several sets is never subtracted twice.
pub(in crate::telemetry_dashboard) fn attention(
    records: &[Record],
    severity: Severity,
    quiet: &[&BTreeSet<&str>],
) -> usize {
    records
        .iter()
        .filter(|record| {
            record.severity == severity
                && record.state != ConditionState::Resolved
                && !quiet
                    .iter()
                    .any(|set| set.contains(record.occurrence_id.as_str()))
        })
        .count()
}

/// The status card's "Errors: N" and "Warnings: N" counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) struct CardCounts {
    pub errors: usize,
    pub warnings: usize,
}

/// What the status card counts: active or unknown conditions without a
/// station-shared acknowledgement that still covers them (`acknowledged`:
/// [`acknowledged_for_everyone`] or a station outage note). An acknowledged one
/// stays listed in its tab until its cause clears, but is no longer counted and
/// no longer holds "Attention"; a change after the review, or a recurrence (a
/// new occurrence), counts again. A review kept on this device does not count
/// here.
///
/// Errors: visible board Abort errors, plus unacknowledged error conditions,
/// minus those of them that are the same Abort (`matches_board_abort`). A
/// condition matched to a dismissed board Abort (`dismissed_aborts`) keeps its
/// earlier treatment. Warnings: unacknowledged warnings that are not lower
/// priority duplicates, plus awaited evidence that has no row yet.
pub(in crate::telemetry_dashboard) fn card_counts(
    records: &[Record],
    awaiting_evidence: &[String],
    acknowledged: &BTreeSet<&str>,
    dismissed_aborts: &BTreeSet<&str>,
    secondary_warnings: &BTreeSet<&str>,
    board_abort_errors: usize,
    matches_board_abort: impl Fn(&Record) -> bool,
) -> CardCounts {
    let open = |record: &&Record, severity| {
        record.severity == severity && record.state != ConditionState::Resolved
    };
    let counted = |record: &Record| {
        let id = record.occurrence_id.as_str();
        !acknowledged.contains(id) || dismissed_aborts.contains(id)
    };
    let errors = records
        .iter()
        .filter(|r| open(r, Severity::Error) && counted(r))
        .count();
    let overlap = records
        .iter()
        .filter(|r| {
            open(r, Severity::Error)
                && r.state == ConditionState::Active
                && counted(r)
                && matches_board_abort(r)
        })
        .count();
    let warnings = records
        .iter()
        .filter(|r| {
            let id = r.occurrence_id.as_str();
            open(r, Severity::Warning)
                && !acknowledged.contains(id)
                && !secondary_warnings.contains(id)
        })
        .count();
    let awaited_without_row = awaiting_evidence
        .iter()
        .filter(|key| {
            !records
                .iter()
                .any(|r| &r.key == *key && r.state == ConditionState::Unknown)
        })
        .count();
    CardCounts {
        errors: (board_abort_errors + errors).saturating_sub(overlap),
        warnings: warnings + awaited_without_row,
    }
}

fn board_outage(record: &Record) -> bool {
    record.key.starts_with("board_offline:")
        || record
            .cause_id
            .as_deref()
            .is_some_and(|cause| cause.starts_with("board_offline:"))
}

/// Whether this review goes to the station for every viewer.
pub(in crate::telemetry_dashboard) fn shares(
    shared: Option<&Shared>,
    keep_local: bool,
    record: &Record,
    action: Action,
) -> bool {
    !keep_local
        && shared.is_some_and(|s| {
            s.can_review
                && (action == Action::Dismiss || !board_outage(record) || s.can_review_outages)
        })
}

#[derive(Serialize)]
struct Selection<'a> {
    authority: &'a str,
    occurrence_id: &'a str,
    action: Action,
    /// The version this client displayed; the station refuses another.
    change: u64,
}

/// Shown when the station refuses a review because the alert changed.
pub(in crate::telemetry_dashboard) const CHANGED: &str =
    "This alert changed. Check it again before acknowledging.";

#[derive(Deserialize)]
struct Receipt {
    #[allow(dead_code)]
    review: Review,
}

fn station_reason(status: u16, body: &str) -> String {
    let value = serde_json::from_str::<serde_json::Value>(body).ok();
    if value
        .as_ref()
        .and_then(|v| v.get("code"))
        .and_then(|c| c.as_str())
        == Some("occurrence_changed")
    {
        return CHANGED.into();
    }
    value
        .and_then(|v| v.get("reason").and_then(|r| r.as_str()).map(str::to_owned))
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| format!("Shared review unavailable (HTTP {status})."))
}

/// Record the review on this device at once, and for every viewer when shared.
/// Returns the station's refusal text, if it refused.
pub(in crate::telemetry_dashboard) async fn review(
    record: Record,
    action: Action,
) -> Result<(), String> {
    if !may_review() {
        return Err("Only accounts with the Actions permission can acknowledge or dismiss.".into());
    }
    remember_locally(
        &current_run(),
        &record,
        action,
        clock::current_wallclock_ms(),
    );
    if !shares(SHARED.peek().as_ref(), keep_local(), &record, action) {
        return Ok(());
    }
    let owner = ExportOwner::capture_ordinary_selected(|| true)?;
    let body = Selection {
        authority: &record.authority,
        occurrence_id: &record.occurrence_id,
        action,
        change: record.change,
    };
    let reply = super::station_settings_request::post_independent_with_reason::<_, Receipt>(
        PATH,
        &body,
        Ok(owner),
        station_reason,
    )
    .await;
    refresh();
    reply.map(|_| ())
}

/// Read the station's reviews on each connection, each hint and each change
/// of the listed occurrences.
pub(in crate::telemetry_dashboard) fn use_shared_reviews() {
    let occurrences = use_memo(|| {
        super::ALERT_CONDITION_VIEW
            .read()
            .snapshot()
            .map(|s| {
                s.records
                    .iter()
                    .map(|r| r.occurrence_id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    let _ = use_resource(move || {
        let _ = (REFRESH(), *super::WS_EPOCH.read(), occurrences());
        let owner = ExportOwner::capture_observer_selected(|| true);
        async move {
            let result = read(owner).await;
            let next = result.ok();
            if *SHARED.peek() != next {
                *SHARED.write() = next;
            }
        }
    });
}

async fn read(owner: Result<Rc<ExportOwner>, String>) -> Result<Shared, String> {
    let owner = owner?;
    let shared = http_get_json_classified::<Shared>(
        PATH,
        Ok(owner.clone()),
        Some(ReadFailureText {
            http: station_reason,
            invalid_json: Some("No review list received."),
        }),
    )
    .await
    .map_err(|e| e.message)?;
    if !owner.is_current() {
        return Err("Connection changed.".into());
    }
    Ok(shared)
}

#[cfg(test)]
#[path = "occurrence_reviews_tests.rs"]
mod tests;

//! Presentation scope for related ordinary notices. Lifecycle and history use the original records.
use super::{ConditionState, Record, Severity, View};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;

pub(super) fn reported_cause<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(input)?;
    Ok(match value {
        serde_json::Value::String(id) if !id.trim().is_empty() && id.len() <= 160 => Some(id),
        _ => None,
    })
}

#[derive(Clone, Debug, Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct OutageTarget {
    condition_authority: String,
    condition_occurrence_id: String,
    outage_authority: String,
    outage_occurrence_id: String,
    source: String,
}

pub(super) fn optional_list<'de, D, T>(input: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(input)?;
    if !value
        .as_array()
        .is_some_and(|rows| rows.len() <= super::MAX_RECORDS)
    {
        return Ok(None);
    }
    Ok(serde_json::from_value(value).ok())
}

impl View {
    fn evaluated_active(&self, record: &Record) -> bool {
        self.connected
            && !self.invalid
            && record.state == ConditionState::Active
            && self.snapshot().is_some_and(|s| {
                s.authority == record.authority && !s.awaiting_evidence.contains(&record.key)
            })
            && self.evaluated.get(&record.key) == Some(&record.source)
    }

    /// An error restored from before a station restart that no reading has
    /// confirmed or cleared this session (state Unknown, in this station's
    /// current snapshot). A restored row keeps the identity it was raised
    /// with, so its authority is the earlier session's, never the snapshot's.
    fn restored_error(&self, record: &Record) -> bool {
        self.connected
            && !self.invalid
            && record.severity == Severity::Error
            && record.state == ConditionState::Unknown
            && !record.key.starts_with("board_abort:")
            && self.current_record(record).is_some()
    }

    /// The snapshot's own copy of `record`, matched by occurrence and identity.
    fn current_record(&self, record: &Record) -> Option<&Record> {
        let index = self.by_occurrence.get(&record.occurrence_id)?;
        self.snapshot()?
            .records
            .get(*index)
            .filter(|current| *current == record)
    }

    /// A row the station offers as a board outage to review: an active
    /// `board_offline:<board>` warning, or an error the station names as that
    /// board's outage (cause `board_offline:<board>`), active or restored.
    pub fn reviewable_outage(&self, record: &Record) -> bool {
        let board_cause = format!("board_offline:{}", record.source);
        match record.severity {
            Severity::Warning => record.key == board_cause && self.evaluated_active(record),
            Severity::Error => {
                record.cause_id.as_deref() == Some(board_cause.as_str())
                    && (self.evaluated_active(record) || self.restored_error(record))
            }
        }
    }

    /// A station that publishes neither a display selection nor outage links.
    pub fn without_station_links(&self) -> bool {
        self.snapshot().is_some_and(|s| {
            s.active_display_occurrence_ids.is_none() && s.outage_ack_targets.is_none()
        })
    }

    /// For a station without links: the active offline warning of the board
    /// that raised this active error. The error is then the one item shown for
    /// that cause. Board aborts are their own cause.
    pub fn same_board_outage(&self, condition: &Record) -> Option<&Record> {
        if !self.without_station_links()
            || condition.severity != Severity::Error
            || condition.key.starts_with("board_abort:")
            || !self.evaluated_active(condition)
        {
            return None;
        }
        self.snapshot()?.records.iter().find(|r| {
            r.severity == Severity::Warning
                && r.source == condition.source
                && r.key.strip_prefix("board_offline:") == Some(r.source.as_str())
                && self.evaluated_active(r)
        })
    }

    /// For a station without links: the board outage this row stands for,
    /// either its own offline warning or the offline warning behind its error.
    pub fn unlinked_outage(&self, record: &Record) -> Option<&Record> {
        if !self.without_station_links() {
            return None;
        }
        if record.severity == Severity::Error {
            if let Some(outage) = self.same_board_outage(record) {
                return Some(outage);
            }
            // A restored error has no outage row behind it: it is its own item
            // to acknowledge on this device.
            let index = self.by_occurrence.get(&record.occurrence_id)?;
            let current = self.snapshot()?.records.get(*index)?;
            return (current == record && self.restored_error(current)).then_some(current);
        }
        let index = self.by_occurrence.get(&record.occurrence_id)?;
        let current = self.snapshot()?.records.get(*index)?;
        (current == record
            && current.key.strip_prefix("board_offline:") == Some(current.source.as_str())
            && self.evaluated_active(current))
        .then_some(current)
    }

    pub fn lower_priority_warnings(&self) -> BTreeSet<&str> {
        let Some(snapshot) = self.snapshot().filter(|_| self.connected && !self.invalid) else {
            return BTreeSet::new();
        };
        if self.without_station_links() {
            return snapshot
                .records
                .iter()
                .filter_map(|r| self.same_board_outage(r))
                .map(|r| r.occurrence_id.as_str())
                .collect();
        }
        let Some(ids) = snapshot.active_display_occurrence_ids.as_ref() else {
            return BTreeSet::new();
        };
        let shown: BTreeSet<_> = ids.iter().map(String::as_str).collect();
        let active: BTreeSet<_> = snapshot
            .records
            .iter()
            .filter(|r| r.state == ConditionState::Active)
            .map(|r| r.occurrence_id.as_str())
            .collect();
        let errors: Vec<_> = snapshot
            .records
            .iter()
            .filter(|r| r.state == ConditionState::Active && r.severity == Severity::Error)
            .collect();
        if ids.len() != shown.len()
            || !shown.is_subset(&active)
            || !errors.iter().any(|r| self.evaluated_active(r))
            || errors
                .iter()
                .any(|r| !shown.contains(r.occurrence_id.as_str()))
        {
            return BTreeSet::new();
        }
        snapshot
            .records
            .iter()
            .filter(|r| {
                r.severity == Severity::Warning
                    && self.evaluated_active(r)
                    && !shown.contains(r.occurrence_id.as_str())
            })
            .map(|r| r.occurrence_id.as_str())
            .collect()
    }

    /// The station links the presented condition to the exact reviewable outage.
    pub fn board_outage_for(&self, condition: &Record) -> Option<&Record> {
        let snapshot = self.snapshot()?;
        let index = self.by_occurrence.get(&condition.occurrence_id)?;
        let current = snapshot.records.get(*index)?;
        if current != condition
            || !(self.evaluated_active(current) || self.reviewable_outage(current))
        {
            return None;
        }
        let is_outage = |r: &Record| self.reviewable_outage(r);
        let Some(targets) = &snapshot.outage_ack_targets else {
            return is_outage(current).then_some(current);
        };
        let mut related = targets.iter().filter(|l| {
            l.condition_authority == current.authority
                && l.condition_occurrence_id == current.occurrence_id
        });
        let target = related.next()?;
        if related.next().is_some() {
            return None;
        }
        let outage = snapshot
            .records
            .get(*self.by_occurrence.get(&target.outage_occurrence_id)?)?;
        // The outage's own authority: a row restored from before a restart
        // keeps its earlier session's, which differs from the snapshot's.
        (outage.authority == target.outage_authority
            && is_outage(outage)
            && target.source == outage.source
            && current.source == target.source
            && (is_outage(current) && current == outage || current.severity == Severity::Error))
            .then_some(outage)
    }
}

#[cfg(test)]
#[path = "station_display_tests.rs"]
mod station_display_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::alert_conditions::{Ingest, Snapshot};
    use serde_json::{Value, json};

    fn row(source: &str, episode: u8, severity: &str, cause: Value) -> Value {
        json!({"key":format!("status-{episode}"),"authority":"station-a","occurrence_id":format!("station-a:{episode}"),
            "source":source,"severity":severity,"cause_id":cause,"state":"active","raised_at_ms":10,"updated_at_ms":11,
            "resolved_at_ms":null,"message":"Status unavailable"})
    }
    fn snapshot(rows: &[Value], revision: u64, hidden: &[&str]) -> Snapshot {
        serde_json::from_value(json!({"version":1,"authority":"station-a","revision":revision,"complete":true,"records":rows,
            "active_display_occurrence_ids":rows.iter().filter(|r|r["state"]=="active" && !hidden.contains(&r["occurrence_id"].as_str().unwrap())).map(|r|&r["occurrence_id"]).collect::<Vec<_>>(),
            "evaluated":rows.iter().map(|item|json!({"key":item["key"],"source":item["source"]})).collect::<Vec<_>>(),
            "awaiting_evidence":[],"persistence_error":null})).unwrap()
    }
    #[test]
    fn cause_identity_uses_the_station_utf8_byte_limit() {
        let at_limit = "é".repeat(80);
        for (input, expected) in [
            (json!(&at_limit), Some(at_limit.clone())),
            (json!(format!("{at_limit}a")), None),
            (json!("  "), None),
            (json!(17), None),
            (json!(" pass through "), Some(" pass through ".to_owned())),
        ] {
            let record: Record = serde_json::from_value(row("desk", 1, "warning", input)).unwrap();
            assert_eq!(record.cause_id, expected);
        }
    }

    #[test]
    fn explicit_causes_keep_independent_boards_channels_and_clocks_visible() {
        for (source, cause, other) in [
            ("archive board", "board:archive-a", "board:archive-b"),
            ("pressure display", "pressure:desk:1", "pressure:desk:2"),
            ("scale display", "scale:left", "scale:right"),
            ("clock display", "clock:office", "clock:scanner"),
        ] {
            let mut view = View::default();
            let epoch = view.begin_connection();
            let rows = vec![
                row(source, 1, "warning", json!(cause)),
                row(source, 2, "error", json!(cause)),
                row(source, 3, "warning", json!(other)),
                row(source, 4, "error", json!(cause)),
            ];
            assert_eq!(
                view.ingest(epoch, snapshot(&rows, 1, &["station-a:1"])),
                Ingest::Accepted
            );
            assert_eq!(
                view.lower_priority_warnings(),
                BTreeSet::from(["station-a:1"])
            );
            assert_eq!(view.snapshot().unwrap().records.len(), 4);
            assert_eq!(view.summary(false, false).active_warnings, 2);
            assert_eq!(view.summary(false, false).active_errors, 2);
        }
    }
    #[test]
    fn clearance_restores_only_a_still_active_warning() {
        let mut view = View::default();
        let epoch = view.begin_connection();
        let mut rows = vec![
            row("desk", 1, "warning", json!("desk clock")),
            row("desk", 2, "error", json!("desk clock")),
        ];
        assert_eq!(
            view.ingest(epoch, snapshot(&rows, 1, &["station-a:1"])),
            Ingest::Accepted
        );
        assert_eq!(view.lower_priority_warnings().len(), 1);
        rows[1]["state"] = json!("resolved");
        rows[1]["resolved_at_ms"] = json!(12);
        assert_eq!(
            view.ingest(epoch, snapshot(&rows, 2, &[])),
            Ingest::Accepted
        );
        assert!(view.lower_priority_warnings().is_empty());
        assert_eq!(view.summary(false, false).active_warnings, 1);
        rows[0]["state"] = json!("resolved");
        rows[0]["resolved_at_ms"] = json!(13);
        assert_eq!(
            view.ingest(epoch, snapshot(&rows, 3, &[])),
            Ingest::Accepted
        );
        assert_eq!(view.summary(false, false).active_warnings, 0);
        assert_eq!(view.snapshot().unwrap().records.len(), 2);
    }
    #[test]
    fn older_unconfirmed_malformed_and_cross_station_records_stay_visible() {
        let mut view = View::default();
        let epoch = view.begin_connection();
        let mut warning = row("desk", 1, "warning", Value::Null);
        warning.as_object_mut().unwrap().remove("cause_id");
        let mut unknown = row("desk", 2, "error", json!("desk"));
        unknown["state"] = json!("unknown");
        let mut foreign = row("desk", 3, "error", json!("desk"));
        foreign["authority"] = json!("station-b");
        foreign["occurrence_id"] = json!("station-b:3");
        let rows = vec![
            warning,
            row("desk", 4, "warning", json!("desk")),
            unknown,
            foreign,
            row("desk", 5, "error", json!(4)),
            row("desk", 6, "error", json!("  ")),
        ];
        assert_eq!(
            view.ingest(epoch, snapshot(&rows, 1, &[])),
            Ingest::Accepted
        );
        assert!(view.lower_priority_warnings().is_empty());
        let mut current = rows;
        current.push(row("desk", 7, "error", json!("desk")));
        assert_eq!(
            view.ingest(epoch, snapshot(&current, 2, &["station-a:4"])),
            Ingest::Accepted
        );
        assert_eq!(
            view.lower_priority_warnings(),
            BTreeSet::from(["station-a:4"])
        );
        view.disconnect(epoch);
        assert!(view.lower_priority_warnings().is_empty());
    }

    #[test]
    fn a_station_without_links_shows_one_item_for_an_offline_board_and_its_error() {
        let mut view = View::default();
        let epoch = view.begin_connection();
        let mut rows = vec![
            row("VB", 1, "warning", Value::Null),
            row("VB", 2, "error", Value::Null),
            row("VB", 3, "error", Value::Null),
            row("GB", 4, "warning", Value::Null),
        ];
        rows[0]["key"] = json!("board_offline:VB");
        rows[1]["key"] = json!("tank_pressure_unavailable:VB");
        rows[2]["key"] = json!("board_abort:VB");
        rows[3]["key"] = json!("board_offline:GB");
        let mut current = snapshot(&rows, 1, &[]);
        current.active_display_occurrence_ids = None;
        assert_eq!(view.ingest(epoch, current), Ingest::Accepted);
        assert!(view.without_station_links());
        assert_eq!(
            view.lower_priority_warnings(),
            BTreeSet::from(["station-a:1"])
        );
        let records = view.snapshot().unwrap().records.clone();
        assert_eq!(
            view.unlinked_outage(&records[1])
                .map(|r| r.occurrence_id.as_str()),
            Some("station-a:1")
        );
        assert!(
            view.unlinked_outage(&records[2]).is_none(),
            "an abort is its own cause"
        );
        assert_eq!(
            view.unlinked_outage(&records[3])
                .map(|r| r.occurrence_id.as_str()),
            Some("station-a:4")
        );
        // A station that publishes links decides itself.
        let mut linked = snapshot(&rows, 2, &[]);
        linked.outage_ack_targets = Some(Vec::new());
        assert_eq!(view.ingest(epoch, linked), Ingest::Accepted);
        assert!(view.unlinked_outage(&records[1]).is_none());
    }
}

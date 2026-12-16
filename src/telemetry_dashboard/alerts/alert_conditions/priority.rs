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

    pub fn lower_priority_warnings(&self) -> BTreeSet<&str> {
        let Some(snapshot) = self.snapshot().filter(|_| self.connected && !self.invalid) else {
            return BTreeSet::new();
        };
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
        if current != condition || !self.evaluated_active(current) {
            return None;
        }
        let is_outage = |r: &Record| {
            r.severity == Severity::Warning
                && r.key.strip_prefix("board_offline:") == Some(r.source.as_str())
        };
        let Some(targets) = &snapshot.outage_ack_targets else {
            return is_outage(current).then_some(current);
        };
        let mut related = targets.iter().filter(|l| {
            l.condition_authority == current.authority
                && l.condition_occurrence_id == current.occurrence_id
        });
        let target = related.next()?;
        if related.next().is_some() || target.outage_authority != snapshot.authority {
            return None;
        }
        let outage = snapshot
            .records
            .get(*self.by_occurrence.get(&target.outage_occurrence_id)?)?;
        (self.evaluated_active(outage)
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
}

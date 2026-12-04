//! The one rule every sensor readout follows (dashboard cards, pinned
//! telemetry, Data readouts, live-diagram readings, the watch items):
//!
//! * **Stale.** A reading older than its stale limit is shown as
//!   [`NO_DATA_TEXT`], never as the old number; the last value may follow
//!   only as small secondary text ("last 898.94 psig, 17 min ago"). The limit
//!   is [`SENSOR_STALE_MS`] unless the readout already has its own (a
//!   diagram's `stale_ms`, a watch item's `stale_after_ms`).
//! * **Channel status.** When the station's layout names a status channel
//!   for the reading (`channel_statuses`, docs/backend-contract.md) and the
//!   status received with the reading has a label, the label ("No sensor")
//!   is shown instead of the number. The labels come from the station.
use super::super::layout::ChannelStatusBinding;
use crate::telemetry_dashboard::types::TelemetryRow;

/// Stale limit of a live sensor reading (the dashboard cards' and watch
/// items' limit before this rule was shared).
pub(crate) const SENSOR_STALE_MS: i64 = 10_000;
/// The main value of a stale reading.
pub(crate) const NO_DATA_TEXT: &str = "No data";
/// A status row applies to a reading received at most this long after it
/// (the station sends them together; a newer reading from another source,
/// e.g. a stand-in feed, is not covered by an older status).
pub(crate) const STATUS_MATCH_MS: i64 = 500;

/// Past the stale limit.
pub(crate) fn is_stale(age_ms: i64, stale_after_ms: i64) -> bool {
    age_ms > stale_after_ms
}

/// A coarse age: "17 s", "17 min", "2 h".
pub(crate) fn format_age(age_ms: i64) -> String {
    let s = age_ms.max(0) / 1000;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", s / 60)
    } else {
        format!("{} h", s / 3600)
    }
}

/// What one readout shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    /// The big value: the reading, or [`NO_DATA_TEXT`].
    pub main: String,
    /// Secondary text of a stale reading: "last <value>, <age> ago".
    pub note: Option<String>,
    pub stale: bool,
}

/// The rule: `value_text` is the reading as shown when fresh; `age_ms` its
/// age (None: never received, shown as is).
pub(crate) fn shown(value_text: &str, age_ms: Option<i64>, stale_after_ms: i64) -> Shown {
    match age_ms {
        Some(age) if is_stale(age, stale_after_ms) => Shown {
            main: NO_DATA_TEXT.to_string(),
            note: Some(last_note(value_text, age)),
            stale: true,
        },
        _ => Shown {
            main: value_text.to_string(),
            note: None,
            stale: false,
        },
    }
}

/// "last 898.94 psig, 17 min ago".
pub(crate) fn last_note(value_text: &str, age_ms: i64) -> String {
    format!("last {value_text}, {} ago", format_age(age_ms))
}

/// The label of `status_row` for a reading received at `value_received_ms`,
/// when the status came with it and its value is labelled.
pub(crate) fn status_label_of(
    binding: &ChannelStatusBinding,
    status_row: &TelemetryRow,
    value_received_ms: i64,
) -> Option<String> {
    let received = crate::telemetry_dashboard::clock::telemetry_row_received_ms(status_row);
    if received.saturating_add(STATUS_MATCH_MS) < value_received_ms {
        return None;
    }
    let value = status_row
        .values
        .get(binding.status.index)
        .copied()
        .flatten()
        .filter(|v| v.is_finite())?;
    binding
        .labels
        .get(&(value.round() as i64).to_string())
        .cloned()
}

/// The layout's status label for the latest reading of a channel received at
/// `value_received_ms`, if any.
pub(crate) fn status_label(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
    value_received_ms: i64,
) -> Option<String> {
    let binding = crate::telemetry_dashboard::vehicle_bindings::channel_status_for(
        data_type, sender_id, index,
    )?;
    let row = crate::telemetry_dashboard::latest_telemetry_row(
        &binding.status.data_type,
        binding.status.sender_id.as_deref(),
    )?;
    status_label_of(&binding, &row, value_received_ms)
}

/// The rule for a live readout of `row` (channel `index` of `data_type` /
/// `sender_id`) whose fresh text is `text`: the status label, then the stale
/// limit [`SENSOR_STALE_MS`].
pub(crate) fn apply_row(
    row: &TelemetryRow,
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
    text: String,
) -> Shown {
    let received = crate::telemetry_dashboard::clock::telemetry_row_received_ms(row);
    let age = crate::telemetry_dashboard::current_wallclock_ms()
        .saturating_sub(received)
        .max(0);
    // A layout stand-in row carries its real sender: the status channel of
    // that sender applies, never the silent channel's.
    let sender = if row.sender_id.is_empty() {
        sender_id
    } else {
        Some(row.sender_id.as_str())
    };
    let text = status_label(data_type, sender, index, received).unwrap_or(text);
    shown(&text, Some(age), SENSOR_STALE_MS)
}

/// [`apply_row`] on the latest row of the channel; never received: `text`.
pub(crate) fn apply_latest(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
    text: String,
) -> Shown {
    match crate::telemetry_dashboard::latest_telemetry_row(data_type, sender_id) {
        Some(row) => apply_row(&row, data_type, sender_id, index, text),
        None => shown(&text, None, SENSOR_STALE_MS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::layout::WatchChannel;

    #[test]
    fn a_stale_reading_is_no_data_with_the_last_value_as_a_note() {
        let fresh = shown("898.94 psig", Some(SENSOR_STALE_MS), SENSOR_STALE_MS);
        assert_eq!(fresh.main, "898.94 psig");
        assert_eq!((fresh.note, fresh.stale), (None, false));
        let stale = shown("898.94 psig", Some(1_021_000), SENSOR_STALE_MS);
        assert_eq!(stale.main, NO_DATA_TEXT);
        assert_eq!(stale.note.as_deref(), Some("last 898.94 psig, 17 min ago"));
        assert!(stale.stale);
        assert_eq!(shown("—", None, SENSOR_STALE_MS).main, "—");
        assert_eq!(format_age(59_999), "59 s");
        assert_eq!(format_age(7_300_000), "2 h");
    }

    fn binding() -> ChannelStatusBinding {
        ChannelStatusBinding {
            data_type: "COMBUSTION_CHAMBER_PRESSURE".into(),
            sender_id: Some("DAQ".into()),
            index: 0,
            status: WatchChannel {
                data_type: "COMBUSTION_CHAMBER_SENSOR_STATUS".into(),
                sender_id: Some("DAQ".into()),
                index: 0,
            },
            labels: [("1".to_string(), "No sensor".to_string())].into(),
        }
    }

    fn status_row(value: f32, received: i64) -> TelemetryRow {
        serde_json::from_value(serde_json::json!({
            "timestamp_ms": received,
            "received_timestamp_ms": received,
            "data_type": "COMBUSTION_CHAMBER_SENSOR_STATUS",
            "sender_id": "DAQ",
            "values": [value],
        }))
        .unwrap()
    }

    #[test]
    fn a_labelled_status_received_with_the_reading_replaces_it() {
        let b = binding();
        assert_eq!(
            status_label_of(&b, &status_row(1.0, 1_000), 1_000).as_deref(),
            Some("No sensor")
        );
        // Unlabelled value: the reading shows.
        assert_eq!(status_label_of(&b, &status_row(0.0, 1_000), 1_000), None);
        // A newer reading the status did not come with (another source).
        assert_eq!(status_label_of(&b, &status_row(1.0, 1_000), 2_000), None);
        // Stale with a status: no data, the label as the last value.
        let s = shown("No sensor", Some(60_000), SENSOR_STALE_MS);
        assert_eq!(s.main, NO_DATA_TEXT);
        assert_eq!(s.note.as_deref(), Some("last No sensor, 1 min ago"));
    }
}

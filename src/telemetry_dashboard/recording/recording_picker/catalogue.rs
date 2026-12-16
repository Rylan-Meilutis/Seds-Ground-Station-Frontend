//! Classify only station-listed recordings. Store metadata enriches matching IDs.
use super::timestamps::{legacy_timestamp, local_timestamp};
use crate::telemetry_dashboard::dashboard_messages::format_clock_time;
use crate::telemetry_dashboard::replay::vehicle_replay::{Flights, Recording};
use serde::Deserialize;
use std::collections::BTreeMap;
use time::{Date, OffsetDateTime};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Store {
    groups: Vec<Group>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Group {
    captures: Vec<Capture>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Capture {
    id: String,
    title: String,
    capture_purpose: Option<String>,
    label: String,
    event_type: String,
    manifest: Manifest,
    attachments: Vec<Attachment>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Attachment {
    id: String,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Manifest {
    station_mode: String,
    simulated: Option<bool>,
    provenance: Option<String>,
    event_start_ms: Option<i64>,
    window_start_ms: Option<i64>,
    window_end_ms: Option<i64>,
    result: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Section {
    Captures,
    Other,
    Rolling,
}
impl Section {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Captures => "Event captures",
            Self::Other => "Other recordings",
            Self::Rolling => "Rolling segments",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Kind {
    TestFire,
    Hitl,
    Fill,
    Manual,
    Other,
}
impl Kind {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::TestFire => "Test fire",
            Self::Hitl => "HITL",
            Self::Fill => "Fill",
            Self::Manual => "Manual save",
            Self::Other => "Other",
        }
    }
    fn from_metadata(event: &str, mode: &str) -> Self {
        match event {
            "fill" => Self::Fill,
            "manual" => Self::Manual,
            "hitl" => Self::Hitl,
            "test_fire" => Self::TestFire,
            "launch" => match mode {
                "test_fire" => Self::TestFire,
                "hitl" => Self::Hitl,
                _ => Self::Other,
            },
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub id: String,
    pub title: String,
    pub section: Section,
    pub kind: Kind,
    pub time: Option<OffsetDateTime>,
    from_name: bool,
    simulated: bool,
    pub duration: Option<i64>,
    pub detail: String,
    pub mode: String,
    run: bool,
    pub result: Option<String>,
}
impl Row {
    fn from_record(record: &Recording) -> Self {
        let kind = Kind::from_metadata(record.event_type.as_deref().unwrap_or(""), "");
        let mut detail = super::super::recording_store_view::size_label(record.bytes);
        if record.active {
            detail.push_str(" · Being recorded");
        }
        if record.kind.as_deref() == Some("attachment") {
            detail = format!("Attachment · {detail}");
        }
        Self {
            id: record.id.clone(),
            title: record_name(record, kind).unwrap_or_else(|| record.id.clone()),
            section: match record.kind.as_deref() {
                Some("rolling") => Section::Rolling,
                Some("capture" | "attachment") => Section::Captures,
                _ => Section::Other,
            },
            kind,
            time: record.start_ms.and_then(local_timestamp),
            from_name: false,
            simulated: false,
            duration: duration(record.start_ms, record.end_ms),
            detail,
            mode: String::new(),
            run: record.kind.as_deref() == Some("capture")
                && run_kind(record.event_type.as_deref().unwrap_or("")),
            result: None,
        }
    }
    pub(super) fn time_line(&self, clock_24h: bool) -> String {
        let time = self
            .time
            .map(|v| {
                let source = if self.from_name {
                    "from file name"
                } else {
                    "station time"
                };
                format!("{} ({source})", clock_label(v, clock_24h))
            })
            .unwrap_or_else(|| "Time unknown".into());
        let duration = self
            .duration
            .map(super::super::recording_store_view::duration_label)
            .unwrap_or_else(|| "Duration unknown".into());
        format!("{time} · {duration}")
    }
    fn matches(&self, query: &str) -> bool {
        self.title.to_lowercase().contains(query)
            || self.id.to_lowercase().contains(query)
            || self.kind.title().to_lowercase().contains(query)
            || self.detail.to_lowercase().contains(query)
            || self.mode.to_lowercase().contains(query)
            || self.section.title().to_lowercase().contains(query)
            || self
                .result
                .as_deref()
                .is_some_and(|s| s.to_lowercase().contains(query))
            || self.time.is_some_and(|t| {
                [true, false].into_iter().any(|pref| {
                    format!("{} {}", t.date(), clock_label(t, pref))
                        .to_lowercase()
                        .contains(query)
                })
            })
    }
}

fn clock_label(value: OffsetDateTime, clock_24h: bool) -> String {
    format_clock_time(
        value.hour().into(),
        value.minute().into(),
        value.second().into(),
        clock_24h,
    )
}

/// Saved names are independent of the capture classification. Older lists can
/// still carry their stock HITL name after the store supplies a more specific title.
fn capture_name(label: &str, title: &str, kind: Kind, attachment: bool) -> String {
    let name = label.strip_suffix(" (attachment)").unwrap_or(label);
    if !name.trim().is_empty()
        && !(name == "HITL run" && matches!(kind, Kind::Hitl | Kind::TestFire))
    {
        return label.to_owned();
    }
    let display = if !title.trim().is_empty() && !(kind == Kind::TestFire && title == "HITL run") {
        title
    } else if kind == Kind::TestFire {
        "Test fire"
    } else {
        name
    };
    if attachment && !display.is_empty() {
        format!("{display} (attachment)")
    } else {
        display.to_owned()
    }
}

pub(super) fn listed_title(records: &[Recording], flights: &Flights, id: &str) -> Option<String> {
    if let Some(flight) = flights.flights.iter().find(|f| {
        !f.label.trim().is_empty()
            && (f.replay_id == id || f.alternatives.iter().any(|s| s.replay_id == id))
    }) {
        return Some(capture_name(
            &flight.label,
            "",
            Kind::from_metadata(&flight.event_type, &flight.station_mode),
            false,
        ));
    }
    let record = records.iter().find(|r| r.id == id)?;
    record_name(
        record,
        Kind::from_metadata(record.event_type.as_deref().unwrap_or(""), ""),
    )
}

fn record_name(record: &Recording, kind: Kind) -> Option<String> {
    let label = record.label.as_deref().filter(|s| !s.trim().is_empty())?;
    Some(capture_name(
        label,
        "",
        kind,
        record.kind.as_deref() == Some("attachment"),
    ))
}

fn run_kind(event: &str) -> bool {
    matches!(event, "launch" | "test_fire" | "hitl")
}
fn duration(start: Option<i64>, end: Option<i64>) -> Option<i64> {
    end?.checked_sub(start?).filter(|n| *n >= 0)
}
pub(super) type Days = BTreeMap<std::cmp::Reverse<Option<Date>>, BTreeMap<Kind, Vec<Row>>>;
pub(super) fn folders(
    records: &[Recording],
    flights: &Flights,
    store: Option<&Store>,
    search: &str,
    runs_only: bool,
) -> BTreeMap<Section, Days> {
    let mut rows: BTreeMap<_, _> = records
        .iter()
        .filter(|r| !r.id.is_empty())
        .map(|r| (r.id.clone(), Row::from_record(r)))
        .collect();
    for flight in &flights.flights {
        for source in flight
            .sources()
            .into_iter()
            .filter(|s| !s.replay_id.is_empty())
        {
            let row = rows.entry(source.replay_id.clone()).or_insert_with(|| {
                Row::from_record(&Recording {
                    id: source.replay_id,
                    ..Default::default()
                })
            });
            row.section = Section::Captures;
            row.kind = Kind::from_metadata(&flight.event_type, &flight.station_mode);
            if !flight.label.trim().is_empty() {
                row.title = capture_name(&flight.label, "", row.kind, false);
            }
            row.mode.clone_from(&flight.station_mode);
            row.run |= row.id == flight.capture_id && run_kind(&flight.event_type);
            row.time = flight
                .window_start_ms
                .and_then(local_timestamp)
                .or(row.time);
            row.duration = duration(flight.window_start_ms, flight.window_end_ms).or(row.duration);
            row.detail = source.data_source.label;
            row.simulated = flight.simulated == Some(true);
        }
    }
    for capture in store
        .into_iter()
        .flat_map(|s| &s.groups)
        .flat_map(|g| &g.captures)
    {
        let manifest = &capture.manifest;
        for id in std::iter::once(&capture.id).chain(capture.attachments.iter().map(|a| &a.id)) {
            let Some(row) = rows.get_mut(id) else {
                continue;
            };
            row.section = Section::Captures;
            if !capture.event_type.is_empty() {
                row.kind = Kind::from_metadata(&capture.event_type, &manifest.station_mode);
                row.run = run_kind(&capture.event_type);
            }
            row.run &= row.id == capture.id;
            if !manifest.station_mode.is_empty() {
                row.mode.clone_from(&manifest.station_mode);
            }
            if row.kind == Kind::Hitl
                && (capture.capture_purpose.as_deref() == Some("test_fire")
                    || matches!(capture.title.as_str(), "Test fire" | "Test fire (HITL)"))
            {
                row.kind = Kind::TestFire;
            }
            row.simulated = match manifest.provenance.as_deref() {
                Some("firmware_sim" | "internal_flight_sim") => true,
                Some("hardware") => manifest.simulated.unwrap_or(false),
                _ => manifest.simulated.unwrap_or(row.simulated),
            };
            let attachment = id != &capture.id;
            let saved_name = if !attachment && !capture.label.trim().is_empty() {
                &capture.label
            } else if row.title == row.id {
                ""
            } else {
                &row.title
            };
            let name = capture_name(saved_name, &capture.title, row.kind, attachment);
            if !name.is_empty() {
                row.title = name;
            }
            row.time = manifest
                .event_start_ms
                .and_then(local_timestamp)
                .or_else(|| manifest.window_start_ms.and_then(local_timestamp))
                .or(row.time);
            row.duration =
                duration(manifest.window_start_ms, manifest.window_end_ms).or(row.duration);
            row.result = manifest.result.clone().filter(|r| !r.trim().is_empty());
        }
    }
    if runs_only {
        rows.retain(|_, row| row.run);
    }
    let mut names = BTreeMap::<String, usize>::new();
    for row in rows.values_mut() {
        if row.time.is_none() {
            row.time = legacy_timestamp(&row.id);
            row.from_name = row.time.is_some();
        }
        if row.simulated {
            if !row.detail.is_empty() {
                row.detail.push_str(" · ");
            }
            row.detail.push_str("Simulated");
        }
        *names.entry(row.title.clone()).or_default() += 1;
    }
    let needle = search.trim().to_lowercase();
    let mut groups = BTreeMap::<Section, Days>::new();
    for mut row in rows
        .into_values()
        .filter(|r| needle.is_empty() || r.matches(&needle))
    {
        if names[&row.title] > 1 && row.title != row.id {
            if !row.detail.is_empty() {
                row.detail.push_str(" · ");
            }
            row.detail.push_str(&row.id);
        }
        groups
            .entry(row.section)
            .or_default()
            .entry(std::cmp::Reverse(row.time.map(|dt| dt.date())))
            .or_default()
            .entry(if runs_only { Kind::Other } else { row.kind })
            .or_default()
            .push(row);
    }
    for group in groups
        .values_mut()
        .flat_map(|days| days.values_mut())
        .flat_map(|kinds| kinds.values_mut())
    {
        group.sort_by(|a, b| {
            b.time
                .cmp(&a.time)
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.id.cmp(&b.id))
        });
    }
    groups
}

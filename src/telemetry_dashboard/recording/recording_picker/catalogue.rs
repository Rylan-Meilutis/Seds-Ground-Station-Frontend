//! Classify only station-listed recordings. Store metadata enriches matching IDs.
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
    pub duration: Option<i64>,
    pub detail: String,
    pub mode: String,
    run: bool,
    pub result: Option<String>,
}
impl Row {
    fn from_record(record: &Recording) -> Self {
        let label = record.label.as_deref().filter(|s| !s.trim().is_empty());
        let mut detail = super::super::recording_store_view::size_label(record.bytes);
        if record.active {
            detail.push_str(" · Being recorded");
        }
        if record.kind.as_deref() == Some("attachment") {
            detail = format!("Attachment · {detail}");
        }
        Self {
            id: record.id.clone(),
            title: label.unwrap_or(&record.id).into(),
            section: match record.kind.as_deref() {
                Some("rolling") => Section::Rolling,
                Some("capture" | "attachment") => Section::Captures,
                _ => Section::Other,
            },
            kind: Kind::from_metadata(record.event_type.as_deref().unwrap_or(""), ""),
            time: record.start_ms.and_then(utc_timestamp),
            duration: duration(record.start_ms, record.end_ms),
            detail,
            mode: String::new(),
            run: record.kind.as_deref() == Some("capture")
                && run_kind(record.event_type.as_deref().unwrap_or("")),
            result: None,
        }
    }
    pub(super) fn time_line(&self) -> String {
        let time = self
            .time
            .map(|v| format!("{} UTC", clock_label(v)))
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
            || self
                .time
                .is_some_and(|t| format!("{} {}", t.date(), clock_label(t)).contains(query))
    }
}
fn utc_timestamp(ms: i64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
}

fn clock_label(value: OffsetDateTime) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        value.hour(),
        value.minute(),
        value.second()
    )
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
            if !flight.label.is_empty() {
                row.title.clone_from(&flight.label);
            }
            row.kind = Kind::from_metadata(&flight.event_type, &flight.station_mode);
            row.mode.clone_from(&flight.station_mode);
            row.run |= row.id == flight.capture_id && run_kind(&flight.event_type);
            row.time = flight.window_start_ms.and_then(utc_timestamp).or(row.time);
            row.duration = duration(flight.window_start_ms, flight.window_end_ms).or(row.duration);
            row.detail = source.data_source.label;
            if flight.simulated {
                if !row.detail.is_empty() {
                    row.detail.push_str(" · ");
                }
                row.detail.push_str("Simulated");
            }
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
            if id == &capture.id && !capture.label.trim().is_empty() {
                row.title.clone_from(&capture.label);
            }
            row.time = manifest
                .event_start_ms
                .or(manifest.window_start_ms)
                .and_then(utc_timestamp)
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
    for row in rows.values() {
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

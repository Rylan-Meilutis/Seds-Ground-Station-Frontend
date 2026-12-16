//! A file-backed workspace uses only the already-opened archive.
use super::timeline::Event;
use crate::telemetry_dashboard::{
    local_station::{self, Session, Source},
    map_3d::FlightTrack,
    replay::{
        diagrams,
        saved_replay::{Frame, ReplayContext, Sample, SeriesInfo},
    },
    vehicle_geometry,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

mod extras;
mod metadata;
#[cfg(test)]
mod tests;

type Rows = BTreeMap<(String, String), Vec<Sample>>;

pub(in crate::telemetry_dashboard::replay) struct PortableReplay {
    pub(super) recording: String,
    pub(super) title: String,
    pub(super) start_ms: i64,
    pub(super) end_ms: i64,
    pub(super) context: ReplayContext,
    pub(super) labels: BTreeMap<String, (String, Vec<String>)>,
    pub(super) events: Vec<Event>,
    pub(super) trajectory: Option<Rc<FlightTrack>>,
    pub(super) terrain_extras: Option<Rc<Value>>,
    pub(super) overlay: Option<Rc<Value>>,
    pub(super) media: Option<Rc<local_station::media::Media>>,
    rows: Rows,
    ambiguous_types: BTreeSet<String>,
}

impl PortableReplay {
    pub(in crate::telemetry_dashboard::replay) fn from_session(
        session: &Session,
    ) -> Result<Self, String> {
        let Source::Replay { file_name } = &session.source else {
            return Err("Choose a saved replay file.".into());
        };
        let doc = session
            .replay_document
            .as_ref()
            .ok_or("The file has no saved replay document.")?;
        let manifest = session.manifest.as_ref().unwrap_or(&Value::Null);
        let manifest_id = metadata::text(&manifest["source"]["recording"]);
        let document_id = metadata::text(&doc["recording"]);
        if manifest_id.zip(document_id).is_some_and(|(a, b)| a != b) {
            return Err("The bundle and its replay document name different recordings.".into());
        }
        let basename = file_name
            .rsplit(['/', '\\'])
            .next()
            .filter(|v| !v.is_empty())
            .unwrap_or("Replay file");
        let recording = manifest_id.or(document_id).unwrap_or(basename).to_owned();
        let saved_entry = session.recordings.iter().find(|r| r.id == recording);
        let title = session
            .predicted
            .as_deref()
            .or_else(|| metadata::text(&doc["label"]))
            .or_else(|| {
                saved_entry
                    .map(|r| r.label.as_str())
                    .filter(|v| !v.trim().is_empty())
            })
            .or_else(|| metadata::text(&manifest["label"]))
            .unwrap_or(&recording)
            .to_owned();

        let mut context = metadata::context(session, doc, manifest, &recording)?;
        if let Some(value) = &session.vehicle_geometry
            && let Ok(mut geometry) = vehicle_geometry::parse(&value.to_string())
        {
            if geometry.source.rocket.trim().is_empty() {
                geometry.source.rocket = "Recorded vehicle".into();
            }
            let mut catalog = diagrams::saved_catalog(&context);
            if context.diagram_catalog.is_none() {
                catalog.origin = diagrams::Catalog::APP_TEMPLATE;
            }
            catalog.geometry = Some(Rc::new(geometry));
            context.diagram_catalog = Some(catalog);
        }
        let rows = indexed_rows(doc)?;
        let (start_ms, end_ms) = metadata::bounds(manifest, &context, &rows)?;
        context.start_ms = Some(start_ms);
        context.end_ms = Some(end_ms);
        if context.series.is_empty() {
            context.series = rows
                .iter()
                .map(|((ty, sender), list)| SeriesInfo {
                    data_type: ty.clone(),
                    sender_id: sender.clone(),
                    rows: list.len() as i64,
                })
                .collect();
        }
        let ambiguous_types = diagrams::ambiguous_senders(
            rows.keys()
                .map(|(ty, sender)| (ty, sender))
                .chain(context.series.iter().map(|s| (&s.data_type, &s.sender_id))),
        );
        let trajectory = extras::trajectory(session, doc);
        let events = extras::events(session, doc, trajectory.as_deref(), start_ms, end_ms);
        let terrain_extras = extras::terrain(session, &doc["replay_extras"]);
        let overlay = metadata::saved_route(session, &recording, "overlays")
            .filter(Value::is_object)
            .map(Rc::new);
        Ok(Self {
            recording,
            title,
            start_ms,
            end_ms,
            context,
            labels: metadata::labels(&session.layout),
            events,
            trajectory,
            terrain_extras,
            overlay,
            media: session.media.clone(),
            rows,
            ambiguous_types,
        })
    }

    /// Keep the original validity endpoint so the same stale/gap rules apply to both readers.
    pub(super) fn frame_at(&self, cursor_ms: i64) -> Frame {
        let mut frame = Frame {
            at_ms: cursor_ms,
            ambiguous_types: self.ambiguous_types.clone(),
            ..Frame::default()
        };
        if (self.start_ms..=self.end_ms).contains(&cursor_ms) {
            for (key, series) in &self.rows {
                let next = series.partition_point(|row| row.timestamp_ms <= cursor_ms);
                if let Some(index) = next.checked_sub(1) {
                    frame.latest.insert(key.clone(), series[index].clone());
                }
            }
        }
        frame
    }
}

fn indexed_rows(doc: &Value) -> Result<Rows, String> {
    let mut rows = Rows::new();
    for row in doc["samples"].as_array().into_iter().flatten() {
        let Some(sample) = sample_row(row) else {
            continue;
        };
        if sample.data_type.trim().is_empty() {
            continue;
        }
        rows.entry((sample.data_type.clone(), sample.sender_id.clone()))
            .or_default()
            .push(sample);
    }
    if rows.is_empty() {
        return Err("The file has no timestamped sample series.".into());
    }
    for series in rows.values_mut() {
        // Stable order preserves the last stored row for equal timestamp and id.
        series.sort_by_key(|s| (s.timestamp_ms, s.id));
    }
    Ok(rows)
}

// The original file reader accepts an unnamed sender and absent numeric channels.
// Preserve an archived decoded observation in either case. An invalid explicit
// expiry must never become an observation with open-ended validity.
fn sample_row(row: &Value) -> Option<Sample> {
    if let Ok(sample) = Sample::deserialize(row) {
        return Some(sample);
    }
    let timestamp_ms = row["timestamp_ms"].as_i64()?;
    let expiry = &row["valid_until_ms"];
    let valid_until_ms = if expiry.is_null() {
        None
    } else {
        Some(expiry.as_i64()?)
    };
    let values = row["values"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite()))
        .collect();
    Some(Sample {
        id: row["id"].as_i64().unwrap_or_default(),
        timestamp_ms,
        sender_id: row["sender_id"].as_str().unwrap_or_default().to_owned(),
        data_type: row["data_type"].as_str()?.to_owned(),
        values,
        decoded: row.get("decoded").filter(|v| !v.is_null()).cloned(),
        valid_until_ms,
        diagnostic: row.get("diagnostic").filter(|v| !v.is_null()).cloned(),
        over_range: row["over_range"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_default(),
        over_range_low: row["over_range_low"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_default(),
    })
}

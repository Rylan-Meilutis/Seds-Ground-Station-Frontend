use super::*;
use crate::telemetry_dashboard::layout::DataTabSpec;

pub(super) fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|v| !v.trim().is_empty())
}

/// Read one exact recording entry from the verified, in-memory bundle table.
pub(super) fn saved_route(session: &Session, recording: &str, leaf: &str) -> Option<Value> {
    let id = local_station::station::percent_component(recording);
    let entry = session
        .routes
        .get(&format!("/api/recordings/{id}/replay/{leaf}"))?;
    serde_json::from_slice(entry.body.as_slice()).ok()
}

pub(super) fn context(
    session: &Session,
    doc: &Value,
    manifest: &Value,
    recording: &str,
) -> Result<ReplayContext, String> {
    let bundled = saved_route(session, recording, "context");
    let stored = bundled
        .as_ref()
        .filter(|c| c.is_object())
        .unwrap_or(&doc["replay_context"]);
    let mut context = if stored.is_object() {
        if text(&stored["recording"]).is_some_and(|id| id != recording) {
            return Err("The saved replay context names another recording.".into());
        }
        ReplayContext::deserialize(stored)
            .map_err(|_| "The file's replay context could not be read.")?
    } else {
        ReplayContext::default()
    };
    if context.diagram_catalog.is_none()
        && let Some(entry) = session.routes.get("/api/diagrams")
    {
        // The entry is the file's source, even when it supplies zero usable drawings.
        context.diagram_catalog = Some(
            serde_json::from_slice::<Value>(entry.body.as_slice())
                .map(|value| diagrams::Catalog::read(&value, "export"))
                .unwrap_or_default(),
        );
    }
    context.recording = recording.to_owned();
    context.read_only = true;
    context.replay = true;
    if context.recorded_mode.is_empty() {
        if let Some(mode) = text(&manifest["recorded_mode"]) {
            context.recorded_mode = mode.to_owned();
            context.mode_source = "manifest".into();
        } else if let Some(mode) = &session.file_mode {
            context.recorded_mode = mode.clone();
            context.mode_source = "file".into();
        } else {
            context.recorded_mode = "unknown".into();
            context.mode_source = "inferred".into();
        }
    }
    if session.predicted.is_some() {
        context.simulated = true;
        context.provenance = "predicted".into();
    } else if context.provenance.is_empty() {
        context.provenance = "unknown".into();
    }
    Ok(context)
}

pub(super) fn bounds(
    manifest: &Value,
    context: &ReplayContext,
    rows: &Rows,
) -> Result<(i64, i64), String> {
    let range = &manifest["time_range"];
    let declared = range["start_ms"]
        .as_i64()
        .zip(range["end_ms"].as_i64())
        .or_else(|| context.start_ms.zip(context.end_ms));
    let start = rows
        .values()
        .filter_map(|s| s.first())
        .map(|s| s.timestamp_ms)
        .min();
    let end = rows
        .values()
        .filter_map(|s| s.last())
        .map(|s| s.timestamp_ms)
        .max();
    declared
        .or_else(|| start.zip(end))
        .filter(|(a, b)| a <= b)
        .ok_or_else(|| "The file has no usable recorded time range.".into())
}

pub(super) fn labels(layout: &Value) -> BTreeMap<String, (String, Vec<String>)> {
    // An older file can carry the recorded data tab without a whole station layout.
    let mut labels = BTreeMap::new();
    for tab in layout["data_tab"]["tabs"].as_array().into_iter().flatten() {
        let Ok(tab) = DataTabSpec::deserialize(tab) else {
            continue;
        };
        labels.insert(tab.id, (tab.label, tab.channels));
        for sub in tab.subtabs.into_iter().flatten() {
            if let (Some(ty), Some(channels)) = (sub.data_type, sub.channels) {
                labels.entry(ty).or_insert((sub.label, channels));
            }
        }
    }
    labels
}

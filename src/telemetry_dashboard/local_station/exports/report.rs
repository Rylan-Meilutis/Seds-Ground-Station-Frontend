//! The report studio's `preview`, `csv`, `daq_csv` and `daq_tsv` formats,
//! ported from the station's worker (GroundStation26
//! `backend/src/recording_report.py`) for one recording read from a replay
//! bundle. CSV and DAQ files are byte-identical to the station's; the
//! preview is the same JSON. Function names follow the Python ones.
use super::py::{Py, repr_float};
use super::{HistoryRow, Row};
use std::collections::{HashMap, HashSet};

mod values;
pub(crate) use values::*;
mod regression;
use regression::*;
mod csv;
pub(crate) use csv::*;

/// An SD-resolved recording's row provenance by row id (`read_rows`'s
/// `provenance`); `None` for other recordings.
type Provenance = Option<HashMap<i64, Py>>;

fn origin<'a>(provenance: &'a Provenance, row_id: i64) -> Option<&'a Py> {
    provenance.as_ref()?.get(&row_id)
}

fn is_sd(origin: &Py) -> bool {
    origin.get("origin").and_then(Py::as_str) == Some("sd")
}

/// `derived_sd`: an SD value computed from several records (boxcar, paired
/// supply), so not one physical SD record to copy verbatim.
fn derived_sd(origin: &Py) -> bool {
    origin
        .get("mapping")
        .filter(|m| m.is_dict())
        .and_then(|m| m.get("derived"))
        .and_then(Py::as_str)
        .is_some_and(|d| d == "boxcar" || d == "pair")
}

/// The dict without `fields` (the provenance the exports write).
fn without_fields(origin: &Py) -> Py {
    match origin {
        Py::Dict(items) => Py::Dict(
            items
                .iter()
                .filter(|(k, _)| k != "fields")
                .cloned()
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `x not in (None, "")`.
fn present(value: Option<&Py>) -> bool {
    !matches!(value, None | Some(Py::None)) && value.and_then(Py::as_str) != Some("")
}

const MAX_ROWS: usize = 200_000;
const MAX_SERIES: usize = 128;
const EQUATION: &str = "y = f(raw) - f(zero_raw) if tare exists, else f(raw); linear: f(x)=m*x+b; polyN: descending a..e coefficients evaluated at (x-x0)";
const VALVE_CHANNELS: [&str; 7] = [
    "Pilot valve",
    "Normally-open valve",
    "Dump valve",
    "Igniter",
    "Nitrogen valve",
    "Nitrous valve",
    "Plumbing",
];
const DAQ_COLUMNS: [&str; 13] = [
    "timestamp_ms",
    "monotonic_ms",
    "sensor",
    "value",
    "raw_adc_code",
    "raw_value",
    "calibrated_value",
    "time_source",
    "adc_temperature_c",
    "adc_temperature_code",
    "uptime_ticks",
    "uptime_frequency_hz",
    "record_sequence",
];

/// One report of the recording's `rows` (in recording order). `request` is
/// the report studio's selection; `format` one of preview/csv/daq_csv/daq_tsv.
pub(crate) fn run(
    recording: &str,
    rows: &[Row],
    history_rows: &[HistoryRow],
    context: &Context,
    request: &serde_json::Value,
    format: &str,
) -> Result<Vec<u8>, Failure> {
    let (start, end) = (
        request.get("start_ms").and_then(serde_json::Value::as_f64),
        request.get("end_ms").and_then(serde_json::Value::as_f64),
    );
    if let (Some(start), Some(end)) = (start, end)
        && end <= start
    {
        return fail("End time must be after start time.");
    }
    let history = history(recording, history_rows)?;
    let mut rows: Vec<&Row> = rows
        .iter()
        .filter(|r| {
            start.is_none_or(|s| r.received as f64 >= s)
                && end.is_none_or(|e| (r.received as f64) < e)
        })
        .collect();
    if rows.len() > MAX_ROWS {
        return fail(
            "Selection exceeds 200,000 recorded rows. Choose a recording or narrower time window; no rows were silently dropped.",
        );
    }
    if rows.is_empty() {
        return fail("No recorded samples in this selection.");
    }
    rows.sort_by_key(|r| (r.received, r.id));
    // An SD-resolved recording: every row names its source (read_rows).
    let provenance: Provenance = if rows.iter().any(|r| r.provenance.is_some()) {
        let mut map = HashMap::with_capacity(rows.len());
        for row in &rows {
            let info =
                Py::parse(row.provenance.as_deref().unwrap_or("null")).map_err(|e| (422, e))?;
            if !info.is_dict()
                || !matches!(
                    info.get("origin").and_then(Py::as_str),
                    Some("sd" | "network")
                )
            {
                return fail(
                    "Resolved recording has invalid source provenance; no export was produced.",
                );
            }
            map.insert(row.id, info);
        }
        Some(map)
    } else {
        None
    };
    let mut versions: HashMap<(i64, String), Py> = HashMap::new();
    for row in &rows {
        if row.kind.starts_with("REC_")
            && let Ok(decoded) = Py::parse(if row.payload.is_empty() {
                "null"
            } else {
                &row.payload
            })
            && decoded.is_dict()
        {
            let context = decoded.get("context").unwrap_or(&decoded);
            if context.is_dict() {
                versions.insert(
                    (row.id, recording.to_owned()),
                    context.get("version").cloned().unwrap_or(Py::None),
                );
            }
        }
    }
    // channels(rows)
    let mut streams: Vec<Stream> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut count = 0usize;
    for row in &rows {
        let values = Py::parse(if row.values.is_empty() {
            "[]"
        } else {
            &row.values
        })
        .map_err(|e| (422, e))?;
        let Py::List(values) = values else {
            return fail("A recorded row's values are not a list.");
        };
        for (index, value) in values.into_iter().enumerate() {
            count += 1;
            if count > MAX_ROWS {
                return fail(
                    "Selection exceeds 200,000 channel samples. Choose a narrower time window; no data was silently dropped.",
                );
            }
            let value = match value {
                Py::Bool(_) | Py::Int(_) => Some(value),
                Py::Float(f) if f.is_finite() => Some(value),
                _ => None,
            };
            let key = key_of(&row.sender, &row.kind, index);
            let at = *positions.entry(key.clone()).or_insert_with(|| {
                streams.push(Stream {
                    key,
                    sender: row.sender.clone(),
                    kind: row.kind.clone(),
                    index,
                    samples: Vec::new(),
                });
                streams.len() - 1
            });
            streams[at].samples.push(Sample {
                t: row.received,
                value,
                source: row.source,
                recording,
                row_id: row.id,
            });
            if streams.len() > MAX_SERIES {
                return fail("Too many channels for one report. Select a smaller recording.");
            }
        }
    }
    // selected_streams(request, streams)
    let chosen: Vec<&Stream> = match request.get("channels") {
        None | Some(serde_json::Value::Null) => streams.iter().collect(),
        Some(serde_json::Value::Array(keys)) if !keys.is_empty() => {
            let mut chosen: Vec<&Stream> = Vec::new();
            for key in keys {
                let Some(&at) = key.as_str().and_then(|k| positions.get(k)) else {
                    return fail(
                        "A selected channel has no data in this interval. Refresh the preview or change the selection.",
                    );
                };
                if !chosen.iter().any(|s| s.key == streams[at].key) {
                    chosen.push(&streams[at]);
                }
            }
            chosen
        }
        Some(_) => return fail("Select at least one channel, or choose all data."),
    };
    let has_history = !history.is_empty();
    let mut metadata = Vec::new();
    for stream in &chosen {
        let mut info = regression(stream, &streams, &history, has_history)?;
        if let Some(diagnostic) = recorded_diagnostic_info(stream, context, &versions) {
            info.update(diagnostic);
        }
        if stream.kind == "VALVE_STATE" {
            let mapping = context
                .valve_mappings
                .as_list()
                .unwrap_or(&[])
                .iter()
                .find(|m| {
                    m.is_dict()
                        && m.get("index")
                            .is_some_and(|i| i.py_eq(&Py::Int(stream.index as i64)))
                })
                .cloned()
                .unwrap_or(Py::Dict(Vec::new()));
            info.set(
                "channel_label",
                mapping
                    .get("label")
                    .filter(|l| l.truthy())
                    .cloned()
                    .unwrap_or_else(|| Py::str(channel_label(stream))),
            );
            let labels = ["true_label", "false_label", "unknown_label"]
                .into_iter()
                .filter_map(|name| {
                    mapping
                        .get(name)
                        .filter(|v| v.as_str().is_some())
                        .map(|v| (name, v.clone()))
                })
                .collect();
            info.set("boolean_labels", Py::dict(labels));
        }
        metadata.push(info);
    }
    match format {
        "preview" => {
            let channels = chosen
                .iter()
                .zip(&metadata)
                .map(|(stream, meta)| {
                    let mut channel = Py::dict(vec![
                        ("key", Py::str(&stream.key)),
                        (
                            "label",
                            meta.get("channel_label")
                                .cloned()
                                .unwrap_or_else(|| Py::str(channel_label(stream))),
                        ),
                        ("count", Py::Int(stream.samples.len() as i64)),
                        ("points", preview_points(&stream.samples)),
                        ("regression", meta.clone()),
                        (
                            "finite_count",
                            Py::Int(
                                stream.samples.iter().filter(|s| s.value.is_some()).count() as i64
                            ),
                        ),
                    ]);
                    channel.update(channel_info(stream, context, &versions, &provenance));
                    channel
                })
                .collect();
            let preview = Py::dict(vec![
                ("start_ms", Py::Int(rows[0].received)),
                ("end_ms", Py::Int(rows[rows.len() - 1].received + 1)),
                ("recorded_rows", Py::Int(rows.len() as i64)),
                ("channels", Py::List(channels)),
            ]);
            Ok(preview.dumps(false, false).into_bytes())
        }
        "csv" => export_csv(&chosen, &metadata, &provenance),
        "daq_csv" | "daq_tsv" => {
            if !request
                .get("recording")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|r| !r.is_empty())
            {
                return fail("Select one recording before choosing DAQ SD layout.");
            }
            export_daq(
                &chosen,
                &metadata,
                context,
                &versions,
                if format == "daq_tsv" { '\t' } else { ',' },
                &provenance,
                &streams,
            )
        }
        "xlsx" | "pdf" => {
            let generated_ms = request
                .get("generated_ms")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if format == "xlsx" {
                Ok(super::xlsx::workbook(&chosen, &metadata, generated_ms))
            } else {
                super::pdf::document(&chosen, &metadata, generated_ms)
            }
        }
        _ => fail("Choose CSV, DAQ SD CSV/TSV, Excel or PDF."),
    }
}

/// Whether `request` selects every row and every channel of the recording in
/// the default order: the station's standard report, which a bundle made
/// with `?reports=1` carries ready-made.
pub(crate) fn selects_everything(rows: &[Row], request: &serde_json::Value) -> bool {
    let (start, end) = (
        request.get("start_ms").and_then(serde_json::Value::as_f64),
        request.get("end_ms").and_then(serde_json::Value::as_f64),
    );
    if rows.iter().any(|r| {
        start.is_some_and(|s| (r.received as f64) < s)
            || end.is_some_and(|e| r.received as f64 >= e)
    }) {
        return false;
    }
    let keys = match request.get("channels") {
        None | Some(serde_json::Value::Null) => return true,
        Some(serde_json::Value::Array(keys)) => keys,
        Some(_) => return false,
    };
    let mut ordered: Vec<&Row> = rows.iter().collect();
    ordered.sort_by_key(|r| (r.received, r.id));
    let mut all: Vec<String> = Vec::new();
    for row in ordered {
        let Ok(Py::List(values)) = Py::parse(if row.values.is_empty() {
            "[]"
        } else {
            &row.values
        }) else {
            return false;
        };
        for index in 0..values.len() {
            let key = key_of(&row.sender, &row.kind, index);
            if !all.contains(&key) {
                all.push(key);
            }
        }
    }
    let mut chosen: Vec<&str> = Vec::new();
    for key in keys {
        let Some(key) = key.as_str() else {
            return false;
        };
        if !chosen.contains(&key) {
            chosen.push(key);
        }
    }
    chosen == all
}

/// The context from `config/report_context.json` (empty when absent).
pub(crate) fn context(document: Option<&serde_json::Value>) -> Context {
    let get = |key: &str, empty: Py| {
        document
            .and_then(|d| d.get(key))
            .map(Py::from_json)
            .unwrap_or(empty)
    };
    Context {
        valve_mappings: get("valve_mappings", Py::List(Vec::new())),
        channel_metadata: get("channel_metadata", Py::List(Vec::new())),
        diagnostic_streams: get("recording_diagnostic_streams", Py::Dict(Vec::new())),
    }
}

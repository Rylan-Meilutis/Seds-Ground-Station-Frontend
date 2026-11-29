//! Fill history, the regression and preview points.
use super::*;

/// Calibration history by (recording, sender, sensor): consecutive equal
/// snapshots collapse, as the worker reads them.
pub(super) type History = HashMap<(String, String, String), Vec<(i64, Py)>>;

pub(super) fn history(recording: &str, rows: &[HistoryRow]) -> Result<History, Failure> {
    let mut out: History = HashMap::new();
    for row in rows {
        let snapshot = Py::parse(&row.config_json).map_err(|e| (422, e))?;
        let entries = out
            .entry((
                recording.to_owned(),
                row.sender_id.clone(),
                row.sensor_id.clone(),
            ))
            .or_default();
        if entries
            .last()
            .is_none_or(|(_, last)| !last.py_eq(&snapshot))
        {
            entries.push((row.timestamp_ms, snapshot));
        }
    }
    Ok(out)
}

pub(super) fn missing_key(key: &str) -> Failure {
    (422, format!("'{key}'"))
}

pub(super) fn fill_source_kg1000(snapshot: &Py) -> bool {
    snapshot
        .get("fill_targets")
        .and_then(|t| t.get("fill_source"))
        .and_then(Py::as_str)
        == Some("kg1000_absolute")
}

pub(super) fn regression(
    stream: &Stream,
    streams: &[Stream],
    history: &History,
    has_history: bool,
) -> Result<Py, Failure> {
    let (sender, kind, index) = (&stream.sender, stream.kind.as_str(), stream.index);
    let sensor = match kind {
        "LOADCELL_FILL_PERCENT" => Some("KG50"),
        "PRESSURE_TRANSDUCER_CALIBRATED" => Some("IADC"),
        other => raw_type(other),
    };
    if let Some(sensor) = sensor
        && has_history
    {
        let mut epochs: Vec<(String, Py)> = Vec::new();
        let mut missing = 0i64;
        let mut indexes: HashMap<&str, Vec<(i64, Py)>> = HashMap::new();
        for sample in &stream.samples {
            let records = indexes.entry(sample.recording).or_insert_with(|| {
                let get = |s: &str| {
                    history
                        .get(&(sample.recording.to_owned(), sender.clone(), s.to_owned()))
                        .cloned()
                        .unwrap_or_default()
                };
                if kind == "LOADCELL_FILL_PERCENT" {
                    let mut merged: Vec<(i64, Py)> = ["KG50", "KG1000"]
                        .into_iter()
                        .flat_map(|source| {
                            get(source).into_iter().filter(move |e| {
                                source
                                    == if fill_source_kg1000(&e.1) {
                                        "KG1000"
                                    } else {
                                        "KG50"
                                    }
                            })
                        })
                        .collect();
                    merged.sort_by_key(|e| e.0);
                    merged
                } else {
                    get(sensor)
                }
            });
            let at = records.partition_point(|e| e.0 <= sample.t);
            let Some(i) = at.checked_sub(1) else {
                missing += 1;
                continue;
            };
            let (stamp, snapshot) = &records[i];
            let cfg = snapshot
                .get("calibration")
                .ok_or_else(|| missing_key("calibration"))?;
            let sample_sensor = if kind == "LOADCELL_FILL_PERCENT" {
                if fill_source_kg1000(snapshot) {
                    "KG1000"
                } else {
                    "KG50"
                }
            } else {
                sensor
            };
            let name = match sample_sensor {
                "KG1000" => "ch1",
                "KG50" => "kg50",
                _ => "iadc",
            };
            let channel = if name == "kg50" {
                cfg.get("extra_channels")
                    .and_then(|extra| extra.get("kg50"))
                    .cloned()
                    .unwrap_or_else(|| {
                        Py::dict(vec![(
                            "linear",
                            Py::dict(vec![("m", Py::Int(1)), ("b", Py::Int(0))]),
                        )])
                    })
            } else {
                Py::dict(vec![
                    (
                        "linear",
                        cfg.get(name).cloned().ok_or_else(|| missing_key(name))?,
                    ),
                    (
                        "fit",
                        cfg.get(&format!("{name}_fit")).cloned().unwrap_or(Py::None),
                    ),
                    (
                        "zero_raw",
                        cfg.get(&format!("{name}_zero_raw"))
                            .cloned()
                            .unwrap_or(Py::None),
                    ),
                    (
                        "points",
                        cfg.get(&format!("points_{name}"))
                            .cloned()
                            .unwrap_or(Py::List(Vec::new())),
                    ),
                ])
            };
            let signature = Py::List(vec![
                Py::str(sample.recording),
                Py::Int(*stamp),
                channel.clone(),
            ])
            .dumps(false, true);
            let position = match epochs.iter().position(|(s, _)| *s == signature) {
                Some(p) => p,
                None => {
                    epochs.push((
                        signature,
                        Py::dict(vec![
                            ("recording", Py::str(sample.recording)),
                            ("first_sample_ms", Py::Int(sample.t)),
                            ("last_sample_ms", Py::Int(sample.t)),
                            ("channel", channel),
                            ("equation", Py::str(EQUATION)),
                            ("samples", Py::Int(0)),
                        ]),
                    ));
                    epochs.len() - 1
                }
            };
            let entry = &mut epochs[position].1;
            entry.set("last_sample_ms", Py::Int(sample.t));
            let count = match entry.get("samples") {
                Some(Py::Int(n)) => *n,
                _ => 0,
            };
            entry.set("samples", Py::Int(count + 1));
            if kind == "LOADCELL_FILL_PERCENT" {
                entry.set(
                    "fill_targets",
                    snapshot.get("fill_targets").cloned().unwrap_or(Py::None),
                );
                entry.set(
                    "flight_state",
                    snapshot.get("flight_state").cloned().unwrap_or(Py::None),
                );
                entry.set("fill_source", Py::str(sample_sensor));
                let source = if sample_sensor == "KG1000" {
                    "abs(calibrated_kg)"
                } else {
                    "calibrated_kg"
                };
                entry.set(
                    "postprocess",
                    Py::str(format!("clamp(100 * {source} / active_target_kg, 0, 100)")),
                );
            }
        }
        if !epochs.is_empty() {
            return Ok(Py::dict(vec![
                (
                    "status",
                    Py::str(if missing == 0 {
                        "recorded_calibration"
                    } else {
                        "partially_recorded_calibration"
                    }),
                ),
                (
                    "epochs",
                    Py::List(epochs.into_iter().map(|(_, e)| e).collect()),
                ),
                ("samples_without_metadata", Py::Int(missing)),
            ]));
        }
    }
    let Some(raw) = raw_type(kind) else {
        if kind.contains("CALIBRAT") || kind == "LOADCELL_FILL_PERCENT" {
            return Ok(Py::dict(vec![
                ("status", Py::str("unavailable")),
                (
                    "reason",
                    Py::str("No historical regression recorded for this derived channel."),
                ),
            ]));
        }
        return Ok(Py::dict(vec![("status", Py::str("not_applicable"))]));
    };
    let raw_key = key_of(sender, raw, index);
    let mut lookup: HashMap<(i64, Option<i64>, &str), Option<&Py>> = HashMap::new();
    if let Some(raw_stream) = streams.iter().find(|s| s.key == raw_key) {
        for s in &raw_stream.samples {
            lookup.insert((s.t, s.source, s.recording), s.value.as_ref());
        }
    }
    let pairs: Vec<(Number, Number)> = stream
        .samples
        .iter()
        .filter_map(|s| {
            let y = s.value.as_ref()?;
            let x = (*lookup.get(&(s.t, s.source, s.recording))?)?;
            Some((Number::of(x), Number::of(y)))
        })
        .collect();
    let unavailable = |reason: &str| {
        Ok(Py::dict(vec![
            ("status", Py::str("unavailable")),
            ("reason", Py::str(reason)),
        ]))
    };
    if pairs.len() < 3 {
        return unavailable(
            "Insufficient matched raw/calibrated samples; current calibration is not substituted.",
        );
    }
    let xs: Vec<Number> = pairs.iter().map(|p| p.0).collect();
    let ys: Vec<Number> = pairs.iter().map(|p| p.1).collect();
    let (mx, my) = (mean(&xs), mean(&ys));
    let xx = to_f64(&py_sum(xs.iter().map(|x| {
        let d = x.f() - mx;
        Num::Float(d * d)
    })));
    if xx < 1e-24 {
        return unavailable("Raw samples have insufficient variation.");
    }
    let slope = to_f64(&py_sum(
        pairs
            .iter()
            .map(|(x, y)| Num::Float((x.f() - mx) * (y.f() - my))),
    )) / xx;
    let intercept = my - slope * mx;
    let residual = pairs
        .iter()
        .map(|(x, y)| (y.f() - (slope * x.f() + intercept)).abs())
        .fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a });
    let largest = ys
        .iter()
        .map(|y| y.f().abs())
        .fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a });
    let tolerance = if largest * 2e-6 > 1e-5 {
        largest * 2e-6
    } else {
        1e-5
    };
    if residual > tolerance {
        return unavailable(
            "Samples do not support one linear regression (possibly calibration changes or a nonlinear fit). Select a narrower interval.",
        );
    }
    Ok(Py::dict(vec![
        ("status", Py::str("inferred_from_recorded_pairs")),
        ("equation", Py::str("y = slope * x + intercept")),
        ("raw_type", Py::str(raw)),
        ("slope", Py::Float(slope)),
        ("intercept", Py::Float(intercept)),
        ("pair_count", Py::Int(pairs.len() as i64)),
        ("max_residual", Py::Float(residual)),
        (
            "note",
            Py::str("Reconstructed mapping, not a saved original calibration."),
        ),
    ]))
}

pub(super) fn cmp_num(a: &Py, b: &Py) -> std::cmp::Ordering {
    a.number()
        .unwrap_or(f64::NAN)
        .partial_cmp(&b.number().unwrap_or(f64::NAN))
        .unwrap_or(std::cmp::Ordering::Equal)
}

pub(super) fn preview_points(samples: &[Sample]) -> Py {
    let width = ((samples.len() as f64 / (600.0 / 5.0)).ceil() as usize).max(1);
    let mut points = Vec::new();
    for group in samples.chunks(width) {
        let mut indexes = vec![0, group.len() - 1];
        if let Some(missing) = group.iter().position(|s| s.value.is_none()) {
            indexes.push(missing);
        }
        let valid: Vec<(usize, &Py)> = group
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.value.as_ref().map(|v| (i, v)))
            .collect();
        if let Some(first) = valid.first() {
            let mut low = *first;
            let mut high = *first;
            for &(i, v) in &valid[1..] {
                if cmp_num(v, low.1).is_lt() {
                    low = (i, v);
                }
                if cmp_num(v, high.1).is_gt() {
                    high = (i, v);
                }
            }
            indexes.push(low.0);
            indexes.push(high.0);
        }
        indexes.sort_unstable();
        indexes.dedup();
        for i in indexes {
            points.push(Py::List(vec![
                Py::Int(group[i].t),
                group[i].value.clone().unwrap_or(Py::None),
            ]));
        }
    }
    Py::List(points)
}

pub(super) fn data_kind(kind: &str) -> &'static str {
    if raw_type(kind).is_some() || kind == "LOADCELL_FILL_PERCENT" {
        "recorded_derived"
    } else if matches!(
        kind,
        "KG1000" | "KG50" | "OX_TANK_PRESSURE" | "IADC" | "COMBUSTION_CHAMBER_VOLTAGE"
    ) {
        "recorded_raw_input"
    } else if kind == "VALVE_STATE" {
        "recorded_state"
    } else {
        "recorded_unclassified"
    }
}

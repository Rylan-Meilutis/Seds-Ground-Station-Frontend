//! Channel info and the CSV and DAQ exports.
use super::*;

/// The station context the request carries (`config/report_context.json`).
pub(crate) struct Context {
    pub valve_mappings: Py,
    pub channel_metadata: Py,
    pub diagnostic_streams: Py,
}

pub(super) fn recorded_diagnostic_info(
    stream: &Stream,
    context: &Context,
    versions: &HashMap<(i64, String), Py>,
) -> Option<Py> {
    if !stream.kind.starts_with("REC_") || stream.samples.is_empty() {
        return None;
    }
    let one = Py::Int(1);
    if !stream.samples.iter().all(|s| {
        versions
            .get(&(s.row_id, s.recording.to_owned()))
            .is_some_and(|v| v.py_eq(&one))
    }) {
        return None;
    }
    let schema = &context.diagnostic_streams;
    if !schema.get("version").is_some_and(|v| v.py_eq(&one)) {
        return None;
    }
    let found = schema
        .get("streams")?
        .as_list()?
        .iter()
        .find(|s| s.get("data_type").and_then(Py::as_str) == Some(stream.kind.as_str()))?;
    let channels = found.get("channels").and_then(Py::as_list).unwrap_or(&[]);
    let label = channels.get(stream.index)?.clone();
    let units = found.get("units").and_then(Py::as_list).unwrap_or(&[]);
    let unit = units
        .get(stream.index)
        .cloned()
        .unwrap_or_else(|| found.get("unit").cloned().unwrap_or(Py::None));
    Some(Py::dict(vec![
        ("channel_label", label),
        ("unit", unit),
        ("unit_source", Py::str("recorded_diagnostic_schema_v1")),
        (
            "precision",
            Py::str("counter CSV integers exact; graph projections approximate"),
        ),
    ]))
}

pub(super) fn channel_info(
    stream: &Stream,
    context: &Context,
    versions: &HashMap<(i64, String), Py>,
    provenance: &Provenance,
) -> Py {
    let mut units: Vec<&Py> = Vec::new();
    for entry in context.channel_metadata.as_list().unwrap_or(&[]) {
        let matches = entry.get("data_type").and_then(Py::as_str) == Some(stream.kind.as_str())
            && entry
                .get("index")
                .is_some_and(|i| i.py_eq(&Py::Int(stream.index as i64)))
            && entry.get("sender_id").is_none_or(|s| {
                matches!(s, Py::None) || s.as_str() == Some(stream.sender.as_str())
            });
        if matches
            && let Some(unit) = entry.get("unit").filter(|u| u.truthy())
            && !units.iter().any(|u| u.py_eq(unit))
        {
            units.push(unit);
        }
    }
    // Units an SD import's manifest names for these samples win over the layout's.
    let mut recorded: Vec<Py> = Vec::new();
    for sample in &stream.samples {
        if let Some(origin) = origin(provenance, sample.row_id).filter(|o| is_sd(o))
            && let Some(unit) = origin
                .get("mapping")
                .filter(|m| m.is_dict())
                .and_then(|m| m.get("units"))
                .filter(|u| u.as_str().is_some())
            && !recorded.iter().any(|u| u.py_eq(unit))
        {
            recorded.push(unit.clone());
        }
    }
    let from_sd = !recorded.is_empty();
    let units: Vec<&Py> = if from_sd {
        recorded.iter().collect()
    } else {
        units
    };
    let single = units.len() == 1;
    let mut info = Py::dict(vec![
        ("sender", Py::str(&stream.sender)),
        ("data_type", Py::str(&stream.kind)),
        ("index", Py::Int(stream.index as i64)),
        ("unit", if single { units[0].clone() } else { Py::None }),
        (
            "unit_source",
            Py::str(if !single {
                "unknown"
            } else if from_sd {
                "recorded_sd_manifest"
            } else {
                "export_station_layout"
            }),
        ),
        ("value_kind", Py::str(data_kind(&stream.kind))),
    ]);
    if let Some(diagnostic) = recorded_diagnostic_info(stream, context, versions) {
        info.update(diagnostic);
    }
    info
}

pub(super) fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

pub(super) fn safe(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

pub(super) fn cell(value: Option<&Py>) -> String {
    value.map(Py::py_str).unwrap_or_default()
}

pub(super) fn export_csv(
    streams: &[&Stream],
    metadata: &[Py],
    provenance: &Provenance,
) -> Result<Vec<u8>, Failure> {
    let size: usize = streams
        .iter()
        .zip(metadata)
        .map(|(s, m)| m.dumps(false, false).chars().count() * s.samples.len())
        .sum();
    if size > 48_000_000 {
        return fail(
            "Regression metadata makes this CSV too large. Narrow the selection or use Excel, which stores regressions separately.",
        );
    }
    let mut out = String::from(
        "recording,row_id,received_timestamp_ms,source_timestamp_ms,sender,data_type,channel,value,regression_json,channel_label,state_label\r\n",
    );
    for (stream, meta) in streams.iter().zip(metadata) {
        let json = meta.dumps(true, false);
        let label = meta
            .get("channel_label")
            .map(Py::py_str)
            .unwrap_or_else(|| channel_label(stream));
        for s in &stream.samples {
            // A resolved row: the time it was received (none for SD rows) and its provenance.
            let origin = origin(provenance, s.row_id);
            let received = match origin.map(|o| o.get("received_timestamp_ms")) {
                None => s.t.to_string(),
                Some(None | Some(Py::None)) => String::new(),
                Some(Some(value)) => csv_cell(&value.py_str()),
            };
            let with_origin;
            let json = match origin {
                Some(origin) => {
                    let mut meta = meta.clone();
                    meta.set("sample_provenance", without_fields(origin));
                    with_origin = meta.dumps(true, false);
                    &with_origin
                }
                None => &json,
            };
            let cells = [
                csv_cell(s.recording),
                s.row_id.to_string(),
                received,
                s.source.map(|v| v.to_string()).unwrap_or_default(),
                csv_cell(&safe(&stream.sender)),
                csv_cell(&safe(&stream.kind)),
                stream.index.to_string(),
                cell(s.value.as_ref()),
                csv_cell(json),
                csv_cell(&safe(&label)),
                csv_cell(&safe(&state_label(
                    stream,
                    s.value.as_ref(),
                    meta.get("boolean_labels"),
                ))),
            ];
            out.push_str(&cells.join(","));
            out.push_str("\r\n");
        }
    }
    Ok(out.into_bytes())
}

/// The DAQ firmware's nine-significant-digit binary32 text, without
/// quantizing a value that is not exactly binary32.
pub(super) fn daq_float(value: &Py) -> String {
    let x = match value {
        Py::Float(x) => *x,
        other => return other.py_str(),
    };
    let single = x as f32;
    if single.is_infinite() || f64::from(single) != x {
        return repr_float(x);
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    if x == 0.0 {
        return format!("{sign}0");
    }
    let (mut normalized, mut exponent) = (x.abs(), 0i32);
    while normalized >= 10.0 {
        normalized /= 10.0;
        exponent += 1;
    }
    while normalized < 1.0 {
        normalized *= 10.0;
        exponent -= 1;
    }
    let mut digits = (normalized * 100_000_000.0 + 0.5) as i64;
    if digits == 1_000_000_000 {
        digits = 100_000_000;
        exponent += 1;
    }
    format!(
        "{sign}{}.{:08}e{}{:02}",
        digits / 100_000_000,
        digits % 100_000_000,
        if exponent < 0 { '-' } else { '+' },
        exponent.abs()
    )
}

pub(super) fn daq_cell(text: &str, delimiter: char, force: bool) -> String {
    if force || text.contains([delimiter, '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// `daq_record`: one SD record's thirteen cells, quoted as the firmware writes them.
pub(super) fn daq_record(fields: &Py, delimiter: char) -> String {
    let raw_adc = present(fields.get("raw_adc_code"));
    let cells: Vec<String> = DAQ_COLUMNS
        .iter()
        .map(|name| {
            let value = fields.get(name);
            let text = match value {
                None | Some(Py::None) => String::new(),
                Some(v) => v.py_str(),
            };
            let force = (*name == "value" && !raw_adc)
                || (matches!(*name, "raw_value" | "calibrated_value")
                    && !raw_adc
                    && present(value));
            daq_cell(&text, delimiter, force)
        })
        .collect();
    let mut out = cells.join(&delimiter.to_string());
    out.push_str("\r\n");
    out
}

/// `export_daq_sd_rows` for one resolved SD sample, without the header line.
pub(super) fn daq_sd_row(origin: &Py, delimiter: char) -> Result<String, Failure> {
    let fields = origin.get("fields");
    let complete = match fields {
        Some(Py::Dict(items)) => {
            let keys: HashSet<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
            keys == DAQ_COLUMNS.iter().copied().collect::<HashSet<&str>>()
        }
        _ => false,
    };
    if !complete {
        return fail("Imported SD sample does not contain the actual thirteen-column schema.");
    }
    Ok(format!(
        "# sd_sample={}\r\n{}",
        without_fields(origin).dumps(true, false),
        daq_record(fields.unwrap_or(&Py::None), delimiter)
    ))
}

pub(super) fn export_daq(
    streams: &[&Stream],
    metadata: &[Py],
    context: &Context,
    versions: &HashMap<(i64, String), Py>,
    delimiter: char,
    provenance: &Provenance,
    all: &[Stream],
) -> Result<Vec<u8>, Failure> {
    let d = delimiter.to_string();
    let mut out = DAQ_COLUMNS.join(&d);
    out.push_str("\r\n");
    let export = Py::dict(vec![
        ("layout", Py::str("seds-sd-csv-13-v1")),
        ("origin", Py::str("groundstation_recording")),
        (
            "clock_policy",
            Py::str("source UTC only when calendar-valid; otherwise unknown"),
        ),
        (
            "unavailable_fields",
            Py::List(
                [
                    "monotonic_ms",
                    "raw_adc_code",
                    "raw_value",
                    "calibrated_value",
                    "adc_temperature_c",
                    "adc_temperature_code",
                    "uptime_ticks",
                    "uptime_frequency_hz",
                    "record_sequence",
                ]
                .into_iter()
                .map(Py::str)
                .collect(),
            ),
        ),
        (
            "precision",
            Py::str("firmware nine-digit binary32; higher recorded precision retained"),
        ),
        (
            "missing_values",
            Py::str("omitted; counts retained in channel metadata"),
        ),
    ]);
    out.push_str(&format!("# export={}\r\n", export.dumps(true, false)));
    let mut selected: Vec<(i64, &str, i64, &str, usize, &Py, Option<i64>)> = Vec::new();
    for (n, (stream, meta)) in streams.iter().zip(metadata).enumerate() {
        let mut info = channel_info(stream, context, versions, provenance);
        info.set("key", Py::str(&stream.key));
        info.set("samples", Py::Int(stream.samples.len() as i64));
        info.set(
            "missing_samples",
            Py::Int(stream.samples.iter().filter(|s| s.value.is_none()).count() as i64),
        );
        info.set("regression", meta.clone());
        out.push_str(&format!("# channel={}\r\n", info.dumps(true, false)));
        for s in &stream.samples {
            if let Some(value) = &s.value {
                selected.push((
                    s.t,
                    s.recording,
                    s.row_id,
                    stream.key.as_str(),
                    n,
                    value,
                    s.source,
                ));
            }
        }
    }
    selected.sort_by(|a, b| (a.0, a.1, a.2, a.3).cmp(&(b.0, b.1, b.2, b.3)));
    // A physical SD record is written whole: every channel mapped from it must be selected.
    let mut physical: HashMap<String, HashSet<&str>> = HashMap::new();
    if provenance.as_ref().is_some_and(|p| !p.is_empty()) {
        for candidate in all {
            for s in &candidate.samples {
                if let Some(origin) =
                    origin(provenance, s.row_id).filter(|o| is_sd(o) && !derived_sd(o))
                {
                    let identity = origin
                        .get("sd_sample_id")
                        .unwrap_or(&Py::None)
                        .dumps(true, false);
                    physical
                        .entry(identity)
                        .or_default()
                        .insert(candidate.key.as_str());
                }
            }
        }
    }
    let chosen: HashSet<&str> = streams.iter().map(|s| s.key.as_str()).collect();
    let mut seen_sd: HashSet<String> = HashSet::new();
    const UTC: std::ops::Range<i64> = 315_532_800_000..4_354_819_200_000;
    for (received, recording, row_id, key, n, value, source) in selected {
        let stream = streams[n];
        if let Some(origin) = origin(provenance, row_id).filter(|o| is_sd(o) && !derived_sd(o)) {
            let sample_id = origin
                .get("sd_sample_id")
                .filter(|id| !matches!(id, Py::None));
            let (Some(sample_id), true) =
                (sample_id, origin.get("fields").is_some_and(Py::is_dict))
            else {
                return fail(
                    "Resolved SD recording lacks its original thirteen fields; no substitute was produced.",
                );
            };
            let identity = sample_id.dumps(true, false);
            if !physical
                .get(&identity)
                .is_none_or(|required| required.is_subset(&chosen))
            {
                return fail(
                    "DAQ SD layout preserves whole physical SD records. Select all channels mapped from the chosen SD record, or use selected-channel CSV.",
                );
            }
            if seen_sd.insert(identity) {
                out.push_str(&daq_sd_row(origin, delimiter)?);
            }
            continue;
        }
        let utc = source.filter(|s| UTC.contains(s));
        let sensor = daq_sd_sensor(&stream.sender, &stream.kind, stream.index)
            .map_or_else(|| key.to_owned(), str::to_owned);
        let provenance = Py::dict(vec![
            ("recording", Py::str(recording)),
            ("row_id", Py::Int(row_id)),
            ("channel", Py::str(key)),
            ("received_timestamp_ms", Py::Int(received)),
            ("source_timestamp_ms", source.map_or(Py::None, Py::Int)),
            (
                "source_age_ms",
                utc.filter(|_| UTC.contains(&received))
                    .map_or(Py::None, |s| Py::Int(received - s)),
            ),
            (
                "state_label",
                Py::str(state_label(
                    stream,
                    Some(value),
                    metadata[n].get("boolean_labels"),
                )),
            ),
        ]);
        out.push_str(&format!(
            "# recorded_sample={}\r\n",
            provenance.dumps(true, false)
        ));
        let fields: [(&str, String); 4] = [
            (
                "timestamp_ms",
                utc.map(|u| u.to_string()).unwrap_or_default(),
            ),
            ("sensor", sensor),
            ("value", daq_float(value)),
            (
                "time_source",
                if utc.is_some() { "network" } else { "unknown" }.to_owned(),
            ),
        ];
        let record: Vec<String> = DAQ_COLUMNS
            .iter()
            .map(|name| {
                let text = fields
                    .iter()
                    .find(|(f, _)| f == name)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                daq_cell(text, delimiter, *name == "value")
            })
            .collect();
        out.push_str(&record.join(&d));
        out.push_str("\r\n");
    }
    Ok(out.into_bytes())
}

//! Pure model for the DAQ signal generator / ADC validation panel.
//! Wire shapes follow the GS HTTP API (`/api/daq/dac*`). Volts are connector
//! volts at P10 unless a field says otherwise.
use serde::Deserialize;
use serde_json::{Value, json};

mod status;
pub(in crate::telemetry_dashboard::boards) use status::*;
mod drafts;
pub(in crate::telemetry_dashboard::boards) use drafts::*;

pub(super) fn status_age_text(status: &DacStatus) -> String {
    match status.status_age_ms {
        None => "No DAQ DAC status received".into(),
        Some(age) => {
            let age = if age < 10_000 {
                format!("{:.1} s", age as f64 / 1000.0)
            } else {
                format!("{} s", age / 1000)
            };
            if status.status_fresh {
                format!("DAQ status {age} old")
            } else {
                format!("DAQ status STALE ({age} old)")
            }
        }
    }
}

pub(super) fn daq_state_text(state: Option<u8>) -> String {
    match state {
        None => "no status".into(),
        Some(0) => "Startup (0)".into(),
        Some(1) => "Idle (1)".into(),
        Some(0xFF) => "unknown".into(),
        Some(other) => format!("state {other}"),
    }
}

pub(super) fn clamped_text(clamped: &[String]) -> Option<String> {
    (!clamped.is_empty()).then(|| format!("Clamped: {}", clamped.join(", ")))
}

pub(super) fn result_text(value: &str) -> &str {
    match value {
        "" | "ok" => "ok",
        "refused_state" => "refused (flight state)",
        "refused_unknown_state" => "refused (state unknown)",
        "bad_request" => "bad request",
        "hardware_error" => "hardware error",
        "not_ready" => "not ready",
        "table_mismatch" => "refused (table mismatch)",
        "out_of_range" => "refused (outside the output limit)",
        "refused_network" => "refused (ST-Link bench request while the network is up)",
        other => other,
    }
}

pub(super) fn disable_reason_text(value: &str) -> &str {
    match value {
        "" | "none" => "none",
        "commanded" => "commanded off",
        "flight_state" => "flight state left Startup/Idle",
        "abort" => "abort",
        "lease_expired" => "lease expired (GS link loss)",
        "hardware_error" => "hardware error",
        "network" => "bench output stopped: network came up",
        other => other,
    }
}

pub(super) fn fmt_opt(value: Option<f64>, precision: usize) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{v:.precision$}"),
        _ => "—".into(),
    }
}

/// The operator-readable reason from a failed request. The request helpers
/// format failures as "HTTP 409: {body}" or "Export request failed (409): {body}";
/// bodies are `{"error": "..."}` and may be cut short.
pub(super) fn operator_error(raw: &str) -> String {
    let Some(start) = raw.find('{') else {
        return raw.to_string();
    };
    let body = &raw[start..];
    if let Ok(value) = serde_json::from_str::<Value>(body)
        && let Some(error) = value.get("error").and_then(Value::as_str)
    {
        return error.to_string();
    }
    // Truncated JSON: take the string after "error":" up to its closing quote.
    if let Some(at) = body.find("\"error\"") {
        let rest = body[at + 7..]
            .trim_start()
            .trim_start_matches(':')
            .trim_start();
        if let Some(rest) = rest.strip_prefix('"') {
            let mut out = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(next) = chars.next() {
                            out.push(next);
                        }
                    }
                    '"' => return out,
                    c => out.push(c),
                }
            }
            return format!("{out}…");
        }
    }
    raw.to_string()
}

/// A 2xx reply with no body still means the station accepted the request.
pub(super) fn accepted_reply(result: Result<Value, String>) -> Result<Value, String> {
    match result {
        Err(error)
            if !error.starts_with("HTTP ")
                && error.starts_with("EOF while parsing a value at line 1 column 0") =>
        {
            Ok(Value::Null)
        }
        other => other.map_err(|error| operator_error(&error)),
    }
}

/// SVG paths for the expected-vs-measured plot.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlotGeometry {
    pub measured: String,
    pub expected: String,
    pub y_min: f64,
    pub y_max: f64,
    pub span_s: f64,
}

pub(super) fn plot_geometry(
    series: &ValidationSeries,
    width: f64,
    height: f64,
    pad: f64,
) -> Option<PlotGeometry> {
    let n = series.t_ms.len();
    if n < 2 {
        return None;
    }
    let value = |values: &[Option<f64>], i: usize| {
        values.get(i).copied().flatten().filter(|v| v.is_finite())
    };
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for i in 0..n {
        for v in [value(&series.measured, i), value(&series.expected, i)]
            .into_iter()
            .flatten()
        {
            y_min = y_min.min(v);
            y_max = y_max.max(v);
        }
    }
    if !y_min.is_finite() {
        return None;
    }
    if (y_max - y_min).abs() < 1e-9 {
        let pad_v = y_min.abs().max(1.0) * 0.05;
        y_min -= pad_v;
        y_max += pad_v;
    }
    let t0 = series.t_ms[0];
    let t1 = series.t_ms[n - 1];
    let span = (t1 - t0).max(1.0);
    let x = |i: usize| pad + (series.t_ms[i] - t0) / span * (width - 2.0 * pad);
    let y = |v: f64| height - pad - (v - y_min) / (y_max - y_min) * (height - 2.0 * pad);
    let path = |values: &[Option<f64>]| {
        let mut d = String::new();
        let mut pen_down = false;
        for i in 0..n {
            match value(values, i) {
                Some(v) => {
                    d.push_str(&format!(
                        "{}{:.1},{:.1} ",
                        if pen_down { "L" } else { "M" },
                        x(i),
                        y(v)
                    ));
                    pen_down = true;
                }
                None => pen_down = false,
            }
        }
        d.trim_end().to_string()
    };
    Some(PlotGeometry {
        measured: path(&series.measured),
        expected: path(&series.expected),
        y_min,
        y_max,
        span_s: span / 1000.0,
    })
}

#[cfg(test)]
mod tests;

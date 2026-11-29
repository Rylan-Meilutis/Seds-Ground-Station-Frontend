//! Samples, streams, numbers and channel/state labels.
use super::*;

/// A calibrated type and the raw type it is computed from.
pub(super) fn raw_type(kind: &str) -> Option<&'static str> {
    match kind {
        "LOADCELL_WEIGHT_KG" => Some("KG1000"),
        "LOADCELL_50_WEIGHT_KG" => Some("KG50"),
        "PRESSURE_TRANSDUCER_CALIBRATED" => Some("OX_TANK_PRESSURE"),
        _ => None,
    }
}

pub(super) fn daq_sd_sensor(sender: &str, kind: &str, index: usize) -> Option<&'static str> {
    match (sender, kind, index) {
        ("DAQ", "KG1000", 0) => Some("kg1000_v"),
        ("DAQ", "KG50", 0) => Some("kg50_v"),
        ("DAQ", "DAQ_POWER_MONITOR", 2) => Some("input_voltage_v"),
        ("DAQ", "DAQ_POWER_MONITOR", 3) => Some("input_current_a"),
        _ => None,
    }
}

/// A report failure: the station's HTTP status and message.
pub(crate) type Failure = (u16, String);

pub(super) fn fail<T>(message: &str) -> Result<T, Failure> {
    Err((422, message.to_owned()))
}

#[derive(Clone)]
pub(in crate::telemetry_dashboard::local_station::exports) struct Sample<'a> {
    pub(in crate::telemetry_dashboard::local_station::exports) t: i64,
    pub(in crate::telemetry_dashboard::local_station::exports) value: Option<Py>,
    pub(in crate::telemetry_dashboard::local_station::exports) source: Option<i64>,
    pub(in crate::telemetry_dashboard::local_station::exports) recording: &'a str,
    pub(in crate::telemetry_dashboard::local_station::exports) row_id: i64,
}

pub(in crate::telemetry_dashboard::local_station::exports) struct Stream<'a> {
    pub(in crate::telemetry_dashboard::local_station::exports) key: String,
    pub(super) sender: String,
    pub(super) kind: String,
    pub(super) index: usize,
    pub(in crate::telemetry_dashboard::local_station::exports) samples: Vec<Sample<'a>>,
}

/// Python's `sum()` (3.12+): exact int sums, then Neumaier-compensated
/// float addition; ints met after the first float are added plainly.
pub(super) enum Num {
    Int(i64),
    Float(f64),
}

pub(super) fn num(value: &Py) -> Num {
    match value {
        Py::Bool(b) => Num::Int(i64::from(*b)),
        Py::Int(i) => Num::Int(*i),
        Py::Float(f) => Num::Float(*f),
        _ => Num::Float(f64::NAN),
    }
}

pub(super) fn py_sum(items: impl Iterator<Item = Num>) -> Num {
    let mut items = items.peekable();
    let mut int = 0i64;
    let mut f = loop {
        match items.next() {
            None => return Num::Int(int),
            Some(Num::Int(i)) => int = int.wrapping_add(i),
            Some(Num::Float(x)) => break int as f64 + x,
        }
    };
    let mut c = 0.0f64;
    for item in items {
        match item {
            Num::Float(x) => {
                let t = f + x;
                if f.abs() >= x.abs() {
                    c += (f - t) + x;
                } else {
                    c += (x - t) + f;
                }
                f = t;
            }
            Num::Int(i) => f += i as f64,
        }
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    Num::Float(f)
}

pub(super) fn to_f64(n: &Num) -> f64 {
    match n {
        Num::Int(i) => *i as f64,
        Num::Float(f) => *f,
    }
}

pub(super) fn mean(items: &[Number]) -> f64 {
    to_f64(&py_sum(items.iter().map(|v| v.num()))) / items.len() as f64
}

/// A recorded number as Python holds it (bool, int or float).
#[derive(Clone, Copy)]
pub(super) enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    pub(super) fn of(value: &Py) -> Number {
        match num(value) {
            Num::Int(i) => Number::Int(i),
            Num::Float(f) => Number::Float(f),
        }
    }
    pub(super) fn num(self) -> Num {
        match self {
            Number::Int(i) => Num::Int(i),
            Number::Float(f) => Num::Float(f),
        }
    }
    pub(super) fn f(self) -> f64 {
        match self {
            Number::Int(i) => i as f64,
            Number::Float(f) => f,
        }
    }
}

pub(super) fn key_of(sender: &str, kind: &str, index: usize) -> String {
    Py::List(vec![Py::str(sender), Py::str(kind), Py::Int(index as i64)]).dumps(true, false)
}

pub(super) fn channel_label(stream: &Stream) -> String {
    if stream.kind == "VALVE_STATE" && stream.index < VALVE_CHANNELS.len() {
        return VALVE_CHANNELS[stream.index].to_owned();
    }
    format!("{} / {} / {}", stream.sender, stream.kind, stream.index)
}

pub(super) fn state_label(stream: &Stream, value: Option<&Py>, mapping: Option<&Py>) -> String {
    if stream.kind != "VALVE_STATE" || stream.index >= VALVE_CHANNELS.len() {
        return String::new();
    }
    let word = |name: &str| {
        mapping
            .and_then(|m| m.get(name))
            .filter(|v| v.truthy())
            .map(Py::py_str)
    };
    let Some(bit) = value
        .and_then(Py::number)
        .filter(|v| *v == 0.0 || *v == 1.0)
    else {
        return word("unknown_label").unwrap_or_else(|| "Unknown".into());
    };
    let labels = match stream.index {
        3 => ("Off", "On"),
        6 => ("Extended", "Retracted"),
        _ => ("Closed", "Open"),
    };
    word(if bit == 1.0 {
        "true_label"
    } else {
        "false_label"
    })
    .unwrap_or_else(|| if bit == 1.0 { labels.1 } else { labels.0 }.into())
}

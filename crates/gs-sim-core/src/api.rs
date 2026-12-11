// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! The calls of `flightforge worker`: JSON-RPC 2.0, one message per line.
//! Types as in docs/api/flightforge-api.schema.json. Unknown fields in answers are ignored, as it asks.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::site::Conditions;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Problem {
    pub code: String,
    pub text: String,
    #[serde(default)]
    pub field: Option<String>,
    pub retry: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Motor {
    pub id: String,
    #[serde(rename = "use")]
    pub purpose: String,
    pub table_ready: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Motors {
    pub motors: Vec<Motor>,
}

/// The first answer of the worker.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Hello {
    pub program: String,
    pub api: String,
    pub capabilities: Vec<String>,
}

/// What FlightForge says about itself. The pages have no list of inputs, results or graphs of their own.
/// It is the same for all motors and holds no private value.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Description {
    pub format: u64,
    pub groups: Vec<Group>,
    pub inputs: Vec<Input>,
    pub kinds: Vec<Kind>,
    pub outputs: Vec<Output>,
    pub graphs: Vec<Graph>,
    pub exports: Vec<Export>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Group {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub advanced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Type {
    Number,
    Choice,
    Switch,
    /// 1 to 3 inputs with lists of values. Only for options.
    Axes,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Choice {
    pub value: Value,
    pub label: String,
}

/// An input, or an option of a kind of run. Only options have limits and a default here: those of inputs belong to the motor.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Input {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
    #[serde(rename = "type")]
    pub kind: Type,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub kinds: Vec<String>,
    /// For the few inputs with a hand-made part.
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub choices: Vec<Choice>,
    /// Texts that a number field also accepts.
    #[serde(default)]
    pub words: Vec<Choice>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Kind {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
    /// Some inputs are given with their uncertainty.
    #[serde(default)]
    pub measured: bool,
    #[serde(default)]
    pub options: Vec<Input>,
    #[serde(default)]
    pub outputs: Vec<String>,
    #[serde(default)]
    pub graphs: Vec<String>,
    #[serde(default)]
    pub exports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Output {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub digits: usize,
    /// One of the few large numbers at the top.
    #[serde(default)]
    pub key: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Graph {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub unit: String,
    pub columns: Vec<GraphColumn>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct GraphColumn {
    pub name: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Export {
    pub id: String,
    pub label: String,
}

/// Limits and own values of one motor. Private: only for people who may run simulations.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MotorDetails {
    pub motor: String,
    pub hash: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Request {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    pub kind: String,
    pub motor: String,
    pub motor_hash: String,
    pub inputs: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Conditions>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Checked {
    pub ok: bool,
    pub problems: Vec<Problem>,
    pub saved_run: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Queued,
    Waiting,
    Running,
    Cancelling,
    Finished,
    PartlyFailed,
    Failed,
    Cancelled,
}

impl State {
    pub fn ended(self) -> bool {
        matches!(
            self,
            Self::Finished | Self::PartlyFailed | Self::Failed | Self::Cancelled
        )
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Submitted {
    /// The job to watch. It can be an earlier one than the one asked for.
    pub job: String,
    pub state: State,
    pub from_saved: bool,
    #[serde(default)]
    pub run: Option<String>,
}

/// The state of a job, from `job.watch` or an event.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Progress {
    pub job: String,
    pub n: u64,
    pub state: State,
    pub done: u64,
    pub total: u64,
    pub failed: u64,
    #[serde(default)]
    pub run: Option<String>,
    #[serde(default)]
    pub reason: Option<Problem>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Watched {
    pub watch: String,
    pub snapshot: Progress,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Figure {
    #[serde(default)]
    pub label: Option<String>,
    pub unit: String,
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Run {
    pub run: String,
    pub name: String,
    pub kind: String,
    pub state: State,
    pub motor: String,
    pub inputs: Value,
    #[serde(default)]
    pub conditions: Option<Conditions>,
    pub results: BTreeMap<String, Figure>,
    pub model_current: bool,
    pub tables_here: bool,
    pub messages: Vec<Problem>,
    #[serde(default)]
    pub error: Option<Problem>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Column {
    pub unit: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Series {
    pub time_s: Vec<f64>,
    pub columns: BTreeMap<String, Column>,
}

/// What arrived from the worker.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Answer {
        id: u64,
        result: Result<Value, Problem>,
    },
    Event(Progress),
    /// Events of the set-up, and calls that this version does not know.
    Other,
}

pub fn line(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

pub fn read(line: &str) -> Result<Message, String> {
    let mut message: Value = serde_json::from_str(line)
        .map_err(|e| format!("FlightForge sent an unreadable message: {e}"))?;
    if message["method"] == "event" && message["params"]["job"].is_string() {
        return Ok(Message::Event(get(message["params"].take())?));
    }
    let Some(id) = message["id"].as_u64() else {
        return Ok(Message::Other);
    };
    if message["method"].is_string() {
        return Ok(Message::Other);
    }
    let result = match message.get_mut("error") {
        Some(error) => Err(get(error["data"].take())?),
        None => Ok(message["result"].take()),
    };
    Ok(Message::Answer { id, result })
}

pub fn get<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("FlightForge sent an unexpected answer: {e}"))
}

//! Pure state derivation for the live diagrams: topology + current inputs ->
//! what each valve, line and reading shows. No rendering, no globals, so the
//! rules are unit-tested directly.
//!
//! Rules (docs/live-diagrams.md):
//! * a valve is open/closed from its confirmed telemetry; a pending command
//!   (`requested` differs from the confirmed state, or a running timed
//!   operation) is drawn "pending"; telemetry older than `stale_ms` is
//!   "stale" with its age; never seen is "unknown";
//! * a pipe flows only when every valve on its path is open AND the
//!   upstream pressure exceeds the downstream pressure by `min_dp_psi`;
//!   a closed valve stops it; an unknown/stale valve or pressure makes the
//!   flow unknown (drawn dashed grey, never animated);
//! * a junction passes on what flows into it; the fluid of its outgoing pipe
//!   is the set of fluids flowing in.
use super::topology::{Binding, EdgeKind, Format, NodeKind, OpenWhen, Topology, ValveKind, When};
use std::collections::BTreeMap;

/// Station statuses a binding may name.
pub(crate) const STATUS_KEYS: &[&str] = &[
    "flight_state",
    "fill_phase",
    "fc_phase",
    "estimator",
    "estimator_rate_hz",
    "igt_mode",
    "pyro_drogue",
    "pyro_main",
    "pyro_continuity",
    "fc_sd",
    "radio_rssi",
    "provenance",
];

/// `topology:<sender>` (a node of the station's network topology) and
/// `link:<id>` (a link the station judges: `link_health` of the topology)
/// name any id; the station decides which exist.
pub(crate) fn status_key_known(key: &str) -> bool {
    STATUS_KEYS.contains(&key)
        || ["topology:", "link:"]
            .iter()
            .any(|prefix| key.strip_prefix(prefix).is_some_and(|s| !s.is_empty()))
}

pub(crate) use crate::telemetry_dashboard::types::LinkHealthState as Health;

/// The text a link shows: its state and the station's summary
/// ("Fresh · 4/4 boards"); idle and unknown links show the summary alone.
pub(crate) fn health_text(state: Health, summary: &str) -> String {
    let word = match state {
        Health::Fresh => "Fresh",
        Health::Stale => "Stale",
        Health::Lost => "Lost",
        Health::Idle | Health::Unknown => "",
    };
    match (word, summary.trim()) {
        ("", "") => "Unknown".into(),
        ("", summary) => summary.into(),
        (word, "") => word.into(),
        (word, summary) => format!("{word} · {summary}"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Num(f32),
    Bool(bool),
    Text(String),
    /// An ADC over-range telemetry channel: no valid number (shown as OVR).
    OverRange(crate::telemetry_dashboard::over_range::OverRange),
    /// A link the station judges (`link:<id>`): its state, already aged,
    /// and the station's summary. The station's limits apply, not the
    /// binding's `stale_ms`.
    Health(Health, String),
}

impl Value {
    pub fn truthy(&self) -> Option<bool> {
        match self {
            Value::Num(v) => Some(*v >= 0.5),
            Value::Bool(b) => Some(*b),
            Value::Health(Health::Fresh, _) => Some(true),
            Value::Health(Health::Stale | Health::Lost, _) => Some(false),
            Value::Text(_) | Value::OverRange(_) | Value::Health(..) => None,
        }
    }
    pub fn number(&self) -> Option<f32> {
        match self {
            Value::Num(v) => Some(*v),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Text(_) | Value::OverRange(_) | Value::Health(..) => None,
        }
    }
}

/// One observation and how old it is (None: no age, e.g. a constant or a
/// status the station republishes).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Observed {
    pub value: Value,
    pub age_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ControlView {
    pub actuated: Option<bool>,
    pub requested: Option<bool>,
    /// A timed physical operation behind the control is running (QD retraction).
    pub running: bool,
}

/// What the dashboard knows right now. Implemented over the live stores by
/// the tab and by fakes in the tests.
pub(crate) trait Inputs {
    fn telemetry(&self, data_type: &str, sender: Option<&str>, index: usize) -> Option<Observed>;
    fn control(&self, cmd: &str) -> Option<ControlView>;
    fn board(&self, sender: &str) -> Option<Observed>;
    fn status(&self, key: &str) -> Option<Observed>;
    fn igt(&self) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Resolved {
    pub value: Option<Value>,
    pub age_ms: Option<i64>,
    pub stale: bool,
    pub assumed: bool,
}

impl Resolved {
    fn missing() -> Self {
        Self {
            value: None,
            age_ms: None,
            stale: false,
            assumed: false,
        }
    }
    /// A value that may drive state: present and not stale.
    pub fn fresh(&self) -> Option<&Value> {
        self.value.as_ref().filter(|_| !self.stale)
    }
}

pub(crate) fn resolve(binding: &Binding, inputs: &dyn Inputs, stale_ms: i64) -> Resolved {
    let stale_ms = binding.stale_ms.unwrap_or(stale_ms);
    let observed = if let Some(data_type) = &binding.telemetry {
        inputs.telemetry(data_type, binding.sender.as_deref(), binding.index)
    } else if let Some(value) = binding.constant {
        Some(Observed {
            value: Value::Num(value),
            age_ms: None,
        })
    } else if let Some(board) = &binding.board {
        inputs.board(board)
    } else if let Some(cmd) = &binding.control {
        inputs
            .control(cmd)
            .and_then(|c| c.actuated)
            .map(|on| Observed {
                value: Value::Bool(on),
                age_ms: None,
            })
    } else if let Some(key) = &binding.status {
        inputs.status(key)
    } else {
        None
    };
    let Some(Observed { value, age_ms }) = observed else {
        return Resolved::missing();
    };
    let value = match value {
        Value::Num(v) if !v.is_finite() => return Resolved::missing(),
        Value::Num(v) => Value::Num(v * binding.scale),
        other => other,
    };
    // A judged link is stale by its own state, not by the binding's limit.
    let judged = matches!(value, Value::Health(..));
    Resolved {
        stale: !judged && age_ms.is_some_and(|age| age > stale_ms),
        value: Some(value),
        age_ms,
        assumed: binding.assumed,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ValveState {
    Open,
    Closed,
    /// A command is out and the confirmed state does not match it yet.
    Pending {
        to_open: bool,
        from: Option<bool>,
    },
    /// Last confirmed state is older than the stale limit.
    Stale {
        was_open: bool,
        age_ms: i64,
    },
    /// Never reported (or no fresh source).
    Unknown,
    /// A hand valve the station cannot see; assumed open for the flow rule.
    Manual,
}

impl ValveState {
    pub fn flow_gate(self) -> Gate {
        match self {
            ValveState::Open | ValveState::Manual => Gate::Open,
            ValveState::Closed => Gate::Closed,
            // A pending open from a confirmed closed valve is still closed;
            // any other pending move leaves the position uncertain.
            ValveState::Pending {
                from: Some(false), ..
            } => Gate::Closed,
            ValveState::Pending { .. } | ValveState::Stale { .. } | ValveState::Unknown => {
                Gate::Unknown
            }
        }
    }
    pub fn css(self) -> &'static str {
        match self {
            ValveState::Open => "open",
            ValveState::Closed => "closed",
            ValveState::Pending { .. } => "pending",
            ValveState::Stale { .. } => "stale",
            ValveState::Unknown => "unknown",
            ValveState::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    Open,
    Closed,
    Unknown,
}

pub(crate) fn valve_state(
    valve: &super::topology::Valve,
    inputs: &dyn Inputs,
    stale_ms: i64,
) -> ValveState {
    let Some(binding) = &valve.state else {
        return ValveState::Manual;
    };
    let resolved = resolve(binding, inputs, stale_ms);
    let confirmed =
        resolved
            .value
            .as_ref()
            .and_then(Value::truthy)
            .map(|high| match valve.open_when {
                OpenWhen::High => high,
                OpenWhen::Low => !high,
            });
    let control = valve
        .command
        .as_deref()
        .and_then(|cmd| inputs.control(cmd))
        .unwrap_or_default();
    // The command's own sense: RetractPlumbing requested=true means "retract",
    // which is the QD's closed (disconnected) position.
    let requested = control.requested.map(|r| match valve.open_when {
        OpenWhen::High => r,
        OpenWhen::Low => !r,
    });
    let current = confirmed.filter(|_| !resolved.stale);
    if let Some(to_open) = requested
        && current != Some(to_open)
    {
        return ValveState::Pending {
            to_open,
            from: current,
        };
    }
    if control.running && valve.kind == ValveKind::Qd {
        return ValveState::Pending {
            to_open: false,
            from: current,
        };
    }
    match (confirmed, resolved.stale) {
        (Some(open), true) => ValveState::Stale {
            was_open: open,
            age_ms: resolved.age_ms.unwrap_or(0),
        },
        (Some(true), false) => ValveState::Open,
        (Some(false), false) => ValveState::Closed,
        (None, _) => ValveState::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Path open and a pressure differential: animated.
    Flowing,
    /// Path open, no differential (equalised).
    Static,
    /// A valve on the path is closed.
    Blocked,
    /// A valve or pressure on the path is unknown or stale.
    Unknown,
}

impl Flow {
    pub fn css(self) -> &'static str {
        match self {
            Flow::Flowing => "flowing",
            Flow::Static => "static",
            Flow::Blocked => "blocked",
            Flow::Unknown => "unknown",
        }
    }
    fn rank(self) -> u8 {
        match self {
            Flow::Flowing => 3,
            Flow::Unknown => 2,
            Flow::Static => 1,
            Flow::Blocked => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    Up,
    Down,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EdgeState {
    pub flow: Flow,
    /// Fluid ids carried (pipes); more than one for a merged line.
    pub fluids: Vec<String>,
    pub link: Option<Link>,
    pub link_age_ms: Option<i64>,
    pub dp_psi: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReadingState {
    pub text: String,
    pub stale: bool,
    pub missing: bool,
    pub warn: bool,
    pub assumed: bool,
    pub age_ms: Option<i64>,
    /// The bound channel is ADC over range; `text` is the OVR text.
    pub over_range: bool,
    /// A judged link the station has lost (drawn as critical, with its age).
    pub lost: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NodeState {
    pub pressure: Resolved,
    pub level_pct: Option<f32>,
    pub online: Option<Link>,
    pub age_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DiagramState {
    pub igt: bool,
    pub valves: BTreeMap<String, ValveState>,
    pub edges: BTreeMap<String, EdgeState>,
    pub nodes: BTreeMap<String, NodeState>,
    pub readings: BTreeMap<String, ReadingState>,
}

pub(crate) fn visible(when: Option<When>, igt: bool) -> bool {
    match when {
        None => true,
        Some(When::Igt) => igt,
        Some(When::NotIgt) => !igt,
    }
}

fn link_of(resolved: &Resolved) -> Link {
    match resolved.value.as_ref().and_then(Value::truthy) {
        None => Link::Unknown,
        Some(_) if resolved.stale => Link::Down,
        Some(true) => Link::Up,
        Some(false) => Link::Down,
    }
}

fn combine(gates: impl IntoIterator<Item = Gate>) -> Gate {
    let mut out = Gate::Open;
    for gate in gates {
        match gate {
            Gate::Closed => return Gate::Closed,
            Gate::Unknown => out = Gate::Unknown,
            Gate::Open => {}
        }
    }
    out
}

pub(crate) fn derive(topology: &Topology, inputs: &dyn Inputs) -> DiagramState {
    let stale_ms = topology.stale_ms;
    let igt = inputs.igt();
    let valves: BTreeMap<String, ValveState> = topology
        .valves
        .iter()
        .map(|v| (v.id.clone(), valve_state(v, inputs, stale_ms)))
        .collect();
    let nodes: BTreeMap<String, NodeState> = topology
        .nodes
        .iter()
        .map(|node| {
            let mut pressure = node
                .pressure
                .as_ref()
                .map(|b| resolve(b, inputs, stale_ms))
                .unwrap_or_else(Resolved::missing);
            if pressure.fresh().is_none()
                && let Some(psi) = node.fallback_psi
            {
                pressure = Resolved {
                    value: Some(Value::Num(psi)),
                    age_ms: None,
                    stale: false,
                    assumed: true,
                };
            }
            let level_pct = node
                .level
                .as_ref()
                .map(|b| resolve(b, inputs, stale_ms))
                .and_then(|r| r.fresh().and_then(Value::number))
                .map(|v| v.clamp(0.0, 100.0));
            let status = node.status.as_ref().map(|b| resolve(b, inputs, stale_ms));
            (
                node.id.clone(),
                NodeState {
                    pressure,
                    level_pct,
                    online: status.as_ref().map(link_of),
                    age_ms: status.and_then(|s| s.age_ms),
                },
            )
        })
        .collect();
    let node_kind = |id: &str| topology.nodes.iter().find(|n| n.id == id).map(|n| n.kind);
    let fresh_psi = |id: &str| {
        nodes
            .get(id)
            .and_then(|n| n.pressure.fresh())
            .and_then(Value::number)
    };
    let gate_of = |through: &[String]| {
        combine(
            through
                .iter()
                .map(|v| valves.get(v).map_or(Gate::Unknown, |s| s.flow_gate())),
        )
    };

    // Pipes into a junction are judged over the junction's outgoing pipe:
    // their valves plus its valves, against its destination's pressure.
    let junction_out: BTreeMap<&str, &super::topology::Edge> = topology
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Pipe && node_kind(&e.from) == Some(NodeKind::Junction))
        .map(|e| (e.from.as_str(), e))
        .collect();
    let mut edges: BTreeMap<String, EdgeState> = BTreeMap::new();
    let pipe_flow = |edge: &super::topology::Edge| -> (Flow, Option<f32>) {
        let (gate, downstream) = match junction_out.get(edge.to.as_str()) {
            Some(out) => (
                combine([gate_of(&edge.through), gate_of(&out.through)]),
                out.to.as_str(),
            ),
            None => (gate_of(&edge.through), edge.to.as_str()),
        };
        let dp = fresh_psi(&edge.from)
            .zip(fresh_psi(downstream))
            .map(|(up, down)| up - down);
        let flow = match (gate, dp) {
            (Gate::Closed, _) => Flow::Blocked,
            (Gate::Unknown, _) | (Gate::Open, None) => Flow::Unknown,
            (Gate::Open, Some(dp)) if dp > edge.min_dp_psi => Flow::Flowing,
            (Gate::Open, Some(_)) => Flow::Static,
        };
        (flow, dp)
    };
    // Pass 1: every pipe not leaving a junction, links, and non-following pipes.
    for edge in topology.edges.iter().filter(|e| visible(e.when, igt)) {
        let state = match edge.kind {
            EdgeKind::Pipe
                if node_kind(&edge.from) == Some(NodeKind::Junction) || edge.follows.is_some() =>
            {
                continue;
            }
            EdgeKind::Pipe => {
                let (flow, dp) = pipe_flow(edge);
                EdgeState {
                    flow,
                    fluids: edge.fluid.iter().cloned().collect(),
                    link: None,
                    link_age_ms: None,
                    dp_psi: dp,
                }
            }
            _ => {
                let health = edge.health.as_ref().map(|b| resolve(b, inputs, stale_ms));
                let link = health.as_ref().map_or(Link::Unknown, link_of);
                EdgeState {
                    flow: if link == Link::Up {
                        Flow::Flowing
                    } else {
                        Flow::Unknown
                    },
                    fluids: Vec::new(),
                    link: Some(link),
                    link_age_ms: health.and_then(|h| h.age_ms),
                    dp_psi: None,
                }
            }
        };
        edges.insert(edge.id.clone(), state);
    }
    // Pass 2: junction outputs take the best state of what flows in.
    for (junction, out) in &junction_out {
        if !visible(out.when, igt) {
            continue;
        }
        let incoming: Vec<&EdgeState> = topology
            .edges
            .iter()
            .filter(|e| e.to == *junction)
            .filter_map(|e| edges.get(&e.id))
            .collect();
        let flow = incoming
            .iter()
            .map(|s| s.flow)
            .max_by_key(|f| f.rank())
            .unwrap_or(Flow::Unknown);
        let mut fluids: Vec<String> = incoming
            .iter()
            .filter(|s| s.flow == flow && flow != Flow::Blocked)
            .flat_map(|s| s.fluids.iter().cloned())
            .collect();
        fluids.sort();
        fluids.dedup();
        let dp = fresh_psi(junction)
            .or_else(|| incoming.iter().filter_map(|s| s.dp_psi).reduce(f32::max));
        edges.insert(
            out.id.clone(),
            EdgeState {
                flow,
                fluids,
                link: None,
                link_age_ms: None,
                dp_psi: dp,
            },
        );
    }
    // Pass 3: followers copy their leader's flow, keep their own fluid.
    for edge in topology
        .edges
        .iter()
        .filter(|e| e.follows.is_some() && visible(e.when, igt))
    {
        let leader = edge
            .follows
            .as_deref()
            .and_then(|id| edges.get(id))
            .map(|s| s.flow)
            .unwrap_or(Flow::Unknown);
        let flow = match (leader, gate_of(&edge.through)) {
            (_, Gate::Closed) => Flow::Blocked,
            (Flow::Flowing, Gate::Unknown) => Flow::Unknown,
            (leader, _) => leader,
        };
        edges.insert(
            edge.id.clone(),
            EdgeState {
                flow,
                fluids: edge.fluid.iter().cloned().collect(),
                link: None,
                link_age_ms: None,
                dp_psi: None,
            },
        );
    }
    let readings = topology
        .readings
        .iter()
        .map(|reading| (reading.id.clone(), reading_state(reading, inputs, stale_ms)))
        .collect();
    DiagramState {
        igt,
        valves,
        edges,
        nodes,
        readings,
    }
}

pub(crate) fn format_age(age_ms: i64) -> String {
    crate::telemetry_dashboard::sensor_freshness::format_age(age_ms)
}

pub(crate) fn reading_state(
    reading: &super::topology::Reading,
    inputs: &dyn Inputs,
    stale_ms: i64,
) -> ReadingState {
    let resolved = resolve(&reading.value, inputs, reading.stale_ms.unwrap_or(stale_ms));
    let Some(value) = resolved.value.clone() else {
        return ReadingState {
            text: reading.missing_text.clone().unwrap_or_else(|| "—".into()),
            stale: false,
            missing: true,
            warn: false,
            assumed: false,
            age_ms: None,
            over_range: false,
            lost: false,
        };
    };
    if let Value::Health(state, summary) = &value {
        return ReadingState {
            text: health_text(*state, summary),
            stale: *state == Health::Stale,
            missing: false,
            warn: false,
            assumed: false,
            age_ms: resolved.age_ms,
            over_range: false,
            lost: *state == Health::Lost,
        };
    }
    if let Value::OverRange(state) = value {
        // Never a number and never a stale number; no unit, no warn limits.
        return ReadingState {
            text: stale_text(state.text().into(), resolved.stale),
            stale: resolved.stale,
            missing: false,
            warn: false,
            assumed: false,
            age_ms: resolved.age_ms,
            over_range: true,
            lost: false,
        };
    }
    let text = match (&value, reading.format) {
        (Value::Text(text), _) => text.clone(),
        (Value::OverRange(state), _) => state.text().into(),
        (v, Format::Bool) | (v @ Value::Bool(_), _) => {
            let on = v.truthy().unwrap_or(false);
            if on {
                reading.true_text.clone().unwrap_or_else(|| "On".into())
            } else {
                reading.false_text.clone().unwrap_or_else(|| "Off".into())
            }
        }
        (Value::Num(v), Format::Integer) => format!("{}", v.round() as i64),
        (Value::Num(v), _) => format!("{v:.prec$}", prec = reading.precision),
        (Value::Health(state, summary), _) => health_text(*state, summary),
    };
    let text = if reading.unit.is_empty()
        || !matches!(value, Value::Num(_))
        || reading.format == Format::Bool
    {
        text
    } else {
        format!("{text} {}", reading.unit)
    };
    let number = value.number().filter(|_| matches!(value, Value::Num(_)));
    let warn = number.is_some_and(|v| {
        reading.warn_above.is_some_and(|limit| v >= limit)
            || reading.warn_below.is_some_and(|limit| v <= limit)
    });
    ReadingState {
        text: stale_text(
            if resolved.assumed {
                format!("≈ {text}")
            } else {
                text
            },
            resolved.stale,
        ),
        // A stale reading is no data: never shown as a warning.
        warn: warn && !resolved.stale,
        stale: resolved.stale,
        missing: false,
        assumed: resolved.assumed,
        age_ms: resolved.age_ms,
        over_range: false,
        lost: false,
    }
}

/// The shared sensor rule (`sensor_freshness`): a stale reading is "No
/// data", its last value secondary; the age follows (`shown.rs`).
fn stale_text(text: String, stale: bool) -> String {
    if stale {
        format!(
            "{} · last {text}",
            crate::telemetry_dashboard::sensor_freshness::NO_DATA_TEXT
        )
    } else {
        text
    }
}

#[cfg(test)]
pub(crate) mod tests;

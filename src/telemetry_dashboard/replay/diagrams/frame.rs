//! Observations on the recording's time axis. No current station or device clock is consulted.
use super::super::saved_replay::{Frame, Sample};
use crate::telemetry_dashboard::{
    live_diagrams::{
        derive::{self, ControlView, Inputs, Link, NodeState, Observed, Value, ValveState},
        shown::Shown,
        topology::{Binding, Topology},
    },
    over_range::OverRange,
};

pub(in crate::telemetry_dashboard::replay) struct Observations<'a> {
    pub frame: &'a Frame,
    pub igt: bool,
}
impl Observations<'_> {
    fn usable(&self, s: &Sample) -> bool {
        s.timestamp_ms <= self.frame.at_ms
            && s.valid_until_ms.is_none_or(|end| self.frame.at_ms <= end)
    }

    // A discovery receipt can confirm presence. Only an explicit archived health
    // judgment can confirm a disconnection. Lost intervals retire earlier receipts.
    pub(in crate::telemetry_dashboard::replay) fn board_report(
        &self,
        sender: &str,
    ) -> Option<(bool, bool, i64)> {
        let mut sources = self
            .frame
            .latest
            .values()
            .filter(|s| s.data_type == "REC_NETWORK_STATE");
        let source = sources.next().map(|s| s.sender_id.as_str());
        if sources.next().is_some() {
            return None;
        }
        let selected = self
            .frame
            .latest
            .values()
            .filter(|s| {
                matches!(
                    s.data_type.as_str(),
                    "REC_NETWORK_STATE" | "REC_DIAGNOSTIC_GAP"
                )
            })
            .max_by_key(|s| (s.timestamp_ms, s.id, s.data_type == "REC_DIAGNOSTIC_GAP"))?;
        if !self.usable(selected) {
            return None;
        }
        let is_gap = selected.data_type == "REC_DIAGNOSTIC_GAP";
        if is_gap && source.is_some_and(|known| known != selected.sender_id) {
            return None;
        }
        let doc = selected.diagnostic.as_ref()?;
        let age = self.frame.at_ms.saturating_sub(selected.timestamp_ms);
        // The station's bounded replacement may keep a fresh health array even when
        // the network graph was omitted. A generic lost-record gap has neither.
        if let Some(entries) = doc["health"].as_array() {
            let mut matches = entries.iter().filter(|v| v["sender_id"] == sender);
            if let Some(entry) = matches.next() {
                if matches.next().is_some() {
                    return None;
                }
                return Some((entry["healthy"].as_bool()?, false, age));
            }
        }
        if is_gap
            || doc["topology_valid"].as_bool() != Some(true)
            || doc["topology_encoding"] != "node-table-v1"
        {
            return None;
        }
        let members = doc["nodes"].as_array()?;
        let table = doc["node_table"].as_array()?;
        members
            .iter()
            .filter_map(|i| usize::try_from(i.as_u64()?).ok())
            .any(|i| table.get(i).is_some_and(|v| v["sender"] == sender))
            .then_some((true, true, age))
    }
}
impl Inputs for Observations<'_> {
    fn telemetry(&self, ty: &str, sender: Option<&str>, index: usize) -> Option<Observed> {
        if sender.is_none() && self.frame.ambiguous_types.contains(ty) {
            return None;
        }
        let mut rows = self
            .frame
            .latest
            .values()
            .filter(|s| s.data_type == ty && sender.is_none_or(|id| s.sender_id == id));
        let s = rows.next()?;
        if rows.next().is_some() || !self.usable(s) {
            return None;
        }
        let value = if let Some(o) = OverRange::from_bits(s.over_range, s.over_range_low, index) {
            Value::OverRange(o)
        } else {
            Value::Num(
                s.values
                    .get(index)
                    .copied()
                    .flatten()
                    .filter(|v| v.is_finite())?,
            )
        };
        Some(Observed {
            value,
            age_ms: Some(self.frame.at_ms.saturating_sub(s.timestamp_ms)),
        })
    }
    fn control(&self, _: &str) -> Option<ControlView> {
        None
    }
    fn board(&self, id: &str) -> Option<Observed> {
        self.board_report(id).map(|(online, _, age)| Observed {
            value: Value::Bool(online),
            age_ms: Some(age),
        })
    }
    fn status(&self, _: &str) -> Option<Observed> {
        None
    }
    fn igt(&self) -> bool {
        self.igt
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub id: String,
    pub label: String,
    pub state: &'static str,
    pub value: String,
}

pub(super) fn presentation(view: &Topology, input: &Observations<'_>) -> (Shown, Vec<Line>) {
    let mut state = derive::DiagramState {
        igt: input.igt,
        valves: Default::default(),
        edges: Default::default(),
        nodes: Default::default(),
        readings: Default::default(),
    };
    let mut rows = Vec::new();
    let mut push = |id: &str, label: &str, quality, value: String| {
        rows.push(Line {
            id: id.into(),
            label: label.into(),
            state: quality,
            value,
        })
    };
    for r in view
        .readings
        .iter()
        .filter(|r| derive::visible(r.when, input.igt))
    {
        let mut v = derive::reading_state(r, input, view.stale_ms);
        if !v.stale
            && r.value
                .board
                .as_deref()
                .and_then(|id| input.board_report(id))
                .is_some_and(|(_, presence, _)| presence)
        {
            v.text = "Seen in recording".into();
        }
        let quality = if v.missing {
            "unknown"
        } else if v.stale {
            "stale"
        } else {
            "fresh"
        };
        push(&r.id, &r.label, quality, v.text.clone());
        state.readings.insert(r.id.clone(), v);
    }
    for v in view
        .valves
        .iter()
        .filter(|v| derive::visible(v.when, input.igt))
    {
        let value = if v.state.is_some() {
            derive::valve_state(v, input, view.stale_ms)
        } else {
            ValveState::Unknown
        };
        let quality = match value {
            ValveState::Open | ValveState::Closed => "fresh",
            ValveState::Stale { .. } => "stale",
            _ => "unknown",
        };
        push(
            &v.id,
            &v.label,
            quality,
            crate::telemetry_dashboard::live_diagrams::render::valve_state_text(v, value),
        );
        state.valves.insert(v.id.clone(), value);
    }
    for n in view
        .nodes
        .iter()
        .filter(|n| derive::visible(n.when, input.igt))
    {
        let resolve = |b: &Binding| derive::resolve(b, input, view.stale_ms);
        let status = n.status.as_ref().map(resolve);
        let pressure = n
            .pressure
            .as_ref()
            .map(resolve)
            .unwrap_or(derive::Resolved {
                value: None,
                age_ms: None,
                stale: false,
                assumed: false,
            });
        let level_pct = n
            .level
            .as_ref()
            .and_then(|b| resolve(b).fresh().and_then(Value::number));
        let online = status
            .as_ref()
            .map(|s| match s.fresh().and_then(Value::truthy) {
                Some(true) => Link::Up,
                Some(false) => Link::Down,
                None => Link::Unknown,
            });
        if let Some(s) = &status {
            let membership = n
                .status
                .as_ref()
                .and_then(|b| b.board.as_deref())
                .and_then(|id| input.board_report(id))
                .is_some_and(|(_, seen, _)| seen);
            let (quality, text) = match (s.stale, online) {
                (true, _) => ("stale", "Stale"),
                (false, Some(Link::Up)) => (
                    "fresh",
                    if membership {
                        "Seen in recording"
                    } else {
                        "Online"
                    },
                ),
                (false, Some(Link::Down)) => ("fresh", "Offline"),
                _ => ("unknown", "Unknown"),
            };
            push(&n.id, &n.label, quality, text.into());
        }
        state.nodes.insert(
            n.id.clone(),
            NodeState {
                pressure,
                level_pct,
                online,
                age_ms: status.and_then(|s| s.age_ms),
            },
        );
    }
    // No recorded flow/current observations are available from topology edges alone.
    let mut shown = Shown::new(view, &state);
    for node in view.nodes.iter().filter(|n| n.status.is_some()) {
        if let (Some(display), Some(row)) = (
            shown.nodes.get_mut(&node.id),
            rows.iter().find(|r| r.id == node.id),
        ) {
            display.status = Some(row.value.clone());
            display.title = format!("{}: {}", node.label, row.value);
        }
    }
    (shown, rows)
}

//! What each element of a diagram shows, and the per-element signals that
//! carry it to the SVG.
//!
//! The SVG is built once per topology; afterwards a tick only writes the
//! signals whose shown value changed, so Dioxus re-renders just those
//! elements and the DOM sees a few text and attribute updates. A value that
//! does not change what is drawn (an age in milliseconds under a label that
//! shows seconds, a level change below a tenth of a percent) writes nothing.
use super::derive::{DiagramState, Flow, Link, ValveState, format_age};
use super::render::{edge_title, valve_state_text};
use super::topology::{EdgeKind, Topology};
use dioxus::prelude::*;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ValveShown {
    pub css: &'static str,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EdgeShown {
    /// Data, power and mechanical links.
    Link {
        css: &'static str,
        animate: bool,
        title: String,
    },
    /// Pipes: flow state, colour and the second fluid of a merged line.
    Pipe {
        flow: Flow,
        stroke: String,
        dashed: bool,
        second: Option<String>,
        title: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeShown {
    pub online_css: &'static str,
    /// Fill level in percent, to a tenth (the SVG draws it below a pixel).
    pub level_tenths: Option<i32>,
    pub status: Option<String>,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReadingShown {
    pub class: String,
    pub value: String,
    pub over_title: Option<&'static str>,
}

/// Everything a diagram shows for one derived state, keyed by element id.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub igt: bool,
    pub valves: BTreeMap<String, ValveShown>,
    pub edges: BTreeMap<String, EdgeShown>,
    pub nodes: BTreeMap<String, NodeShown>,
    pub readings: BTreeMap<String, Option<ReadingShown>>,
}

fn fluid_slot(topology: &Topology, id: &str) -> Option<(u8, bool)> {
    topology
        .fluids
        .iter()
        .find(|f| f.id == id)
        .map(|f| (f.slot, f.dashed))
}

impl Shown {
    /// One entry per element of the topology, visible or not, so the keys
    /// (and the signals made from them) never change for a topology.
    pub(crate) fn new(topology: &Topology, state: &DiagramState) -> Self {
        let valves = topology
            .valves
            .iter()
            .map(|valve| {
                let s = state
                    .valves
                    .get(&valve.id)
                    .copied()
                    .unwrap_or(ValveState::Unknown);
                (
                    valve.id.clone(),
                    ValveShown {
                        css: s.css(),
                        text: valve_state_text(valve, s),
                    },
                )
            })
            .collect();
        let edges = topology
            .edges
            .iter()
            .map(|edge| {
                let s = state.edges.get(&edge.id);
                let title = edge_title(topology, edge, s);
                let shown = if edge.kind != EdgeKind::Pipe {
                    let link = s.and_then(|s| s.link).unwrap_or(Link::Unknown);
                    let css = match link {
                        Link::Up => "link-up",
                        Link::Down => "link-down",
                        Link::Unknown => "link-unknown",
                    };
                    // Data links show traffic; power and mechanical paths never
                    // animate (an animated pyro line would read as firing).
                    let animate = link == Link::Up
                        && matches!(
                            edge.kind,
                            EdgeKind::Can
                                | EdgeKind::Radio
                                | EdgeKind::Uart
                                | EdgeKind::Spi
                                | EdgeKind::Ethernet
                        );
                    EdgeShown::Link {
                        css,
                        animate,
                        title,
                    }
                } else {
                    let flow = s.map(|s| s.flow).unwrap_or(Flow::Unknown);
                    let carried: &[String] = s.map(|s| s.fluids.as_slice()).unwrap_or(&[]);
                    // A blocked line keeps its declared fluid colour, faded.
                    let primary = carried
                        .first()
                        .cloned()
                        .or_else(|| edge.fluid.clone().filter(|f| f != "inherit"));
                    let (slot, dashed) = primary
                        .as_deref()
                        .and_then(|f| fluid_slot(topology, f))
                        .unwrap_or((0, false));
                    let stroke = if slot == 0 {
                        "var(--pid-muted)".to_string()
                    } else {
                        format!("var(--pid-fluid-{slot})")
                    };
                    let second = carried
                        .get(1)
                        .and_then(|f| fluid_slot(topology, f))
                        .map(|(s, _)| format!("var(--pid-fluid-{s})"));
                    EdgeShown::Pipe {
                        flow,
                        stroke,
                        dashed,
                        second,
                        title,
                    }
                };
                (edge.id.clone(), shown)
            })
            .collect();
        let nodes = topology
            .nodes
            .iter()
            .map(|node| {
                let s = state.nodes.get(&node.id);
                let online = s.and_then(|s| s.online);
                let age = s.and_then(|s| s.age_ms);
                let online_css = match online {
                    Some(Link::Up) => " online-up",
                    Some(Link::Down) => " online-down",
                    Some(Link::Unknown) => " online-unknown",
                    None => "",
                };
                let status = match (online, age) {
                    (Some(Link::Down), Some(age)) => {
                        Some(format!("not heard for {}", format_age(age)))
                    }
                    (Some(Link::Down), None) | (Some(Link::Unknown), _) => {
                        Some("no report".to_string())
                    }
                    _ => None,
                };
                let title = match (online, age) {
                    (Some(Link::Up), Some(age)) => {
                        format!("{}: online, heard {} ago", node.label, format_age(age))
                    }
                    _ => node.label.clone(),
                };
                let level_tenths = s
                    .and_then(|s| s.level_pct)
                    .map(|l| (l * 10.0).round() as i32);
                (
                    node.id.clone(),
                    NodeShown {
                        online_css,
                        level_tenths,
                        status,
                        title,
                    },
                )
            })
            .collect();
        let readings = topology
            .readings
            .iter()
            .map(|reading| {
                let shown = state.readings.get(&reading.id).map(|s| {
                    let mut class = String::from("pid-reading");
                    for (on, name) in [
                        (s.stale, " stale"),
                        (s.missing, " missing"),
                        (s.warn, " warn"),
                        (s.assumed, " assumed"),
                        (s.over_range, " over-range"),
                        (s.lost, " lost"),
                    ] {
                        if on {
                            class.push_str(name);
                        }
                    }
                    let suffix = match (s.stale || s.lost, s.age_ms) {
                        (true, Some(age)) => format!(" · {} ago", format_age(age)),
                        _ => String::new(),
                    };
                    let warn = if s.warn { " ▲" } else { "" };
                    let over_title =
                        crate::telemetry_dashboard::over_range::OverRange::from_text(&s.text)
                            .filter(|_| s.over_range)
                            .map(|o| o.title());
                    ReadingShown {
                        class,
                        value: format!("{}{warn}{suffix}", s.text),
                        over_title,
                    }
                });
                (reading.id.clone(), shown)
            })
            .collect();
        Shown {
            igt: state.igt,
            valves,
            edges,
            nodes,
            readings,
        }
    }
}

/// The signals one diagram's elements read: one per element, plus the IGT
/// flag (which elements exist), the provenance badge and whether the page is
/// hidden (CSS animations pause).
struct Signals {
    igt: Signal<bool>,
    provenance: Signal<String>,
    paused: Signal<bool>,
    valves: BTreeMap<String, Signal<ValveShown>>,
    edges: BTreeMap<String, Signal<EdgeShown>>,
    nodes: BTreeMap<String, Signal<NodeShown>>,
    readings: BTreeMap<String, Signal<Option<ReadingShown>>>,
}

/// Cheap to clone; equal only to itself, so passing it as a prop never
/// re-renders a child.
#[derive(Clone)]
pub(crate) struct LiveStore(Rc<Signals>);

impl PartialEq for LiveStore {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

fn put<T: PartialEq + 'static>(signal: Signal<T>, value: T) -> bool {
    if *signal.peek() == value {
        return false;
    }
    let mut signal = signal;
    signal.set(value);
    true
}

fn put_all<T: PartialEq + 'static>(
    signals: &BTreeMap<String, Signal<T>>,
    values: BTreeMap<String, T>,
) -> usize {
    values
        .into_iter()
        .filter_map(|(id, value)| signals.get(&id).map(|s| put(*s, value)))
        .filter(|changed| *changed)
        .count()
}

impl LiveStore {
    /// Creates the signals in the current scope (call it from `use_hook`);
    /// they live as long as that component.
    pub(crate) fn new(shown: Shown, provenance: String) -> Self {
        fn signals<T: 'static>(values: BTreeMap<String, T>) -> BTreeMap<String, Signal<T>> {
            values
                .into_iter()
                .map(|(id, v)| (id, Signal::new(v)))
                .collect()
        }
        LiveStore(Rc::new(Signals {
            igt: Signal::new(shown.igt),
            provenance: Signal::new(provenance),
            paused: Signal::new(false),
            valves: signals(shown.valves),
            edges: signals(shown.edges),
            nodes: signals(shown.nodes),
            readings: signals(shown.readings),
        }))
    }

    /// Whether `apply` would write anything.
    pub(crate) fn differs(&self, shown: &Shown, provenance: &str) -> bool {
        fn any<T: PartialEq + 'static>(
            signals: &BTreeMap<String, Signal<T>>,
            values: &BTreeMap<String, T>,
        ) -> bool {
            values
                .iter()
                .any(|(id, value)| signals.get(id).is_some_and(|s| *s.peek() != *value))
        }
        let s = &self.0;
        *s.igt.peek() != shown.igt
            || *s.provenance.peek() != provenance
            || any(&s.valves, &shown.valves)
            || any(&s.edges, &shown.edges)
            || any(&s.nodes, &shown.nodes)
            || any(&s.readings, &shown.readings)
    }

    /// Writes what changed; returns how many signals were written.
    pub(crate) fn apply(&self, shown: Shown, provenance: String) -> usize {
        let s = &self.0;
        usize::from(put(s.igt, shown.igt))
            + usize::from(put(s.provenance, provenance))
            + put_all(&s.valves, shown.valves)
            + put_all(&s.edges, shown.edges)
            + put_all(&s.nodes, shown.nodes)
            + put_all(&s.readings, shown.readings)
    }

    /// Hidden page: CSS animations pause; nothing else is written.
    pub(crate) fn set_paused(&self, paused: bool) {
        put(self.0.paused, paused);
    }

    pub(crate) fn igt(&self) -> Signal<bool> {
        self.0.igt
    }
    pub(crate) fn provenance(&self) -> Signal<String> {
        self.0.provenance
    }
    pub(crate) fn paused(&self) -> Signal<bool> {
        self.0.paused
    }
    pub(crate) fn valve(&self, id: &str) -> Option<Signal<ValveShown>> {
        self.0.valves.get(id).copied()
    }
    pub(crate) fn edge(&self, id: &str) -> Option<Signal<EdgeShown>> {
        self.0.edges.get(id).copied()
    }
    pub(crate) fn node(&self, id: &str) -> Option<Signal<NodeShown>> {
        self.0.nodes.get(id).copied()
    }
    pub(crate) fn reading(&self, id: &str) -> Option<Signal<Option<ReadingShown>>> {
        self.0.readings.get(id).copied()
    }
}

/// A store for a fixed state (tests): built once in this scope.
#[cfg(test)]
pub(crate) fn use_static_store(
    topology: &Topology,
    state: &DiagramState,
    provenance: &str,
) -> LiveStore {
    use_hook(|| LiveStore::new(Shown::new(topology, state), provenance.to_string()))
}

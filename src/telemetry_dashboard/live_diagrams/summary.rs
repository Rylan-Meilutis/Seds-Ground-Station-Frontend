//! The compact summary a phone shows above the diagram (docs/live-diagrams.md):
//! the station's link health and the view's key values, as text that stays
//! readable however small the diagram is drawn. The set comes from the
//! topology, never from the client: every reading bound to a link
//! (`status: "link:<id>"`), and the readings with a `priority`, lowest
//! first. A topology without priorities (an older station copy) summarises
//! the readings with a warning limit, then its text states.
//!
//! Each item reads the same signal as the reading in the SVG, so an update
//! writes one more text and nothing else; the summary is mounted only on a
//! phone-width page.
use super::derive::visible;
use super::shown::{LiveStore, ReadingShown};
use super::topology::{Reading, Topology};
use dioxus::prelude::*;

/// Key values shown at most.
pub(crate) const MAX_VALUES: usize = 12;

fn is_link(reading: &Reading) -> bool {
    reading
        .value
        .status
        .as_deref()
        .is_some_and(|s| s.starts_with("link:"))
}

/// The ids of the link-health readings and of the key values, in order.
pub(crate) fn pick(topology: &Topology) -> (Vec<String>, Vec<String>) {
    let links = topology
        .readings
        .iter()
        .filter(|r| is_link(r))
        .map(|r| r.id.clone())
        .collect();
    let others = || topology.readings.iter().filter(|r| !is_link(r));
    let mut values: Vec<&Reading> = others().filter(|r| r.priority.is_some()).collect();
    if values.is_empty() {
        // No priorities: the limits the station watches, then the states.
        values = others()
            .filter(|r| r.warn_above.is_some() || r.warn_below.is_some())
            .chain(others().filter(|r| {
                r.warn_above.is_none()
                    && r.warn_below.is_none()
                    && r.value.status.as_deref().is_some_and(|s| s != "provenance")
            }))
            .collect();
    } else {
        // Stable: equal ranks keep the topology's order.
        values.sort_by_key(|r| r.priority);
    }
    let values = values
        .into_iter()
        .take(MAX_VALUES)
        .map(|r| r.id.clone())
        .collect();
    (links, values)
}

pub(crate) const CSS: &str = r#"
.gs26-pid-summary { display:flex; flex-direction:column; gap:8px; margin:2px 0 8px; }
.gs26-pid-summary h3 { margin:0 0 4px; font-size:12px; font-weight:700; letter-spacing:.05em; text-transform:uppercase; color:var(--pid-muted); }
.gs26-pid-summary ul { list-style:none; margin:0; padding:0; display:grid; grid-template-columns:repeat(auto-fill, minmax(150px, 1fr)); gap:6px; }
.gs26-pid-sum-item { min-width:0; display:flex; flex-direction:column; gap:1px; padding:6px 8px; border:1px solid var(--pid-border); border-radius:10px; background:var(--pid-surface-alt); }
.gs26-pid-sum-label { font-size:12px; color:var(--pid-muted); overflow-wrap:anywhere; }
.gs26-pid-sum-value { font-size:15px; font-weight:650; color:var(--pid-text); font-variant-numeric:tabular-nums; overflow-wrap:anywhere; }
.gs26-pid-sum-item.stale .gs26-pid-sum-value, .gs26-pid-sum-item.missing .gs26-pid-sum-value { color:var(--pid-muted); font-weight:500; }
.gs26-pid-sum-item.warn .gs26-pid-sum-value { color:var(--pid-warning-text); }
.gs26-pid-sum-item.lost .gs26-pid-sum-value, .gs26-pid-sum-item.over-range .gs26-pid-sum-value { color:var(--pid-critical); }
.gs26-pid-sum-item.assumed .gs26-pid-sum-value { font-style:italic; }
"#;

#[component]
fn SummaryItem(reading: Reading, shown: Signal<Option<ReadingShown>>) -> Element {
    let shown = shown.read();
    let Some(shown) = shown.as_ref() else {
        return rsx! {};
    };
    // The reading's state classes (stale, warn, lost…) minus the SVG class.
    let state = shown.class.trim_start_matches("pid-reading");
    rsx! {
        li { class: "gs26-pid-sum-item{state}", "data-summary-reading": reading.id.clone(),
            span { class: "gs26-pid-sum-label", "{reading.label}" }
            span { class: "gs26-pid-sum-value", "{shown.value}" }
        }
    }
}

/// Link health and key values for a phone, above the diagram.
#[component]
pub(crate) fn Summary(topology: Topology, store: LiveStore) -> Element {
    let igt = *store.igt().read();
    let (links, values) = pick(&topology);
    let items = |ids: Vec<String>| {
        ids.into_iter()
            .filter_map(|id| topology.readings.iter().find(|r| r.id == id))
            .filter(|r| visible(r.when, igt))
            .filter_map(|r| Some((r.clone(), store.reading(&r.id)?)))
            .collect::<Vec<_>>()
    };
    let (links, values) = (items(links), items(values));
    if links.is_empty() && values.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "gs26-pid-summary", "data-pid-summary": topology.id.clone(),
            if !links.is_empty() {
                section { "data-summary-group": "links", "aria-label": "Link health",
                    h3 { "Link health" }
                    ul {
                        for (reading_key, (reading, shown)) in crate::telemetry_dashboard::list_keys::keyed(links, |(reading, _)| reading.id.to_string()) {
                            SummaryItem { key: "{reading_key}", reading, shown }
                        }
                    }
                }
            }
            if !values.is_empty() {
                section { "data-summary-group": "values", "aria-label": "Key values",
                    h3 { "Key values" }
                    ul {
                        for (reading_key, (reading, shown)) in crate::telemetry_dashboard::list_keys::keyed(values, |(reading, _)| reading.id.to_string()) {
                            SummaryItem { key: "{reading_key}", reading, shown }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::live_diagrams::topology;

    fn view(id: &str) -> Topology {
        topology::bundled_view(id)
    }

    #[test]
    fn the_summary_takes_link_health_and_ranked_values_from_the_topology() {
        let (links, values) = pick(&view("flight"));
        assert_eq!(
            links,
            ["fill_link", "av_bay_link", "rrls_link", "rrls_relay"],
            "every link-bound reading, in the topology's order"
        );
        assert_eq!(values.first().map(String::as_str), Some("flight_state"));
        for id in ["tank_pt", "fill_mass", "vb_battery"] {
            assert!(values.iter().any(|v| v == id), "{id} summarised");
        }
        assert!(values.len() <= MAX_VALUES);
        for id in ["test_fire", "ground_test", "network"] {
            let (_, values) = pick(&view(id));
            assert!(!values.is_empty(), "{id} has key values");
        }
    }

    #[test]
    fn a_topology_without_priorities_summarises_its_limits_then_its_states() {
        let mut t = view("flight");
        for r in &mut t.readings {
            r.priority = None;
        }
        let (links, values) = pick(&t);
        assert_eq!(links.len(), 4);
        assert_eq!(values[0], "tank_pt", "a warning limit comes first");
        assert!(values.iter().any(|v| v == "flight_state"));
        assert!(!values.iter().any(|v| v == "provenance" || v == "fill_link"));
        assert!(values.len() <= MAX_VALUES);
    }
}

use super::super::topology;
use super::*;
use std::collections::HashMap;

/// Fake station: telemetry by (type, index) with an age, controls, boards.
#[derive(Default)]
pub(crate) struct Fake {
    pub telemetry: HashMap<(String, usize), (f32, i64)>,
    pub controls: HashMap<String, ControlView>,
    pub boards: HashMap<String, i64>,
    pub statuses: HashMap<String, String>,
    /// `link:<id>`: state, summary and current age.
    pub links: HashMap<String, (Health, String, Option<i64>)>,
    pub igt: bool,
    pub over_range:
        HashMap<(String, usize), (crate::telemetry_dashboard::over_range::OverRange, i64)>,
}
impl Fake {
    pub fn set(&mut self, data_type: &str, index: usize, value: f32, age_ms: i64) -> &mut Self {
        self.telemetry
            .insert((data_type.into(), index), (value, age_ms));
        self
    }
    /// VALVE_STATE: [pilot, vent, dump, igniter, nitrogen, nitrous, retracted].
    pub fn valves(&mut self, states: [f32; 7], age_ms: i64) -> &mut Self {
        for (index, value) in states.into_iter().enumerate() {
            self.set("VALVE_STATE", index, value, age_ms);
        }
        self
    }
}
impl Inputs for Fake {
    fn telemetry(&self, data_type: &str, _sender: Option<&str>, index: usize) -> Option<Observed> {
        if let Some((state, age)) = self.over_range.get(&(data_type.to_string(), index)) {
            return Some(Observed {
                value: Value::OverRange(*state),
                age_ms: Some(*age),
            });
        }
        self.telemetry
            .get(&(data_type.to_string(), index))
            .map(|(v, age)| Observed {
                value: Value::Num(*v),
                age_ms: Some(*age),
            })
    }
    fn control(&self, cmd: &str) -> Option<ControlView> {
        self.controls.get(cmd).copied()
    }
    fn board(&self, sender: &str) -> Option<Observed> {
        self.boards.get(sender).map(|age| Observed {
            value: Value::Bool(true),
            age_ms: Some(*age),
        })
    }
    fn status(&self, key: &str) -> Option<Observed> {
        if let Some((state, summary, age_ms)) =
            key.strip_prefix("link:").and_then(|id| self.links.get(id))
        {
            return Some(Observed {
                value: Value::Health(*state, summary.clone()),
                age_ms: *age_ms,
            });
        }
        self.statuses.get(key).map(|t| Observed {
            value: Value::Text(t.clone()),
            age_ms: None,
        })
    }
    fn igt(&self) -> bool {
        self.igt
    }
}

/// The flight view (normal, HITL, testing): the fill system and the vehicle.
pub(crate) fn fill() -> Topology {
    topology::parse(topology::bundled_text("flight")).unwrap()
}

/// The three station-mode views; each carries the whole fill system.
pub(crate) fn mode_views() -> Vec<Topology> {
    ["flight", "test_fire", "ground_test"]
        .iter()
        .map(|id| topology::parse(topology::bundled_text(id)).unwrap())
        .collect()
}

const PILOT: usize = 0;
const VENT: usize = 1;
const N2: usize = 4;

#[test]
fn open_path_with_a_differential_flows_and_a_closed_valve_blocks() {
    for topology in mode_views() {
        open_path_flows_in(&topology);
    }
}

fn open_path_flows_in(topology: &Topology) {
    let topology = topology.clone();
    let mut fake = Fake::default();
    // Nitrogen open, QD connected (not retracted), tank at 200 psi below
    // the 1000 psi regulator set point.
    fake.valves([0., 0., 0., 0., 1., 0., 0.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        200.0,
        100,
    );
    let state = derive(&topology, &fake);
    assert_eq!(state.valves["nitrogen"], ValveState::Open);
    assert_eq!(state.edges["n2_branch"].flow, Flow::Flowing);
    assert_eq!(state.edges["fill_line"].flow, Flow::Flowing);
    assert_eq!(state.edges["fill_line"].fluids, vec!["n2".to_string()]);
    assert_eq!(
        state.edges["n2_supply"].flow,
        Flow::Flowing,
        "the bottle stub follows its branch"
    );
    assert_eq!(state.edges["n2o_branch"].flow, Flow::Blocked);
    assert_eq!(state.edges["vent_line"].flow, Flow::Blocked);

    // Closing nitrogen blocks the whole supply path.
    fake.set("VALVE_STATE", N2, 0.0, 100);
    let state = derive(&topology, &fake);
    assert_eq!(state.edges["n2_branch"].flow, Flow::Blocked);
    assert_eq!(state.edges["fill_line"].flow, Flow::Blocked);
    assert!(state.edges["fill_line"].fluids.is_empty());
}

#[test]
fn open_path_without_a_differential_is_static_not_flowing() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 1., 0., 0.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        998.0,
        100,
    );
    assert_eq!(
        derive(&topology, &fake).edges["n2_branch"].flow,
        Flow::Static
    );
    // Vent open to the atmosphere at 500 psi: flowing vapour.
    fake.set("VALVE_STATE", VENT, 1.0, 100)
        .set("PRESSURE_TRANSDUCER_CALIBRATED", 0, 500.0, 100);
    let state = derive(&topology, &fake);
    assert_eq!(state.edges["vent_line"].flow, Flow::Flowing);
    // An empty tank at ambient venting: no differential.
    fake.set("PRESSURE_TRANSDUCER_CALIBRATED", 0, 1.0, 100);
    assert_eq!(
        derive(&topology, &fake).edges["vent_line"].flow,
        Flow::Static
    );
}

#[test]
fn retracted_qd_blocks_the_fill_line_even_with_supply_open() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 1., 0., 1.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        200.0,
        100,
    );
    let state = derive(&topology, &fake);
    assert_eq!(state.valves["qd"], ValveState::Closed);
    assert_eq!(state.edges["n2_branch"].flow, Flow::Blocked);
    assert_eq!(state.edges["fill_line"].flow, Flow::Blocked);
}

#[test]
fn stale_data_greys_out_with_its_age_and_never_animates() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 1., 0., 0.], 9_000).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        200.0,
        100,
    );
    let state = derive(&topology, &fake);
    assert_eq!(
        state.valves["nitrogen"],
        ValveState::Stale {
            was_open: true,
            age_ms: 9_000
        }
    );
    assert_eq!(state.edges["n2_branch"].flow, Flow::Unknown);
    assert_eq!(state.edges["fill_line"].flow, Flow::Unknown);
    // A stale tank PT makes the differential unknown.
    fake.valves([0., 0., 0., 0., 1., 0., 0.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        200.0,
        12_000,
    );
    let state = derive(&topology, &fake);
    assert_eq!(state.edges["n2_branch"].flow, Flow::Unknown);
    let pt = &state.readings["tank_pt"];
    // The shared sensor rule: no data, the last value only after it.
    assert!(pt.stale && pt.text == "No data · last 200 psi", "{pt:?}");
    assert_eq!(format_age(pt.age_ms.unwrap()), "12 s");
    // Never reported: unknown valves and a missing reading.
    let state = derive(&topology, &Fake::default());
    assert_eq!(state.valves["vent"], ValveState::Unknown);
    assert!(state.readings["tank_pt"].missing);
    assert_eq!(state.edges["vent_line"].flow, Flow::Unknown);
}

#[test]
fn commanded_but_unconfirmed_is_pending() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 0., 0., 0.], 100);
    fake.controls.insert(
        "Pilot".into(),
        ControlView {
            actuated: Some(false),
            requested: Some(true),
            running: false,
        },
    );
    let state = derive(&topology, &fake);
    assert_eq!(
        state.valves["main"],
        ValveState::Pending {
            to_open: true,
            from: Some(false)
        }
    );
    assert_eq!(
        state.edges["feed_line"].flow,
        Flow::Blocked,
        "a pending open is still closed"
    );
    // Confirmation arrives: open.
    fake.set("VALVE_STATE", PILOT, 1.0, 50);
    assert_eq!(derive(&topology, &fake).valves["main"], ValveState::Open);
    // A running QD retraction shows the QD pending towards disconnected.
    fake.controls.insert(
        "RetractPlumbing".into(),
        ControlView {
            actuated: Some(false),
            requested: None,
            running: true,
        },
    );
    assert_eq!(
        derive(&topology, &fake).valves["qd"],
        ValveState::Pending {
            to_open: false,
            from: Some(true)
        }
    );
    // RetractPlumbing requested=true is the QD's closed position.
    fake.controls.insert(
        "RetractPlumbing".into(),
        ControlView {
            actuated: Some(false),
            requested: Some(true),
            running: false,
        },
    );
    assert_eq!(
        derive(&topology, &fake).valves["qd"],
        ValveState::Pending {
            to_open: false,
            from: Some(true)
        }
    );
}

#[test]
fn both_supplies_flowing_merge_into_one_line_with_both_fluids() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 1., 1., 0.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        300.0,
        100,
    );
    let state = derive(&topology, &fake);
    assert_eq!(state.edges["fill_line"].flow, Flow::Flowing);
    assert_eq!(
        state.edges["fill_line"].fluids,
        vec!["n2".to_string(), "n2o_liquid".to_string()]
    );
}

#[test]
fn chamber_without_a_pt_reading_is_assumed_ambient() {
    // The flight view has no chamber PT at all: always ambient.
    let mut fake = Fake::default();
    fake.valves([1., 0., 0., 0., 0., 0., 0.], 100)
        .set("PRESSURE_TRANSDUCER_CALIBRATED", 0, 700.0, 100)
        .set("COMBUSTION_CHAMBER_PRESSURE", 0, 699.0, 100);
    let state = derive(&fill(), &fake);
    assert!(state.nodes["chamber"].pressure.assumed);
    assert_eq!(state.edges["feed_line"].flow, Flow::Flowing);
    let topology = topology::parse(topology::bundled_text("test_fire")).unwrap();
    let mut fake = Fake::default();
    fake.valves([1., 0., 0., 0., 0., 0., 0.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        700.0,
        100,
    );
    let state = derive(&topology, &fake);
    assert!(state.nodes["chamber"].pressure.assumed);
    assert_eq!(state.edges["feed_line"].flow, Flow::Flowing);
    fake.set("COMBUSTION_CHAMBER_PRESSURE", 0, 699.0, 100);
    assert_eq!(
        derive(&topology, &fake).edges["feed_line"].flow,
        Flow::Static
    );
}

#[test]
fn readings_format_warn_and_igt_visibility() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.set("PRESSURE_TRANSDUCER_CALIBRATED", 0, 900.0, 10);
    let state = derive(&topology, &fake);
    assert!(
        state.readings["tank_pt"].warn,
        "at or above the 850 psi relief"
    );
    assert!(visible(Some(When::Igt), true) && !visible(Some(When::Igt), false));
    assert!(visible(Some(When::NotIgt), false) && visible(None, true));
}

#[test]
fn links_follow_board_freshness() {
    let topology = fill();
    let mut fake = Fake::default();
    fake.boards.insert("FC".into(), 500);
    fake.boards.insert("PB".into(), 60_000);
    let state = derive(&topology, &fake);
    let fc = topology
        .edges
        .iter()
        .find(|e| e.health.as_ref().and_then(|h| h.board.as_deref()) == Some("FC"))
        .unwrap();
    let pb = topology
        .edges
        .iter()
        .find(|e| e.health.as_ref().and_then(|h| h.board.as_deref()) == Some("PB"))
        .unwrap();
    assert_eq!(state.edges[&fc.id].link, Some(Link::Up));
    assert_eq!(state.edges[&pb.id].link, Some(Link::Down));
    assert_eq!(state.edges[&pb.id].flow, Flow::Unknown);
}

/// One view per mode keeps each system's own staleness: the fill boards
/// at 5 s, the AV bay's radio data at 10 s (binding `stale_ms`).
#[test]
fn the_flight_view_keeps_the_av_bay_radio_staleness() {
    let topology = fill();
    let mut fake = Fake::default();
    for board in ["FC", "VB"] {
        fake.boards.insert(board.into(), 7_000);
    }
    fake.set("BATTERY_CURRENT", 0, 0.8, 7_000).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        300.0,
        7_000,
    );
    let state = derive(&topology, &fake);
    assert_eq!(
        state.nodes["fc"].online,
        Some(Link::Up),
        "AV bay: fresh for 10 s"
    );
    assert_eq!(
        state.nodes["vb"].online,
        Some(Link::Down),
        "fill: stale after 5 s"
    );
    assert!(!state.readings["pb_i"].stale && state.readings["tank_pt"].stale);
    fake.boards.insert("FC".into(), 11_000);
    assert_eq!(
        derive(&topology, &fake).nodes["fc"].online,
        Some(Link::Down)
    );
}

/// The station's link health drives the link readings, the links and the
/// RRLS node: fresh links are up, a lost one is critical with its age, an
/// idle relay is neither up nor down. The station's limits apply, not the
/// topology's `stale_ms`.
#[test]
fn link_health_drives_the_station_links() {
    let topology = fill();
    let mut fake = Fake::default();
    let mut link = |id: &str, state: Health, summary: &str, age: Option<i64>| {
        fake.links.insert(id.into(), (state, summary.into(), age));
    };
    link("fill", Health::Fresh, "4/4 boards", Some(9_000));
    link("av_bay", Health::Stale, "0/3 boards", Some(4_200));
    link("rrls", Health::Lost, "not heard", Some(20_000));
    link("rrls_relay", Health::Idle, "standby", None);
    let state = derive(&topology, &fake);
    let fill = &state.readings["fill_link"];
    assert_eq!(fill.text, "Fresh · 4/4 boards");
    assert!(
        !fill.stale && !fill.lost,
        "the station's limits, not stale_ms"
    );
    assert_eq!(state.edges["gs_fill"].link, Some(Link::Up));
    let av = &state.readings["av_bay_link"];
    assert_eq!(
        (av.text.as_str(), av.stale, av.lost),
        ("Stale · 0/3 boards", true, false)
    );
    let rrls = &state.readings["rrls_link"];
    assert_eq!(
        (rrls.text.as_str(), rrls.stale, rrls.lost),
        ("Lost · not heard", false, true)
    );
    assert_eq!(state.nodes["rrls"].online, Some(Link::Down));
    assert_eq!(state.nodes["rrls"].age_ms, Some(20_000));
    assert_eq!(state.edges["gs_rrls"].link, Some(Link::Down));
    assert_eq!(state.readings["rrls_relay"].text, "standby");
    assert_eq!(state.edges["rf_rrls"].link, Some(Link::Unknown));

    let shown = super::super::shown::Shown::new(&topology, &state);
    let rrls = shown.readings["rrls_link"].clone().unwrap();
    assert!(rrls.class.contains(" lost"), "{}", rrls.class);
    assert_eq!(rrls.value, "Lost · not heard · 20 s ago");
    assert_eq!(
        shown.readings["fill_link"].clone().unwrap().value,
        "Fresh · 4/4 boards",
        "a fresh link shows no age, so it does not change every second"
    );

    fake.links.clear();
    let state = derive(&topology, &fake);
    assert!(state.readings["fill_link"].missing, "an older station");
    assert_eq!(state.edges["gs_fill"].link, Some(Link::Unknown));
}

#[test]
fn health_text_names_the_state_and_the_station_summary() {
    assert_eq!(
        health_text(Health::Fresh, "3/3 boards · direct"),
        "Fresh · 3/3 boards · direct"
    );
    assert_eq!(health_text(Health::Lost, ""), "Lost");
    assert_eq!(health_text(Health::Idle, "standby"), "standby");
    assert_eq!(health_text(Health::Unknown, ""), "Unknown");
    assert!(status_key_known("link:fill") && !status_key_known("link:"));
}

/// Between messages the client ages a link itself: a link the station
/// called fresh turns stale and then lost when no newer message arrives.
#[test]
fn a_link_ages_between_station_messages() {
    use crate::telemetry_dashboard::types::NetworkLinkHealth;
    let link: NetworkLinkHealth = serde_json::from_value(serde_json::json!({
        "id": "fill", "state": "fresh", "age_ms": 500,
        "stale_after_ms": 3000, "lost_after_ms": 12000, "summary": "4/4 boards"
    }))
    .unwrap();
    let at = |elapsed: i64| link.current_state(link.received_mono_ms + elapsed);
    assert_eq!(at(0), Health::Fresh);
    assert_eq!(at(2_600), Health::Stale);
    assert_eq!(at(11_600), Health::Lost);
    let relay: NetworkLinkHealth = serde_json::from_value(serde_json::json!({
        "id": "rrls_relay", "state": "idle", "summary": "standby"
    }))
    .unwrap();
    assert_eq!(
        relay.current_state(relay.received_mono_ms + 60_000),
        Health::Idle
    );
    let future: NetworkLinkHealth =
        serde_json::from_value(serde_json::json!({"id": "x", "state": "degraded"})).unwrap();
    assert_eq!(
        future.state,
        Health::Unknown,
        "an unknown state from a newer station"
    );
}

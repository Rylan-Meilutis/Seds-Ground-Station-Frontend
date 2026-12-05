//! The diagrams render in a native VirtualDom with derived state: valve
//! classes, flow animation, stale ages, the IGT-only rocket body, and each
//! station mode's combined view with its own instruments.
use super::derive::tests::Fake;
use super::derive::{ControlView, derive};
use super::topology::{self, Topology};
use super::*;
use crate::telemetry_dashboard::layout::ThemeConfig;

/// Hands the harness's store to the test (equal only to itself).
#[derive(Clone, Default)]
struct Slot(std::rc::Rc<std::cell::RefCell<Option<shown::LiveStore>>>);

impl PartialEq for Slot {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Props, Clone, PartialEq)]
struct HarnessProps {
    topology: Topology,
    state: derive::DiagramState,
    #[props(default)]
    theme: ThemeConfig,
    #[props(default)]
    slot: Slot,
}

#[allow(non_snake_case)]
fn Harness(props: HarnessProps) -> Element {
    let vars = render::theme_vars(&props.theme);
    let store = shown::use_static_store(&props.topology, &props.state, "Live");
    *props.slot.0.borrow_mut() = Some(store.clone());
    rsx! {
        div { style: "{vars}",
            DiagramPanel { topology: props.topology, store, program: false }
        }
    }
}

fn view(id: &str) -> Topology {
    topology::bundled_view(id)
}

fn render(topology: Topology, fake: &Fake) -> String {
    let state = derive(&topology, fake);
    let mut dom = VirtualDom::new_with_props(
        Harness,
        HarnessProps {
            topology,
            state,
            theme: ThemeConfig::default(),
            slot: Slot::default(),
        },
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn element<'a>(html: &'a str, attr: &str) -> &'a str {
    let at = html
        .find(attr)
        .unwrap_or_else(|| panic!("{attr} not rendered"));
    let start = html[..at].rfind('<').unwrap();
    &html[start..html[at..].find('>').map(|e| at + e).unwrap()]
}

#[test]
fn fill_diagram_renders_valves_flow_and_readings() {
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 1., 0., 0.], 100).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        200.0,
        100,
    );
    fake.controls.insert(
        "Dump".into(),
        ControlView {
            actuated: Some(false),
            requested: Some(true),
            running: false,
        },
    );
    let html = render(view("flight"), &fake);
    assert!(html.contains("data-diagram=\"flight\""));
    assert!(element(&html, "data-valve=\"nitrogen\"").contains("state-open"));
    assert!(element(&html, "data-valve=\"vent\"").contains("state-closed"));
    assert!(element(&html, "data-valve=\"dump\"").contains("state-pending"));
    assert!(html.contains("→ OPEN (pending)"));
    assert!(element(&html, "data-valve=\"n2_bottle_valve\"").contains("state-manual"));
    assert!(element(&html, "data-edge=\"fill_line\"").contains("data-flow=\"flowing\""));
    assert!(element(&html, "data-edge=\"vent_line\"").contains("data-flow=\"blocked\""));
    assert!(html.contains("pid-flow on"), "a flowing line animates");
    assert!(html.contains("200 psi"));
    assert!(html.contains("Nitrogen gas"), "legend lists the fluids");
}

#[test]
fn stale_values_grey_out_with_their_age() {
    let mut fake = Fake::default();
    fake.valves([0., 0., 0., 0., 1., 0., 0.], 7_000).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        200.0,
        7_000,
    );
    let html = render(view("test_fire"), &fake);
    assert!(element(&html, "data-valve=\"nitrogen\"").contains("state-stale"));
    assert!(html.contains("stale 7 s (was open)"));
    assert!(element(&html, "data-reading=\"tank_pt\"").contains("stale"));
    assert!(html.contains("200 psi · 7 s ago"));
    assert!(
        !html.contains("pid-flow on"),
        "nothing animates on stale data"
    );
}

#[test]
fn every_bundled_diagram_renders_and_the_ground_test_shows_the_vehicle_side() {
    for t in topology::bundled() {
        let id = t.id.clone();
        let html = render(t, &Fake::default());
        assert!(html.contains(&format!("data-diagram=\"{id}\"")), "{id}");
    }
    // The rocket and its AV bay in and out of a ground test; SIMULATED
    // only while one runs (the station's IGT flag).
    let stand = view("ground_test");
    let vehicle = [
        "data-node=\"fc\"",
        "data-node=\"imu\"",
        "data-node=\"baro\"",
        "data-node=\"gps\"",
        "data-node=\"drogue\"",
        "data-node=\"pb\"",
        "data-node=\"rf\"",
        "data-reading=\"estimator\"",
        "data-reading=\"pyro_main\"",
    ];
    let html = render(stand.clone(), &Fake::default());
    assert!(html.contains("Rocket on the ground"));
    assert!(
        !html.contains("(FC replaying: SIMULATED)") && !html.contains("replayed flight: SIMULATED")
    );
    for needle in vehicle {
        assert!(html.contains(needle), "outside IGT: {needle}");
    }
    let mut fake = Fake::default();
    fake.igt = true;
    let html = render(stand, &fake);
    assert!(html.contains("Rocket on the ground (FC replaying: SIMULATED)"));
    assert!(html.contains("FC flying a replayed flight: SIMULATED"));
    for needle in vehicle {
        assert!(html.contains(needle), "in IGT: {needle}");
    }
}

#[test]
fn each_view_is_cropped_to_what_it_draws_and_keeps_a_readable_floor() {
    // The test fire view has no rocket column; the ground test draws it in
    // and out of a ground test.
    let [_, _, w_tf, _] = render::content_box(&view("test_fire"), false);
    assert!(w_tf <= 1400.0, "{w_tf}");
    let stand = view("ground_test");
    let [_, _, w, h] = render::content_box(&stand, false);
    let [_, _, w_igt, h_igt] = render::content_box(&stand, true);
    assert!(w > 1800.0 && w == w_igt && h == h_igt, "{w} {w_igt}");
    let html = render(stand.clone(), &Fake::default());
    assert!(
        html.contains(&format!("view_box=\"8 0 {w} {h}\""))
            || html.contains(&format!("viewBox=\"8 0 {w} {h}\"")),
        "the SVG draws the cropped box"
    );
    assert!(html.contains(&format!(
        "--pid-readable-h:{}px",
        (h * render::READABLE_SCALE).round()
    )));
    // Full screen's floor: below it the diagram pans instead of shrinking.
    assert!(html.contains(&format!(
        "--pid-fit-min-w:{}px;--pid-fit-min-h:{}px",
        (w * render::FIT_MIN_SCALE).round(),
        (h * render::FIT_MIN_SCALE).round()
    )));
    for t in topology::bundled() {
        let id = t.id.as_str();
        for igt in [false, true] {
            let [x, y, w, h] = render::content_box(&t, igt);
            let [vx, vy, vw, vh] = t.view_box;
            assert!(
                x >= vx && y >= vy && x + w <= vx + vw && y + h <= vy + vh,
                "{id}: inside its view box"
            );
            // Every visible frame stays whole.
            for f in t.frames.iter().filter(|f| derive::visible(f.when, igt)) {
                assert!(
                    f.x >= x && f.y >= y && f.x + f.w <= x + w && f.y + f.h <= y + h,
                    "{id}: frame {}",
                    f.id
                );
            }
        }
    }
    // The flight view fits a 1,280 px window's panel at a readable scale.
    let [_, _, w, _] = render::content_box(&view("flight"), false);
    assert!(w <= 1400.0, "{w}");
}

#[derive(Props, Clone, PartialEq)]
struct SvgProps {
    topology: Topology,
    state: derive::DiagramState,
    vehicle: Option<crate::telemetry_dashboard::vehicle_geometry::Geometry>,
}

#[allow(non_snake_case)]
fn SvgHarness(props: SvgProps) -> Element {
    let store = shown::use_static_store(&props.topology, &props.state, "Live");
    rsx! { render::DiagramSvg { topology: props.topology, store, vehicle: props.vehicle } }
}

fn render_with_vehicle(
    topology: Topology,
    fake: &Fake,
    vehicle: Option<crate::telemetry_dashboard::vehicle_geometry::Geometry>,
) -> String {
    let state = derive(&topology, fake);
    let mut dom = VirtualDom::new_with_props(
        SvgHarness,
        SvgProps {
            topology,
            state,
            vehicle,
        },
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

/// The IGT and AV-bay views draw the station's vehicle (vehicle_geometry.rs),
/// else the generic rocket; the station's is SWEET_V6 from its .ork.
#[test]
fn igt_and_av_bay_draw_the_station_vehicle_to_scale() {
    use crate::telemetry_dashboard::vehicle_geometry::{parse, tests::station_example};
    let station = parse(&station_example()).unwrap();
    let mut fake = Fake::default();
    fake.igt = true;
    let stand = view("ground_test");
    let html = render_with_vehicle(stand.clone(), &fake, Some(station.clone()));
    let vehicle = element(&html, "data-vehicle=\"rocket\"");
    assert!(
        vehicle.contains("data-vehicle-source=\"default\""),
        "{vehicle}"
    );
    assert!(html.contains("SWEET_V6: 4.39 m (14.4 ft) by 156 mm (6.2 in), to scale"));
    assert!(element(&html, "data-role=\"avionics\"").contains("highlight"));
    assert!(
        html.contains("pid-vehicle-separation"),
        "the recovery separation is marked"
    );
    // Not in IGT: the same rocket, its frame not labelled SIMULATED.
    let idle = render_with_vehicle(stand.clone(), &Fake::default(), Some(station.clone()));
    assert!(
        element(&idle, "data-vehicle=\"rocket_idle\"").contains("data-vehicle-source=\"default\"")
    );
    assert!(!idle.contains("(FC replaying: SIMULATED)"));
    // Without station data the generic rocket is drawn.
    let generic = render_with_vehicle(stand, &fake, None);
    assert!(
        element(&generic, "data-vehicle=\"rocket\"").contains("data-vehicle-source=\"generic\"")
    );
    let av = render_with_vehicle(view("flight"), &Fake::default(), Some(station));
    assert!(av.contains("data-vehicle=\"rocket\""));
    assert!(element(&av, "data-role=\"recovery\"").contains("highlight"));
}

#[test]
fn av_bay_links_show_down_boards_with_their_age() {
    let mut fake = Fake::default();
    fake.boards.insert("FC".into(), 200);
    fake.boards.insert("PB".into(), 45_000);
    let html = render(view("flight"), &fake);
    assert!(element(&html, "data-node=\"fc\"").contains("online-up"));
    assert!(element(&html, "data-node=\"pb\"").contains("online-down"));
    assert!(html.contains("not heard for 45 s"));
    assert!(
        html.contains("not reported by the FC"),
        "pyro continuity is never invented"
    );
}

/// Writes each diagram with a representative state as standalone HTML for a
/// headless screenshot: `GS26_DIAGRAM_DUMP=/dir cargo test ... -- --ignored dump_`.
#[test]
#[ignore]
fn dump_diagrams_for_screenshots() {
    let Ok(dir) = std::env::var("GS26_DIAGRAM_DUMP") else {
        return;
    };
    let mut fake = Fake::default();
    // Mid fill: nitrous and vent open, QD connected, 520 psi, 61 %.
    fake.valves([0., 1., 0., 0., 0., 1., 0.], 120)
        .set("PRESSURE_TRANSDUCER_CALIBRATED", 0, 520.0, 40)
        .set("LOADCELL_50_WEIGHT_KG", 0, 4.87, 60)
        .set("LOADCELL_FILL_PERCENT", 0, 61.0, 60)
        .set("LOADCELL_WEIGHT_KG", 0, 0.4, 60)
        .set("IGNITER_SENSE_SIGNAL", 1, 0.02, 300)
        .set("COMBUSTION_CHAMBER_PT_INSTALLED", 0, 1.0, 100)
        .set("COMBUSTION_CHAMBER_PRESSURE", 0, 1.0, 100)
        .set("BATTERY_VOLTAGE", 0, 15.4, 700)
        .set("DAQ_ADC_TEMPERATURE", 0, 28.4, 900)
        .set("ACCEL_DATA", 0, 0.1, 400)
        .set("ACCEL_DATA", 1, -0.2, 400)
        .set("ACCEL_DATA", 2, 9.79, 400)
        .set("GYRO_DATA", 0, 0.3, 400)
        .set("GYRO_DATA", 1, -0.1, 400)
        .set("GYRO_DATA", 2, 0.0, 400)
        .set("BAROMETER_DATA", 0, 1.2, 400)
        .set("BAROMETER_DATA", 1, 908.4, 400)
        .set("BAROMETER_DATA", 2, 21.5, 400)
        .set("BATTERY_CURRENT", 0, 0.82, 700)
        .set("GPS_SATELLITE_NUMBER", 0, 9.0, 800)
        .set("GPS_STATUS", 0, 3.0, 800);
    fake.controls.insert(
        "Dump".into(),
        ControlView {
            actuated: Some(false),
            requested: Some(true),
            running: false,
        },
    );
    for b in ["AB", "VB", "DAQ", "GB", "FC", "RF"] {
        fake.boards.insert(b.into(), 300);
    }
    fake.boards.insert("PB".into(), 41_000);
    for (k, v) in [
        ("fill_phase", "Nitrous fill"),
        ("flight_state", "Fill"),
        ("fc_phase", "Pad"),
        ("estimator", "FC estimator: not running"),
        ("provenance", "Live"),
        ("pyro_drogue", "Safe (FC arms after Launch)"),
        ("pyro_main", "Safe (FC arms after Launch)"),
        ("fc_sd", "Ready"),
    ] {
        fake.statuses.insert(k.into(), v.into());
    }
    let css = format!("{}{}", render::CSS, PAGE_CSS);
    for (theme_name, theme) in [
        ("dark", ThemeConfig::default()),
        ("light", {
            let mut t = ThemeConfig::default();
            t.app_background = "#f6f7f9".into();
            t.panel_background = "#ffffff".into();
            t.panel_background_alt = "#eef1f5".into();
            t.text_primary = "#0b0b0b".into();
            t.text_muted = "#5b6470".into();
            t.border = "#c9d0d8".into();
            t.border_strong = "#8a96a3".into();
            t
        }),
    ] {
        for topology in topology::bundled() {
            let id = topology.id.clone();
            fake.igt = id == "ground_test";
            let state = derive(&topology, &fake);
            let mut dom = VirtualDom::new_with_props(
                Harness,
                HarnessProps {
                    topology,
                    state,
                    theme: theme.clone(),
                    slot: Slot::default(),
                },
            );
            dom.rebuild_in_place();
            let body = dioxus::ssr::render(&dom);
            let vars = render::theme_vars(&theme);
            let html = format!(
                "<!doctype html><meta charset=utf-8><style>body{{margin:0;background:{};color:{};font-family:system-ui,sans-serif}}{css}</style><div class=gs26-pid-page style=\"{vars}height:auto\">{body}</div>",
                theme.app_background, theme.text_primary
            );
            std::fs::write(format!("{dir}/{id}-{theme_name}.html"), html).unwrap();
        }
    }
}

#[test]
fn over_range_readings_show_ovr_never_a_number() {
    use crate::telemetry_dashboard::over_range::OverRange;
    let mut fake = Fake::default();
    fake.set("LOADCELL_50_WEIGHT_KG", 0, 12.5, 100);
    fake.over_range
        .insert(("LOADCELL_WEIGHT_KG".into(), 0), (OverRange::High, 100));
    fake.over_range.insert(
        ("COMBUSTION_CHAMBER_PRESSURE".into(), 0),
        (OverRange::Low, 100),
    );
    let html = render(view("test_fire"), &fake);
    let kg1000 = element(&html, "data-reading=\"kg1000_kg\"");
    assert!(kg1000.contains("over-range"), "{kg1000}");
    // The scaled thrust reading is OVR too, not OVR × g or a number.
    assert!(element(&html, "data-reading=\"thrust\"").contains("over-range"));
    assert!(element(&html, "data-reading=\"chamber_pt\"").contains("over-range"));
    assert!(html.contains("ADC over range: reading is not valid"));
    assert!(html.contains("ADC over range (below −full scale): reading is not valid"));
    assert!(html.contains("−OVR"));
    assert!(
        !html.contains("OVR kg") && !html.contains("OVR N"),
        "no unit after OVR"
    );
    // A channel that is not over range keeps its number.
    assert!(html.contains("12.50 kg"));
    assert!(!element(&html, "data-reading=\"kg50_kg\"").contains("over-range"));
}

fn ids(t: &Topology) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    out.extend(t.nodes.iter().map(|n| n.id.clone()));
    out.extend(t.valves.iter().map(|v| v.id.clone()));
    out.extend(t.edges.iter().map(|e| e.id.clone()));
    out.extend(t.readings.iter().map(|r| r.id.clone()));
    out
}

fn reading_types(t: &Topology) -> std::collections::BTreeSet<String> {
    t.readings
        .iter()
        .chain(std::iter::empty())
        .filter_map(|r| r.value.telemetry.clone())
        .collect()
}

/// One view per mode, each with the whole fill system. Test fire: the motor
/// on the stand with the KG50, KG1000 and chamber PT, and no AV bay. Flight:
/// the KG50 under the motor and the vehicle's AV bay, no KG1000 or chamber
/// PT. The ground test: the stand, and the rocket only during the test.
#[test]
fn each_mode_view_draws_its_own_system() {
    let flight = view("flight");
    let test_fire = view("test_fire");
    let ground = view("ground_test");
    // The fill system is in every mode view, element for element.
    let fill_elements = [
        "n2_bottle",
        "n2_reg",
        "n2o_bottle",
        "n2o_reg",
        "manifold",
        "tank",
        "atm_vent",
        "atm_dump",
        "chamber",
        "ab",
        "gw",
        "daq",
        "vb",
        "n2_bottle_valve",
        "nitrogen",
        "n2o_bottle_valve",
        "nitrous",
        "qd",
        "vent",
        "dump",
        "main",
        "n2_supply",
        "n2_branch",
        "n2o_supply",
        "n2o_branch",
        "fill_line",
        "vent_line",
        "dump_line",
        "feed_line",
        "fill_phase",
        "flight_state",
        "relief",
        "tank_pt",
        "fill_mass",
        "fill_pct",
        "igniter",
        "igniter_sense",
        "igniter_current",
        "fill_battery",
        "daq_temp",
        "vb_battery",
    ];
    for t in [&flight, &test_fire, &ground] {
        let have = ids(t);
        for id in fill_elements {
            assert!(have.contains(id), "{}: missing {id}", t.id);
        }
        assert!(
            t.valves
                .iter()
                .map(|v| (&v.id, &v.state, &v.command))
                .eq(flight.valves.iter().map(|v| (&v.id, &v.state, &v.command))),
            "{}: same valves",
            t.id
        );
    }
    // Test fire: KG50 + KG1000 + chamber PT; no AV bay.
    let tf = ids(&test_fire);
    for id in [
        "kg50",
        "kg1000",
        "kg50_kg",
        "kg1000_kg",
        "thrust",
        "chamber_pt",
        "chamber_installed",
    ] {
        assert!(tf.contains(id), "test fire: {id}");
    }
    for id in ["fc", "pb", "rf", "av_can", "rf_gs", "pyro_drogue"] {
        assert!(!tf.contains(id), "test fire has no AV bay: {id}");
    }
    let types = reading_types(&test_fire);
    assert!(
        types.contains("LOADCELL_WEIGHT_KG")
            && types.contains("LOADCELL_50_WEIGHT_KG")
            && types.contains("COMBUSTION_CHAMBER_PRESSURE")
    );
    // Flight: the KG50 under the motor, the AV bay; no KG1000, no chamber PT.
    let fl = ids(&flight);
    for id in [
        "kg50",
        "motor_kg50",
        "fc",
        "pb",
        "rf",
        "av_can",
        "rf_gs",
        "rf_rrls",
        "pyro_drogue",
        "pyro_main",
        "gps_sats",
        "rssi",
    ] {
        assert!(fl.contains(id), "flight: {id}");
    }
    for id in [
        "kg1000",
        "kg1000_kg",
        "thrust",
        "chamber_pt",
        "chamber_installed",
    ] {
        assert!(!fl.contains(id), "flight: no {id}");
    }
    let types = reading_types(&flight);
    assert!(
        !types.contains("LOADCELL_WEIGHT_KG") && !types.contains("COMBUSTION_CHAMBER_PRESSURE")
    );
    assert!(
        flight
            .nodes
            .iter()
            .find(|n| n.id == "chamber")
            .unwrap()
            .pressure
            .is_none(),
        "no chamber PT in flight"
    );
    // The ground test: the stand's instruments, the flight view's vehicle
    // side and the rocket body; the simulated altitude only while the
    // ground test runs.
    let gt = ids(&ground);
    for id in tf.iter() {
        assert!(gt.contains(id), "ground test keeps the stand: {id}");
    }
    for id in [
        "fc", "imu", "baro", "gps", "drogue", "pb", "rf", "av_can", "gs",
    ] {
        assert!(
            gt.contains(id) && fl.contains(id),
            "ground test has the vehicle: {id}"
        );
    }
    let mut fake = Fake::default();
    let html = render(ground.clone(), &fake);
    assert!(html.contains("Rocket on the ground") && html.contains("data-node=\"fc\""));
    assert!(!html.contains("data-reading=\"sim_alt\""));
    fake.igt = true;
    let html = render(ground, &fake);
    for needle in [
        "Rocket on the ground (FC replaying: SIMULATED)",
        "data-node=\"fc\"",
        "data-node=\"rf\"",
        "data-reading=\"sim_alt\"",
    ] {
        assert!(html.contains(needle), "{needle}");
    }
}

/// The instruments of each mode render live: load cells, the chamber PT, the
/// fill mass under the motor, and OVR on an over-range channel.
#[test]
fn mode_views_render_their_load_cells_and_chamber_live() {
    use crate::telemetry_dashboard::over_range::OverRange;
    let mut fake = Fake::default();
    fake.set("LOADCELL_50_WEIGHT_KG", 0, 31.25, 100)
        .set("LOADCELL_WEIGHT_KG", 0, 102.0, 100)
        .set("COMBUSTION_CHAMBER_PRESSURE", 0, 388.0, 100);
    let html = render(view("test_fire"), &fake);
    assert!(element(&html, "data-reading=\"kg50_kg\"").contains("data-reading"));
    assert!(html.contains("31.25 kg") && html.contains("102.0 kg") && html.contains("388 psig"));
    assert!(html.contains("1000 N"), "KG1000 force: 102 kg × g");
    let html = render(view("flight"), &fake);
    assert!(
        html.contains("31.25 kg"),
        "fill mass from the KG50 under the motor"
    );
    assert!(
        !html.contains("102.0 kg") && !html.contains("388 psig"),
        "no stand instruments in flight"
    );
    fake.over_range
        .insert(("LOADCELL_50_WEIGHT_KG".into(), 0), (OverRange::High, 100));
    let html = render(view("flight"), &fake);
    assert!(element(&html, "data-reading=\"fill_mass\"").contains("over-range"));
    // Stale over 5 s on the fill side.
    let mut fake = Fake::default();
    fake.set("LOADCELL_WEIGHT_KG", 0, 4.0, 8_000);
    let html = render(view("test_fire"), &fake);
    assert!(element(&html, "data-reading=\"kg1000_kg\"").contains("stale"));
}

#[derive(Props, Clone, PartialEq)]
struct FullProps {
    topology: Topology,
    state: derive::DiagramState,
    on: bool,
}

#[allow(non_snake_case)]
fn FullHarness(props: FullProps) -> Element {
    let fullscreen = Fullscreen {
        on: use_signal(|| props.on),
    };
    let store = shown::use_static_store(&props.topology, &props.state, "Live");
    rsx! { DiagramPanel { topology: props.topology, store, program: true, fullscreen, mode_view: true } }
}

/// Every view has a full-screen button; full screen covers the viewport,
/// keeps the live SVG (vector, so it stays crisp) and offers the exit.
#[test]
fn full_screen_button_and_overlay() {
    for (id, _) in topology::BUNDLED {
        let topology = view(id);
        for on in [false, true] {
            let state = derive(&topology, &Fake::default());
            let mut dom = VirtualDom::new_with_props(
                FullHarness,
                FullProps {
                    topology: topology.clone(),
                    state,
                    on,
                },
            );
            dom.rebuild_in_place();
            let html = dioxus::ssr::render(&dom);
            let panel = element(&html, "data-diagram-panel=");
            assert!(panel.contains(&format!("data-full=\"{on}\"")), "{panel}");
            assert!(
                html.contains(if on {
                    "data-fullscreen=\"exit\""
                } else {
                    "data-fullscreen=\"enter\""
                }),
                "{id} {on}"
            );
            assert!(
                html.contains(&format!("data-diagram=\"{id}\""))
                    && html.contains("station mode view")
            );
            assert_eq!(panel.contains("aria-modal=\"true\""), on);
        }
    }
    // The overlay CSS: fixed over the viewport, the SVG filling it.
    assert!(PAGE_CSS.contains(".gs26-pid-wrap[data-full=true] { position:fixed; inset:0;"));
    assert!(PAGE_CSS.contains(
        ".gs26-pid-svg > .gs26-pid { width:max(100%, var(--pid-fit-min-w, 0px)); height:max(100%, var(--pid-fit-min-h, 0px)); max-height:none; }"
    ));
    // It fills the screen: the legend goes beside the diagram when that leaves
    // it larger, decided on resize only (a ResizeObserver, no frame loop).
    assert!(PAGE_CSS.contains(".gs26-pid-wrap[data-full=true][data-legend=side]"));
    for needle in ["ResizeObserver", "ro.disconnect()", "dataset.legend"] {
        assert!(FIT_JS.contains(needle), "{needle}");
    }
    assert!(!FIT_JS.contains("requestAnimationFrame") && !FIT_JS.contains("setInterval"));
    // The script: the Fullscreen API (and Safari's prefix) when present, Esc and the platform exit report back.
    for needle in [
        "requestFullscreen",
        "webkitRequestFullscreen",
        "fullscreenchange",
        "'Escape'",
        "dioxus.send('exit')",
    ] {
        assert!(FULLSCREEN_JS.contains(needle), "{needle}");
    }
    // Without a fullscreen handle (the broadcast preview, older callers) there is no button.
    let topology = view("network");
    let html = render(topology, &Fake::default());
    assert!(!html.contains("data-fullscreen="));
}

fn mounted(topology: Topology, fake: &Fake) -> (VirtualDom, shown::LiveStore) {
    let state = derive(&topology, fake);
    let slot = Slot::default();
    let mut dom = VirtualDom::new_with_props(
        Harness,
        HarnessProps {
            topology,
            state,
            theme: ThemeConfig::default(),
            slot: slot.clone(),
        },
    );
    dom.rebuild_in_place();
    let store = slot
        .0
        .borrow()
        .clone()
        .expect("the harness hands over its store");
    (dom, store)
}

/// Applies a new derived state; returns the signals written and the DOM edits.
fn update(
    dom: &mut VirtualDom,
    store: &shown::LiveStore,
    topology: &Topology,
    fake: &Fake,
) -> (usize, Vec<dioxus::dioxus_core::Mutation>) {
    let written = dom.in_runtime(|| {
        store.apply(
            shown::Shown::new(topology, &derive(topology, fake)),
            "Live".into(),
        )
    });
    dom.process_events();
    (written, dom.render_immediate_to_vec().edits)
}

/// The SVG is built once: a new value re-renders only the element showing it
/// and reaches the DOM as one text edit. Nothing is written when what is shown
/// does not change (the same value, or a fresh value's age moving on).
#[test]
fn a_value_change_updates_only_its_element() {
    use dioxus::dioxus_core::Mutation;
    let topology = view("flight");
    let mut fake = Fake::default();
    fake.valves([0., 1., 0., 0., 0., 1., 0.], 120)
        .set("DAQ_ADC_TEMPERATURE", 0, 28.4, 100)
        .set("PRESSURE_TRANSDUCER_CALIBRATED", 0, 520.0, 40);
    let (mut dom, store) = mounted(topology.clone(), &fake);
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("28.4 °C"));

    let same = shown::Shown::new(&topology, &derive(&topology, &fake));
    assert!(
        !dom.in_runtime(|| store.differs(&same, "Live")),
        "unchanged: no frame is requested"
    );
    fake.set("DAQ_ADC_TEMPERATURE", 0, 31.0, 100);
    let next = shown::Shown::new(&topology, &derive(&topology, &fake));
    assert!(dom.in_runtime(|| store.differs(&next, "Live")));
    let (written, edits) = update(&mut dom, &store, &topology, &fake);
    assert_eq!(written, 1, "one element's shown value changed");
    assert_eq!(edits.len(), 1, "one DOM edit: {edits:?}");
    assert!(
        matches!(&edits[0], Mutation::SetText { value, .. } if value == "31.0 °C"),
        "{edits:?}"
    );
    assert!(
        element(&dioxus::ssr::render(&dom), "data-reading=\"daq_temp\"").contains("data-reading")
    );
    assert!(dioxus::ssr::render(&dom).contains("31.0 °C"));

    // The same state again, and the same values a little older: nothing.
    let (written, edits) = update(&mut dom, &store, &topology, &fake);
    assert_eq!((written, edits.len()), (0, 0));
    fake.set("DAQ_ADC_TEMPERATURE", 0, 31.0, 900).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        520.0,
        800,
    );
    let (written, edits) = update(&mut dom, &store, &topology, &fake);
    assert_eq!(
        (written, edits.len()),
        (0, 0),
        "an age under the stale limit is not shown: {edits:?}"
    );

    // The vent closing: its class and state text, and the lines it feeds; nothing rebuilt.
    fake.valves([0., 0., 0., 0., 0., 1., 0.], 120);
    let (written, edits) = update(&mut dom, &store, &topology, &fake);
    assert!(written >= 1);
    assert!(
        edits
            .iter()
            .all(|m| matches!(m, Mutation::SetText { .. } | Mutation::SetAttribute { .. })),
        "only text and attribute edits, no element created or replaced: {edits:?}"
    );
    assert!(element(&dioxus::ssr::render(&dom), "data-valve=\"vent\"").contains("state-closed"));
}

/// Hidden page: the flow animations pause (and only that attribute changes).
#[test]
fn a_hidden_page_pauses_the_animations() {
    use dioxus::dioxus_core::Mutation;
    let topology = view("flight");
    let mut fake = Fake::default();
    fake.valves([0., 1., 0., 0., 0., 1., 0.], 120).set(
        "PRESSURE_TRANSDUCER_CALIBRATED",
        0,
        520.0,
        40,
    );
    let (mut dom, store) = mounted(topology, &fake);
    assert!(dioxus::ssr::render(&dom).contains("pid-flow on"));
    dom.in_runtime(|| store.set_paused(true));
    dom.process_events();
    let edits = dom.render_immediate_to_vec().edits;
    assert!(
        matches!(
            edits.as_slice(),
            [Mutation::SetAttribute {
                name: "data-paused",
                ..
            }]
        ),
        "{edits:?}"
    );
    assert!(dioxus::ssr::render(&dom).contains("data-paused=\"true\""));
    assert!(
        render::CSS
            .contains(".gs26-pid[data-paused=true] * { animation-play-state:paused !important; }")
    );
}

#[derive(Props, Clone, PartialEq)]
struct SwitchProps {
    first: String,
    out: ViewSlot,
}

#[derive(Clone, Default)]
struct ViewSlot(std::rc::Rc<std::cell::Cell<Option<Signal<String>>>>);

impl PartialEq for ViewSlot {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

#[allow(non_snake_case)]
fn SwitchHarness(props: SwitchProps) -> Element {
    let view_id = use_signal(|| props.first.clone());
    let sources = LiveSources {
        board_status: use_signal(Vec::new),
        network_topology: use_signal(Default::default),
        flight_state: use_signal(String::new),
        rssi: use_signal(|| None),
    };
    let fullscreen = Fullscreen {
        on: use_signal(|| false),
    };
    let topology = view(&view_id.read());
    props.out.0.set(Some(view_id));
    live_view(
        view_id.read().clone(),
        false,
        topology,
        sources,
        false,
        fullscreen,
    )
}

/// Another view mounts its own diagram: every element of the new topology is
/// drawn (none borrowed from, or missing because of, the previous one).
#[test]
fn switching_views_mounts_the_new_topology_whole() {
    // The update loop's timer needs a runtime to be polled in.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _entered = runtime.enter();
    let out = ViewSlot::default();
    let mut dom = VirtualDom::new_with_props(
        SwitchHarness,
        SwitchProps {
            first: "flight".into(),
            out: out.clone(),
        },
    );
    dom.rebuild_in_place();
    let count = |html: &str, attr: &str| html.matches(attr).count();
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("data-diagram=\"flight\""));
    let network = view("network");
    let mut view_id = out.0.get().expect("the harness hands over its view");
    dom.in_runtime(|| view_id.set("network".into()));
    dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("data-diagram=\"network\""));
    assert_eq!(
        count(&html, "data-edge="),
        network.edges.iter().filter(|e| e.when.is_none()).count(),
        "every network edge"
    );
    assert_eq!(
        count(&html, "data-node="),
        network.nodes.iter().filter(|n| n.when.is_none()).count(),
        "every network node"
    );
}

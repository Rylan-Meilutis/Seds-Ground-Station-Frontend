use super::*;
#[test]
fn overview_labels_are_not_offered_as_invented_telemetry_types() {
    let layout:super::super::layout::DataTabLayout=serde_json::from_value(serde_json::json!({"tabs":[{"id":"UI_OVERVIEW","label":"Overview","channels":[],"subtabs":[{"id":"all","label":"All","chart_groups":[{"channels":[0],"chart_series":[{"data_type":"REAL_PRESSURE","index":0,"label":"Pressure"}]}],"summary_items":[{"label":"Mass","data_type":"REAL_MASS","index":0}]}]}]})).unwrap();
    let choices = data_type_choices(&layout, &[], []);
    assert!(!choices.iter().any(|(id, _)| id == "UI_OVERVIEW"));
    for required in ["REAL_PRESSURE", "REAL_MASS"] {
        assert!(choices.iter().any(|(id, _)| id == required));
    }
}
#[test]
fn dropdown_ranges_keep_saved_custom_bounds_and_source_defaults() {
    let mut card = defaults()[0].clone();
    card.min = -12.25;
    card.max = 97.25;
    let ranges = card_ranges(&card);
    assert_eq!(
        ranges
            .iter()
            .filter(|range| **range == (-12.25, 97.25))
            .count(),
        1
    );
    assert!(ranges.contains(&(0., 16.8)));
    assert!(
        ranges
            .iter()
            .all(|(min, max)| min.is_finite() && max.is_finite() && max > min)
    );
}
#[test]
fn source_change_resets_dependent_choices_without_losing_user_labels_or_pins() {
    let mut card = defaults()[0].clone();
    card.label = "My pressure".into();
    card.section = "Offline custom".into();
    card.pinned = true;
    card.index = 7;
    let next = card_with_source(card, "COMBUSTION_CHAMBER_PRESSURE".into());
    assert_eq!(
        (
            next.sender.as_str(),
            next.index,
            next.unit.as_str(),
            next.min,
            next.max
        ),
        ("DAQ", 0, "psig", 0., 1000.)
    );
    assert_eq!(
        (next.label.as_str(), next.section.as_str(), next.pinned),
        ("My pressure", "Offline custom", true)
    );
    assert!(valid(&[next]));
}
#[test]
fn channel_choices_use_configured_names_and_preserve_an_offline_saved_channel() {
    let layout:super::super::layout::DataTabLayout=serde_json::from_value(serde_json::json!({"tabs":[{"id":"CUSTOM","label":"Custom","channels":["X","Y"],"chart_groups":[{"data_type":"OTHER","channels":[2],"labels":["Pressure"]}]}]})).unwrap();
    let channels = card_channels(&layout, "CUSTOM", 7, 3);
    assert_eq!(
        channels.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
        vec![0, 1, 2, 7]
    );
    assert_eq!(channels[0].1, "X [0]");
    assert_eq!(channels[3].1, "Saved channel 7 [7]");
    assert_eq!(
        card_channels(&layout, "OTHER", 2, 0),
        vec![(2, "Pressure [2]".into())]
    );
}
#[test]
fn dropdown_choices_preserve_custom_saved_labels_and_remove_duplicates() {
    let choices = choice_strings([
        "Custom unit".into(),
        "kg".into(),
        "kg".into(),
        String::new(),
    ]);
    assert_eq!(choices, vec!["", "Custom unit", "kg"]);
}
#[test]
fn type_choices_merge_layout_runtime_defaults_and_offline_saved_types() {
    let value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/api-examples/layout.full.json"
    ))
    .unwrap();
    let mut layout: super::super::layout::DataTabLayout =
        serde_json::from_value(value["data_tab"].clone()).unwrap();
    layout.tabs[0].id = "SCHEMA_ONLY".into();
    layout.tabs[0].label = "Schema sensor".into();
    let mut cards = defaults();
    cards[0].data_type = "OFFLINE_CUSTOM".into();
    let choices = data_type_choices(
        &layout,
        &cards,
        ["RUNTIME_ONLY".into(), "RUNTIME_ONLY".into()],
    );
    for kind in [
        "SCHEMA_ONLY",
        "RUNTIME_ONLY",
        "OFFLINE_CUSTOM",
        "LOADCELL_WEIGHT_KG",
    ] {
        assert_eq!(choices.iter().filter(|(id, _)| id == kind).count(), 1);
    }
    assert!(
        choices
            .iter()
            .any(|(id, label)| id == "SCHEMA_ONLY" && label == "Schema sensor (SCHEMA_ONLY)")
    );
    assert!(choices.windows(2).all(|pair| pair[0].0 < pair[1].0));
}

#[test]
fn legacy_default_50kg_gets_a_trend_without_changing_custom_cards() {
    let mut cards = defaults();
    assert_eq!(cards[0].display, "trend");
    cards[0].display = "number".into();
    cards[0].pinned = true;
    let mut custom = cards[0].clone();
    custom.label = "Custom numeric readout".into();
    cards.push(custom.clone());
    migrate_default_loadcell_trend(&mut cards);
    assert_eq!(cards[0].display, "trend");
    assert!(cards[0].pinned);
    assert!(cards.last() == Some(&custom));
}

#[test]
fn missing_chamber_migration_is_bounded_and_preserves_pressure_style() {
    let mut cards = defaults();
    cards.retain(|card| card.data_type != "COMBUSTION_CHAMBER_PRESSURE");
    migrate_default_pressure_cards(&mut cards);
    migrate_default_pressure_cards(&mut cards);
    let pressure: Vec<_> = cards
        .iter()
        .filter(|card| {
            matches!(
                card.data_type.as_str(),
                "COMBUSTION_CHAMBER_PRESSURE" | "OX_TANK_PRESSURE"
            )
        })
        .collect();
    assert_eq!(pressure.len(), 2);
    assert!(pressure.iter().all(|card| card.display == "gauge"));
    assert!(
        pressure
            .iter()
            .any(|card| card.sender == "DAQ" && card.data_type == "COMBUSTION_CHAMBER_PRESSURE")
    );
    let mut custom = vec![cards[0].clone()];
    let before = custom.clone();
    migrate_default_pressure_cards(&mut custom);
    assert!(custom == before);
    let mut full = vec![defaults()[0].clone(); 30];
    full.extend(
        cards
            .iter()
            .filter(|card| {
                matches!(
                    card.data_type.as_str(),
                    "LOADCELL_WEIGHT_KG" | "OX_TANK_PRESSURE"
                )
            })
            .cloned(),
    );
    migrate_default_pressure_cards(&mut full);
    assert_eq!(full.len(), 32);
}

#[test]
fn dashboards_saved_before_the_ox_tank_rename_follow_the_canonical_type() {
    // The original default dashboard as saved before the rename.
    let mut saved = defaults();
    saved.retain(|card| card.data_type != "COMBUSTION_CHAMBER_PRESSURE");
    let ox = saved
        .iter()
        .position(|card| card.data_type == "OX_TANK_PRESSURE")
        .unwrap();
    saved[ox].data_type = "FUEL_TANK_PRESSURE".into();
    saved[ox].label = "Tank pressure".into();
    let mut custom = saved[ox].clone();
    custom.label = "Run tank".into();
    saved.push(custom);
    let raw = serde_json::to_string(&saved).unwrap();
    let mut cards: Vec<Card> = serde_json::from_str(&raw).unwrap();
    assert!(migrate_ox_tank_pressure(&mut cards));
    assert!(!migrate_ox_tank_pressure(&mut cards));
    assert!(
        cards
            .iter()
            .all(|card| card.data_type != "FUEL_TANK_PRESSURE")
    );
    assert_eq!(cards[ox].label, "Ox tank pressure");
    assert_eq!(
        cards[ox].id, saved[ox].id,
        "per-phase profiles keep their card"
    );
    assert_eq!(
        cards.last().unwrap().label,
        "Run tank",
        "an operator's own label is kept"
    );
    // The default-layout migration still recognises the old dashboard.
    migrate_default_pressure_cards(&mut cards);
    assert!(
        cards
            .iter()
            .any(|card| card.data_type == "COMBUSTION_CHAMBER_PRESSURE")
    );
}

fn render_camera_card(can_manage: bool, online: bool, running: bool) -> String {
    #[derive(Props, Clone, PartialEq)]
    struct HarnessProps {
        can_manage: bool,
        online: bool,
        running: bool,
    }
    #[allow(non_snake_case)]
    fn Harness(props: HarnessProps) -> Element {
        let mut card = defaults()[0].clone();
        card.display = "camera".into();
        card.stream_id = "pad-wide".into();
        card.label = "Pad".into();
        let config = super::super::live_stream_tab::LiveStreamConfig {
            can_manage_stream: props.can_manage,
            can_preview_live: true,
            streams: vec![super::super::live_stream_tab::LiveStreamSpec {
                id: "pad-wide".into(),
                label: "Pad wide".into(),
                url: "/api/media-assets/streams/pad-wide?ticket=T".into(),
                online: props.online,
                running: props.running,
                ..Default::default()
            }],
            ..Default::default()
        };
        rsx! { CameraCard { card, config, error: String::new() } }
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let _runtime = runtime.enter();
    let mut dom = VirtualDom::new_with_props(
        Harness,
        HarnessProps {
            can_manage,
            online,
            running,
        },
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn camera_cards_never_play_an_off_camera_and_offer_start() {
    // Off: a placeholder and, for a stream manager, Start; no player.
    let off = render_camera_card(true, false, false);
    assert!(
        off.contains("Camera off") && off.contains("Start camera"),
        "{off}"
    );
    assert!(
        !off.contains("<iframe") && !off.contains("Stop camera"),
        "{off}"
    );
    let viewer = render_camera_card(false, false, false);
    assert!(
        viewer.contains("Camera off") && viewer.contains("A stream manager can start it."),
        "{viewer}"
    );
    assert!(!viewer.contains("Start camera"), "{viewer}");
    // Started and connecting: no player yet, Stop.
    let starting = render_camera_card(true, false, true);
    assert!(
        starting.contains("Camera starting")
            && starting.contains("Stop camera")
            && !starting.contains("<iframe"),
        "{starting}"
    );
    // Started and sending: the player, and Stop.
    let live = render_camera_card(true, true, true);
    assert!(
        live.contains("<iframe") && live.contains("Stop camera") && !live.contains("Camera off"),
        "{live}"
    );
    assert!(!render_camera_card(false, true, true).contains("Stop camera"));
}

#[test]
fn camera_cards_preserve_source_and_size_without_becoming_telemetry_pins() {
    let mut cards = defaults();
    cards[0].display = "camera".into();
    cards[0].stream_id = "pad-wide".into();
    cards[0].width = "full".into();
    assert!(valid(&cards));
    let restored: Vec<Card> =
        serde_json::from_str(&serde_json::to_string(&cards).unwrap()).unwrap();
    assert!(restored == cards);
    cards[0].pinned = true;
    assert!(!valid(&cards));
    let mut legacy = serde_json::to_value(&cards[1]).unwrap();
    legacy.as_object_mut().unwrap().remove("width");
    legacy.as_object_mut().unwrap().remove("stream_id");
    let restored: Card = serde_json::from_value(legacy).unwrap();
    assert_eq!(restored.width, "normal");
    assert!(restored.stream_id.is_empty());
}

#[test]
fn pins_are_bounded_and_legacy_cards_keep_their_defaults() {
    let mut cards = defaults();
    for card in cards.iter_mut().take(8) {
        card.pinned = true;
    }
    assert!(valid(&cards));
    cards[8].pinned = true;
    assert!(!valid(&cards));
    let mut legacy = serde_json::to_value(&cards[0]).unwrap();
    legacy.as_object_mut().unwrap().remove("pinned");
    legacy.as_object_mut().unwrap().remove("precision");
    let restored: Card = serde_json::from_value(legacy).unwrap();
    assert!(!restored.pinned);
    assert_eq!(restored.precision, 2);
    cards[8].pinned = false;
    cards[0].section = "Launch team".into();
    assert!(valid(&cards));
}

/// The layout a real station exports (`/api/layout` inside a replay export).
fn station_layout() -> super::super::layout::LayoutConfig {
    serde_json::from_value(
        crate::backend_contract::fixture("replay-export/flight")["layout"].clone(),
    )
    .unwrap()
}

/// The live path: the layout as `/api/layout` serves it (the SEDS
/// station's, and the demo station's through the local station) decoded
/// with the dashboard's type, then the cards the dashboard adopts.
#[test]
fn valve_cards_read_the_layouts_display_labels_on_the_live_path() {
    let labels = |layout: &super::super::layout::LayoutConfig| -> Vec<String> {
        let current = defaults();
        let cards = untouched_layout_defaults(
            &current,
            &layout.data_tab,
            &layout_valve_labels(&layout.state_tab),
            &layout.battery,
        )
        .unwrap_or(current);
        cards
            .into_iter()
            .filter(|c| c.data_type == "VALVE_STATE")
            .map(|c| c.label)
            .collect()
    };
    assert_eq!(
        labels(&station_layout()),
        [
            "Pilot",
            "Vent",
            "Dump",
            "Igniter",
            "Nitrogen",
            "Nitrous",
            "Fill Lines"
        ]
    );
    let station = super::super::local_station::LocalStation::new(
        super::super::local_station::demo::session(0),
        0,
    );
    let demo: super::super::layout::LayoutConfig =
        serde_json::from_slice(&station.request("GET", "/api/layout", None).body).unwrap();
    assert_eq!(
        labels(&demo),
        [
            "Main",
            "Vent",
            "Dump",
            "Igniter",
            "Nitrogen",
            "Nitrous",
            "Fill lines"
        ]
    );
    assert!(
        !labels(&station_layout())
            .iter()
            .any(|l| l == "NormallyOpen")
    );
}

#[test]
fn station_layout_defaults_take_labels_units_and_battery_max_from_the_backend() {
    let layout = station_layout();
    let cards = layout_defaults(
        &layout.data_tab,
        &layout.battery,
        &layout_valve_labels(&layout.state_tab),
    );
    assert!(valid(&cards));
    let battery = |sender: &str| {
        cards
            .iter()
            .find(|c| c.data_type == "BATTERY_VOLTAGE" && c.sender == sender)
            .unwrap()
            .max
    };
    assert_eq!(battery("PB"), 8.4, "AV bay source full_voltage");
    assert_eq!(battery("VB"), 16.85);
    assert_eq!(battery("GB"), 16.85);
    let valves: Vec<&str> = cards
        .iter()
        .filter(|c| c.data_type == "VALVE_STATE")
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(
        valves,
        [
            "Pilot",
            "Vent",
            "Dump",
            "Igniter",
            "Nitrogen",
            "Nitrous",
            "Fill Lines"
        ],
        "the state view's display labels, never the data tab's identifiers"
    );
    let chamber = cards
        .iter()
        .find(|c| c.data_type == "COMBUSTION_CHAMBER_PRESSURE")
        .unwrap();
    assert_eq!(chamber.unit, "psig", "formatter suffix");
    // Built-in cards keep their ids so per-phase profiles still match.
    let builtin = defaults()
        .into_iter()
        .map(|c| c.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(
        cards
            .iter()
            .filter(|c| !(c.data_type == "VALVE_STATE" && [3, 6].contains(&c.index)))
            .all(|c| builtin.contains(&c.id))
    );
    for dt in [
        "LOADCELL_50_WEIGHT_KG",
        "LOADCELL_WEIGHT_KG",
        "OX_TANK_PRESSURE",
        "LOADCELL_FILL_PERCENT",
    ] {
        assert!(
            cards.iter().any(|c| c.data_type == dt),
            "{dt} is in the station layout"
        );
    }
}

#[test]
fn another_vehicle_gets_its_own_channels_and_no_layout_keeps_the_list() {
    let battery = super::super::layout::BatteryLayoutConfig::default();
    let empty: super::super::layout::DataTabLayout =
        serde_json::from_value(serde_json::json!({"tabs":[]})).unwrap();
    assert!(
        layout_defaults(&empty, &battery, &[]) == defaults(),
        "no data tab: the built-in list is the fallback"
    );

    let other: super::super::layout::DataTabLayout = serde_json::from_value(serde_json::json!({"tabs":[
        {"id":"HYBRID_PRESSURE","label":"Hybrid pressure","channels":["P"],"channel_formatters":[{"suffix":" bar"}]},
        {"id":"UI_OVERVIEW","label":"Overview","channels":[]}
    ]})).unwrap();
    let cards = layout_defaults(&other, &battery, &[]);
    let base = cards
        .iter()
        .filter(|c| c.section != "Flight")
        .collect::<Vec<_>>();
    assert_eq!(base.len(), 1, "no foreign fill or battery cards");
    assert_eq!(
        (
            base[0].data_type.as_str(),
            base[0].label.as_str(),
            base[0].unit.as_str()
        ),
        ("HYBRID_PRESSURE", "Hybrid pressure", "bar")
    );
    assert!(valid(&cards));
}

#[test]
fn only_an_untouched_builtin_dashboard_follows_the_layout() {
    let layout = station_layout();
    let mut custom = defaults();
    custom[0].label = "Mine".into();
    assert!(untouched_layout_defaults(&custom, &layout.data_tab, &[], &layout.battery).is_none());
    let adopted = untouched_layout_defaults(
        &defaults(),
        &layout.data_tab,
        &layout_valve_labels(&layout.state_tab),
        &layout.battery,
    )
    .unwrap();
    assert!(
        adopted
            == layout_defaults(
                &layout.data_tab,
                &layout.battery,
                &layout_valve_labels(&layout.state_tab)
            )
    );
    assert!(
        untouched_layout_defaults(
            &adopted,
            &layout.data_tab,
            &layout_valve_labels(&layout.state_tab),
            &layout.battery
        )
        .is_none()
    );
}

#[test]
fn defaults_cover_fill_and_av_bay_without_mixing_batteries() {
    let cards = defaults();
    assert!(valid(&cards));
    for board in ["GB", "VB", "PB"] {
        assert!(
            cards
                .iter()
                .any(|c| c.data_type == "BATTERY_VOLTAGE" && c.sender == board)
        );
    }
    for dt in [
        "LOADCELL_50_WEIGHT_KG",
        "LOADCELL_WEIGHT_KG",
        "OX_TANK_PRESSURE",
        "LOADCELL_FILL_PERCENT",
        "VALVE_STATE",
    ] {
        assert!(
            cards
                .iter()
                .any(|c| c.data_type == dt && c.section == "Fill System")
        );
    }
}
#[test]
fn saved_card_layout_roundtrips_and_invalid_ranges_are_rejected() {
    let mut cards = defaults();
    cards.reverse();
    cards[0].visible = false;
    let encoded = serde_json::to_string(&cards).unwrap();
    assert!(cards == serde_json::from_str::<Vec<Card>>(&encoded).unwrap());
    cards[0].max = cards[0].min;
    assert!(!valid(&cards));
}

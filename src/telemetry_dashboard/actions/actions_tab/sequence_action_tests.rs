use super::*;

/// The station's real `/api/action_policy`, which lists every sequence command.
fn station_policy() -> ActionPolicyMsg {
    crate::backend_contract::decode("action-policy/get")
}

#[test]
fn sequence_buttons_are_added_only_for_commands_the_policy_lists() {
    let theme = ThemeConfig::default();
    let mut policy = station_policy();
    policy
        .controls
        .retain(|control| control.cmd != "Turbocharge" && control.cmd != "NitrogenTest");
    let mut actions = Vec::new();
    ensure_sequence_actions(&mut actions, &theme, &policy);
    let cmds = actions.iter().map(|a| a.cmd.as_str()).collect::<Vec<_>>();
    assert_eq!(
        cmds,
        ["ValveSelfTest", "StartFill", "PauseFill", "CancelFill"]
    );

    policy.controls.clear();
    let mut none = Vec::new();
    ensure_sequence_actions(&mut none, &theme, &policy);
    assert!(
        none.is_empty(),
        "a vehicle without these commands shows no foreign buttons"
    );
}

/// The fill and dump test's three controls are added (once, after the other
/// sequence actions) only where the station's policy offers them.
#[test]
fn fill_and_dump_test_controls_follow_the_policy() {
    let theme = ThemeConfig::default();
    let mut policy = station_policy();
    let mut actions = Vec::new();
    ensure_sequence_actions(&mut actions, &theme, &policy);
    assert!(
        !actions
            .iter()
            .any(|a| a.cmd.contains("FillDump") || a.cmd == "OpenDumpForTest")
    );
    for cmd in ["StartFillDumpTest", "OpenDumpForTest", "EndFillDumpTest"] {
        let mut control = policy.controls[0].clone();
        control.cmd = cmd.into();
        policy.controls.push(control);
    }
    let mut actions = Vec::new();
    ensure_sequence_actions(&mut actions, &theme, &policy);
    let tail: Vec<_> = actions
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(|a| (a.cmd.as_str(), a.label.as_str()))
        .collect();
    assert_eq!(
        tail,
        [
            ("StartFillDumpTest", "Fill and dump test"),
            ("OpenDumpForTest", "Open Dump and Vent"),
            ("EndFillDumpTest", "End fill and dump test"),
        ]
    );
    let original = actions.clone();
    ensure_sequence_actions(&mut actions, &theme, &policy);
    assert_eq!(actions, original, "no duplicates");
}

#[test]
fn new_supply_press_retires_abandoned_intent_but_touch_companion_does_not() {
    let mut first = SupplyGestureOrigin::Pointer {
        id: 7,
        touch_companion_pending: true,
    };
    assert!(first.is_companion(SupplyGestureOrigin::Touch));
    assert!(!first.is_companion(SupplyGestureOrigin::Pointer {
        id: 8,
        touch_companion_pending: true
    }));
    assert!(!first.is_companion(SupplyGestureOrigin::Keyboard));
    first.finish_pointer(8);
    assert!(first.is_companion(SupplyGestureOrigin::Touch));
    first.finish_pointer(7);
    assert!(!first.is_companion(SupplyGestureOrigin::Touch));
    assert!(!SupplyGestureOrigin::Touch.is_companion(SupplyGestureOrigin::Touch));
    assert!(!SupplyGestureOrigin::Keyboard.is_companion(SupplyGestureOrigin::Keyboard));
    assert!(
        !SupplyGestureOrigin::Pointer {
            id: 1,
            touch_companion_pending: false
        }
        .is_companion(SupplyGestureOrigin::Touch)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn nitrogen_and_fill_controls_send_the_expected_websocket_command() {
    if !super::super::command_owner::isolated_test_child(
        module_path!(),
        "nitrogen_and_fill_controls_send_the_expected_websocket_command",
    ) {
        return;
    }
    let dom =
        super::super::command_owner::legacy_test_dom("http://legacy-sequence-fixture.invalid");
    dom.in_scope(ScopeId::ROOT, || {
        let mut actions = Vec::new();
        ensure_sequence_actions(&mut actions, &ThemeConfig::default(), &station_policy());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sender = crate::telemetry_dashboard::WsSender { tx };
        for expected in ["NitrogenTest", "StartFill", "Turbocharge"] {
            let button = actions
                .iter()
                .find(|button| button.cmd == expected)
                .unwrap();
            sender.send_cmd(&button.cmd).unwrap();
            let packet: serde_json::Value =
                serde_json::from_str(&rx.try_recv().unwrap().wire).unwrap();
            assert_eq!(packet, serde_json::json!({"cmd": expected}));
            assert!(
                rx.try_recv().is_err(),
                "one activation must send one command"
            );
        }
        drop(rx);
        assert!(
            sender.send_cmd("StartFill").is_err(),
            "closed transports must report failure"
        );
    });
}

#[test]
fn all_layouts_retain_fill_nitrogen_and_self_test_without_duplicates() {
    let theme = ThemeConfig::default();
    let mut actions = Vec::new();
    ensure_sequence_actions(&mut actions, &theme, &station_policy());
    assert_eq!(actions.len(), 6);
    assert!(
        !actions.iter().any(|a| redundant_supply_close(&a.cmd)),
        "No extra per-supply Close action"
    );
    for cmd in [
        "StartFill",
        "PauseFill",
        "CancelFill",
        "NitrogenTest",
        "ValveSelfTest",
        "Turbocharge",
    ] {
        assert!(actions.iter().any(|action| action.cmd == cmd));
    }
    actions[0].label = "Custom self-test label".into();
    let original = actions.clone();
    ensure_sequence_actions(&mut actions, &theme, &station_policy());
    assert_eq!(actions, original);
}
/// SOP REV A: the button says Supercharge; the command it sends stays
/// `Turbocharge`, so nothing on the wire changes.
#[test]
fn the_turbocharge_command_is_labelled_supercharge() {
    let mut actions = Vec::new();
    ensure_sequence_actions(&mut actions, &ThemeConfig::default(), &station_policy());
    let button = actions
        .iter()
        .find(|action| action.cmd == "Turbocharge")
        .expect("the station offers the Turbocharge command");
    assert_eq!(button.label, "Supercharge");
    assert!(
        !actions
            .iter()
            .any(|action| action.label.contains("Turbocharge"))
    );
}
#[test]
fn cold_flow_row_follows_self_test_once_even_in_a_custom_layout() {
    let mut actions = Vec::new();
    ensure_sequence_actions(&mut actions, &ThemeConfig::default(), &station_policy());
    actions[0].label = "Custom dry valve test".into();
    actions.push(actions[0].clone());
    let refs = actions.iter().collect::<Vec<_>>();
    let rows = build_action_rows(&refs);
    let positions = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| matches!(row, ActionLayoutRow::ColdFlow).then_some(i))
        .collect::<Vec<_>>();
    assert_eq!(positions.len(), 1);
    let ActionLayoutRow::Items(items) = &rows[positions[0] - 1] else {
        panic!("Cold Flow must follow valve test controls")
    };
    assert!(items.iter().any(|item|matches!(item,ActionRowItem::Action(action) if action.cmd == "ValveSelfTest" && action.label == "Custom dry valve test")));
}
#[test]
fn primary_supply_button_closes_unknown_and_never_borrows_close_illumination() {
    let mut dom = VirtualDom::new(|| rsx! { div {} });
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
    for (cmd, close) in [("Nitrogen", "NitrogenClose"), ("Nitrous", "NitrousClose")] {
        assert_eq!(supply_dispatch_command(cmd, Some(false)), cmd);
        assert_eq!(supply_dispatch_command(cmd, Some(true)), close);
        assert_eq!(supply_dispatch_command(cmd, None), close);
        let policy: ActionPolicyMsg = serde_json::from_value(serde_json::json!({"key_enabled":true,"software_buttons_enabled":true,"controls":[{"cmd":cmd,"enabled":false,"blink":"none","actuated":null},{"cmd":close,"enabled":true,"blink":"none","actuated":true}]})).unwrap();
        assert!(action_policy_control_enabled(&policy,supply_dispatch_command(cmd,None)));
        assert_eq!(merge_command_feedback(cmd,None,false),None,"CLOSE policy's inverse position is never physical ON proof");
        let missing: ActionPolicyMsg = serde_json::from_value(serde_json::json!({"key_enabled":true,"software_buttons_enabled":true,"controls":[{"cmd":cmd,"enabled":true,"blink":"none","actuated":null}]})).unwrap();
        assert!(!action_policy_control_enabled(&missing,supply_dispatch_command(cmd,None)));
    }
    assert_eq!(supply_dispatch_command("Abort",None),"Abort");
    assert!(!redundant_supply_close("CancelFill"));
    assert!(!redundant_supply_close("Abort"));
    assert!(!redundant_supply_close("CloseAll"));
    });
}
#[test]
fn a_section_packs_into_one_grid_without_group_or_hint_breaks() {
    let spec = |cmd: &str, group: &str, hints: serde_json::Value| {
        let mut value = serde_json::json!({"cmd":cmd,"label":cmd,"group":group,"border":"#000","bg":"#000","fg":"#fff"});
        value
            .as_object_mut()
            .unwrap()
            .extend(hints.as_object().unwrap().clone());
        serde_json::from_value::<ActionSpec>(value).unwrap()
    };
    let none = serde_json::json!({});
    // The Sequences section as a station serves it: the GSE group (Cold Flow
    // after the valve test), Launch, then a lone Reset T-clock of another
    // group, then the igniters; one entry carries row and spacer hints.
    let mut sequences = Vec::new();
    ensure_sequence_actions(&mut sequences, &ThemeConfig::default(), &station_policy());
    sequences.extend([
        spec("Launch", "Flight controls", none.clone()),
        spec("GroundStationLaunch", "Flight controls", none.clone()),
        spec(
            "ResetTClock",
            "Operator recovery",
            serde_json::json!({"new_row_before":true,"spacer_row_after":true,"spacer_after":true}),
        ),
        spec("Igniter", "Manual GSE valves", none.clone()),
        spec("IgniterSequence", "Manual GSE valves", none.clone()),
    ]);
    let refs = sequences.iter().collect::<Vec<_>>();
    let rows = build_action_rows(&refs);
    assert!(
        rows.iter()
            .filter(|row| matches!(row, ActionLayoutRow::Items(_)))
            .count()
            > 1,
        "the station's groups and hints split the section into rows"
    );
    let packed = packed_items(&rows)
        .into_iter()
        .map(|item| match item {
            PackedItem::Action(action) => action.cmd.as_str(),
            PackedItem::ColdFlow => "AutoColdFlow",
        })
        .collect::<Vec<_>>();
    let mut expected = sequences.iter().map(|a| a.cmd.as_str()).collect::<Vec<_>>();
    let after = expected
        .iter()
        .position(|cmd| *cmd == "ValveSelfTest")
        .unwrap()
        + 1;
    expected.insert(after, "AutoColdFlow");
    assert_eq!(
        packed, expected,
        "one grid, the station's order, nothing dropped"
    );

    // Fill system: Fill Lines (its own group) no longer takes a row alone.
    let fill = [
        spec("RetractPlumbing", "Flight controls", none.clone()),
        spec("Dump", "Manual GSE valves", none.clone()),
        spec("Pilot", "Manual GSE valves", none.clone()),
        spec("NormallyOpen", "Manual GSE valves", none.clone()),
        spec("Nitrogen", "Manual GSE valves", none.clone()),
        spec("Nitrous", "Manual GSE valves", none),
    ];
    let refs = fill.iter().collect::<Vec<_>>();
    let packed = packed_items(&build_action_rows(&refs));
    assert_eq!(packed.len(), fill.len());
    assert!(
        packed.iter().zip(&fill).all(
            |(item, spec)| matches!(item, PackedItem::Action(action) if action.cmd == spec.cmd)
        )
    );

    // One key per card, also when a layout lists a command twice, and the same
    // key after another card came before it.
    let keys = |specs: &[&ActionSpec]| {
        keyed_items(&build_action_rows(specs))
            .into_iter()
            .map(|(key, _)| key)
            .collect::<Vec<_>>()
    };
    let twice = keys(&[&fill[1], &fill[2], &fill[1]]);
    assert_eq!(twice, ["Dump#1", "Pilot#1", "Dump#2"]);
    assert_eq!(keys(&[&fill[0], &fill[2]])[1], keys(&[&fill[2]])[0]);
}

#[test]
fn open_needs_its_button_shown_for_a_second_without_interruption() {
    let shown = OpenShown::default();
    let draw = |cmd: &str, now_ms: f64| {
        let before = shown.begin();
        shown.drawn(&before, "Nitrogen", cmd, now_ms);
    };
    draw("NitrogenClose", 0.);
    assert!(!shown.too_early("Nitrogen", "NitrogenClose", 0.));
    assert!(shown.too_early("Nitrogen", "Nitrogen", 5_000.));
    draw("Nitrogen", 5_000.);
    draw("Nitrogen", 5_900.); // Drawn again: the same second.
    assert!(shown.too_early("Nitrogen", "Nitrogen", 5_999.));
    assert!(!shown.too_early("Nitrogen", "Nitrogen", 6_000.));
    // Any change between starts the second again, also a hidden button.
    draw("NitrogenClose", 6_100.);
    draw("Nitrogen", 6_200.);
    assert!(shown.too_early("Nitrogen", "Nitrogen", 7_199.));
    assert!(!shown.too_early("Nitrogen", "Nitrogen", 7_200.));
    shown.begin();
    draw("Nitrogen", 9_000.);
    assert!(shown.too_early("Nitrogen", "Nitrogen", 9_999.));
    // Close is never held back.
    assert!(!shown.too_early("Nitrogen", "NitrogenClose", 9_000.));
}

#[test]
fn a_press_counts_only_at_the_place_where_it_began() {
    let places = super::places::Places::default();
    let spec = |cmd: &str| -> ActionSpec {
        serde_json::from_value(
            serde_json::json!({"label":cmd,"cmd":cmd,"group":"","border":"#1","bg":"#2","fg":"#3"}),
        )
        .unwrap()
    };
    let draw = |cmds: &[&str], of: &str| {
        let specs = cmds.iter().map(|cmd| spec(cmd)).collect::<Vec<_>>();
        let refs = specs.iter().collect::<Vec<_>>();
        let items = places.items(ActionSection::of(None), &build_action_rows(&refs));
        items
            .into_iter()
            .find(|(key, _, _)| key.starts_with(of))
            .map(|(key, place, _)| (key, place))
            .unwrap()
    };
    let recover = super::super::station_recover::COMMAND;
    let (key, at) = draw(&["CancelFill", "Launch", "Abort"], "Launch");
    places.pressed("action:Launch", Some((1., false)), at);
    // Drawn again, or a card behind it: the same place.
    for cards in [
        &["CancelFill", "Launch", "Abort"][..],
        &["CancelFill", "Launch", "Dump", "Abort"],
    ] {
        assert!(!places.lost("action:Launch", Some((1., false)), draw(cards, "Launch").1));
    }
    // A card before it: another place, the same button.
    let moved = draw(&[recover, "CancelFill", "Launch", "Abort"], "Launch");
    assert_eq!(moved.0, key);
    assert!(places.lost("action:Launch", Some((1., false)), moved.1));
    // The mouse events after a pointer are the same press; a new press starts here.
    places.pressed("action:Launch", Some((1., false)), moved.1);
    assert!(places.lost("action:Launch", Some((1., false)), moved.1));
    assert!(!places.lost("action:Launch", Some((2., false)), moved.1));
    places.pressed("action:Launch", Some((2., false)), moved.1);
    assert!(!places.lost("action:Launch", Some((2., false)), moved.1));
    // A disabled card at that place in between ends a held key, not a mouse press.
    for key in [false, true] {
        let press = Some((if key { 4. } else { 3. }, key));
        places.pressed("action:Launch", press, moved.1);
        places.drawn(moved.1, true);
        assert!(!places.lost("action:Launch", press, moved.1));
        places.drawn(moved.1, false);
        places.drawn(moved.1, true);
        assert_eq!(places.lost("action:Launch", press, moved.1), key);
    }
    places.pressed("action:Launch", Some((2., false)), moved.1);
    // No press (a screen reader's click) and another button are not concerned.
    assert!(!places.lost("action:Launch", None, at));
    assert!(!places.lost("action:Dump", Some((2., false)), at));
    // A control with its own dialog starts again at a new place.
    let first = draw(&[recover, "Launch"], recover).0;
    assert_eq!(draw(&[recover, "Launch", "Dump"], recover).0, first);
    assert_ne!(draw(&["Launch", recover], recover).0, first);
}

#[test]
fn a_held_close_is_kept_only_while_the_valve_was_open_the_whole_time() {
    let (source, press) = ("action:Nitrous", Some((1., true)));
    let held = |drawings: &[bool]| {
        let places = super::places::Places::default();
        places.valve(source, true); // Nothing is held yet.
        assert!(!places.closes(source));
        places.pressed(source, press, 1);
        for open in drawings {
            places.valve(source, *open);
        }
        places.valve("action:Nitrogen", false); // Another valve does not matter.
        assert!(places.lost(source, press, 2), "its card moved");
        places.closes(source)
    };
    assert!(held(&[true, true]));
    // Closed or unknown at the press, during it or on release.
    for drawings in [&[false, true][..], &[true, false, true], &[true, false]] {
        assert!(!held(drawings));
    }
}

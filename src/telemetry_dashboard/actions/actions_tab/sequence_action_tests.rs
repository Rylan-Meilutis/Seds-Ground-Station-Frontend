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

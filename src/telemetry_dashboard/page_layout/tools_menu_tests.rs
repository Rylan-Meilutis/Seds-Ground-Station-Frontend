use super::*;

const ALL: [DeviceClass; 3] = [
    DeviceClass::Phone,
    DeviceClass::Tablet,
    DeviceClass::Desktop,
];

fn ids(list: &[&ToolInfo]) -> Vec<&'static str> {
    list.iter().map(|info| info.id).collect()
}

fn info(tool: Tool) -> &'static ToolInfo {
    TOOLS.iter().find(|info| info.tool == tool).unwrap()
}

fn choices(json: &str) -> Choices {
    serde_json::from_str(json).unwrap()
}

#[test]
fn every_tool_has_an_id_label_and_icon_once() {
    let mut seen = std::collections::BTreeSet::new();
    for info in TOOLS {
        assert!(seen.insert(info.id), "{} listed twice", info.id);
        assert!(!info.label.trim().is_empty() && !info.icon.trim().is_empty());
        assert!(info.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
    }
}

#[test]
fn only_reload_is_always_on_with_a_reason() {
    for info in TOOLS {
        assert_eq!(
            info.always_on.is_some(),
            info.tool == Tool::Reload,
            "{}",
            info.id
        );
        if let Some(reason) = info.always_on {
            assert!(reason.starts_with("Always on"));
        }
    }
    // A stored "off" (an edited file, an older build) never hides it.
    let stored = choices(r#"{"on":{"reload":false}}"#);
    for class in ALL {
        assert!(menu(&stored, class, false).contains(&Tool::Reload));
    }
    assert_eq!(
        switched(&Choices::default(), "reload", false),
        Choices::default()
    );
}

/// Change station lives in Settings > Client > Station, never in Tools.
#[test]
fn change_station_is_not_a_tool() {
    assert!(
        TOOLS
            .iter()
            .all(|info| info.id != "change-station" && info.label != "Change station")
    );
    let menu_source = include_str!("tools_menu.rs");
    let component = &menu_source[menu_source.find("fn ToolsMenuItems").unwrap()..];
    assert!(!component.contains("change_station") && !component.contains("connect_button"));
}

#[test]
fn defaults_follow_the_device() {
    let none = Choices::default();
    assert_eq!(
        menu(&none, DeviceClass::Phone, true),
        [
            Tool::ClearGraphs,
            Tool::AntennaAim,
            Tool::MicControls,
            Tool::Reload
        ]
    );
    for class in [DeviceClass::Tablet, DeviceClass::Desktop] {
        assert_eq!(
            menu(&none, class, true),
            [
                Tool::ClearGraphs,
                Tool::SplitView,
                Tool::AntennaAim,
                Tool::MicControls,
                Tool::Reload
            ]
        );
    }
    // Mic controls starts on everywhere.
    for class in ALL {
        assert!(enabled_in(Tool::MicControls, &none, class, false));
    }
}

#[test]
fn the_device_class_comes_from_the_pointer_and_the_short_side() {
    assert_eq!(DeviceClass::from_screen(false, 390.0), DeviceClass::Desktop);
    assert_eq!(DeviceClass::from_screen(true, 390.0), DeviceClass::Phone);
    assert_eq!(DeviceClass::from_screen(true, 599.0), DeviceClass::Phone);
    assert_eq!(DeviceClass::from_screen(true, 768.0), DeviceClass::Tablet);
}

/// Without a working compass Antenna aim has no switch and no menu entry,
/// even if it was switched on; with one it starts on.
#[test]
fn antenna_aim_exists_only_with_a_compass() {
    let none = Choices::default();
    let on = switched(&none, "antenna-aim", true);
    for class in ALL {
        assert!(!ids(&ordered(&on, false)).contains(&"antenna-aim"));
        assert!(!menu(&on, class, false).contains(&Tool::AntennaAim));
        assert!(!enabled_in(Tool::AntennaAim, &on, class, false));
        assert!(enabled_in(Tool::AntennaAim, &none, class, true));
    }
    assert!(info(Tool::AntennaAim).needs_compass);
    assert!(TOOLS.iter().filter(|info| info.needs_compass).count() == 1);
}

#[test]
fn a_switched_off_tool_leaves_the_menu_and_its_view_never_opens() {
    let off = switched(&Choices::default(), "antenna-aim", false);
    assert_eq!(off.on.get("antenna-aim"), Some(&false));
    for class in ALL {
        assert!(!menu(&off, class, true).contains(&Tool::AntennaAim));
        assert!(!enabled_in(Tool::AntennaAim, &off, class, true));
    }
    // Back on, it returns in its place.
    let on = switched(&off, "antenna-aim", true);
    assert_eq!(menu(&on, DeviceClass::Desktop, true)[2], Tool::AntennaAim);
    // A phone can switch on Split view explicitly.
    let split = switched(&Choices::default(), "split-view", true);
    assert!(enabled_in(
        Tool::SplitView,
        &split,
        DeviceClass::Phone,
        false
    ));
}

#[test]
fn the_order_moves_one_place_and_stops_at_the_ends() {
    let none = Choices::default();
    let up = moved(&none, "antenna-aim", -1, true);
    assert_eq!(
        ids(&ordered(&up, true)),
        [
            "clear-graphs",
            "antenna-aim",
            "split-view",
            "mic-controls",
            "reload"
        ]
    );
    let down = moved(&up, "clear-graphs", 1, true);
    assert_eq!(
        ids(&ordered(&down, true))[..2],
        ["antenna-aim", "clear-graphs"]
    );
    assert_eq!(
        ordered(&moved(&none, "clear-graphs", -1, true), true)[0].id,
        "clear-graphs"
    );
    assert_eq!(
        ordered(&moved(&none, "reload", 1, true), true)
            .last()
            .unwrap()
            .id,
        "reload"
    );
    // The order applies to the menu.
    assert_eq!(menu(&up, DeviceClass::Desktop, true)[1], Tool::AntennaAim);
}

#[test]
fn a_move_without_a_compass_keeps_antenna_aims_place_for_later() {
    let with = moved(&Choices::default(), "antenna-aim", -1, true);
    let without = moved(&with, "reload", -1, false);
    assert!(without.order.contains(&"antenna-aim".to_string()));
    assert_eq!(ids(&ordered(&without, true)).len(), TOOLS.len());
}

#[test]
fn reset_shows_only_when_something_differs_from_the_defaults() {
    let none = Choices::default();
    for class in ALL {
        assert!(at_defaults(&none, class, true));
    }
    let off = switched(&none, "antenna-aim", false);
    assert!(!at_defaults(&off, DeviceClass::Desktop, true));
    // Without a compass that switch does not apply.
    assert!(at_defaults(&off, DeviceClass::Desktop, false));
    // Switched back, or set to what the default already is: nothing to reset.
    assert!(at_defaults(
        &switched(&off, "antenna-aim", true),
        DeviceClass::Desktop,
        true
    ));
    assert!(at_defaults(
        &switched(&none, "split-view", false),
        DeviceClass::Phone,
        false
    ));
    assert!(!at_defaults(
        &moved(&none, "reload", -1, false),
        DeviceClass::Phone,
        false
    ));
    // Moved down and back up: the order is the default one again.
    let back = moved(
        &moved(&none, "clear-graphs", 1, false),
        "clear-graphs",
        -1,
        false,
    );
    assert!(at_defaults(&back, DeviceClass::Phone, false));
}

#[test]
fn a_stored_order_ignores_unknown_and_repeated_ids_and_adds_new_tools() {
    let stored = choices(r#"{"order":["gone","reload","reload","mic-controls"]}"#);
    assert_eq!(
        ids(&ordered(&stored, true)),
        [
            "reload",
            "mic-controls",
            "clear-graphs",
            "split-view",
            "antenna-aim"
        ]
    );
    // An order saved by an older build that had Change station.
    let older = choices(r#"{"order":["change-station","reload"],"on":{"change-station":false}}"#);
    assert_eq!(ids(&ordered(&older, false))[0], "reload");
    // Unreadable or partial storage falls back to the defaults.
    assert_eq!(choices("{}"), Choices::default());
    assert!(serde_json::from_str::<Choices>("not json").is_err());
    let round: Choices = serde_json::from_str(&serde_json::to_string(&stored).unwrap()).unwrap();
    assert_eq!(round, stored);
}

#[test]
fn a_tool_says_what_it_uses() {
    assert_eq!(uses_line(&[]), None);
    assert_eq!(
        uses_line(info(Tool::AntennaAim).uses).as_deref(),
        Some("Uses motion sensors, location and a timer while open")
    );
    assert_eq!(
        uses_line(info(Tool::MicControls).uses).as_deref(),
        Some("Uses the microphone while open")
    );
}

/// Safety controls are never tools: no tool is named for one, and the menu
/// code and Reload call nothing that sends a command or
/// writes to the station.
#[test]
fn no_tool_is_a_safety_control_or_sends_anything() {
    const SAFETY_WORDS: [&str; 12] = [
        "abort", "launch", "fire", "ignit", "arm", "disarm", "vent", "fill", "valve", "command",
        "sequence", "power",
    ];
    for info in TOOLS {
        for word in info
            .label
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .chain(info.id.split('-'))
        {
            assert!(
                !SAFETY_WORDS.iter().any(|bad| word.starts_with(bad)),
                "{} looks like a safety control",
                info.id
            );
        }
    }
    const SENDS: [&str; 16] = [
        "send_cmd",
        "send_owned",
        "send_confirmed_cmd",
        "send_primary_request",
        "command_click",
        "command_pointer",
        "command_touch",
        "command_mouse",
        "command_key",
        "http_post",
        "http_put",
        "http_delete",
        "data-safety-control",
        "abort_press",
        "\"Abort\"",
        "Launch",
    ];
    let menu_source = include_str!("tools_menu.rs");
    let dashboard = include_str!("../dashboard_component.rs");
    let between = |text: &'static str, from: &str, to: &str| -> &'static str {
        let start = text
            .find(from)
            .unwrap_or_else(|| panic!("{from} not found"));
        let end = start
            + text[start..]
                .find(to)
                .unwrap_or_else(|| panic!("{to} not found"));
        &text[start..end]
    };
    let parts = [
        (
            "tools list and menu",
            menu_source.split("#[cfg(test)]").next().unwrap(),
        ),
        (
            "dashboard Tools menu",
            between(
                dashboard,
                "details {class:\"gs26-utility-menu\"",
                "let abort_control",
            ),
        ),
        (
            "Reload",
            between(dashboard, "let reload_button: Element", "fn start_gps_js"),
        ),
    ];
    for (name, part) in parts {
        for call in SENDS {
            assert!(!part.contains(call), "{name} contains {call}");
        }
    }
}

/// Off means no work: each tool's view or panel is gated on its switch, so
/// a tool that is off never mounts and starts no sensor, location,
/// microphone or timer.
#[test]
fn every_tool_view_is_gated_on_its_switch() {
    let dashboard = include_str!("../dashboard_component.rs");
    let mount = dashboard
        .find("antenna_aiming::AntennaAiming {")
        .expect("antenna aim view");
    assert_eq!(
        dashboard.matches("antenna_aiming::AntennaAiming {").count(),
        1
    );
    let gate = dashboard[..mount].rfind("if ").unwrap();
    assert!(dashboard[gate..mount].starts_with("if antenna_aim_open {"));
    // Compared without spaces and closing brackets, so formatting does not matter.
    let squash = |text: &str| text.split_whitespace().collect::<String>();
    assert!(squash(dashboard).contains(&squash(
        "let antenna_aim_open = tools_menu::open(tools_menu::Tool::AntennaAim, *antenna_aiming.read()"
    )));
    let mic = include_str!("../media/mic_controls.rs");
    assert!(squash(mic).contains(&squash(
        "super::tools_menu::open(super::tools_menu::Tool::MicControls, *MIC_CONTROLS_OPEN.read()"
    )));
    let panel = &mic[mic.find("fn MicControlsPanel").unwrap()..];
    assert!(panel.contains("if !is_open() {"));
    let workspace = include_str!("workspace.rs");
    assert!(squash(workspace).contains(&squash(
        "&& super::tools_menu::enabled(super::tools_menu::Tool::SplitView)"
    )));
    // Every switchable tool with a view is covered above.
    for info in TOOLS.iter().filter(|info| !info.uses.is_empty()) {
        assert!(
            matches!(info.tool, Tool::AntennaAim | Tool::MicControls),
            "{} uses something but has no gate test",
            info.id
        );
    }
}

#[test]
fn the_menu_names_no_tool_by_itself() {
    let dashboard = include_str!("../dashboard_component.rs");
    let menu_block = {
        let start = dashboard
            .find("details {class:\"gs26-utility-menu\"")
            .unwrap();
        let end = start + dashboard[start..].find("let abort_control").unwrap();
        &dashboard[start..end]
    };
    for info in TOOLS {
        assert!(
            !menu_block.contains(&format!("\"{}\"", info.label)),
            "the dashboard names {} itself",
            info.label
        );
    }
    assert!(menu_block.contains("tools_menu::ToolsMenuItems"));
}

/// The compass probe listens once, stops by itself and needs a heading,
/// not just tilt, since aiming needs a direction.
#[test]
fn the_compass_probe_stops_and_needs_a_heading() {
    for part in [
        "removeEventListener('deviceorientation',seen)",
        "removeEventListener('deviceorientationabsolute',seen)",
        "setTimeout(()=>finish(askable),3000)",
        "e.absolute===true&&Number.isFinite(e.alpha)",
        "Number.isFinite(e.webkitCompassHeading)",
    ] {
        assert!(COMPASS_PROBE.contains(part), "{part}");
    }
    // Nothing is held after the answer: no watch, no interval.
    assert!(!COMPASS_PROBE.contains("setInterval") && !COMPASS_PROBE.contains("geolocation"));
}

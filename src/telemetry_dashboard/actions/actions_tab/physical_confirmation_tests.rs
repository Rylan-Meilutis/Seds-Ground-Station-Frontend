use super::*;
#[test]
fn confirmed_off_is_not_illuminated_by_action_availability() {
    let style = |observed| {
        btn_style(
            "red",
            "black",
            "white",
            true,
            BlinkMode::None,
            observed,
            true,
        )
    };
    assert!(style(Some(true)).contains("opacity:1.0; filter:none;"));
    assert!(style(Some(true)).contains("box-shadow:0 0 14px red;"));
    let off = style(Some(false));
    assert!(off.contains("opacity:0.62;"));
    assert!(!off.contains("box-shadow:0 0 14px"));
    let unknown_output = btn_style("red", "black", "white", true, BlinkMode::None, None, false);
    assert!(unknown_output.contains("opacity:0.62;"));
    assert!(!unknown_output.contains("box-shadow:0 0 14px"));
    let locked_on = btn_style(
        "red",
        "black",
        "white",
        false,
        BlinkMode::None,
        Some(true),
        false,
    );
    assert!(
        locked_on.contains("box-shadow:0 0 14px red;"),
        "permissions do not change confirmed output state"
    );
}
#[test]
fn sending_a_valve_request_does_not_confirm_a_physical_output() {
    for cmd in [
        "Dump",
        "NormallyOpen",
        "Nitrogen",
        "Nitrous",
        "Pilot",
        "Igniter",
        "RetractPlumbing",
    ] {
        assert_eq!(merge_command_feedback(cmd, None, true), None, "{cmd}");
        assert_eq!(
            merge_command_feedback(cmd, Some(false), true),
            Some(false),
            "{cmd}"
        );
        assert_eq!(
            merge_command_feedback(cmd, Some(true), false),
            Some(true),
            "{cmd}"
        );
    }
    assert_eq!(merge_command_feedback("Postinit", None, true), Some(true));
}

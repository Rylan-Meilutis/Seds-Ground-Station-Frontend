use super::*;
#[test]
fn confirmed_off_is_not_illuminated_by_action_availability() {
    let class = |enabled, observed| action_card_class("#1f2937", enabled, observed, false);
    assert!(class(true, Some(true)).contains("is-on"));
    assert!(!class(true, Some(false)).contains("is-on"));
    assert!(!class(true, None).contains("is-on"));
    assert!(
        class(false, Some(true)).contains("is-on"),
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

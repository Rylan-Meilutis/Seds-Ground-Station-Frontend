use super::*;
#[test]
fn confirmed_off_is_not_illuminated_by_action_availability() {
    use super::super::tile_style::{OutputState, ROLE_TABLE, state_look};
    let class = |observed| action_card_class(false, OutputState::of(observed, false), false);
    assert!(class(Some(true)).contains("is-on"));
    assert!(!class(Some(false)).contains("is-on"));
    assert!(!class(None).contains("is-on"));
    let dump = ROLE_TABLE.get("valve_dump").unwrap();
    assert_eq!(
        state_look(dump, false, false, OutputState::Open),
        state_look(dump, false, true, OutputState::Open),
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

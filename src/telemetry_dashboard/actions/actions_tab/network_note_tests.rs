use super::*;
#[test]
fn underglow_labels_show_no_owner_text() {
    let waiting = "Waiting for network confirmation";
    let legacy_owner = "RF Board not reachable; applies when it reconnects";
    let cases = [
        (
            cosmetic_network_labels(false, Some(waiting)),
            (waiting, "Unconfirmed"),
        ),
        (
            cosmetic_network_labels(false, None),
            ("Unconfirmed", "Unconfirmed"),
        ),
        (
            cosmetic_network_labels(false, Some("  ")),
            ("Unconfirmed", "Unconfirmed"),
        ),
        (
            cosmetic_network_labels(true, Some(waiting)),
            ("Confirmed", "Unconfirmed"),
        ),
    ];
    for (labels, expected) in cases {
        assert_eq!(labels, expected);
        for text in [labels.0, labels.1] {
            assert!(
                !text.to_lowercase().contains("owner") && !text.contains("Board"),
                "{text}"
            );
        }
    }
    // An older backend's owner note is ignored, never shown.
    let control: super::super::ActionControl = serde_json::from_value(serde_json::json!({
        "cmd":"ToggleAvBayUnderglow","enabled":true,"blink":"none","actuated":null,"requested":true,
        "owner_note":legacy_owner
    }))
    .unwrap();
    assert!(control.network_note.is_none());
    assert_eq!(
        cosmetic_network_labels(false, control.network_note.as_deref()).0,
        "Unconfirmed"
    );
}
#[test]
fn network_note_deserializes_and_defaults_to_none() {
    let control: super::super::ActionControl = serde_json::from_value(serde_json::json!({
        "cmd":"ToggleAvBayUnderglow","enabled":true,"blink":"none","actuated":null,"requested":true,
        "network_note":"Waiting for network confirmation"
    }))
    .unwrap();
    assert_eq!(
        control.network_note.as_deref(),
        Some("Waiting for network confirmation")
    );
    let legacy: super::super::ActionControl = serde_json::from_value(serde_json::json!({
        "cmd":"ToggleAvBayUnderglow","enabled":true,"blink":"none","actuated":null
    }))
    .unwrap();
    assert!(legacy.network_note.is_none());
}

//! Where things live: the note on where settings are kept (one page).

const SETTINGS: &str = include_str!("layout_settings_tab.rs");

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

#[test]
fn where_settings_are_kept_is_one_note_in_maintenance_storage() {
    assert_eq!(count(SETTINGS, "data-settings-saved-note"), 1);
    let maintenance = SETTINGS
        .find("active_settings_tab.read().as_str() == \"maintenance\"")
        .expect("Maintenance section");
    let note = SETTINGS.find("data-settings-saved-note").unwrap();
    let storage = SETTINGS[maintenance..].find("{section_storage}").unwrap() + maintenance;
    assert!(note > storage, "the note sits in Maintenance → Storage");
    // Not under the Client list, the Ground Station list or the first page.
    for gone in [
        "Shared by every client of this station.",
        "\"Saved on this device.\"",
    ] {
        assert!(!SETTINGS.contains(gone), "{gone}");
    }
}

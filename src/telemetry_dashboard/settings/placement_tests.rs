//! Where two things live: the note on where settings are kept (one page) and
//! the account page (one implementation, opened from the sidebar and from
//! the Account row in Settings).

const SETTINGS: &str = include_str!("layout_settings_tab.rs");
const ACCOUNT: &str = include_str!("account_settings.rs");
const DASHBOARD: &str = include_str!("../dashboard_component.rs");
const RAIL: &str = include_str!("../page_layout/navigation_rail.rs");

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

#[test]
fn the_account_page_has_one_implementation_and_settings_only_opens_it() {
    // Settings has no Account section of its own, only the row.
    assert!(!SETTINGS.contains("active_settings_tab.read().as_str() == \"account\""));
    assert!(!SETTINGS.contains("AccountSettings"));
    assert!(!SETTINGS.contains("ProximityUserSettings"));
    assert!(!SETTINGS.contains("active_settings_tab.set(\"account\""));
    assert!(SETTINGS.contains("if key == \"account\" { open_account() }"));
    // The dialog is placed once, above the page and Settings; the old panel
    // inside the page is gone, and the sidebar opens the same dialog.
    assert_eq!(count(DASHBOARD, "account_settings::AccountDialog"), 1);
    assert!(!DASHBOARD.contains("AccountPanel"));
    assert!(!DASHBOARD.contains("account_settings::AccountSettings"));
    assert!(RAIL.contains("view.open_account()"));
    // The account content is drawn by AccountPage alone.
    assert_eq!(count(ACCOUNT, "AccountSettings { theme"), 1);
    assert_eq!(count(ACCOUNT, "ProximityUserSettings {}"), 1);
    assert!(ACCOUNT.contains("role: \"dialog\""));
    assert!(ACCOUNT.contains("history.pushState({ [MARK]: true }"));
}

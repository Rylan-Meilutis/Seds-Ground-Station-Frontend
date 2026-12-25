//! The line under each Settings section names only what that section holds.
//! Each description is built from this one table; every item carries a marker
//! (a component or title from that section's code), and the test below checks
//! that the marker is inside that section. Moving a control out of a section
//! fails the test until its description is updated.

/// When an item is on screen. A description never names an item that the
/// section does not show here: the app icon only in the installed apps, the
/// station-bound items only on a station's dashboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Shown {
    Always,
    /// Installed apps only (the browser cannot change its icon).
    Native,
    /// Only while Settings is open on a station's dashboard.
    Connected,
}

/// One thing a section holds: the words shown, and the code that shows it.
pub(super) struct Item {
    pub text: &'static str,
    /// Read only by the test that checks the section's code.
    #[cfg_attr(not(test), allow(dead_code))]
    pub marker: &'static str,
    pub shown: Shown,
}

const fn item(text: &'static str, marker: &'static str) -> Item {
    Item {
        text,
        marker,
        shown: Shown::Always,
    }
}

const fn native_item(text: &'static str, marker: &'static str) -> Item {
    Item {
        text,
        marker,
        shown: Shown::Native,
    }
}

const fn connected_item(text: &'static str, marker: &'static str) -> Item {
    Item {
        text,
        marker,
        shown: Shown::Connected,
    }
}

/// Where Settings is open: what decides which items are on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Context {
    pub native: bool,
    pub connected: bool,
}

impl Context {
    pub(super) fn here(connected: bool) -> Self {
        Self {
            native: !cfg!(target_arch = "wasm32"),
            connected,
        }
    }
    fn shows(self, item: &Item) -> bool {
        match item.shown {
            Shown::Always => true,
            Shown::Native => self.native,
            Shown::Connected => self.connected,
        }
    }
}

/// Settings > Client, by section id (layout_settings_tab.rs).
pub(super) const CLIENT: &[(&str, &[Item])] = &[
    (
        "account",
        &[
            item("sign in or out", "AccountSettings"),
            connected_item("proximity lock on this device", "ProximityUserSettings"),
        ],
    ),
    (
        "layout",
        &[
            connected_item("Pages", "Arrange pages"),
            connected_item("dashboard cards", "Arrange dashboard"),
            item("navigation", "\"Navigation\""),
        ],
    ),
    (
        "tools",
        &[item("Tools menu items and order", "ToolsSettings")],
    ),
    (
        "general",
        &[
            item("Viewing mode", "\"Viewing mode\""),
            item("language", "language_title"),
            item("time", "time_format_title"),
            item("theme", "theme_title"),
            native_item("app icon", "AppIconSetting"),
            item("reopening Settings", "Reopen Settings where I left off"),
        ],
    ),
    (
        "map",
        &[
            item("Units", "units_title"),
            item("your location", "user_location_title"),
            item("offline tiles", "prefetch_title"),
        ],
    ),
    (
        "telemetry",
        &[
            item("Network view", "section_network"),
            item("alerts", "remote_alert_ack_title"),
            item("charts", "section_charts"),
            item("calibration samples", "calibration_samples_title"),
        ],
    ),
    ("data", &[item("Data filters", "section_data_filters")]),
    (
        "keyboard",
        &[item("Desktop shortcuts", "desktop_keyboard_settings")],
    ),
    (
        "history",
        &[item("How much history to keep and show", "HistorySettings")],
    ),
    (
        "maintenance",
        &[
            item("Logs", "section_logs"),
            item("caches", "section_cache_control"),
            item("storage", "section_storage"),
            item("reset", "reset_app_data_title"),
        ],
    ),
    (
        "watch",
        &[item("Watch pages and voice", "WatchSettingsSection")],
    ),
    ("station", &[item("Choose a station", "station_chooser")]),
    ("about", &[item("Version and credits", "VersionTab")]),
];

/// Settings > Ground Station, by section key (station_settings.rs).
pub(super) const STATION: &[(&str, &[Item])] = &[
    ("mission", &[item("Fill targets", "MissionSettings")]),
    (
        "motor",
        &[item(
            "Motor file, grain, FlightForge version",
            "FileDetailsSection {",
        )],
    ),
    (
        "loadcells",
        &[
            item("Zeroing", "LoadcellZeroSettings"),
            item("DAQ input", "LoadcellInputControls"),
            item("fill source", "FillSourceSetting"),
            item("reference", "McpVrefSetting"),
            item("calibration", "Open Calibration page"),
        ],
    ),
    (
        "sequences",
        &[item(
            "GSE sequences and pressure limits",
            "GseConfiguration",
        )],
    ),
    (
        "flight",
        &[
            item("Apogee planner", "ApogeePlannerSettings"),
            item("signal loss", "LosSettingsPanel"),
        ],
    ),
    (
        "weather",
        &[
            item("Simulator weather sources", "WeatherSettings"),
            item("manual entry", "WeatherSettings"),
        ],
    ),
    (
        "network",
        &[
            item("Shared settings", "PairedSettings"),
            item("clocks", "Station clocks"),
        ],
    ),
    (
        "safety",
        &[
            item("Proximity lock", "ProximityStatusPanel"),
            item("safety rules", "AboutSafety"),
        ],
    ),
    (
        "mode",
        &[
            item("Operating mode", "StationModeSettings"),
            item("simulation", "FirmwareSimPanel"),
        ],
    ),
    (
        "users",
        &[item(
            "Accounts, roles, permissions, passwords",
            "UsersAndPermissions",
        )],
    ),
    (
        "pairing",
        &[
            item("RRLS or primary", "StationPairingAdmin"),
            item("extra hardware", "DevicePairingAdmin"),
        ],
    ),
    (
        "locations",
        &[item(
            "Stations, pad, FC launch site, rocket",
            "StationPositionsAdmin",
        )],
    ),
    (
        "sequence_access",
        &[item("Who may run each sequence", "SequenceAccessAdmin")],
    ),
    (
        "physical_panel",
        &[item(
            "Panel button assignments, press test",
            "PhysicalPanelAdmin",
        )],
    ),
    (
        "power",
        &[item("Reboot or power off the station", "StationPowerAdmin")],
    ),
];

fn join<'a>(items: impl Iterator<Item = &'a Item>) -> String {
    let mut text = items.map(|item| item.text).collect::<Vec<_>>().join(", ");
    if let Some(first) = text.get(..1) {
        text.replace_range(..1, &first.to_uppercase());
    }
    text
}

fn find(table: &[(&str, &[Item])], id: &str, context: Context) -> String {
    table
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, items)| join(items.iter().filter(|item| context.shows(item))))
        .unwrap_or_default()
}

/// The parts of a client section, each with a capital, for the list's
/// expandable rows.
pub(super) fn client_items(id: &str, context: Context) -> Vec<String> {
    parts(CLIENT, id, context)
}

fn parts(table: &[(&str, &[Item])], id: &str, context: Context) -> Vec<String> {
    table
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, items)| {
            items
                .iter()
                .filter(|item| context.shows(item))
                .map(|item| {
                    let mut text = item.text.to_string();
                    if let Some(first) = text.get(..1) {
                        text.replace_range(..1, &first.to_uppercase());
                    }
                    text
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The parts of a Ground Station section (its expandable row).
pub(super) fn station_items(key: &str) -> Vec<String> {
    parts(
        STATION,
        key,
        Context {
            native: true,
            connected: true,
        },
    )
}

pub(super) fn client(id: &str, context: Context) -> String {
    find(CLIENT, id, context)
}

/// Station sections exist only on a station's dashboard.
pub(super) fn station(key: &str) -> String {
    find(
        STATION,
        key,
        Context {
            native: true,
            connected: true,
        },
    )
}

/// Account starts with who is signed in.
pub(super) fn account(status: &str, context: Context) -> String {
    let items = client("account", context);
    let mut lower = items.clone();
    if let Some(first) = lower.get(..1) {
        lower.replace_range(..1, &first.to_lowercase());
    }
    format!("{status} · {lower}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The source of one client section: from its `== "<id>"` test to the next one.
    /// Account is its own page (account_settings.rs), opened from its row.
    fn client_block(id: &str) -> String {
        if id == "account" {
            return include_str!("account_settings.rs").to_owned();
        }
        let source = include_str!("layout_settings_tab.rs");
        let open = format!("active_settings_tab.read().as_str() == \"{id}\"");
        let start = source
            .find(&open)
            .unwrap_or_else(|| panic!("no Settings section {id}"));
        let rest = &source[start + open.len()..];
        let end = rest
            .find("active_settings_tab.read().as_str() == \"")
            .unwrap_or(rest.len());
        rest[..end].to_owned()
    }

    /// The source of a station section, including categories rendered outside
    /// the legacy settings body.
    fn station_block(key: &str, variant: &str) -> String {
        let source = include_str!("station_settings.rs");
        if key == "motor" {
            assert!(source.contains("if choices.contains(section.key()) {select_readout::Cards"));
            return include_str!("station_settings/select_readout.rs").to_owned();
        }
        if key == "mode" {
            let start = source.find("if section==StationSection::Mode {").unwrap();
            return source[start..start + 700].to_owned();
        }
        let open = format!("StationSection::{variant}=>rsx!");
        let start = source
            .find(&open)
            .unwrap_or_else(|| panic!("no station section {variant}"));
        let rest = &source[start + open.len()..];
        let end = rest.find("StationSection::").unwrap_or(rest.len());
        rest[..end].to_owned()
    }

    fn variant(key: &str) -> &'static str {
        match key {
            "mission" => "Mission",
            "motor" => "Motor",
            "loadcells" => "Loadcells",
            "sequences" => "Sequences",
            "flight" => "Flight",
            "weather" => "Weather",
            "network" => "Network",
            "safety" => "Safety",
            "mode" => "Mode",
            "users" => "Users",
            "pairing" => "Pairing",
            "locations" => "Locations",
            "sequence_access" => "SequenceAccess",
            "physical_panel" => "PhysicalPanel",
            "power" => "Power",
            other => panic!("unknown station section {other}"),
        }
    }

    #[test]
    fn every_item_named_in_a_client_description_is_in_that_section() {
        for (id, items) in CLIENT {
            let block = client_block(id);
            for item in *items {
                assert!(
                    block.contains(item.marker),
                    "Settings > {id} says \"{}\" but has no {}",
                    item.text,
                    item.marker
                );
            }
        }
    }

    #[test]
    fn every_item_named_in_a_station_description_is_in_that_section() {
        for (key, items) in STATION {
            let block = station_block(key, variant(key));
            for item in *items {
                assert!(
                    block.contains(item.marker),
                    "Ground Station > {key} says \"{}\" but has no {}",
                    item.text,
                    item.marker
                );
            }
        }
    }

    #[test]
    fn every_section_has_a_description_and_moved_blocks_are_gone() {
        use super::super::settings_navigation::StationSection;
        for section in StationSection::ALL {
            assert!(!station(section.key()).is_empty(), "{}", section.key());
        }
        assert_eq!(station("motor"), "Motor file, grain, FlightForge version");
        // Running a simulation, the fire archive and this device's proximity
        // lock are not station settings.
        let station_source = include_str!("station_settings.rs");
        for moved in [
            "FlightSimPanel",
            "FireArchivePanel",
            "ProximityUserSettings",
        ] {
            assert!(
                !station_source.contains(moved),
                "{moved} is back in Settings"
            );
        }
        assert_eq!(
            station("flight"),
            "Apogee planner, signal loss",
            "no simulations under Flight"
        );
        let everywhere = Context {
            native: true,
            connected: true,
        };
        assert_eq!(
            account("Signed in as ada", everywhere),
            "Signed in as ada · sign in or out, proximity lock on this device"
        );
    }

    #[test]
    fn a_description_leaves_out_what_is_not_on_screen_here() {
        let browser = Context {
            native: false,
            connected: true,
        };
        let app = Context {
            native: true,
            connected: true,
        };
        let chooser = Context {
            native: true,
            connected: false,
        };
        // The browser has no app icon picker.
        assert_eq!(
            client("general", browser),
            "Viewing mode, language, time, theme, reopening Settings"
        );
        assert_eq!(
            client("general", app),
            "Viewing mode, language, time, theme, app icon, reopening Settings"
        );
        // Before connecting, Layout has only navigation and Account no
        // proximity lock.
        assert_eq!(client("layout", chooser), "Navigation");
        assert_eq!(
            account("Not signed in", chooser),
            "Not signed in · sign in or out"
        );
        // Only station-bound and native-only items are conditional.
        for (id, items) in CLIENT {
            for item in *items {
                match item.marker {
                    "AppIconSetting" => assert_eq!(item.shown, Shown::Native),
                    "ProximityUserSettings" | "Arrange pages" | "Arrange dashboard" => {
                        assert_eq!(item.shown, Shown::Connected, "{id}")
                    }
                    _ => assert_eq!(item.shown, Shown::Always, "{id}: {}", item.text),
                }
            }
        }
    }
}

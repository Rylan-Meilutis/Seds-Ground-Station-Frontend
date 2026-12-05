//! Which Settings > Ground Station controls this account may change, as the
//! station serves it (`GET /api/station/settings/access`, GroundStation26
//! `docs/backend/settings-access.md`). A setting the account may not change
//! is not shown at all, and a section left with none is not listed. An
//! administrator sees everything. The station still refuses any write it
//! does not allow; this only decides what is shown.
use dioxus::prelude::*;
use serde::Deserialize;

pub(crate) const PATH: &str = "/api/station/settings/access";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Setting {
    pub id: String,
    pub section: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub requires: Vec<Vec<String>>,
    #[serde(default)]
    pub editable: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Access {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub settings: Vec<Setting>,
}

impl Access {
    /// Whether the station lets this account change `id`.
    pub(crate) fn editable(&self, id: &str) -> bool {
        self.settings.iter().any(|s| s.id == id && s.editable)
    }
    /// Whether any setting in `section` is editable.
    pub(crate) fn section_editable(&self, section: &str) -> bool {
        self.settings
            .iter()
            .any(|s| s.section == section && s.editable)
    }
}

/// What the settings page knows: still reading, read, or why not.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Known {
    Loading,
    Loaded(Access),
    Failed(String),
}

/// The latest list for the signed-in account (replaced when it changes).
pub(crate) static ACCESS: GlobalSignal<Known> = Signal::global(|| Known::Loading);

/// `id` is shown: always for an administrator, else when the station says
/// so. Nothing is shown while the list is unknown.
pub(crate) fn shows(known: &Known, admin: bool, id: &str) -> bool {
    admin || matches!(known, Known::Loaded(access) if access.editable(id))
}

/// `section` is listed: always for an administrator, else when it holds at
/// least one setting this account may change.
pub(crate) fn section_shown(known: &Known, admin: bool, section: &str) -> bool {
    admin || matches!(known, Known::Loaded(access) if access.section_editable(section))
}

fn admin() -> bool {
    crate::auth::is_admin()
}

/// [`shows`] for the current account.
pub(in crate::telemetry_dashboard) fn can(id: &str) -> bool {
    shows(&ACCESS.read(), admin(), id)
}

/// Any of `ids` is shown (a card holding several settings).
pub(in crate::telemetry_dashboard) fn can_any(ids: &[&str]) -> bool {
    let known = ACCESS.read();
    let admin = admin();
    ids.iter().any(|id| shows(&known, admin, id))
}

/// [`section_shown`] for the current account.
pub(in crate::telemetry_dashboard) fn section(section: &str) -> bool {
    section_shown(&ACCESS.read(), admin(), section)
}

/// Who the list is for: a change re-reads it.
pub(in crate::telemetry_dashboard) fn identity() -> String {
    let status = crate::auth::current_status();
    format!(
        "{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        status.authenticated,
        status.anonymous,
        status.username,
        status.roles,
        status.permissions,
        status.allowed_commands,
        status.can_view_calibration,
        status.can_edit_calibration,
        status.can_edit_simulator_settings
    )
}

/// Reads the list once when mounted; keyed by [`identity`] so a different
/// account (or changed permissions) reads it again.
#[component]
pub(in crate::telemetry_dashboard) fn AccessLoader(reload: u64) -> Element {
    let factory = super::station_settings_request::use_factory();
    use_effect(move || {
        let _ = reload;
        *ACCESS.write() = Known::Loading;
        spawn(async move {
            match factory.get::<Access>(PATH).await {
                Err(_) if !factory.current() => {}
                Ok(access) => *ACCESS.write() = Known::Loaded(access),
                Err(error) => *ACCESS.write() = Known::Failed(error),
            }
        });
    });
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_contract::decode;

    fn known(name: &str) -> Known {
        Known::Loaded(decode(&format!("settings-access/{name}")))
    }

    const SECTIONS: [&str; 8] = [
        "mission",
        "loadcells",
        "sequences",
        "flight",
        "network",
        "safety",
        "mode",
        "administration",
    ];

    fn visible(known: &Known, admin: bool) -> Vec<&'static str> {
        SECTIONS
            .into_iter()
            .filter(|s| section_shown(known, admin, s))
            .collect()
    }

    #[test]
    fn a_viewer_sees_only_its_own_devices_proximity_choice() {
        let viewer = known("viewer");
        assert_eq!(visible(&viewer, false), ["safety"]);
        assert!(shows(&viewer, false, "proximity_participation"));
        for id in [
            "fill_targets",
            "flight_profile",
            "kg50_input",
            "gse_config",
            "los_prediction",
            "proximity_settings",
            "station_mode",
            "station_clocks",
            "parameter:n2o_regulator_set_psi",
        ] {
            assert!(!shows(&viewer, false, id), "{id}");
        }
    }

    #[test]
    fn an_operator_sees_what_its_permissions_allow() {
        let operator = known("operator");
        assert_eq!(
            visible(&operator, false),
            [
                "mission",
                "loadcells",
                "sequences",
                "flight",
                "network",
                "safety",
                "mode"
            ]
        );
        for id in [
            "fill_targets",
            "fill_source",
            "gse_config",
            "apogee_planner_run",
            "flight_sim",
            "paired_settings",
            "station_mode",
            "parameter:n2o_regulator_set_psi",
        ] {
            assert!(shows(&operator, false, id), "{id}");
        }
        // Its command list holds Abort and StationMode only.
        for id in [
            "plumbing_drive",
            "kg50_input",
            "mcp_vref",
            "auto_zero",
            "apogee_planner_settings",
            "los_prediction",
            "station_pairing",
            "station_clocks",
            "proximity_settings",
            "firmware_sim",
            "administration",
        ] {
            assert!(!shows(&operator, false, id), "{id}");
        }
    }

    #[test]
    fn an_administrator_sees_everything_even_before_the_list_arrives() {
        let admin = known("admin");
        assert_eq!(visible(&admin, true), SECTIONS);
        let Known::Loaded(list) = &admin else {
            unreachable!()
        };
        assert!(list.settings.iter().all(|s| s.editable));
        assert_eq!(visible(&Known::Loading, true), SECTIONS);
        assert!(shows(
            &Known::Failed("HTTP 500".into()),
            true,
            "los_prediction"
        ));
    }

    #[test]
    fn nothing_is_shown_while_the_list_is_unknown_or_unreadable() {
        for known in [Known::Loading, Known::Failed("HTTP 404".into())] {
            assert!(visible(&known, false).is_empty());
            assert!(!shows(&known, false, "fill_targets"));
        }
        // An id the station does not list is not shown.
        assert!(!shows(&known("operator"), false, "no_such_setting"));
    }
}

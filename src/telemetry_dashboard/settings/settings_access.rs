//! Which Settings > Ground Station controls this account may change, as the
//! station serves it (`GET /api/station/settings/access`, GroundStation26
//! `docs/backend/settings-access.md`). A setting the account may not change
//! is not shown at all, and a section left with none is not listed. An
//! administrator sees everything. The station still refuses any write it
//! does not allow; this only decides what is shown.
use crate::app::session_view::{AccessStamp, access_stamp};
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
    #[serde(default)]
    help: Option<serde_json::Value>,
    #[serde(default)]
    choices: Option<serde_json::Value>,
    /// `required` or `none` (setting_confirm); absent on older stations.
    #[serde(default)]
    pub confirm: Option<String>,
    /// What a change affects, shown in the confirmation.
    #[serde(default)]
    pub affects: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Access {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// The app-local ids (`app:<section>.<name>`) whose confirmed change the
    /// station audits; any other `app:` id is refused there.
    #[serde(default)]
    pub app_settings: Vec<String>,
}

impl Access {
    /// Whether the station lets this account change `id`.
    pub(crate) fn editable(&self, id: &str) -> bool {
        self.settings.iter().any(|s| s.id == id && s.editable)
    }
    // Site preferences are also readable. Opening this section does not
    // admit the account to any of its ordinary equipment editors.
    fn site_visible(&self, section: &str) -> bool {
        self.settings
            .iter()
            .any(|s| s.section == section && s.id.starts_with("parameter:site."))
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

struct AccessRead {
    stamp: AccessStamp,
    scope: String,
    known: Known,
}

#[derive(Default)]
pub(super) struct AccessCache {
    request: u64,
    read: Option<AccessRead>,
}

impl AccessCache {
    fn begin(&mut self, stamp: AccessStamp, scope: String) -> u64 {
        self.request = self.request.wrapping_add(1);
        self.read = Some(AccessRead {
            stamp,
            scope,
            known: Known::Loading,
        });
        self.request
    }

    fn finish(&mut self, request: u64, reply: Result<Access, String>) {
        if self.request == request
            && let Some(read) = &mut self.read
        {
            read.known = match reply {
                Ok(access) => Known::Loaded(access),
                Err(reason) => Known::Failed(reason),
            };
        }
    }

    pub(super) fn for_scope(&self, stamp: AccessStamp, scope: Option<&str>) -> &Known {
        self.read
            .as_ref()
            .filter(|read| {
                read.stamp == stamp && scope.is_none_or(|key| key == read.scope.as_str())
            })
            .map_or(&Known::Loading, |read| &read.known)
    }

    // Hide a retired reply even before the replacement loader's effect runs.
    pub(super) fn current(&self) -> &Known {
        self.for_scope(access_stamp(), None)
    }
}

pub(super) static ACCESS: GlobalSignal<AccessCache> = Signal::global(AccessCache::default);

/// `id` is shown: always for an administrator, else when the station says
/// so. Nothing is shown while the list is unknown.
pub(crate) fn shows(known: &Known, admin: bool, id: &str) -> bool {
    admin || matches!(known, Known::Loaded(access) if access.editable(id))
}

/// `section` is listed: always for an administrator, else when it holds at
/// least one setting this account may change.
pub(crate) fn section_shown(known: &Known, admin: bool, section: &str) -> bool {
    admin
        || matches!(known, Known::Loaded(access) if access.section_editable(section) || access.site_visible(section))
}

pub(super) fn site_reader_only(known: &Known, admin: bool, section: &str) -> bool {
    !admin
        && matches!(known, Known::Loaded(access) if access.site_visible(section)
        && !access.settings.iter().any(|s| s.section == section && s.editable && !s.id.starts_with("parameter:site.")))
}

/// Station text can decorate an existing form. Unknown source values cannot
/// add a choice, change its order or change whether it is selectable.
pub(super) fn presentation(cache: &AccessCache, id: &str) -> Option<Setting> {
    presentation_for(cache.current(), id)
}

fn presentation_for(known: &Known, id: &str) -> Option<Setting> {
    let Known::Loaded(catalog) = known else {
        return None;
    };
    let mut found = catalog.settings.iter().filter(|row| row.id == id);
    let row = found.next()?;
    if found.next().is_some() || (row.help.is_none() && row.choices.is_none()) {
        return None;
    }
    Some(row.clone())
}

impl Setting {
    pub(super) fn help_text(&self) -> Option<&str> {
        self.help
            .as_ref()?
            .as_str()
            .filter(|s| !s.trim().is_empty())
    }

    pub(super) fn describe_options(&self, options: &mut [super::form_controls::SelectOption]) {
        let Some(rows) = self.choices.as_ref().and_then(serde_json::Value::as_array) else {
            return;
        };
        for option in options {
            let mut matching = rows.iter().filter(|row| {
                row.get("value").and_then(serde_json::Value::as_str) == Some(option.value.as_str())
            });
            let Some(row) = matching.next() else {
                continue;
            };
            if matching.next().is_some() {
                continue;
            }
            if let Some(label) = row
                .get("label")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                option.label = label.to_owned();
            }
        }
    }
}

fn admin() -> bool {
    crate::auth::is_admin()
}

/// [`shows`] for the current account.
pub(in crate::telemetry_dashboard) fn can(id: &str) -> bool {
    shows(ACCESS.read().current(), admin(), id)
}

/// Any of `ids` is shown (a card holding several settings).
pub(in crate::telemetry_dashboard) fn can_any(ids: &[&str]) -> bool {
    let cache = ACCESS.read();
    let known = cache.current();
    let admin = admin();
    ids.iter().any(|id| shows(known, admin, id))
}

/// [`section_shown`] for the current account.
pub(in crate::telemetry_dashboard) fn section(section: &str) -> bool {
    section_shown(ACCESS.read().current(), admin(), section)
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

pub(in crate::telemetry_dashboard) fn response_reason(body: &str) -> Option<String> {
    let parsed = serde_json::from_str::<serde_json::Value>(body);
    let reason = match &parsed {
        Ok(value) => ["reason", "message", "error"]
            .iter()
            .find_map(|key| value[key].as_str().filter(|text| !text.trim().is_empty()))
            .or_else(|| value.as_str()),
        Err(_) => {
            let text = body.trim();
            (!text.starts_with(['<', '{', '['])).then_some(text)
        }
    };
    reason
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

fn read_reply(status: u16, body: &str) -> Result<Access, String> {
    if (200..300).contains(&status) {
        return serde_json::from_str(body).map_err(|_| "Unreadable settings access.".into());
    }
    Err(response_reason(body)
        .unwrap_or_else(|| format!("Settings access unavailable (HTTP {status}).")))
}

/// The parent keys this read independently of its editable forms.
#[component]
pub(super) fn AccessLoader(stamp: AccessStamp, scope: String) -> Element {
    let factory = super::station_settings_request::use_factory();
    use_effect(move || {
        let request = ACCESS.write().begin(stamp, scope.clone());
        spawn(async move {
            // Keep the original ordinary read owner and route epoch. Read the HTTP
            // status and refusal before the general export transport formats them.
            let read = super::station_settings_request::bounded(async {
                let owner = factory.capture()?;
                let context =
                    super::incoming_epoch::context_for_path(PATH, owner.has_ordinary_policy());
                let reply =
                    super::recording_download::saved_response_captured(PATH, owner, context)
                        .await
                        .map_err(|_| "Could not read settings access.".to_owned())?;
                read_reply(reply.status, &reply.text)
            })
            .await;
            if factory.current() && ACCESS.peek().request == request {
                ACCESS.write().finish(request, read);
            }
        });
    });
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_contract::decode;

    #[test]
    fn access_refusal_shows_the_station_reason_without_the_transport_body() {
        assert_eq!(
            response_reason("Desk access is paused."),
            Some("Desk access is paused.".into())
        );
        assert_eq!(response_reason("<html>unavailable</html>"), None);
        assert_eq!(
            read_reply(
                503,
                r#"{"reason":"Desk permissions unavailable.","private_detail":"invented fixture"}"#
            ),
            Err("Desk permissions unavailable.".into())
        );
        assert_eq!(
            read_reply(403, r#"{"reason":null}"#),
            Err("Settings access unavailable (HTTP 403).".into())
        );
        assert_eq!(
            read_reply(200, "unreadable"),
            Err("Unreadable settings access.".into())
        );
        assert_eq!(read_reply(200, r#"{"settings":[]}"#), Ok(Access::default()));
    }

    fn known(name: &str) -> Known {
        Known::Loaded(decode(&format!("settings-access/{name}")))
    }

    #[test]
    fn access_is_hidden_immediately_on_a_new_login_grant_or_read_scope() {
        let mut cache = AccessCache::default();
        let stamp = AccessStamp {
            login: 4,
            grants: 7,
        };
        let request = cache.begin(stamp, "original".into());
        cache.finish(request, Ok(Access::default()));
        assert!(matches!(cache.for_scope(stamp, None), Known::Loaded(_)));
        assert_eq!(cache.for_scope(stamp, Some("retry")), &Known::Loading);
        for replacement in [
            AccessStamp { login: 5, ..stamp },
            AccessStamp { grants: 8, ..stamp },
        ] {
            assert_eq!(cache.for_scope(replacement, None), &Known::Loading);
        }
    }

    #[test]
    fn a_new_account_cannot_inherit_the_previous_setting_confirmation() {
        use super::super::setting_confirm::{Level, declared_in};

        let mut cache = AccessCache::default();
        let stamp = AccessStamp {
            login: 4,
            grants: 7,
        };
        let request = cache.begin(stamp, "reader".into());
        let mut access = Access::default();
        access.settings.push(Setting {
            id: "example_units".into(),
            label: "Display units".into(),
            confirm: Some("none".into()),
            ..Default::default()
        });
        cache.finish(request, Ok(access));
        let prompt = |stamp| declared_in(cache.for_scope(stamp, None), "example_units");
        assert_eq!(prompt(stamp).label, "Display units");
        assert_eq!(prompt(stamp).level, Level::None);
        for changed in [
            AccessStamp { login: 5, ..stamp },
            AccessStamp { grants: 8, ..stamp },
        ] {
            assert_eq!(prompt(changed).level, Level::Required);
            assert_eq!(prompt(changed).label, "example units");
        }
    }

    #[test]
    fn an_earlier_access_reply_cannot_replace_a_newer_read_of_the_same_scope() {
        let mut cache = AccessCache::default();
        let stamp = AccessStamp::default();
        let first = cache.begin(stamp, "same".into());
        let second = cache.begin(stamp, "same".into());
        cache.finish(first, Ok(Access::default()));
        assert_eq!(cache.for_scope(stamp, None), &Known::Loading);
        cache.finish(second, Ok(Access::default()));
        cache.finish(first, Err("old refusal".into()));
        assert_eq!(
            cache.for_scope(stamp, None),
            &Known::Loaded(Access::default())
        );
        let retry = cache.begin(stamp, "retry".into());
        cache.finish(retry, Err("current refusal".into()));
        assert_eq!(
            cache.for_scope(stamp, None),
            &Known::Failed("current refusal".into())
        );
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
    #[test]
    fn configured_station_preferences_have_a_view_only_section_without_equipment_access() {
        let settings = vec![Setting {
            id: "parameter:site.rows".into(),
            section: "network".into(),
            label: "Display rows".into(),
            help: None,
            choices: None,
            requires: vec![],
            editable: false,
            confirm: Some("required".into()),
            affects: "Every display on this station.".into(),
        }];
        let visible = Known::Loaded(Access {
            version: 1,
            settings,
            app_settings: Vec::new(),
        });
        assert!(section_shown(&visible, false, "network"));
        assert!(site_reader_only(&visible, false, "network"));
        assert!(!shows(&visible, false, "parameter:site.rows"));
        assert!(!section_shown(&visible, false, "weather"));
        assert!(!site_reader_only(&visible, true, "network"));
    }
    #[test]
    fn supplied_text_only_renames_the_forms_existing_fixed_options() {
        let json = serde_json::json!({"settings":[{
            "id":"fixture_source","section":"network","label":"Room reference","editable":true,
            "help":"Show values < 2 & > 0.",
            "choices":[{"value":"far","label":"North display"},{"value":"extra","label":"Extra"},
            {"value":"near","label":"Indoor <span>"}]
        }]});
        let known = Known::Loaded(serde_json::from_value(json).unwrap());
        let copy = presentation_for(&known, "fixture_source").unwrap();
        assert_eq!(copy.help_text(), Some("Show values < 2 & > 0."));
        use super::super::form_controls::SelectOption;
        let mut options = vec![
            SelectOption::new("near", "Near"),
            SelectOption::new("far", "Far").disabled(true),
        ];
        copy.describe_options(&mut options);
        assert_eq!(
            options,
            vec![
                SelectOption::new("near", "Indoor <span>"),
                SelectOption::new("far", "North display").disabled(true)
            ]
        );
    }

    #[test]
    fn legacy_or_ambiguous_option_descriptions_keep_the_existing_text() {
        use super::super::form_controls::SelectOption;
        let known = |row| {
            Known::Loaded(serde_json::from_value(serde_json::json!({"settings":[row]})).unwrap())
        };
        let mut row =
            serde_json::json!({"id":"fixture_source","section":"network","label":"Room reference"});
        assert!(presentation_for(&known(row.clone()), "fixture_source").is_none());
        row["choices"] = serde_json::json!([{"value":"near","label":"First"},{"value":"near","label":"Second"},{"value":"far","label":" "}]);
        let mut options = vec![
            SelectOption::new("near", "Near"),
            SelectOption::new("far", "Far"),
        ];
        let before = options.clone();
        presentation_for(&known(row), "fixture_source")
            .unwrap()
            .describe_options(&mut options);
        assert_eq!(options, before);
    }
}

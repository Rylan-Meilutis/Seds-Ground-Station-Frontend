//! Shared station configuration; local presentation preferences stay in Client.
use super::settings_navigation::{self, StationSection};
use super::{
    ActionPolicyMsg, FillTargetsConfig,
    layout::{ActionsTabLayout, ThemeConfig},
};
use dioxus::prelude::*;
mod fill_source_choices;
mod select_readout;

#[component]
pub(in crate::telemetry_dashboard) fn GroundStationSettings(
    layout: ActionsTabLayout,
    action_policy: Signal<ActionPolicyMsg>,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    calibration_context: settings_navigation::CalibrationContext,
    abort_only_mode: bool,
    theme: ThemeConfig,
) -> Element {
    let mut revision = use_signal(|| 0_u64);
    let stamp = crate::app::session_view::use_access_stamp();
    let admin = current_account_is_admin();

    // What this account may change, from the station; read again for a
    // different account or changed permissions, and on Reload.
    let retired = use_signal(|| 0_u64);
    let mut retry_access = use_signal(|| 0_u64);
    let shared_scope = format!(
        "{}#{}#{}#{}",
        stamp.login,
        stamp.grants,
        revision(),
        super::station_mode_observer::connection_view_key()
    );
    let policy_view_key = super::station_mode_observer::view_key();
    let access_key = format!("{shared_scope}#{policy_view_key}#{}", retry_access());
    let known = super::settings_access::ACCESS
        .read()
        .for_scope(stamp, Some(&access_key))
        .clone();
    let scope = format!("{shared_scope}#{}", retired());
    let editor_key = format!(
        "station-settings-{}-{}-{policy_view_key}",
        stamp.login,
        revision()
    );
    let choice_result = use_signal(|| None::<select_readout::Observation>);
    let can_read = crate::auth::can_view_data();
    let choice_read = choice_result
        .read()
        .as_ref()
        .filter(|_| can_read)
        .and_then(|observation| observation.for_scope(&scope))
        .cloned()
        .unwrap_or(select_readout::Read::Loading);
    let choices = match &choice_read {
        select_readout::Read::Loaded(list) => list.clone(),
        _ => Default::default(),
    };
    let has_section = |item: StationSection| {
        item.offered(
            choices.contains(item.key()),
            super::settings_access::section_shown(&known, admin, item.key()),
        )
    };
    let selected = *settings_navigation::SECTION.read();
    let section = if has_section(selected) {
        selected
    } else {
        StationSection::ALL
            .into_iter()
            .find(|item| has_section(*item))
            .unwrap_or(StationSection::Mission)
    };
    // A key replaces a scope through Dioxus's keyed-iterator diff. A single
    // component key alone memoizes the same body and retains its old Factory.
    // Ordinary policy retirement refreshes only ordinary drafts. The section
    // chips and the separately owned mode control live outside that body, so
    // explicit backend repair stays reachable while it is closed.
    let open = *settings_navigation::SECTION_OPEN.read();
    // Keep the checklist's destination while its independently loaded catalogue arrives.
    let motor_requested = open && selected == StationSection::Motor;
    let waiting_for_motor =
        motor_requested && can_read && matches!(&choice_read, select_readout::Read::Loading);
    let has_known_section = StationSection::ALL.iter().any(|item| has_section(*item));
    // The header names the open page: follow a section this account cannot
    // see to the one actually shown.
    use_effect(use_reactive(
        (
            &open,
            &selected,
            &section,
            &has_known_section,
            &waiting_for_motor,
        ),
        |(open, selected, section, known, waiting)| {
            if open && known && !waiting && selected != section {
                *settings_navigation::SECTION.write() = section;
            }
        },
    ));
    let access_pending_or_failed =
        !admin && !matches!(known, super::settings_access::Known::Loaded(_));
    // Wide window: the list stays on the left beside the open page. Nothing
    // opens by itself: the page area waits until a row is picked.
    let wide = *settings_navigation::WIDE.read();
    let mut expanded = use_signal(std::collections::BTreeSet::<&'static str>::new);
    let groups: [(Option<&'static str>, &[StationSection]); 5] = [
        (None, &[StationSection::Mission, StationSection::Motor]),
        (
            Some("Hardware"),
            &[StationSection::Loadcells, StationSection::Sequences],
        ),
        (
            Some("Flight and weather"),
            &[StationSection::Flight, StationSection::Weather],
        ),
        (
            Some("Station"),
            &[
                StationSection::Network,
                StationSection::Safety,
                StationSection::Mode,
            ],
        ),
        (
            Some("Administration"),
            &[
                StationSection::Users,
                StationSection::Pairing,
                StationSection::Locations,
                StationSection::SequenceAccess,
                StationSection::PhysicalPanel,
                StationSection::Power,
            ],
        ),
    ];
    let grouped: Vec<(Option<&'static str>, Vec<StationSection>)> = groups
        .iter()
        .map(|(heading, items)| {
            (
                *heading,
                items
                    .iter()
                    .copied()
                    .filter(|item| has_section(*item))
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, items)| !items.is_empty())
        .collect();
    let current_section = open.then_some(section);
    // The list of categories, in groups; a caret opens a category's parts.
    let station_list = rsx! {
        nav {class:"gs26-settings-nav gs26-station-sections",aria_label:"Ground Station settings sections",
            for (group_key, (heading, items)) in crate::telemetry_dashboard::list_keys::keyed(grouped, |(h, _)| h.unwrap_or("main").to_string()) {
                div { class: "gs26-settings-group", key: "{group_key}",
                    if let Some(heading) = heading {
                        h3 { class: "gs26-settings-group-title", "{heading}" }
                    }
                    for (row_key, item) in crate::telemetry_dashboard::list_keys::keyed(items, |i| i.key().to_string()) {
                        {
                            let parts = super::section_descriptions::station_items(item.key());
                            let shown = expanded.read().contains(item.key());
                            rsx! {
                                div { class: "gs26-settings-row", key: "{row_key}",
                                    button {r#type:"button",class:"gs26-settings-row-open","data-station-section":item.key(),"aria-label":item.label(),title:"{item.summary()}",
                                        "aria-current": if current_section == Some(item) { "page" } else { "false" },
                                        onclick:move |_| { settings_navigation::leave_to_section(item); },
                                        svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:item.icon()}}
                                        span {"aria-hidden":"true","{item.label()}"}
                                    }
                                    if parts.len() > 1 {
                                        button { r#type: "button", class: "gs26-settings-row-caret", "aria-expanded": if shown { "true" } else { "false" },
                                            "aria-label": "Show the parts of {item.label()}",
                                            onclick: move |_| { let mut set = expanded.write(); if !set.remove(item.key()) { set.insert(item.key()); } },
                                            svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: "M6 9l6 6 6-6" } }
                                        }
                                    } else {
                                        span { class: "gs26-settings-chevron", "aria-hidden": "true", "›" }
                                    }
                                }
                                if shown && parts.len() > 1 {
                                    ul { class: "gs26-settings-subitems",
                                        for (part_key, part) in crate::telemetry_dashboard::list_keys::keyed(parts, |p| p.clone()) {
                                            li { key: "{part_key}",
                                                button { r#type: "button", "data-settings-subitem": "{part}",
                                                    onclick: {
                                                        let part = part.clone();
                                                        move |_| {
                                                            // Unsaved changes on another page ask first; the
                                                            // page then opens at its top.
                                                            if settings_navigation::leave_to_section(item) {
                                                                super::js_eval(&super::settings_header::scroll_to_part_js(&part));
                                                            }
                                                        }
                                                    },
                                                    "{part}"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    rsx! {super::station_mode_settings::ModeRequestNotice {theme:theme.clone()}
        style {{STATION_SETTINGS_CSS}}
        for (read_key, request_scope) in super::list_keys::keyed([access_key], String::clone) {
            super::settings_access::AccessLoader {key:"{read_key}",stamp,scope:request_scope}
        }
        if can_read {
            for (owner_key, owner) in super::list_keys::keyed([scope], String::clone) {
                select_readout::Loader {key:"{owner_key}",scope:owner.clone(),result:choice_result,retired}
            }
            match &choice_read {
                select_readout::Read::Loading=>rsx!{p { role:"status","data-station-select-status":"loading","Reading station choices…" }},
                select_readout::Read::Unavailable(reason)=>rsx! {p { role:"status",class:"gs-disabled-reason","data-station-select-status":"unavailable","{reason}" }},
                select_readout::Read::Loaded(_)=>rsx!{},
            }
        }
        if !admin && known == super::settings_access::Known::Loading {
            p {role:"status","data-settings-access":"loading","Reading settings access…"}
        } else if let (false,super::settings_access::Known::Failed(error))=(admin,&known) {
            section {role:"status",class:"gs-card gs26-station-card","data-settings-access":"failed",
                p {style:"margin:0;","{error}"}
                button {r#type:"button",class:"gs-btn",onclick:move |_|retry_access.set(retry_access().saturating_add(1)),"Try again"}
            }
        }
        if waiting_for_motor {
            // The header's Back stays available while the Motor page loads.
        } else if access_pending_or_failed && choices.is_empty() {
            // The independent access status above remains visible.
        } else if !has_known_section && choices.is_empty() {
            p {role:"status","data-settings-access":"none","No editable settings."}
        } else if !open || !has_known_section || (motor_requested && !has_section(StationSection::Motor)) {
            // One row per category, in groups; each opens its own page. On a
            // wide window the page area beside the list waits for a pick.
            if wide && has_known_section {
                div { class: "gs26-station-split", "data-wide": "true",
                    div { class: "gs26-settings-sidebar", {station_list.clone()} }
                    div { class: "gs26-settings-page",
                        p { class: "gs26-settings-empty", "data-settings-empty": "", "Pick a page" }
                        for (section_key, (_,name)) in super::list_keys::keyed(choices.extra_sections(),|(id,_)|id.to_string()) {
                            select_readout::Cards {key:"{section_key}",catalog:choices.clone(),section:name.to_owned(),result:choice_result,retired}
                        }
                    }
                }
            } else {
                if has_known_section { {station_list.clone()} }
                for (section_key, (_,name)) in super::list_keys::keyed(choices.extra_sections(),|(id,_)|id.to_string()) {
                    select_readout::Cards {key:"{section_key}",catalog:choices.clone(),section:name.to_owned(),result:choice_result,retired}
                }
            }
        } else {
            div { class: "gs26-station-split", "data-wide": if wide { "true" } else { "false" },
            if wide { div { class: "gs26-settings-sidebar", {station_list} } }
            div { class: "gs26-settings-page",
            if choices.contains(section.key()) {select_readout::Cards {catalog:choices.clone(),section:section.key().to_owned(),result:choice_result,retired}}
            if section==StationSection::Mode {
                // A mode change is station configuration with its own server
                // checks and typed confirmation, not an output action: Actions
                // Disabled does not lock it.
                if super::settings_access::can("station_mode") {
                    super::station_mode_settings::StationModeSettings {theme:theme.clone(),inhibited:false}
                }
                if super::settings_access::can("firmware_sim") {
                    super::firmware_sim_panel::FirmwareSimPanel {theme:theme.clone()}
                }
            }
            if section!=StationSection::Motor {
                if super::settings_access::site_reader_only(&known, admin, section.key()) {
                    for (mount_key, context) in super::list_keys::keyed([editor_key.clone()], String::clone) {
                        super::station_parameters::StationParameterCards {
                            key:"{mount_key}", context, section:section.key().to_owned(), theme:theme.clone(), site_only:true,
                        }
                    }
                } else if super::settings_access::section_shown(&known, admin, section.key()) {
                    for (mount_key, _) in super::list_keys::keyed([editor_key], String::clone) {
                        StationSettingsBody {key:"{mount_key}",layout:layout.clone(),action_policy,fill_targets,calibration_context,abort_only_mode,theme:theme.clone(),
                            on_reload:move |_|revision.set(revision().saturating_add(1)),
                        }
                    }
                }
            }
            } // gs26-settings-page
            } // gs26-station-split
        }
    }
}

fn current_account_is_admin() -> bool {
    crate::auth::current_status()
        .roles
        .iter()
        .any(|role| role == "admin")
}

/// The remembered section, or the first one this account sees when it holds
/// nothing the account may change.
fn visible_section(admin: bool) -> StationSection {
    let requested = *settings_navigation::SECTION.read();
    if admin || super::settings_access::section(requested.key()) {
        return requested;
    }
    StationSection::ALL
        .into_iter()
        .find(|item| super::settings_access::section(item.key()))
        .unwrap_or(StationSection::Mission)
}

/// One control per load-cell input setting the station serves
/// (`GET /api/calibration/inputs`), each shown only when the settings catalog
/// lets this account change it. A station without the list shows none.
#[component]
fn LoadcellInputControls(
    theme: ThemeConfig,
    calibration_context: settings_navigation::CalibrationContext,
    disabled: bool,
    disabled_reason: Option<String>,
) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut settings = use_signal(Vec::<super::data_tab::LoadcellInputSetting>::new);
    let mut message = use_signal(String::new);
    use_future(move || async move {
        match settings_owner
            .get::<super::data_tab::LoadcellInputSettings>("/api/calibration/inputs")
            .await
        {
            Ok(list) => settings.set(list.inputs),
            Err(_) if !settings_owner.current() => (),
            Err(error) => message.set(format!(
                "Load-cell inputs are not available from this station: {error}"
            )),
        }
    });
    let shown: Vec<_> = settings
        .read()
        .iter()
        .filter(|setting| super::settings_access::can(&setting.id))
        .cloned()
        .collect();
    rsx! {
        for (setting_key, setting) in crate::telemetry_dashboard::list_keys::keyed(shown, |setting| setting.id.clone()) {
            super::data_tab::LoadcellInputSelector {key:"{setting_key}",theme:theme.clone(),setting:setting.clone(),selection:calibration_context,disabled,disabled_reason:disabled_reason.clone()}
        }
        if !message.read().is_empty() {p {role:"status",class:"gs-disabled-reason","{message}"}}
    }
}

#[component]
fn StationSettingsBody(
    layout: ActionsTabLayout,
    action_policy: Signal<ActionPolicyMsg>,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    calibration_context: settings_navigation::CalibrationContext,
    abort_only_mode: bool,
    theme: ThemeConfig,
    on_reload: EventHandler<()>,
) -> Element {
    let context = super::station_settings_request::use_factory();
    let mut retired = use_signal(|| !context.current());
    use_future(move || async move {
        loop {
            if !context.current() {
                retired.set(true);
                return;
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(250).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });
    let input_epoch = calibration_context.input_epoch;
    let calibration_locked = calibration_context.locked;
    let input_status = calibration_context.selection.read().clone();
    if retired() {
        return rsx! { section {role:"status",style:"display:grid;gap:12px;",
            p {"The connected station or signed-in account changed. Reload settings before editing."}
            button {r#type:"button",onclick:move |_|on_reload.call(()),"Reload settings"}
        }};
    }
    let section = visible_section(current_account_is_admin());
    let can = super::settings_access::can;
    rsx! {
        // Only the settings this account may change are shown: no read-only,
        // disabled or "needs permission" copies (settings_access).
        match section {
            StationSection::Mission=>rsx! {
                if super::settings_access::can("fill_targets") {
                    super::actions_tab::MissionSettings {layout,action_policy,backend_fill_targets:fill_targets,abort_only_mode,theme:theme.clone()}
                }
            },
            StationSection::Flight=>rsx! {
                if super::settings_access::can_any(&["apogee_planner_settings","apogee_planner_run"]) {
                    div {class:"gs-card gs26-station-card",super::apogee_planner::ApogeePlannerSettings {theme:theme.clone(),fill_targets_editable:super::actions_tab::fill_targets_editable(crate::auth::can_view_actions(),super::mission_phase::no_sequence_running(super::mission_phase::MISSION_PHASE.read().as_ref()),abort_only_mode,!layout.fill_targets_require_actions_enabled||action_policy.read().software_buttons_enabled),actions_unlocked:!abort_only_mode&&(!layout.fill_targets_require_actions_enabled||action_policy.read().software_buttons_enabled)}}
                }
                if can("los_prediction") {div {class:"gs-card gs26-station-card",super::los_prediction::LosSettingsPanel {theme:theme.clone()}}}
            },
            StationSection::Weather=>rsx! {
                if super::settings_access::can_any(&["simulator_weather_sources","simulator_manual_weather"]) {
                    crate::telemetry_dashboard::flight::simulator_provider::StationSimulatorContent { title:"Simulator weather",
                        super::sim_weather_settings::WeatherSettings {theme:theme.clone()}
                    }
                }
            },
            StationSection::Loadcells=>rsx! {
                if can("auto_zero") {super::actions_tab::LoadcellZeroSettings {}}
                LoadcellInputControls {theme:theme.clone(),calibration_context,disabled:!crate::auth::can_edit_calibration()||calibration_locked()||input_epoch()==u64::MAX,disabled_reason:input_disabled_reason(calibration_locked())}
                if can("fill_source") {FillSourceSetting {fill_targets}}
                if can("mcp_vref") {McpVrefSetting {theme:theme.clone(),disabled:calibration_locked()}}
                if can("sensor_calibration") {
                    section {class:"gs-card gs26-station-card",
                        super::info_modal::InfoHeading {title:"Sensor calibration",info:"Capture samples, adjust fits and save calibration on the Calibration page. Each DAQ input keeps its own calibration.\n\nTemperature correction follows the sensor's saved drift calibration. This backend has no independent on/off preference; fitted coefficients are preserved."}
                        button {r#type:"button",class:"gs-btn gs26-station-start",disabled:input_status.pending(),onclick:move |_|settings_navigation::open_calibration(),"Open Calibration page"}
                    }
                }
            },
            StationSection::Sequences=>rsx! {
                if can("gse_config") {div {class:"gs-card gs26-station-card",super::gse_panel::GseConfiguration {abort_only_mode,theme:theme.clone()}}}
            },
            StationSection::Network=>rsx! {
                if can("paired_settings")&&crate::auth::can_view_data() {super::paired_settings::PairedSettings {theme:theme.clone()}}
                if can("station_clocks") {
                    section {class:"gs-card gs26-station-card",h3 {"Station clocks"}
                        super::actions_tab::NetworkUtcControls {}
                        style {{include_str!("system_clock_settings.css")}}
                        super::recording_download::SystemClockSettings {}
                    }
                }
            },
            // The proximity lock's station side: its live status, then the
            // station's settings (administrator). Each device's own part is
            // under Client > Account.
            StationSection::Safety=>rsx! {
                div {class:"gs-card gs26-station-card",super::proximity_lock_view::ProximityStatusPanel {}}
                if can("proximity_settings") {div {class:"gs-card gs26-station-card",super::proximity_lock_view::ProximityAdminSettings {theme:theme.clone()}}}
                div {class:"gs-card gs26-station-card",super::about_safety::AboutSafety {}}
            },
            // Rendered outside this body (see GroundStationSettings).
            StationSection::Mode | StationSection::Motor=>rsx! {},
            // The administration categories: the controls themselves, in the
            // same card as every other category (no console, no extra screen).
            StationSection::Users=>rsx! {
                if can("users_and_permissions") {AdminCard {super::admin_console::UsersAndPermissions {} super::admin_console::BoardDataTokensLink {}}}
            },
            StationSection::Pairing=>rsx! {
                if can("station_pairing") {AdminCard {super::station_pairing_admin::StationPairingAdmin {}}}
                // Extra hardware (the HTFP UI first): a code shown here, entered on the device.
                if can("device_pairing") {AdminCard {super::device_pairing::DevicePairingAdmin {theme:theme.clone()}}}
            },
            StationSection::Locations=>rsx! {
                if can("station_locations") {AdminCard {super::station_positions_admin::StationPositionsAdmin {}}}
            },
            StationSection::SequenceAccess=>rsx! {
                if can("sequence_access") {AdminCard {super::sequence_access_admin::SequenceAccessAdmin {}}}
            },
            StationSection::PhysicalPanel=>rsx! {
                if can("physical_panel") {AdminCard {super::physical_panel_admin::PhysicalPanelAdmin {}}}
            },
            StationSection::Power=>rsx! {
                if can("station_power") {AdminCard {super::host_power_admin::StationPowerAdmin {}}}
            },
        }
        // The station's generic parameter list (regulator set pressures and
        // the like): the cards of the parameters that name this section and
        // this account may change.
        super::station_parameters::StationParameterCards {section:section.key().to_string(),theme:theme.clone()}
    }
}

/// One administration panel in the settings card style.
#[component]
fn AdminCard(children: Element) -> Element {
    rsx! {
        style {{include_str!("../controls.css")}}
        style {{include_str!("../admin/admin_console.css")}}
        style {{include_str!("../admin/station_positions_admin.css")}}
        section {class:"gs-card gs26-station-card",
            div {class:"gs26-admin gs26-admin-embedded",{children}}
        }
    }
}

/// Layout shared by the station settings sections: compact section chips,
/// one card per block, buttons sized to their label.
const STATION_SETTINGS_CSS: &str = r#"
.gs26-station-split[data-wide=true]{display:grid;grid-template-columns:auto minmax(0,1fr);column-gap:24px;align-items:start}
.gs26-station-split[data-wide=true]>.gs26-settings-sidebar{position:sticky;top:56px;min-width:220px;max-width:min(360px,40vw)}
.gs26-settings .gs26-station-card h3{text-transform:none;letter-spacing:normal}
.gs26-station-card label{text-transform:none!important;letter-spacing:normal!important}
.gs26-station-card{gap:10px}
.gs26-settings [data-station-select-id]{min-width:0;align-items:baseline}
.gs26-settings [data-station-select-id]>.gs26-info-heading{align-items:center;flex-wrap:nowrap;min-width:0}
.gs26-settings [data-station-select-id] .gs-form-label{margin:0}
.gs26-settings [data-station-select-id] button.gs26-info-button{flex:none;align-self:center;width:max(28px,1.45em)!important;height:max(28px,1.45em)!important}
.gs26-settings .gs26-choice-value{display:grid;gap:var(--gs-space-1);min-width:0;justify-items:start}
.gs26-settings .gs26-choice-current,.gs26-settings [data-station-select-id] .gs-btn-row{display:flex;flex-wrap:wrap;gap:var(--gs-space-2);align-items:center;max-width:100%}
.gs26-settings .gs26-choice-current span{overflow-wrap:anywhere}
.gs26-settings [data-station-select-id] .gs-btn[aria-pressed]{display:inline-flex;align-items:center;justify-content:center;flex-wrap:wrap;gap:var(--gs-space-1);max-width:100%}
.gs26-settings [data-station-select-id] .gs-btn[aria-pressed="false"]:enabled{color:var(--gs-text);border-color:var(--gs-accent)}
.gs26-settings [data-station-select-id] .gs-btn[aria-pressed]:enabled{opacity:1}
.gs26-settings [data-station-select-id] .gs-btn[aria-pressed="true"]:enabled{color:var(--gs-surface);filter:none}
.gs26-settings .gs26-choice-default{display:inline-block;white-space:nowrap;border:1px solid currentColor;border-radius:var(--gs-radius-sm);padding-inline:var(--gs-space-1);font-size:var(--gs-text-xs);line-height:1.35}
.gs26-settings [data-station-file-details]{min-width:0;scroll-margin:var(--gs-space-3);overflow-wrap:anywhere}
.gs26-settings .gs26-file-algorithm,.gs26-settings .gs26-file-build{display:inline-block;inline-size:max-content;max-inline-size:100%;vertical-align:baseline}
.gs26-settings .gs26-file-build{font-size:var(--gs-text-sm)}
.gs26-settings .gs26-file-refusal{margin-block:var(--gs-space-2);overflow-wrap:break-word;color:var(--gs-text)}
.gs26-settings .gs26-file-version{display:flex;flex-wrap:wrap;align-items:center;gap:var(--gs-space-2);margin-block-start:var(--gs-space-1)}
.gs26-settings .gs26-file-version>p{flex-basis:100%;min-width:0;margin:0}
.gs26-settings [data-station-file-details] dl{display:grid;margin:0;gap:var(--gs-space-1) var(--gs-space-3);grid-template-columns:fit-content(40%) minmax(0,1fr)}
.gs26-settings [data-station-file-details] :is(dt,dd){margin:0;min-width:0}
.gs26-settings [data-station-file-details] dt{color:var(--gs-text-muted)}
.gs26-settings [data-station-file-details] .gs-btn{height:auto!important;line-height:1.35!important;max-width:100%;white-space:normal;padding-block:var(--gs-space-2)!important}
@media(max-width:650px){
 .gs26-settings [data-station-file-details] dl{grid-template-columns:minmax(0,1fr)}
 .gs26-settings [data-station-file-details] dt:not(:first-child){margin-top:var(--gs-space-2)}
}
.gs26-settings [data-site-preference-group]{display:grid;gap:var(--gs-space-3);min-inline-size:0}
.gs26-settings [data-station-select-id] .gs-btn[aria-pressed],
.gs26-settings [data-site-preferences] .gs-btn{height:auto!important;line-height:1.3!important;white-space:normal;overflow-wrap:anywhere;padding-block:var(--gs-space-2)!important}
.gs26-settings [data-site-preferences] select[data-setting-select]{width:100%;max-width:100%;box-sizing:border-box}
@media(max-width:375px){
  .gs26-settings-dialog:has([data-station-file-details]),.gs26-settings:has([data-station-file-details]){padding-inline:var(--gs-space-2)!important}
  .gs26-settings .gs-card[data-station-select-group]{padding-inline:var(--gs-space-1)!important}
  .gs26-settings [data-station-select-group] .gs26-readout-caption{padding-inline:var(--gs-space-1) var(--gs-space-4)}
  .gs26-settings .gs-card[data-site-preferences]{padding-inline:var(--gs-space-2)!important}
  .gs26-settings [data-station-select-id] .gs-btn[aria-pressed],
  .gs26-settings [data-site-preferences] .gs-btn{padding-inline:var(--gs-space-2)!important}
  .gs26-settings [data-site-preferences] select[data-setting-select]{padding-inline:var(--gs-space-1)!important}
}

.gs26-station-card h3{margin:0;font-size:15px;line-height:1.3}
.gs26-station-card>section,.gs26-station-card>div>section{min-width:0}
.gs26-station-start,.gs26-station-card .gs26-station-pairing-link{justify-self:start;width:auto}
.gs26-station-actions{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.gs26-station-note{margin:0;color:var(--gs-text-muted);font-size:13px}
.gs26-station-label{font-weight:700;font-size:15px}
.gs26-check-row{display:flex;align-items:center;gap:8px;min-width:0;min-height:44px}
.gs26-check-row>label{flex:1 1 auto;display:flex;align-items:center;gap:10px;min-width:0;line-height:1.35}
.gs26-check-row>label>input{margin:0}
.gs26-check-row>.gs26-info-button{margin-left:auto!important}
.gs26-disclosure>summary{list-style:none;display:flex;align-items:center;justify-content:space-between;gap:8px;min-height:44px;padding:8px 12px;border:1px solid var(--gs-control-border,#405269);border-radius:10px;cursor:pointer;font-weight:600}
.gs26-disclosure>summary::-webkit-details-marker{display:none}
.gs26-disclosure>summary::after{content:"›";font-size:20px;color:var(--gs26-text-muted,#94a3b8);transition:transform .15s}
.gs26-disclosure[open]>summary::after{transform:rotate(90deg)}
.gs26-disclosure[open]>summary{margin-bottom:8px}
.gs26-station-card fieldset{margin:0;padding:10px 12px;border:1px solid var(--gs-line);border-radius:10px;min-width:0;box-sizing:border-box}
.gs26-station-card legend{padding:0 6px;font-size:13px;font-weight:600;color:var(--gs-text-muted)}
.gs26-station-card details>summary{cursor:pointer;min-height:36px}
.gs26-station-card .system-clock-settings h3{font-size:14px}
.gs26-ground-station-settings .gs26-paired-settings{max-width:none;margin:0;border-radius:14px}
.gs26-ground-station-settings h3{font-size:15px}
.gs26-ground-station-settings .gs26-paired-settings p{font-size:13px}
"#;

/// Input source choices are settings, not operator actions: Actions Disabled
/// does not lock them. The station still refuses a change while a recording,
/// capture, zero or fill/Launch is running, and that reason is shown.
fn input_disabled_reason(calibration_locked: bool) -> Option<String> {
    if !crate::auth::can_edit_calibration() {
        Some("Changing the input needs permission to edit calibration.".into())
    } else if calibration_locked {
        Some(
            "Finish or discard the edits on the Calibration page before changing the DAQ input."
                .into(),
        )
    } else {
        None
    }
}

#[component]
fn FillSourceSetting(mut fill_targets: Signal<Option<FillTargetsConfig>>) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut value = use_signal(|| None::<FillTargetsConfig>);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let mut supported = use_signal(|| false);
    // The station's `fill_source_choices`, as last read.
    let mut station_choices = use_signal(|| serde_json::Value::Null);
    // Bumped when a change is cancelled, to redraw the select on the saved value.
    let mut redraw = use_signal(|| 0u64);
    use_effect(move || {
        spawn(async move {
            match settings_owner
                .get::<serde_json::Value>("/api/fill_targets")
                .await
            {
                Ok(raw) => {
                    let has_source = raw
                        .get("fill_source")
                        .and_then(|v| v.as_str())
                        .is_some_and(|source| matches!(source, "kg50" | "kg1000_absolute"));
                    station_choices.set(raw.clone());
                    match serde_json::from_value::<FillTargetsConfig>(raw) {
                        Ok(cfg) => {
                            supported.set(has_source);
                            fill_targets.set(Some(cfg.clone()));
                            value.set(Some(cfg));
                            if !has_source {
                                message.set("Fill cutoff selection is unavailable on this station; its existing source is unchanged.".into());
                            }
                        }
                        Err(error) => message.set(format!("Fill settings unavailable: {error}")),
                    }
                }
                Err(_) if !settings_owner.current() => (),
                Err(error) => message.set(format!("Fill settings unavailable: {error}")),
            }
        });
    });
    let copy =
        super::settings_access::presentation(&super::settings_access::ACCESS.read(), "fill_source");
    let label = copy
        .as_ref()
        .map(|row| row.label.as_str())
        .filter(|label| !label.trim().is_empty())
        .unwrap_or("Fill cutoff loadcell")
        .to_owned();
    let help = copy
        .as_ref()
        .and_then(super::settings_access::Setting::help_text);
    let mut options = vec![
        super::form_controls::SelectOption::new("kg50", "50 kg loadcell (signed calibrated value)"),
        super::form_controls::SelectOption::new(
            "kg1000_absolute",
            "1000 kg loadcell (absolute calibrated value)",
        ),
    ];
    if let Some(copy) = &copy {
        copy.describe_options(&mut options);
    }
    let notes = fill_source_choices::apply(&station_choices.read(), &mut options);
    let selected = value
        .read()
        .as_ref()
        .map(|cfg| cfg.fill_source.clone())
        .unwrap_or_default();
    let note = notes
        .into_iter()
        .find(|(source, _)| *source == selected)
        .map(|(_, note)| note);
    rsx! {section {class:"gs-card gs26-station-card",
            if let Some(help) = help {
                div { class:"gs26-info-heading", super::info_modal::InfoButton { title:label.clone(), body:help.to_owned(), full_size:true } }
            }
            for (redraw_key, _) in crate::telemetry_dashboard::list_keys::keyed([redraw()], |r| format!("fill-source-{r}")) { super::form_controls::SettingSelect {
                key: "{redraw_key}",
                label: label.clone(),
                id: "fill-cutoff-loadcell".to_string(),
                test_id: "fill-cutoff-loadcell".to_string(),
                value: value.read().as_ref().map(|cfg|cfg.fill_source.clone()).unwrap_or_default(),
                options: options.clone(),
                disabled: busy()||!supported()||value.read().is_none(),
                onchange:move|requested:String|{
                    if busy()||!supported(){return;}let Some(mut cfg)=value.read().clone()else{return;};
    if !matches!(requested.as_str(),"kg50"|"kg1000_absolute"){return;}
                    if fill_source_choices::refused(&station_choices.read(),&requested){*redraw.write()+=1;return;}
                    let from=source_label(&cfg.fill_source);let to=source_label(&requested);
                    cfg.fill_source=requested.clone();busy.set(true);
                    spawn(async move {
                    let Some(asked)=super::setting_confirm::ask("fill_source",from,to).await else {*redraw.write()+=1;busy.set(false);return;};
                    match settings_owner.post::<_,FillTargetsConfig>("/api/fill_targets",&cfg).await {
                        Ok(saved)=>{asked.record();let confirmed=saved.fill_source==requested;fill_targets.set(Some(saved.clone()));value.set(Some(saved));message.set(if confirmed {"Fill source saved"}else{"The station did not confirm this fill source. Review the current selection."}.into());},
                        Err(_) if !settings_owner.current() => return,
                        Err(error) =>message.set(format!("Fill source not changed: {error}")),
                    }busy.set(false);});
                },
            } }
            if let Some(note) = note {
                p {class:"gs26-station-note","data-fill-source-note":"true","{note}"}
            }
            if !message().is_empty() {
                if value.read().is_none() || !supported() {
                    div {role:"status",class:"gs26-info-heading",
                        span {"Source unavailable."}
                        super::info_modal::InfoButton {
                            title:"Source unavailable".to_string(), body:source_read_detail(&message()), full_size:true,
                        }
                    }
                } else {
                    p {role:"status",class:"gs26-station-note","{message}"}
                }
            }
        }}
}

/// A fill source as the confirmation names it.
fn source_label(source: &str) -> String {
    match source {
        "kg50" => "50 kg loadcell".into(),
        "kg1000_absolute" => "1000 kg loadcell (absolute)".into(),
        other => other.into(),
    }
}

fn source_read_detail(message: &str) -> String {
    let body = message
        .find('{')
        .and_then(|start| serde_json::from_str::<serde_json::Value>(&message[start..]).ok());
    body.as_ref()
        .and_then(|body| {
            ["reason", "message", "error"].into_iter().find_map(|key| {
                body.get(key)?
                    .as_str()
                    .filter(|text| !text.trim().is_empty())
            })
        })
        .unwrap_or(message)
        .to_owned()
}

/// The station's MCP3564R reference setting (volts), as last loaded or saved
/// here. The DAQ health panel compares it with the reference the DAQ reports.
pub(in crate::telemetry_dashboard) static STATION_MCP_VREF_V: GlobalSignal<Option<f32>> =
    Signal::global(|| None);

/// Saves the station's MCP3564R reference. The backend's loadcell settings
/// field is `mcp_vref_v` (GET /api/calibration).
pub(super) const MCP_VREF_PATH: &str = "/api/calibration/mcp_vref";
pub(super) const MCP_VREF_MIN_V: f32 = 1.9;
/// How to measure the reference; shown behind the field's (i) button.
const MCP_VREF_HELP: &str = "Measure with a DMM between P7/P8 pin 6 (+VREF) and GND. Nominal 2.400 V.\n\nChanging it rescales every MCP3564R volt reading, and the stored load-cell calibrations are converted automatically.";
pub(super) const MCP_VREF_MAX_V: f32 = 2.6;

/// An operator-entered reference: 1.9–2.6 V, kept to 3 decimals.
pub(super) fn parse_mcp_vref(text: &str) -> Result<f32, String> {
    if text.trim().is_empty() {
        return Err("Required".into());
    }
    let value: f32 = text
        .trim()
        .parse()
        .map_err(|_| "Enter the reference in volts, e.g. 2.200".to_string())?;
    if !value.is_finite() || !(MCP_VREF_MIN_V..=MCP_VREF_MAX_V).contains(&value) {
        return Err(format!(
            "The reference must be {MCP_VREF_MIN_V:.1}–{MCP_VREF_MAX_V:.1} V"
        ));
    }
    Ok((value * 1000.0).round() / 1000.0)
}

/// The station's saved reference from a GET /api/calibration body.
pub(in crate::telemetry_dashboard) fn mcp_vref_from_calibration(
    raw: &serde_json::Value,
) -> Option<f32> {
    raw.get("mcp_vref_v")
        .and_then(serde_json::Value::as_f64)
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
}

#[component]
fn McpVrefSetting(theme: ThemeConfig, disabled: bool) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut saved = use_signal(|| None::<f32>);
    let mut text = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    use_effect(move || {
        spawn(async move {
            match settings_owner
                .get::<serde_json::Value>("/api/calibration")
                .await
            {
                Ok(raw) => match mcp_vref_from_calibration(&raw) {
                    Some(value) => {
                        saved.set(Some(value));
                        text.set(format!("{value:.3}"));
                        *STATION_MCP_VREF_V.write() = Some(value);
                    }
                    None => message
                        .set("This station does not report an MCP3564R reference setting.".into()),
                },
                Err(_) if !settings_owner.current() => (),
                Err(error) => message.set(format!("MCP3564R reference unavailable: {error}")),
            }
        });
    });
    let unavailable = saved.read().is_none();
    // Checked as typed; Save waits for a usable value and says why.
    let problem = parse_mcp_vref(&text.read()).err();
    let save = move |_| {
        if disabled || busy() || saved.peek().is_none() {
            return;
        }
        let value = match parse_mcp_vref(&text.peek()) {
            Ok(value) => value,
            Err(error) => {
                message.set(error);
                return;
            }
        };
        let from = saved
            .peek()
            .map_or_else(|| "unknown".to_string(), |v| format!("{v:.3} V"));
        busy.set(true);
        spawn(async move {
            let Some(asked) =
                super::setting_confirm::ask("mcp_vref", from, format!("{value:.3} V")).await
            else {
                busy.set(false);
                return;
            };
            let body = serde_json::json!({ "mcp_vref_v": value });
            match settings_owner
                .post::<_, serde_json::Value>(MCP_VREF_PATH, &body)
                .await
            {
                Ok(raw) => {
                    let confirmed =
                        mcp_vref_from_calibration(&raw).filter(|v| (v - value).abs() < 0.0005);
                    if let Some(v) = confirmed {
                        asked.record();
                        saved.set(Some(v));
                        text.set(format!("{v:.3}"));
                        *STATION_MCP_VREF_V.write() = Some(v);
                        message.set(format!("Reference saved: {v:.3} V. The load-cell calibrations were converted by the station."));
                    } else {
                        message.set(
                            "The station did not confirm this reference. Review the current value."
                                .into(),
                        );
                    }
                }
                Err(_) if !settings_owner.current() => return,
                Err(error) => message.set(format!("Reference not changed: {error}")),
            }
            busy.set(false);
        });
    };
    rsx! {section {"data-mcp-vref":"",class:"gs-card gs26-station-card",
        div {class:"gs26-info-heading",
            label {r#for:"mcp-vref",class:"gs26-station-label","MCP3564R reference (V)"}
            super::info_modal::InfoButton {title:"MCP3564R reference",body:MCP_VREF_HELP}
        }
        div {style:"display:flex;flex-wrap:wrap;gap:8px;align-items:center;",
            super::form_controls::NumberWithUnit {
                label: String::new(),
                aria_label: "MCP3564R reference".to_string(),
                id: "mcp-vref".to_string(),
                unit: "V".to_string(),
                value: text(),
                min: "1.900".to_string(),
                max: "2.600".to_string(),
                step: "0.001".to_string(),
                disabled: disabled||busy()||unavailable,
                error: (!unavailable).then(|| problem.clone()).flatten(),
                oninput: move |raw: String| text.set(raw),
            }
            button {r#type:"button",class:"gs-btn",disabled:disabled||busy()||unavailable||problem.is_some(),onclick:save,"Save reference"}
        }
        if !message().is_empty() {p {role:"status",class:"gs26-station-note","{message}"}}
    }}
}

#[cfg(test)]
mod mcp_vref_tests {
    use super::*;

    #[test]
    fn reference_entry_is_bounded_and_kept_to_three_decimals() {
        assert_eq!(parse_mcp_vref("2.2"), Ok(2.2));
        assert_eq!(parse_mcp_vref(" 2.40049 "), Ok(2.4));
        assert_eq!(parse_mcp_vref("1.9"), Ok(1.9));
        assert_eq!(parse_mcp_vref("2.6"), Ok(2.6));
        assert!(parse_mcp_vref("1.899").is_err());
        assert!(parse_mcp_vref("2.601").is_err());
        assert!(parse_mcp_vref("NaN").is_err());
        assert_eq!(parse_mcp_vref(""), Err("Required".into()));
        assert_eq!(parse_mcp_vref("  "), Err("Required".into()));
    }

    #[test]
    fn station_reference_is_read_from_the_calibration_file() {
        assert_eq!(
            mcp_vref_from_calibration(&serde_json::json!({"kg50_input":"amp2","mcp_vref_v":2.2})),
            Some(2.2)
        );
        assert_eq!(
            mcp_vref_from_calibration(&serde_json::json!({"kg50_input":"amp2"})),
            None,
            "older stations omit it"
        );
    }

    #[test]
    fn reference_field_renders_bounds_and_measurement_help() {
        let mut dom = VirtualDom::new(
            || rsx! { McpVrefSetting { theme: ThemeConfig::default(), disabled: false } },
        );
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains("MCP3564R reference (V)"), "{html}");
        assert!(
            html.contains("min=\"1.900\"")
                && html.contains("max=\"2.600\"")
                && html.contains("step=\"0.001\"")
        );
        assert!(
            html.contains("About MCP3564R reference"),
            "help sits behind (i)"
        );
        assert!(MCP_VREF_HELP.contains("P7/P8 pin 6 (+VREF) and GND"));
        assert!(MCP_VREF_HELP.contains("converted automatically"));
        // Nothing to edit until the station reports its setting.
        assert!(html.contains("disabled"));
    }
}

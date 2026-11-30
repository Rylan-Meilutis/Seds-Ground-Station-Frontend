//! Shared station configuration; local presentation preferences stay in Client.
use super::settings_navigation::{self, StationSection};
use super::{
    ActionPolicyMsg, FillTargetsConfig,
    layout::{ActionsTabLayout, ThemeConfig},
};
use dioxus::prelude::*;

#[component]
pub(in crate::telemetry_dashboard) fn GroundStationSettings(
    layout: ActionsTabLayout,
    action_policy: Signal<ActionPolicyMsg>,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    calibration_context: settings_navigation::CalibrationContext,
    abort_only_mode: bool,
    theme: ThemeConfig,
    on_manage_users: EventHandler<()>,
) -> Element {
    let mut revision = use_signal(|| 0_u64);
    let admin = current_account_is_admin();
    let section = visible_section(admin);
    // A key replaces a scope through Dioxus's keyed-iterator diff. A single
    // component key alone memoizes the same body and retains its old Factory.
    // Ordinary policy retirement refreshes only ordinary drafts. The section
    // chips and the separately owned mode control live outside that body, so
    // explicit backend repair stays reachable while it is closed.
    let open = *settings_navigation::SECTION_OPEN.read();
    rsx! {super::station_mode_settings::ModeRequestNotice {theme:theme.clone()}
        style {{STATION_SETTINGS_CSS}}
        if !open {
            // One row per category, as in Client settings; each opens its
            // own page.
            nav {class:"gs26-settings-sections gs26-station-sections",aria_label:"Ground Station settings sections",
                for item in StationSection::ALL {
                    if item!=StationSection::Administration||admin {
                        button {key:"{item.key()}",r#type:"button","data-station-section":item.key(),"aria-label":item.label(),
                            onclick:move |_|settings_navigation::select_section(item),
                            svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:item.icon()}}
                            span {class:"gs26-settings-section-text","aria-hidden":"true",b {"{item.label()}"} small {"{item.summary()}"}}
                            span {"aria-hidden":"true",class:"gs26-settings-chevron","›"}
                        }
                    }
                }
            }
        } else {
            div {class:"gs26-settings-subhead gs26-station-subhead",
                button {r#type:"button","aria-label":"Back to all Ground Station settings",onclick:move |_|settings_navigation::close_section(),"‹ All station settings"}
                h2 {"{section.label()}"}
            }
            if section==StationSection::Mode {
                // A mode change is station configuration with its own server
                // checks and typed confirmation, not an output action: Actions
                // Disabled does not lock it.
                super::station_mode_settings::StationModeSettings {theme:theme.clone(),inhibited:false}
                super::firmware_sim_panel::FirmwareSimPanel {theme:theme.clone()}
            }
            for (current_revision, policy_view_key) in [(revision(), super::station_mode_observer::view_key())] {
                StationSettingsBody {key:"station-settings-{current_revision}-{policy_view_key}",layout:layout.clone(),action_policy,fill_targets,calibration_context,abort_only_mode,theme:theme.clone(),on_manage_users,
                    on_reload:move |_|revision.set(revision().saturating_add(1)),
                }
            }
        }
    }
}

fn current_account_is_admin() -> bool {
    crate::auth::current_status()
        .roles
        .iter()
        .any(|role| role == "admin")
}

/// The remembered section, except that Administration falls back to the
/// first section for accounts that cannot open it.
fn visible_section(admin: bool) -> StationSection {
    let requested = *settings_navigation::SECTION.read();
    if requested == StationSection::Administration && !admin {
        StationSection::Mission
    } else {
        requested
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
    on_manage_users: EventHandler<()>,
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
    rsx! {
        match section {
            StationSection::Mission=>rsx! {
                super::actions_tab::MissionSettings {layout,action_policy,backend_fill_targets:fill_targets,abort_only_mode,theme:theme.clone()}
                div {class:"gs-card gs26-station-card",super::launch_site::LaunchSiteSettings {theme:theme.clone()}}
            },
            StationSection::Flight=>rsx! {
                div {class:"gs-card gs26-station-card",super::apogee_planner::ApogeePlannerSettings {theme:theme.clone(),fill_targets_editable:!abort_only_mode&&crate::auth::can_view_actions()&&(!layout.fill_targets_require_actions_enabled||action_policy.read().software_buttons_enabled)}}
                div {class:"gs-card gs26-station-card",super::flight_plans_view::FlightSimSettings {theme:theme.clone()}}
                div {class:"gs-card gs26-station-card",super::los_prediction::LosSettingsPanel {theme:theme.clone()}}
                div {class:"gs-card gs26-station-card",super::fire_archive_view::FireArchiveSettings {theme:theme.clone()}}
            },
            StationSection::Loadcells=>rsx! {
                super::actions_tab::LoadcellZeroSettings {abort_only_mode}
                super::data_tab::Kg50InputSelector {theme:theme.clone(),selection:calibration_context,disabled:!crate::auth::can_edit_calibration()||(abort_only_mode&&crate::auth::can_view_actions())||calibration_locked()||input_epoch()==u64::MAX,disabled_reason:input_disabled_reason(abort_only_mode,calibration_locked())}
                FillSourceSetting {fill_targets,disabled:abort_only_mode||!crate::auth::can_view_actions()}
                McpVrefSetting {theme:theme.clone(),disabled:!crate::auth::can_edit_calibration()||(abort_only_mode&&crate::auth::can_view_actions())||calibration_locked()}
                section {class:"gs-card gs26-station-card",
                    super::info_modal::InfoHeading {title:"Sensor calibration",info:"Capture samples, adjust fits and save calibration on the Calibration page. Each DAQ input keeps its own calibration.\n\nTemperature correction follows the sensor's saved drift calibration. This backend has no independent on/off preference; fitted coefficients are preserved."}
                    if crate::auth::can_view_calibration() {
                        button {r#type:"button",class:"gs-btn gs26-station-start",disabled:input_status.pending(),onclick:move |_|settings_navigation::open_calibration(),"Open Calibration page"}
                    } else {p {class:"gs26-station-note","Calibration access is required to view sensor calibration."}}
                }
            },
            StationSection::Sequences=>rsx! {div {class:"gs-card gs26-station-card",super::gse_panel::GseConfiguration {abort_only_mode,theme:theme.clone()}}},
            StationSection::Network=>rsx! {
                section {class:"gs-card gs26-station-card",
                    super::info_modal::InfoHeading {title:"Station pairing",info:"Pair the RRLS with the primary for authenticated primary commands and relay control. Pairing is done by an administrator in Administration."}
                    settings_navigation::StationPairingShortcut {}
                }
                if crate::auth::can_view_data() {super::paired_settings::PairedSettings {theme:theme.clone()}}
                section {class:"gs-card gs26-station-card",h3 {"Station clocks"}
                    super::actions_tab::NetworkUtcControls {}
                    style {{include_str!("system_clock_settings.css")}}
                    super::recording_download::SystemClockSettings {}
                }
            },
            // The proximity lock's single home: its live status (everyone who
            // can open Settings), this device's part in it, then the station's
            // settings (read-only unless administrator).
            StationSection::Safety=>rsx! {
                div {class:"gs-card gs26-station-card",super::proximity_lock_view::ProximityStatusPanel {}}
                div {class:"gs-card gs26-station-card",super::proximity_lock_view::ProximityUserSettings {}}
                div {class:"gs-card gs26-station-card",super::proximity_lock_view::ProximityAdminSettings {theme:theme.clone()}}
                div {class:"gs-card gs26-station-card",super::about_safety::AboutSafety {}}
            },
            // Rendered outside this body (see GroundStationSettings).
            StationSection::Mode=>rsx! {},
            StationSection::Administration=>rsx! {section {class:"gs-card gs26-station-card",
                super::info_modal::InfoHeading {title:"Administration console",info:"The administration console holds station locations (GS and RRLS positions for the map and antenna aiming), station pairing (RRLS and primary), users and access, and sequence and panel permissions."}
                div {class:"gs26-station-actions",
                    button {r#type:"button",class:"gs-btn",onclick:move |_|on_manage_users.call(()),"Open administration console"}
                    settings_navigation::StationPairingShortcut {}
                }
            }},
        }
        // The station's generic parameter list (regulator set pressures and
        // the like): the cards of the parameters that name this section.
        super::station_parameters::StationParameterCards {section:section.key().to_string(),theme:theme.clone()}
    }
}

/// Layout shared by the station settings sections: compact section chips,
/// one card per block, buttons sized to their label.
const STATION_SETTINGS_CSS: &str = r#"
.gs26-station-subhead button{width:auto!important}
.gs26-settings .gs26-station-card h3{text-transform:none;letter-spacing:normal}
.gs26-station-card label{text-transform:none!important;letter-spacing:normal!important}
.gs26-station-card{gap:10px}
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

fn input_disabled_reason(abort_only_mode: bool, calibration_locked: bool) -> Option<String> {
    if !crate::auth::can_edit_calibration() {
        Some("This account cannot change the DAQ input.".into())
    } else if abort_only_mode && crate::auth::can_view_actions() {
        Some("Actions are disabled, so the DAQ input cannot be changed.".into())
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
fn FillSourceSetting(
    mut fill_targets: Signal<Option<FillTargetsConfig>>,
    disabled: bool,
) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut value = use_signal(|| None::<FillTargetsConfig>);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let mut supported = use_signal(|| false);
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
    rsx! {section {class:"gs-card gs26-station-card",
            super::form_controls::SettingSelect {
                label: "Fill cutoff loadcell".to_string(),
                id: "fill-cutoff-loadcell".to_string(),
                test_id: "fill-cutoff-loadcell".to_string(),
                value: value.read().as_ref().map(|cfg|cfg.fill_source.clone()).unwrap_or_default(),
                options: vec![
                    super::form_controls::SelectOption::new("kg50", "50 kg loadcell (signed calibrated value)"),
                    super::form_controls::SelectOption::new("kg1000_absolute", "1000 kg loadcell (absolute calibrated value)"),
                ],
                disabled: disabled||busy()||!supported()||value.read().is_none(),
                onchange:move|requested:String|{
                    if disabled||busy()||!supported(){return;}let Some(mut cfg)=value.read().clone()else{return;};
    if !matches!(requested.as_str(),"kg50"|"kg1000_absolute"){return;}
                    cfg.fill_source=requested.clone();busy.set(true);
                    spawn(async move {match settings_owner.post::<_,FillTargetsConfig>("/api/fill_targets",&cfg).await {
                        Ok(saved)=>{let confirmed=saved.fill_source==requested;fill_targets.set(Some(saved.clone()));value.set(Some(saved));message.set(if confirmed {"Fill source saved"}else{"The station did not confirm this fill source. Review the current selection."}.into());},
                        Err(_) if !settings_owner.current() => return,
                        Err(error) =>message.set(format!("Fill source not changed: {error}")),
                    }busy.set(false);});
                },
            }
            if !message().is_empty(){p {role:"status",class:"gs26-station-note","{message}"}}
        }}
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
        busy.set(true);
        spawn(async move {
            let body = serde_json::json!({ "mcp_vref_v": value });
            match settings_owner
                .post::<_, serde_json::Value>(MCP_VREF_PATH, &body)
                .await
            {
                Ok(raw) => {
                    let confirmed =
                        mcp_vref_from_calibration(&raw).filter(|v| (v - value).abs() < 0.0005);
                    if let Some(v) = confirmed {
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

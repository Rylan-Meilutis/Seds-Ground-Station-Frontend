use dioxus::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

use crate::auth;

use super::action_sections::{self as sections, ActionSection, ControlActivity, SectionSummary};
use super::blink::{ACTION_BLINK_CSS, action_animation_style};
use super::layout::{ActionSpec, ActionsTabLayout, ThemeConfig};
use super::{
    ActionPolicyMsg, BlinkMode, FillTargetsConfig, FluidFillTarget, RecordingStatusMsg,
    action_buttons_disabled_message, action_policy_control_enabled, command_feedback_active,
    translate_text,
};

mod supply;
use supply::*;
mod places;
mod rows;
pub(in crate::telemetry_dashboard) use rows::*;
mod panel_controls;
pub(in crate::telemetry_dashboard) use panel_controls::*;
mod gates;
pub(in crate::telemetry_dashboard) use gates::*;
mod mission_settings;
pub(in crate::telemetry_dashboard) use mission_settings::*;
mod proxy;
use proxy::*;

#[cfg(test)]
mod network_utc_reason_tests {
    #[test]
    fn rrls_network_utc_says_why_it_is_unavailable() {
        let proxy = |available: bool, reason: &str| -> crate::auth::CommandProxyStatus {
            serde_json::from_value(serde_json::json!({"available":available,"reason":reason,"primary_mode":null,"pending":null,"last":null})).unwrap()
        };
        assert_eq!(super::network_utc_reason(false, None), None);
        assert_eq!(
            super::network_utc_reason(true, Some(&proxy(true, ""))),
            None
        );
        assert_eq!(
            super::network_utc_reason(true, Some(&proxy(false, "waiting for capability")))
                .as_deref(),
            Some("Primary GS link not ready: waiting for capability")
        );
        assert_eq!(
            super::network_utc_reason(true, None).as_deref(),
            Some("Primary GS link not ready")
        );
    }
}
#[cfg(test)]
mod sequence_action_tests;

#[cfg(test)]
mod physical_confirmation_tests;

/// The Actions tab's one stylesheet (cards, grid, sections, status area).
const ACTIONS_CSS: &str = include_str!("actions_tab.css");

/// One line of the status area: the problem in a few words, detail behind (i).
#[component]
fn StatusLine(tone: &'static str, text: String, detail: String) -> Element {
    if text.trim().is_empty() {
        return rsx! {};
    }
    let class = match tone {
        "danger" => "gs26-status-line is-danger",
        "info" => "gs26-status-line is-info",
        _ => "gs26-status-line",
    };
    rsx! {
        p { class, "data-status-line": tone, role: if tone == "danger" { "alert" } else { "status" },
            span { class: "gs26-status-text", "{text}" }
            if !detail.trim().is_empty() {
                super::info_modal::InfoButton { title: text.clone(), body: detail }
            }
        }
    }
}

#[component]
pub fn ActionsTab(
    layout: ActionsTabLayout,
    action_policy: Signal<ActionPolicyMsg>,
    recording_status: Signal<RecordingStatusMsg>,
    abort_only_mode: bool,
    theme: ThemeConfig,
) -> Element {
    let mut supply_gesture = use_signal(|| None::<SupplyGesture>);
    let open_shown = use_hook(OpenShown::default);
    let open_shown_before = open_shown.begin();
    let places = use_hook(places::Places::default);
    // The supply button that shows why a press did not open it, and the count.
    let closed_notice = use_signal(|| (None::<(String, &'static str)>, 0_u32));
    // The last refused attempt on a disabled control: (command, line, detail).
    let mut attempt = use_signal(|| None::<(String, String, Option<String>)>);
    // Sections opened because a control was active: kept open for the session.
    let section_latched = use_hook(|| {
        std::rc::Rc::new(std::cell::RefCell::new(
            BTreeSet::<(String, ActionSection)>::new(),
        ))
    });
    let mut self_test_confirmation =
        use_signal(|| super::self_test_confirmation::Model::new(*super::WS_EPOCH.peek()));
    let mut self_test_owner =
        use_signal(|| None::<std::rc::Rc<super::recording_download::ExportOwner>>);
    let self_test_alive = super::recording_download::use_export_lifetime();
    let mut gse_request_gate = use_signal(String::new);
    let mut operational_status = use_signal(|| serde_json::Value::Null);
    let mut displayed_sequence = use_signal(|| [None; 6]);
    let mut sequence_now = use_signal(super::monotonic_now_ms);
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(250).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            sequence_now.set(super::monotonic_now_ms());
        }
    });
    let shared_sequence_status =
        use_context::<Signal<super::sequence_progress_host::StatusObservation>>();
    use_effect(move || {
        let observation = shared_sequence_status.read();
        let current_source = *super::WS_EPOCH.read();
        let now = super::judged_now_ms(*sequence_now.read());
        let mut confirmation = self_test_confirmation.peek().clone();
        let owner_retired = self_test_owner
            .peek()
            .as_ref()
            .is_some_and(|owner| !owner.is_current());
        if owner_retired {
            confirmation.retire(current_source, now);
            self_test_owner.set(None);
        }
        confirmation.observe(
            current_source,
            observation.source_epoch,
            observation.requested_at_ms,
            now,
            observation
                .error
                .is_none()
                .then(|| observation.value["dry_self_test_confirmed"].as_bool())
                .flatten(),
        );
        if *self_test_confirmation.peek() != confirmation {
            self_test_confirmation.set(confirmation);
        }
        if observation.source_epoch != current_source {
            if !operational_status.peek().is_null() {
                operational_status.set(serde_json::Value::Null);
            }
            let next = observed_indicators(&observation, current_source, now);
            if *displayed_sequence.peek() != next {
                displayed_sequence.set(next);
            }
            return;
        }
        // A read that keeps failing leaves the last good status in place with only
        // its error set. Past the freshness window that status (qualification,
        // overpressure, physical panel) is no longer current: say so instead.
        let unavailable = serde_json::json!({"unavailable":true});
        let status = if observation.error.is_some()
            && super::board_recovery_guard::status_age_ms(observation.requested_at_ms, now)
                > STATUS_FRESH_MS
        {
            &unavailable
        } else {
            &observation.value
        };
        if *operational_status.peek() != *status {
            operational_status.set(status.clone());
        }
        let recovery = auth::current_status().station_role.as_deref() == Some("rrls");
        let indicators = observed_indicators(&observation, current_source, now);
        if *displayed_sequence.peek() != indicators {
            displayed_sequence.set(indicators);
        }
        let next = if let Some(error) = observation.error.as_ref() {
            format!(
                "Cannot read {} GSE gate: {error}",
                if recovery {
                    "RRLS local backend"
                } else {
                    "backend"
                }
            )
        } else {
            request_gate_diagnostics(status, recovery)
        };
        if *gse_request_gate.peek() != next {
            gse_request_gate.set(next);
        }
    });
    let mut all_actions = layout.actions.clone();
    ensure_sequence_actions(&mut all_actions, &theme, &action_policy.read());
    let theme_light = super::tile_style::theme_is_light(&theme.app_background);
    all_actions
        .retain(|action| !redundant_supply_close(&action.cmd) && action.cmd != "AutoColdFlow");
    // Recover station is listed only while the station reports its own Abort latch.
    let station_recovery = action_policy.read().station_recovery.clone();
    all_actions.retain(|action| {
        action.cmd != super::station_recover::COMMAND || station_recovery.is_some()
    });
    for action in &mut all_actions {
        if matches!(action.cmd.as_str(), "Igniter" | "IgniterSequence") {
            action.group = "Manual GSE valves".into();
        }
    }
    all_actions.sort_by_key(|action| match action.group.as_str() {
        "GSE sequence actions" => 0,
        "Manual GSE valves" => 2,
        _ => 1,
    });
    // ABORT is never drawn disabled: an account that may not send it does not
    // see it at all (Rylan, 2026-12-28/29).
    let visible_actions = if auth::can_view_actions() {
        all_actions
            .iter()
            .filter(|action| {
                action.cmd != super::abort_press::COMMAND
                    || auth::can_send_command(super::abort_press::COMMAND)
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let mut action_policy_snapshot = action_policy.read().clone();
    super::BOARD_ABORT_SIGNAL
        .read()
        .constrain_launch_policy(&mut action_policy_snapshot);
    let software_buttons_enabled = action_policy_snapshot.software_buttons_enabled;
    // Open/closed choices are the operator's, per mode, read through the
    // shared remembered-section store every render (so the id always matches
    // the operator and mode shown). Before the first mode poll answers, the
    // station's last mode is shown, not Normal's defaults.
    let operating_mode = sections::display_mode(
        &super::UrlConfig::base_http(),
        &super::station_mode::current_snapshot(),
    );
    let mode_key = operating_mode.id().to_owned();
    let operator = auth::current_status().username;
    // Sections latched open by activity are per operator and mode too.
    let latch_scope = format!(
        "{}|{}",
        operator.as_deref().unwrap_or_default(),
        operating_mode.id()
    );
    let pending_confirmation = super::command_confirmation::pending_command();
    let held_supply = match supply_gesture.read().as_ref() {
        Some(SupplyGesture::Armed { base, .. }) => Some(base.clone()),
        _ => None,
    };
    let mut by_section: BTreeMap<ActionSection, Vec<&ActionSpec>> = BTreeMap::new();
    let mut summaries: BTreeMap<ActionSection, SectionSummary> = BTreeMap::new();
    let igt_active = super::igt::current_active();
    for &action in &visible_actions {
        let section = ActionSection::of(action.section);
        // HITL lists the ground-test commands; they apply (and show) only
        // with the HITL ground-test replay on.
        if section == ActionSection::GroundTest
            && !sections::ground_test_controls_shown(&operating_mode, igt_active)
        {
            continue;
        }
        by_section.entry(section).or_default().push(action);
        let control = action_policy_snapshot
            .controls
            .iter()
            .find(|c| c.cmd == action.cmd);
        let dispatch_cmd = supply_dispatch_command(&action.cmd, control.and_then(|c| c.actuated));
        let enabled = if action.cmd == super::station_recover::COMMAND {
            station_recovery
                .as_ref()
                .is_some_and(|view| view.disabled_reason.is_none())
        } else if super::igt::ticket_only(&action.cmd) {
            !abort_only_mode && super::igt_view::ticket_disabled_reason(&action.cmd).is_none()
        } else if action.cmd == super::radio_reject_test::COMMAND {
            super::radio_reject_test::enabled(
                super::radio_reject_test::RADIO_TEST.read().as_ref(),
                auth::current_status().station_role.as_deref() == Some("rrls"),
                *super::WS_CONNECTED_SIGNAL.read(),
            )
        } else {
            action_enabled(
                &action.cmd,
                dispatch_cmd,
                &action_policy_snapshot,
                self_test_confirmation.read().confirmed(),
                abort_only_mode,
            ) && sd_retry_block(&action.cmd).is_none()
        };
        let sequence = SEQUENCE_INDICATOR_COMMANDS
            .iter()
            .position(|command| *command == action.cmd)
            .and_then(|index| displayed_sequence.read()[index]);
        let progress = super::control_progress::view(control.and_then(|c| c.progress.as_ref()));
        let (proxy_pending, proxy_rejected) = proxy_request_state(&action.cmd, dispatch_cmd);
        let pending = proxy_pending
            || super::command_feedback_active(dispatch_cmd)
            || pending_confirmation
                .as_deref()
                .is_some_and(|cmd| cmd == action.cmd || cmd == dispatch_cmd)
            || held_supply.as_deref() == Some(action.cmd.as_str())
            || (action.cmd == "ValveSelfTest" && self_test_confirmation.read().busy());
        summaries.entry(section).or_default().add(control_activity(
            enabled,
            action_blink(&action.cmd, control, sequence),
            sequence,
            progress.as_ref(),
            pending,
            proxy_rejected,
        ));
    }
    let present: BTreeSet<ActionSection> = by_section.keys().copied().collect();
    let sd_retry_in_ground_test =
        by_section
            .get(&ActionSection::GroundTest)
            .is_some_and(|actions| {
                actions
                    .iter()
                    .any(|action| action.cmd == super::igt::SD_RETRY)
            });
    let section_views: Vec<(ActionSection, bool, SectionSummary, Vec<ActionLayoutRow>)> =
        sections::arrange_for(&operating_mode, &present, igt_active)
            .into_iter()
            .map(|(section, default_open)| {
                let mut summary = summaries.get(&section).copied().unwrap_or_default();
                summary.attention |= section_alert(section, &operational_status.read());
                let latch = (latch_scope.clone(), section);
                if summary.active() {
                    section_latched.borrow_mut().insert(latch.clone());
                }
                let active = summary.active() || section_latched.borrow().contains(&latch);
                let open = sections::is_open(
                    section,
                    default_open,
                    sections::explicit(operator.as_deref(), &mode_key, section),
                    active,
                );
                let rows = by_section
                    .get(&section)
                    .map(|actions| build_action_rows(actions))
                    .unwrap_or_default();
                (section, open, summary, rows)
            })
            // A section with nothing in it is not shown (Safety always has
            // the readiness and recovery panels).
            .filter(|(section, _, _, rows)| !rows.is_empty() || *section == ActionSection::Safety)
            .collect();
    let gse_status_section = gse_status_section(&section_views);
    // Section headers: the station's labels (mode profile `section_labels`).
    let section_labels: std::collections::BTreeMap<ActionSection, String> = section_views
        .iter()
        .map(|(section, ..)| (*section, operating_mode.profile.section_label(*section)))
        .collect();
    let rrls = auth::current_status().station_role.as_deref() == Some("rrls");
    let recording_ok = super::recording_store_view::indicator_text(&recording_status.read()).0;
    let proxy_status = super::COMMAND_PROXY_STATUS.read().clone();
    let send_error = super::COMMAND_SEND_ERROR.read().clone();
    let proxy_message = super::COMMAND_PROXY_MESSAGE.read().clone();
    let status_unavailable = operational_status.read()["unavailable"].as_bool() == Some(true);
    rsx! {
        div {
            class: "gs26-actions-body gs26-page",
            style { "{ACTION_BLINK_CSS}" }
            style { {ACTIONS_CSS} }
            h2 { class: "gs26-actions-title", "{translate_text(\"Actions\")}" }
            // The one status area: a line per real problem, detail behind (i).
            div { class: "gs26-actions-status", "data-actions-status": "", "aria-label": "Actions status",
                if abort_only_mode {
                    StatusLine { tone: "danger", text: translate_text("Actions disabled (header toggle)"), detail: translate_text("Disable Actions is on in the header. Every action and flight-state button except Abort is disabled until it is turned off.") }
                }
                if !software_buttons_enabled {
                    StatusLine { tone: "warn", text: translate_text("Software controls disabled by the station"), detail: action_buttons_disabled_message(&action_policy.read()) }
                }
                if let Some(error) = send_error {
                    StatusLine { tone: "danger", text: error, detail: String::new() }
                }
                if status_unavailable {
                    StatusLine { tone: "warn", text: "Sequence and panel status unavailable".to_string(), detail: String::new() }
                }
                if !recording_ok {
                    StatusLine { tone: "warn", text: super::recording_store_view::indicator_text(&recording_status.read()).1, detail: String::new() }
                }
                if rrls {
                    StatusLine { tone: "info", text: super::station_mode::description(&super::station_mode::OPERATING_MODE.read(), true), detail: String::new() }
                    StatusLine { tone: "info", text: primary_proxy_message(proxy_status.as_ref()), detail: String::new() }
                    if let Some(status) = proxy_status.as_ref().filter(|status| !status.available) {
                        StatusLine { tone: "warn", text: format!("Primary command control unavailable: {}", status.reason), detail: String::new() }
                        if super::settings_navigation::proxy_needs_pairing(status.paired, &status.reason) {
                            super::settings_navigation::StationPairingShortcut {}
                        }
                    }
                    if let Some(message) = proxy_message {
                        StatusLine { tone: "info", text: message, detail: String::new() }
                    }
                }
                super::igt_view::CurrentLaunchLatch {}
                // The station's estimate from the loaded fill, right before the fire.
                super::simulator_page::PreFireEstimate {}
                super::recovery_status::RecoveryStatus {}
            }
            for (section, open, summary, rows) in section_views.iter() {
                section {
                    key: "{section.id()}",
                    class: "gs26-action-section",
                    "data-section": section.id(),
                    "aria-labelledby": "gs26-actions-section-{section.id()}-heading",
                    if section.collapsible() {
                        h3 { style: "margin:0; min-width:0;",
                            button {
                                r#type: "button",
                                id: "gs26-actions-section-{section.id()}-heading",
                                class: "gs26-action-section-toggle",
                                "aria-expanded": if *open { "true" } else { "false" },
                                "aria-controls": "gs26-actions-section-{section.id()}",
                                "data-badge": summary.badge().unwrap_or(""),
                                onclick: {
                                    let section = *section;
                                    let open = *open;
                                    let operator = operator.clone();
                                    let mode_key = mode_key.clone();
                                    move |_| sections::toggle(operator.as_deref(), &mode_key, section, open)
                                },
                                span { "aria-hidden": "true", style: "flex:0 0 auto; width:1em;", if *open { "▾" } else { "▸" } }
                                span { style: "flex:1 1 auto; min-width:0; overflow-wrap:anywhere;", "{translate_text(&section_labels[section])}" }
                                span { class: "gs26-action-section-count", "{summary.count_label()}" }
                                if let Some(badge) = summary.badge() {
                                    span { class: "gs26-action-section-badge gs-badge gs-badge--warn", "{translate_text(badge)}" }
                                }
                            }
                        }
                    } else {
                        // Not collapsible: the same header, without the toggle.
                        h3 { id: "gs26-actions-section-{section.id()}-heading",
                            div { class: "gs26-action-section-toggle", style: "cursor:default;",
                                span { style: "flex:1 1 auto; min-width:0; overflow-wrap:anywhere;", "{translate_text(&section_labels[section])}" }
                                if !rows.is_empty() {
                                    span { class: "gs26-action-section-count", "{summary.count_label()}" }
                                }
                            }
                        }
                    }
                    if *open {
                        div {
                            id: "gs26-actions-section-{section.id()}",
                            class: "gs26-action-section-body",
                            if *section == ActionSection::GroundTest {
                                super::igt_view::GroundTestPanel {inhibited:abort_only_mode,retry_in_section:sd_retry_in_ground_test}
                            }
                            if *section == ActionSection::Safety {
                                div { class: "gs26-action-panel", super::board_abort_readiness::BoardAbortReadiness {show_hitl_interlocks:true} }
                                div { class: "gs26-action-panel", "aria-label": "Recovery actions", super::recovery_marker::RecoveryMarker {} }
                                div { class: "gs26-action-grid gs26-actions-row",
                                    super::board_recovery_panel::ResetAllBoards {}
                                    UnavailableControls {policy:action_policy_snapshot.clone(),actions:visible_actions.iter().map(|action|(action.cmd.clone(),action.label.clone())).collect(),theme:theme.clone()}
                                }
                                if visible_actions.is_empty() {
                                    p { class: "gs-notice", "{translate_text(\"No actions are available for this user.\")}" }
                                }
                            }
                            for row in rows.iter() {
                                match row {
                                    ActionLayoutRow::Heading(label) => rsx! {
                                        if *label==GSE_SEQUENCE_GROUP {
                                            h4 {class:"gs26-action-group-label","{label}"}
                                        }
                                        if *label==GSE_SEQUENCE_GROUP && gse_status_section==Some(*section) {
                                          div {class:"gs26-action-panel","data-gse-sequence-panel":"",
                                            if auth::current_status().station_role.as_deref()==Some("rrls") {
                                                p {"Pressure limits, dry self-test confirmation and qualification changes must be made at the primary ground station."}
                                            }
                                            if operational_status.read()["overpressure_latched"].as_bool().unwrap_or(false) {
                                                super::gse_panel::OverpressureAcknowledge {
                                                    latched: true,
                                                    peak_psi: operational_status.read()["overpressure"]["peak_psi"].as_f64(),
                                                    detail: operational_status.read()["overpressure"]["message"].as_str().unwrap_or_default().to_string(),
                                                }
                                            }
                                            super::gse_panel::TankSensorFault { detail: super::gse_panel::tank_sensor_fault(&operational_status.read()["overpressure"]).unwrap_or_default() }
                                            if operational_status.read()["request_gate"]["flight_state"].as_str() == Some("Aborted") || operational_status.read()["automatic_abort_claimed"].as_bool().unwrap_or(false) {super::gse_panel::ClearGseAbort {}}
                                            div {class:"gs26-check-row",
                                            label {style:"display:flex;align-items:center;gap:var(--gs-space-2);min-width:0;",for confirm_key in [format!("self-test-confirm-{}-{}", self_test_confirmation.read().serial(), self_test_confirmation.read().busy())] {input {key:"{confirm_key}",r#type:"checkbox",checked:self_test_confirmation.read().confirmed(),disabled:auth::current_status().station_role.as_deref()==Some("rrls")||self_test_confirmation.read().busy()||self_test_confirmation.read().exhausted()||abort_only_mode||!auth::can_send_command("ValveSelfTest"),onchange:{let self_test_alive=self_test_alive.clone();move |event| {
                                                if abort_only_mode||auth::current_status().station_role.as_deref()==Some("rrls")||!auth::can_send_command("ValveSelfTest") {return;}
                                                let mut next=self_test_confirmation.peek().clone();
                                                let ticket=next.begin(event.checked(),*super::WS_EPOCH.peek(),super::monotonic_now_ms());
                                                self_test_confirmation.set(next);
                                                let Some(ticket)=ticket else{return;};
                                                let alive=self_test_alive.clone();
                                                let selected=self_test_confirmation;
                                                let captured=isolation_confirmation_request(ticket.desired,move || alive.load(std::sync::atomic::Ordering::Acquire)&&selected.try_peek().is_ok_and(|model|model.owns(ticket)));
                                                let (owner,request)=match captured {Ok(captured)=>captured,Err(error)=>{let mut next=self_test_confirmation.peek().clone();next.finish(ticket,Err(error),super::monotonic_now_ms());self_test_confirmation.set(next);return;}};
                                                self_test_owner.set(Some(owner.clone()));
                                                spawn(async move {
                                                    let result=request.await;
                                                    if !owner.is_current(){return;}
                                                    let mut next=self_test_confirmation.peek().clone();
                                                    if next.finish(ticket,result.map(|_|()),super::monotonic_now_ms()){self_test_confirmation.set(next);}
                                                });
                                            }}}} " Unlock dry valve self-test: I confirm gas supplies are isolated and the area is clear" }
                                            super::info_modal::InfoButton {title:"Dry valve self-test".to_string(),body:"Set the empty-tank PT acceptance limit in Settings → Ground Station → GSE limits and plumbing before starting the valve test.".to_string()}
                                            }
                                            if !self_test_confirmation.read().notice.is_prompt() {
                                                p {role:"status","{self_test_confirmation.read().notice.text()}"}
                                            }
                                            super::gse_panel::QualificationStatus {status:operational_status,disabled:abort_only_mode}
                                            crate::telemetry_dashboard::fill_dump_view::FillDumpLive {status:operational_status}
                                            super::gse_panel::HitlNitrogenOverride {status:operational_status,disabled:abort_only_mode}
                                            div {class:"gs26-info-heading",style:"color:var(--gs-text-muted);font:600 var(--gs-text-sm)/1.4 var(--gs-font);",span {"Sequence diagnostics"} super::info_modal::InfoButton {title:"Sequence diagnostics".to_string(),body:gse_request_gate.read().replace(" · ","\n\n")}}
                                          }
                                        }
                                    },
                                    _ => rsx! {},
                                }
                            }
                            // One continuous grid per section: no group, hint or
                            // Cold Flow starts a new row; the last row keeps the
                            // same column widths (rows::packed_items).
                            if rows.iter().any(|row| matches!(row, ActionLayoutRow::Items(_) | ActionLayoutRow::ColdFlow)) {
                                div {
                                    class: "gs26-action-pack",
                                    "data-action-pack": section.id(),
                                    // Keyed: a card that comes or goes never turns a pressed or
                                    // focused button into another command. A press counts only
                                    // at its old place, ABORT everywhere (places.rs).
                                    {places.items(*section, rows).into_iter().map(|(key, place, item)| match item {
                                                    PackedItem::ColdFlow => rsx! {
                                                        super::cold_flow::AutoColdFlow {key:"{key}",status:shared_sequence_status,disabled:abort_only_mode,theme:theme.clone()}
                                                    },
                                                    PackedItem::Action(action) if action.cmd == super::station_recover::COMMAND => rsx! {
                                                        super::station_recover::RecoverStationControl { key: "{key}", view: station_recovery.clone().unwrap_or_default() }
                                                    },
                                                    // Enter / LIVE PYRO: ticketed and confirmed, never the plain command path.
                                                    PackedItem::Action(action) if super::igt::ticket_only(&action.cmd) => rsx! {
                                                        super::igt_view::IgtTicketControl { key: "{key}", cmd: action.cmd.clone(), inhibited: abort_only_mode }
                                                    },
                                                    PackedItem::Action(action) if action.cmd == super::radio_reject_test::COMMAND => rsx! {
                                                        div { key: "{key}", class: "gs26-action-panel gs26-action-wide", style: "grid-column:1/-1;", super::radio_reject_test::RadioTestControl {} }
                                                    },
                                                    PackedItem::Action(action) => {
                                                        let control = action_policy_snapshot
                                                            .controls
                                                            .iter()
                                                            .find(|c| c.cmd == action.cmd)
                                                            .cloned();
                                                        let is_supply = matches!(action.cmd.as_str(), "Nitrogen" | "Nitrous");
                                                        let dispatch_cmd = supply_dispatch_command(&action.cmd, control.as_ref().and_then(|c| c.actuated)).to_owned();
                                                        if is_supply { open_shown.drawn(&open_shown_before, &action.cmd, &dispatch_cmd, super::monotonic_now_ms()); }
                                                        let dispatch_control = action_policy_snapshot.controls.iter().find(|c| c.cmd == dispatch_cmd);
                                                        let sd_blocked = sd_retry_block(&action.cmd);
                                                        let is_abort = action.cmd == super::abort_press::COMMAND;
                                                        // ABORT is never greyed out or disabled (Rylan, 2026-12-29):
                                                        // red with its ring and bloom, it takes every press and a
                                                        // press that cannot go out says why. Why a press would not
                                                        // go out now is only an informational line in its badge.
                                                        let abort_unsent = if is_abort { super::abort_press::unsent_reason() } else { None };
                                                        let enabled = action_enabled(&action.cmd, &dispatch_cmd, &action_policy_snapshot, self_test_confirmation.read().confirmed(), abort_only_mode)
                                                            && sd_blocked.is_none()
                                                            || is_abort && auth::can_send_command(super::abort_press::COMMAND);
                                                        places.drawn(place, enabled);
                                                        let valve_closes = is_supply && enabled && dispatch_cmd != action.cmd && control.as_ref().and_then(|c| c.actuated) == Some(true);
                                                        // "Closed" only beside Open, "Close not sent" only beside Close.
                                                        let supply_notice = closed_notice.read().0.as_ref()
                                                            .filter(|(base, text)| *base == action.cmd && (*text == CLOSED_NOTICE) == (dispatch_cmd == action.cmd))
                                                            .map(|(_, text)| *text);
                                                        places.valve(&format!("action:{}", action.cmd), valve_closes);
                                                        // A Launch latched closed by a ground-test FC image says so in
                                                        // full, never clipped to the card's two lines.
                                                        let latch_reason = matches!(action.cmd.as_str(), "Launch" | "GroundStationLaunch")
                                                            .then(super::igt::current_launch_latch).flatten()
                                                            .and_then(|latch| super::igt::launch_reason(dispatch_control.and_then(backend_disabled_reason), Some(&latch)));
                                                        // Every disabled action shows why (Launch included), not only
                                                        // the GSE sequence group.
                                                        let proxy_reason = auth::primary_proxy_unavailable_reason(&dispatch_cmd);
                                                        let disabled_reason = if enabled {
                                                            None
                                                        } else if let Some(reason) = proxy_reason.as_deref() {
                                                            Some(reason)
                                                        } else if !auth::can_send_command(&dispatch_cmd) {
                                                            Some("Not permitted by your account")
                                                        } else if abort_only_mode {
                                                            Some("Actions Disabled is on (header toggle)")
                                                        } else if let Some(reason) = latch_reason.as_deref() {
                                                            Some(reason)
                                                        } else if let Some(reason) = sd_blocked {
                                                            Some(reason)
                                                        } else if let Some(reason) = dispatch_control.and_then(backend_disabled_reason) {
                                                            Some(reason)
                                                        } else if !action_policy_snapshot.software_buttons_enabled {
                                                            Some("Software controls disabled by backend")
                                                        } else if dispatch_control.is_none() {
                                                            Some("Command missing from backend policy")
                                                        } else if !dispatch_control.unwrap().enabled {
                                                            Some("Disabled by GroundStation")
                                                        } else if action.cmd=="ValveSelfTest" {
                                                            Some("Confirm dry valve self-test first")
                                                        } else {
                                                            None
                                                        };
                                                        // Locked by a show-on-attempt reason alone (the proximity
                                                        // lock): a lock badge now, the station's line on a try.
                                                        let station_reason = dispatch_control.and_then(backend_disabled_reason);
                                                        let attempt_message = dispatch_control
                                                            .and_then(|c| c.attempt_message.clone())
                                                            .filter(|_| !enabled && disabled_reason == station_reason);
                                                        let locked = attempt_message.is_some();
                                                        let attempt_line = attempt_message.clone().or_else(|| disabled_reason.map(|reason| format!("Unavailable: {}", reason.trim_end_matches('.'))));
                                                        let attempt_detail = if locked { station_reason.map(str::to_owned) } else { None };
                                                        let shown_attempt = attempt.read().as_ref().filter(|(cmd, _, _)| !enabled && *cmd == action.cmd).map(|(_, line, detail)| (line.clone(), detail.clone()));

                                                        let sequence = SEQUENCE_INDICATOR_COMMANDS.iter().position(|command| *command==action.cmd)
                                                            .and_then(|index| displayed_sequence.read()[index]);
                                                        let blink = action_blink(&action.cmd, control.as_ref(), sequence);
                                                        // The one state rule the watch also uses (tile_style).
                                                        let tile = super::tile_style::tile_state(&action.cmd, enabled, control.as_ref(), sequence, command_feedback_active(&action.cmd));
                                                        let actuated = tile.actuated;
                                                        let unconfirmed = tile.unconfirmed;
                                                        let progress = tile.progress.clone();
                                                        let requested = cosmetic_requested(&action.cmd, control.as_ref().and_then(|c| c.requested), control.as_ref().and_then(|c| c.actuated));
                                                        let requested_label = match requested { Some(true) => "Requested: On", Some(false) => "Requested: Off", None => "Requested: unknown" };
                                                        let network_note = control.as_ref().filter(|_| cosmetic_output_action(&action.cmd)).and_then(|c| c.network_note.as_deref());
                                                        let (network_label, _) = cosmetic_network_labels(actuated.is_some(), network_note);
                                                        let sequence_label = tile.sequence_label;
                                                        let badge_visibility = if tile.badge.is_some() { "visible" } else { "hidden" };
                                                        let badge_label = tile.badge.unwrap_or("Disabled");
                                                        let role = super::tile_style::ROLE_TABLE.resolve(action.role.as_deref(), &action.cmd, action.section);
                                                        let output_state = super::tile_style::OutputState::of(actuated, unconfirmed);
                                                        let role_style = super::tile_style::card_style(role, theme_light, enabled, output_state);
                                                        let progress_animation = progress.as_ref().map(|p| p.animation).unwrap_or("");
                                                        let progress_state = progress.as_ref().map(|p| p.state).unwrap_or("");
                                                        let progress_detail = progress.as_ref().map(|p| p.detail.clone()).unwrap_or_default();
                                                        let progress_busy = progress.as_ref().is_some_and(|p| p.busy);
                                                        let command_source = format!("action:{}", action.cmd);
                                                        let card_class = action_card_class(role.is_danger(), output_state, sequence.is_some() || progress_busy);
                                                        let animation = action_animation_style(enabled, blink, actuated);
                                                        rsx! {
                                                          div { key: "{key}", class: "gs26-action-cell",
                                                           div { class: "gs26-action-hit",
                                                            button {
                                                                r#type: "button",
                                                                class: "gs26-action-control {card_class}",
                                                                style: "{role_style} {animation} {progress_animation}",
                                                                "data-role": "{role.role}",
                                                                // ABORT always takes the press and says why it was not sent.
                                                                disabled: !enabled && !is_abort,
                                                                aria_disabled: !enabled,
                                                                "data-abort-press": super::abort_press::marker(&action.cmd),
                                                                "data-abort-unsent": if abort_unsent.is_some() { "true" },
                                                                title: "{abort_unsent.as_deref().or(disabled_reason).unwrap_or(\"\")}",
                                                                "data-locked": if locked { "true" } else { "false" },
                                                                aria_busy: sequence == Some(super::sequence_indicator::Progress::Running) || progress_busy,
                                                                "data-progress": progress_state,
                                                                "data-sequence-state": sequence_label,
                                                                "data-dispatch-command": "{dispatch_cmd}",
                                                                onpointerdown: {
                                                                    let shown = open_shown.clone();
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    let places = places.clone();
                                                                    move |event| {
                                                                        if enabled {
                                                                            if is_supply && event.is_primary() && (event.pointer_type()=="touch" || event.trigger_button()==Some(dioxus::html::input_data::MouseButton::Primary)) {
                                                                                arm_supply_gesture(&mut supply_gesture, &base, &cmd, SupplyGestureOrigin::Pointer { id:event.pointer_id(), touch_companion_pending:event.pointer_type()=="touch" }, &shown);
                                                                            }
                                                                            super::command_pointer_down_event(&source, &cmd, &event, false); places.pressed(&source, super::held_press(&source), place); places.valve(&source, valve_closes);
                                                                        }
                                                                    }
                                                                },
                                                                onpointerup: { let base = action.cmd.clone(); let source=command_source.clone(); move |event| { super::command_pointer_up_event(&source,&event); if is_supply && event.is_primary() { finish_supply_pointer(&mut supply_gesture, &base, event.pointer_id(), false); } } },
                                                                onpointercancel: { let base = action.cmd.clone(); let source=command_source.clone(); move |event| { super::command_pointer_cancel_event(&source,&event); if is_supply && event.is_primary() { finish_supply_pointer(&mut supply_gesture, &base, event.pointer_id(), true); } } },
                                                                onmousedown: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let source = command_source.clone();
                                                                    let places = places.clone();
                                                                    move |event| { if enabled { super::command_mouse_down_event(&source, &cmd, &event, false); places.pressed(&source, super::held_press(&source), place); places.valve(&source, valve_closes); } }
                                                                },
                                                                onmouseup: {let source=command_source.clone();move |event|{super::command_mouse_up_event(&source,&event);}},
                                                                ontouchstart: {
                                                                    let shown = open_shown.clone();
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    let places = places.clone();
                                                                    move |event| {
                                                                        if enabled {
                                                                            let single = event.touches().len()==1;
                                                                            if is_supply && single { arm_supply_gesture(&mut supply_gesture, &base, &cmd, SupplyGestureOrigin::Touch, &shown); }
                                                                            super::command_touch_start_event(&source, &cmd, &event, false); places.pressed(&source, super::held_press(&source), place); places.valve(&source, valve_closes);
                                                                        }
                                                                    }
                                                                },
                                                                ontouchend: {let source=command_source.clone();move |event|{super::command_touch_end_event(&source,&event);}},
                                                                ontouchcancel: { let base = action.cmd.clone(); let source=command_source.clone(); move |event| { super::command_touch_cancel_event(&source,&event); if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); } } },
                                                                onmouseleave: { let base = action.cmd.clone(); move |_| { if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); } } },
                                                                onblur: { let base = action.cmd.clone(); move |_| { if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); } } },
                                                                onkeydown: {
                                                                    let shown = open_shown.clone();
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    let places = places.clone();
                                                                    move |event| {
                                                                        let key = event.key();
                                                                        if matches!(key, Key::Escape | Key::Tab) {
                                                                            if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); }
                                                                        } else if !event.is_auto_repeating() && (key==Key::Enter || key.to_string()==" ") && enabled {
                                                                            if is_supply { arm_supply_gesture(&mut supply_gesture, &base, &cmd, SupplyGestureOrigin::Keyboard, &shown); }
                                                                            super::command_key_down_event(&source, &cmd, &event, false); places.pressed(&source, super::held_press(&source), place); places.valve(&source, valve_closes);
                                                                        }
                                                                    }
                                                                },
                                                                onkeyup: {let source=command_source.clone();move |event|{super::command_key_up_event(&source,&event);}},
                                                                onclick: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    let line = attempt_line.clone();
                                                                    let detail = attempt_detail.clone();
                                                                    let places = places.clone();
                                                                    move |event| {
                                                                        // A try on a disabled card: one short line at this card.
                                                                        if !enabled && !is_abort {
                                                                            if let Some(line) = line.clone() { attempt.set(Some((base.clone(), line, detail.clone()))); }
                                                                            return;
                                                                        }
                                                                        if !is_abort && places.lost(&source, super::held_press(&source), place) {
                                                                            // A held Close: kept while the valve was open the whole time. If the
                                                                            // button means Open by now, the lines below send nothing and say so.
                                                                            let close = is_supply && matches!(supply_gesture.peek().as_ref(), Some(SupplyGesture::Armed { base: pressed, command, .. }) if *pressed == base && *command != base);
                                                                            if !close || cmd != base && !places.closes(&source) {
                                                                                super::command_terminal(&source, |_| true, true);
                                                                                if is_supply { supply_gesture.set(None); }
                                                                                if close { show_notice(closed_notice, &base, CLOSE_LOST_NOTICE); }
                                                                                return;
                                                                            }
                                                                        }
                                                                        let chosen = if is_supply {
                                                                            let original = supply_gesture.write().take();
                                                                            let Some(gesture) = original else { super::clear_command_feedback_latches(); return; };
                                                                            let (chosen, early) = match &gesture { SupplyGesture::Armed {command,early,..}=>(command.clone(),*early), SupplyGesture::Cancelled=>{super::clear_command_feedback_latches();return;} };
                                                                            // The valve closed under this press, or just before it:
                                                                            // never an Open, and the button says so.
                                                                            if cmd == base && (early || chosen != cmd) {
                                                                                show_notice(closed_notice, &base, CLOSED_NOTICE);
                                                                                super::clear_command_feedback_latches();
                                                                                return;
                                                                            }
                                                                            // Companions cannot choose another command. Changed
                                                                            // feedback cancels this supply press; neither the old
                                                                            // Close nor a newly inferred Open is dispatched.
                                                                            if chosen != cmd || !gesture.current(&base, &chosen, super::monotonic_now_ms()) { super::clear_command_feedback_latches(); return; }
                                                                            chosen
                                                                        } else { cmd.clone() };
                                                                        if enabled || is_abort { super::command_click(&source, &chosen, &event, false); }
                                                                    }
                                                                },
                                                                if let Some(notice) = super::abort_press::notice().filter(|_| is_abort) { span { class: "gs26-action-name gs26-abort-notice", role: "alert", "{translate_text(&notice)}" } }
                                                                else if let Some(text) = supply_notice { span { class: "gs26-action-name", role: "alert", title: "{action.label}", "{translate_text(text)}" } }
                                                                else { span { class: "gs26-action-name", title: "{action.label}", "data-cosmetic": if cosmetic_output_action(&action.cmd) { "true" }, "{action.label}" } }
                                                                span {
                                                                    class: "gs26-action-badge",
                                                                    "data-empty": if badge_visibility == "hidden" && !locked && abort_unsent.is_none() { "true" },
                                                                    "aria-hidden": enabled && !unconfirmed && sequence_label.is_empty() && abort_unsent.is_none(),
                                                                    style: if abort_unsent.is_some() { "justify-self:stretch; white-space:normal;" },
                                                                    title: if cosmetic_output_action(&action.cmd) { "{requested_label}; {network_label}" } else { "{progress_detail}" },
                                                                    if let Some(why) = abort_unsent.as_deref() {
                                                                        span { class: "gs26-abort-why", style: "white-space:normal; text-transform:none; letter-spacing:0;", "{translate_text(why)}" }
                                                                    } else if locked {
                                                                        svg { view_box: "0 0 16 16", "aria-hidden": "true", path { d: "M4 7V5a4 4 0 0 1 8 0v2h1v8H3V7h1zm2 0h4V5a2 2 0 0 0-4 0v2z", fill: "currentColor" } }
                                                                        "{translate_text(\"Locked\")}"
                                                                    } else {
                                                                        "{translate_text(badge_label)}"
                                                                    }
                                                                }
                                                            }
                                                            // A disabled button gets no clicks: a try lands on this
                                                            // cover and says why, at this card.
                                                            if !enabled && !is_abort && attempt_line.is_some() {
                                                                span { class: "gs26-action-try", "aria-hidden": "true", "data-action-try": "{action.cmd}",
                                                                    onclick: {
                                                                        let cmd = action.cmd.clone();
                                                                        let line = attempt_line.clone();
                                                                        let detail = attempt_detail.clone();
                                                                        move |_| { if let Some(line) = line.clone() { attempt.set(Some((cmd.clone(), line, detail.clone()))); } }
                                                                    },
                                                                }
                                                            }
                                                           }
                                                            if let Some((line, detail)) = shown_attempt {
                                                                p { class: "gs26-action-attempt", role: "alert", "data-action-attempt": "{action.cmd}",
                                                                    span { "{line}" }
                                                                    if let Some(detail) = detail {
                                                                        super::info_modal::InfoButton { title: action.label.clone(), body: detail }
                                                                    }
                                                                }
                                                            }
                                                          }
                                                        }
                                                    }
                                        })}
                                }
                            }
                        }
                    }
                }
            }
            super::gse_panel::PhysicalPanelStatus {status:operational_status}

        }
    }
}

#[cfg(test)]
mod mode_label_tests {
    use super::request_gate_diagnostics;
    #[test]
    fn local_mode_is_scoped_and_absent_mode_stays_unknown() {
        let mut status =
            serde_json::json!({"request_gate":{"hitl_mode":false,"flight_state":"Idle"}});
        assert!(
            request_gate_diagnostics(&status, true)
                .starts_with("RRLS local backend: mode=non-HITL")
        );
        status["request_gate"]["hitl_mode"] = serde_json::Value::Bool(true);
        assert!(
            request_gate_diagnostics(&status, true).starts_with("RRLS local backend: mode=HITL")
        );
        status["request_gate"]
            .as_object_mut()
            .unwrap()
            .remove("hitl_mode");
        assert!(
            request_gate_diagnostics(&status, true).starts_with("RRLS local backend: mode=unknown")
        );
        assert!(request_gate_diagnostics(&status, false).starts_with("Backend gate: mode=unknown"));
        assert!(
            request_gate_diagnostics(&serde_json::Value::Null, true)
                .contains("diagnostics unavailable")
        );
    }
}

#[cfg(test)]
mod network_note_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "action_sections_render_tests.rs"]
mod section_render_tests;

#[cfg(test)]
mod fill_target_fluid_tests;

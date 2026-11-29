// frontend/src/telemetry_dashboard/actions_tab.rs

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
mod rows;
pub(in crate::telemetry_dashboard) use rows::*;
mod flight_setup;
pub(in crate::telemetry_dashboard) use flight_setup::*;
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

#[component]
pub fn ActionsTab(
    layout: ActionsTabLayout,
    action_policy: Signal<ActionPolicyMsg>,
    recording_status: Signal<RecordingStatusMsg>,
    abort_only_mode: bool,
    theme: ThemeConfig,
) -> Element {
    let mut supply_gesture = use_signal(|| None::<SupplyGesture>);
    // Operator open/closed choices per storage key (operator + mode), read
    // from storage once; `section_revision` re-renders after a toggle.
    let section_choices = use_hook(|| {
        std::rc::Rc::new(std::cell::RefCell::new(
            HashMap::<String, sections::Choices>::new(),
        ))
    });
    let mut section_revision = use_signal(|| 0u64);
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
        let _tick = *sequence_now.read();
        let now = super::monotonic_now_ms();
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
            let next = sequence_indicators(&serde_json::Value::Null, u64::MAX, false);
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
        let indicators = sequence_indicators(
            status,
            super::board_recovery_guard::status_age_ms(observation.requested_at_ms, now),
            recovery,
        );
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
    let visible_actions = if auth::can_view_actions() {
        all_actions.iter().collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let mut action_policy_snapshot = action_policy.read().clone();
    super::BOARD_ABORT_SIGNAL
        .read()
        .constrain_launch_policy(&mut action_policy_snapshot);
    let software_buttons_enabled = action_policy_snapshot.software_buttons_enabled;
    let operating_mode = sections::OperatingMode::from_effective(
        super::station_mode::current_snapshot()["effective_mode"].as_str(),
        false,
    );
    let operator = auth::current_status().username;
    let choices_key = sections::storage_key(operator.as_deref(), operating_mode);
    let _ = section_revision();
    let choices = section_choices
        .borrow_mut()
        .entry(choices_key.clone())
        .or_insert_with(|| sections::load(operator.as_deref(), operating_mode))
        .clone();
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
            && !sections::ground_test_controls_shown(operating_mode, igt_active)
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
        sections::arrange_for(operating_mode, &present, igt_active)
            .into_iter()
            .map(|(section, default_open)| {
                let mut summary = summaries.get(&section).copied().unwrap_or_default();
                summary.attention |= section_alert(section, &operational_status.read());
                let latch = (choices_key.clone(), section);
                if summary.active() {
                    section_latched.borrow_mut().insert(latch.clone());
                }
                let active = summary.active() || section_latched.borrow().contains(&latch);
                let open = sections::is_open(
                    section,
                    default_open,
                    sections::explicit(&choices, section),
                    active,
                );
                let rows = by_section
                    .get(&section)
                    .map(|actions| build_action_rows(actions))
                    .unwrap_or_default();
                (section, open, summary, rows)
            })
            .collect();
    let gse_status_section = gse_status_section(&section_views);
    rsx! {
        div {
            class: "gs26-actions-body",
            style: "
                padding:var(--gs-space-4);
                display:flex;
                flex-direction:column;
                gap:var(--gs-space-3);
                width:100%;
                max-width:none;
                box-sizing:border-box;
                align-self:stretch;
            ",
            style { "{ACTION_BLINK_CSS}" }
            h2 { style: "margin:0; color:{theme.text_primary}; font-size:var(--gs-text-lg);", "{translate_text(\"Actions\")}" }
            for (section, open, summary, rows) in section_views.iter() {
                section {
                    key: "{section.id()}",
                    class: "gs26-action-section",
                    "data-section": section.id(),
                    "aria-labelledby": "gs26-actions-section-{section.id()}-heading",
                    style: "display:flex; flex-direction:column; gap:var(--gs-space-3); width:100%; min-width:0; box-sizing:border-box;",
                    if section.collapsible() {
                        h3 { style: "margin:0; min-width:0;",
                            button {
                                r#type: "button",
                                id: "gs26-actions-section-{section.id()}-heading",
                                class: "gs26-action-section-toggle",
                                "aria-expanded": if *open { "true" } else { "false" },
                                "aria-controls": "gs26-actions-section-{section.id()}",
                                "data-badge": summary.badge().unwrap_or(""),
                                style: "{section_header_style(&theme)}",
                                onclick: {
                                    let section = *section;
                                    let open = *open;
                                    let key = choices_key.clone();
                                    let store = section_choices.clone();
                                    let operator = operator.clone();
                                    move |_| {
                                        let mut cache = store.borrow_mut();
                                        let choices = cache.entry(key.clone()).or_default();
                                        sections::toggle(choices, section, open);
                                        sections::save(operator.as_deref(), operating_mode, choices);
                                        drop(cache);
                                        section_revision += 1;
                                    }
                                },
                                span { "aria-hidden": "true", style: "flex:0 0 auto; width:1em;", if *open { "▾" } else { "▸" } }
                                span { style: "flex:1 1 auto; min-width:0; overflow-wrap:anywhere;", "{translate_text(section.label())}" }
                                span { class: "gs26-action-section-count", style: "flex:0 0 auto; font-size:var(--gs-text-xs); font-weight:600; color:{theme.text_muted};", "{summary.count_label()}" }
                                if let Some(badge) = summary.badge() {
                                    span {
                                        class: "gs26-action-section-badge",
                                        style: "flex:0 0 auto; padding:0.14rem 0.5rem; border-radius:999px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:0.68rem; font-weight:800; line-height:1.2; text-transform:uppercase; letter-spacing:0.04em;",
                                        "{translate_text(badge)}"
                                    }
                                }
                            }
                        }
                    } else {
                        h3 { id: "gs26-actions-section-{section.id()}-heading", class: "gs-section-label", style: "margin:0;", "{translate_text(section.label())}" }
                    }
                    if *open {
                        div {
                            id: "gs26-actions-section-{section.id()}",
                            style: "display:flex; flex-direction:column; gap:var(--gs-space-3); width:100%; max-width:none; min-width:0; box-sizing:border-box; align-self:stretch;",
                            if *section == ActionSection::GroundTest {
                                super::igt_view::GroundTestPanel {inhibited:abort_only_mode,retry_in_section:sd_retry_in_ground_test}
                            }
                            if *section == ActionSection::Safety {
                            super::recording_store_view::RecordingIndicator {status: recording_status}
                            super::igt_view::CurrentLaunchLatch {}
                            super::proximity_lock_view::ProximityActionsNotice {}
                            super::board_abort_readiness::BoardAbortReadiness {show_hitl_interlocks:true}
                            section {"aria-label":"Recovery actions",class:"gs26-actions-stack",
                                super::recovery_status::RecoveryStatus {}
                                super::recovery_marker::RecoveryMarker {}
                            }
                            if auth::current_status().station_role.as_deref() == Some("rrls") {
                                p {role:"status",
                                    {super::station_mode::description(&super::station_mode::OPERATING_MODE.read(), true)}
                                }
                            }
                            if auth::current_status().station_role.as_deref() == Some("rrls") {
                                p { role:"status",
                                    {primary_proxy_message(super::COMMAND_PROXY_STATUS.read().as_ref())}
                                }
                                if let Some(status) = super::COMMAND_PROXY_STATUS.read().as_ref().filter(|status| !status.available) {
                                    p {role:"status", "Primary command control unavailable: {status.reason}"}
                                    if super::settings_navigation::proxy_needs_pairing(status.paired, &status.reason) {
                                        super::settings_navigation::StationPairingShortcut {}
                                    }
                                }
                                if let Some(message) = super::COMMAND_PROXY_MESSAGE.read().clone() {
                                    p {role:"status", "{message}"}
                                }
                            }
                            if let Some(error) = super::COMMAND_SEND_ERROR.read().clone() {
                                div {role:"alert",style:"padding:10px 12px;border-radius:8px;color:{theme.error_text};background:{theme.error_background};border:1px solid {theme.error_border};font-size:0.95rem;line-height:1.45;min-width:0;max-width:100%;overflow-wrap:anywhere;box-sizing:border-box;","{error}"}
                            }
                            if abort_only_mode {
                                p {class:"gs-notice gs-notice--danger",
                                    "{translate_text(\"Disable Actions is enabled. All action and flight-state buttons except Abort are disabled.\")}"
                                }
                            }
                            if !software_buttons_enabled {
                                p {class:"gs-notice gs-notice--warn",
                                    "{action_buttons_disabled_message(&action_policy.read())}"
                                }
                            }
                            div {class:"gs26-actions-row",style:"display:flex;flex-wrap:wrap;gap:var(--gs-space-2);align-items:center;",
                                super::board_recovery_panel::ResetAllBoards {}
                                UnavailableControls {policy:action_policy_snapshot.clone(),actions:visible_actions.iter().map(|action|(action.cmd.clone(),action.label.clone())).collect(),theme:theme.clone()}
                            }
                                if visible_actions.is_empty() {
                                    div {
                                        style: "padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background}; color:{theme.text_muted}; font-size:13px;",
                                        "{translate_text(\"No actions are available for this user.\")}"
                                    }
                                }
                            }
                            for row in rows.iter() {
                                match row {
                                    ActionLayoutRow::Heading(label) => rsx! {
                                        if *label==GSE_SEQUENCE_GROUP {
                                            h4 {class:"gs-section-label",style:"margin:0;","{label}"}
                                        }
                                        if *label==GSE_SEQUENCE_GROUP && gse_status_section==Some(*section) {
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
                                            super::gse_panel::InfoNote {summary:"Before the valve test",paragraphs:vec!["Set the empty-tank PT acceptance limit in Settings → Ground Station → GSE limits and plumbing before starting the valve test.".into()]}
                                            label {for confirm_key in [format!("self-test-confirm-{}-{}", self_test_confirmation.read().serial(), self_test_confirmation.read().busy())] {input {key:"{confirm_key}",r#type:"checkbox",checked:self_test_confirmation.read().confirmed(),disabled:auth::current_status().station_role.as_deref()==Some("rrls")||self_test_confirmation.read().busy()||self_test_confirmation.read().exhausted()||abort_only_mode||!auth::can_send_command("ValveSelfTest"),onchange:{let self_test_alive=self_test_alive.clone();move |event| {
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
                                            p {role:"status","{self_test_confirmation.read().notice.text()}"}
                                            super::gse_panel::QualificationStatus {status:operational_status,disabled:abort_only_mode}
                                            super::gse_panel::HitlNitrogenOverride {status:operational_status,disabled:abort_only_mode}
                                            details {summary {"Sequence diagnostics"} p {role:"status",style:"font-size:12px;user-select:text;", "{gse_request_gate}"}}
                                        }
                                    },
                                    ActionLayoutRow::ColdFlow => rsx! {
                                        super::cold_flow::AutoColdFlow {status:shared_sequence_status,disabled:abort_only_mode,theme:theme.clone()}
                                    },
                                    ActionLayoutRow::Spacer => rsx! {
                                        div {
                                            style: "height:var(--gs-space-1);"
                                        }
                                    },
                                    ActionLayoutRow::Items(items) => rsx! {
                                        div {
                                            style: "
                                                display:grid;
                                                grid-template-columns: repeat(auto-fit, minmax(min(220px, 100%), 1fr));
                                                gap:var(--gs-space-3);
                                                align-items:stretch;
                                                width:100%;
                                                max-width:none;
                                                box-sizing:border-box;
                                            ",
                                            for item in items.iter() {
                                                match item {
                                                    ActionRowItem::Spacer => rsx! {
                                                        div {
                                                            style: "min-width:32px;"
                                                        }
                                                    },
                                                    ActionRowItem::Action(action) if action.cmd == super::station_recover::COMMAND => rsx! {
                                                        super::station_recover::RecoverStationControl { view: station_recovery.clone().unwrap_or_default() }
                                                    },
                                                    // Enter / LIVE PYRO: ticketed and confirmed, never the plain command path.
                                                    ActionRowItem::Action(action) if super::igt::ticket_only(&action.cmd) => rsx! {
                                                        super::igt_view::IgtTicketControl { cmd: action.cmd.clone(), inhibited: abort_only_mode }
                                                    },
                                                    ActionRowItem::Action(action) if action.cmd == super::radio_reject_test::COMMAND => rsx! {
                                                        super::radio_reject_test::RadioTestControl {}
                                                    },
                                                    ActionRowItem::Action(action) => {
                                                        let control = action_policy_snapshot
                                                            .controls
                                                            .iter()
                                                            .find(|c| c.cmd == action.cmd)
                                                            .cloned();
                                                        let is_supply = matches!(action.cmd.as_str(), "Nitrogen" | "Nitrous");
                                                        let dispatch_cmd = supply_dispatch_command(&action.cmd, control.as_ref().and_then(|c| c.actuated)).to_owned();
                                                        let dispatch_control = action_policy_snapshot.controls.iter().find(|c| c.cmd == dispatch_cmd);
                                                        let sd_blocked = sd_retry_block(&action.cmd);
                                                        let enabled = action_enabled(&action.cmd, &dispatch_cmd, &action_policy_snapshot, self_test_confirmation.read().confirmed(), abort_only_mode)
                                                            && sd_blocked.is_none();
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
                                                        let reason_text = disabled_reason.unwrap_or("");

                                                        let sequence = SEQUENCE_INDICATOR_COMMANDS.iter().position(|command| *command==action.cmd)
                                                            .and_then(|index| displayed_sequence.read()[index]);
                                                        let blink = action_blink(&action.cmd, control.as_ref(), sequence);
                                                        let actuated = sequence.map(|state| state.illuminated()).or_else(|| merged_actuated(
                                                            action.cmd.as_str(),
                                                            control.as_ref().and_then(|c| c.actuated),
                                                        )).or_else(|| cosmetic_confirmed(
                                                            action.cmd.as_str(),
                                                            control.as_ref().and_then(|c| c.requested),
                                                            control.as_ref().and_then(|c| c.actuated),
                                                        ));
                                                        // A timed operation the backend reports (the QD retraction):
                                                        // pulse and count down while it runs, then its outcome.
                                                        let progress = super::control_progress::view(control.as_ref().and_then(|c| c.progress.as_ref()));
                                                        let actuated = progress.as_ref().and_then(|p| p.illuminated).or(actuated);
                                                        let unconfirmed = (physical_output_action(&action.cmd) || cosmetic_output_action(&action.cmd)) && actuated.is_none() && progress.is_none();
                                                        let requested = cosmetic_requested(&action.cmd, control.as_ref().and_then(|c| c.requested), control.as_ref().and_then(|c| c.actuated));
                                                        let requested_label = match requested { Some(true) => "Requested: On", Some(false) => "Requested: Off", None => "Requested: unknown" };
                                                        let network_note = control.as_ref().filter(|_| cosmetic_output_action(&action.cmd)).and_then(|c| c.network_note.as_deref());
                                                        let (network_label, unconfirmed_badge) = cosmetic_network_labels(actuated.is_some(), network_note);
                                                        let sequence_label = sequence.map(|state| state.label()).unwrap_or("");
                                                        let sequence_label = progress.as_ref().map(|p| p.badge).filter(|_| sequence_label.is_empty()).unwrap_or(sequence_label);
                                                        let badge_visibility = if !sequence_label.is_empty() || !enabled || unconfirmed { "visible" } else { "hidden" };
                                                        let badge_label = if !sequence_label.is_empty() { sequence_label } else if unconfirmed { unconfirmed_badge } else { "Disabled" };
                                                        let progress_animation = progress.as_ref().map(|p| p.animation).unwrap_or("");
                                                        let progress_state = progress.as_ref().map(|p| p.state).unwrap_or("");
                                                        let progress_detail = progress.as_ref().map(|p| p.detail.clone()).unwrap_or_default();
                                                        let progress_busy = progress.as_ref().is_some_and(|p| p.busy);
                                                        let command_source = format!("action:{}", action.cmd);
                                                        rsx! {
                                                            button {
                                                                class: "gs26-action-control",
                                                                style: "{btn_style(&action.border, &action.bg, &action.fg, enabled, blink, actuated, action.group == \"GSE sequence actions\" && !physical_output_action(&action.cmd))} {progress_animation}",
                                                                disabled: !enabled,
                                                                aria_busy: sequence == Some(super::sequence_indicator::Progress::Running) || progress_busy,
                                                                "data-progress": progress_state,
                                                                "data-sequence-state": sequence_label,
                                                                "data-dispatch-command": "{dispatch_cmd}",
                                                                onpointerdown: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    move |event| {
                                                                        if enabled {
                                                                            if is_supply && event.is_primary() && (event.pointer_type()=="touch" || event.trigger_button()==Some(dioxus::html::input_data::MouseButton::Primary)) {
                                                                                arm_supply_gesture(&mut supply_gesture, &base, &cmd, SupplyGestureOrigin::Pointer { id:event.pointer_id(), touch_companion_pending:event.pointer_type()=="touch" });
                                                                            }
                                                                            super::command_pointer_down_event(&source, &cmd, &event, false);
                                                                        }
                                                                    }
                                                                },
                                                                onpointerup: { let base = action.cmd.clone(); let source=command_source.clone(); move |event| { super::command_pointer_up_event(&source,&event); if is_supply && event.is_primary() { finish_supply_pointer(&mut supply_gesture, &base, event.pointer_id(), false); } } },
                                                                onpointercancel: { let base = action.cmd.clone(); let source=command_source.clone(); move |event| { super::command_pointer_cancel_event(&source,&event); if is_supply && event.is_primary() { finish_supply_pointer(&mut supply_gesture, &base, event.pointer_id(), true); } } },
                                                                onmousedown: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let source = command_source.clone();
                                                                    move |event| { if enabled { super::command_mouse_down_event(&source, &cmd, &event, false); } }
                                                                },
                                                                onmouseup: {let source=command_source.clone();move |event|{super::command_mouse_up_event(&source,&event);}},
                                                                ontouchstart: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    move |event| {
                                                                        if enabled {
                                                                            let single = event.touches().len()==1;
                                                                            if is_supply && single { arm_supply_gesture(&mut supply_gesture, &base, &cmd, SupplyGestureOrigin::Touch); }
                                                                            super::command_touch_start_event(&source, &cmd, &event, false);
                                                                        }
                                                                    }
                                                                },
                                                                ontouchend: {let source=command_source.clone();move |event|{super::command_touch_end_event(&source,&event);}},
                                                                ontouchcancel: { let base = action.cmd.clone(); let source=command_source.clone(); move |event| { super::command_touch_cancel_event(&source,&event); if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); } } },
                                                                onmouseleave: { let base = action.cmd.clone(); move |_| { if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); } } },
                                                                onblur: { let base = action.cmd.clone(); move |_| { if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); } } },
                                                                onkeydown: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    move |event| {
                                                                        let key = event.key();
                                                                        if matches!(key, Key::Escape | Key::Tab) {
                                                                            if is_supply { cancel_supply_gesture(&mut supply_gesture, &base); }
                                                                        } else if !event.is_auto_repeating() && (key==Key::Enter || key.to_string()==" ") && enabled {
                                                                            if is_supply { arm_supply_gesture(&mut supply_gesture, &base, &cmd, SupplyGestureOrigin::Keyboard); }
                                                                            super::command_key_down_event(&source, &cmd, &event, false);
                                                                        }
                                                                    }
                                                                },
                                                                onkeyup: {let source=command_source.clone();move |event|{super::command_key_up_event(&source,&event);}},
                                                                onclick: {
                                                                    let cmd = dispatch_cmd.clone();
                                                                    let base = action.cmd.clone();
                                                                    let source = command_source.clone();
                                                                    move |event| {
                                                                        let chosen = if is_supply {
                                                                            let original = supply_gesture.write().take();
                                                                            let Some(gesture) = original else { super::clear_command_feedback_latches(); return; };
                                                                            let chosen = match &gesture { SupplyGesture::Armed {command,..}=>command.clone(), SupplyGesture::Cancelled=>{super::clear_command_feedback_latches();return;} };
                                                                            // Companions cannot choose another command. Changed
                                                                            // feedback cancels this supply press; neither the old
                                                                            // Close nor a newly inferred Open is dispatched.
                                                                            if chosen != cmd || !gesture.current(&base, &chosen, super::monotonic_now_ms()) { super::clear_command_feedback_latches(); return; }
                                                                            chosen
                                                                        } else { cmd.clone() };
                                                                        if enabled { super::command_click(&source, &chosen, &event, false); }
                                                                    }
                                                                },
                                                                span { class:"gs26-action-copy",style: "min-width:0; flex:1 1 auto;",
                                                                    span {title:"{action.label}",style:if cosmetic_output_action(&action.cmd) {"display:block;white-space:nowrap;line-height:1.25;"} else {"display:block;overflow-wrap:break-word;white-space:normal;line-height:1.25;"}, "{action.label}"}
                                                                    if cosmetic_output_action(&action.cmd) {
                                                                        span {title:"{requested_label}; {network_label}",style:"display:block;font-size:11px;font-weight:400;line-height:1.3;white-space:normal;overflow-wrap:anywhere;", "{requested_label}; {network_label}"}
                                                                    }
                                                                    if !progress_detail.is_empty() {
                                                                        span {role:"status",title:"{progress_detail}",style:"display:block;margin-top:2px;font-size:11px;line-height:1.3;font-weight:700;white-space:normal;overflow-wrap:anywhere;", "{progress_detail}"}
                                                                    }
                                                                    if action.cmd == super::igt::SD_RETRY {
                                                                        super::igt_view::SdState {view:super::igt::sd_view(super::igt::IGT_STATUS.read().as_ref())}
                                                                    }
                                                                    if action.group == "GSE sequence actions" && latch_reason.is_none() {
                                                                        span {title:disabled_reason.unwrap_or(""),style:"display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;min-height:1.3em;overflow:hidden;margin-top:2px;font-size:11px;line-height:1.3;font-weight:400;white-space:normal;overflow-wrap:anywhere;", "{reason_text}"}
                                                                    } else if disabled_reason.is_some() {
                                                                        span {title:disabled_reason.unwrap_or(""),style:"display:block;margin-top:2px;font-size:11px;line-height:1.3;font-weight:400;white-space:normal;overflow-wrap:anywhere;", "{reason_text}"}
                                                                    }
                                                                }
                                                                    span {
                                                                        class:"gs26-action-badge",
                                                                        "aria-hidden": enabled && !unconfirmed && sequence_label.is_empty(),
                                                                        style: "visibility:{badge_visibility};flex:0 0 auto; padding:0.14rem 0.42rem; border-radius:999px; border:1px solid rgba(255,255,255,0.16); background:rgba(0,0,0,0.18); color:rgba(255,255,255,0.82); font-size:0.68rem; font-weight:800; line-height:1; text-transform:uppercase; letter-spacing:0.04em;",
                                                                        "{translate_text(badge_label)}"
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
                    }
                }
            }
            if operational_status.read()["unavailable"].as_bool()==Some(true) {
                p {role:"alert","Sequence and panel status unavailable"}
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

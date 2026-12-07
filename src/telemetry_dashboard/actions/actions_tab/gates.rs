//! Sequence indicators and per-action enable, blink and section state.
use super::*;

/// How long the last good GSE status stays on screen while reads fail (matches
/// the self-test confirmation's freshness window).
pub(super) const STATUS_FRESH_MS: u64 = 10_000;

pub(super) const SEQUENCE_INDICATOR_COMMANDS: [&str; 6] = [
    "ValveSelfTest",
    "NitrogenTest",
    "StartFill",
    "PauseFill",
    "CancelFill",
    "Turbocharge",
];

pub(in crate::telemetry_dashboard) type SequenceIndicators =
    [Option<super::super::sequence_indicator::Progress>; 6];

/// The sequence indicators the Actions tab shows for the shared GSE status
/// observation: none from another connection, "Status unavailable" once a
/// failing read has outlived the freshness window. The watch companion
/// sends the same ones ([`sequence_for`]).
pub(in crate::telemetry_dashboard) fn observed_indicators(
    observation: &crate::telemetry_dashboard::sequence_progress_host::StatusObservation,
    current_epoch: u64,
    now: f64,
) -> SequenceIndicators {
    if observation.source_epoch != current_epoch {
        return sequence_indicators(&serde_json::Value::Null, u64::MAX, false);
    }
    let age = crate::telemetry_dashboard::board_recovery_guard::status_age_ms(
        observation.requested_at_ms,
        now,
    );
    let unavailable = serde_json::json!({"unavailable": true});
    let status = if observation.error.is_some() && age > STATUS_FRESH_MS {
        &unavailable
    } else {
        &observation.value
    };
    let rrls = crate::auth::current_status().station_role.as_deref() == Some("rrls");
    sequence_indicators(status, age, rrls)
}

/// One command's indicator in `indicators`.
pub(in crate::telemetry_dashboard) fn sequence_for(
    indicators: &SequenceIndicators,
    cmd: &str,
) -> Option<super::super::sequence_indicator::Progress> {
    SEQUENCE_INDICATOR_COMMANDS
        .iter()
        .position(|command| *command == cmd)
        .and_then(|index| indicators[index])
}

pub(super) fn sequence_indicators(
    status: &serde_json::Value,
    age_ms: u64,
    rrls: bool,
) -> SequenceIndicators {
    core::array::from_fn(|index| {
        super::super::sequence_indicator::progress(
            SEQUENCE_INDICATOR_COMMANDS[index],
            status,
            age_ms,
            rrls,
        )
    })
}

#[cfg(test)]
mod actions_refresh_tests {
    use super::*;
    #[test]
    fn unchanged_clock_ticks_do_not_change_render_projection_but_expiry_does() {
        let status = serde_json::json!({"phase":"filling","primary_observation":{"fresh":true,"age_ms":400}});
        let initial = sequence_indicators(&status, 0, false);
        let window = super::super::super::FILL_DATA_STALE_MS;
        for age in (0..=window).step_by(250) {
            assert_eq!(sequence_indicators(&status, age, false), initial);
        }
        assert_ne!(sequence_indicators(&status, window + 1, false), initial);
        let remote = sequence_indicators(&status, 1600, true);
        assert_eq!(remote, initial);
        assert_ne!(sequence_indicators(&status, 1601, true), remote);
        assert_ne!(
            sequence_indicators(&serde_json::Value::Null, 0, false),
            initial
        );
        let paused = serde_json::json!({"phase":"paused"});
        assert_ne!(sequence_indicators(&paused, 0, false), initial);
    }
}

pub(super) fn backend_disabled_reason(control: &super::super::ActionControl) -> Option<&str> {
    (!control.enabled)
        .then_some(control.disabled_reason.as_deref())
        .flatten()
        .filter(|reason| !reason.trim().is_empty())
}

#[component]
pub(super) fn UnavailableControls(
    policy: ActionPolicyMsg,
    actions: Vec<(String, String)>,
    theme: ThemeConfig,
) -> Element {
    let mut open = use_signal(|| false);
    let rows: Vec<_> = actions
        .iter()
        .filter_map(|(command, label)| {
            let base = policy
                .controls
                .iter()
                .find(|control| control.cmd == *command)?;
            let dispatch = supply_dispatch_command(command, base.actuated);
            let control = policy
                .controls
                .iter()
                .find(|control| control.cmd == dispatch)?;
            backend_disabled_reason(control).map(|reason| (label.as_str(), reason))
        })
        .collect();
    if rows.is_empty() && !open() {
        return rsx! {};
    }
    rsx! {
        if !rows.is_empty() {button{r#type:"button",class:"gs26-action-control gs26-action-card","aria-label":"Why are controls unavailable?",onclick:move |_|open.set(true),span{class:"gs26-action-name","Why are controls unavailable?"}span{class:"gs26-action-badge","aria-hidden":"true","{rows.len()}"}}}
        if open(){
            div{style:"position:fixed;inset:0;z-index:199999;background:#000a;padding:max(16px,env(safe-area-inset-top)) max(16px,env(safe-area-inset-right)) max(16px,env(safe-area-inset-bottom)) max(16px,env(safe-area-inset-left));display:flex;align-items:center;justify-content:center;box-sizing:border-box;",onkeydown:move|event|{event.stop_propagation();match event.key(){Key::Escape=>{event.prevent_default();open.set(false);},Key::Tab=>{event.prevent_default();super::super::board_recovery_panel::cycle_modal_focus("gs26-unavailable-controls",event.modifiers().contains(Modifiers::SHIFT));},_=>{}}},
                section{id:"gs26-unavailable-controls",role:"dialog","aria-modal":"true","aria-label":"Unavailable controls",style:"width:min(100%,760px);max-height:88dvh;min-width:0;padding:18px;border-radius:14px;border:1px solid {theme.border};background:{theme.panel_background};color:{theme.text_primary};display:flex;flex-direction:column;gap:12px;box-sizing:border-box;",
                    header{style:"display:flex;justify-content:space-between;align-items:center;gap:12px;",h3{style:"margin:0;","Unavailable controls"}button{r#type:"button",onmounted:move|event|async move{let _=event.data().set_focus(true).await;},onclick:move |_|open.set(false),"Close"}}
                    p{style:"margin:0;font-size:0.9rem;line-height:1.4;","Current reasons reported by GroundStation. Other available controls remain usable."}
                    div{class:"gs26-modal-scroll-body",style:"overflow-y:auto;min-height:0;display:grid;gap:10px;overflow-wrap:anywhere;",
                        if rows.is_empty() {p{role:"status","All displayed controls are now available."}}
                        for (label,reason) in rows {article{style:"padding:12px;border:1px solid {theme.border_soft};border-radius:8px;min-width:0;",strong{"{label}"}p{style:"margin:6px 0 0;line-height:1.45;","{reason}"}}}
                    }
                }
            }
        }
    }
}

/// Dashboard controls for returning to Nominal after an abort: clear the
/// station's own abort and acknowledge abort alerts, or reset every system.
/// Board aborts persist on the boards until Reset all systems or Review recovery.
#[component]
pub(in crate::telemetry_dashboard) fn AbortClearBar(
    theme: ThemeConfig,
    station_aborted: bool,
    on_ack: EventHandler<()>,
) -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let permitted = auth::can_send_command("ValveSelfTest");
    rsx! {
        section{role:"region","aria-label":"Abort controls",style:"display:flex;flex-wrap:wrap;gap:var(--gs-space-2);align-items:center;padding:var(--gs-space-3);margin:0 0 var(--gs-space-3);border:1px solid {theme.border_soft};border-radius:var(--gs-radius);background:{theme.panel_background};",
            button{r#type:"button",class:"gs-btn",disabled:*busy.read()||!permitted,
                onclick:move |_|{
                    if *busy.peek(){return;}
                    on_ack.call(());
                    if !station_aborted {message.set("Abort alerts acknowledged. Board aborts clear with Reset all systems.".into());return;}
                    let owner=match super::super::recording_download::ExportOwner::capture_ordinary_selected(||true){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}};
                    let request=super::super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/gse/abort/clear",&serde_json::json!({}),Ok(owner.clone()));
                    busy.set(true);
                    spawn(async move{
                        let result=request.await;
                        if !owner.is_current(){return;}
                        message.set(match result{Ok(_)=>"Station abort cleared and alerts acknowledged. Board aborts clear with Reset all systems.".into(),Err(error)=>error});
                        busy.set(false);
                    });
                },
                "Clear aborts"
            }
            super::super::board_recovery_panel::ResetAllBoards{label:Some("Reset all systems…".to_string())}
            if !permitted {span{style:"font-size:var(--gs-text-xs);color:var(--gs-text-muted);","Requires command permission."}}
            if !message.read().is_empty(){p{role:"status",class:"gs-notice",style:"flex-basis:100%;","{message}"}}
        }
    }
}

/// The isolation checkbox's request, captured synchronously in its change
/// handler: an ordinary owner (station policy lease) bound to this checkbox
/// ticket, and the POST it sends. `post_captured` refuses an owner without
/// the ordinary policy lease before any I/O, so a non-ordinary owner here
/// means the confirmation never reaches the station.
pub(in crate::telemetry_dashboard) fn isolation_confirmation_request(
    desired: bool,
    selected: impl Fn() -> bool + 'static,
) -> Result<
    (
        std::rc::Rc<super::super::recording_download::ExportOwner>,
        impl std::future::Future<Output = Result<serde_json::Value, String>> + 'static,
    ),
    String,
> {
    let owner = super::super::recording_download::ExportOwner::capture_ordinary_selected(selected)?;
    let request = super::super::station_settings_request::post_captured::<_, serde_json::Value>(
        ISOLATION_CONFIRMATION_PATH,
        &serde_json::json!({"confirmed": desired}),
        Ok(owner.clone()),
    );
    Ok((owner, request))
}

pub(in crate::telemetry_dashboard::actions) const ISOLATION_CONFIRMATION_PATH: &str =
    "/api/gse/self-test-confirmation";

pub(super) const GSE_SEQUENCE_GROUP: &str = "GSE sequence actions";

/// The one section that shows the GSE sequence status (abort recovery,
/// self-test unlock, operation checks, diagnostics): the first, in page order,
/// with a GSE sequence control. A layout may place those controls in more
/// than one section (an older layout without sections beside the added
/// sequence buttons); the status and its dialogs must still appear once.
pub(super) fn gse_status_section<T>(
    views: &[(ActionSection, bool, T, Vec<ActionLayoutRow>)],
) -> Option<ActionSection> {
    views.iter().find(|(_, _, _, rows)| rows.iter().any(|row| matches!(row, ActionLayoutRow::Heading(label) if *label == GSE_SEQUENCE_GROUP))).map(|view| view.0)
}

/// Whether an action button can be pressed: unchanged gating, shared by the
/// button and its section header count.
/// Retry SD while one is still pending on the FC.
pub(super) fn sd_retry_block(cmd: &str) -> Option<&'static str> {
    if cmd != super::super::igt::SD_RETRY {
        return None;
    }
    super::super::igt::sd_retry_blocked(super::super::igt::IGT_STATUS.read().as_ref())
}

pub(super) fn action_enabled(
    action_cmd: &str,
    dispatch_cmd: &str,
    policy: &ActionPolicyMsg,
    self_test_confirmed: bool,
    abort_only_mode: bool,
) -> bool {
    action_policy_control_enabled(policy, dispatch_cmd)
        && auth::can_send_command(dispatch_cmd)
        && (action_cmd != "ValveSelfTest" || self_test_confirmed)
        && (!abort_only_mode || action_cmd == "Abort")
}

pub(super) fn action_blink(
    cmd: &str,
    control: Option<&super::super::ActionControl>,
    sequence: Option<super::super::sequence_indicator::Progress>,
) -> BlinkMode {
    if cosmetic_output_action(cmd)
        || sequence == Some(super::super::sequence_indicator::Progress::Unknown)
    {
        BlinkMode::None
    } else {
        control.map(|c| c.blink).unwrap_or(BlinkMode::None)
    }
}

/// What one control contributes to its section header. `pending` covers a
/// press awaiting confirmation, a sent press, a request queued at the primary
/// or a held supply gesture; `rejected`, a request the primary refused.
pub(super) fn control_activity(
    enabled: bool,
    blink: BlinkMode,
    sequence: Option<super::super::sequence_indicator::Progress>,
    progress: Option<&super::super::control_progress::ProgressView>,
    pending: bool,
    rejected: bool,
) -> ControlActivity {
    use super::super::sequence_indicator::Progress;
    ControlActivity {
        enabled,
        busy: pending
            || progress.is_some_and(|p| p.busy)
            || matches!(sequence, Some(Progress::Running | Progress::Paused)),
        prompt: enabled && blink != BlinkMode::None,
        attention: rejected
            || progress.is_some_and(|p| matches!(p.state, "failed" | "unconfirmed")),
    }
}

/// Alerts shown inside a section that its header must still signal when
/// collapsed (overpressure, tank sensor fault, a GSE abort).
pub(super) fn section_alert(section: ActionSection, status: &serde_json::Value) -> bool {
    let overpressure = status["overpressure_latched"].as_bool().unwrap_or(false);
    match section {
        ActionSection::FillSystem => overpressure,
        ActionSection::Sequences => {
            overpressure
                || super::super::gse_panel::tank_sensor_fault(&status["overpressure"]).is_some()
                || status["request_gate"]["flight_state"].as_str() == Some("Aborted")
                || status["automatic_abort_claimed"].as_bool().unwrap_or(false)
        }
        _ => false,
    }
}

pub(super) fn proxy_request_state(cmd: &str, dispatch_cmd: &str) -> (bool, bool) {
    let proxy = super::super::COMMAND_PROXY_STATUS.read();
    let Some(status) = proxy.as_ref() else {
        return (false, false);
    };
    let ours = |operation: &str| operation == cmd || operation == dispatch_cmd;
    let pending = status
        .pending
        .as_ref()
        .is_some_and(|request| ours(&request.operation));
    let rejected = status.pending.is_none()
        && status.last.as_ref().is_some_and(|request| {
            ours(&request.operation)
                && matches!(request.phase.as_str(), "rejected_by_primary" | "denied")
        });
    (pending, rejected)
}

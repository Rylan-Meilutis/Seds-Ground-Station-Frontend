//! Per-board state, actions and details.
use super::*;

#[component]
pub(in crate::telemetry_dashboard) fn RecoveryBoardState(board_id: String) -> Element {
    use super::super::network_health::board_display::{Health, health_line};
    let ui = use_context::<RecoveryUi>();
    let _ = *super::super::HEADER_CLOCK_TICK.read();
    let current = ui.snapshot.read().clone().filter(|snapshot| {
        snapshot
            .read_context
            .as_ref()
            .is_some_and(|context| context.check_current().is_ok())
    });
    let display = ui.display.read().display(
        current
            .as_ref()
            .map(|snapshot| (&*snapshot.status, snapshot.received)),
        &ConnectionBinding::current(),
        &board_id,
        super::super::monotonic_now_ms(),
    );
    let local_gs =
        board_id == "GS" && crate::auth::current_status().station_role.as_deref() != Some("rrls");
    let abort_pushed = super::super::BOARD_ABORT_SIGNAL
        .read()
        .board_aborted(&board_id);
    let (health, value) = if local_gs {
        let label = current
            .as_ref()
            .filter(|snapshot| snapshot.binding == ConnectionBinding::current())
            .map_or_else(
                || "Unknown".to_string(),
                |snapshot| snapshot.status.global_state_label(),
            );
        match label.as_str() {
            "Unknown" => (Health::Stale, label),
            "Aborted" => (Health::Unhealthy, label),
            _ => (Health::Healthy, label),
        }
    } else {
        let raw = current
            .as_ref()
            .and_then(|snapshot| snapshot.status.board(&board_id));
        let queries_paused = matches!(board_id.as_str(), "RF" | "FC" | "PB")
            && current
                .as_ref()
                .is_some_and(|snapshot| snapshot.status.av_bay_status_queries_paused.is_some());
        state_health(
            &display.state,
            display.fresh && !display.retained,
            display.abort_latched,
            raw.is_some_and(|board| board.recovery_required),
            abort_pushed,
            queries_paused,
        )
    };
    health_line("state", "State", health, &value)
}

#[component]
pub(in crate::telemetry_dashboard) fn RecoveryBoardActions(
    board_id: String,
    ws_connected: bool,
) -> Element {
    let ui = use_context::<RecoveryUi>();
    let RecoveryUi {
        snapshot,
        mut busy,
        pending,
        mut message,
        ..
    } = ui;
    // Only boards the station lists (any board while it lists none).
    if snapshot
        .peek()
        .as_ref()
        .is_some_and(|current| !current.status.board_ids().contains(&board_id.as_str()))
    {
        return rsx! {};
    }
    let unavailable = || {
        rsx! {div{class:"gs26-recovery-actions",style:"display:flex;flex-wrap:wrap;gap:8px;margin-top:10px;",button{disabled:true,"Query board"}button{disabled:true,{targeted_recovery_label(&board_id).map_or("Recovery unavailable",|(label,_)|label)}}
        DisabledReason{reason:Some("Recovery status from the station is unavailable.".to_string())}}}
    };
    let Some(current) = snapshot.read().clone().filter(|snapshot| {
        snapshot
            .read_context
            .as_ref()
            .is_some_and(|context| context.check_current().is_ok())
    }) else {
        return unavailable();
    };
    let Some(board) = current.status.board(&board_id).cloned() else {
        return unavailable();
    };
    let status = &current.status;
    let connected = connected(ui, ws_connected);
    let permitted = crate::auth::can_view_actions();
    let controls_busy = *busy.read() || pending.read().is_some();
    let query_allowed = status.permissions.query && board.query_allowed();
    let recover_reason = status.prepare_board_reason(&board, "recover_abort", current.elapsed());
    let resync_reason = status.prepare_board_reason(&board, "resync", current.elapsed());
    let fc_reset = status.fc_reset_advertised(&board);
    let abort_recovery = status.abort_recovery_shown(&board);
    let fc_reset_reason = status.fc_reset_reason(&board);
    // What the operator reads under each disabled button, most basic cause first.
    let ui_reason = |needs_permission: bool| {
        first_reason(&[
            (!connected, "Station connection is down."),
            (
                needs_permission && !permitted,
                "Not permitted by your account.",
            ),
            (controls_busy, "Waiting for the current recovery step."),
        ])
    };
    let query_reason = ui_reason(false).or_else(|| status.query_reason(&board));
    let recover_shown_reason = ui_reason(true).or_else(|| recover_reason.clone());
    let fc_reset_shown_reason = ui_reason(true).or_else(|| fc_reset_reason.clone());
    rsx! {div{class:"gs26-recovery-actions",style:"display:flex;flex-wrap:wrap;gap:8px;margin-top:10px;",
                                    if board.recovery_notice().is_some() {
                                        span { role:"status",class:"gs26-recovery-required",style:"display:inline-flex;align-items:center;min-height:28px;padding:3px 9px;border:1px solid #b77b18;border-radius:999px;background:#3b2c11;color:#ffdc8a;font-size:0.85rem;font-weight:700;line-height:1.3;", "Recovery required" }
                                    }
                                    button{disabled:query_reason.is_some()||!query_allowed,title:"Request fresh status through the advertised dedicated recovery endpoint",
                                        onclick:{let board_id=board_id.clone();let binding=current.binding.clone();let policy_owner=current.policy_owner.clone();move |_|{
                                            if *busy.peek()||pending.peek().is_some()||binding!=ConnectionBinding::current(){return;}
                                            let owner=match policy_owner.clone(){Ok(owner)if owner.check_ordinary().is_ok()=>owner,_=>{message.set("Original policy view retired. Refresh status before querying.".into());return;}};
                                            busy.set(true);let board_id=board_id.clone();let binding=binding.clone();
                                            spawn(async move{
                                                #[derive(Serialize)]struct Query{board:String}
                                                let result=super::super::station_settings_request::post_captured::<_,Accepted>("/api/board-recovery/query",&Query{board:board_id},Ok(owner.clone())).await;
                                                if !owner.is_current(){return;}
                                                if binding==ConnectionBinding::current(){match result{Ok(value)=>message.set(format!("{} {}",if value.accepted{"Query accepted; awaiting board readback."}else{"Query not accepted."},value.message)),Err(error)=>message.set(error)}}
                                                busy.set(false);
                                            });
                                        }},
                                        "Query board"
                                    }
                                    if fc_reset {
                                    // The FC reset from any state replaces FC abort recovery:
                                    // one button, one station confirmation.
                                    button{class:"gs-btn gs-btn--danger","data-recovery-action":FC_RESET_ACTION,disabled:fc_reset_shown_reason.is_some(),
                                        onclick:{let current=current.clone();let id=board_id.clone();move |_|begin_prepare(FC_RESET_ACTION.into(),Some(id.clone()),None,current.clone(),busy,pending,message)},
                                        "Reset FC to Startup…"}
                                    }
                                    if abort_recovery {
                                    button{disabled:recover_shown_reason.is_some(),
                                        onclick:{let current=current.clone();let id=board_id.clone();move |_|begin_prepare("recover_abort".into(),Some(id.clone()),None,current.clone(),busy,pending,message)},{if board.recovery_notice().is_some() {"Review recovery…"} else {super::super::board_recovery_model::targeted_recovery_label(&board_id).map_or("Recovery unavailable", |(label, _)| label)}}}
                                    }
                                    DisabledReason{subject:"Query".to_string(),reason:query_reason.clone(),control:"query".to_string()}
                                    if fc_reset {
                                        DisabledReason{subject:"Reset".to_string(),reason:fc_reset_shown_reason.clone(),control:FC_RESET_ACTION.to_string()}
                                    }
                                    if abort_recovery {
                                        DisabledReason{subject:"Recovery".to_string(),reason:recover_shown_reason.clone(),control:"recover_abort".to_string()}
                                    }
                                    // Only shown when the station advertises Resync for this board;
                                    // abort recovery is "Review recovery…" or Reset all boards.
                                    if board.capabilities.resync == Some(true) {
                                    button{disabled:!connected||controls_busy||!permitted||resync_reason.is_some(),
                                        onclick:{let current=current.clone();let id=board_id.clone();move |_|begin_prepare("resync".into(),Some(id.clone()),None,current.clone(),busy,pending,message)},
                                        {status.resync_target_label.as_deref().map_or("Resync…".to_string(),|label|format!("Resync to {label}…"))}}
                                    if let Some(reason)=ui_reason(true).or(resync_reason.clone()) {
                                        span{class:"gs26-resync-unavailable gs-disabled-reason","data-control":"resync","Resync unavailable: {reason}"}
                                    }
                                    }
    }}
}

#[component]
pub(in crate::telemetry_dashboard) fn RecoveryBoardDetails(
    board_id: String,
    ws_connected: bool,
    theme: ThemeConfig,
) -> Element {
    let ui = use_context::<RecoveryUi>();
    let _ = *super::super::HEADER_CLOCK_TICK.read();
    let current = ui.snapshot.read().clone().filter(|snapshot| {
        snapshot
            .read_context
            .as_ref()
            .is_some_and(|context| context.check_current().is_ok())
    });
    let raw = current
        .as_ref()
        .and_then(|snapshot| snapshot.status.board(&board_id));
    let display = ui.display.read().display(
        current
            .as_ref()
            .map(|snapshot| (&*snapshot.status, snapshot.received)),
        &ConnectionBinding::current(),
        &board_id,
        super::super::monotonic_now_ms(),
    );
    let recover_reason = current
        .as_ref()
        .and_then(|snapshot| {
            raw.map(|board| {
                snapshot
                    .status
                    .prepare_board_reason(board, "recover_abort", snapshot.elapsed())
            })
        })
        .unwrap_or_else(|| {
            Some("Current server proof is unavailable; controls remain disabled.".into())
        });
    // Background AV-bay queries paused: the long explanation goes in the
    // row's "About these readbacks" disclosure, not in the row text.
    let av_bay_paused = matches!(board_id.as_str(), "RF" | "FC" | "PB")
        && current
            .as_ref()
            .is_some_and(|snapshot| snapshot.status.av_bay_status_queries_paused.is_some());
    let state = if display.state.is_empty() {
        "Unknown"
    } else {
        display.state.as_str()
    };
    let freshness = if display.retained {
        "last confirmed; refresh pending"
    } else if display.fresh {
        "fresh"
    } else {
        "unconfirmed/stale"
    };
    let boot_label = if display.boot.is_empty() {
        "Unknown"
    } else {
        display.boot.as_str()
    };
    let epoch_label = if display.epoch.is_empty() {
        "Unknown"
    } else {
        display.epoch.as_str()
    };
    let bits = if display.outputs.is_empty() {
        "Unknown"
    } else {
        display.outputs.as_str()
    };
    let _ = ws_connected;
    rsx! {section{class:"gs26-board-proof",style:"padding:14px;border:1px solid {theme.border_soft};border-radius:10px;min-width:0;display:grid;gap:var(--gs-space-2);",
    h4{style:"margin:0;","Device readback and recovery"}
    if let Some(notice)=raw.and_then(|board|board.recovery_notice()) {
        p{role:"status",class:"gs-notice gs-notice--warn",strong{"Recovery required. "}"{notice}"}
    }
    if display.retained{p{class:"gs26-retained-readback gs-notice","Last confirmed readback kept while refreshing. Commands still need current server proof."}}
    dl{style:"display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:var(--gs-space-2) var(--gs-space-3);margin:0;font-size:0.9rem;",
        dt{"Actual board state"}dd{style:"margin:0;","{state} ({freshness})"}
        dt{"Abort latched"}dd{style:"margin:0;","{display_bool(display.abort_latched)}"}
        dt{"Safe output registers"}dd{style:"margin:0;","{display_bool(display.safe_outputs)}"}
        dt{"Boot identity"}dd{style:"margin:0;","{boot_label}"}
        dt{"Recovery epoch"}dd{style:"margin:0;","{epoch_label}"}
        dt{"Query nonce"}dd{style:"margin:0;",{if display.nonce.is_empty(){"Unknown"}else{display.nonce.as_str()}}}
        dt{"Readback age"}dd{style:"margin:0;",{display.age_ms.map(|age|format!("{age} ms")).unwrap_or_else(||"Unknown".into())}}
        dt{"Remaining server lease"}dd{style:"margin:0;",{display.lease_ms.map(|lease|format!("{lease} ms")).unwrap_or_else(||"Not issued".into())}}
        dt{"Output source"}dd{style:"margin:0;","{display.output_source}"}
        dt{"Output bits"}dd{style:"margin:0;","{bits}"}
    }
    if display.commissioning {p{class:"gs-notice","Storage or identity setup needs explicit confirmation; it is not a completed reset."}}
    if let Some(text)=display.message.as_ref(){p{style:"margin:0;","{text}"}}
    if let Some((_, description))=super::super::board_recovery_model::targeted_recovery_label(&board_id){p{style:"margin:0;font-size:var(--gs-text-sm);color:var(--gs-text-muted);","{description}"}}
    if let Some(reason)=recover_reason.clone(){p{class:"gs-notice","Recovery unavailable: {reason}"}}
    crate::telemetry_dashboard::RememberedDetails { section_id: "boards.recovery.readbacks_help.{board_id}", class:"gs-info", summary: rsx! {"About these readbacks"},
        if av_bay_paused {p{"Automatic status queries to the AV bay are paused while its radio link is degraded. The row shows the last board readback; the board's own status reports still arrive. Query or Recover asks the board directly."}}
        p{"Physical valve position is not verified by GPIO/servo command registers."
            if display.physical_verified {" The server claims physical verification, but these fields alone do not establish valve position."}}
    }
    if let Some(operation)=raw.and_then(|board|board.operation.as_ref()){{operation_view(operation,&current.as_ref().map_or_else(||BOARD_IDS.to_vec(),|snapshot|snapshot.status.board_ids()))}}
    }}
}

#[component]
pub(in crate::telemetry_dashboard) fn RecoveryTools(
    ws_connected: bool,
    theme: ThemeConfig,
) -> Element {
    let ui = use_context::<RecoveryUi>();
    let RecoveryUi {
        mut snapshot,
        mut pending,
        message,
        mut status_error,
        busy,
        mut serial,
        mut display,
        ..
    } = ui;
    let mut open = use_signal(|| false);
    let refresh = move |_| {
        let n = serial.peek().wrapping_add(1);
        serial.set(n);
        spawn(async move {
            match read_status_classified().await {
                Ok(fresh) if *serial.peek() == n => {
                    display.write().observe(
                        &fresh.status,
                        &fresh.binding,
                        fresh.received,
                        super::super::monotonic_now_ms(),
                    );
                    snapshot.set(Some(fresh));
                    status_error.set(String::new());
                }
                Err(error) if *serial.peek() == n => {
                    if !error.transient {
                        snapshot.set(None);
                        display.set(Default::default());
                        pending.set(None);
                    }
                    if pending.peek().as_ref().is_some_and(|pending| {
                        pending.snapshot.binding != ConnectionBinding::current()
                    }) {
                        pending.set(None);
                    }
                    status_error.set(error.message);
                }
                _ => {}
            }
        });
    };
    let mut section = use_signal(|| ToolsSection::Boards);
    let current = snapshot.read().clone().filter(|snapshot| {
        snapshot
            .read_context
            .as_ref()
            .is_some_and(|context| context.check_current().is_ok())
    });
    let connected = connected(ui, ws_connected);
    let tab = |id: ToolsSection, label: &'static str| {
        let selected = section() == id;
        rsx! {button{r#type:"button",role:"tab","aria-selected":"{selected}",class:if selected {"gs-btn gs-btn--primary"} else {"gs-btn"},onclick:move |_|section.set(id),"{label}"}}
    };
    rsx! {
        button{r#type:"button",onclick:move |_|open.set(true),"Recovery tools"}
        if open(){
            div{style:"position:fixed;inset:0;z-index:199998;background:#000a;display:flex;align-items:center;justify-content:center;padding:var(--gs-space-4);box-sizing:border-box;",onkeydown:move|event|{event.stop_propagation();match event.key(){Key::Escape=>{event.prevent_default();open.set(false);},Key::Tab=>{event.prevent_default();cycle_modal_focus("gs26-recovery-tools",event.modifiers().contains(Modifiers::SHIFT));},_=>{}}},
                div{id:"gs26-recovery-tools",role:"dialog","aria-modal":"true","aria-label":"Recovery tools",style:"background:{theme.panel_background};color:{theme.text_primary};padding:var(--gs-space-4);border-radius:var(--gs-radius-lg);width:min(100%,880px);max-height:calc(100dvh - 32px);display:flex;flex-direction:column;gap:var(--gs-space-3);overflow:hidden;box-sizing:border-box;overflow-wrap:anywhere;font:inherit;",
                    div{class:"gs-section-header",
                        h3{"Recovery tools"}
                        div{style:"display:flex;gap:var(--gs-space-2);flex-wrap:wrap;",
                            button{r#type:"button",class:"gs-btn gs-btn--ghost",onclick:refresh,"Refresh local status"}
                            button{r#type:"button",class:"gs-btn",onmounted:move|event|async move{let _=event.data().set_focus(true).await;},onclick:move |_|open.set(false),"Close tools"}
                        }
                    }
                    if let Some(current)=current.as_ref() {
                        {let status=&current.status;let operator=status.principal.username.clone().unwrap_or_else(||"Unidentified".into());rsx!{
                            p{style:"margin:0;color:var(--gs-text-muted);font-size:var(--gs-text-sm);","Operator {operator} · Station {status.global_state_label()}"}
                            if status.automatic_actions_inhibited {p{role:"status",class:"gs-notice gs-notice--warn","Automatic actions are inhibited."}}
                        }}
                    }
                    div{role:"tablist","aria-label":"Recovery sections",style:"display:flex;gap:var(--gs-space-2);flex-wrap:wrap;",
                        {tab(ToolsSection::Boards,"Boards")}
                        {tab(ToolsSection::Reset,"Reset")}
                        {tab(ToolsSection::Launch,"Launch readiness")}
                    }
                    div{class:"gs26-modal-scroll-body",role:"tabpanel",style:"flex:1;min-height:0;overflow-y:auto;overflow-anchor:none;overscroll-behavior:contain;padding:2px;display:grid;gap:var(--gs-space-3);align-content:start;",
                        if !status_error.read().is_empty(){p{role:"alert",class:"gs-notice gs-notice--danger","{status_error}"}}
                        match (section(), current.clone()) {
                            (ToolsSection::Launch, _) => rsx!{super::super::board_abort_readiness::BoardAbortReadiness{}},
                            (_, None) => rsx!{p{class:"gs-notice","Recovery status unavailable. No control action is enabled."}},
                            (ToolsSection::Boards, Some(current)) => boards_section(&current, ws_connected),
                            (ToolsSection::Reset, Some(current)) => reset_section(&current, connected, (busy, pending, message)),
                        }
                    }
                }
            }
        }
    }
}

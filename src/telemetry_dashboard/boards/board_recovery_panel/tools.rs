//! Recovery tools, reset flows and dialogs.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ToolsSection {
    Boards,
    Reset,
    Launch,
}

/// One row per reported board: state, latched abort, and its own recovery commands.
pub(super) fn boards_section(current: &Snapshot, ws_connected: bool) -> Element {
    let boards: Vec<Board> = current
        .status
        .board_ids()
        .into_iter()
        .filter_map(|id| current.status.board(id).cloned())
        .collect();
    rsx! {
        if boards.is_empty() {p{class:"gs-notice","No boards are reported yet."}}
        for (board_key, board) in crate::telemetry_dashboard::list_keys::keyed(boards, |board| board.id.to_string()) {
            {let state = if board.state_label.is_empty() {"Unknown".to_string()} else {board.state_label.clone()};
            rsx!{article{key:"{board_key}","data-recovery-board":"{board.id}",style:"display:grid;gap:var(--gs-space-1);padding:var(--gs-space-3);border:1px solid var(--gs-line);border-radius:var(--gs-radius);min-width:0;",
                div{style:"display:flex;flex-wrap:wrap;gap:var(--gs-space-2);align-items:center;",
                    strong{"{board.id}"}
                    if !board.label.is_empty() && board.label != board.id {span{style:"color:var(--gs-text-muted);font-size:var(--gs-text-sm);","{board.label}"}}
                    span{class:"gs-badge","{state}"}
                    if board.abort_latched == Some(true) {span{class:"gs-badge gs-badge--danger","Abort latched"}}
                }
                RecoveryBoardActions{board_id:board.id.clone(),ws_connected}
            }}}
        }
    }
}

/// Reset all boards: one button, one server-issued confirmation.
pub(super) fn reset_section(
    current: &Snapshot,
    connected: bool,
    ui: (Signal<bool>, Signal<Option<Pending>>, Signal<String>),
) -> Element {
    let (busy, pending, message) = ui;
    let status = current.status.clone();
    let reset_reason = status.reset_reason(current.elapsed());
    let controls_busy = *busy.read() || pending.read().is_some();
    let permitted = crate::auth::can_view_actions();
    rsx! {
        div{class:"gs26-reset-all",style:"display:grid;gap:var(--gs-space-2);justify-items:start;",
            button{class:"gs-btn gs-btn--danger",disabled:!connected||controls_busy||!permitted||reset_reason.is_some(),title:reset_reason.clone().unwrap_or_default(),
                onclick:{let current=current.clone();move |_|begin_prepare("reset_startup".into(),None,None,current.clone(),busy,pending,message)},
                "Reset all boards to Idle…"
            }
            p{style:"margin:0;","Returns every connected board to Idle, unlocks Launch and resets the T-clock."}
            if let Some(reason)=reset_reason.clone(){p{role:"status",class:"gs-notice gs-notice--warn","Unavailable: {reason}"}}
            crate::telemetry_dashboard::RememberedDetails { section_id: "boards.recovery.reset_help", class:"gs-info", summary: rsx! {"What Reset does"},
                p{"Boards go to Startup, then Idle. A board missing now keeps Launch locked when it returns, until it is reset too. Outside HITL, qualification and fill status must be redone before Launch."}
                p{"Outputs: AB supplies and igniter off, stepper asleep; VB pilot off, vent and dump open; queued automation cancelled. Calibration and network power are kept."}
            }
        }
        if let Some(recovery)=status.host_recovery.as_ref(){
            if !recovery.publication_acknowledged && (recovery.pending || recovery.verified){
                if status.unfinished_boards().is_empty(){
                    p{role:"status",class:"gs-notice","The previous recovery did not finish, but its boards now read back healthy. Recover any one board or reset all boards to finish it."}
                }else{
                    p{role:"status",class:"gs-notice gs-notice--warn","Previous recovery is incomplete for {status.unfinished_boards().join(\", \")}. Recover those boards or reset all boards."}
                }
                if !recovery.unsatisfied.is_empty(){
                    p{role:"status",style:"margin:0;","Still needs recovery: {recovery.unsatisfied.join(\", \")}."
                        if !recovery.absent.is_empty(){" Not on the network: {recovery.absent.join(\", \")}."}
                    }
                }
            }
        }
        if let Some(view)=status.station_recovery.as_ref().and_then(|station|station.view()){
            super::super::station_recover::RecoverStationControl{view}
        }
        {match status.finish_without_absent(crate::auth::is_admin()){
            FinishWithoutAbsent::None=>rsx!{},
            offer=>rsx!{FinishWithoutAbsentControl{offer,connected,controls_busy}},
        }}
        if let Some(operation)=status.operation.as_ref(){{operation_view(operation,&status.board_ids())}}
    }
}

pub(super) const FINISH_WITHOUT_ABSENT: &str = "/api/board-recovery/finish-without-absent";

#[derive(Serialize)]
pub(super) struct FinishWithoutAbsentBody<'a> {
    pub(super) boards: &'a [String],
    pub(super) confirm: bool,
}

/// The station's own refusal text from `HTTP 409: {"message":...}`, or the
/// error as given when it carries no JSON message.
pub(in crate::telemetry_dashboard) fn server_refusal(error: &str) -> String {
    let body = error.split_once(": ").map_or(error, |(_, body)| body);
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(|m| m.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| error.to_owned())
}

/// Administrator waiver of absent boards in an unfinished recovery. The
/// dialog names the boards; the request names exactly those boards, and the
/// server refuses unless they are still exactly the absent ones.
#[component]
pub(super) fn FinishWithoutAbsentControl(
    offer: FinishWithoutAbsent,
    connected: bool,
    controls_busy: bool,
) -> Element {
    let mut confirming = use_signal(|| None::<Vec<String>>);
    let mut sending = use_signal(|| false);
    let mut result = use_signal(String::new);
    let (absent, blocked) = match &offer {
        FinishWithoutAbsent::Ready { absent } => (absent.clone(), None),
        FinishWithoutAbsent::Blocked { absent, reason } => (absent.clone(), Some(reason.clone())),
        FinishWithoutAbsent::None => (Vec::new(), Some(String::new())),
    };
    let names = absent.join(", ");
    let verb = if absent.len() == 1 { "is" } else { "are" };
    let disabled = !connected || controls_busy || sending() || blocked.is_some();
    let dialog = confirming.read().clone().map(|boards| {
        let one = boards.len() == 1;
        let joined = boards.join(", ");
        (
            boards,
            joined,
            if one { "has" } else { "have" },
            if one { "it returns" } else { "they return" },
        )
    });
    rsx! {
        div{class:"gs26-finish-without-absent",style:"display:grid;gap:var(--gs-space-2);justify-items:start;",
            button{r#type:"button",class:"gs-btn gs-btn--danger",disabled,title:blocked.clone().unwrap_or_default(),
                onclick:{let absent=absent.clone();move |_|{result.set(String::new());confirming.set(Some(absent.clone()));}},
                "Finish without absent boards…"
            }
            p{style:"margin:0;","Ends the unfinished recovery without {names}, which {verb} not on the network. Administrators only."}
            if let Some(reason)=blocked.clone().filter(|reason|!reason.is_empty()){p{role:"status",class:"gs-notice gs-notice--warn","Unavailable: {reason}"}}
            if !result.read().is_empty(){p{role:"status",class:"gs-notice","{result}"}}
        }
        if let Some((boards,joined,have,returns))=dialog{
            div{style:"position:fixed;inset:0;z-index:200000;background:#000a;display:flex;align-items:center;justify-content:center;padding:20px;box-sizing:border-box;",
                onkeydown:move|event|{event.stop_propagation();match event.key(){Key::Escape if !*sending.peek()=>{event.prevent_default();confirming.set(None);},Key::Tab=>{event.prevent_default();cycle_modal_focus("gs26-finish-without-absent-confirm",event.modifiers().contains(Modifiers::SHIFT));},_=>{}}},
                div{id:"gs26-finish-without-absent-confirm",role:"alertdialog","aria-modal":"true","aria-labelledby":"finish-without-absent-title",style:"background:var(--gs26-panel-background,#142534);color:var(--gs26-app-text,#e5e7eb);font:inherit;padding:var(--gs-space-5);border-radius:var(--gs-radius-lg);width:min(100%,640px);max-height:calc(100dvh - 40px);display:flex;flex-direction:column;gap:var(--gs-space-3);overflow-y:auto;box-sizing:border-box;overflow-wrap:anywhere;",
                    h2{id:"finish-without-absent-title",style:"margin:0;font-size:var(--gs-text-lg);","Finish recovery without {joined}?"}
                    p{style:"margin:0;","{joined} {have} not been on the network for the board-seen timeout and cannot be recovered now. Every other board of the recovery reads back healthy."}
                    p{style:"margin:0;","This reopens station commands. Nothing is sent to any board. The decision is recorded in the launch journal under your name."}
                    p{style:"margin:0;font-weight:700;","Recover {joined} when {returns}. A board left out that comes back aborted still blocks Launch."}
                    div{style:"display:flex;gap:var(--gs-space-2);flex-wrap:wrap;justify-content:flex-end;",
                        button{r#type:"button",class:"gs-btn",onmounted:move|event|async move{let _=event.data().set_focus(true).await;},disabled:sending(),onclick:move |_|confirming.set(None),"Cancel"}
                        button{r#type:"button",class:"gs-btn gs-btn--danger",disabled:sending(),
                            onclick:{let boards=boards.clone();move |_|{
                                if *sending.peek(){return;}
                                if !crate::auth::is_admin(){result.set("Only an administrator can finish a recovery without absent boards.".into());confirming.set(None);return;}
                                let owner=match super::super::recording_download::ExportOwner::capture_ordinary_selected(||true){
                                    Ok(owner)=>owner,
                                    Err(_)=>{result.set("No current station or sign-in. Reconnect and try again.".into());confirming.set(None);return;}
                                };
                                let body=match serde_json::to_value(FinishWithoutAbsentBody{boards:&boards,confirm:true}){Ok(body)=>body,Err(error)=>{result.set(error.to_string());return;}};
                                let names=boards.join(", ");
                                sending.set(true);
                                spawn(async move{
                                    let outcome=super::super::station_settings_request::post_captured::<_,serde_json::Value>(FINISH_WITHOUT_ABSENT,&body,Ok(owner.clone())).await;
                                    if !owner.is_current(){return;}
                                    result.set(match outcome{
                                        Ok(_)=>format!("Recovery finished without {names}. Station commands are available again. Recover {names} when it returns to the network."),
                                        Err(error)=>format!("Not finished: {}",server_refusal(&error)),
                                    });
                                    sending.set(false);
                                    confirming.set(None);
                                });
                            }},
                            if sending() {"Finishing…"} else {"Finish without {joined}"}
                        }
                    }
                }
            }
        }
    }
}

/// Reset all boards from anywhere (Actions, abort bar): the button opens the
/// single server-issued confirmation directly, with no intermediate dialog.
/// Recovery status is polled only while this flow is running.
#[component]
pub(in crate::telemetry_dashboard) fn ResetAllBoards(
    #[props(default)] label: Option<String>,
) -> Element {
    let mut active = use_signal(|| false);
    let mut outcome = use_signal(String::new);
    let label = label.unwrap_or_else(|| "Reset all boards to Idle…".into());
    rsx! {
        div{class:"gs26-reset-entry",style:"display:contents;",
            button{r#type:"button",class:"gs26-action-control gs26-action-card",disabled:active(),onclick:move |_|{outcome.set(String::new());active.set(true);},span{class:"gs26-action-name","{label}"}span{class:"gs26-action-badge","data-empty":"true",""}}
            if active() {ResetFlow{on_done:move |text:String|{outcome.set(text);active.set(false);}}}
            if !outcome.read().is_empty() {p{role:"status",class:"gs-notice",style:"flex-basis:100%;","{outcome}"}}
        }
    }
}

#[component]
pub(super) fn ResetFlow(on_done: EventHandler<String>) -> Element {
    use_recovery_provider();
    let ui = use_context::<RecoveryUi>();
    let ws_connected = *super::super::WS_CONNECTED_SIGNAL.read();
    let mut started = use_signal(|| false);
    let mut reviewed = use_signal(|| false);
    use_effect(move || {
        let snapshot = ui.snapshot.read().clone();
        let has_pending = ui.pending.read().is_some();
        let is_busy = *ui.busy.read();
        let text = ui.message.read().clone();
        let error = ui.status_error.read().clone();
        if !*started.peek() {
            if let Some(snapshot) = snapshot {
                started.set(true);
                if let Some(reason) = snapshot.status.reset_reason(snapshot.elapsed()) {
                    on_done.call(format!("Reset unavailable: {reason}"));
                    return;
                }
                begin_prepare(
                    "reset_startup".into(),
                    None,
                    None,
                    snapshot,
                    ui.busy,
                    ui.pending,
                    ui.message,
                );
            } else if !error.is_empty() {
                on_done.call(format!("Reset unavailable: {error}"));
            }
            return;
        }
        if has_pending {
            reviewed.set(true);
        } else if !is_busy {
            // Preparation refused, the review was cancelled, or Confirm finished.
            on_done.call(if *reviewed.peek() && text.is_empty() {
                "Reset cancelled; nothing was sent.".into()
            } else {
                text
            });
        }
    });
    rsx! {RecoveryDialogs{ws_connected}}
}

#[component]
pub(in crate::telemetry_dashboard) fn RecoveryDialogs(ws_connected: bool) -> Element {
    let ui = use_context::<RecoveryUi>();
    let RecoveryUi {
        mut pending,
        mut busy,
        mut message,
        ..
    } = ui;
    let _ = *super::super::HEADER_CLOCK_TICK.read();
    let dialog = pending
        .read()
        .clone()
        .filter(|pending| pending.snapshot.binding == ConnectionBinding::current());
    let connected = connected(ui, ws_connected);
    let permitted = crate::auth::can_view_actions();
    rsx! {
        if !message.read().is_empty(){p{role:"status","{message}"}}
        if let Some(dialog)=dialog {
            div{style:"position:fixed;inset:0;z-index:200000;background:#000a;display:flex;align-items:center;justify-content:center;padding:20px;box-sizing:border-box;",
                onkeydown:move|event|{event.stop_propagation();match event.key(){Key::Escape if !*busy.peek()=>{event.prevent_default();pending.set(None);},Key::Tab=>{event.prevent_default();cycle_modal_focus("gs26-recovery-confirm",event.modifiers().contains(Modifiers::SHIFT));},_=>{}}},
                div{id:"gs26-recovery-confirm",role:"alertdialog","aria-modal":"true","aria-labelledby":"board-recovery-confirm-title",style:"background:var(--gs26-panel-background,#142534);color:var(--gs26-app-text,#e5e7eb);font:inherit;padding:var(--gs-space-5);border-radius:var(--gs-radius-lg);width:min(100%,720px);max-height:calc(100dvh - 40px);display:flex;flex-direction:column;gap:var(--gs-space-3);overflow:hidden;box-sizing:border-box;overflow-wrap:anywhere;",
                    h2{id:"board-recovery-confirm-title",style:"margin:0;font-size:var(--gs-text-lg);",{confirm_title(&dialog.challenge)}}
                    div{class:"gs26-modal-scroll-body",style:"flex:0 1 auto;min-height:0;overflow-y:auto;overflow-anchor:none;overscroll-behavior:contain;padding:2px;",
                        if let Some(warning)=fc_reset_warning(&dialog) {
                            p{role:"alert",class:"gs-notice gs-notice--danger gs26-fc-reset-warning",style:"margin:0 0 var(--gs-space-2);font-weight:700;","{warning}"}
                        }
                        {let summary=fc_reset_warning(&dialog).map_or(dialog.challenge.summary.clone(),|warning|dialog.challenge.summary.replace(&warning,"").trim().to_string());
                        rsx!{if !summary.is_empty(){p{style:"margin:0 0 var(--gs-space-2);","{summary}"}}}}
                        {challenge_scope_view(&dialog.challenge)}
                        if !message.read().is_empty() {p{role:"status",style:"padding:10px;border:1px solid #b77b18;border-radius:8px;line-height:1.45;overflow-wrap:anywhere;","{message}"}}
                        if !dialog.locally_live() {
                            p{role:"status",style:"padding:10px;border:1px solid #b77b18;border-radius:8px;background:#3b2c11;color:#ffdc8a;line-height:1.4;", "The board proof shown here is older than a few seconds. Confirm takes fresh proof first and sends only if the action and boards are unchanged."}
                        }
                    }
                    div{style:"display:flex;flex-wrap:wrap;gap:var(--gs-space-2);justify-content:flex-end;",
                    if !dialog.locally_live() {
                        button{r#type:"button",disabled:*busy.read()||!connected||!permitted,
                            onclick:{let original=dialog.clone();move |_|{
                                if *busy.peek()||!crate::auth::can_view_actions(){return;}
                                let Ok(alive)=ui.alive.try_peek().map(|alive| alive.clone()) else{return;};
                                let intent=match RefreshIntent::capture(&original,alive){Ok(intent)=>intent,Err(error)=>{message.set(error);return;}};
                                busy.set(true);message.set("Refreshing review; no recovery has been confirmed.".into());
                                spawn(async move{
                                    let result=intent.read().await;
                                    if intent.check_current().is_err(){return;}
                                    match result {
                                        Ok(fresh) => {
                                            busy.set(false);
                                            begin_prepare_internal(intent.original.action,intent.original.board,intent.original.mode,fresh,(busy,pending,message),true);
                                        }
                                        Err(error)=>{message.set(error);busy.set(false);}
                                    }
                                });
                            }},"Refresh review"}
                    }
                    button{r#type:"button",onmounted:move|event|async move{let _=event.data().set_focus(true).await;},disabled:*busy.read(),onclick:move |_|pending.set(None),"Cancel"}
                    button{r#type:"button",class:"gs26-modal-danger",disabled:*busy.read()||!connected||!permitted,
                        onclick:move |_|{
                            if *busy.peek()||!crate::auth::can_view_actions(){return;}
                            let Ok(alive)=ui.alive.try_peek().map(|alive| alive.clone()) else{return;};
                            let Some(reviewed)=pending.write().take()else{return;};
                            // The server's board-proof window (about 5 s) starts at PREPARE, so a
                            // human reading the review used it up before any board was reset. On
                            // Confirm, take a fresh click owner, prepare again and confirm at once,
                            // only if the server returns the exact action, targets and confirmation
                            // text that were reviewed. Server-side checks are unchanged.
                            let intent=match RefreshIntent::capture(&reviewed,alive){Ok(intent)=>intent,Err(error)=>{message.set(error);return;}};
                            busy.set(true);
                            message.set("Taking fresh board proof for the reviewed action…".into());
                            spawn(async move{
                                let owned=match reconfirm_prepare(&intent).await{
                                    Ok(owned)=>owned,
                                    Err(error)=>{if intent.check_current().is_ok(){message.set(error);busy.set(false);}return;}
                                };
                                if !owned.owner.is_current(){return;}
                                let fresh=read_status().await;
                                if !owned.owner.is_current(){return;}
                                match fresh{
                                    Ok(fresh)if crate::auth::can_view_actions() && owned.valid(&fresh)=>{
                                        let challenge=&owned.challenge;
                                        let body=Confirm{ticket:&challenge.ticket,backend_instance:&challenge.backend_instance,principal_context:&challenge.principal_context,reset_epoch:&challenge.reset_epoch,confirmation:&challenge.confirmation};
                                        let result=super::super::station_settings_request::post_captured::<_,Accepted>("/api/board-recovery/confirm",&body,Ok(owned.owner.clone())).await;
                                        if !owned.owner.is_current(){return;}
                                        match result{
                                            Ok(value)=>{
                                                if owned.snapshot.binding==ConnectionBinding::current(){
                                                    let result=acceptance_message(&value);
                                                    let op=value.operation.map(|op|format!(" {}: {}",op.label(&fresh.status.board_ids()),op.message)).unwrap_or_default();
                                                    message.set(format!("{result} {}{op}",value.message));
                                                }
                                            }
                                            Err(error)=>message.set(error),
                                        }
                                    }
                                    Ok(_)=>message.set("Confirmation expired or its board/session context changed. No action sent; review and prepare again.".into()),
                                    Err(error)=>message.set(error),
                                }
                                busy.set(false);
                            });
                        },{if dialog.challenge.action=="resync" {"Confirm resync"} else if dialog.challenge.action==FC_RESET_ACTION {"Reset FC to Startup"} else {"Confirm recovery action"}}
                    }
                    }
                }
            }
        }
    }
}

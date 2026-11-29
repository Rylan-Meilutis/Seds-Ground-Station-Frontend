//! Operator-only recovery UI. Polling reads local status; it never issues queries/actions.
use super::board_recovery_guard::{ConnectionBinding, challenge_unexpired, status_age_ms};
use super::board_recovery_model::*;
use super::disabled_reason::{DisabledReason, first_reason};
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde::Serialize;

const STATUS: &str = "/api/board-recovery/status";
#[derive(Clone)]
struct Snapshot {
    read_context: Option<super::incoming_epoch::ReadContext>,
    policy_owner: Result<std::rc::Rc<super::recording_download::ExportOwner>, String>,
    status: std::sync::Arc<Status>,
    received: f64,
    binding: ConnectionBinding,
}
impl Snapshot {
    fn review_current(&self) -> bool {
        self.binding == ConnectionBinding::current()
            && self
                .read_context
                .as_ref()
                .is_some_and(|context| context.check_current().is_ok())
    }
    fn elapsed(&self) -> u64 {
        status_age_ms(self.received, super::monotonic_now_ms())
    }
}
#[derive(Clone)]
struct Pending {
    owner: std::rc::Rc<super::recording_download::ExportOwner>,
    challenge: Challenge,
    snapshot: Snapshot,
    received: f64,
    action: String,
    board: Option<String>,
    mode: Option<String>,
}
impl Pending {
    fn locally_live(&self) -> bool {
        self.owner.is_current()
            && self.snapshot.binding == ConnectionBinding::current()
            && challenge_unexpired(
                self.received,
                self.challenge.expires_in_ms,
                super::monotonic_now_ms(),
            )
    }
    fn same_origin(&self, current: &Snapshot) -> bool {
        self.snapshot.review_current()
            && current.review_current()
            && current.binding == self.snapshot.binding
            && self.snapshot.status.backend_instance == current.status.backend_instance
            && self.snapshot.status.principal.context == current.status.principal.context
            && self.snapshot.status.reset_epoch == current.status.reset_epoch
            && self.snapshot.status.mode_capability.current
                == current.status.mode_capability.current
            && self.snapshot.status.mode_capability.build_mode
                == current.status.mode_capability.build_mode
    }
    fn valid(&self, current: &Snapshot) -> bool {
        self.owner.is_current()
            && self.snapshot.binding == ConnectionBinding::current()
            && current.binding == self.snapshot.binding
            && challenge_unexpired(
                self.received,
                self.challenge.expires_in_ms,
                super::monotonic_now_ms(),
            )
            && self
                .challenge
                .context_unchanged(&self.snapshot.status, &current.status)
    }
}
// A Refresh click is a new intent, but its review is still bound to the original
// read-only applied/auth/base context. Never borrow mutation authority from a GET
// completion or revive the previous Confirm owner.
struct RefreshIntent {
    original: Pending,
    owner: std::rc::Rc<super::recording_download::ExportOwner>,
}
impl RefreshIntent {
    fn capture(
        original: &Pending,
        alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<Self, String> {
        if !alive.load(std::sync::atomic::Ordering::Acquire) || !original.snapshot.review_current()
        {
            return Err("Original recovery review retired. Open a new review.".into());
        }
        let owner = super::recording_download::ExportOwner::capture_ordinary_selected(move || {
            alive.load(std::sync::atomic::Ordering::Acquire)
        })?;
        owner.check_ordinary()?;
        Ok(Self {
            original: original.clone(),
            owner,
        })
    }
    fn check_current(&self) -> Result<(), String> {
        if !self.original.snapshot.review_current() {
            return Err("Original recovery review retired. Open a new review.".into());
        }
        self.owner.check_ordinary()
    }
    async fn read(&self) -> Result<Snapshot, String> {
        self.check_current()?;
        let mut fresh = read_status().await?;
        self.check_current()?;
        if !self.original.same_origin(&fresh) {
            return Err("Station or session changed. Start a new recovery review.".into());
        }
        // This is the owner captured at the explicit click, not the status read's
        // possibly newer ordinary owner.
        fresh.policy_owner = Ok(self.owner.clone());
        Ok(fresh)
    }
}
/// Fresh PREPARE for an already reviewed intent. Fails closed unless the server
/// returns the same action, targets and confirmation text the operator reviewed.
async fn reconfirm_prepare(intent: &RefreshIntent) -> Result<Pending, String> {
    let reviewed = &intent.original;
    let snapshot = intent.read().await?;
    let started = super::monotonic_now_ms();
    let challenge = prepare_request(
        &snapshot,
        intent.owner.clone(),
        &reviewed.action,
        reviewed.board.as_deref(),
        reviewed.mode.as_deref(),
    )
    .await?;
    intent.check_current()?;
    if !same_reviewed_intent(&reviewed.challenge, &challenge) {
        return Err("The station now proposes a different action or board set than you reviewed. Nothing was sent; review it again.".into());
    }
    let fresh = intent.read().await?;
    if !challenge.matches(
        &fresh.status,
        &reviewed.action,
        reviewed.board.as_deref(),
        reviewed.mode.as_deref(),
    ) || !challenge_unexpired(started, challenge.expires_in_ms, super::monotonic_now_ms())
    {
        return Err(
            "Board proof changed while preparing. Nothing was sent; review it again.".into(),
        );
    }
    Ok(Pending {
        owner: intent.owner.clone(),
        challenge,
        snapshot: fresh,
        received: started,
        action: reviewed.action.clone(),
        board: reviewed.board.clone(),
        mode: reviewed.mode.clone(),
    })
}
fn same_reviewed_intent(reviewed: &Challenge, fresh: &Challenge) -> bool {
    reviewed.action == fresh.action
        && reviewed.targets == fresh.targets
        && reviewed.confirmation == fresh.confirmation
        && reviewed.backend_instance == fresh.backend_instance
        && reviewed.principal_context == fresh.principal_context
}
fn prepare_request(
    snapshot: &Snapshot,
    owner: std::rc::Rc<super::recording_download::ExportOwner>,
    action: &str,
    board: Option<&str>,
    mode: Option<&str>,
) -> impl std::future::Future<Output = Result<Challenge, String>> + use<> {
    let body = Prepare {
        action,
        board,
        mode,
        backend_instance: &snapshot.status.backend_instance,
        reset_epoch: &snapshot.status.reset_epoch,
    };
    // Erase borrowed DTO lifetimes synchronously, before creating the future.
    let body = serde_json::to_value(body).map_err(|error| error.to_string());
    async move {
        let body = body?;
        super::station_settings_request::post_captured(
            "/api/board-recovery/prepare",
            &body,
            Ok(owner),
        )
        .await
    }
}
// A request started before PREPARE cannot revoke the challenge returned by a newer
// request. Authority changes are never discarded by this ordering fence.
fn older_same_authority(incoming: &Snapshot, current: &Snapshot) -> bool {
    incoming.received < current.received
        && incoming.binding == current.binding
        && incoming.status.backend_instance == current.status.backend_instance
        && incoming.status.reset_epoch == current.status.reset_epoch
        && incoming.status.principal.context == current.status.principal.context
}
async fn read_status() -> Result<Snapshot, String> {
    read_status_classified()
        .await
        .map_err(|error| error.message)
}
async fn read_status_classified() -> Result<Snapshot, super::recording_download::SavedJsonError> {
    let binding = ConnectionBinding::current();
    let read_context = super::incoming_epoch::ReadContext::capture()?;
    let policy_owner = super::recording_download::ExportOwner::capture_ordinary_selected(|| true);
    let request_started = super::monotonic_now_ms();
    let owner = super::recording_download::ExportOwner::capture_observer_selected(|| true)?;
    let status = super::recording_download::saved_json_classified_in_context::<Status>(
        STATUS,
        owner,
        read_context.clone(),
    )
    .await?;
    if binding != ConnectionBinding::current() {
        return Err("Station or sign-in changed; refresh the current station.".into());
    }
    if !status.valid() {
        return Err("This backend does not provide supported recovery API v1 status.".into());
    }
    Ok(Snapshot {
        read_context: Some(read_context),
        policy_owner,
        status: std::sync::Arc::new(status),
        received: request_started,
        binding,
    })
}
fn display_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Yes",
        Some(false) => "No",
        None => "Unknown",
    }
}
fn acceptance_message(value: &Accepted) -> &'static str {
    if !value.accepted {
        return "Request refused / not confirmed.";
    }
    if let Some(operation) = value.operation.as_ref()
        && operation.global_startup_best_effort == Some(true)
    {
        if operation.targets.is_empty() && operation.selected_proof_count == Some(0) {
            return "Request accepted for host reset; no board proof requested.";
        }
        if !operation.targets.is_empty()
            && operation.selected_proof_count == Some(operation.targets.len())
        {
            return "Request accepted; selected board proof is required. Global broadcast is best effort.";
        }
        return "Request accepted; awaiting server result. Board proof is not confirmed.";
    }
    "Request accepted; awaiting fresh device confirmation."
}
/// `order`: the station's board list ([`Status::board_ids`]).
fn operation_view(operation: &Operation, order: &[&str]) -> Element {
    let scope = if operation.global_startup_best_effort == Some(true) {
        let proof = if operation.targets.is_empty() {
            "No proof targets; no board completion or readback is claimed.".to_string()
        } else {
            format!("Selected proof targets: {}.", operation.targets.join(", "))
        };
        format!(
            "Global Startup broadcast is best effort; unselected boards remain unverified. {proof}"
        )
    } else {
        format!("Targets: {}.", operation.targets.join(", "))
    };
    rsx! {div{role:"status",class:"gs26-recovery-operation gs-notice",style:"display:grid;gap:var(--gs-space-1);",
        strong{"{operation.label(order)} — {operation.phase}"}
        if !operation.message.is_empty() {span{"{operation.message}"}}
        if operation.completed && operation.success == Some(true) && operation.reset_applied_state == Some(0) {
            span{"Startup applied; normal initialization may advance to Idle."}
        }
        span{style:"color:var(--gs-text-muted);","{scope} Acceptance alone is not device confirmation."}
    }}
}
/// "Resync AB to NitrousFill" for a resync; the generic title otherwise.
fn confirm_title(challenge: &Challenge) -> String {
    match (
        challenge.action.as_str(),
        challenge.targets.as_slice(),
        challenge.resync_target_label.as_deref(),
    ) {
        ("resync", [board], Some(label)) => format!("Resync {board} to {label}"),
        (FC_RESET_ACTION, _, _) => "Reset FC to Startup".into(),
        _ => "Confirm operator recovery action".into(),
    }
}
/// The station's warning for an FC reset while the FC reports Launch or a
/// flight phase, shown first and prominently in the one confirmation.
fn fc_reset_warning(pending: &Pending) -> Option<String> {
    (pending.challenge.action == FC_RESET_ACTION).then_some(())?;
    pending
        .snapshot
        .status
        .board("FC")?
        .reset_fc_startup_warning
        .as_deref()
        .map(str::trim)
        .filter(|warning| !warning.is_empty())
        .map(str::to_string)
}
fn challenge_scope_view(challenge: &Challenge) -> Element {
    let global =
        challenge.action == "reset_startup" && challenge.global_startup_best_effort == Some(true);
    rsx! {div{class:"gs26-recovery-confirm-scope",style:"display:grid;gap:var(--gs-space-2);",
        if global {
            p{style:"margin:0;","A GLOBAL Startup request targets ALL boards; unselected boards remain unverified."}
            if challenge.targets.is_empty(){p{style:"margin:0;",strong{"Proof targets: "}"NONE (explicit HITL host-only policy). No board completion is claimed."}}
            else {p{style:"margin:0;",strong{"Proof targets: "}"{challenge.targets.join(\", \")}"}}
        }else{
            p{style:"margin:0;",strong{"Frozen targets: "}"{challenge.targets.join(\", \")}. The server checks board proof at confirm."}
        }
        if challenge.action=="reset_startup" {p{class:"gs-notice gs-notice--warn",strong{"Outputs move. "}"VB vent and dump OPEN; pilot, supplies and igniter OFF; stepper asleep. Confirm the area is safe. A best-effort request does not prove unselected outputs changed."}}
        if challenge.action==FC_RESET_ACTION {p{class:"gs-notice",strong{"Deployment history is kept. "}"The FC returns to Startup from its current state without an Abort. It will not launch again until a new Launch after a verified Startup; a running pyro pulse is never cut."}}
        if challenge.action=="resync" && challenge.outputs_unchanged==Some(true) {p{class:"gs-notice",strong{"No outputs move. "}"Only the board's state and phase change; command any output explicitly afterwards."}}
        if challenge.action=="resync" && challenge.outputs_unchanged!=Some(true) {p{class:"gs-notice gs-notice--warn",strong{"No Abort needed. "}"The board stops its own launch sequence, drives every output safe, then returns to the station's phase. Fill phases and Armed still require outputs already safe."}}
        if challenge.action!=FC_RESET_ACTION {p{style:"margin:0;font-size:var(--gs-text-sm);color:var(--gs-text-muted);","Valve position is not measured; readbacks are command registers."}}
    }}
}
fn begin_prepare(
    action: String,
    board: Option<String>,
    mode: Option<String>,
    snapshot: Snapshot,
    busy: Signal<bool>,
    pending: Signal<Option<Pending>>,
    message: Signal<String>,
) {
    begin_prepare_internal(
        action,
        board,
        mode,
        snapshot,
        (busy, pending, message),
        false,
    );
}
fn begin_prepare_internal(
    action: String,
    board: Option<String>,
    mode: Option<String>,
    snapshot: Snapshot,
    ui: (Signal<bool>, Signal<Option<Pending>>, Signal<String>),
    replace_pending: bool,
) {
    let (mut busy, mut pending, mut message) = ui;
    if *busy.peek() || (!replace_pending && pending.peek().is_some()) {
        return;
    }
    if !crate::auth::can_view_actions() {
        message.set("Command permission is required.".into());
        return;
    }
    if snapshot.binding != ConnectionBinding::current() {
        message.set("Connection changed; refresh first.".into());
        return;
    }
    // Render-time enablement is not an admission check: age/permissions may
    // have changed before the click event executes.
    let reason = match action.as_str() {
        "reset_startup" => snapshot.status.reset_reason(snapshot.elapsed()),
        "change_mode" => snapshot.status.mode_reason(mode.as_deref().unwrap_or("")),
        "recover_abort" | "resync" | FC_RESET_ACTION => board
            .as_deref()
            .and_then(|id| snapshot.status.board(id))
            .map(|board| {
                snapshot
                    .status
                    .prepare_board_reason(board, &action, snapshot.elapsed())
            })
            .unwrap_or_else(|| Some("Board context is unavailable.".into())),
        _ => Some("Unsupported recovery action.".into()),
    };
    if let Some(reason) = reason {
        message.set(reason);
        return;
    }
    let owner = match snapshot.policy_owner.clone() {
        Ok(owner) if owner.check_ordinary().is_ok() => owner,
        _ => {
            message.set("Original policy view retired. Refresh status and prepare again.".into());
            return;
        }
    };
    busy.set(true);
    message.set("Preparing a server-bound confirmation; no action has been confirmed.".into());
    spawn(async move {
        let prepare_started = super::monotonic_now_ms();
        let result = prepare_request(
            &snapshot,
            owner.clone(),
            &action,
            board.as_deref(),
            mode.as_deref(),
        )
        .await;
        if !owner.is_current() {
            return;
        }
        match result {
            Ok(challenge) => {
                // Preparation may explicitly refresh the board. Bind its resulting
                // immutable identity snapshot, never the older pre-query nonce.
                let received = prepare_started;
                let fresh = read_status().await;
                if !owner.is_current() {
                    return;
                }
                match fresh {
                    Ok(fresh) if owner.is_current() && snapshot.binding==fresh.binding && challenge.matches(&fresh.status,&action,board.as_deref(),mode.as_deref()) && challenge_unexpired(received,challenge.expires_in_ms,super::monotonic_now_ms())=>{
                        pending.set(Some(Pending{owner:owner.clone(),challenge,snapshot:fresh,received,action:action.clone(),board:board.clone(),mode:mode.clone()}));message.set(String::new());
                    }
                    Ok(_)=>message.set("The prepared context changed or was unsupported. Review fresh status and prepare again.".into()),
                    Err(error)=>message.set(error),
                }
            }
            Err(error) => message.set(error),
        }
        busy.set(false);
    });
}

#[cfg(test)]
use super::network_health::board_display::{health_badge, network_healthy};

#[derive(Clone, Copy)]
struct RecoveryUi {
    snapshot: Signal<Option<Snapshot>>,
    pending: Signal<Option<Pending>>,
    message: Signal<String>,
    status_error: Signal<String>,
    busy: Signal<bool>,
    serial: Signal<u64>,
    display: Signal<super::board_readback_display::DisplayCache>,
    alive: Signal<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}
// One owner per Connectivity page, independent of card count or presentation.
pub(in crate::telemetry_dashboard) fn use_recovery_provider() {
    let mut snapshot = use_signal(|| None::<Snapshot>);
    let mut display = use_signal(super::board_readback_display::DisplayCache::default);
    let mut pending = use_signal(|| None::<Pending>);
    let mut message = use_signal(String::new);
    let mut status_error = use_signal(String::new);
    let busy = use_signal(|| false);
    let mut serial = use_signal(|| 0_u64);
    use_future(move || async move {
        loop {
            let n = serial.peek().wrapping_add(1);
            serial.set(n);
            let result = read_status_classified().await;
            if *serial.peek() == n {
                match result {
                    Ok(fresh) => {
                        let older = snapshot
                            .peek()
                            .as_ref()
                            .is_some_and(|current| older_same_authority(&fresh, current))
                            || pending.peek().as_ref().is_some_and(|current| {
                                older_same_authority(&fresh, &current.snapshot)
                            });
                        if older {
                            #[cfg(target_arch = "wasm32")]
                            gloo_timers::future::TimeoutFuture::new(1000).await;
                            #[cfg(not(target_arch = "wasm32"))]
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            continue;
                        }
                        display.write().observe(
                            &fresh.status,
                            &fresh.binding,
                            fresh.received,
                            super::monotonic_now_ms(),
                        );
                        if pending.peek().as_ref().is_some_and(|p| {
                            !p.valid(&fresh) && (p.locally_live() || !p.same_origin(&fresh))
                        }) {
                            pending.set(None);
                            message.set("Confirmation cancelled: board/session changed or ticket expired. No automatic retry.".into());
                        }
                        snapshot.set(Some(fresh));
                        status_error.set(String::new());
                    }
                    Err(error) => {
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
                }
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(1000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });
    let retire_alive = super::recording_download::use_export_lifetime();
    let alive = use_signal(|| retire_alive.clone());
    use_hook(move || {
        super::mode_live_view::register_recovery(retire_alive, move || {
            let mut snapshot = snapshot;
            let mut display = display;
            let mut pending = pending;
            let mut busy = busy;
            let mut serial = serial;
            if snapshot.try_peek().is_err() {
                return;
            }
            let next = serial.peek().wrapping_add(1);
            serial.set(next);
            snapshot.set(None);
            display.set(Default::default());
            pending.set(None);
            busy.set(false);
        })
    });
    use_context_provider(|| RecoveryUi {
        snapshot,
        pending,
        message,
        status_error,
        busy,
        serial,
        display,
        alive,
    });
}
pub(in crate::telemetry_dashboard) fn cycle_modal_focus(id: &str, backwards: bool) {
    let id = serde_json::to_string(id).expect("static modal id");
    let shift = if backwards { "-1" } else { "1" };
    super::js_eval(&format!(
        "(()=>{{const d=document.getElementById({id});if(!d)return;const a=[...d.querySelectorAll('button:not([disabled]),a[href],summary,input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]')].filter(e=>e.tabIndex>=0&&e.getClientRects().length);if(a.length){{const i=a.indexOf(document.activeElement);a[(i+{shift}+a.length)%a.length].focus();}}}})()"
    ));
}
fn connected(ui: RecoveryUi, ws_connected: bool) -> bool {
    ws_connected
        && ui
            .snapshot
            .read()
            .as_ref()
            .is_some_and(|snapshot| snapshot.binding == ConnectionBinding::current())
}
/// What the board's State line shows. Abort (latched, reported or pushed) and
/// a required recovery are unhealthy; no state, a paused AV-bay query or a
/// readback that is not fresh is stale. Only a fresh, non-aborted state is healthy.
pub(super) fn state_health(
    state: &str,
    fresh: bool,
    abort_latched: Option<bool>,
    recovery_required: bool,
    abort_pushed: bool,
    queries_paused: bool,
) -> (super::network_health::board_display::Health, String) {
    use super::network_health::board_display::Health;
    let aborted = abort_latched == Some(true) || state == "Aborted" || abort_pushed;
    if aborted || recovery_required {
        let label = match (state.is_empty() || state == "Aborted", aborted) {
            (true, _) => "Aborted".to_string(),
            (false, true) => format!("{state} · abort latched"),
            (false, false) => format!("{state} · recovery required"),
        };
        return (Health::Unhealthy, label);
    }
    if state.is_empty() {
        return (Health::Stale, "Unknown".into());
    }
    if queries_paused {
        return (Health::Stale, format!("{state} · status queries paused"));
    }
    if !fresh {
        return (Health::Stale, format!("{state} · not current"));
    }
    (Health::Healthy, state.to_string())
}
#[component]
pub(in crate::telemetry_dashboard) fn RecoveryBoardState(board_id: String) -> Element {
    use super::network_health::board_display::{Health, health_line};
    let ui = use_context::<RecoveryUi>();
    let _ = *super::HEADER_CLOCK_TICK.read();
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
        super::monotonic_now_ms(),
    );
    let local_gs =
        board_id == "GS" && crate::auth::current_status().station_role.as_deref() != Some("rrls");
    let abort_pushed = super::BOARD_ABORT_SIGNAL.read().board_aborted(&board_id);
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
                                                let result=super::station_settings_request::post_captured::<_,Accepted>("/api/board-recovery/query",&Query{board:board_id},Ok(owner.clone())).await;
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
                                        onclick:{let current=current.clone();let id=board_id.clone();move |_|begin_prepare("recover_abort".into(),Some(id.clone()),None,current.clone(),busy,pending,message)},{if board.recovery_notice().is_some() {"Review recovery…"} else {super::board_recovery_model::targeted_recovery_label(&board_id).map_or("Recovery unavailable", |(label, _)| label)}}}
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
    let _ = *super::HEADER_CLOCK_TICK.read();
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
        super::monotonic_now_ms(),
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
    if let Some((_, description))=super::board_recovery_model::targeted_recovery_label(&board_id){p{style:"margin:0;font-size:var(--gs-text-sm);color:var(--gs-text-muted);","{description}"}}
    if let Some(reason)=recover_reason.clone(){p{class:"gs-notice","Recovery unavailable: {reason}"}}
    details{class:"gs-info",summary{"About these readbacks"}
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
                        super::monotonic_now_ms(),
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
                            (ToolsSection::Launch, _) => rsx!{super::board_abort_readiness::BoardAbortReadiness{}},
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
#[derive(Clone, Copy, PartialEq)]
enum ToolsSection {
    Boards,
    Reset,
    Launch,
}
/// One row per reported board: state, latched abort, and its own recovery commands.
fn boards_section(current: &Snapshot, ws_connected: bool) -> Element {
    let boards: Vec<Board> = current
        .status
        .board_ids()
        .into_iter()
        .filter_map(|id| current.status.board(id).cloned())
        .collect();
    rsx! {
        if boards.is_empty() {p{class:"gs-notice","No boards are reported yet."}}
        for board in boards {
            {let state = if board.state_label.is_empty() {"Unknown".to_string()} else {board.state_label.clone()};
            rsx!{article{key:"{board.id}","data-recovery-board":"{board.id}",style:"display:grid;gap:var(--gs-space-1);padding:var(--gs-space-3);border:1px solid var(--gs-line);border-radius:var(--gs-radius);min-width:0;",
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
fn reset_section(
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
            details{class:"gs-info",summary{"What Reset does"}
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
            super::station_recover::RecoverStationControl{view}
        }
        {match status.finish_without_absent(crate::auth::is_admin()){
            FinishWithoutAbsent::None=>rsx!{},
            offer=>rsx!{FinishWithoutAbsentControl{offer,connected,controls_busy}},
        }}
        if let Some(operation)=status.operation.as_ref(){{operation_view(operation,&status.board_ids())}}
    }
}
const FINISH_WITHOUT_ABSENT: &str = "/api/board-recovery/finish-without-absent";
#[derive(Serialize)]
struct FinishWithoutAbsentBody<'a> {
    boards: &'a [String],
    confirm: bool,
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
fn FinishWithoutAbsentControl(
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
                        button{r#type:"button",class:"gs-btn",disabled:sending(),onclick:move |_|confirming.set(None),"Cancel"}
                        button{r#type:"button",class:"gs-btn gs-btn--danger",autofocus:true,disabled:sending(),
                            onclick:{let boards=boards.clone();move |_|{
                                if *sending.peek(){return;}
                                if !crate::auth::is_admin(){result.set("Only an administrator can finish a recovery without absent boards.".into());confirming.set(None);return;}
                                let owner=match super::recording_download::ExportOwner::capture_ordinary_selected(||true){
                                    Ok(owner)=>owner,
                                    Err(_)=>{result.set("No current station or sign-in. Reconnect and try again.".into());confirming.set(None);return;}
                                };
                                let body=match serde_json::to_value(FinishWithoutAbsentBody{boards:&boards,confirm:true}){Ok(body)=>body,Err(error)=>{result.set(error.to_string());return;}};
                                let names=boards.join(", ");
                                sending.set(true);
                                spawn(async move{
                                    let outcome=super::station_settings_request::post_captured::<_,serde_json::Value>(FINISH_WITHOUT_ABSENT,&body,Ok(owner.clone())).await;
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
            button{r#type:"button",class:"gs-btn",disabled:active(),onclick:move |_|{outcome.set(String::new());active.set(true);},"{label}"}
            if active() {ResetFlow{on_done:move |text:String|{outcome.set(text);active.set(false);}}}
            if !outcome.read().is_empty() {p{role:"status",class:"gs-notice",style:"flex-basis:100%;","{outcome}"}}
        }
    }
}
#[component]
fn ResetFlow(on_done: EventHandler<String>) -> Element {
    use_recovery_provider();
    let ui = use_context::<RecoveryUi>();
    let ws_connected = *super::WS_CONNECTED_SIGNAL.read();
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
    let _ = *super::HEADER_CLOCK_TICK.read();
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
                                        let result=super::station_settings_request::post_captured::<_,Accepted>("/api/board-recovery/confirm",&body,Ok(owned.owner.clone())).await;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finish_without_absent_shows_the_station_refusal_text() {
        assert_eq!(
            server_refusal(
                r#"HTTP 409: {"error":"finish_without_absent_refused","message":"The absent boards are now FC, RF. Review and confirm again."}"#
            ),
            "The absent boards are now FC, RF. Review and confirm again."
        );
        assert_eq!(server_refusal("HTTP 403: Forbidden"), "HTTP 403: Forbidden");
        assert_eq!(server_refusal("connection refused"), "connection refused");
        let body = serde_json::to_value(FinishWithoutAbsentBody {
            boards: &["FC".to_string()],
            confirm: true,
        })
        .unwrap();
        assert_eq!(body, serde_json::json!({"boards":["FC"],"confirm":true}));
    }
    fn reviewed_challenge() -> Challenge {
        serde_json::from_value(serde_json::json!({"ticket":"a","backend_instance":"b","principal_context":"p","reset_epoch":"e",
            "expires_in_ms":5000,"action":"reset_startup","targets":["AB","VB"],"summary":"s","confirmation":"RESET ALL STARTUP; VERIFY AB VB"})).unwrap()
    }
    #[test]
    fn confirm_reprepare_accepts_only_the_reviewed_intent() {
        let reviewed = reviewed_challenge();
        let mut fresh = reviewed_challenge();
        fresh.ticket = "new-ticket".into();
        fresh.reset_epoch = "e2".into();
        assert!(
            same_reviewed_intent(&reviewed, &fresh),
            "new ticket/epoch for the same intent is allowed"
        );
        let mut other = fresh.clone();
        other.targets = vec!["AB".into()];
        assert!(!same_reviewed_intent(&reviewed, &other));
        let mut other = fresh.clone();
        other.confirmation = "RESET ALL STARTUP; VERIFY AB".into();
        assert!(!same_reviewed_intent(&reviewed, &other));
        let mut other = fresh.clone();
        other.action = "recover_abort".into();
        assert!(!same_reviewed_intent(&reviewed, &other));
        let mut other = fresh;
        other.backend_instance = "restarted".into();
        assert!(!same_reviewed_intent(&reviewed, &other));
    }
    fn resync_challenge() -> Challenge {
        serde_json::from_value(serde_json::json!({"ticket":"a","backend_instance":"b","principal_context":"p","reset_epoch":"e",
            "expires_in_ms":5000,"action":"resync","targets":["AB"],"summary":"Resync AB to NitrousFill.","confirmation":"RESYNC AB TO NITROUSFILL",
            "resync_target_state":5,"resync_target_label":"NitrousFill","outputs_unchanged":true})).unwrap()
    }
    fn resync_scope() -> Element {
        challenge_scope_view(&resync_challenge())
    }
    #[test]
    fn resync_review_names_board_and_phase_and_says_no_outputs_move() {
        assert_eq!(
            confirm_title(&resync_challenge()),
            "Resync AB to NitrousFill"
        );
        assert_eq!(
            confirm_title(&reviewed_challenge()),
            "Confirm operator recovery action"
        );
        let html = render(resync_scope);
        assert!(html.contains("No outputs move."), "{html}");
        assert!(html.contains("command any output explicitly"));
        // A re-prepared ticket for another phase is a different intent.
        let mut moved = resync_challenge();
        moved.ticket = "new".into();
        moved.confirmation = "RESYNC AB TO ARMED".into();
        assert!(!same_reviewed_intent(&resync_challenge(), &moved));
    }
    fn fc_reset_challenge() -> Challenge {
        serde_json::from_value(serde_json::json!({"ticket":"a","backend_instance":"b","principal_context":"p","reset_epoch":"e",
            "expires_in_ms":5000,"action":"reset_fc_startup","targets":["FC"],"summary":"Reset the FC to Startup.",
            "confirmation":"RESET FC TO STARTUP"})).unwrap()
    }
    fn fc_reset_scope() -> Element {
        challenge_scope_view(&fc_reset_challenge())
    }
    #[test]
    fn fc_reset_review_is_one_titled_confirmation_that_keeps_history() {
        assert_eq!(confirm_title(&fc_reset_challenge()), "Reset FC to Startup");
        let html = render(fc_reset_scope);
        assert!(html.contains("Deployment history is kept."), "{html}");
        assert!(html.contains("without an Abort"), "{html}");
        assert!(
            !html.contains("Valve position"),
            "FC reset has no valve readbacks: {html}"
        );
        assert!(!html.contains("Outputs move."), "{html}");
    }
    #[cfg(not(target_arch = "wasm32"))]
    mod refresh_native_tests {
        include!("board_recovery_refresh_native_tests.rs");
    }
    #[test]
    fn older_status_cannot_rewind_post_prepare_context_but_authority_change_is_seen() {
        let status: Status = serde_json::from_str(include_str!(
            "../../../tests/fixtures/board-recovery/status-example.json"
        ))
        .unwrap();
        let binding = ConnectionBinding {
            backend: "https://fixture.invalid".into(),
            token: Some("fake-confirmation-token".into()),
            principal: Some("fixture".into()),
        };
        let current = Snapshot {
            read_context: None,
            policy_owner: Err("test has no operation owner".into()),
            status: std::sync::Arc::new(status.clone()),
            received: 200.,
            binding: binding.clone(),
        };
        let mut incoming = Snapshot {
            read_context: None,
            policy_owner: Err("test has no operation owner".into()),
            status: std::sync::Arc::new(status),
            received: 100.,
            binding,
        };
        assert!(older_same_authority(&incoming, &current));
        incoming.received = 201.;
        assert!(!older_same_authority(&incoming, &current));
        incoming.received = 100.;
        std::sync::Arc::make_mut(&mut incoming.status).reset_epoch = "different".into();
        assert!(!older_same_authority(&incoming, &current));
        incoming.status = current.status.clone();
        incoming.binding.token = Some("other-fake-token".into());
        assert!(!older_same_authority(&incoming, &current));
    }
    fn result(host_only: bool) -> Operation {
        serde_json::from_value(serde_json::json!({
            "action":"reset_startup","completed":true,"success":true,"phase":"completed",
            "targets":if host_only {vec![]} else {vec!["AB","VB","GB","DAQ"]},
            "reset_applied_state":0,"global_startup_best_effort":true,
            "selected_proof_count":if host_only {0} else {4},
            "unselected_board_verification":"unverified_best_effort"
        }))
        .unwrap()
    }
    fn host_result() -> Element {
        operation_view(&result(true), &BOARD_IDS)
    }
    fn selected_result() -> Element {
        operation_view(&result(false), &BOARD_IDS)
    }
    fn host_scope() -> Element {
        let ticket: Challenge = serde_json::from_value(serde_json::json!({
            "ticket":"a","backend_instance":"b","principal_context":"c","reset_epoch":"d",
            "expires_in_ms":30000,"action":"reset_startup","targets":[],"summary":"Fixture only",
            "confirmation":"RESET ALL STARTUP; VERIFY NONE","global_startup_best_effort":true,
            "required_proof_boards":[],"unselected_board_verification":"unverified_best_effort"
        }))
        .unwrap();
        challenge_scope_view(&ticket)
    }
    fn render(component: fn() -> Element) -> String {
        let mut dom = VirtualDom::new(component);
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }
    fn finish_ready() -> Element {
        rsx! {FinishWithoutAbsentControl{offer:FinishWithoutAbsent::Ready{absent:vec!["FC".into(),"RF".into()]},connected:true,controls_busy:false}}
    }
    fn finish_blocked() -> Element {
        rsx! {FinishWithoutAbsentControl{offer:FinishWithoutAbsent::Blocked{absent:vec!["FC".into()],reason:"DAQ on the network still needs recovery. Recover it first.".into()},connected:true,controls_busy:false}}
    }
    #[test]
    fn finish_without_absent_control_names_the_boards_and_explains_when_unavailable() {
        let ready = render(finish_ready);
        assert!(
            ready.contains("Finish without absent boards")
                && ready.contains("without FC, RF, which are not on the network"),
            "{ready}"
        );
        assert!(!ready.contains("disabled"), "{ready}");
        let blocked = render(finish_blocked);
        assert!(
            blocked.contains("disabled")
                && blocked.contains("Unavailable: DAQ on the network still needs recovery"),
            "{blocked}"
        );
        assert!(
            blocked.contains("without FC, which is not on the network"),
            "{blocked}"
        );
    }
    #[test]
    fn state_line_never_calls_an_aborted_stale_or_paused_board_healthy() {
        use super::super::network_health::board_display::Health;
        assert_eq!(
            state_health("Idle", true, Some(false), false, false, false),
            (Health::Healthy, "Idle".into())
        );
        assert_eq!(
            state_health("Aborted", true, Some(true), false, false, false).0,
            Health::Unhealthy
        );
        assert_eq!(
            state_health("Startup", true, Some(true), false, false, false),
            (Health::Unhealthy, "Startup · abort latched".into())
        );
        assert_eq!(
            state_health("Idle", true, Some(false), false, true, false).0,
            Health::Unhealthy,
            "an Abort push is unhealthy"
        );
        assert_eq!(
            state_health("Idle", true, Some(false), true, false, false).0,
            Health::Unhealthy,
            "a required recovery is unhealthy"
        );
        assert_eq!(
            state_health("Idle", false, Some(false), false, false, false).0,
            Health::Stale,
            "a readback that is not fresh is stale"
        );
        assert_eq!(
            state_health("Idle", true, Some(false), false, false, true).0,
            Health::Stale,
            "paused AV-bay queries are stale"
        );
        assert_eq!(
            state_health("", true, None, false, false, false),
            (Health::Stale, "Unknown".into())
        );
        // An Abort outranks staleness: a stale aborted board is still unhealthy.
        assert_eq!(
            state_health("Aborted", false, Some(true), false, false, true).0,
            Health::Unhealthy
        );
    }
    #[test]
    fn network_health_follows_server_policy_not_displayed_age() {
        let mut network = Network {
            healthy: true,
            age_ms: 30000,
            ..Default::default()
        };
        assert!(network_healthy(true, network.healthy));
        assert!(!network_healthy(false, network.healthy));
        network.healthy = false;
        assert!(!network_healthy(true, network.healthy));
    }
    fn healthy_badge() -> Element {
        health_badge(true)
    }
    fn unhealthy_badge() -> Element {
        health_badge(false)
    }
    #[test]
    fn actual_network_health_badges_are_explicit_and_distinct() {
        let healthy = render(healthy_badge);
        let unhealthy = render(unhealthy_badge);
        assert!(healthy.contains("Healthy"));
        assert!(healthy.contains("#86efac"));
        assert!(!healthy.contains("Unhealthy"));
        assert!(unhealthy.contains("Unhealthy"));
        assert!(unhealthy.contains("#fecaca"));
    }
    #[test]
    fn actual_host_only_result_never_renders_board_readback_confirmation() {
        let html = render(host_result);
        assert!(html.contains("Host Startup reset; no board proof"));
        assert!(html.contains("unselected boards remain unverified"));
        assert!(!html.contains("Confirmed by board readbacks"));
    }
    #[test]
    fn actual_selected_result_keeps_global_request_separate_from_selected_proof() {
        let html = render(selected_result);
        assert!(html.contains("Selected boards verified; global broadcast best effort"));
        assert!(html.contains("Selected proof targets: AB, VB, GB, DAQ"));
        assert!(html.contains("unselected boards remain unverified"));
    }
    #[test]
    fn actual_confirmation_scope_discloses_global_best_effort_and_host_only_none() {
        let html = render(host_scope);
        assert!(html.contains("GLOBAL Startup request targets ALL boards"));
        assert!(html.contains("NONE (explicit HITL host-only policy)"));
        assert!(!html.contains("Only the frozen targets above are requested"));
        assert!(html.contains("does not prove unselected outputs changed"));
    }
    #[test]
    fn acceptance_copy_never_promises_board_proof_for_host_only_reset() {
        let mut accepted: Accepted =
            serde_json::from_value(serde_json::json!({"accepted":true,"message":"fixture"}))
                .unwrap();
        accepted.operation = Some(result(true));
        assert_eq!(
            acceptance_message(&accepted),
            "Request accepted for host reset; no board proof requested."
        );
        accepted.operation = Some(result(false));
        assert_eq!(
            acceptance_message(&accepted),
            "Request accepted; selected board proof is required. Global broadcast is best effort."
        );
        accepted.operation = None;
        assert_eq!(
            acceptance_message(&accepted),
            "Request accepted; awaiting fresh device confirmation."
        );
        accepted.accepted = false;
        assert_eq!(
            acceptance_message(&accepted),
            "Request refused / not confirmed."
        );
    }
}

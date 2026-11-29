//! Snapshot/pending state, refresh intent and the prepare request flow.
use super::*;

#[derive(Clone)]
pub(super) struct Snapshot {
    pub(super) read_context: Option<super::super::incoming_epoch::ReadContext>,
    pub(super) policy_owner:
        Result<std::rc::Rc<super::super::recording_download::ExportOwner>, String>,
    pub(super) status: std::sync::Arc<Status>,
    pub(super) received: f64,
    pub(super) binding: ConnectionBinding,
}

impl Snapshot {
    pub(super) fn review_current(&self) -> bool {
        self.binding == ConnectionBinding::current()
            && self
                .read_context
                .as_ref()
                .is_some_and(|context| context.check_current().is_ok())
    }
    pub(super) fn elapsed(&self) -> u64 {
        status_age_ms(self.received, super::super::monotonic_now_ms())
    }
}

#[derive(Clone)]
pub(super) struct Pending {
    pub(super) owner: std::rc::Rc<super::super::recording_download::ExportOwner>,
    pub(super) challenge: Challenge,
    pub(super) snapshot: Snapshot,
    pub(super) received: f64,
    pub(super) action: String,
    pub(super) board: Option<String>,
    pub(super) mode: Option<String>,
}

impl Pending {
    pub(super) fn locally_live(&self) -> bool {
        self.owner.is_current()
            && self.snapshot.binding == ConnectionBinding::current()
            && challenge_unexpired(
                self.received,
                self.challenge.expires_in_ms,
                super::super::monotonic_now_ms(),
            )
    }
    pub(super) fn same_origin(&self, current: &Snapshot) -> bool {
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
    pub(super) fn valid(&self, current: &Snapshot) -> bool {
        self.owner.is_current()
            && self.snapshot.binding == ConnectionBinding::current()
            && current.binding == self.snapshot.binding
            && challenge_unexpired(
                self.received,
                self.challenge.expires_in_ms,
                super::super::monotonic_now_ms(),
            )
            && self
                .challenge
                .context_unchanged(&self.snapshot.status, &current.status)
    }
}

// A Refresh click is a new intent, but its review is still bound to the original
// read-only applied/auth/base context. Never borrow mutation authority from a GET
// completion or revive the previous Confirm owner.
pub(super) struct RefreshIntent {
    pub(super) original: Pending,
    pub(super) owner: std::rc::Rc<super::super::recording_download::ExportOwner>,
}

impl RefreshIntent {
    pub(super) fn capture(
        original: &Pending,
        alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<Self, String> {
        if !alive.load(std::sync::atomic::Ordering::Acquire) || !original.snapshot.review_current()
        {
            return Err("Original recovery review retired. Open a new review.".into());
        }
        let owner =
            super::super::recording_download::ExportOwner::capture_ordinary_selected(move || {
                alive.load(std::sync::atomic::Ordering::Acquire)
            })?;
        owner.check_ordinary()?;
        Ok(Self {
            original: original.clone(),
            owner,
        })
    }
    pub(super) fn check_current(&self) -> Result<(), String> {
        if !self.original.snapshot.review_current() {
            return Err("Original recovery review retired. Open a new review.".into());
        }
        self.owner.check_ordinary()
    }
    pub(super) async fn read(&self) -> Result<Snapshot, String> {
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
pub(super) async fn reconfirm_prepare(intent: &RefreshIntent) -> Result<Pending, String> {
    let reviewed = &intent.original;
    let snapshot = intent.read().await?;
    let started = super::super::monotonic_now_ms();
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
    ) || !challenge_unexpired(
        started,
        challenge.expires_in_ms,
        super::super::monotonic_now_ms(),
    ) {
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

pub(super) fn same_reviewed_intent(reviewed: &Challenge, fresh: &Challenge) -> bool {
    reviewed.action == fresh.action
        && reviewed.targets == fresh.targets
        && reviewed.confirmation == fresh.confirmation
        && reviewed.backend_instance == fresh.backend_instance
        && reviewed.principal_context == fresh.principal_context
}

pub(super) fn prepare_request(
    snapshot: &Snapshot,
    owner: std::rc::Rc<super::super::recording_download::ExportOwner>,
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
        super::super::station_settings_request::post_captured(
            "/api/board-recovery/prepare",
            &body,
            Ok(owner),
        )
        .await
    }
}

// A request started before PREPARE cannot revoke the challenge returned by a newer
// request. Authority changes are never discarded by this ordering fence.
pub(super) fn older_same_authority(incoming: &Snapshot, current: &Snapshot) -> bool {
    incoming.received < current.received
        && incoming.binding == current.binding
        && incoming.status.backend_instance == current.status.backend_instance
        && incoming.status.reset_epoch == current.status.reset_epoch
        && incoming.status.principal.context == current.status.principal.context
}

pub(super) async fn read_status() -> Result<Snapshot, String> {
    read_status_classified()
        .await
        .map_err(|error| error.message)
}

pub(super) async fn read_status_classified()
-> Result<Snapshot, super::super::recording_download::SavedJsonError> {
    let binding = ConnectionBinding::current();
    let read_context = super::super::incoming_epoch::ReadContext::capture()?;
    let policy_owner =
        super::super::recording_download::ExportOwner::capture_ordinary_selected(|| true);
    let request_started = super::super::monotonic_now_ms();
    let owner = super::super::recording_download::ExportOwner::capture_observer_selected(|| true)?;
    let status = super::super::recording_download::saved_json_classified_in_context::<Status>(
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

pub(super) fn display_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Yes",
        Some(false) => "No",
        None => "Unknown",
    }
}

pub(super) fn acceptance_message(value: &Accepted) -> &'static str {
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
pub(super) fn operation_view(operation: &Operation, order: &[&str]) -> Element {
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
pub(super) fn confirm_title(challenge: &Challenge) -> String {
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
pub(super) fn fc_reset_warning(pending: &Pending) -> Option<String> {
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

pub(super) fn challenge_scope_view(challenge: &Challenge) -> Element {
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

pub(super) fn begin_prepare(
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

pub(super) fn begin_prepare_internal(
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
        let prepare_started = super::super::monotonic_now_ms();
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
                    Ok(fresh) if owner.is_current() && snapshot.binding==fresh.binding && challenge.matches(&fresh.status,&action,board.as_deref(),mode.as_deref()) && challenge_unexpired(received,challenge.expires_in_ms,super::super::monotonic_now_ms())=>{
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

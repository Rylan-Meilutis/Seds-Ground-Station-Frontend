//! API v1 recovery DTOs. Missing capabilities/identity always fail closed.
/// Presentation only. Server capability and fresh proof still decide admission.
pub(super) fn targeted_recovery_label(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "AB" | "VB" => Some((
            "Recover to Idle…",
            "Verified safe-output application recovery; no physical-position proof.",
        )),
        "FC" => Some((
            "Recover to Startup…",
            "Verified FC evaluator and safe-output reset. Deployment history is preserved; a separate new flight is required.",
        )),
        "RF" | "PB" | "GB" | "DAQ" => Some((
            "Reset metadata to Startup…",
            "Cached application metadata only; no physical recovery, power cycling, acquisition reset or resync.",
        )),
        _ => None,
    }
}

use serde::{Deserialize, Serialize};

/// The board set of a station whose status lists no boards yet
/// ([`Status::board_ids`] is the station's own list).
pub(super) const BOARD_IDS: [&str; 7] = ["RF", "FC", "PB", "AB", "VB", "GB", "DAQ"];
/// `targets` are distinct boards of `order`, in its order.
fn canonical_targets(targets: &[String], order: &[&str]) -> bool {
    targets.len() <= order.len()
        && order
            .iter()
            .copied()
            .filter(|id| targets.iter().any(|target| target == id))
            .eq(targets.iter().map(String::as_str))
}
#[derive(Clone, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct ResetStartupPolicy {
    pub version: u8,
    pub global_startup_best_effort: bool,
    pub mode: String,
    pub base_required_boards: Vec<String>,
    pub optional_proofs: bool,
}
impl ResetStartupPolicy {
    fn valid_for(&self, mode: &ModeCapability) -> bool {
        // A reset covers whichever boards are available, so none are required.
        // The policy's mode is an opaque key: it must be the station's current
        // and build mode and one the station lists as supported.
        !self.mode.trim().is_empty()
            && self.version == 1
            && self.global_startup_best_effort
            && self.optional_proofs
            && self.mode == mode.current
            && self.mode == mode.build_mode
            && mode.supported_modes.contains(&self.mode)
            && self.base_required_boards.is_empty()
    }
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Principal {
    pub username: Option<String>,
    pub context: String,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Permissions {
    pub query: bool,
    pub recover: bool,
    pub reset_startup: bool,
    pub change_mode: bool,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct ModeCapability {
    pub current: String,
    pub build_mode: String,
    pub supported_modes: Vec<String>,
    pub runtime_switch_supported: bool,
    pub requires_restart: Vec<String>,
    pub message: String,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Network {
    pub healthy: bool,
    pub age_ms: u64,
    pub disconnects: u64,
    pub reconnects: u64,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Capabilities {
    pub query: Option<bool>,
    pub recover: Option<bool>,
    /// Opens preparation/query only; actual recovery still requires fresh board proof.
    pub prepare_recover: Option<bool>,
    pub resync: Option<bool>,
    pub reset_startup: Option<bool>,
    /// FC only: the GS-authorised reset to Startup from any state may be
    /// prepared now. Absent from stations without that reset.
    pub reset_startup_any_state: Option<bool>,
    pub endpoint_verified: bool,
    pub hardened_transport: Option<bool>,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Operation {
    pub id: String,
    pub action: String,
    pub phase: String,
    pub targets: Vec<String>,
    pub completed: bool,
    pub success: Option<bool>,
    pub age_ms: u64,
    pub message: String,
    pub reset_applied_state: Option<u8>,
    pub global_startup_best_effort: Option<bool>,
    pub selected_proof_count: Option<usize>,
    pub unselected_board_verification: Option<String>,
}
impl Operation {
    pub fn pending(&self) -> bool {
        !self.completed
            && !matches!(
                self.phase.as_str(),
                "idle" | "completed" | "failed" | "cancelled"
            )
    }
    /// `order` is the station's board list ([`Status::board_ids`]).
    pub fn label(&self, order: &[&str]) -> &'static str {
        match (self.completed, self.success, self.phase.as_str()) {
            (_, _, "cancelled") => "Cancelled",
            (_, Some(false), _) | (_, _, "failed") => "Failed",
            (true, Some(true), _)
                if matches!(self.action.as_str(), "reset_startup" | "reset_startup_all7")
                    && self.reset_applied_state != Some(0) =>
            {
                "Reset result is not confirmed"
            }
            (true, Some(true), _)
                if matches!(self.action.as_str(), "reset_startup" | "reset_startup_all7") =>
            {
                if self.global_startup_best_effort == Some(true) {
                    if self.selected_proof_count != Some(self.targets.len())
                        || !canonical_targets(&self.targets, order)
                        || self.unselected_board_verification.as_deref()
                            != Some("unverified_best_effort")
                    {
                        "Reset result is not confirmed"
                    } else if self.targets.is_empty() {
                        "Host Startup reset; no board proof"
                    } else {
                        "Selected boards verified; global broadcast best effort"
                    }
                } else if self.global_startup_best_effort.is_none()
                    && self.selected_proof_count.is_none()
                    && self.unselected_board_verification.is_none()
                    && self.targets.len() == order.len()
                    && canonical_targets(&self.targets, order)
                {
                    "Confirmed by board readbacks"
                } else {
                    "Reset result is not confirmed"
                }
            }
            (true, Some(true), _) => "Confirmed by board readbacks",
            _ => "Pending / not confirmed",
        }
    }
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Board {
    pub id: String,
    pub label: String,
    pub network: Network,
    /// Backend presentation authority; distinct from the mutation proof lease.
    pub display_connected: Option<bool>,
    pub display_known: Option<bool>,
    pub state: Option<u8>,
    pub state_label: String,
    pub boot: Option<String>,
    pub epoch: Option<u32>,
    pub nonce: Option<String>,
    pub age_ms: Option<u64>,
    /// Remaining server-issued readback lease at response time.
    pub readback_valid_for_ms: Option<u64>,
    #[serde(default)]
    pub recovery_required: bool,
    #[serde(default)]
    pub recovery_reason: Option<String>,
    pub abort_latched: Option<bool>,
    pub safe_outputs: Option<bool>,
    pub commanded_outputs: Option<u32>,
    pub output_readback: String,
    pub physical_position_verified: bool,
    pub capabilities: Capabilities,
    pub operation: Option<Operation>,
    pub message: Option<String>,
    pub result: Option<u8>,
    pub commissioning_required: bool,
    pub identity_kind: String,
    pub first_uncertainty_reconcilable: bool,
    /// Server's plain-language reason Resync is unavailable for this board.
    pub resync_blocked_reason: Option<String>,
    /// The station's short reason per capability; null while it is available.
    pub blocked_reasons: BlockedReasons,
    /// FC only: why the reset from any state cannot be prepared now.
    pub reset_startup_any_state_blocked_reason: Option<String>,
    /// FC only: set while the FC reports Launch or a flight phase.
    pub reset_fc_startup_warning: Option<String>,
    /// FC only: the FC's own detailed phase.
    pub fc_phase: Option<super::mission_phase::FcPhase>,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct BlockedReasons {
    pub query: Option<String>,
    pub recover: Option<String>,
    pub prepare_recover: Option<String>,
    pub resync: Option<String>,
    pub reset_startup_any_state: Option<String>,
}
fn reason(text: &Option<String>) -> Option<String> {
    text.as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}
/// The FC reset to Startup from any state: its action and the station phrase.
pub(super) const FC_RESET_ACTION: &str = "reset_fc_startup";
pub(super) const FC_RESET_PHRASE: &str = "RESET FC TO STARTUP";
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value.bytes().any(|byte| byte != b'0')
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
impl Board {
    pub fn recovery_notice(&self) -> Option<&'static str> {
        if !self.recovery_required {
            return None;
        }
        Some(match self.recovery_reason.as_deref() {
            Some("abort_latched") => {
                "This board reports Abort. Review recovery before starting another launch."
            }
            Some("unfinished_recovery") => {
                "The previous recovery for this board is incomplete. Review its result and retry recovery."
            }
            _ => "GroundStation reports that this board requires recovery.",
        })
    }
    pub fn first_uncertainty_context(&self) -> bool {
        self.first_uncertainty_reconcilable
            && self.identity_kind == "retained_first_uncertainty"
            && self.boot.as_deref() == Some("0000000000000000")
            && self.result == Some(7)
            && self.commissioning_required
            && self.capabilities.hardened_transport == Some(true)
            && self.state.is_none_or(|state| state <= 15)
    }
    pub fn commissioning_context(&self) -> bool {
        self.identity_kind == "commissioning_sentinel"
            && self.boot.as_deref() == Some("ffffffffffffffff")
            && self.result == Some(7)
            && self.commissioning_required
            && self.capabilities.hardened_transport == Some(true)
            && self.state.is_none_or(|state| state <= 15)
    }
    pub fn known_context(&self) -> bool {
        (self.commissioning_context()
            || self.first_uncertainty_context()
            || (self.boot.as_deref() != Some("ffffffffffffffff")
                && self.state.is_some_and(|state| state <= 15)))
            && self
                .epoch
                .is_some_and(|epoch| epoch != 0 && epoch < u32::MAX - 1)
            && (self.first_uncertainty_context()
                || self.boot.as_deref().is_some_and(|x| hex(x, 16)))
            && self.nonce.as_deref().is_some_and(|x| hex(x, 16))
            && self.capabilities.endpoint_verified
    }
    pub fn fresh(&self, elapsed: u64) -> bool {
        self.known_context()
            && self
                .readback_valid_for_ms
                .is_some_and(|remaining| elapsed < remaining)
    }
    pub fn query_allowed(&self) -> bool {
        self.capabilities.endpoint_verified && self.capabilities.query == Some(true)
    }
}
/// Server-owned confirmation identity is separate from expiring board samples.
/// The server refreshes and checks actual board identities at confirmation.
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct ConfirmationIdentity {
    pub ticket: String,
    pub backend_instance: String,
    pub principal_context: String,
    pub reset_epoch: String,
    pub action: String,
    pub targets: Vec<String>,
    pub expires_in_ms: u64,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct StationRecoveryStatus {
    pub latched: bool,
    pub available: bool,
    pub blocked_reason: Option<String>,
    pub target_state_label: String,
}
impl StationRecoveryStatus {
    /// The control's view while the latch is set; None hides it.
    pub fn view(&self) -> Option<super::station_recover::StationRecoveryPolicy> {
        self.latched
            .then(|| super::station_recover::StationRecoveryPolicy {
                disabled_reason: if self.available {
                    None
                } else {
                    Some(
                        self.blocked_reason.clone().unwrap_or_else(|| {
                            "Recover station is not available right now.".into()
                        }),
                    )
                },
                target_state_label: self.target_state_label.clone(),
            })
    }
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct HostRecovery {
    pub pending: bool,
    pub verified: bool,
    pub publication_acknowledged: bool,
    pub targets: Vec<String>,
    /// Pending targets the current mode expects that have not read back
    /// healthy yet (server-computed).
    pub unsatisfied: Vec<String>,
    /// The subset of `unsatisfied` not seen on the network within the
    /// board-seen timeout.
    pub absent: Vec<String>,
}
/// Whether an administrator may finish the unfinished recovery without its
/// absent boards, and which boards that leaves out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum FinishWithoutAbsent {
    /// Nothing to offer: no unfinished recovery held by an absent board.
    None,
    /// Offered, but not available now, with the reason shown to the operator.
    Blocked { absent: Vec<String>, reason: String },
    /// Available: the exact boards the request must name.
    Ready { absent: Vec<String> },
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::telemetry_dashboard) struct Status {
    pub version: u8,
    pub backend_instance: String,
    pub principal: Principal,
    pub reset_epoch: String,
    pub flight_state: Option<u8>,
    pub automatic_actions_inhibited: bool,
    pub permissions: Permissions,
    pub mode_capability: ModeCapability,
    pub reset_startup_policy: Option<ResetStartupPolicy>,
    pub boards: Vec<Board>,
    pub operation: Option<Operation>,
    pub confirmation: Option<ConfirmationIdentity>,
    pub host_recovery: Option<HostRecovery>,
    /// Recover station: the station's own Abort latch and whether it may be
    /// cleared without resetting boards (server-computed).
    pub station_recovery: Option<StationRecoveryStatus>,
    /// Server's plain-language reason Reset ALL is not permitted right now.
    #[serde(default)]
    pub reset_startup_blocked_reason: Option<String>,
    /// Server's plain-language reason Review recovery is not permitted.
    #[serde(default)]
    pub recover_blocked_reason: Option<String>,
    /// GS fill sub-phase while the network state is Fill.
    pub fill_phase: Option<String>,
    pub fill_phase_label: Option<String>,
    /// Station phase a Resync would set (Startup/Idle outside test fire, the
    /// fill phases and Armed).
    #[serde(default)]
    pub resync_target_state: Option<u8>,
    #[serde(default)]
    pub resync_target_label: Option<String>,
    /// Why background status queries to the AV bay (RF, FC, PB) are paused,
    /// or None while they run.
    #[serde(default)]
    pub av_bay_status_queries_paused: Option<String>,
}
impl Status {
    pub fn valid(&self) -> bool {
        self.version == 1
            && hex(&self.backend_instance, 32)
            && hex(&self.principal.context, 32)
            && hex(&self.reset_epoch, 16)
    }
    pub fn board(&self, id: &str) -> Option<&Board> {
        self.boards.iter().find(|b| b.id == id)
    }
    /// The station's boards in its order (`boards[].id`); [`BOARD_IDS`]
    /// only while it lists none. Reset-all scopes, phrases and readbacks
    /// follow this list, so another vehicle's board set is not refused.
    pub fn board_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = Vec::with_capacity(self.boards.len());
        for board in &self.boards {
            if !board.id.is_empty() && !ids.contains(&board.id.as_str()) {
                ids.push(board.id.as_str());
            }
        }
        if ids.is_empty() {
            BOARD_IDS.to_vec()
        } else {
            ids
        }
    }
    /// Only an advertised mutation owns recovery admission. Background status
    /// queries may run while preparation asks the backend for fresh proof.
    pub fn mutating_pending(&self) -> bool {
        let mutation = |operation: &Operation| operation.action != "query" && operation.pending();
        self.operation.as_ref().is_some_and(mutation)
            || self
                .boards
                .iter()
                .any(|board| board.operation.as_ref().is_some_and(mutation))
    }
    /// GS is the server's global state, not a recoverable MCU identity:
    /// the network state with the fill step or FC phase beside it.
    pub fn global_state_label(&self) -> String {
        use super::mission_phase::{StateDetail, StateView, network_state_value};
        let Some(network) = self.flight_state.and_then(network_state_value) else {
            return "Unknown".into();
        };
        let detail = StateDetail {
            fill_phase: self.fill_phase.clone(),
            fill_phase_label: self.fill_phase_label.clone(),
            fc_phase: self.board("FC").and_then(|fc| fc.fc_phase.clone()),
            ..StateDetail::default()
        };
        StateView::resolve(None, network, &detail).text()
    }
    /// The FC reset from any state is offered when the station advertises it.
    pub fn fc_reset_advertised(&self, board: &Board) -> bool {
        board.id == "FC" && board.capabilities.reset_startup_any_state.is_some()
    }
    /// The FC reset replaces FC abort recovery, except while the reset is
    /// unavailable and abort recovery is offered (older FC firmware, or the
    /// reset briefly blocked): then both show, the reset with its reason.
    pub fn abort_recovery_shown(&self, board: &Board) -> bool {
        !self.fc_reset_advertised(board)
            || (board.capabilities.reset_startup_any_state != Some(true)
                && board.capabilities.prepare_recover == Some(true))
    }
    /// Why the FC reset to Startup cannot be prepared now. No flight-state
    /// gate here: the station decides, and the FC refuses during a pyro pulse.
    pub fn fc_reset_reason(&self, board: &Board) -> Option<String> {
        if !self.valid() {
            return Some("Recovery is not permitted by this server/session.".into());
        }
        if board.id != "FC" {
            return Some("Only the FC has this reset.".into());
        }
        if board.capabilities.reset_startup_any_state != Some(true) {
            return Some(
                reason(&board.reset_startup_any_state_blocked_reason)
                    .or_else(|| reason(&board.blocked_reasons.reset_startup_any_state))
                    .unwrap_or_else(|| "Not advertised by the station.".into()),
            );
        }
        if self.mutating_pending() {
            return Some("Another operation is pending.".into());
        }
        None
    }
    /// Why Query board is unavailable, in the station's words when it has them.
    pub fn query_reason(&self, board: &Board) -> Option<String> {
        if self.permissions.query && board.query_allowed() {
            return None;
        }
        Some(reason(&board.blocked_reasons.query).unwrap_or_else(|| {
            if !self.permissions.query {
                "Queries are not permitted by this server/session.".into()
            } else {
                "No verified dedicated recovery endpoint.".into()
            }
        }))
    }
    pub fn reset_reason(&self, elapsed: u64) -> Option<String> {
        if !self.valid() {
            return Some("Reset ALL is not permitted by this server/session.".into());
        }
        if !self.permissions.reset_startup {
            return Some(match self.reset_startup_blocked_reason.as_deref() {
                Some(reason) if !reason.trim().is_empty() => {
                    format!("Reset all boards is blocked: {reason}")
                }
                _ => "Reset ALL is not permitted by this server/session.".into(),
            });
        }
        if self.mutating_pending() {
            return Some("Another operation is pending; wait for its actual result.".into());
        }
        if let Some(policy) = self.reset_startup_policy.as_ref() {
            if !policy.valid_for(&self.mode_capability) {
                return Some(
                    "This server advertised an unsupported or inconsistent reset policy.".into(),
                );
            }
            // Capability permits preparation/query only. The returned server
            // ticket must still bind exact selected proof targets and policy.
            return None;
        }
        let missing: Vec<_> = self
            .board_ids()
            .into_iter()
            .filter(|id| {
                !self.board(id).is_some_and(|b| {
                    b.fresh(elapsed)
                        && b.query_allowed()
                        && b.capabilities.reset_startup == Some(true)
                })
            })
            .collect();
        if !missing.is_empty() {
            return Some(format!(
                "Reset ALL requires fresh supported readbacks from: {}.",
                missing.join(", ")
            ));
        }
        if self.mutating_pending() {
            return Some("Another operation is pending; wait for its actual result.".into());
        }
        None
    }
    /// Preparation can refresh expired board proof. This never grants confirmation.
    pub fn prepare_board_reason(
        &self,
        board: &Board,
        action: &str,
        elapsed: u64,
    ) -> Option<String> {
        if action == "resync" {
            return self.resync_reason(board);
        }
        if action == FC_RESET_ACTION {
            return self.fc_reset_reason(board);
        }
        if action != "recover_abort" {
            return self.board_reason(board, action, elapsed);
        }
        if !self.valid() || !self.permissions.recover {
            return Some(match self.recover_blocked_reason.as_deref() {
                Some(reason) if self.valid() && !reason.trim().is_empty() => {
                    format!("Review recovery is blocked: {reason}")
                }
                _ => "Recovery is not permitted by this server/session.".into(),
            });
        }
        if !matches!(self.flight_state, Some(0 | 1 | 15)) {
            return Some("Recovery requires GS Startup, Idle or Aborted.".into());
        }
        if board.capabilities.prepare_recover != Some(true) || !board.query_allowed() {
            return Some(
                reason(&board.blocked_reasons.prepare_recover).unwrap_or_else(|| {
                    "Recovery preparation is not advertised by this server/board.".into()
                }),
            );
        }
        if self.mutating_pending() {
            return Some("Another operation is pending.".into());
        }
        if let Some(reason) = self.unfinished_others_reason(&board.id) {
            return Some(reason);
        }
        None
    }
    /// Resync has its own window (the station's phase), so it does not use the
    /// Startup/Idle/Aborted recovery permission. PREPARE takes fresh proof.
    pub fn resync_reason(&self, board: &Board) -> Option<String> {
        if !self.valid() {
            return Some("Resync is not permitted by this server/session.".into());
        }
        if board.capabilities.resync != Some(true) {
            return Some(
                reason(&board.blocked_reasons.resync)
                    .unwrap_or_else(|| "This board's firmware does not support Resync.".into()),
            );
        }
        if let Some(reason) = board
            .resync_blocked_reason
            .as_deref()
            .filter(|r| !r.trim().is_empty())
        {
            return Some(reason.to_string());
        }
        if self.resync_target_state.is_none_or(|state| state > 6) {
            return Some("Resync is not available in the station's current phase.".into());
        }
        if !board.query_allowed() {
            return Some("The board's recovery endpoint is not verified.".into());
        }
        if self.mutating_pending() {
            return Some("Another operation is pending.".into());
        }
        None
    }
    /// Boards of an unfinished recovery that still need it. The server drops a
    /// board from this list once a fresh verified readback shows it healthy.
    /// The server re-checks everything; this only decides what to show.
    pub fn finish_without_absent(&self, admin: bool) -> FinishWithoutAbsent {
        let Some(recovery) = self
            .host_recovery
            .as_ref()
            .filter(|r| r.pending && !r.publication_acknowledged)
        else {
            return FinishWithoutAbsent::None;
        };
        if recovery.absent.is_empty() {
            return FinishWithoutAbsent::None;
        }
        let absent = recovery.absent.clone();
        let present: Vec<&String> = recovery
            .unsatisfied
            .iter()
            .filter(|board| !absent.contains(board))
            .collect();
        let reason = if !admin {
            Some("Only an administrator can finish a recovery without absent boards.".to_string())
        } else if !present.is_empty() {
            Some(format!(
                "{} on the network still {} recovery. Recover {} first.",
                present
                    .iter()
                    .map(|b| b.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                if present.len() == 1 { "needs" } else { "need" },
                if present.len() == 1 { "it" } else { "them" }
            ))
        } else if self.operation.as_ref().is_some_and(|op| !op.completed) {
            Some("A board recovery is running.".to_string())
        } else {
            None
        };
        match reason {
            Some(reason) => FinishWithoutAbsent::Blocked { absent, reason },
            None => FinishWithoutAbsent::Ready { absent },
        }
    }
    pub fn unfinished_boards(&self) -> Vec<String> {
        if !self
            .host_recovery
            .as_ref()
            .is_some_and(|recovery| !recovery.publication_acknowledged)
        {
            return Vec::new();
        }
        self.boards
            .iter()
            .filter(|board| board.recovery_reason.as_deref() == Some("unfinished_recovery"))
            .map(|board| board.id.clone())
            .collect()
    }
    /// A retry may leave out boards that already read back healthy, but not one
    /// that still needs the unfinished recovery.
    fn unfinished_others_reason(&self, board_id: &str) -> Option<String> {
        let others = self
            .unfinished_boards()
            .into_iter()
            .filter(|id| id != board_id)
            .collect::<Vec<_>>();
        (!others.is_empty()).then(|| {
            format!(
                "Finish the unfinished recovery of {} first, or use Reset all boards.",
                others.join(", ")
            )
        })
    }
    pub fn board_reason(&self, board: &Board, action: &str, elapsed: u64) -> Option<String> {
        if !self.valid() || !self.permissions.recover {
            return Some("Recovery is not permitted by this server/session.".into());
        }
        if !matches!(self.flight_state, Some(0 | 1 | 15)) {
            return Some("Recovery requires GS Startup, Idle or Aborted.".into());
        }
        if !board.fresh(elapsed) {
            return Some("Fresh board boot/epoch/nonce readback is required.".into());
        }
        let capability = match action {
            "recover_abort" => board.capabilities.recover,
            "resync" => board.capabilities.resync,
            _ => None,
        };
        if capability != Some(true) {
            return Some("Unsupported / not advertised by this board.".into());
        }
        if self.mutating_pending() {
            return Some("Another operation is pending.".into());
        }
        if let Some(reason) = self.unfinished_others_reason(&board.id) {
            return Some(reason);
        }
        None
    }
    pub fn mode_reason(&self, mode: &str) -> Option<String> {
        if !self.valid() || !self.permissions.change_mode {
            return Some("Mode changes are not permitted by this server/session.".into());
        }
        if !self.mode_capability.runtime_switch_supported
            || !self
                .mode_capability
                .supported_modes
                .iter()
                .any(|x| x == mode)
        {
            return Some(
                "This server cannot switch to that mode at runtime. Use a supported build/restart."
                    .into(),
            );
        }
        if self.mode_capability.current == mode {
            return Some("This mode is already active.".into());
        }
        if self.mutating_pending() {
            return Some("Another operation is pending.".into());
        }
        None
    }
}
#[derive(Clone, Deserialize)]
pub(super) struct Challenge {
    pub ticket: String,
    pub backend_instance: String,
    pub principal_context: String,
    pub reset_epoch: String,
    pub expires_in_ms: u64,
    pub action: String,
    pub targets: Vec<String>,
    pub summary: String,
    pub confirmation: String,
    #[serde(default)]
    pub global_startup_best_effort: Option<bool>,
    #[serde(default)]
    pub required_proof_boards: Option<Vec<String>>,
    #[serde(default)]
    pub unselected_board_verification: Option<String>,
    #[serde(default)]
    pub resync_target_state: Option<u8>,
    #[serde(default)]
    pub resync_target_label: Option<String>,
    #[serde(default)]
    pub outputs_unchanged: Option<bool>,
}
impl Challenge {
    fn identity_matches(&self, status: &Status) -> bool {
        status.confirmation.as_ref().is_some_and(|identity| {
            identity.ticket == self.ticket
                && identity.backend_instance == self.backend_instance
                && identity.principal_context == self.principal_context
                && identity.reset_epoch == self.reset_epoch
                && identity.action == self.action
                && identity.targets == self.targets
                && identity.expires_in_ms > 0
                && identity.expires_in_ms <= self.expires_in_ms
        })
    }
    pub fn matches(
        &self,
        status: &Status,
        action: &str,
        board: Option<&str>,
        mode: Option<&str>,
    ) -> bool {
        if !status.valid()
            || !hex(&self.ticket, 32)
            || self.backend_instance != status.backend_instance
            || self.principal_context != status.principal.context
            || self.reset_epoch != status.reset_epoch
            || self.action != action
            || self.expires_in_ms == 0
            || self.expires_in_ms > 30_000
            || !self.identity_matches(status)
            || (action == "reset_startup" && !status.permissions.reset_startup)
        {
            return false;
        }
        if action == "reset_startup" && board.is_none() && mode.is_none() {
            if let Some(policy) = status.reset_startup_policy.as_ref() {
                if !policy.valid_for(&status.mode_capability)
                    || self.global_startup_best_effort != Some(true)
                    || self.required_proof_boards.as_ref() != Some(&policy.base_required_boards)
                    || self.unselected_board_verification.as_deref()
                        != Some("unverified_best_effort")
                    || !canonical_targets(&self.targets, &status.board_ids())
                    || !policy
                        .base_required_boards
                        .iter()
                        .all(|id| self.targets.contains(id))
                    || !self.targets.iter().all(|id| status.board(id).is_some())
                {
                    return false;
                }
                let scope = if self.targets.is_empty() {
                    "NONE".to_string()
                } else {
                    self.targets.join(" ")
                };
                let phrase = format!("RESET ALL STARTUP; VERIFY {scope}");
                return self.confirmation == phrase
                    || (!self.targets.is_empty()
                        && self.confirmation == format!("{phrase} COMMISSION"));
            }
            // An old server has no scoped-reset contract. Do not interpret
            // partial/new metadata or a narrowed phrase as legacy authority.
            if self.global_startup_best_effort.is_some()
                || self.required_proof_boards.is_some()
                || self.unselected_board_verification.is_some()
            {
                return false;
            }
        }
        let phrase = match (action, board, mode) {
            ("recover_abort", Some(id), None)
                if targeted_recovery_label(id).is_some() && self.targets == [id] =>
            {
                format!("RECOVER {id}")
            }
            // The phrase names the board and the phase frozen at PREPARE; the
            // ticket must still match the station's current phase and promise
            // that no outputs move (to a fill phase or Armed). To Startup or
            // Idle the board stops its launch sequence and drives outputs safe.
            ("resync", Some(id), None)
                if self.targets == [id]
                    && self.outputs_unchanged
                        == Some(self.resync_target_state.is_some_and(|state| state > 1))
                    && self.resync_target_state.is_some()
                    && self.resync_target_state == status.resync_target_state =>
            {
                match self.resync_target_label.as_deref() {
                    Some(label) if !label.is_empty() => {
                        return self.confirmation
                            == format!("RESYNC {id} TO {}", label.to_ascii_uppercase())
                            && status.board(id).is_some();
                    }
                    _ => return false,
                }
            }
            (FC_RESET_ACTION, Some("FC"), None) if self.targets == ["FC"] => {
                return self.confirmation == FC_RESET_PHRASE && status.board("FC").is_some();
            }
            ("reset_startup", None, None)
                if self.targets.len() == status.board_ids().len()
                    && status.board_ids().iter().all(|id| {
                        self.targets.iter().filter(|x| x.as_str() == *id).count() == 1
                    }) =>
            {
                format!("RESET STARTUP {}", status.board_ids().join(" "))
            }
            ("change_mode", None, Some(mode))
                if status
                    .mode_capability
                    .supported_modes
                    .iter()
                    .any(|x| x == mode) =>
            {
                format!("CHANGE MODE {}", mode.to_ascii_uppercase())
            }
            _ => return false,
        };
        // Keep compatibility with an explicitly scoped older reset phrase;
        // never construct or substitute the phrase submitted to the server.
        (self.confirmation == phrase
            || self.confirmation == format!("{phrase} COMMISSION")
            || (action == "reset_startup" && self.confirmation == "RESET ALL STARTUP"))
            && self
                .targets
                .iter()
                .all(|id| status.board_ids().contains(&id.as_str()) && status.board(id).is_some())
    }
    pub fn context_unchanged(&self, original: &Status, current: &Status) -> bool {
        original.valid()
            && current.valid()
            && self.backend_instance == current.backend_instance
            && self.principal_context == current.principal.context
            && self.reset_epoch == current.reset_epoch
            && !current.operation.as_ref().is_some_and(|op| {
                op.action != "query" && op.pending() && op.phase != "awaiting_confirmation"
            })
            && original.permissions == current.permissions
            && original.flight_state == current.flight_state
            && original.mode_capability == current.mode_capability
            && original.reset_startup_policy == current.reset_startup_policy
            && (self.action != "reset_startup" || current.permissions.reset_startup)
            && self.identity_matches(original)
            && self.identity_matches(current)
            && original.mode_capability.current == current.mode_capability.current
    }
}
#[derive(Serialize)]
pub(super) struct Prepare<'a> {
    pub action: &'a str,
    pub board: Option<&'a str>,
    pub mode: Option<&'a str>,
    pub backend_instance: &'a str,
    pub reset_epoch: &'a str,
}
#[derive(Serialize)]
pub(super) struct Confirm<'a> {
    pub ticket: &'a str,
    pub backend_instance: &'a str,
    pub principal_context: &'a str,
    pub reset_epoch: &'a str,
    pub confirmation: &'a str,
}
#[derive(Deserialize)]
pub(super) struct Accepted {
    pub accepted: bool,
    pub operation: Option<Operation>,
    pub message: String,
}

#[cfg(test)]
mod tests;
